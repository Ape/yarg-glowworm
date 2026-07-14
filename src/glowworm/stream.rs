use std::fmt::Write as _;
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::thread;
use std::time::Duration;

use crate::color::Rgb;

pub const GLOWWORM_CHUNK_SIZE: usize = 140;

const CHUNK_PAUSE: Duration = Duration::from_millis(1);

pub fn send_glowworm_frame(
    socket: &UdpSocket,
    glowworm_addr: SocketAddr,
    pixels: &[Rgb],
    brightness: u8,
) -> io::Result<()> {
    let chunk_total = pixels.len().div_ceil(GLOWWORM_CHUNK_SIZE);

    for (chunk_num, chunk) in pixels.chunks(GLOWWORM_CHUNK_SIZE).enumerate() {
        let packet = build_glowworm_packet(pixels.len(), brightness, chunk_total, chunk_num, chunk);
        socket.send_to(packet.as_bytes(), glowworm_addr)?;

        if chunk_num + 1 < chunk_total {
            thread::sleep(CHUNK_PAUSE);
        }
    }

    Ok(())
}

pub fn build_glowworm_packet(
    led_count: usize,
    brightness: u8,
    chunk_total: usize,
    chunk_num: usize,
    chunk: &[Rgb],
) -> String {
    let mut packet = format!("DPsoftware,{led_count},{brightness},{chunk_total},{chunk_num}");

    for rgb in chunk.iter().copied().map(Rgb::to_led_rgb) {
        write!(&mut packet, ",{}", rgb.to_u24()).expect("writing to String cannot fail");
    }

    packet
}
