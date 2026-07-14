use std::time::{Duration, Instant};

use crate::frame::Frame;
use crate::stagekit::{LedLayout, Snapshot, apply_strobe, render_snapshot};

use super::compositor::{CompositionRequest, FrameCompositor};
use super::magenta_shockwave::MagentaShockwaveAnimator;
use super::rainbow::RainbowAnimator;
use super::rotation::CircularRotationAnimator;
use super::strobe::StrobeScheduler;

#[derive(Debug)]
pub struct EffectPipeline {
    replacements: ReplacementEffects,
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

#[derive(Debug, Default)]
struct ReplacementEffects {
    rainbow: RainbowAnimator,
    magenta_shockwave: MagentaShockwaveAnimator,
}

impl EffectPipeline {
    pub fn new(
        flash_frames: usize,
        frame_interval: Duration,
        use_rotation_lookahead: bool,
    ) -> Self {
        Self {
            replacements: ReplacementEffects::default(),
            strobe: StrobeScheduler::new(flash_frames, frame_interval),
            rotation: CircularRotationAnimator::new(frame_interval),
            rotation_lookahead: use_rotation_lookahead
                .then(|| CircularRotationAnimator::new(frame_interval)),
            compositor: FrameCompositor::default(),
        }
    }

    pub fn observe_lookahead(&mut self, snapshot: &Snapshot, at: Instant) {
        if let Some(lookahead) = self.rotation_lookahead.as_mut() {
            lookahead.observe_snapshot(snapshot, at, false, None);
        }
    }

    pub fn observe_snapshot(&mut self, snapshot: &Snapshot, at: Instant, verbose: bool) {
        self.strobe.observe_snapshot(snapshot, at, verbose);
        self.replacements.observe_snapshot(snapshot, at, verbose);
        self.rotation
            .observe_snapshot(snapshot, at, verbose, self.rotation_lookahead.as_ref());
    }

    pub fn frame_needed(&self, snapshot: &Snapshot, now: Instant) -> bool {
        self.strobe.frame_needed(snapshot, now)
            || self.compositor.frame_needed()
            || self.rotation.frame_needed()
            || self.replacements.frame_needed()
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
        let base = self
            .replacements
            .render(snapshot, layout, now)
            .unwrap_or_else(|| render_snapshot(snapshot, layout));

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

impl ReplacementEffects {
    fn observe_snapshot(&mut self, snapshot: &Snapshot, at: Instant, verbose: bool) {
        self.rainbow.observe_snapshot(snapshot, at, verbose);
        self.magenta_shockwave
            .observe_snapshot(snapshot, at, verbose);
    }

    fn frame_needed(&self) -> bool {
        self.rainbow.frame_needed() || self.magenta_shockwave.frame_needed()
    }

    fn render(&mut self, snapshot: &Snapshot, layout: LedLayout, now: Instant) -> Option<Frame> {
        if self.rainbow.frame_needed() {
            self.rainbow.render_frame(snapshot, layout, now)
        } else {
            self.magenta_shockwave.render_frame(snapshot, layout, now)
        }
    }
}
