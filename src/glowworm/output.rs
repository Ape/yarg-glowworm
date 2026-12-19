use std::io;
use std::time::Instant;

use anyhow::Result;

use crate::config::Config;
use crate::frame::Frame;

use super::control::GlowWormControl;
use super::stream::GlowStream;

pub struct GlowWormOutput {
    stream: GlowStream,
    control: GlowWormControl,
}

impl GlowWormOutput {
    pub fn bind(config: &Config) -> Result<Self> {
        Ok(Self {
            stream: GlowStream::bind(config)?,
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
        self.stream.send(frame)?;
        let sent_at = Instant::now();
        self.control.mark_stream_frame_sent(sent_at);

        Ok(sent_at)
    }
}
