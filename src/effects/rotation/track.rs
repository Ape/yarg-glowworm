use std::time::{Duration, Instant};

use crate::frame::Frame;

use super::super::smoothing::smooth_duration;
use super::render::circular_rotation_pattern_frame;
use super::{CircularChannelPattern, YargColorChannel};

const ROTATION_CONFIRM_STEPS: usize = 2;
const DIRECT_ROTATION_PROVISIONAL_STEP: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug)]
struct TimedCircularChannelPattern {
    pattern: CircularChannelPattern,
    observed_at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CircularRotationHint {
    direction: i8,
    pattern: CircularChannelPattern,
}

#[derive(Clone, Copy, Debug)]
struct CircularRotationTransition {
    from_phase: f64,
    to_phase: f64,
    started_at: Instant,
    duration: Duration,
}

#[derive(Clone, Copy, Debug)]
pub struct CircularRotationObservation {
    pub observed_at: Instant,
    pub verbose: bool,
    pub lookahead_hint: Option<CircularRotationHint>,
    pub smooth_mode: bool,
    pub pattern_context_changed: bool,
    pub step_duration_hint: Option<Duration>,
}

impl CircularRotationTransition {
    fn phase_at(self, now: Instant) -> f64 {
        let progress = if self.duration.is_zero() {
            1.0
        } else {
            now.saturating_duration_since(self.started_at).as_secs_f64()
                / self.duration.as_secs_f64()
        };

        self.from_phase + (self.to_phase - self.from_phase) * progress.clamp(0.0, 1.0)
    }

    fn is_complete(self, now: Instant) -> bool {
        now.saturating_duration_since(self.started_at) >= self.duration
    }
}

#[derive(Clone, Copy, Debug, Default)]
enum RotationDetection {
    #[default]
    Idle,
    Candidate(TimedCircularChannelPattern),
    Tracking(TrackingRotation),
}

#[derive(Clone, Copy, Debug)]
struct TrackingRotation {
    last_observation: TimedCircularChannelPattern,
    direction: i8,
    consecutive_steps: usize,
    lookahead_confirmed: bool,
    step_duration: Duration,
    step_duration_confirmed: bool,
}

impl RotationDetection {
    fn last_observation(self) -> Option<TimedCircularChannelPattern> {
        match self {
            Self::Idle => None,
            Self::Candidate(observation) => Some(observation),
            Self::Tracking(rotation) => Some(rotation.last_observation),
        }
    }

    fn direction(self) -> Option<i8> {
        match self {
            Self::Idle | Self::Candidate(_) => None,
            Self::Tracking(rotation) => Some(rotation.direction),
        }
    }

    fn step_duration(self) -> Option<Duration> {
        match self {
            Self::Idle | Self::Candidate(_) => None,
            Self::Tracking(rotation) => Some(rotation.step_duration),
        }
    }

    fn is_confirmed(self, smooth_mode: bool) -> bool {
        let Self::Tracking(rotation) = self else {
            return false;
        };
        let required_steps = if smooth_mode {
            1
        } else {
            ROTATION_CONFIRM_STEPS
        };

        rotation.consecutive_steps >= required_steps
    }

    fn is_active(self, smooth_mode: bool) -> bool {
        self.is_confirmed(smooth_mode)
            || matches!(
                self,
                Self::Tracking(TrackingRotation {
                    lookahead_confirmed: true,
                    ..
                })
            )
    }

    fn confirmed_hint(self, smooth_mode: bool) -> Option<CircularRotationHint> {
        if !self.is_confirmed(smooth_mode) {
            return None;
        }
        let Self::Tracking(rotation) = self else {
            return None;
        };

        Some(CircularRotationHint {
            direction: rotation.direction,
            pattern: rotation.last_observation.pattern,
        })
    }

    fn reliable_step_duration(self) -> Option<Duration> {
        let Self::Tracking(rotation) = self else {
            return None;
        };

        rotation
            .step_duration_confirmed
            .then_some(rotation.step_duration)
    }
}

#[derive(Debug, Default)]
enum RotationMotion {
    #[default]
    Inactive,
    Stepped {
        reference_pattern: CircularChannelPattern,
        settled_phase: f64,
        target_phase: f64,
        transition: Option<CircularRotationTransition>,
    },
    FreeRunning {
        reference_pattern: CircularChannelPattern,
        anchor_at: Instant,
        anchor_phase: f64,
    },
}

impl RotationMotion {
    fn reference_pattern(&self) -> Option<CircularChannelPattern> {
        match self {
            Self::Inactive => None,
            Self::Stepped {
                reference_pattern, ..
            }
            | Self::FreeRunning {
                reference_pattern, ..
            } => Some(*reference_pattern),
        }
    }

    fn stepped_phase(&self, now: Instant) -> Option<f64> {
        let Self::Stepped {
            settled_phase,
            transition,
            ..
        } = self
        else {
            return None;
        };

        Some(transition.map_or(*settled_phase, |transition| transition.phase_at(now)))
    }

