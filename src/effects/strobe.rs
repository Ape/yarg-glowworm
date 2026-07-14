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

#[derive(Debug, Default)]
pub struct StrobeScheduler {
    flash_frames: usize,
    output_frame_interval: Duration,
    flash_frames_sent: usize,
    flash_frames_remaining: usize,
    beatline_was_active: bool,
    beat: BeatTracker,
    next_flash: Option<Instant>,
    restore_pending: bool,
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

    pub fn observe_snapshot(&mut self, snapshot: &Snapshot, now: Instant, verbose: bool) {
        let mode = snapshot.strongest_strobe_mode();
        self.log_mode(mode, verbose);

        if mode.is_none() {
            self.next_flash = None;
            self.restore_pending = false;
            self.flash_frames_sent = 0;
            self.flash_frames_remaining = 0;
        }

        let beatline_active = snapshot.extras.beatline_active();
        if beatline_active && !self.beatline_was_active {
            self.observe_beat(now, mode, verbose);
        }
        self.beatline_was_active = beatline_active;

        if let (Some(mode), Some(beat_period), None) = (mode, self.beat.period(), self.next_flash) {
            self.next_flash = Some(now + strobe_interval(beat_period, mode));
        }
    }

    pub fn frame_needed(&self, snapshot: &Snapshot, now: Instant) -> bool {
        self.flash_frames_remaining > 0 || self.restore_pending || self.flash_due(snapshot, now)
    }

    pub fn next_wakeup(&self, snapshot: &Snapshot, next_send: Instant) -> Option<Instant> {
        if self.flash_frames_remaining > 0 || self.restore_pending {
            return Some(next_send);
        }

        snapshot.strongest_strobe_mode()?;
        self.next_flash.map(|next_flash| next_flash.max(next_send))
    }

    fn flash_due(&self, snapshot: &Snapshot, now: Instant) -> bool {
        snapshot.strongest_strobe_mode().is_some()
            && self.next_flash.is_some_and(|next_flash| now >= next_flash)
    }

    pub fn should_flash_frame(&self, snapshot: &Snapshot, now: Instant) -> bool {
        if self.flash_frames_remaining > 0 {
            return self.flash_frames_sent < self.flash_frames_for_snapshot(snapshot);
        }

        !self.restore_pending && self.flash_due(snapshot, now)
    }

    pub fn on_frame_sent(&mut self, snapshot: &Snapshot, flashed: bool, now: Instant) {
        if flashed {
            if self.flash_frames_remaining > 0 {
                self.flash_frames_sent += 1;
                self.flash_frames_remaining -= 1;
            } else {
                self.flash_frames_sent = 1;
                self.flash_frames_remaining =
                    self.flash_frames_for_snapshot(snapshot).saturating_sub(1);
            }

            if self.flash_frames_remaining == 0 {
                self.restore_pending = true;
                self.schedule_next_flash(snapshot, now);
            }
        } else {
            self.flash_frames_sent = 0;
            self.flash_frames_remaining = 0;
            self.restore_pending = false;
        }
    }

    fn observe_beat(&mut self, now: Instant, mode: Option<StrobeMode>, verbose: bool) {
        if let Some(beat_period) = self.beat.observe(now, None) {
            self.log_bpm(beat_period, mode, verbose);
        }

        if mode.is_some() {
            self.next_flash = Some(now);
        }
    }

    fn schedule_next_flash(&mut self, snapshot: &Snapshot, now: Instant) {
        let Some(mode) = snapshot.strongest_strobe_mode() else {
            self.next_flash = None;
            return;
        };
        let Some(beat_period) = self.beat.period() else {
            self.next_flash = None;
            return;
        };

        let interval = strobe_interval(beat_period, mode);
        let mut next_flash = self.next_flash.unwrap_or(now) + interval;
        let minimum_next_flash = self.minimum_next_flash_after_current_burst(now);

        while next_flash <= now || next_flash < minimum_next_flash {
            next_flash += interval;
        }

        self.next_flash = Some(next_flash);
    }

    fn flash_frames_for_snapshot(&self, snapshot: &Snapshot) -> usize {
        let Some(mode) = snapshot.strongest_strobe_mode() else {
            return 1;
        };
        let Some(beat_period) = self.beat.period() else {
            return 1;
        };

        capped_strobe_flash_frames(
            self.flash_frames,
            self.output_frame_interval,
            strobe_interval(beat_period, mode),
        )
    }

    fn minimum_next_flash_after_current_burst(&self, now: Instant) -> Instant {
        let blocked_frames = self
            .flash_frames_sent
            .saturating_mul(STROBE_DUTY_DENOMINATOR.saturating_sub(1))
            .saturating_add(1);
        now + duration_for_frames(self.output_frame_interval, blocked_frames)
    }

    fn log_mode(&mut self, mode: Option<StrobeMode>, verbose: bool) {
        if !verbose || self.last_logged_mode == LoggedStrobeMode::Value(mode) {
            return;
        }

        match mode {
            Some(mode) => eprintln!(
                "strobe sync: {} mode, flashing every {} note when BPM is locked",
                mode,
                note_name(mode)
            ),
            None => eprintln!("strobe sync: Off"),
        }

        self.last_logged_mode = LoggedStrobeMode::Value(mode);
    }

    fn log_bpm(&mut self, beat_period: Duration, mode: Option<StrobeMode>, verbose: bool) {
        if !verbose {
            return;
        }

        let bpm = (60.0 / beat_period.as_secs_f64()).round() as u32;
        if self.last_logged_bpm == Some(bpm) {
            return;
        }

        if let Some(mode) = mode {
            eprintln!(
                "beat sync: {bpm} BPM; {} strobe interval {:.1} ms ({})",
                mode,
                strobe_interval(beat_period, mode).as_secs_f64() * 1_000.0,
                note_name(mode)
            );
        } else {
            eprintln!("beat sync: {bpm} BPM");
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
