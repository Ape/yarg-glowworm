use std::fmt::Write as _;
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::thread;
use std::time::Duration;

use crate::color::Rgb;

pub const GLOWWORM_CHUNK_SIZE: usize = 140;
pub const GLOWWORM_MAX_LEDS: usize = GLOWWORM_CHUNK_SIZE * RLE_ENTRY_MAX_COUNT;

const RLE_ENTRY_MAX_COUNT: usize = u8::MAX as usize;
const CHUNK_PAUSE: Duration = Duration::from_millis(1);

pub fn send_glowworm_frame(
    socket: &UdpSocket,
    glowworm_addr: SocketAddr,
    pixels: &[Rgb],
    brightness: u8,
    frame_num: u8,
) -> io::Result<()> {
    if pixels.is_empty() || pixels.len() > GLOWWORM_MAX_LEDS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("frame must contain 1..={GLOWWORM_MAX_LEDS} LEDs"),
        ));
    }

    let group_map = build_group_map(pixels.len(), frame_num);
    socket.send_to(group_map.as_bytes(), glowworm_addr)?;
    thread::sleep(CHUNK_PAUSE);

    let chunk_total = pixels.len().div_ceil(GLOWWORM_CHUNK_SIZE);
    for (chunk_num, chunk) in pixels.chunks(GLOWWORM_CHUNK_SIZE).enumerate() {
        let packet = build_glowworm_packet(
            pixels.len(),
            brightness,
            chunk_total,
            chunk_num,
            frame_num,
            chunk,
        );
        socket.send_to(packet.as_bytes(), glowworm_addr)?;

        if chunk_num + 1 < chunk_total {
            thread::sleep(CHUNK_PAUSE);
        }
    }

    Ok(())
}

fn build_group_map(led_count: usize, frame_num: u8) -> String {
    let entries = led_count.div_ceil(RLE_ENTRY_MAX_COUNT);
    let mut packet = format!("DPsoftwareGRP,{led_count},{entries}");

    for offset in (0..led_count).step_by(RLE_ENTRY_MAX_COUNT) {
        let count = (led_count - offset).min(RLE_ENTRY_MAX_COUNT);
        write!(&mut packet, ",{count}x1").unwrap();
    }

    write!(&mut packet, ",{frame_num}").unwrap();
    packet
}

pub fn build_glowworm_packet(
    led_count: usize,
    brightness: u8,
    chunk_total: usize,
    chunk_num: usize,
    frame_num: u8,
    chunk: &[Rgb],
) -> String {
    let mut packet =
        format!("DPsoftware,{led_count},{brightness},{chunk_total},{chunk_num},{frame_num},0");

    for rgb in chunk.iter().copied().map(Rgb::to_led_rgb) {
        write!(&mut packet, ",{}", rgb.to_u24()).unwrap();
    }

    packet
}
