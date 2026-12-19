use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use crate::color::Rgb;
use crate::frame::Frame;
use crate::stagekit::{Cue, DmxRgby, LedLayout, Snapshot, render_rgb, render_snapshot};

use super::animation::{active_progress, mix, smoothstep_between};
use super::smoothing::OutputSmoother;

const AMBIENT_CYCLE: Duration = Duration::from_secs(9);
const IMPACT_DURATION: Duration = Duration::from_millis(850);
const OUTPUT_RISE_SMOOTHING: Duration = Duration::from_millis(16);
const OUTPUT_FALL_SMOOTHING: Duration = Duration::from_millis(80);
const OUTPUT_LINEARIZATION_COMPENSATION: f32 = 0.3;

const BASE_CHANNELS: DmxRgby = DmxRgby::new(u8::MAX, 0, u8::MAX, u8::MAX);
const IMPACT_CHANNELS: DmxRgby = DmxRgby::new(u8::MAX, 0, u8::MAX, 0);

// Distances from the strip ends, as fractions of the strip length.
const SIDE_CORE: f32 = 0.25;
const SIDE_EDGE: f32 = 0.42;
const WAVE_MAX_REACH: f32 = 0.43;
const WAVE_EDGE_WIDTH: f32 = 0.045;

const WAVE_ARRIVAL: f32 = 0.68;
const RECOVERY_START: f32 = 0.74;

#[derive(Debug, Default)]
pub struct MagentaShockwaveAnimator {
    active_since: Option<Instant>,
    impact_signal_was_active: bool,
    impact_started_at: Option<Instant>,
    smoother: OutputSmoother,
}

impl MagentaShockwaveAnimator {
    pub fn observe_snapshot(&mut self, snapshot: &Snapshot, now: Instant, verbose: bool) {
        if !uses_magenta_shockwave(snapshot) {
            if self.active_since.is_some() && verbose {
                eprintln!("magenta shockwave: returning to YARG zone colors");
            }
            *self = Self::default();
            return;
        }

        if self.active_since.is_none() {
            self.active_since = Some(now);
            if verbose {
                eprintln!(
                    "magenta shockwave: replacing the Default magenta/amber fill with subtle ribbons and paired side-impact waves"
                );
            }
        }

        let impact_signal_active = is_impact_signal(snapshot);
        if impact_signal_active && !self.impact_signal_was_active {
            self.impact_started_at = Some(now);
        }
        self.impact_signal_was_active = impact_signal_active;
    }

    pub const fn frame_needed(&self) -> bool {
        self.active_since.is_some()
    }

    pub fn render_frame(
        &mut self,
        snapshot: &Snapshot,
        layout: LedLayout,
        now: Instant,
    ) -> Option<Frame> {
        let active_since = self.active_since?;
        if !uses_magenta_shockwave(snapshot) {
            return None;
        }

        let motion_phase = (now.saturating_duration_since(active_since).as_secs_f32()
            / AMBIENT_CYCLE.as_secs_f32())
        .rem_euclid(1.0);

        let impact_progress = active_progress(self.impact_started_at, now, IMPACT_DURATION);
        let impact_signal_active = is_impact_signal(snapshot);
        let warm_base = render_rgb(u8::MAX, BASE_CHANNELS);
        let magenta = render_rgb(u8::MAX, IMPACT_CHANNELS);
        let crest_color = Rgb::from_u8(255, 220, 246);

        let target = layout
            .zone_pixels(&snapshot.zones, |zone| {
                f32::from(zone.dimmer) / f32::from(u8::MAX)
            })
            .enumerate()
            .map(|(led, dimmer_level)| {
                let position = (led as f32 + 0.5) / layout.pixel_count().max(1) as f32;
                let side_distance = position.min(1.0 - position);
                let side_mask = 1.0 - smoothstep_between(SIDE_CORE, SIDE_EDGE, side_distance);
                let ambient = ambient_shape(position, motion_phase);
                let ambient_warm_mix = 0.82 + ambient * 0.16;

                let impact = impact_progress.map_or_else(
                    || Impact::settled(ambient_warm_mix, side_mask, impact_signal_active),
                    |progress| {
                        Impact::wave(
                            progress,
                            ambient_warm_mix,
                            side_distance,
                            side_mask,
                            impact_signal_active,
                        )
                    },
                );

                let steady_lobe = if impact_signal_active {
                    side_mask * wave(position * 3.0 - motion_phase * 1.4)
                } else {
                    0.0
                };

                let brightness = 0.82 + ambient * 0.15 + steady_lobe * 0.12 - impact.shadow
                    + impact.crest * 0.52;

                let color = magenta
                    .blend(warm_base, impact.warm_mix)
                    .blend(crest_color, impact.crest * 0.94);

                (color * (brightness * dimmer_level))
                    .compensate_for_led_output(OUTPUT_LINEARIZATION_COMPENSATION)
            })
            .collect::<Frame>();

        Some(self.smoother.render(
            target,
            now,
            OUTPUT_RISE_SMOOTHING,
            OUTPUT_FALL_SMOOTHING,
            || render_snapshot(snapshot, layout),
        ))
    }
}

