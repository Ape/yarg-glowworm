use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::time::Instant;

use anyhow::Result;

use crate::config::Config;
use crate::frame::Frame;

use super::control::GlowWormControl;
use super::stream::send_glowworm_frame;

pub struct GlowWormOutput {
    socket: UdpSocket,
    addr: SocketAddr,
    brightness: u8,
    frame_num: u8,
    control: GlowWormControl,
}

impl GlowWormOutput {
    pub fn bind(config: &Config) -> Result<Self> {
        Ok(Self {
            socket: UdpSocket::bind(config.output_bind)?,
            addr: config.glowworm_addr,
            brightness: config.brightness,
            frame_num: 0,
            control: GlowWormControl::new(config)?,
        })
    }

    pub fn startup(&mut self) {
        self.control.startup();
    }

    pub fn maintain_control(&mut self) {
        self.control.retry_startup_if_needed();
    }

    pub fn send_frame(&mut self, frame: &Frame) -> io::Result<Instant> {
        self.control.prepare_for_frame();

        let result = send_glowworm_frame(
            &self.socket,
            self.addr,
            frame.as_slice(),
            self.brightness,
            self.frame_num,
        );

        // A partially sent frame must not share its number with the next one.
        self.frame_num = self.frame_num.wrapping_add(1);
        result?;

        let sent_at = Instant::now();
        self.control.mark_stream_frame_sent(sent_at);

        Ok(sent_at)
    }
}
