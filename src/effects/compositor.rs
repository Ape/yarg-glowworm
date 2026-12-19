use std::time::{Duration, Instant};

use crate::frame::Frame;

use super::fade::{FadeOutAnimator, RotationHandoffAnimator};

#[derive(Debug)]
pub struct FrameCompositor {
    fade: FadeOutAnimator,
    rotation_handoff: RotationHandoffAnimator,
}

#[derive(Debug)]
pub struct CompositionRequest {
    pub base: Frame,
    pub rotation: Option<Frame>,
    pub snapshot_changed: bool,
    pub strobe_flash: bool,
    pub direct_smooth_rotation: bool,
    pub rotation_handoff_duration: Option<Duration>,
}

impl FrameCompositor {
    pub fn new(frame_interval: Duration) -> Self {
        Self {
            fade: FadeOutAnimator::new(frame_interval),
            rotation_handoff: RotationHandoffAnimator::default(),
        }
    }

    pub fn frame_needed(&self) -> bool {
        self.fade.frame_needed() || self.rotation_handoff.frame_needed()
    }

    pub fn compose(&mut self, request: CompositionRequest, now: Instant) -> Frame {
        let CompositionRequest {
            base,
            rotation,
            snapshot_changed,
            strobe_flash,
            direct_smooth_rotation,
            rotation_handoff_duration,
        } = request;

        if direct_smooth_rotation {
            self.rotation_handoff.cancel();
        }
        if rotation.is_some()
            && let Some(duration) = rotation_handoff_duration
        {
            self.rotation_handoff.start(duration, now);
        }

        let handoff_active = rotation.is_some() && self.rotation_handoff.frame_needed();
        if snapshot_changed && (rotation.is_none() || handoff_active) {
            self.fade.set_target(base.clone(), now);
        }

        match rotation {
            Some(rotation) if handoff_active => {
                let pulse = self.fade.next_frame(now).unwrap_or_else(|| base.clone());
                self.rotation_handoff.blend_frame(&pulse, &rotation, now)
            }
            Some(rotation) => {
                self.fade.set_current(rotation.clone());
                rotation
            }
            None if strobe_flash => {
                self.rotation_handoff.cancel();
                self.fade.peek_frame(now).unwrap_or_else(|| base.clone())
            }
            None => {
                self.rotation_handoff.cancel();
                self.fade.next_frame(now).unwrap_or(base)
            }
        }
    }

    pub fn on_frame_sent(&mut self, sent_at: Instant) {
        self.rotation_handoff.on_frame_sent(sent_at);
    }
}