struct Impact {
    warm_mix: f32,
    crest: f32,
    shadow: f32,
}

impl Impact {
    fn settled(ambient_warm_mix: f32, side_mask: f32, signal_active: bool) -> Self {
        if signal_active {
            Self {
                warm_mix: ambient_warm_mix * (1.0 - side_mask),
                crest: 0.0,
                shadow: side_mask * 0.1,
            }
        } else {
            Self {
                warm_mix: ambient_warm_mix,
                crest: 0.0,
                shadow: 0.0,
            }
        }
    }

    fn wave(
        progress: f32,
        ambient_warm_mix: f32,
        side_distance: f32,
        side_mask: f32,
        signal_active: bool,
    ) -> Self {
        let reach = smoothstep_between(0.0, WAVE_ARRIVAL, progress) * WAVE_MAX_REACH;

        let coverage =
            side_mask * (1.0 - smoothstep_between(reach, reach + WAVE_EDGE_WIDTH, side_distance));

        // The covered area stays magenta for as long as the impact signal is held.
        let recovery = if signal_active {
            0.0
        } else {
            smoothstep_between(RECOVERY_START, 1.0, progress)
        };

        Self {
            warm_mix: mix(ambient_warm_mix, ambient_warm_mix * recovery, coverage),
            crest: side_mask * crest((side_distance - reach).abs(), progress),
            shadow: coverage * (1.0 - recovery) * 0.24,
        }
    }
}

fn crest(distance: f32, progress: f32) -> f32 {
    let width = 0.022 + progress * 0.022;
    let envelope = 1.0 - smoothstep_between(WAVE_ARRIVAL, 1.0, progress);

    (1.0 - smoothstep_between(0.0, width, distance)) * envelope
}

fn ambient_shape(position: f32, motion_phase: f32) -> f32 {
    let primary_ribbon = wave(position - motion_phase);
    let counter_ribbon = wave(position * 2.0 + motion_phase * 0.63);

    primary_ribbon * 0.72 + counter_ribbon * 0.28
}

fn wave(turns: f32) -> f32 {
    0.5 + 0.5 * (TAU * turns).sin()
}

fn uses_magenta_shockwave(snapshot: &Snapshot) -> bool {
    snapshot.extras.cue() == Some(Cue::Default)
        && (is_base_pattern(snapshot) || is_impact_signal(snapshot))
}

fn is_base_pattern(snapshot: &Snapshot) -> bool {
    snapshot.all_zones_have_channels(BASE_CHANNELS)
}

fn is_impact_signal(snapshot: &Snapshot) -> bool {
    snapshot.all_zones_have_channels(IMPACT_CHANNELS)
}