    fn target_phase(&self) -> Option<f64> {
        match self {
            Self::Stepped { target_phase, .. } => Some(*target_phase),
            Self::Inactive | Self::FreeRunning { .. } => None,
        }
    }

    fn free_running_phase(
        &self,
        now: Instant,
        direction: Option<i8>,
        step_duration: Duration,
    ) -> Option<f64> {
        let Self::FreeRunning {
            anchor_at,
            anchor_phase,
            ..
        } = self
        else {
            return None;
        };

        Some(
            anchor_phase
                + f64::from(direction?) * now.saturating_duration_since(*anchor_at).as_secs_f64()
                    / step_duration.as_secs_f64(),
        )
    }

    fn transition_pending(&self) -> bool {
        matches!(
            self,
            Self::Stepped {
                transition: Some(_),
                ..
            }
        )
    }

    fn complete_transition(&mut self, now: Instant) {
        let Self::Stepped {
            settled_phase,
            transition,
            ..
        } = self
        else {
            return;
        };
        let Some(active_transition) = *transition else {
            return;
        };

        if active_transition.is_complete(now) {
            *settled_phase = active_transition.to_phase;
            *transition = None;
        }
    }
}

#[derive(Debug)]
pub struct CircularRotationTrack {
    channel: YargColorChannel,
    frame_interval: Duration,
    smooth_mode: bool,
    detection: RotationDetection,
    motion: RotationMotion,
}

impl CircularRotationTrack {
    pub fn new(channel: YargColorChannel, frame_interval: Duration) -> Self {
        Self {
            channel,
            frame_interval,
            smooth_mode: false,
            detection: RotationDetection::default(),
            motion: RotationMotion::default(),
        }
    }

    pub const fn channel(&self) -> YargColorChannel {
        self.channel
    }

    pub const fn frame_interval(&self) -> Duration {
        self.frame_interval
    }

    pub fn step_duration(&self) -> Option<Duration> {
        self.detection.step_duration()
    }

