use std::mem;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct RisingEdge(bool);

impl RisingEdge {
    pub const fn observe(&mut self, active: bool) -> bool {
        !mem::replace(&mut self.0, active) && active
    }
}

pub fn active_progress(
    started_at: Option<Instant>,
    now: Instant,
    duration: Duration,
) -> Option<f32> {
    let progress = now
        .saturating_duration_since(started_at?)
        .div_duration_f32(duration);

    (progress < 1.0).then_some(progress)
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
