use std::thread;
use std::time::Instant;

use anyhow::Result;

use crate::color::Rgb;
use crate::config::{Config, TestPattern};
use crate::frame::Frame;
use crate::glowworm::output::GlowWormOutput;

use super::error_log::ErrorLog;

pub fn run_test(config: &Config, pattern: TestPattern) -> Result<()> {
    let mut output = GlowWormOutput::bind(config)?;
    let led_count = usize::from(config.led_count);
    let frame_interval = config.frame_interval();
    let mut frame_in_period = 0_usize;
    let mut next_frame = Instant::now();
    let mut send_errors = ErrorLog::default();

    let period_frames = match pattern {
        TestPattern::Leds => {
            log::info!(
                "running Glow Worm LED test: cycling one white LED per frame across {} LEDs to {} at {} FPS",
                config.led_count,
                config.glowworm_addr,
                config.fps
            );

            led_count
        }
        TestPattern::Strobe => {
            log::info!(
                "running Glow Worm strobe test: flashing all {} LEDs for {} frame(s) once per second to {} at {} FPS",
                config.led_count,
                config.strobe_frames,
                config.glowworm_addr,
                config.fps
            );

            config.fps.max(config.strobe_frames.saturating_add(1)) as usize
        }
    };

    output.startup();

    loop {
        output.maintain_control();
        sleep_until(next_frame);

        let frame_started = Instant::now();
        let frame = match pattern {
            TestPattern::Leds => led_frame(led_count, frame_in_period),
            TestPattern::Strobe => {
                strobe_frame(led_count, frame_in_period < config.strobe_frames as usize)
            }
        };

        if let Err(error) = output.send_frame(&frame) {
            send_errors.warn("Glow Worm send error", error);
        }

        frame_in_period = (frame_in_period + 1) % period_frames;
        next_frame = frame_started + frame_interval;
    }
}

fn led_frame(led_count: usize, active_led: usize) -> Frame {
    let mut frame = Frame::black(led_count);
    frame.fill(active_led..active_led + 1, Rgb::WHITE);
    frame
}

fn strobe_frame(led_count: usize, flash: bool) -> Frame {
    Frame::solid(led_count, if flash { Rgb::WHITE } else { Rgb::BLACK })
}

fn sleep_until(instant: Instant) {
    if let Some(duration) = instant.checked_duration_since(Instant::now()) {
        thread::sleep(duration);
    }
}
