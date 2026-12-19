use strum::{FromRepr, IntoStaticStr};

use super::decode::{ExtraChannel, ZoneChannel};
use super::model::{Cue, Extras, SEGMENT_COUNT, Snapshot, StrobeMode, Zone};

pub fn log_mapping(universe: u16, led_count: usize) {
    log::debug!("mapping: universe {universe}, {SEGMENT_COUNT} zones across {led_count} LEDs");

    for segment in 0..SEGMENT_COUNT {
        log::debug!(
            "zone {}: channels dim={} red={} green={} blue={} yellow={} fog={} strobe={}",
            segment + 1,
            ZoneChannel::Dimmer.number(segment),
            ZoneChannel::Red.number(segment),
            ZoneChannel::Green.number(segment),
            ZoneChannel::Blue.number(segment),
            ZoneChannel::Yellow.number(segment),
            ZoneChannel::Fog.number(segment),
            ZoneChannel::Strobe.number(segment)
        );
    }

    log::debug!(
        "extra channels: cue={} keyframe={} beatline={} bonus={} post={} drums={} guitar={} bass={} keys={}",
        ExtraChannel::Cue.number(),
        ExtraChannel::Keyframe.number(),
        ExtraChannel::Beatline.number(),
        ExtraChannel::BonusEffect.number(),
        ExtraChannel::PostProcessing.number(),
        ExtraChannel::Drums.number(),
        ExtraChannel::Guitar.number(),
        ExtraChannel::Bass.number(),
        ExtraChannel::Keys.number(),
    );
}

#[derive(Debug, Default)]
pub struct SnapshotLogger {
    previous: Option<Snapshot>,
}

impl SnapshotLogger {
    pub fn observe(&mut self, snapshot: &Snapshot) {
        if log::log_enabled!(log::Level::Debug) && self.previous.as_ref() != Some(snapshot) {
            log_snapshot(snapshot, self.previous.as_ref());
            self.previous = Some(*snapshot);
        }
    }
}

fn log_snapshot(snapshot: &Snapshot, previous: Option<&Snapshot>) {
    if previous.is_none_or(|previous| previous.extras != snapshot.extras) {
        log_extras(&snapshot.extras);
    }

    for (index, zone) in snapshot.zones.iter().enumerate() {
        if previous.is_none_or(|previous| previous.zones[index] != *zone) {
            log_zone(index, zone);
        }
    }
}

fn log_extras(extras: &Extras) {
    log::debug!(
        "extras: cue={} keyframe={} beatline={} bonus={} post={} instruments drums={} guitar={} bass={} keys={}",
        named_value(extras.cue, Cue::from_repr),
        named_value(extras.keyframe, YargKeyframe::from_repr),
        named_value(extras.beatline, YargBeatline::from_repr),
        named_value(extras.bonus_effect, YargBonusEffect::from_repr),
        named_value(extras.post_processing, YargPostProcessing::from_repr),
        extras.drums,
        extras.guitar,
        extras.bass,
        extras.keys
    );
}

fn log_zone(index: usize, zone: &Zone) {
    log::debug!(
        "zone {}: dim={} red={} green={} blue={} yellow={} fog={} strobe={}",
        index + 1,
        zone.dimmer,
        zone.channels.red,
        zone.channels.green,
        zone.channels.blue,
        zone.channels.yellow,
        named_value(zone.fog, YargOnOff::from_repr),
        named_strobe_value(zone.strobe)
    );
}

fn named_value<T: Into<&'static str>>(value: u8, from_repr: fn(u8) -> Option<T>) -> String {
    let name = from_repr(value).map_or("Unknown", Into::into);
    format!("{value}({name})")
}

fn named_strobe_value(value: u8) -> String {
    match value {
        0 => "0(Off)".into(),
        value => named_value(value, StrobeMode::from_repr),
    }
}

#[derive(FromRepr, IntoStaticStr)]
#[repr(u8)]
enum YargOnOff {
    Off = 0,
    On = 255,
}

#[derive(FromRepr, IntoStaticStr)]
#[repr(u8)]
enum YargKeyframe {
    Off = 0,
    KeyframeNext = 3,
    KeyframePrevious = 13,
    KeyframeFirst = 23,
}

#[derive(FromRepr, IntoStaticStr)]
#[repr(u8)]
enum YargBeatline {
    Off = 0,
    Measure = 1,
    Strong = 11,
}

#[derive(FromRepr, IntoStaticStr)]
#[repr(u8)]
enum YargBonusEffect {
    Off = 0,
    BonusEffect = 2,
}

#[derive(FromRepr, IntoStaticStr)]
#[repr(u8)]
enum YargPostProcessing {
    Default = 0,
    Bloom = 4,
    Bright = 14,
    Contrast = 24,
    Mirror = 34,
    PhotoNegative = 44,
    Posterize = 54,
    BlackAndWhite = 64,
    SepiaTone = 74,
    SilverTone = 84,
    ChoppyBlackAndWhite = 94,
    PhotoNegativeRedAndBlack = 104,
    PolarizedBlackAndWhite = 114,
    PolarizedRedAndBlue = 124,
    DesaturatedRed = 134,
    DesaturatedBlue = 144,
    ContrastRed = 154,
    ContrastGreen = 164,
    ContrastBlue = 174,
    GrainyFilm = 184,
    GrainyChromaticAbberation = 194,
    Scanlines = 204,
    ScanlinesBlackAndWhite = 214,
    ScanlinesBlue = 224,
    ScanlinesSecurity = 234,
    Trails = 244,
    TrailsLong = 252,
    TrailsDesaturated = 253,
    TrailsFlickery = 254,
    TrailsSpacey = 255,
}
