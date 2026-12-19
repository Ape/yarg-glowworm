use std::time::{Duration, Instant};

use crate::frame::Frame;

use super::animation::{active_progress, smoothstep};
use super::fade::FadeOutAnimator;
use super::rotation::RotationLayer;

pub struct FrameCompositor {
    fade: FadeOutAnimator,
    handoff: Option<RotationHandoff>,
}

#[derive(Clone, Copy)]
struct RotationHandoff {
    started_at: Instant,
    duration: Duration,
}

pub struct CompositionRequest {
    pub base: Frame,
    pub rotation: Option<RotationLayer>,
    pub snapshot_changed: bool,
    pub strobe_flash: bool,
}

impl FrameCompositor {
    pub fn new(frame_interval: Duration) -> Self {
        Self {
            fade: FadeOutAnimator::new(frame_interval),
            handoff: None,
        }
    }

    pub fn frame_needed(&self) -> bool {
        self.fade.frame_needed() || self.handoff.is_some()
    }

    pub fn compose(&mut self, request: CompositionRequest, now: Instant) -> Frame {
        let CompositionRequest {
            base,
            rotation,
            snapshot_changed,
            strobe_flash,
        } = request;

        if rotation.as_ref().is_none_or(|layer| layer.smooth) {
            self.handoff = None;
        }

        if let Some(duration) = rotation.as_ref().and_then(|layer| layer.handoff) {
            self.handoff = Some(RotationHandoff {
                started_at: now,
                duration,
            });
        }

        if snapshot_changed && (rotation.is_none() || self.handoff.is_some()) {
            self.fade.set_target(&base, now);
        }

        match (rotation, self.handoff) {
            (Some(layer), Some(handoff)) => {
                let pulse = self.fade.next_frame(now).unwrap_or(base);
                handoff.blend_frame(&pulse, layer.frame, now)
            }
            (Some(layer), None) => {
                self.fade.set_current(layer.frame.clone());
                layer.frame
            }
            (None, _) if strobe_flash => self.fade.peek_frame(now).unwrap_or(base),
            (None, _) => self.fade.next_frame(now).unwrap_or(base),
        }
    }

    pub fn on_frame_sent(&mut self, sent_at: Instant) {
        self.handoff = self.handoff.filter(|handoff| !handoff.is_complete(sent_at));
    }
}

impl RotationHandoff {
    fn blend_frame(self, pulse: &Frame, mut rotation: Frame, now: Instant) -> Frame {
        if pulse.len() != rotation.len() {
            return rotation;
        }

        let Some(progress) = active_progress(Some(self.started_at), now, self.duration) else {
            return rotation;
        };

        let emphasis = rotation_emphasis_curve(progress);

        for (pixel, &from) in rotation.as_mut_slice().iter_mut().zip(pulse.as_slice()) {
            *pixel = from.blend(*pixel, emphasis);
        }

        rotation
    }

    fn is_complete(self, now: Instant) -> bool {
        now.saturating_duration_since(self.started_at) >= self.duration
    }
}

fn rotation_emphasis_curve(value: f32) -> f32 {
    let eased = smoothstep(value);
    1.0 - (1.0 - eased).powi(2)
}
