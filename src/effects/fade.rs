use std::time::{Duration, Instant};

use crate::frame::Frame;

use super::animation::active_progress;

const FADE_OUT_DURATION: Duration = Duration::from_millis(70);

pub struct FadeOutAnimator {
    frame_interval: Duration,
    last_sent_base: Option<Frame>,
    transition: Option<FadeTransition>,
}

struct FadeTransition {
    previous: Frame,
    target: Frame,
    fade_started_at: Option<Instant>,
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
        let current_target = self
            .transition
            .as_ref()
            .map(|transition| &transition.target)
            .or(self.last_sent_base.as_ref());

        if current_target == Some(target) {
            return;
        }

        let previous = self
            .last_sent_base
            .clone()
            .unwrap_or_else(|| target.clone());

        let fade_started_at = has_fade_out(&previous, target).then(|| now - self.frame_interval);

        self.transition = Some(FadeTransition {
            previous,
            target: target.clone(),
            fade_started_at,
        });
    }

    pub fn frame_needed(&self) -> bool {
        self.transition.is_some()
    }

    pub fn peek_frame(&self, now: Instant) -> Option<Frame> {
        let transition = self.transition.as_ref()?;

        Some(transition.progress(now).map_or_else(
            || transition.target.clone(),
            |progress| transition.render(progress),
        ))
    }

    pub fn next_frame(&mut self, now: Instant) -> Option<Frame> {
        let transition = self.transition.as_ref()?;

        let frame = match transition.progress(now) {
            Some(progress) => transition.render(progress),
            None => self.transition.take()?.target,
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
    fn progress(&self, now: Instant) -> Option<f32> {
        active_progress(self.fade_started_at, now, FADE_OUT_DURATION)
    }

    fn render(&self, progress: f32) -> Frame {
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

fn has_fade_out(previous: &Frame, target: &Frame) -> bool {
    previous.len() == target.len()
        && previous
            .zip(target)
            .any(|(previous, target)| previous.is_on() && !target.is_on())
}
