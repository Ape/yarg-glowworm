use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::effects::EffectPipeline;
use crate::frame::Frame;
use crate::stagekit::{LedLayout, Snapshot, log_snapshot};

use super::input::TimedSnapshot;

const MIN_RECV_TIMEOUT: Duration = Duration::from_millis(1);
const MAX_RECV_TIMEOUT: Duration = Duration::from_millis(100);

#[derive(Debug)]
pub struct BridgeEngine {
    layout: LedLayout,
    effect_delay: Duration,
    frame_interval: Duration,
    verbose: bool,
    current_snapshot: Option<Snapshot>,
    delayed_snapshots: VecDeque<DelayedSnapshot>,
    last_logged_snapshot: Option<Snapshot>,
    effects: EffectPipeline,
    snapshot_changed: bool,
    next_send: Instant,
}

#[derive(Debug)]
pub struct EngineFrame {
    pub frame: Frame,
    strobe_flash: bool,
}

#[derive(Clone, Copy, Debug)]
struct DelayedSnapshot {
    due_at: Instant,
    snapshot: Snapshot,
}

impl BridgeEngine {
    pub fn new(config: &Config, now: Instant) -> Self {
        let frame_interval = config.frame_interval();

        Self {
            layout: LedLayout::new(config.led_count),
            effect_delay: config.effect_delay,
            frame_interval,
            verbose: config.verbose,
            current_snapshot: None,
            delayed_snapshots: VecDeque::new(),
            last_logged_snapshot: None,
            effects: EffectPipeline::new(
                config.strobe_frames,
                frame_interval,
                config.effect_delay > Duration::ZERO,
            ),
            snapshot_changed: false,
            next_send: now,
        }
    }

    pub fn ingest(&mut self, timed: TimedSnapshot) {
        if self.effect_delay == Duration::ZERO {
            self.activate(timed.snapshot, timed.received_at);
        } else {
            self.effects
                .observe_lookahead(&timed.snapshot, timed.received_at);
            self.delayed_snapshots.push_back(DelayedSnapshot {
                due_at: timed.received_at + self.effect_delay,
                snapshot: timed.snapshot,
            });
        }
    }

    pub fn advance(&mut self, now: Instant) {
        while self
            .delayed_snapshots
            .front()
            .is_some_and(|delayed| delayed.due_at <= now)
        {
            let delayed = self
                .delayed_snapshots
                .pop_front()
                .expect("front checked before pop");
            self.activate(delayed.snapshot, delayed.due_at);
        }
    }

    pub fn receive_timeout(&self, now: Instant) -> Duration {
        let send_pending = self.current_snapshot.as_ref().is_some_and(|snapshot| {
            self.snapshot_changed || self.effects.frame_needed(snapshot, now)
        });
        let strobe_wakeup = self
            .current_snapshot
            .as_ref()
            .and_then(|snapshot| self.effects.next_strobe_wakeup(snapshot, self.next_send));
        let delay_wakeup = self.delayed_snapshots.front().map(|delayed| delayed.due_at);
        let target = [
            send_pending.then_some(self.next_send),
            strobe_wakeup,
            delay_wakeup,
        ]
        .into_iter()
        .flatten()
        .min();
        let Some(target) = target else {
            return MAX_RECV_TIMEOUT;
        };

        target
            .checked_duration_since(now)
            .unwrap_or(MIN_RECV_TIMEOUT)
            .clamp(MIN_RECV_TIMEOUT, MAX_RECV_TIMEOUT)
    }

    pub fn render_due(&mut self, now: Instant) -> Option<EngineFrame> {
        let snapshot = self.current_snapshot?;
        let needed = self.snapshot_changed || self.effects.frame_needed(&snapshot, now);
        if !needed || now < self.next_send {
            return None;
        }

        if self.verbose && self.last_logged_snapshot.as_ref() != Some(&snapshot) {
            log_snapshot(&snapshot, self.last_logged_snapshot.as_ref());
            self.last_logged_snapshot = Some(snapshot);
        }

        let frame = self
            .effects
            .render(&snapshot, self.layout, self.snapshot_changed, now);

        Some(EngineFrame {
            frame: frame.frame,
            strobe_flash: frame.strobe_flash,
        })
    }

    pub fn frame_sent(&mut self, sent_at: Instant, frame: &EngineFrame) {
        let snapshot = self
            .current_snapshot
            .as_ref()
            .expect("a frame can only be rendered with a current snapshot");
        self.effects
            .frame_sent(snapshot, frame.strobe_flash, sent_at);
        self.snapshot_changed = false;
        self.next_send = sent_at + self.frame_interval;
    }

    fn activate(&mut self, snapshot: Snapshot, observed_at: Instant) {
        self.effects
            .observe_snapshot(&snapshot, observed_at, self.verbose);
        self.current_snapshot = Some(snapshot);
        self.snapshot_changed = true;
    }
}
