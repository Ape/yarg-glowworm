use std::time::{Duration, Instant};

use crate::frame::Frame;

use super::animation::smoothstep;

const FADE_OUT_DURATION: Duration = Duration::from_millis(70);

#[derive(Debug)]
pub struct FadeOutAnimator {
    frame_interval: Duration,
    last_sent_base: Option<Frame>,
    transition: Option<FadeTransition>,
}

#[derive(Debug)]
struct FadeTransition {
    previous: Frame,
    target: Frame,
    started_at: Instant,
    duration: Duration,
}

impl FadeOutAnimator {
    pub const fn new(frame_interval: Duration) -> Self {
        Self {
            frame_interval,
            last_sent_base: None,
            transition: None,
        }
    }

    pub fn set_target(&mut self, target: &Frame, now: Instant) {
        if self
            .transition
            .as_ref()
            .is_some_and(|transition| &transition.target == target)
        {
            return;
        }

        if self.transition.is_none() && self.last_sent_base.as_ref() == Some(target) {
            return;
        }

        let previous = self
            .last_sent_base
            .clone()
            .unwrap_or_else(|| target.clone());

        let duration = if has_fade_out(&previous, target) {
            FADE_OUT_DURATION
        } else {
            Duration::ZERO
        };

        self.transition = Some(FadeTransition {
            previous,
            target: target.clone(),
            started_at: now,
            duration,
        });
    }

    pub fn frame_needed(&self) -> bool {
        self.transition.is_some()
    }

    pub fn peek_frame(&self, now: Instant) -> Option<Frame> {
        let transition = self.transition.as_ref()?;
        Some(transition.render(transition.progress(now, self.frame_interval)))
    }

    pub fn next_frame(&mut self, now: Instant) -> Option<Frame> {
        let transition = self.transition.as_ref()?;
        let progress = transition.progress(now, self.frame_interval);

        let frame = if progress >= 1.0 {
            self.transition.take()?.target
        } else {
            transition.render(progress)
        };

        self.last_sent_base = Some(frame.clone());

        Some(frame)
    }

    pub fn set_current(&mut self, current: Frame) {
        self.last_sent_base = Some(current);
        self.transition = None;
    }
}

impl FadeTransition {
    fn progress(&self, now: Instant, frame_interval: Duration) -> f32 {
        if self.duration.is_zero() {
            return 1.0;
        }

        let elapsed = now.saturating_duration_since(self.started_at) + frame_interval;
        (elapsed.as_secs_f32() / self.duration.as_secs_f32()).min(1.0)
    }

    fn render(&self, progress: f32) -> Frame {
        if progress >= 1.0 {
            return self.target.clone();
        }

        let fade_scale = 1.0 - progress;

        self.previous
            .zip(&self.target)
            .map(|(previous, target)| {
                if previous.is_on() && !target.is_on() {
                    previous * fade_scale
                } else {
                    target
                }
            })
            .collect()
    }
}

#[derive(Debug, Default)]
pub struct RotationHandoffAnimator {
    started_at: Option<Instant>,
    duration: Duration,
}

impl RotationHandoffAnimator {
    pub fn start(&mut self, duration: Duration, now: Instant) {
        self.started_at = Some(now);
        self.duration = duration;
    }

    pub fn frame_needed(&self) -> bool {
        self.started_at.is_some()
    }

    pub fn blend_frame(&self, pulse: &Frame, mut rotation: Frame, now: Instant) -> Frame {
        let Some(started_at) = self.started_at else {
            return rotation;
        };

        if pulse.len() != rotation.len() {
            return rotation;
        }

        let linear_progress = if self.duration.is_zero() {
            1.0
        } else {
            now.saturating_duration_since(started_at).as_secs_f32() / self.duration.as_secs_f32()
        }
        .clamp(0.0, 1.0);
        let progress = rotation_emphasis_curve(linear_progress);

        for (pixel, &from) in rotation.as_mut_slice().iter_mut().zip(pulse.as_slice()) {
            *pixel = from.blend(*pixel, progress);
        }

        rotation
    }

    pub fn on_frame_sent(&mut self, now: Instant) {
        let Some(started_at) = self.started_at else {
            return;
        };

        if now.saturating_duration_since(started_at) >= self.duration {
            self.cancel();
        }
    }

    pub fn cancel(&mut self) {
        self.started_at = None;
        self.duration = Duration::ZERO;
    }
}

fn rotation_emphasis_curve(value: f32) -> f32 {
    let eased = smoothstep(value);
    1.0 - (1.0 - eased).powi(2)
}

fn has_fade_out(previous: &Frame, target: &Frame) -> bool {
    previous.len() == target.len()
        && previous
            .zip(target)
            .any(|(previous, target)| previous.is_on() && !target.is_on())
}
