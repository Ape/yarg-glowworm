use std::mem;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct RisingEdge(bool);

impl RisingEdge {
    pub const fn observe(&mut self, active: bool) -> bool {
        !mem::replace(&mut self.0, active) && active
    }
}

#[derive(Default)]
pub struct OnChange<T>(Option<T>);

impl<T: PartialEq> OnChange<T> {
    pub fn observe(&mut self, value: T) -> bool {
        self.0.replace(value) != self.0
    }
}

#[derive(Clone, Copy)]
pub struct Transition {
    started_at: Instant,
    duration: Duration,
}

impl Transition {
    pub const fn new(started_at: Instant, duration: Duration) -> Self {
        Self {
            started_at,
            duration,
        }
    }

    pub fn progress(self, now: Instant) -> Option<f32> {
        (!self.is_complete(now)).then(|| self.elapsed(now).div_duration_f32(self.duration))
    }

    pub fn is_complete(self, now: Instant) -> bool {
        self.elapsed(now) >= self.duration
    }

    fn elapsed(self, now: Instant) -> Duration {
        now.saturating_duration_since(self.started_at)
    }
}

pub fn mix(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * progress
}

pub fn smoothstep(value: f32) -> f32 {
    value * value * (3.0 - 2.0 * value)
}

pub fn smoothstep_between(start: f32, end: f32, value: f32) -> f32 {
    smoothstep(((value - start) / (end - start)).clamp(0.0, 1.0))
}
