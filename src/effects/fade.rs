use std::time::{Duration, Instant};

use crate::frame::Frame;

use super::animation::smoothstep;

const FADE_OUT_FRAMES: usize = 12;

#[derive(Debug, Default)]
pub struct FadeOutAnimator {
    last_sent_base: Option<Frame>,
    transition: Option<FadeTransition>,
}

#[derive(Debug)]
struct FadeTransition {
    previous: Frame,
    target: Frame,
    step: usize,
    steps: usize,
}

impl FadeOutAnimator {
    pub fn set_target(&mut self, target: Frame) {
        if self
            .transition
            .as_ref()
            .is_some_and(|transition| transition.target == target)
        {
            return;
        }

        if self.transition.is_none() && self.last_sent_base.as_ref() == Some(&target) {
            return;
        }

        let previous = self
            .last_sent_base
            .clone()
            .unwrap_or_else(|| target.clone());
        let steps = if has_fade_out(&previous, &target) {
            FADE_OUT_FRAMES
        } else {
            1
        };
        self.transition = Some(FadeTransition {
            previous,
            target,
            step: 1,
            steps,
        });
    }

    pub fn frame_needed(&self) -> bool {
        self.transition.is_some()
    }

    pub fn peek_frame(&self) -> Option<Frame> {
        self.transition.as_ref().map(FadeTransition::render)
    }

    pub fn next_frame(&mut self) -> Option<Frame> {
        let transition = self.transition.as_mut()?;
        let frame = transition.render();
        self.last_sent_base = Some(frame.clone());

        if transition.step >= transition.steps {
            self.transition = None;
        } else {
            transition.step += 1;
        }

        Some(frame)
    }

    pub fn set_current(&mut self, current: Frame) {
        self.last_sent_base = Some(current);
        self.transition = None;
    }
}

impl FadeTransition {
    fn render(&self) -> Frame {
        if self.steps == 1 {
            return self.target.clone();
        }

        let fade_scale = fade_out_scale(self.step);
        self.previous
            .as_slice()
            .iter()
            .zip(self.target.as_slice())
            .map(|(&previous, &target)| {
                if previous.is_on() && !target.is_on() {
                    previous.scale(fade_scale)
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

    pub fn blend_frame(&self, pulse: &Frame, rotation: &Frame, now: Instant) -> Frame {
        let Some(started_at) = self.started_at else {
            return rotation.clone();
        };
        if pulse.len() != rotation.len() {
            return rotation.clone();
        }

        let linear_progress = if self.duration.is_zero() {
            1.0
        } else {
            now.saturating_duration_since(started_at).as_secs_f32() / self.duration.as_secs_f32()
        }
        .clamp(0.0, 1.0);
        let progress = rotation_emphasis_curve(linear_progress);

        pulse
            .as_slice()
            .iter()
            .zip(rotation.as_slice())
            .map(|(&pulse, &rotation)| pulse.blend(rotation, progress))
            .collect()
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
            .as_slice()
            .iter()
            .zip(target.as_slice())
            .any(|(&previous, &target)| previous.is_on() && !target.is_on())
}

fn fade_out_scale(step: usize) -> f32 {
    let remaining = FADE_OUT_FRAMES.saturating_sub(step);
    remaining as f32 / FADE_OUT_FRAMES as f32
}
