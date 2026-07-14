mod render;
mod track;

use std::time::{Duration, Instant};

use strum::Display;

use crate::color::Rgb;
use crate::frame::Frame;
use crate::stagekit::{
    Cue, DmxRgby, LedLayout, SEGMENT_COUNT, Snapshot, Zone, render_rgb, tone_map_additive_rgb,
};

use render::stagekit_channel_frame;
use track::{CircularRotationObservation, CircularRotationTrack};

const ROTATION_HANDOFF_STEPS: u32 = 6 * SEGMENT_COUNT as u32;

#[derive(Clone, Copy, Debug, Display, Eq, PartialEq)]
#[strum(serialize_all = "lowercase")]
enum YargColorChannel {
    Red,
    Green,
    Blue,
    Yellow,
}

impl YargColorChannel {
    const ALL: [Self; 4] = [Self::Red, Self::Green, Self::Blue, Self::Yellow];

    const fn zone_value(self, zone: &Zone) -> u8 {
        match self {
            Self::Red => zone.channels.red,
            Self::Green => zone.channels.green,
            Self::Blue => zone.channels.blue,
            Self::Yellow => zone.channels.yellow,
        }
    }

    fn contribution(self, zone: &Zone) -> Rgb {
        let value = self.zone_value(zone);
        let level = f32::from(value) * f32::from(zone.dimmer) / f32::from(u8::MAX).powi(2);

        match self {
            Self::Red => Rgb::new(level, 0.0, 0.0),
            Self::Green => Rgb::new(0.0, level, 0.0),
            Self::Blue => Rgb::new(0.0, 0.0, level),
            Self::Yellow => render_rgb(
                zone.dimmer,
                DmxRgby {
                    red: 0,
                    green: 0,
                    blue: 0,
                    yellow: value,
                },
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct CircularChannelPattern {
    colors: [Rgb; SEGMENT_COUNT],
}

impl CircularChannelPattern {
    fn active_count(self) -> usize {
        self.colors
            .into_iter()
            .filter(|color| color.is_on())
            .count()
    }

    fn rotated(self, direction: i8) -> Self {
        let mut colors = self.colors;
        if direction > 0 {
            colors.rotate_right(1);
        } else {
            colors.rotate_left(1);
        }

        Self { colors }
    }

    fn is_rotationally_equivalent(self, other: Self) -> bool {
        let mut rotated = self;

        (0..SEGMENT_COUNT).any(|_| {
            let equivalent = rotated == other;
            rotated = rotated.rotated(1);
            equivalent
        })
    }
}

#[derive(Debug)]
pub struct CircularRotationAnimator {
    tracks: [CircularRotationTrack; YargColorChannel::ALL.len()],
    pending_handoff_duration: Option<Duration>,
    direct_smooth_mode: bool,
    last_cue: Option<u8>,
    last_reliable_step_duration: Option<Duration>,
}

impl CircularRotationAnimator {
    pub fn new(frame_interval: Duration) -> Self {
        Self {
            tracks: YargColorChannel::ALL
                .map(|channel| CircularRotationTrack::new(channel, frame_interval)),
            pending_handoff_duration: None,
            direct_smooth_mode: false,
            last_cue: None,
            last_reliable_step_duration: None,
        }
    }

    pub fn observe_snapshot(
        &mut self,
        snapshot: &Snapshot,
        observed_at: Instant,
        verbose: bool,
        lookahead: Option<&Self>,
    ) {
        let pattern_context_changed = self
            .last_cue
            .is_some_and(|previous_cue| previous_cue != snapshot.extras.cue);
        self.last_cue = Some(snapshot.extras.cue);
        self.direct_smooth_mode = uses_direct_smooth_rotation(snapshot);
        if self.direct_smooth_mode || pattern_context_changed {
            self.pending_handoff_duration = None;
        }
        let step_duration_hint = self
            .last_reliable_step_duration
            .or_else(|| lookahead.and_then(|lookahead| lookahead.last_reliable_step_duration));

        for (index, track) in self.tracks.iter_mut().enumerate() {
            let was_active = track.is_active();
            let pattern = circular_channel_pattern(snapshot, track.channel());
            let lookahead_hint =
                lookahead.and_then(|lookahead| lookahead.tracks[index].confirmed_hint());
            track.observe_pattern(
                pattern,
                CircularRotationObservation {
                    observed_at,
                    verbose,
                    lookahead_hint,
                    smooth_mode: self.direct_smooth_mode,
                    pattern_context_changed,
                    step_duration_hint,
                },
            );

            if !self.direct_smooth_mode && !was_active && track.is_active() {
                let duration = track
                    .step_duration()
                    .unwrap_or_else(|| track.frame_interval())
                    .saturating_mul(ROTATION_HANDOFF_STEPS);
                self.pending_handoff_duration = Some(
                    self.pending_handoff_duration
                        .map_or(duration, |pending| pending.max(duration)),
                );
            }
        }

        if let Some(step_duration) = self
            .tracks
            .iter()
            .filter_map(CircularRotationTrack::reliable_step_duration)
            .max()
        {
            self.last_reliable_step_duration = Some(step_duration);
        }
    }

    fn is_active(&self) -> bool {
        self.tracks.iter().any(CircularRotationTrack::is_active)
    }

    pub fn frame_needed(&self) -> bool {
        self.tracks.iter().any(CircularRotationTrack::frame_needed)
    }

    pub fn take_handoff_duration(&mut self) -> Option<Duration> {
        self.pending_handoff_duration.take()
    }

    pub const fn direct_smooth_mode(&self) -> bool {
        self.direct_smooth_mode
    }

    pub fn render_frame(
        &self,
        snapshot: &Snapshot,
        layout: LedLayout,
        now: Instant,
    ) -> Option<Frame> {
        if !self.is_active() {
            return None;
        }

        let mut additive = vec![[0.0; 3]; layout.pixel_count()];

        for track in &self.tracks {
            let layer = track
                .render_layer(layout.pixel_count(), now)
                .unwrap_or_else(|| stagekit_channel_frame(snapshot, layout, track.channel()));

            for (additive, layer_rgb) in additive.iter_mut().zip(layer.into_pixels()) {
                let [red, green, blue] = layer_rgb.into_array();
                additive[0] += red;
                additive[1] += green;
                additive[2] += blue;
            }
        }

        Some(additive.into_iter().map(tone_map_additive_rgb).collect())
    }

    pub fn on_frame_sent(&mut self, now: Instant) {
        for track in &mut self.tracks {
            track.on_frame_sent(now);
        }
    }
}

fn uses_direct_smooth_rotation(snapshot: &Snapshot) -> bool {
    snapshot.extras.cue() == Some(Cue::Menu)
}

fn circular_channel_pattern(
    snapshot: &Snapshot,
    channel: YargColorChannel,
) -> Option<CircularChannelPattern> {
    if snapshot.has_strobe_signal() {
        return None;
    }

    let colors = snapshot.zones.map(|zone| channel.contribution(&zone));

    colors
        .iter()
        .copied()
        .any(Rgb::is_on)
        .then_some(CircularChannelPattern { colors })
}
