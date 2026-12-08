use std::net::SocketAddr;
use std::time::Duration;

use anyhow::{Result, ensure};
use sacn::packet::{E131_MAX_MULTICAST_UNIVERSE, E131_MIN_MULTICAST_UNIVERSE};

use crate::glowworm::GLOWWORM_MAX_LEDS;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    pub glowworm_addr: SocketAddr,
    pub glowworm_http_addr: SocketAddr,
    pub glowworm_control: bool,
    pub led_count: usize,
    pub universe: u16,
    pub brightness: u8,
    pub fps: u32,
    pub strobe_frames: usize,
    pub effect_delay: Duration,
    pub sacn_bind: SocketAddr,
    pub output_bind: SocketAddr,
    pub multicast: bool,
    pub process_preview_data: bool,
    pub verbose: bool,
    pub mode: RunMode,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RunMode {
    #[default]
    Bridge,
    LedTest,
    StrobeTest,
}

impl Config {
    pub fn validate(&self) -> Result<()> {
        ensure!(self.led_count > 0, "LED count must be greater than zero");
        ensure!(
            self.led_count <= GLOWWORM_MAX_LEDS,
            "LED count must be at most {GLOWWORM_MAX_LEDS}"
        );
        ensure!(self.fps > 0, "FPS must be greater than zero");
        ensure!(
            self.strobe_frames > 0,
            "strobe frame count must be greater than zero"
        );
        ensure!(
            (E131_MIN_MULTICAST_UNIVERSE..=E131_MAX_MULTICAST_UNIVERSE).contains(&self.universe),
            "sACN universe must be in {}..={}, got {}",
            E131_MIN_MULTICAST_UNIVERSE,
            E131_MAX_MULTICAST_UNIVERSE,
            self.universe
        );

        Ok(())
    }

    pub fn frame_interval(&self) -> Duration {
        Duration::from_secs(1) / self.fps
    }
}
