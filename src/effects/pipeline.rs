use std::time::{Duration, Instant};

use crate::frame::Frame;
use crate::stagekit::{LedLayout, Snapshot, apply_strobe, render_snapshot};

use super::compositor::{CompositionRequest, FrameCompositor};
use super::magenta_shockwave::{MagentaShockwaveAnimator, uses_magenta_shockwave};
use super::rainbow::{RainbowAnimator, uses_rainbow};
use super::rotation::CircularRotationAnimator;
use super::strobe::StrobeScheduler;

#[derive(Debug)]
pub struct EffectPipeline {
    base: BaseEffect,
    strobe: StrobeScheduler,
    rotation: CircularRotationAnimator,
    rotation_lookahead: Option<CircularRotationAnimator>,
    compositor: FrameCompositor,
}

#[derive(Debug)]
pub struct RenderedFrame {
    pub frame: Frame,
    pub strobe_flash: bool,
}

#[derive(Debug)]
enum BaseEffect {
    Original,
    Rainbow(RainbowAnimator),
    MagentaShockwave(MagentaShockwaveAnimator),
}

impl EffectPipeline {
    pub fn new(
        flash_frames: usize,
        frame_interval: Duration,
        use_rotation_lookahead: bool,
    ) -> Self {
        Self {
            base: BaseEffect::Original,
            strobe: StrobeScheduler::new(flash_frames, frame_interval),
            rotation: CircularRotationAnimator::new(frame_interval),
            rotation_lookahead: use_rotation_lookahead
                .then(|| CircularRotationAnimator::new(frame_interval)),
            compositor: FrameCompositor::new(frame_interval),
        }
    }

    pub fn observe_lookahead(&mut self, snapshot: &Snapshot, at: Instant) {
        if let Some(lookahead) = self.rotation_lookahead.as_mut() {
            lookahead.observe_snapshot(snapshot, at, false, None);
        }
    }

    pub fn observe_snapshot(&mut self, snapshot: &Snapshot, at: Instant, verbose: bool) {
        self.strobe.observe_snapshot(snapshot, at, verbose);
        self.base.observe_snapshot(snapshot, at, verbose);
        self.rotation
            .observe_snapshot(snapshot, at, verbose, self.rotation_lookahead.as_ref());
    }

    pub fn frame_needed(&self, snapshot: &Snapshot, now: Instant) -> bool {
        self.strobe.frame_needed(snapshot, now)
            || self.compositor.frame_needed()
            || self.rotation.frame_needed()
            || self.base.frame_needed()
    }

    pub fn next_strobe_wakeup(&self, snapshot: &Snapshot, next_send: Instant) -> Option<Instant> {
        self.strobe.next_wakeup(snapshot, next_send)
    }

    pub fn render(
        &mut self,
        snapshot: &Snapshot,
        layout: LedLayout,
        snapshot_changed: bool,
        now: Instant,
    ) -> RenderedFrame {
        // Select the base effect source.
        let strobe_flash = self.strobe.should_flash_frame(snapshot, now);
        let base = self.base.render(snapshot, layout, now);

        // Render the optional rotation layer and compose it with the base source.
        let handoff_duration = self.rotation.take_handoff_duration();
        let rotation = self.rotation.render_frame(snapshot, layout, now);
        let mut frame = self.compositor.compose(
            CompositionRequest {
                base,
                rotation,
                snapshot_changed,
                strobe_flash,
                direct_smooth_rotation: self.rotation.direct_smooth_mode(),
                rotation_handoff_duration: handoff_duration,
            },
            now,
        );

        // Apply strobe last so it remains an overlay on every source type.
        if strobe_flash {
            apply_strobe(snapshot, layout, &mut frame);
        }

        RenderedFrame {
            frame,
            strobe_flash,
        }
    }

    pub fn frame_sent(&mut self, snapshot: &Snapshot, strobe_flash: bool, sent_at: Instant) {
        self.strobe.on_frame_sent(snapshot, strobe_flash, sent_at);
        self.rotation.on_frame_sent(sent_at);
        self.compositor.on_frame_sent(sent_at);
    }
}

impl BaseEffect {
    fn observe_snapshot(&mut self, snapshot: &Snapshot, at: Instant, verbose: bool) {
        if uses_rainbow(snapshot) {
            if !matches!(self, Self::Rainbow(_)) {
                if verbose {
                    eprintln!(
                        "rainbow: replacing solid green sections with a beat-reactive rotating rainbow and kick bloom"
                    );
                }
                *self = Self::Rainbow(RainbowAnimator::new(at));
            }
        } else if uses_magenta_shockwave(snapshot) {
            if !matches!(self, Self::MagentaShockwave(_)) {
                if verbose {
                    eprintln!(
                        "magenta shockwave: replacing the Default magenta/amber fill with subtle ribbons and paired side-impact waves"
                    );
                }
                *self = Self::MagentaShockwave(MagentaShockwaveAnimator::new(at));
            }
        } else {
            if verbose {
                match self {
                    Self::Original => {}
                    Self::Rainbow(_) => eprintln!("rainbow: returning to YARG zone colors"),
                    Self::MagentaShockwave(_) => {
                        eprintln!("magenta shockwave: returning to YARG zone colors");
                    }
                }
            }
            *self = Self::Original;
        }

        match self {
            Self::Original => {}
            Self::Rainbow(effect) => effect.observe_snapshot(snapshot, at),
            Self::MagentaShockwave(effect) => effect.observe_snapshot(snapshot, at),
        }
    }

    fn frame_needed(&self) -> bool {
        !matches!(self, Self::Original)
    }

    fn render(&mut self, snapshot: &Snapshot, layout: LedLayout, now: Instant) -> Frame {
        match self {
            Self::Original => render_snapshot(snapshot, layout),
            Self::Rainbow(effect) => effect.render_frame(snapshot, layout, now),
            Self::MagentaShockwave(effect) => effect.render_frame(snapshot, layout, now),
        }
    }
}
