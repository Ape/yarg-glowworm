use std::fmt::Display;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::config::{Config, RunMode};
use crate::glowworm::output::GlowWormOutput;
use crate::stagekit::{led_test_frame, log_mapping, strobe_test_frame};

use super::engine::BridgeEngine;
use super::input::SacnInput;

const ERROR_LOG_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Default)]
struct ErrorLog {
    last_logged: Option<Instant>,
}

impl ErrorLog {
    fn warn(&mut self, context: &str, error: impl Display) {
        if self
            .last_logged
            .is_none_or(|last| last.elapsed() >= ERROR_LOG_INTERVAL)
        {
            log::warn!("{context}: {error}");
            self.last_logged = Some(Instant::now());
        }
    }
}

pub fn run_bridge(config: &Config) -> Result<()> {
    config.validate()?;
    match config.mode {
        RunMode::LedTest | RunMode::StrobeTest => return run_test(config),
        RunMode::Bridge => {}
    }

    let mut input = SacnInput::bind(config)?;
    let mut output = GlowWormOutput::bind(config)?;

    log::info!(
        "receiving sACN on interface {} universe {}; streaming {} LEDs to {} at up to {} FPS",
        config.sacn_bind,
        config.universe,
        config.led_count,
        config.glowworm_addr,
        config.fps
    );

    log_mapping(config.universe, config.led_count);
    log_runtime_options(config);

    let mut engine = BridgeEngine::new(config, Instant::now());
    let mut receive_errors = ErrorLog::default();
    let mut send_errors = ErrorLog::default();
    output.startup();

    loop {
        output.maintain_control();

        let timeout = engine.receive_timeout(Instant::now());
        match input.receive(timeout) {
            Ok(Some(snapshot)) => engine.ingest(snapshot),
            Ok(None) => {}
            Err(error) => receive_errors.warn("sACN receive error", error),
        }

        let now = Instant::now();
        engine.advance(now);

        if let Some(frame) = engine.render_due(now) {
            match output.send_frame(&frame.frame) {
                Ok(sent_at) => engine.frame_sent(sent_at, &frame),
                Err(error) => {
                    send_errors.warn("Glow Worm send error", error);
                    engine.frame_failed(Instant::now());
                }
            }
        }
    }
}

fn run_test(config: &Config) -> Result<()> {
    let mut output = GlowWormOutput::bind(config)?;
    let frame_interval = config.frame_interval();
    let mut frame_in_period = 0_usize;
    let mut next_frame = Instant::now();
    let mut send_errors = ErrorLog::default();

    let period_frames = match config.mode {
        RunMode::LedTest => {
            log::info!(
                "running Glow Worm LED test: cycling one white LED per frame across {} LEDs to {} at {} FPS",
                config.led_count,
                config.glowworm_addr,
                config.fps
            );
            config.led_count
        }
        RunMode::StrobeTest => {
            log::info!(
                "running Glow Worm strobe test: flashing all {} LEDs for {} frame(s) once per second to {} at {} FPS",
                config.led_count,
                config.strobe_frames,
                config.glowworm_addr,
                config.fps
            );
            config.fps.max(config.strobe_frames.saturating_add(1)) as usize
        }
        RunMode::Bridge => unreachable!("run_test is only called for test modes"),
    };
    log_control_option(config);
    output.startup();

    loop {
        output.maintain_control();
        sleep_until(next_frame);

        let frame_started = Instant::now();
        let frame = match config.mode {
            RunMode::LedTest => led_test_frame(config.led_count, frame_in_period),
            RunMode::StrobeTest => strobe_test_frame(
                config.led_count,
                frame_in_period < config.strobe_frames as usize,
            ),
            RunMode::Bridge => unreachable!("run_test is only called for test modes"),
        };

        if let Err(error) = output.send_frame(&frame) {
            send_errors.warn("Glow Worm send error", error);
        }

        frame_in_period = (frame_in_period + 1) % period_frames;
        next_frame = frame_started + frame_interval;
    }
}

fn log_runtime_options(config: &Config) {
    log_control_option(config);
    if !config.effect_delay.is_zero() {
        log::debug!(
            "YARG zone effects and beat sync delayed by {} ms",
            config.effect_delay.as_millis()
        );
    }
}

fn log_control_option(config: &Config) {
    if config.glowworm_control {
        log::debug!(
            "Glow Worm startup control enabled via http://{}",
            config.glowworm_http_addr
        );
    }
}

fn sleep_until(instant: Instant) {
    if let Some(duration) = instant.checked_duration_since(Instant::now()) {
        thread::sleep(duration);
    }
}
