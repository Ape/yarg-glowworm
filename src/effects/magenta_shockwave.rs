use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use crate::color::Rgb;
use crate::frame::Frame;
use crate::stagekit::{Cue, DmxRgby, LedLayout, Snapshot, render_rgb};

use super::animation::{active_progress, mix, smoothstep};
use super::smoothing::OutputSmoother;

const AMBIENT_CYCLE: Duration = Duration::from_secs(9);
const IMPACT_DURATION: Duration = Duration::from_millis(850);
const OUTPUT_RISE_SMOOTHING: Duration = Duration::from_millis(16);
const OUTPUT_FALL_SMOOTHING: Duration = Duration::from_millis(80);
const OUTPUT_LINEARIZATION_COMPENSATION: f32 = 0.3;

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
        let warm_base = render_rgb(
            u8::MAX,
            DmxRgby {
                red: u8::MAX,
                green: 0,
                blue: u8::MAX,
                yellow: u8::MAX,
            },
        );
        let magenta = render_rgb(
            u8::MAX,
            DmxRgby {
                red: u8::MAX,
                green: 0,
                blue: u8::MAX,
                yellow: 0,
            },
        );
        let crest_color = Rgb::from_u8(255, 220, 246);
        let mut dimmer_levels = vec![0.0; layout.pixel_count()];

        for (segment, zone) in snapshot.zones.iter().enumerate() {
            dimmer_levels[layout.zone_range(segment)]
                .fill(f32::from(zone.dimmer) / f32::from(u8::MAX));
        }

        let target = dimmer_levels
            .into_iter()
            .enumerate()
            .map(|(led, dimmer_level)| {
                let position = (led as f32 + 0.5) / layout.pixel_count().max(1) as f32;
                let primary_ribbon = 0.5 + 0.5 * (TAU * (position - motion_phase)).sin();
                let counter_ribbon =
                    0.5 + 0.5 * (TAU * (position * 2.0 + motion_phase * 0.63)).sin();
                let ambient_shape = primary_ribbon * 0.72 + counter_ribbon * 0.28;
                let ambient_warm_mix = 0.82 + ambient_shape * 0.16;
                let side_distance = position.min(1.0 - position);
                let side_mask = 1.0 - smoothstep(((side_distance - 0.25) / 0.17).clamp(0.0, 1.0));

                let base_warm_mix = if impact_signal_active {
                    ambient_warm_mix * (1.0 - side_mask)
                } else {
                    ambient_warm_mix
                };

                let (warm_mix, crest, impact_shadow) = if let Some(progress) = impact_progress {
                    let reach = smoothstep((progress / 0.68).min(1.0)) * 0.43;
                    let coverage =
                        1.0 - smoothstep(((side_distance - reach) / 0.045).clamp(0.0, 1.0));
                    let impact_coverage = coverage * side_mask;
                    let recovery = smoothstep(((progress - 0.74) / 0.26).clamp(0.0, 1.0));

                    let recovered_warm_mix = if impact_signal_active {
                        0.0
                    } else {
                        ambient_warm_mix * recovery
                    };
                    let warm_mix = mix(ambient_warm_mix, recovered_warm_mix, impact_coverage);

                    let crest_distance = (side_distance - reach).abs();
                    let crest_width = 0.022 + progress * 0.022;
                    let crest_envelope =
                        1.0 - smoothstep(((progress - 0.68) / 0.32).clamp(0.0, 1.0));
                    let crest = (1.0 - smoothstep((crest_distance / crest_width).min(1.0)))
                        * side_mask
                        * crest_envelope;

                    let shadow_envelope = if impact_signal_active {
                        1.0
                    } else {
                        1.0 - recovery
                    };
                    let impact_shadow = impact_coverage * shadow_envelope * 0.24;

                    (warm_mix, crest, impact_shadow)
                } else {
                    let impact_shadow = if impact_signal_active {
                        side_mask * 0.1
                    } else {
                        0.0
                    };

                    (base_warm_mix, 0.0, impact_shadow)
                };

                let color = magenta.blend(warm_base, warm_mix);
                let steady_impact_lobe = if impact_signal_active {
                    side_mask * (0.5 + 0.5 * (TAU * (position * 3.0 - motion_phase * 1.4)).sin())
                } else {
                    0.0
                };
                let brightness = 0.82 + ambient_shape * 0.15 + steady_impact_lobe * 0.12
                    - impact_shadow
                    + crest * 0.52;
                color
                    .blend(crest_color, crest * 0.94)
                    .scale(brightness * dimmer_level)
                    .compensate_for_led_output(OUTPUT_LINEARIZATION_COMPENSATION)
            })
            .collect::<Frame>();

        Some(self.smoother.render(
            target,
            now,
            OUTPUT_RISE_SMOOTHING,
            OUTPUT_FALL_SMOOTHING,
            |previous| {
                for (segment, zone) in snapshot.zones.iter().enumerate() {
                    previous.fill(layout.zone_range(segment), zone.output);
                }
            },
        ))
    }
}

fn uses_magenta_shockwave(snapshot: &Snapshot) -> bool {
    snapshot.extras.cue() == Some(Cue::Default)
        && (is_base_pattern(snapshot) || is_impact_signal(snapshot))
}

fn is_base_pattern(snapshot: &Snapshot) -> bool {
    has_exact_zone_colors(snapshot, u8::MAX)
}

fn is_impact_signal(snapshot: &Snapshot) -> bool {
    has_exact_zone_colors(snapshot, 0)
}

fn has_exact_zone_colors(snapshot: &Snapshot, yellow: u8) -> bool {
    snapshot.all_zones_have_channels(DmxRgby::new(u8::MAX, 0, u8::MAX, yellow))
}
