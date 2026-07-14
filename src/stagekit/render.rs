use crate::color::Rgb;
use crate::frame::Frame;

use super::decode::decode_snapshot;
use super::model::{DmxRgby, LedLayout, Snapshot};

pub fn dmx_to_leds(dmx: &[u8], led_count: usize) -> Vec<Rgb> {
    render_snapshot(&decode_snapshot(dmx), LedLayout::new(led_count)).into_pixels()
}

pub fn render_snapshot(snapshot: &Snapshot, layout: LedLayout) -> Frame {
    let mut frame = Frame::black(layout.pixel_count());

    for (segment, zone) in snapshot.zones.iter().enumerate() {
        frame.fill(layout.zone_range(segment), zone.output);
    }

    frame
}

pub fn apply_strobe(snapshot: &Snapshot, layout: LedLayout, frame: &mut Frame) {
    for (segment, zone) in snapshot.zones.iter().enumerate() {
        if zone.strobe_mode().is_some() {
            frame.fill(layout.zone_range(segment), Rgb::WHITE);
        }
    }
}

pub fn led_test_frame(led_count: usize, active_led: usize) -> Frame {
    let mut frame = Frame::black(led_count);
    frame.fill(active_led..active_led + 1, Rgb::WHITE);
    frame
}

pub fn strobe_test_frame(led_count: usize, flash: bool) -> Frame {
    Frame::solid(led_count, if flash { Rgb::WHITE } else { Rgb::BLACK })
}

pub fn render_rgb(dimmer: u8, channels: DmxRgby) -> Rgb {
    let max = f32::from(u8::MAX);
    let additive = [
        (f32::from(channels.red) + f32::from(channels.yellow)) / max,
        (f32::from(channels.green) + f32::from(channels.yellow) * 4.0 / 5.0) / max,
        f32::from(channels.blue) / max,
    ];

    tone_map_additive_rgb(additive).scale(f32::from(dimmer) / max)
}

pub fn tone_map_additive_rgb(additive: [f32; 3]) -> Rgb {
    let peak = additive[0].max(additive[1]).max(additive[2]);

    Rgb::from_array(additive).map(|channel| tone_map_additive(channel, peak))
}

fn tone_map_additive(value: f32, peak: f32) -> f32 {
    if peak <= 1.0 {
        value
    } else {
        value * (1.0 + peak) / (peak * (1.0 + value))
    }
}
