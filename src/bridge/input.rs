use std::io;
use std::time::{Duration, Instant};

use anyhow::Result;
use sacn::packet::E131_DISCOVERY_UNIVERSE;
use sacn::receive::{DMXData, SacnReceiver};

use crate::config::Config;
use crate::stagekit::{Snapshot, decode_snapshot};

#[derive(Clone, Copy)]
pub struct TimedSnapshot {
    pub snapshot: Snapshot,
    pub received_at: Instant,
}

pub struct SacnInput {
    receiver: SacnReceiver,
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

        Ok(Self { receiver })
    }

    pub fn receive(&mut self, timeout: Duration) -> Result<Option<TimedSnapshot>> {
        let frames = match self
            .receiver
            .recv(Some(timeout))
            .map_err(anyhow::Error::from)
        {
            Ok(frames) => frames,
            Err(error) if is_timeout_error(&error) => return Ok(None),
            Err(error) => return Err(error),
        };

        let newest = frames
            .into_iter()
            .filter(is_dmx_frame)
            .max_by_key(|frame| frame.recv_timestamp);

        Ok(newest.map(|frame| TimedSnapshot {
            snapshot: decode_snapshot(&frame.values),
            received_at: frame.recv_timestamp,
        }))
    }
}

fn is_dmx_frame(frame: &DMXData) -> bool {
    let start_code = frame.values.first();
    let is_dmx = start_code == Some(&0);

    if !is_dmx && log::log_enabled!(log::Level::Debug) {
        let universe = frame.universe;

        let source = frame
            .src_cid
            .map_or_else(|| "merged sources".to_owned(), |source| source.to_string());

        let start_code =
            start_code.map_or_else(|| "missing".to_owned(), |value| format!("0x{value:02x}"));

        log::debug!(
            "ignoring universe {universe} from {source} with non-DMX start code {start_code}"
        );
    }

    is_dmx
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
