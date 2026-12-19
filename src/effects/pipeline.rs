use std::time::{Duration, Instant};

use crate::frame::Frame;
use crate::stagekit::{LedLayout, Snapshot, apply_strobe, render_snapshot};

use super::beat::{BeatObservation, BeatTracker};
use super::compositor::{CompositionRequest, FrameCompositor};
use super::magenta_shockwave::{MagentaShockwaveAnimator, uses_magenta_shockwave};
use super::rainbow::{RainbowAnimator, uses_rainbow};
use super::rotation::{CircularRotationAnimator, RotationPass};
use super::strobe::StrobeScheduler;

pub struct EffectPipeline {
    layout: LedLayout,
    snapshot_pending: bool,
    beat: BeatTracker,
    base: BaseEffect,
    strobe: StrobeScheduler,
    rotation: CircularRotationAnimator,
    rotation_lookahead: Option<CircularRotationAnimator>,
    compositor: FrameCompositor,
}

pub struct RenderedFrame {
    pub frame: Frame,
    pub strobe_flash: bool,
}

enum BaseEffect {
    Original,
    Rainbow(RainbowAnimator),
    MagentaShockwave(MagentaShockwaveAnimator),
}

impl EffectPipeline {
    pub fn new(
        layout: LedLayout,
        flash_frames: u32,
        frame_interval: Duration,
        use_rotation_lookahead: bool,
    ) -> Self {
        Self {
            layout,
            snapshot_pending: false,
            beat: BeatTracker::default(),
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
            lookahead.observe_snapshot(snapshot, at, RotationPass::Lookahead);
        }
    }

    pub fn observe_snapshot(&mut self, snapshot: &Snapshot, at: Instant) {
        let beat = self.beat.observe_snapshot(snapshot, at);
        self.strobe.observe_snapshot(snapshot, beat, at);
        self.base.observe_snapshot(snapshot, beat, at);
        self.rotation.observe_snapshot(
            snapshot,
            at,
            RotationPass::Playback(self.rotation_lookahead.as_ref()),
        );
        self.snapshot_pending = true;
    }

    pub fn frame_needed(&self, now: Instant) -> bool {
        self.snapshot_pending
            || self.strobe.frame_needed(now)
            || self.compositor.frame_needed()
            || self.rotation.frame_needed()
            || self.base.frame_needed()
    }

    pub fn next_wakeup(&self, now: Instant, next_send: Instant) -> Option<Instant> {
        if self.frame_needed(now) {
            Some(next_send)
        } else {
            self.strobe.next_wakeup(next_send)
        }
    }

    pub fn render(&mut self, snapshot: &Snapshot, now: Instant) -> RenderedFrame {
        // Select the base effect source.
        let strobe_flash = self.strobe.should_flash_frame(now);
        let base = self.base.render(snapshot, self.layout, now);

        // Render the optional rotation layer and compose it with the base source.
        let rotation = self.rotation.render_frame(snapshot, self.layout, now);
        let mut frame = self.compositor.compose(
            CompositionRequest {
                base,
                rotation,
                snapshot_pending: self.snapshot_pending,
                strobe_flash,
            },
            now,
        );

        // Apply strobe last so it remains an overlay on every source type.
        if strobe_flash {
            apply_strobe(snapshot, self.layout, &mut frame);
        }

        RenderedFrame {
            frame,
            strobe_flash,
        }
    }

    pub fn frame_sent(&mut self, strobe_flash: bool, sent_at: Instant) {
        self.strobe.on_frame_sent(strobe_flash, sent_at);
        self.rotation.on_frame_sent(sent_at);
        self.compositor.on_frame_sent(sent_at);
        self.snapshot_pending = false;
    }
}

impl BaseEffect {
    fn observe_snapshot(&mut self, snapshot: &Snapshot, beat: BeatObservation, at: Instant) {
        if uses_rainbow(snapshot) {
            if !matches!(self, Self::Rainbow(_)) {
                log::debug!(
                    "rainbow: replacing solid green sections with a beat-reactive rotating rainbow and kick bloom"
                );
                *self = Self::Rainbow(RainbowAnimator::new(beat.period, at));
            }
        } else if uses_magenta_shockwave(snapshot) {
            if !matches!(self, Self::MagentaShockwave(_)) {
                log::debug!(
                    "magenta shockwave: replacing the Default magenta/amber fill with subtle ribbons and paired side-impact waves"
                );
                *self = Self::MagentaShockwave(MagentaShockwaveAnimator::new(at));
            }
        } else {
            match self {
                Self::Original => {}
                Self::Rainbow(_) => log::debug!("rainbow: returning to YARG zone colors"),
                Self::MagentaShockwave(_) => {
                    log::debug!("magenta shockwave: returning to YARG zone colors");
                }
            }
            *self = Self::Original;
        }

        match self {
            Self::Original => {}
            Self::Rainbow(effect) => effect.observe_snapshot(snapshot, beat, at),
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
