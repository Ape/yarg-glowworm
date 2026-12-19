use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use anyhow::{Result, bail};
use clap::{ArgAction, Parser, builder::RangedU64ValueParser, value_parser};
use sacn::packet::{
    ACN_SDT_MULTICAST_PORT, E131_MAX_MULTICAST_UNIVERSE, E131_MIN_MULTICAST_UNIVERSE,
};
use yarg_glowworm::{Config, GLOWWORM_MAX_LEDS, RunMode, run_bridge};

const GLOWWORM_HTTP_PORT: u16 = 80;

#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    #[arg(
        long = "glowworm",
        value_name = "IP[:PORT]",
        value_parser = parse_socket_addr::<4210>,
        help = "Glow Worm device address. Default port: 4210."
    )]
    glowworm_addr: SocketAddr,

    #[arg(
        long = "glowworm-http",
        value_name = "IP[:PORT]",
        value_parser = parse_socket_addr::<GLOWWORM_HTTP_PORT>,
        help = "Glow Worm web control address. Default: --glowworm IP on port 80."
    )]
    glowworm_http_addr: Option<SocketAddr>,

    #[arg(
        long = "no-glowworm-control",
        action = ArgAction::SetFalse,
        help = "Do not request ON/Bias light mode over the Glow Worm web interface."
    )]
    glowworm_control: bool,

    #[arg(
        long = "leds",
        value_name = "COUNT",
        value_parser = RangedU64ValueParser::<usize>::new().range(1_u64..=GLOWWORM_MAX_LEDS as u64),
        help = "Number of LEDs controlled by the firmware."
    )]
    led_count: usize,

    #[arg(
        long,
        alias = "first-universe",
        value_name = "N",
        default_value_t = E131_MIN_MULTICAST_UNIVERSE,
        value_parser = value_parser!(u16)
            .range(i64::from(E131_MIN_MULTICAST_UNIVERSE)..=i64::from(E131_MAX_MULTICAST_UNIVERSE)),
        help = "sACN universe to map from."
    )]
    universe: u16,

    #[arg(
        long,
        value_name = "0..255",
        default_value_t = 255_u8,
        help = "Glow Worm stream brightness."
    )]
    brightness: u8,

    #[arg(
        long,
        value_name = "1..240",
        default_value_t = 44_u32,
        value_parser = value_parser!(u32).range(1..=240),
        help = "Maximum output frames per second."
    )]
    fps: u32,

    #[arg(
        long,
        value_name = "COUNT",
        default_value_t = 1_usize,
        value_parser = RangedU64ValueParser::<usize>::new().range(1_u64..),
        help = "Output frames per strobe flash."
    )]
    strobe_frames: usize,

    #[arg(
        long = "delay-ms",
        value_name = "MS",
        default_value_t = 0,
        help = "Delay YARG zone effects and beat sync."
    )]
    delay_ms: u64,

    #[arg(
        long,
        value_name = "IP[:PORT]",
        default_value_t = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), ACN_SDT_MULTICAST_PORT),
        value_parser = parse_socket_addr::<ACN_SDT_MULTICAST_PORT>,
        help = "Local sACN bind/interface address."
    )]
    sacn_bind: SocketAddr,

    #[arg(
        long,
        value_name = "IP[:PORT]",
        default_value_t = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0),
        value_parser = parse_socket_addr::<0>,
        help = "Local UDP sender bind address."
    )]
    output_bind: SocketAddr,

    #[arg(
        long = "unicast-only",
        action = ArgAction::SetFalse,
        help = "Do not join sACN multicast groups; receive unicast only."
    )]
    multicast: bool,

    #[arg(
        long = "process-preview",
        help = "Process sACN packets marked as preview data."
    )]
    process_preview_data: bool,

    #[arg(
        long,
        conflicts_with = "test_strobe",
        help = "Ignore sACN and cycle one white LED per output frame."
    )]
    test_leds: bool,

    #[arg(long, help = "Ignore sACN and flash all LEDs using --strobe-frames.")]
    test_strobe: bool,

    #[arg(
        long,
        help = "Log setup details, ignored data, and logical mapping changes."
    )]
    verbose: bool,
}

impl Cli {
    fn into_config(self) -> Config {
        let glowworm_http_addr = self
            .glowworm_http_addr
            .unwrap_or_else(|| SocketAddr::new(self.glowworm_addr.ip(), GLOWWORM_HTTP_PORT));
        let mode = if self.test_leds {
            RunMode::LedTest
        } else if self.test_strobe {
            RunMode::StrobeTest
        } else {
            RunMode::Bridge
        };
        Config {
            glowworm_addr: self.glowworm_addr,
            glowworm_http_addr,
            glowworm_control: self.glowworm_control,
            led_count: self.led_count,
            universe: self.universe,
            brightness: self.brightness,
            fps: self.fps,
            strobe_frames: self.strobe_frames,
            effect_delay: Duration::from_millis(self.delay_ms),
            sacn_bind: self.sacn_bind,
            output_bind: self.output_bind,
            multicast: self.multicast,
            process_preview_data: self.process_preview_data,
            mode,
        }
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let filter = if cli.verbose {
        "yarg_glowworm=debug"
    } else {
        "yarg_glowworm=info"
    };
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(filter))
        .format_timestamp(None)
        .format_target(false)
        .init();

    let config = cli.into_config();

    run_bridge(&config)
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
