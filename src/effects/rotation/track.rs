use std::time::{Duration, Instant};

use crate::frame::Frame;

use super::super::smoothing::smooth_duration;
use super::render::circular_rotation_pattern_frame;
use super::{CircularChannelPattern, Direction, YargColorChannel};

const DIRECT_ROTATION_PROVISIONAL_STEP: Duration = Duration::from_millis(400);
const MEASURED_STEP_WEIGHT: f64 = 0.25;

#[derive(Clone, Copy, Debug)]
struct TimedPattern {
    pattern: CircularChannelPattern,
    observed_at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CircularRotationHint {
    direction: Direction,
    pattern: CircularChannelPattern,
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

#[derive(Debug, Default)]
enum TrackState {
    #[default]
    Idle,
    Candidate(TimedPattern),
    Tracking(TrackedRotation),
}

impl TrackState {
    const fn last_observation(&self) -> Option<TimedPattern> {
        match self {
            Self::Idle => None,
            Self::Candidate(observation) => Some(*observation),
            Self::Tracking(rotation) => Some(rotation.last_observation),
        }
    }

    const fn rotation(&self) -> Option<&TrackedRotation> {
        match self {
            Self::Idle | Self::Candidate(_) => None,
            Self::Tracking(rotation) => Some(rotation),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum StepDuration {
    Provisional(Duration),
    Confirmed(Duration),
}

impl StepDuration {
    const fn value(self) -> Duration {
        match self {
            Self::Provisional(duration) | Self::Confirmed(duration) => duration,
        }
    }

    const fn reliable(self) -> Option<Duration> {
        match self {
            Self::Provisional(_) => None,
            Self::Confirmed(duration) => Some(duration),
        }
    }

    fn observe(self, measured: Duration) -> Self {
        Self::Confirmed(match self {
            Self::Provisional(_) => measured,
            Self::Confirmed(previous) => smooth_duration(previous, measured, MEASURED_STEP_WEIGHT),
        })
    }
}

#[derive(Debug)]
struct TrackedRotation {
    last_observation: TimedPattern,
    direction: Direction,
    step_duration: StepDuration,
    /// Present once there is enough evidence to replace the zone snapshots.
    motion: Option<RotationMotion>,
}

impl TrackedRotation {
    fn phase_at(&self, now: Instant) -> Option<f64> {
        let phase = self.motion.as_ref()?.phase;
        Some(phase.phase_at(now, self.direction, self.step_duration.value()))
    }
}

#[derive(Debug)]
struct RotationMotion {
    reference_pattern: CircularChannelPattern,
    phase: RotationPhase,
}

impl RotationMotion {
    fn next(
        continued: Option<&TrackedRotation>,
        previous: TimedPattern,
        current: TimedPattern,
        direction: Direction,
        step_duration: Duration,
        smooth_mode: bool,
    ) -> Self {
        let motion = continued.and_then(|rotation| rotation.motion.as_ref());
        let current_phase = continued.and_then(|rotation| rotation.phase_at(current.observed_at));

        let phase = if smooth_mode {
            RotationPhase::FreeRunning {
                anchor_at: current.observed_at,
                anchor_phase: current_phase.unwrap_or_else(|| direction.phase_step()),
            }
        } else {
            let previous_target = motion.and_then(|motion| motion.phase.target());

            RotationPhase::Stepped {
                target_phase: previous_target.unwrap_or(0.0) + direction.phase_step(),
                transition: Some(StepTransition {
                    from_phase: current_phase.unwrap_or(0.0),
                    started_at: current.observed_at,
                    duration: step_duration,
                }),
            }
        };

        Self {
            reference_pattern: motion.map_or(previous.pattern, |motion| motion.reference_pattern),
            phase,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum RotationPhase {
    Stepped {
        target_phase: f64,
        transition: Option<StepTransition>,
    },
    FreeRunning {
        anchor_at: Instant,
        anchor_phase: f64,
    },
}

impl RotationPhase {
    fn phase_at(self, now: Instant, direction: Direction, step_duration: Duration) -> f64 {
        match self {
            Self::Stepped {
                target_phase,
                transition,
            } => transition.map_or(target_phase, |transition| {
                transition.phase_at(now, target_phase)
            }),
            Self::FreeRunning {
                anchor_at,
                anchor_phase,
            } => {
                let elapsed = now.saturating_duration_since(anchor_at);
                anchor_phase
                    + direction.phase_step() * elapsed.as_secs_f64() / step_duration.as_secs_f64()
            }
        }
    }

    const fn target(self) -> Option<f64> {
        match self {
            Self::Stepped { target_phase, .. } => Some(target_phase),
            Self::FreeRunning { .. } => None,
        }
    }

    const fn frame_needed(self) -> bool {
        match self {
            Self::Stepped { transition, .. } => transition.is_some(),
            Self::FreeRunning { .. } => true,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct StepTransition {
    from_phase: f64,
    started_at: Instant,
    duration: Duration,
}

impl StepTransition {
    fn phase_at(self, now: Instant, target_phase: f64) -> f64 {
        let progress = if self.duration.is_zero() {
            1.0
        } else {
            now.saturating_duration_since(self.started_at).as_secs_f64()
                / self.duration.as_secs_f64()
        };

        self.from_phase + (target_phase - self.from_phase) * progress.clamp(0.0, 1.0)
    }

    fn is_complete(self, now: Instant) -> bool {
        now.saturating_duration_since(self.started_at) >= self.duration
    }
}

#[derive(Debug)]
pub struct CircularRotationTrack {
    channel: YargColorChannel,
    frame_interval: Duration,
    state: TrackState,
}

impl CircularRotationTrack {
    pub fn new(channel: YargColorChannel, frame_interval: Duration) -> Self {
        Self {
            channel,
            frame_interval,
            state: TrackState::default(),
        }
    }

    pub const fn channel(&self) -> YargColorChannel {
        self.channel
    }

    pub fn step_duration(&self) -> Option<Duration> {
        self.state
            .rotation()
            .map(|rotation| rotation.step_duration.value())
    }

    pub fn observe_pattern(
        &mut self,
        pattern: Option<CircularChannelPattern>,
        observation: &CircularRotationObservation,
    ) {
        let current = pattern.map(|pattern| TimedPattern {
            pattern,
            observed_at: observation.observed_at,
        });

        if observation.pattern_context_changed {
            self.reset(current, observation.verbose);
            return;
        }

        // Smooth rotations keep running through patterns that don't continue them.
        let keep_running = observation.smooth_mode && self.is_active();

        let Some(current) = current else {
            if !keep_running {
                self.reset(None, observation.verbose);
            }
            return;
        };

        let Some(previous) = self.state.last_observation() else {
            self.reset(Some(current), observation.verbose);
            return;
        };

        if current.pattern == previous.pattern {
            return;
        }

        if let Some(direction) = previous.pattern.direction_to(current.pattern) {
            self.observe_step(previous, current, direction, observation);
            return;
        }

        match &mut self.state {
            TrackState::Tracking(rotation) if keep_running => rotation.last_observation = current,
            _ => self.reset(Some(current), observation.verbose),
        }
    }

    fn observe_step(
        &mut self,
        previous: TimedPattern,
        current: TimedPattern,
        direction: Direction,
        observation: &CircularRotationObservation,
    ) {
        let was_active = self.is_active();
        let continued = self
            .state
            .rotation()
            .filter(|rotation| rotation.direction == direction);

        let step_duration = self.next_step_duration(continued, previous, current, observation);

        let lookahead_confirmed = observation.lookahead_hint.as_ref().is_some_and(|hint| {
            hint.direction == direction && hint.pattern.is_rotationally_equivalent(current.pattern)
        });

        let active =
            observation.smooth_mode || lookahead_confirmed || step_duration.reliable().is_some();

        let motion = active.then(|| {
            RotationMotion::next(
                continued,
                previous,
                current,
                direction,
                step_duration.value(),
                observation.smooth_mode,
            )
        });

        self.state = TrackState::Tracking(TrackedRotation {
            last_observation: current,
            direction,
            step_duration,
            motion,
        });

        if observation.verbose {
            self.log_transition(was_active);
        }
    }

    fn log_transition(&self, was_active: bool) {
        let started = self
            .state
            .rotation()
            .and_then(|rotation| Some((rotation, rotation.motion.as_ref()?)));

        match started {
            Some((rotation, motion)) if !was_active => self.log_started(rotation, motion),
            None if was_active => self.log_stopped(),
            _ => {}
        }
    }

    fn next_step_duration(
        &self,
        continued: Option<&TrackedRotation>,
        previous: TimedPattern,
        current: TimedPattern,
        observation: &CircularRotationObservation,
    ) -> StepDuration {
        let measured = current
            .observed_at
            .saturating_duration_since(previous.observed_at)
            .max(self.frame_interval);

        match continued {
            Some(rotation) => rotation.step_duration.observe(measured),
            None if observation.smooth_mode => StepDuration::Provisional(
                observation
                    .step_duration_hint
                    .unwrap_or(DIRECT_ROTATION_PROVISIONAL_STEP),
            ),
            None => StepDuration::Provisional(measured),
        }
    }

    fn motion(&self) -> Option<&RotationMotion> {
        self.state.rotation()?.motion.as_ref()
    }

    pub fn is_active(&self) -> bool {
        self.motion().is_some()
    }

    pub fn rotation_hint(&self) -> Option<CircularRotationHint> {
        self.state
            .rotation()
            .filter(|rotation| rotation.motion.is_some())
            .map(|rotation| CircularRotationHint {
                direction: rotation.direction,
                pattern: rotation.last_observation.pattern,
            })
    }

    pub fn reliable_step_duration(&self) -> Option<Duration> {
        self.state.rotation()?.step_duration.reliable()
    }

    pub fn frame_needed(&self) -> bool {
        self.motion()
            .is_some_and(|motion| motion.phase.frame_needed())
    }

    pub fn render_layer(&self, pixel_count: usize, now: Instant) -> Option<Frame> {
        let rotation = self.state.rotation()?;
        let pattern = rotation.motion.as_ref()?.reference_pattern;
        let phase = rotation.phase_at(now)?;

        Some(circular_rotation_pattern_frame(pixel_count, phase, pattern))
    }

    pub fn on_frame_sent(&mut self, now: Instant) {
        if let TrackState::Tracking(rotation) = &mut self.state
            && let Some(motion) = &mut rotation.motion
            && let RotationPhase::Stepped { transition, .. } = &mut motion.phase
        {
            *transition = transition.filter(|transition| !transition.is_complete(now));
        }
    }

    fn reset(&mut self, observation: Option<TimedPattern>, verbose: bool) {
        if verbose && self.is_active() {
            self.log_stopped();
        }

        self.state = observation.map_or(TrackState::Idle, TrackState::Candidate);
    }

    fn log_started(&self, rotation: &TrackedRotation, motion: &RotationMotion) {
        let direction = rotation.direction;

        let behavior = match motion.phase {
            RotationPhase::FreeRunning { .. } => "free-running at",
            RotationPhase::Stepped { .. } => "smoothing over",
        };

        eprintln!(
            "circular rotation: detected {} channel pattern with {} light(s) moving in {direction} zone order; {behavior} {:.1} ms per zone",
            self.channel,
            rotation.last_observation.pattern.active_count(),
            rotation.step_duration.value().as_secs_f64() * 1_000.0
        );
    }

    fn log_stopped(&self) {
        eprintln!(
            "circular rotation: {} channel stopped; returning it to zone snapshots",
            self.channel
        );
    }
}
