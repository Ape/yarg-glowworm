use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::num::ParseIntError;
use std::time::Duration;

use anyhow::{Result, bail};
use clap::{ArgAction, Parser, builder::RangedU64ValueParser, value_parser};
use sacn::packet::{
    ACN_SDT_MULTICAST_PORT, E131_MAX_MULTICAST_UNIVERSE, E131_MIN_MULTICAST_UNIVERSE,
};

use crate::glowworm::GLOWWORM_MAX_LEDS;

const GLOWWORM_HTTP_PORT: u16 = 80;
const MAX_FPS: u32 = 240;

#[derive(Parser)]
#[command(version, about)]
pub struct Config {
    /// Glow Worm device address. Default port: 4210.
    #[arg(long = "glowworm", value_name = "IP[:PORT]", value_parser = parse_socket_addr::<4210>)]
    pub glowworm_addr: SocketAddr,

    /// Glow Worm web control address. Default: --glowworm IP on port 80.
    #[arg(
        long = "glowworm-http",
        value_name = "IP[:PORT]",
        value_parser = parse_socket_addr::<GLOWWORM_HTTP_PORT>
    )]
    glowworm_http_addr: Option<SocketAddr>,

    /// Do not request ON/Bias light mode over the Glow Worm web interface.
    #[arg(long = "no-glowworm-control", action = ArgAction::SetFalse)]
    pub glowworm_control: bool,

    /// Number of LEDs controlled by the firmware.
    #[arg(
        long = "leds",
        value_name = "COUNT",
        value_parser = RangedU64ValueParser::<usize>::new().range(1..=GLOWWORM_MAX_LEDS as u64)
    )]
    pub led_count: usize,

    /// sACN universe to map from.
    #[arg(
        long,
        alias = "first-universe",
        value_name = "N",
        default_value_t = E131_MIN_MULTICAST_UNIVERSE,
        value_parser = value_parser!(u16)
            .range(i64::from(E131_MIN_MULTICAST_UNIVERSE)..=i64::from(E131_MAX_MULTICAST_UNIVERSE))
    )]
    pub universe: u16,

    /// Glow Worm stream brightness.
    #[arg(long, value_name = "0..255", default_value_t = 255)]
    pub brightness: u8,

    /// Maximum output frames per second.
    #[arg(
        long,
        value_name = "1..240",
        default_value_t = 44,
        value_parser = value_parser!(u32).range(1..=i64::from(MAX_FPS))
    )]
    pub fps: u32,

    /// Output frames per strobe flash.
    #[arg(
        long,
        value_name = "COUNT",
        default_value_t = 1,
        value_parser = value_parser!(u32).range(1..)
    )]
    pub strobe_frames: u32,

    /// Delay YARG zone effects and beat sync.
    #[arg(long = "delay-ms", value_name = "MS", default_value = "0", value_parser = parse_millis)]
    pub effect_delay: Duration,

    /// Local sACN bind/interface address.
    #[arg(
        long,
        value_name = "IP[:PORT]",
        default_value_t = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), ACN_SDT_MULTICAST_PORT),
        value_parser = parse_socket_addr::<ACN_SDT_MULTICAST_PORT>
    )]
    pub sacn_bind: SocketAddr,

    /// Local UDP sender bind address.
    #[arg(
        long,
        value_name = "IP[:PORT]",
        default_value_t = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0),
        value_parser = parse_socket_addr::<0>
    )]
    pub output_bind: SocketAddr,

    /// Do not join sACN multicast groups; receive unicast only.
    #[arg(long = "unicast-only", action = ArgAction::SetFalse)]
    pub multicast: bool,

    /// Process sACN packets marked as preview data.
    #[arg(long = "process-preview")]
    pub process_preview_data: bool,

    /// Ignore sACN and cycle one white LED per output frame.
    #[arg(long, conflicts_with = "test_strobe")]
    test_leds: bool,

    /// Ignore sACN and flash all LEDs using --strobe-frames.
    #[arg(long)]
    test_strobe: bool,

    /// Log setup details, ignored data, and logical mapping changes.
    #[arg(long)]
    pub verbose: bool,
}

#[derive(Clone, Copy)]
pub enum TestPattern {
    Leds,
    Strobe,
}

impl Config {
    pub fn glowworm_http_addr(&self) -> SocketAddr {
        self.glowworm_http_addr
            .unwrap_or_else(|| SocketAddr::new(self.glowworm_addr.ip(), GLOWWORM_HTTP_PORT))
    }

    pub const fn test_pattern(&self) -> Option<TestPattern> {
        if self.test_leds {
            Some(TestPattern::Leds)
        } else if self.test_strobe {
            Some(TestPattern::Strobe)
        } else {
            None
        }
    }

    pub fn frame_interval(&self) -> Duration {
        Duration::from_secs(1) / self.fps
    }
}

fn parse_millis(value: &str) -> Result<Duration, ParseIntError> {
    value.parse().map(Duration::from_millis)
}

fn parse_socket_addr<const DEFAULT_PORT: u16>(value: &str) -> Result<SocketAddr> {
    if let Ok(addr) = value.parse::<SocketAddr>() {
        return Ok(addr);
    }

    if let Ok(ip) = value.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, DEFAULT_PORT));
    }

    bail!("`{value}` is not a valid IP address or socket address")
}
