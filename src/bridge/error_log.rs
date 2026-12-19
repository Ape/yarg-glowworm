use std::fmt::Display;
use std::time::{Duration, Instant};

const ERROR_LOG_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct ErrorLog {
    last_logged: Option<Instant>,
}

impl ErrorLog {
    pub fn warn(&mut self, context: &str, error: impl Display) {
        if self
            .last_logged
            .is_none_or(|last| last.elapsed() >= ERROR_LOG_INTERVAL)
        {
            log::warn!("{context}: {error}");
            self.last_logged = Some(Instant::now());
        }
    }
}
