mod render;
mod track;

use std::iter;
use std::ops::Add as _;
use std::time::{Duration, Instant};

use strum::Display;

use crate::color::Rgb;
use crate::frame::Frame;
use crate::stagekit::{
    Cue, DmxRgby, LedLayout, SEGMENT_COUNT, Snapshot, Zone, additive_rgb, tone_map_additive_rgb,
};

use render::stagekit_channel_frame;
use track::{CircularRotationObservation, CircularRotationTrack};

const ROTATION_HANDOFF_STEPS: u32 = 6 * SEGMENT_COUNT as u32;

#[derive(Clone, Copy, Display)]
#[strum(serialize_all = "lowercase")]
enum YargColorChannel {
    Red,
    Green,
    Blue,
    Yellow,
}

impl YargColorChannel {
    const ALL: [Self; 4] = [Self::Red, Self::Green, Self::Blue, Self::Yellow];

    fn contribution(self, zone: &Zone) -> Rgb {
        let DmxRgby {
            red,
            green,
            blue,
            yellow,
        } = zone.channels;

        let channels = match self {
            Self::Red => DmxRgby::new(red, 0, 0, 0),
            Self::Green => DmxRgby::new(0, green, 0, 0),
            Self::Blue => DmxRgby::new(0, 0, blue, 0),
            Self::Yellow => DmxRgby::new(0, 0, 0, yellow),
        };

        additive_rgb(channels)
    }
}

#[derive(Clone, Copy, Display, Eq, PartialEq)]
#[strum(serialize_all = "lowercase")]
enum Direction {
    Ascending,
    Descending,
}

impl Direction {
    const fn phase_step(self) -> f64 {
        match self {
            Self::Ascending => 1.0,
            Self::Descending => -1.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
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

    fn rotated(self, direction: Direction) -> Self {
        let mut colors = self.colors;

        match direction {
            Direction::Ascending => colors.rotate_right(1),
            Direction::Descending => colors.rotate_left(1),
        }

        Self { colors }
    }

    /// Returns `None` unless `next` is one step away in exactly one direction.
    fn direction_to(self, next: Self) -> Option<Direction> {
        match (
            self.rotated(Direction::Ascending) == next,
            self.rotated(Direction::Descending) == next,
        ) {
            (true, false) => Some(Direction::Ascending),
            (false, true) => Some(Direction::Descending),
            _ => None,
        }
    }

    fn is_rotationally_equivalent(self, other: Self) -> bool {
        iter::successors(Some(self), |pattern| {
            Some(pattern.rotated(Direction::Ascending))
        })
        .take(SEGMENT_COUNT)
        .any(|pattern| pattern == other)
    }
}

pub struct CircularRotationAnimator {
    tracks: [CircularRotationTrack; YargColorChannel::ALL.len()],
    pending_handoff_duration: Option<Duration>,
    last_cue: Option<u8>,
    last_reliable_step_duration: Option<Duration>,
}

pub struct RotationLayer {
    pub frame: Frame,
    pub smooth: bool,
    pub handoff: Option<Duration>,
}

#[derive(Clone, Copy)]
pub enum RotationPass<'a> {
    Lookahead,
    Playback(Option<&'a CircularRotationAnimator>),
}

impl CircularRotationAnimator {
    pub fn new(frame_interval: Duration) -> Self {
        Self {
            tracks: YargColorChannel::ALL
                .map(|channel| CircularRotationTrack::new(channel, frame_interval)),
            pending_handoff_duration: None,
            last_cue: None,
            last_reliable_step_duration: None,
        }
    }

    pub fn observe_snapshot(
        &mut self,
        snapshot: &Snapshot,
        observed_at: Instant,
        pass: RotationPass<'_>,
    ) {
        let lookahead = match pass {
            RotationPass::Lookahead => None,
            RotationPass::Playback(lookahead) => lookahead,
        };
        let pattern_context_changed = self
            .last_cue
            .is_some_and(|previous_cue| previous_cue != snapshot.extras.cue);
        self.last_cue = Some(snapshot.extras.cue);

        let smooth_mode = uses_direct_smooth_rotation(snapshot);
        if smooth_mode || pattern_context_changed {
            self.pending_handoff_duration = None;
        }
        let step_duration_hint = self
            .last_reliable_step_duration
            .or_else(|| lookahead.and_then(|lookahead| lookahead.last_reliable_step_duration));

        for (index, track) in self.tracks.iter_mut().enumerate() {
            let was_active = track.is_active();
            let pattern = circular_channel_pattern(snapshot, track.channel());
            let lookahead_hint =
                lookahead.and_then(|lookahead| lookahead.tracks[index].rotation_hint());
            track.observe_pattern(
                pattern,
                &CircularRotationObservation {
                    observed_at,
                    lookahead_hint,
                    smooth_mode,
                    pattern_context_changed,
                    step_duration_hint,
                },
            );

            if matches!(pass, RotationPass::Playback(_)) {
                track.log_transition(was_active);
            }

            if !smooth_mode
                && !was_active
                && track.is_active()
                && let Some(step_duration) = track.step_duration()
            {
                let duration = step_duration.saturating_mul(ROTATION_HANDOFF_STEPS);
                self.pending_handoff_duration = self.pending_handoff_duration.max(Some(duration));
            }
        }

        self.last_reliable_step_duration = self
            .tracks
            .iter()
            .filter_map(CircularRotationTrack::reliable_step_duration)
            .max()
            .or(self.last_reliable_step_duration);
    }

    fn is_active(&self) -> bool {
        self.tracks.iter().any(CircularRotationTrack::is_active)
    }

    pub fn frame_needed(&self) -> bool {
        self.tracks.iter().any(CircularRotationTrack::frame_needed)
    }

    pub fn render_frame(
        &mut self,
        snapshot: &Snapshot,
        layout: LedLayout,
        now: Instant,
    ) -> Option<RotationLayer> {
        let handoff = self.pending_handoff_duration.take();

        if !self.is_active() {
            return None;
        }

        for track in &mut self.tracks {
            track.clear_completed_transition(now);
        }

        let additive = self
            .tracks
            .iter()
            .map(|track| {
                track
                    .render_layer(layout.pixel_count(), now)
                    .unwrap_or_else(|| stagekit_channel_frame(snapshot, layout, track.channel()))
            })
            .reduce(|mut sum, layer| {
                sum.zip_apply(&layer, Rgb::add);
                sum
            })?;

        // Dimmers are fixed per-zone levels, so they don't move with the lights.
        let dimmer_levels = layout.zone_pixels(&snapshot.zones, |zone| zone.dimmer_level());

        let frame = additive
            .as_slice()
            .iter()
            .zip(dimmer_levels)
            .map(|(&color, dimmer_level)| tone_map_additive_rgb(color) * dimmer_level)
            .collect();

        Some(RotationLayer {
            frame,
            smooth: uses_direct_smooth_rotation(snapshot),
            handoff,
        })
    }
}

fn uses_direct_smooth_rotation(snapshot: &Snapshot) -> bool {
    snapshot.extras.cue() == Some(Cue::Menu)
}

fn circular_channel_pattern(
    snapshot: &Snapshot,
    channel: YargColorChannel,
) -> Option<CircularChannelPattern> {
    if snapshot.extras.strobe_mode().is_some() {
        return None;
    }

    let colors = snapshot.zones.map(|zone| channel.contribution(&zone));

    colors
        .iter()
        .copied()
        .any(Rgb::is_on)
        .then_some(CircularChannelPattern { colors })
}
