use std::net::SocketAddr;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, ensure};
use strum::Display;

use crate::config::Config;

const CONTROL_TIMEOUT: Duration = Duration::from_millis(300);
const CONTROL_RETRY_INTERVAL: Duration = Duration::from_secs(5);
const CONTROL_REARM_AFTER: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, Display, Eq, PartialEq)]
#[strum(serialize_all = "snake_case")]
enum ControlReason {
    Startup,
    StartupRetry,
    StreamIdle,
}

#[derive(Debug)]
pub struct GlowWormControl {
    state: Option<ControlState>,
}

#[derive(Debug)]
struct ControlState {
    addr: SocketAddr,
    client: reqwest::blocking::Client,
    brightness: u8,
    verbose: bool,
    last_attempt: Option<Instant>,
    last_success: Option<Instant>,
    last_stream_frame: Option<Instant>,
    last_error_log: Option<Instant>,
}

impl GlowWormControl {
    pub fn new(config: &Config) -> Result<Self> {
        let Some(addr) = config.glowworm_control.then_some(config.glowworm_http_addr) else {
            return Ok(Self { state: None });
        };

        let client = reqwest::blocking::Client::builder()
            .connect_timeout(CONTROL_TIMEOUT)
            .timeout(CONTROL_TIMEOUT)
            .build()
            .context("failed to build Glow Worm HTTP client")?;

        Ok(Self {
            state: Some(ControlState {
                addr,
                client,
                brightness: config.brightness,
                verbose: config.verbose,
                last_attempt: None,
                last_success: None,
                last_stream_frame: None,
                last_error_log: None,
            }),
        })
    }

    pub fn startup(&mut self) {
        if let Some(control) = &mut self.state {
            control.send(ControlReason::Startup, true);
        }
    }

    pub fn retry_startup_if_needed(&mut self) {
        if let Some(control) = &mut self.state
            && control.last_success.is_none()
        {
            control.send(ControlReason::StartupRetry, false);
        }
    }

    pub fn prepare_for_frame(&mut self) {
        if let Some(control) = &mut self.state
            && control
                .last_stream_frame
                .is_none_or(|last| last.elapsed() >= CONTROL_REARM_AFTER)
        {
            control.send(ControlReason::StreamIdle, false);
        }
    }

    pub fn mark_stream_frame_sent(&mut self, sent_at: Instant) {
        if let Some(control) = &mut self.state {
            control.last_stream_frame = Some(sent_at);
        }
    }
}

impl ControlState {
    fn send(&mut self, reason: ControlReason, force: bool) {
        if !force
            && self
                .last_attempt
                .is_some_and(|last| last.elapsed() < CONTROL_RETRY_INTERVAL)
        {
            return;
        }

        self.last_attempt = Some(Instant::now());

        match self.send_bias_light_control() {
            Ok(()) => {
                self.last_success = Some(Instant::now());
                if self.verbose {
                    eprintln!("requested Glow Worm ON/Bias light ({reason})");
                }
            }
            Err(error) => {
                let should_log = self
                    .last_error_log
                    .is_none_or(|last| last.elapsed() >= CONTROL_RETRY_INTERVAL);

                if should_log {
                    eprintln!(
                        "Glow Worm ON/Bias light request to http://{} failed during {}: {}",
                        self.addr, reason, error
                    );
                    self.last_error_log = Some(Instant::now());
                }
            }
        }
    }

    fn send_bias_light_control(&self) -> Result<()> {
        let payload = bias_light_payload(self.brightness);
        let response = self
            .client
            .get(format!("http://{}/set", self.addr))
            .query(&[("payload", payload)])
            .send()
            .with_context(|| {
                format!(
                    "failed to send Glow Worm HTTP control request to {}",
                    self.addr
                )
            })?;
        let status = response.status();

        ensure!(
            status == reqwest::StatusCode::OK,
            "unexpected HTTP response `{status}`"
        );

        Ok(())
    }
}

fn bias_light_payload(brightness: u8) -> String {
    format!(
        r#"{{"state":"ON","effect":"Bias light","ffeffect":"Bias light","brightness":{brightness},"color":{{"r":255,"g":190,"b":140}},"allInstances":true}}"#
    )
}
