use std::time::{Duration, Instant};

use super::smoothing::smooth_duration;

const MIN_BEAT_PERIOD: Duration = Duration::from_millis(200);
const MAX_BEAT_PERIOD: Duration = Duration::from_secs(2);
const MEASURED_PERIOD_WEIGHT: f64 = 0.25;

#[derive(Debug, Default)]
pub struct BeatTracker {
    last_beat: Option<Instant>,
    period: Option<Duration>,
}

impl BeatTracker {
    pub const fn period(&self) -> Option<Duration> {
        self.period
    }

    /// Records a beat and returns the updated period when the interval was usable.
    ///
    /// `initial_period` seeds smoothing until the tracker has its first measured period.
    pub fn observe(&mut self, now: Instant, initial_period: Option<Duration>) -> Option<Duration> {
        let last_beat = self.last_beat.replace(now)?;
        let measured = now.saturating_duration_since(last_beat);

        if !(MIN_BEAT_PERIOD..=MAX_BEAT_PERIOD).contains(&measured) {
            return None;
        }

        let period = self.period.or(initial_period).map_or(measured, |previous| {
            smooth_duration(previous, measured, MEASURED_PERIOD_WEIGHT)
        });

        self.period = Some(period);
        Some(period)
    }
}
