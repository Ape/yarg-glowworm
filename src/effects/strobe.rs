use std::time::{Duration, Instant};

use crate::stagekit::{Snapshot, StrobeMode};

use super::beat::BeatTracker;

const STROBE_DUTY_DENOMINATOR: usize = 4;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum LoggedStrobeMode {
    #[default]
    Uninitialized,
    Value(Option<StrobeMode>),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Burst {
    #[default]
    Idle,
    Flashing {
        sent: usize,
        remaining: usize,
    },
    /// The flash is over, but the frame that clears it has not been sent yet.
    Restoring,
}

#[derive(Debug, Default)]
pub struct StrobeScheduler {
    flash_frames: usize,
    output_frame_interval: Duration,
    mode: Option<StrobeMode>,
    burst: Burst,
    beatline_was_active: bool,
    beat: BeatTracker,
    next_flash: Option<Instant>,
    last_logged_bpm: Option<u32>,
    last_logged_mode: LoggedStrobeMode,
}

impl StrobeScheduler {
    pub fn new(flash_frames: usize, output_frame_interval: Duration) -> Self {
        Self {
            flash_frames: flash_frames.max(1),
            output_frame_interval,
            ..Self::default()
        }
    }

    pub fn observe_snapshot(&mut self, snapshot: &Snapshot, now: Instant) {
        self.mode = snapshot.strongest_strobe_mode();
        self.log_mode();

        if self.mode.is_none() {
            self.next_flash = None;
            self.burst = Burst::Idle;
        }

        let beatline_active = snapshot.extras.beatline_active();
        if beatline_active && !self.beatline_was_active {
            self.observe_beat(now);
        }
        self.beatline_was_active = beatline_active;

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
            Burst::Flashing { sent, .. } => sent < self.burst_frames(),
            Burst::Restoring => false,
        }
    }

    pub fn on_frame_sent(&mut self, flashed: bool, now: Instant) {
        if !flashed {
            self.burst = Burst::Idle;
            return;
        }

        let (sent, remaining) = match self.burst {
            Burst::Flashing { sent, remaining } => (sent + 1, remaining - 1),
            Burst::Idle | Burst::Restoring => (1, self.burst_frames() - 1),
        };

        if remaining > 0 {
            self.burst = Burst::Flashing { sent, remaining };
        } else {
            self.burst = Burst::Restoring;
            self.schedule_next_flash(sent, now);
        }
    }

    fn observe_beat(&mut self, now: Instant) {
        if let Some(beat_period) = self.beat.observe(now, None) {
            self.log_bpm(beat_period);
        }

        if self.mode.is_some() {
            self.next_flash = Some(now);
        }
    }

    fn flash_interval(&self) -> Option<Duration> {
        Some(strobe_interval(self.beat.period()?, self.mode?))
    }

    fn schedule_next_flash(&mut self, flash_frames_sent: usize, now: Instant) {
        let Some(interval) = self.flash_interval() else {
            self.next_flash = None;
            return;
        };

        let mut next_flash = self.next_flash.unwrap_or(now) + interval;
        let minimum_next_flash = self.minimum_next_flash_after_burst(flash_frames_sent, now);

        while next_flash <= now || next_flash < minimum_next_flash {
            next_flash += interval;
        }

        self.next_flash = Some(next_flash);
    }

    fn burst_frames(&self) -> usize {
        self.flash_interval().map_or(1, |interval| {
            capped_strobe_flash_frames(self.flash_frames, self.output_frame_interval, interval)
        })
    }

    fn minimum_next_flash_after_burst(&self, flash_frames_sent: usize, now: Instant) -> Instant {
        let blocked_frames = flash_frames_sent
            .saturating_mul(STROBE_DUTY_DENOMINATOR.saturating_sub(1))
            .saturating_add(1);
        now + duration_for_frames(self.output_frame_interval, blocked_frames)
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
                note_name(mode)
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
                note_name(mode)
            );
        } else {
            log::debug!("beat sync: {bpm} BPM");
        }

        self.last_logged_bpm = Some(bpm);
    }
}

fn strobe_interval(beat_period: Duration, mode: StrobeMode) -> Duration {
    Duration::from_secs_f64(beat_period.as_secs_f64() / f64::from(subdivisions(mode)))
}

fn note_name(mode: StrobeMode) -> String {
    format!("{}th", subdivisions(mode) * 4)
}

const fn subdivisions(mode: StrobeMode) -> u32 {
    match mode {
        StrobeMode::Slow => 4,
        StrobeMode::Medium => 6,
        StrobeMode::Fast => 8,
        StrobeMode::Fastest => 16,
    }
}

fn capped_strobe_flash_frames(
    requested_flash_frames: usize,
    output_frame_interval: Duration,
    strobe_interval: Duration,
) -> usize {
    let requested_flash_frames = requested_flash_frames.max(1);
    if output_frame_interval.is_zero() {
        return requested_flash_frames;
    }

    let max_frames_by_duty = strobe_interval.as_nanos()
        / (output_frame_interval.as_nanos() * STROBE_DUTY_DENOMINATOR as u128);
    let max_frames_by_duty = usize::try_from(max_frames_by_duty)
        .unwrap_or(usize::MAX)
        .max(1);

    requested_flash_frames.min(max_frames_by_duty)
}

fn duration_for_frames(frame_interval: Duration, frame_count: usize) -> Duration {
    let nanos = frame_interval
        .as_nanos()
        .saturating_mul(frame_count as u128);
    let nanos = u64::try_from(nanos).unwrap_or(u64::MAX);

    Duration::from_nanos(nanos)
}
