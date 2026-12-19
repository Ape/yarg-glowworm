use std::time::{Duration, Instant};

use crate::frame::Frame;

use super::animation::{Transition, smoothstep};
use super::fade::FadeOutAnimator;
use super::rotation::RotationLayer;

pub struct FrameCompositor {
    fade: FadeOutAnimator,
    handoff: Option<Transition>,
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

    pub fn update(
        &mut self,
        base: &Frame,
        rotation: Option<&RotationLayer>,
        snapshot_pending: bool,
        now: Instant,
    ) {
        self.handoff = self.handoff.filter(|handoff| !handoff.is_complete(now));

        if rotation.is_none_or(|layer| layer.smooth) {
            self.handoff = None;
        }

        if let Some(duration) = rotation.and_then(|layer| layer.handoff) {
            self.handoff = Some(Transition::new(now, duration));
        }

        match rotation {
            Some(layer) if self.handoff.is_none() => self.fade.set_current(layer.frame.clone()),
            _ if snapshot_pending => self.fade.set_target(base, now),
            _ => {}
        }
    }

    pub fn render(&mut self, base: Frame, rotation: Option<RotationLayer>, now: Instant) -> Frame {
        match (rotation, self.handoff) {
            (Some(layer), Some(handoff)) => {
                let pulse = self.fade.next_frame(now).unwrap_or(base);
                blend_handoff(handoff, &pulse, layer.frame, now)
            }
            (Some(layer), None) => layer.frame,
            (None, _) => self.fade.next_frame(now).unwrap_or(base),
        }
    }
}

fn blend_handoff(handoff: Transition, pulse: &Frame, mut rotation: Frame, now: Instant) -> Frame {
    if let Some(progress) = handoff.progress(now) {
        let emphasis = rotation_emphasis_curve(progress);
        rotation.zip_apply(pulse, |rotation, pulse| pulse.blend(rotation, emphasis));
    }

    rotation
}

fn rotation_emphasis_curve(value: f32) -> f32 {
    let eased = smoothstep(value);
    1.0 - (1.0 - eased).powi(2)
}
