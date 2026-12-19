use crate::color::Rgb;
use crate::frame::Frame;

use super::model::{DmxRgby, LedLayout, Snapshot, Zone};

impl Zone {
    pub fn color(self) -> Rgb {
        render_rgb(self.dimmer, self.channels)
    }

    pub fn dimmer_level(self) -> f32 {
        dimmer_level(self.dimmer)
    }
}

pub fn render_snapshot(snapshot: &Snapshot, layout: LedLayout) -> Frame {
    layout
        .zone_pixels(&snapshot.zones, |zone| zone.color())
        .collect()
}

pub fn render_rgb(dimmer: u8, channels: DmxRgby) -> Rgb {
    tone_map_additive_rgb(additive_rgb(channels)) * dimmer_level(dimmer)
}

pub fn additive_rgb(channels: DmxRgby) -> Rgb {
    let max = f32::from(u8::MAX);

    Rgb::new(
        (f32::from(channels.red) + f32::from(channels.yellow)) / max,
        (f32::from(channels.green) + f32::from(channels.yellow) * 4.0 / 5.0) / max,
        f32::from(channels.blue) / max,
    )
}

fn dimmer_level(dimmer: u8) -> f32 {
    f32::from(dimmer) / f32::from(u8::MAX)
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
