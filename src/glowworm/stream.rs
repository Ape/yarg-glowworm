use std::io;
use std::net::{SocketAddr, UdpSocket};

use crate::config::Config;
use crate::frame::Frame;

pub const GLOWWORM_MAX_LEDS: usize = u16::MAX as usize;

const SIGNATURE: &[u8] = b"DPS";
const PROTOCOL_VERSION: u8 = 1;
const HEADER_SIZE: usize = 10;
const CHUNK_SIZE: usize = 480;

pub struct GlowStream {
    socket: UdpSocket,
    addr: SocketAddr,
    brightness: u8,
    frame_num: u8,
}

impl GlowStream {
    pub fn bind(config: &Config) -> io::Result<Self> {
        Ok(Self {
            socket: UdpSocket::bind(config.output_bind)?,
            addr: config.glowworm_addr,
            brightness: config.brightness,
            frame_num: 0,
        })
    }

    pub fn send(&mut self, frame: &Frame) -> io::Result<()> {
        let pixels = frame.as_slice();
        let led_count = u16::try_from(pixels.len()).expect("LED count validated by Config");
        let chunks = pixels.chunks(CHUNK_SIZE);
        let chunk_total = u8::try_from(chunks.len()).expect("at most 137 chunks");

        // Advance first so that a partially sent frame's number is never reused.
        let frame_num = self.frame_num;
        self.frame_num = frame_num.wrapping_add(1);

        for (chunk_num, chunk) in (0..).zip(chunks) {
            let mut packet = Vec::with_capacity(HEADER_SIZE + chunk.len() * 3);
            packet.extend(SIGNATURE);
            packet.extend([PROTOCOL_VERSION, frame_num, self.brightness]);
            packet.extend(led_count.to_be_bytes());
            packet.extend([chunk_total, chunk_num]);
            packet.extend(chunk.iter().flat_map(|rgb| rgb.to_led_rgb().to_bytes()));
            self.socket.send_to(&packet, self.addr)?;
        }

        Ok(())
    }
}
