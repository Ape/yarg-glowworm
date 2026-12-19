use std::iter;
use std::ops::Range;

use strum::{Display, FromRepr, IntoStaticStr};

pub const SEGMENT_COUNT: usize = 8;

/// Raw RGBY channel values decoded from the YARG StageKit DMX mapping.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct DmxRgby {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub yellow: u8,
}

impl DmxRgby {
    pub const fn new(red: u8, green: u8, blue: u8, yellow: u8) -> Self {
        Self {
            red,
            green,
            blue,
            yellow,
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Zone {
    pub dimmer: u8,
    pub channels: DmxRgby,
    pub fog: u8,
    pub strobe: u8,
}

impl Zone {
    pub fn strobe_mode(self) -> Option<StrobeMode> {
        StrobeMode::from_repr(self.strobe)
    }

    pub const fn has_strobe_signal(self) -> bool {
        self.strobe != 0
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Extras {
    pub cue: u8,
    pub keyframe: u8,
    pub beatline: u8,
    pub bonus_effect: u8,
    pub post_processing: u8,
    pub drums: u8,
    pub guitar: u8,
    pub bass: u8,
    pub keys: u8,
}

impl Extras {
    pub fn cue(self) -> Option<Cue> {
        Cue::from_repr(self.cue)
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Snapshot {
    pub zones: [Zone; SEGMENT_COUNT],
    pub extras: Extras,
}

impl Snapshot {
    pub fn strongest_strobe_mode(&self) -> Option<StrobeMode> {
        self.zones
            .iter()
            .filter_map(|zone| zone.strobe_mode())
            .max()
    }

    pub fn has_strobe_signal(&self) -> bool {
        self.zones.iter().any(|zone| zone.has_strobe_signal())
    }

    pub fn all_zones_have_channels(&self, channels: DmxRgby) -> bool {
        self.zones.iter().all(|zone| zone.channels == channels)
    }

    pub fn has_uniform_active_dimmer(&self) -> bool {
        let dimmer = self.zones[0].dimmer;

        dimmer != 0 && self.zones.iter().all(|zone| zone.dimmer == dimmer)
    }
}

#[derive(Clone, Copy)]
pub struct LedLayout {
    pixel_count: usize,
}

impl LedLayout {
    pub const fn new(pixel_count: usize) -> Self {
        Self { pixel_count }
    }

    pub const fn pixel_count(self) -> usize {
        self.pixel_count
    }

    /// Center of the LED as a fraction of the strip length.
    pub fn led_position(self, led: usize) -> f32 {
        (led as f32 + 0.5) / self.pixel_count as f32
    }

    pub fn zone_range(self, segment: usize) -> Range<usize> {
        segment * self.pixel_count / SEGMENT_COUNT..(segment + 1) * self.pixel_count / SEGMENT_COUNT
    }

    pub fn zone_pixels<T: Clone>(
        self,
        zones: &[Zone; SEGMENT_COUNT],
        value: impl Fn(&Zone) -> T,
    ) -> impl Iterator<Item = T> {
        zones.iter().enumerate().flat_map(move |(segment, zone)| {
            iter::repeat_n(value(zone), self.zone_range(segment).len())
        })
    }
}

#[derive(Eq, FromRepr, IntoStaticStr, PartialEq)]
#[repr(u8)]
pub enum Cue {
    None = 0,
    Menu = 10,
    Score = 20,
    Intro = 30,
    Verse = 40,
    Chorus = 50,
    CoolLoop = 60,
    WarmLoop = 70,
    CoolManual = 80,
    WarmManual = 90,
    Dischord = 100,
    Stomp = 110,
    Default = 120,
    Harmony = 130,
    Frenzy = 140,
    Silhouettes = 150,
    SilhouettesSpotlight = 160,
    Searchlights = 170,
    Sweep = 180,
    BlackoutFast = 190,
    BlackoutSlow = 200,
    BlackoutSpotlight = 210,
    FlareSlow = 220,
    FlareFast = 230,
    BigRockEnding = 240,
}

#[derive(Clone, Copy, Display, Eq, FromRepr, IntoStaticStr, Ord, PartialEq, PartialOrd)]
#[repr(u8)]
pub enum StrobeMode {
    Slow = 64,
    Medium = 127,
    Fast = 191,
    Fastest = 255,
}

impl StrobeMode {
    pub const fn subdivisions(self) -> u32 {
        match self {
            Self::Slow => 4,
            Self::Medium => 6,
            Self::Fast => 8,
            Self::Fastest => 16,
        }
    }

    pub fn note_name(self) -> String {
        format!("{}th", self.subdivisions() * 4)
    }
}
