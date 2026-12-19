use std::time::Instant;

use anyhow::Result;

use crate::config::Config;
use crate::glowworm::output::GlowWormOutput;
use crate::stagekit::log_mapping;

use super::engine::BridgeEngine;
use super::error_log::ErrorLog;
use super::input::SacnInput;
use super::test_pattern::run_test;

pub fn run_bridge(config: &Config) -> Result<()> {
    if let Some(pattern) = config.test_pattern() {
        return run_test(config, pattern);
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

    if !config.effect_delay.is_zero() {
        log::debug!(
            "YARG zone effects and beat sync delayed by {} ms",
            config.effect_delay.as_millis()
        );
    }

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