    pub fn observe_pattern(
        &mut self,
        pattern: Option<CircularChannelPattern>,
        observation: CircularRotationObservation,
    ) {
        let CircularRotationObservation {
            observed_at,
            verbose,
            lookahead_hint,
            smooth_mode,
            pattern_context_changed,
            step_duration_hint,
        } = observation;
        let was_active = self.is_active();

        if pattern_context_changed {
            self.smooth_mode = smooth_mode;
            self.reset(
                pattern.map(|pattern| timed(pattern, observed_at)),
                was_active,
                verbose,
            );
            return;
        }
        if self.smooth_mode != smooth_mode && !was_active {
            self.reset(None, false, verbose);
        }
        self.smooth_mode = smooth_mode;

        let Some(pattern) = pattern else {
            if self.smooth_mode && was_active {
                return;
            }
            self.reset(None, was_active, verbose);
            return;
        };

        let Some(previous) = self.detection.last_observation() else {
            self.reset(Some(timed(pattern, observed_at)), was_active, verbose);
            return;
        };

        if pattern == previous.pattern {
            return;
        }

        let Some(direction) = circular_pattern_direction(previous.pattern, pattern) else {
            if self.smooth_mode && was_active {
                let RotationDetection::Tracking(rotation) = &mut self.detection else {
                    unreachable!("an active rotation must have a tracked direction");
                };
                rotation.last_observation = timed(pattern, observed_at);
                return;
            }
            self.reset(Some(timed(pattern, observed_at)), was_active, verbose);
            return;
        };

        let continuing_smooth_phase =
            (self.smooth_mode && was_active && self.detection.direction() == Some(direction))
                .then(|| {
                    self.motion.free_running_phase(
                        observed_at,
                        self.detection.direction(),
                        self.step_duration_or_frame_interval(),
                    )
                })
                .flatten();
        let measured_duration = observed_at
            .saturating_duration_since(previous.observed_at)
            .max(self.frame_interval);

        let continuing_direction = matches!(
            self.detection,
            RotationDetection::Tracking(TrackingRotation {
                direction: tracked_direction,
                ..
            }) if tracked_direction == direction
        );
        let mut tracking = if continuing_direction {
            let RotationDetection::Tracking(mut rotation) = self.detection else {
                unreachable!("continuing direction requires a tracked rotation");
            };
            rotation.consecutive_steps = rotation.consecutive_steps.saturating_add(1);
            rotation.step_duration = if rotation.step_duration_confirmed {
                smooth_duration(rotation.step_duration, measured_duration, 0.25)
            } else {
                rotation.step_duration_confirmed = true;
                measured_duration
            };
            rotation
        } else {
            self.motion = RotationMotion::Inactive;
            TrackingRotation {
                last_observation: timed(pattern, observed_at),
                direction,
                consecutive_steps: 1,
                lookahead_confirmed: false,
                step_duration: if self.smooth_mode {
                    step_duration_hint.unwrap_or(DIRECT_ROTATION_PROVISIONAL_STEP)
                } else {
                    measured_duration
                },
                step_duration_confirmed: false,
            }
        };

        tracking.last_observation = timed(pattern, observed_at);
        tracking.lookahead_confirmed = lookahead_hint.is_some_and(|hint| {
            hint.direction == direction && hint.pattern.is_rotationally_equivalent(pattern)
        });
        self.detection = RotationDetection::Tracking(tracking);

        if !self.is_active() {
            if was_active {
                self.log_stopped(verbose);
            }
            return;
        }

        if self.smooth_mode {
            let (reference_pattern, anchor_phase) = continuing_smooth_phase.map_or_else(
                || (previous.pattern, f64::from(direction)),
                |phase| {
                    (
                        self.motion.reference_pattern().unwrap_or(previous.pattern),
                        phase,
                    )
                },
            );
            self.motion = RotationMotion::FreeRunning {
                reference_pattern,
                anchor_at: observed_at,
                anchor_phase,
            };

            if !was_active && verbose {
                self.log_started(
                    pattern,
                    direction,
                    "free-running at",
                    self.step_duration_or_frame_interval(),
                );
            }
            return;
        }

        let from_phase = if was_active {
            self.motion
                .stepped_phase(observed_at)
                .or_else(|| self.motion.target_phase())
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let to_phase = if was_active {
            self.motion.target_phase().unwrap_or(from_phase) + f64::from(direction)
        } else {
            f64::from(direction)
        };
        let duration = self.step_duration_or_frame_interval();
        let reference_pattern = if was_active {
            self.motion.reference_pattern().unwrap_or(previous.pattern)
        } else {
            previous.pattern
        };
        self.motion = RotationMotion::Stepped {
            reference_pattern,
            settled_phase: from_phase,
            target_phase: to_phase,
            transition: Some(CircularRotationTransition {
                from_phase,
                to_phase,
                started_at: observed_at,
                duration,
            }),
        };

        if !was_active && verbose {
            self.log_started(pattern, direction, "smoothing over", duration);
        }
    }

    pub fn is_active(&self) -> bool {
        self.detection.is_active(self.smooth_mode)
    }

    pub fn confirmed_hint(&self) -> Option<CircularRotationHint> {
        self.detection.confirmed_hint(self.smooth_mode)
    }

    pub fn reliable_step_duration(&self) -> Option<Duration> {
        self.detection.reliable_step_duration()
    }

    pub fn frame_needed(&self) -> bool {
        self.motion.transition_pending()
            || (matches!(self.motion, RotationMotion::FreeRunning { .. }) && self.is_active())
    }

    pub fn render_layer(&self, pixel_count: usize, now: Instant) -> Option<Frame> {
        if !self.is_active() {
            return None;
        }

        let pattern = self.motion.reference_pattern()?;
        let phase = match &self.motion {
            RotationMotion::Inactive => None,
            RotationMotion::Stepped { .. } => self.motion.stepped_phase(now),
            RotationMotion::FreeRunning { .. } => self.motion.free_running_phase(
                now,
                self.detection.direction(),
                self.step_duration_or_frame_interval(),
            ),
        }?;

        Some(circular_rotation_pattern_frame(pixel_count, phase, pattern))
    }

    pub fn on_frame_sent(&mut self, now: Instant) {
        self.motion.complete_transition(now);
    }

    fn step_duration_or_frame_interval(&self) -> Duration {
        self.detection
            .step_duration()
            .unwrap_or(self.frame_interval)
    }

    fn reset(
        &mut self,
        observation: Option<TimedCircularChannelPattern>,
        was_active: bool,
        verbose: bool,
    ) {
        self.detection = observation.map_or(RotationDetection::Idle, |observation| {
            RotationDetection::Candidate(observation)
        });
        self.motion = RotationMotion::Inactive;

        if was_active {
            self.log_stopped(verbose);
        }
    }

    fn log_started(
        &self,
        pattern: CircularChannelPattern,
        direction: i8,
        behavior: &str,
        duration: Duration,
    ) {
        let direction_name = if direction > 0 {
            "ascending"
        } else {
            "descending"
        };
        eprintln!(
            "circular rotation: detected {} channel pattern with {} light(s) moving in {direction_name} zone order; {behavior} {:.1} ms per zone",
            self.channel,
            pattern.active_count(),
            duration.as_secs_f64() * 1_000.0
        );
    }

    fn log_stopped(&self, verbose: bool) {
        if verbose {
            eprintln!(
                "circular rotation: {} channel stopped; returning it to zone snapshots",
                self.channel
            );
        }
    }
}

fn timed(pattern: CircularChannelPattern, observed_at: Instant) -> TimedCircularChannelPattern {
    TimedCircularChannelPattern {
        pattern,
        observed_at,
    }
}

fn circular_pattern_direction(
    previous: CircularChannelPattern,
    current: CircularChannelPattern,
) -> Option<i8> {
    match (
        previous.rotated(1) == current,
        previous.rotated(-1) == current,
    ) {
        (true, false) => Some(1),
        (false, true) => Some(-1),
        _ => None,
    }
}
