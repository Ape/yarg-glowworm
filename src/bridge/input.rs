use std::io;
use std::time::{Duration, Instant};

use anyhow::Result;
use sacn::packet::E131_DISCOVERY_UNIVERSE;
use sacn::receive::{DMXData, SacnReceiver};

use crate::config::Config;
use crate::stagekit::{Snapshot, decode_snapshot};

#[derive(Clone, Copy, Debug)]
pub struct TimedSnapshot {
    pub snapshot: Snapshot,
    pub received_at: Instant,
}

pub struct SacnInput {
    receiver: SacnReceiver,
    dmx: Vec<u8>,
}

impl SacnInput {
    pub fn bind(config: &Config) -> Result<Self> {
        let mut receiver = SacnReceiver::with_ip(config.sacn_bind, None)?;
        receiver.set_process_preview_data(config.process_preview_data);

        if !config.multicast {
            receiver.mute_universe(E131_DISCOVERY_UNIVERSE)?;
            receiver.set_is_multicast_enabled(false)?;
        }

        receiver.listen_universes(&[config.universe])?;

        Ok(Self {
            receiver,
            dmx: Vec::new(),
        })
    }

    pub fn receive(&mut self, timeout: Duration) -> Result<Option<TimedSnapshot>> {
        let frames = match self.receiver.recv(Some(timeout)) {
            Ok(frames) => frames,
            Err(error) => {
                let error = anyhow::Error::from(error);
                if is_timeout_error(&error) {
                    return Ok(None);
                }
                return Err(error);
            }
        };
        let received_at = frames
            .into_iter()
            .filter_map(|frame| self.update_dmx(frame))
            .max();

        Ok(received_at.map(|received_at| TimedSnapshot {
            snapshot: decode_snapshot(&self.dmx),
            received_at,
        }))
    }

    fn update_dmx(&mut self, frame: DMXData) -> Option<Instant> {
        if frame.values.first().copied() != Some(0) {
            if log::log_enabled!(log::Level::Debug) {
                let source = frame
                    .src_cid
                    .map_or_else(|| "merged sources".to_owned(), |source| source.to_string());
                let start_code = frame
                    .values
                    .first()
                    .map_or_else(|| "missing".to_owned(), |value| format!("0x{value:02x}"));
                log::debug!(
                    "ignoring universe {} from {} with non-DMX start code {}",
                    frame.universe,
                    source,
                    start_code
                );
            }
            return None;
        }

        self.dmx = frame.values;
        Some(frame.recv_timestamp)
    }
}

fn is_timeout_error(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause.downcast_ref::<io::Error>().is_some_and(|io_error| {
            matches!(
                io_error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            )
        })
    })
}
