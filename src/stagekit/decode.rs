use super::model::{DmxRgby, Extras, Snapshot, Zone};
use super::render::render_rgb;

const CHANNELS_PER_SEGMENT: usize = 8;

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub enum ZoneChannel {
    Dimmer = 0,
    Red = 1,
    Green = 2,
    Blue = 3,
    Yellow = 4,
    Fog = 5,
    Strobe = 6,
}

impl ZoneChannel {
    pub const fn number(self, segment: usize) -> usize {
        segment * CHANNELS_PER_SEGMENT + self as usize + 1
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub enum ExtraChannel {
    Cue = 8,
    Beatline = 14,
    BonusEffect = 15,
    Keyframe = 16,
    Drums = 22,
    PostProcessing = 23,
    Guitar = 24,
    Bass = 30,
    Keys = 32,
}

impl ExtraChannel {
    pub const fn number(self) -> usize {
        self as usize
    }
}

pub fn decode_snapshot(dmx: &[u8]) -> Snapshot {
    let zones = std::array::from_fn(|segment| {
        let channel = |channel: ZoneChannel| dmx_channel(dmx, channel.number(segment));
        let dimmer = channel(ZoneChannel::Dimmer);
        let channels = DmxRgby {
            red: channel(ZoneChannel::Red),
            green: channel(ZoneChannel::Green),
            blue: channel(ZoneChannel::Blue),
            yellow: channel(ZoneChannel::Yellow),
        };

        Zone {
            dimmer,
            channels,
            fog: channel(ZoneChannel::Fog),
            strobe: channel(ZoneChannel::Strobe),
            output: render_rgb(dimmer, channels),
        }
    });
    let channel = |channel: ExtraChannel| dmx_channel(dmx, channel.number());

    Snapshot {
        zones,
        extras: Extras {
            cue: channel(ExtraChannel::Cue),
            keyframe: channel(ExtraChannel::Keyframe),
            beatline: channel(ExtraChannel::Beatline),
            bonus_effect: channel(ExtraChannel::BonusEffect),
            post_processing: channel(ExtraChannel::PostProcessing),
            drums: channel(ExtraChannel::Drums),
            guitar: channel(ExtraChannel::Guitar),
            bass: channel(ExtraChannel::Bass),
            keys: channel(ExtraChannel::Keys),
        },
    }
}

fn dmx_channel(dmx: &[u8], channel: usize) -> u8 {
    dmx.get(channel).copied().unwrap_or(0)
}
