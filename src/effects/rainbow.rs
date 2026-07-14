use std::time::{Duration, Instant};

use palette::{FromColor, Hsv, Srgb};

use crate::color::Rgb;
use crate::frame::Frame;
use crate::stagekit::{Cue, DmxRgby, LedLayout, Snapshot};

use super::animation::{active_progress, smoothstep};
use super::beat::BeatTracker;
use super::smoothing::OutputSmoother;

const DEFAULT_BEAT_PERIOD: Duration = Duration::from_millis(500);
const MIN_KICK_IMPACT_DURATION: Duration = Duration::from_millis(180);
const MAX_KICK_IMPACT_DURATION: Duration = Duration::from_millis(450);
const OUTPUT_RISE_SMOOTHING: Duration = Duration::from_millis(18);
const OUTPUT_FALL_SMOOTHING: Duration = Duration::from_millis(75);
const OUTPUT_LINEARIZATION_COMPENSATION: f32 = 0.5;
const RAINBOW_CYCLE_BEATS: f32 = 4.0;
const ORBIT_CYCLE_BEATS: f32 = 48.0;
const PRISM_BAND_COUNT: usize = 4;

#[derive(Debug, Default)]
pub struct RainbowAnimator {
    active_since: Option<Instant>,
    last_beatline: u8,
    beat: BeatTracker,
    motion_anchor_at: Option<Instant>,
    motion_anchor_beats: f32,
    beat_started_at: Option<Instant>,
    beat_strength: f32,
    kick_signal_was_active: bool,
    kick_started_at: Option<Instant>,
    kick_count: u64,
    smoother: OutputSmoother,
}

