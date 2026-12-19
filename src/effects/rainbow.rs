use std::time::{Duration, Instant};

use palette::{FromColor, Hsv, Srgb};

use crate::color::Rgb;
use crate::frame::Frame;
use crate::stagekit::{Beatline, Cue, DmxRgby, LedLayout, Snapshot, render_snapshot};

use super::animation::{RisingEdge, Transition, smoothstep, smoothstep_between};
use super::beat::BeatObservation;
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

pub struct RainbowAnimator {
    beat_period: Duration,
    motion_anchor_at: Instant,
    motion_anchor_beats: f32,
    beat: Option<Transition>,
    beat_strength: f32,
    kick_signal: RisingEdge,
    kick: Option<Transition>,
    smoother: OutputSmoother,
}

impl RainbowAnimator {
    pub fn new(beat_period: Option<Duration>, now: Instant) -> Self {
        Self {
            beat_period: beat_period.unwrap_or(DEFAULT_BEAT_PERIOD),
            motion_anchor_at: now,
            motion_anchor_beats: 0.0,
            beat: None,
            beat_strength: 0.0,
            kick_signal: RisingEdge::default(),
            kick: None,
            smoother: OutputSmoother::new(OUTPUT_RISE_SMOOTHING, OUTPUT_FALL_SMOOTHING),
        }
    }

    pub fn observe_snapshot(&mut self, snapshot: &Snapshot, beat: BeatObservation, now: Instant) {
        if beat.started {
            self.set_beat_period(beat.period.unwrap_or(DEFAULT_BEAT_PERIOD), now);
            self.beat = Some(Transition::new(now, self.beat_pulse_duration()));

            self.beat_strength = if snapshot.extras.beatline() == Some(Beatline::Measure) {
                1.0
            } else {
                0.72
            };
        }

        if self.kick_signal.observe(is_kick_drum_signal(snapshot)) {
            self.kick = Some(Transition::new(now, self.kick_duration()));
        }
    }

    pub fn render_frame(&mut self, snapshot: &Snapshot, layout: LedLayout, now: Instant) -> Frame {
        let musical_beats = self.motion_beats(now);
        let rainbow_phase = (musical_beats / RAINBOW_CYCLE_BEATS).rem_euclid(1.0);
        let orbit_phase = (musical_beats / ORBIT_CYCLE_BEATS).rem_euclid(1.0);
        let beat_pulse = self.beat_pulse(now);
        let kick_progress = self.kick.and_then(|kick| kick.progress(now));

        let target = layout
            .zone_pixels(&snapshot.zones, |zone| zone.color().max_channel())
            .enumerate()
            .map(|(led, source_level)| {
                let position = layout.led_position(led);
                let spatial_hue = (rainbow_phase + position).rem_euclid(1.0);

                let prism_band = (0..PRISM_BAND_COUNT)
                    .map(|index| {
                        let center = orbit_phase + index as f32 / PRISM_BAND_COUNT as f32;
                        soft_falloff(circular_distance(position, center), 0.025, 0.13)
                    })
                    .fold(0.0, f32::max);

                let base_color = rainbow_rgb(spatial_hue);
                let beat_brightness = beat_pulse * self.beat_strength;

                let light_level =
                    0.06 + prism_band * 0.52 + beat_brightness * (0.06 + prism_band * 0.32);

                let mut color = base_color * light_level;

                if let Some(progress) = kick_progress {
                    color = apply_kick_bloom(color, position, progress);
                }

                (color * source_level).compensate_for_led_output(OUTPUT_LINEARIZATION_COMPENSATION)
            })
            .collect::<Frame>();

        self.smoother
            .render(&target, now, || render_snapshot(snapshot, layout))
    }

    fn set_beat_period(&mut self, beat_period: Duration, now: Instant) {
        self.motion_anchor_beats = self.motion_beats(now);
        self.motion_anchor_at = now;
        self.beat_period = beat_period;
    }

    fn motion_beats(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.motion_anchor_at);
        self.motion_anchor_beats + elapsed.div_duration_f32(self.beat_period)
    }

    fn beat_pulse_duration(&self) -> Duration {
        self.beat_period
            .mul_f32(0.92)
            .max(Duration::from_millis(180))
    }

    fn kick_duration(&self) -> Duration {
        self.beat_period
            .mul_f32(0.65)
            .clamp(MIN_KICK_IMPACT_DURATION, MAX_KICK_IMPACT_DURATION)
    }

    fn beat_pulse(&self, now: Instant) -> f32 {
        let Some(progress) = self.beat.and_then(|beat| beat.progress(now)) else {
            return 0.0;
        };

        if progress < 0.32 {
            smoothstep_between(0.0, 0.16, progress)
        } else {
            1.0 - smoothstep_between(0.32, 1.0, progress)
        }
    }
}

pub fn uses_rainbow(snapshot: &Snapshot) -> bool {
    matches!(
        snapshot.extras.cue(),
        Some(Cue::Intro | Cue::Verse | Cue::Chorus | Cue::Silhouettes | Cue::SilhouettesSpotlight)
    ) && is_rainbow_source(snapshot)
}

fn is_rainbow_source(snapshot: &Snapshot) -> bool {
    is_solid_green_section(snapshot) || is_kick_drum_signal(snapshot)
}

fn is_solid_green_section(snapshot: &Snapshot) -> bool {
    snapshot.has_uniform_active_dimmer()
        && snapshot.all_zones_have_channels(DmxRgby::new(0, u8::MAX, 0, 0))
}

fn is_kick_drum_signal(snapshot: &Snapshot) -> bool {
    snapshot.has_uniform_active_dimmer()
        && snapshot.all_zones_have_channels(DmxRgby::new(0, u8::MAX, u8::MAX, 0))
}

fn soft_falloff(distance: f32, inner_radius: f32, outer_radius: f32) -> f32 {
    1.0 - smoothstep_between(inner_radius, outer_radius, distance)
}

fn circular_distance(position: f32, center: f32) -> f32 {
    ((position - center + 0.5).rem_euclid(1.0) - 0.5).abs()
}

fn apply_kick_bloom(color: Rgb, position: f32, progress: f32) -> Rgb {
    let distance = (position - 0.5).abs();
    let fade = (1.0 - smoothstep(progress)).powi(2);
    let glow = soft_falloff(distance, 0.02, 0.16);
    let core = soft_falloff(distance, 0.0, 0.055);
    let brightness = fade * (glow * 0.55 + core * 0.75);

    color.add_clamped(Rgb::WHITE * brightness)
}

fn rainbow_rgb(hue: f32) -> Rgb {
    let hsv: Hsv = Hsv::new(hue * 360.0, 1.0, 1.0);
    let srgb: Srgb = FromColor::from_color(hsv);

    Rgb::from(srgb)
}
