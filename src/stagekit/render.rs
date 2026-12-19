use crate::color::Rgb;
use crate::frame::Frame;

use super::model::{DmxRgby, LedLayout, Snapshot, Zone};

impl Zone {
    pub fn color(self) -> Rgb {
        render_rgb(self.dimmer, self.channels)
    }
}

pub fn render_snapshot(snapshot: &Snapshot, layout: LedLayout) -> Frame {
    layout
        .zone_pixels(&snapshot.zones, |zone| zone.color())
        .collect()
}

pub fn render_rgb(dimmer: u8, channels: DmxRgby) -> Rgb {
    let max = f32::from(u8::MAX);
    let additive = Rgb::new(
        (f32::from(channels.red) + f32::from(channels.yellow)) / max,
        (f32::from(channels.green) + f32::from(channels.yellow) * 4.0 / 5.0) / max,
        f32::from(channels.blue) / max,
    );

    tone_map_additive_rgb(additive) * (f32::from(dimmer) / max)
}

pub fn tone_map_additive_rgb(additive: Rgb) -> Rgb {
    let peak = additive.max_channel();

    additive.map(|channel| tone_map_additive(channel, peak))
}

fn tone_map_additive(value: f32, peak: f32) -> f32 {
    if peak <= 1.0 {
        value
    } else {
        value * (1.0 + peak) / (peak * (1.0 + value))
    }
}
