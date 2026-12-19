use std::time::{Duration, Instant};

use crate::stagekit::{Snapshot, StrobeMode};

use super::beat::BeatObservation;

const STROBE_DUTY_DENOMINATOR: u32 = 4;

#[derive(Default, Eq, PartialEq)]
enum LoggedStrobeMode {
    #[default]
    Uninitialized,
    Value(Option<StrobeMode>),
}

#[derive(Default, Eq, PartialEq)]
enum Burst {
    #[default]
    Idle,
    Flashing {
        sent: u32,
    },
    /// The flash is over, but the frame that clears it has not been sent yet.
    Restoring,
}

#[derive(Default)]
pub struct StrobeScheduler {
    flash_frames: u32,
    output_frame_interval: Duration,
    mode: Option<StrobeMode>,
    burst: Burst,
    beat_period: Option<Duration>,
    next_flash: Option<Instant>,
    last_logged_bpm: Option<u32>,
    last_logged_mode: LoggedStrobeMode,
}

impl StrobeScheduler {
    pub fn new(flash_frames: u32, output_frame_interval: Duration) -> Self {
        Self {
            flash_frames,
            output_frame_interval,
            ..Self::default()
        }
    }

    pub fn observe_snapshot(&mut self, snapshot: &Snapshot, beat: BeatObservation, now: Instant) {
        self.mode = snapshot.strongest_strobe_mode();
        self.beat_period = beat.period;
        self.log_mode();

        if self.mode.is_none() {
            self.next_flash = None;
            self.burst = Burst::Idle;
        }

        if beat.started {
            self.observe_beat(now);
        }

        if self.next_flash.is_none() {
            self.next_flash = self.flash_interval().map(|interval| now + interval);
        }
    }

    pub fn frame_needed(&self, now: Instant) -> bool {
        self.burst != Burst::Idle || self.flash_due(now)
    }

    pub fn next_wakeup(&self, next_send: Instant) -> Option<Instant> {
        if self.burst != Burst::Idle {
            return Some(next_send);
        }

        self.next_flash.map(|next_flash| next_flash.max(next_send))
    }

    fn flash_due(&self, now: Instant) -> bool {
        self.next_flash.is_some_and(|next_flash| now >= next_flash)
    }

    pub fn should_flash_frame(&self, now: Instant) -> bool {
        match self.burst {
            Burst::Idle => self.flash_due(now),
            Burst::Flashing { sent } => sent < self.burst_frames(),
            Burst::Restoring => false,
        }
    }

    pub fn on_frame_sent(&mut self, flashed: bool, now: Instant) {
        let previously_sent = match self.burst {
            Burst::Flashing { sent } => sent,
            Burst::Idle | Burst::Restoring => 0,
        };

        let sent = previously_sent + u32::from(flashed);

        if flashed && sent < self.burst_frames() {
            self.burst = Burst::Flashing { sent };
            return;
        }

        self.burst = if flashed {
            Burst::Restoring
        } else {
            Burst::Idle
        };

        if sent > 0 {
            self.schedule_next_flash(sent, now);
        }
    }

    fn observe_beat(&mut self, now: Instant) {
        if let Some(beat_period) = self.beat_period {
            self.log_bpm(beat_period);
        }

        if self.mode.is_some() {
            self.next_flash = Some(now);
        }
    }

    fn flash_interval(&self) -> Option<Duration> {
        Some(strobe_interval(self.beat_period?, self.mode?))
    }

    fn schedule_next_flash(&mut self, flash_frames_sent: u32, now: Instant) {
        let Some(interval) = self.flash_interval() else {
            self.next_flash = None;
            return;
        };

        let mut next_flash = self.next_flash.unwrap_or(now) + interval;
        let minimum_next_flash = self.minimum_next_flash_after_burst(flash_frames_sent, now);

        while next_flash < minimum_next_flash {
            next_flash += interval;
        }

        self.next_flash = Some(next_flash);
    }

    fn burst_frames(&self) -> u32 {
        self.flash_interval().map_or(1, |interval| {
            capped_strobe_flash_frames(self.flash_frames, self.output_frame_interval, interval)
        })
    }

    fn minimum_next_flash_after_burst(&self, flash_frames_sent: u32, now: Instant) -> Instant {
        let blocked_frames = flash_frames_sent
            .saturating_mul(STROBE_DUTY_DENOMINATOR - 1)
            .saturating_add(1);
        now + self.output_frame_interval.saturating_mul(blocked_frames)
    }

    fn log_mode(&mut self) {
        if !log::log_enabled!(log::Level::Debug)
            || self.last_logged_mode == LoggedStrobeMode::Value(self.mode)
        {
            return;
        }

        match self.mode {
            Some(mode) => log::debug!(
                "strobe sync: {} mode, flashing every {} note when BPM is locked",
                mode,
                mode.note_name()
            ),
            None => log::debug!("strobe sync: Off"),
        }

        self.last_logged_mode = LoggedStrobeMode::Value(self.mode);
    }

    fn log_bpm(&mut self, beat_period: Duration) {
        if !log::log_enabled!(log::Level::Debug) {
            return;
        }

        let bpm = (60.0 / beat_period.as_secs_f64()).round() as u32;
        if self.last_logged_bpm == Some(bpm) {
            return;
        }

        if let Some(mode) = self.mode {
            log::debug!(
                "beat sync: {bpm} BPM; {} strobe interval {:.1} ms ({})",
                mode,
                strobe_interval(beat_period, mode).as_secs_f64() * 1_000.0,
                mode.note_name()
            );
        } else {
            log::debug!("beat sync: {bpm} BPM");
        }

        self.last_logged_bpm = Some(bpm);
    }
}

fn strobe_interval(beat_period: Duration, mode: StrobeMode) -> Duration {
    beat_period / mode.subdivisions()
}

fn capped_strobe_flash_frames(
    requested_flash_frames: u32,
    output_frame_interval: Duration,
    strobe_interval: Duration,
) -> u32 {
    let max_frames_by_duty =
        strobe_interval.div_duration_f64(output_frame_interval * STROBE_DUTY_DENOMINATOR) as u32;

    requested_flash_frames.min(max_frames_by_duty.max(1))
}
