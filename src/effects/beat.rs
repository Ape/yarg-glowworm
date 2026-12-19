use std::time::{Duration, Instant};

use crate::stagekit::{Beatline, Snapshot};

use super::smoothing::smooth_duration;

const MIN_BEAT_PERIOD: Duration = Duration::from_millis(200);
const MAX_BEAT_PERIOD: Duration = Duration::from_secs(2);
const MEASURED_PERIOD_WEIGHT: f64 = 0.25;

#[derive(Default)]
pub struct BeatTracker {
    last_beatline: Option<Beatline>,
    last_beat: Option<Instant>,
    period: Option<Duration>,
}

#[derive(Clone, Copy)]
pub struct BeatObservation {
    pub started: bool,
    pub period: Option<Duration>,
}

impl BeatTracker {
    pub fn observe_snapshot(&mut self, snapshot: &Snapshot, now: Instant) -> BeatObservation {
        let beatline = snapshot.extras.beatline();
        let started = beatline.is_some() && beatline != self.last_beatline;
        self.last_beatline = beatline;

        if started {
            self.observe_beat(now);
        }

        BeatObservation {
            started,
            period: self.period,
        }
    }

    fn observe_beat(&mut self, now: Instant) {
        let Some(last_beat) = self.last_beat.replace(now) else {
            return;
        };

        let measured = now.saturating_duration_since(last_beat);

        if (MIN_BEAT_PERIOD..=MAX_BEAT_PERIOD).contains(&measured) {
            self.period = Some(self.period.map_or(measured, |previous| {
                smooth_duration(previous, measured, MEASURED_PERIOD_WEIGHT)
            }));
        }
    }
}
