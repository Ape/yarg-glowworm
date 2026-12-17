use std::io;
use std::net::{SocketAddr, UdpSocket};

use crate::color::Rgb;

pub const GLOWWORM_MAX_LEDS: usize = u16::MAX as usize;

const SIGNATURE: &[u8] = b"DPS";
const PROTOCOL_VERSION: u8 = 1;
const HEADER_SIZE: usize = 10;
const CHUNK_SIZE: usize = 480;

pub fn send_glowworm_frame(
    socket: &UdpSocket,
    glowworm_addr: SocketAddr,
    pixels: &[Rgb],
    brightness: u8,
    frame_num: u8,
) -> io::Result<()> {
    let led_count = u16::try_from(pixels.len()).expect("LED count validated by Config");
    let chunks = pixels.chunks(CHUNK_SIZE);
    let chunk_total = u8::try_from(chunks.len()).expect("at most 137 chunks");

    for (chunk_num, chunk) in (0..).zip(chunks) {
        let mut packet = Vec::with_capacity(HEADER_SIZE + chunk.len() * 3);
        packet.extend(SIGNATURE);
        packet.extend([PROTOCOL_VERSION, frame_num, brightness]);
        packet.extend(led_count.to_be_bytes());
        packet.extend([chunk_total, chunk_num]);
        packet.extend(chunk.iter().flat_map(|rgb| rgb.to_led_rgb().to_bytes()));
        socket.send_to(&packet, glowworm_addr)?;
    }

    Ok(())
}
