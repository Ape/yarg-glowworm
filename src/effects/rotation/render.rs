use crate::color::Rgb;
use crate::frame::Frame;
use crate::stagekit::{LedLayout, SEGMENT_COUNT, Snapshot};

use super::{CircularChannelPattern, YargColorChannel};

pub fn stagekit_channel_frame(
    snapshot: &Snapshot,
    layout: LedLayout,
    channel: YargColorChannel,
) -> Frame {
    let mut frame = Frame::black(layout.pixel_count());

    for (segment, zone) in snapshot.zones.iter().enumerate() {
        frame.fill(layout.zone_range(segment), channel.contribution(zone));
    }

    frame
}

pub fn circular_rotation_pattern_frame(
    led_count: usize,
    phase: f64,
    pattern: CircularChannelPattern,
) -> Frame {
    let mut frame = Frame::black(led_count);

    for (zone, color) in pattern.colors.into_iter().enumerate() {
        if !color.is_on() {
            continue;
        }

        let layer = circular_rotation_light_frame(led_count, zone as f64 + phase, color);
        for (rgb, layer_rgb) in frame.as_mut_slice().iter_mut().zip(layer.into_pixels()) {
            *rgb = rgb.max(layer_rgb);
        }
    }

    frame
}

fn circular_rotation_light_frame(led_count: usize, phase: f64, color: Rgb) -> Frame {
    let start = circular_zone_boundary(phase, led_count);
    let end = circular_zone_boundary(phase + 1.0, led_count);
    let circle_length = led_count as f64;
    let normalized_start = start.rem_euclid(circle_length);
    let normalized_end = normalized_start + (end - start);

    (0..led_count)
        .map(|led| {
            let pixel_start = led as f64;
            let coverage = interval_overlap(
                pixel_start,
                pixel_start + 1.0,
                normalized_start,
                normalized_end,
            ) + interval_overlap(
                pixel_start + circle_length,
                pixel_start + circle_length + 1.0,
                normalized_start,
                normalized_end,
            );

            color.scale(coverage.clamp(0.0, 1.0) as f32)
        })
        .collect()
}

fn circular_zone_boundary(phase: f64, led_count: usize) -> f64 {
    let zone = phase.floor() as i64;
    let fraction = phase - zone as f64;
    let start = circular_zone_boundary_at(zone, led_count) as f64;
    let end = circular_zone_boundary_at(zone + 1, led_count) as f64;

    start + (end - start) * fraction
}

fn circular_zone_boundary_at(zone: i64, led_count: usize) -> i64 {
    let segment_count = SEGMENT_COUNT as i64;
    let turns = zone.div_euclid(segment_count);
    let segment = zone.rem_euclid(segment_count) as usize;

    turns * led_count as i64 + (segment * led_count / SEGMENT_COUNT) as i64
}

fn interval_overlap(a_start: f64, a_end: f64, b_start: f64, b_end: f64) -> f64 {
    (a_end.min(b_end) - a_start.max(b_start)).max(0.0)
}