impl RainbowAnimator {
    pub fn observe_snapshot(&mut self, snapshot: &Snapshot, now: Instant, verbose: bool) {
        if !uses_rainbow(snapshot) {
            if self.active_since.is_some() && verbose {
                eprintln!("rainbow: returning to YARG zone colors");
            }
            *self = Self::default();
            return;
        }

        if self.active_since.is_none() {
            self.active_since = Some(now);
            self.motion_anchor_at = Some(now);
            if verbose {
                eprintln!(
                    "rainbow: replacing solid green sections with a beat-reactive rotating rainbow and kick bloom"
                );
            }
        }

        let beatline = snapshot.extras.beatline;
        if beatline != 0 && beatline != self.last_beatline {
            self.observe_beat(now);
            self.beat_started_at = Some(now);
            self.beat_strength = if beatline == 1 { 1.0 } else { 0.72 };
        }
        self.last_beatline = beatline;

        let kick_signal_active = is_kick_drum_signal(snapshot);
        if kick_signal_active && !self.kick_signal_was_active {
            self.kick_started_at = Some(now);
            self.kick_count = self.kick_count.saturating_add(1);
        }
        self.kick_signal_was_active = kick_signal_active;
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
        self.active_since?;
        if !uses_rainbow(snapshot) {
            return None;
        }

        let beat_period = self.beat.period().unwrap_or(DEFAULT_BEAT_PERIOD);
        let musical_beats = self.motion_beats(now, beat_period);
        let rainbow_phase = (musical_beats / RAINBOW_CYCLE_BEATS).rem_euclid(1.0);
        let orbit_phase = (musical_beats / ORBIT_CYCLE_BEATS).rem_euclid(1.0);
        let beat_pulse = self.beat_pulse(now, beat_period);
        let kick_duration = beat_period
            .mul_f32(0.65)
            .clamp(MIN_KICK_IMPACT_DURATION, MAX_KICK_IMPACT_DURATION);
        let kick_progress = active_progress(self.kick_started_at, now, kick_duration);
        let mut source_levels = vec![0.0; layout.pixel_count()];

        for (segment, zone) in snapshot.zones.iter().enumerate() {
            let level = zone.output.max_channel();
            source_levels[layout.zone_range(segment)].fill(level);
        }

        let target = source_levels
            .into_iter()
            .enumerate()
            .map(|(led, source_level)| {
                let position = (led as f32 + 0.5) / layout.pixel_count().max(1) as f32;
                let spatial_hue = (rainbow_phase + position).rem_euclid(1.0);
                let mut prism_band: f32 = 0.0;
                for index in 0..PRISM_BAND_COUNT {
                    let offset = index as f32 / PRISM_BAND_COUNT as f32;
                    let center = (orbit_phase + offset).rem_euclid(1.0);
                    let distance = signed_circular_offset(position, center).abs();
                    prism_band = prism_band.max(soft_falloff(distance, 0.025, 0.13));
                }

                let base_color = rainbow_rgb(spatial_hue, 1.0, 1.0);
                let beat_brightness = beat_pulse * self.beat_strength;
                let light_level =
                    0.06 + prism_band * 0.52 + beat_brightness * (0.06 + prism_band * 0.32);
                let mut color = base_color.scale(light_level);

                if let Some(progress) = kick_progress {
                    color = apply_kick_bloom(color, position, progress);
                }

                color
                    .scale(source_level)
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

    fn observe_beat(&mut self, now: Instant) {
        let current_period = self.beat.period().unwrap_or(DEFAULT_BEAT_PERIOD);
        let current_motion_beats = self.motion_beats(now, current_period);

        self.beat.observe(now, Some(DEFAULT_BEAT_PERIOD));

        self.motion_anchor_at = Some(now);
        self.motion_anchor_beats = current_motion_beats;
    }

    fn motion_beats(&self, now: Instant, beat_period: Duration) -> f32 {
        let Some(anchor_at) = self.motion_anchor_at else {
            return self.motion_anchor_beats;
        };

        self.motion_anchor_beats
            + now.saturating_duration_since(anchor_at).as_secs_f32() / beat_period.as_secs_f32()
    }

    fn beat_pulse(&self, now: Instant, beat_period: Duration) -> f32 {
        let duration = beat_period.mul_f32(0.92).max(Duration::from_millis(180));
        let Some(progress) = active_progress(self.beat_started_at, now, duration) else {
            return 0.0;
        };

        if progress < 0.16 {
            smoothstep(progress / 0.16)
        } else if progress < 0.32 {
            1.0
        } else {
            1.0 - smoothstep((progress - 0.32) / 0.68)
        }
    }
}

fn uses_rainbow(snapshot: &Snapshot) -> bool {
    matches!(
        snapshot.extras.cue(),
        Some(Cue::Intro | Cue::Verse | Cue::Chorus | Cue::Silhouettes | Cue::SilhouettesSpotlight)
    ) && is_rainbow_source(snapshot)
}

fn is_rainbow_source(snapshot: &Snapshot) -> bool {
    is_solid_green_section(snapshot) || is_kick_drum_signal(snapshot)
}

fn is_solid_green_section(snapshot: &Snapshot) -> bool {
    snapshot.uniform_active_dimmer().is_some()
        && snapshot.all_zones_have_channels(DmxRgby::new(0, u8::MAX, 0, 0))
}

fn is_kick_drum_signal(snapshot: &Snapshot) -> bool {
    snapshot.uniform_active_dimmer().is_some()
        && snapshot.all_zones_have_channels(DmxRgby::new(0, u8::MAX, u8::MAX, 0))
}

fn soft_falloff(distance: f32, inner_radius: f32, outer_radius: f32) -> f32 {
    if distance <= inner_radius {
        return 1.0;
    }
    if distance >= outer_radius {
        return 0.0;
    }

    let progress = (distance - inner_radius) / (outer_radius - inner_radius);
    let smooth = progress * progress * (3.0 - 2.0 * progress);
    1.0 - smooth
}

fn signed_circular_offset(position: f32, center: f32) -> f32 {
    (position - center + 0.5).rem_euclid(1.0) - 0.5
}

fn apply_kick_bloom(color: Rgb, position: f32, progress: f32) -> Rgb {
    let distance = (position - 0.5).abs();
    let fade = (1.0 - smoothstep(progress)).powi(2);
    let glow = soft_falloff(distance, 0.02, 0.16);
    let core = soft_falloff(distance, 0.0, 0.055);
    let brightness = fade * (glow * 0.55 + core * 0.75);

    color.add_clamped(Rgb::WHITE.scale(brightness))
}

fn rainbow_rgb(hue: f32, saturation: f32, value: f32) -> Rgb {
    let hsv: Hsv = Hsv::new(hue.rem_euclid(1.0) * 360.0, saturation, value);
    let srgb: Srgb = FromColor::from_color(hsv);

    Rgb::from(srgb)
}
