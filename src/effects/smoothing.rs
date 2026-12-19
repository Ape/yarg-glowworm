use std::time::{Duration, Instant};

use crate::color::Rgb;
use crate::frame::Frame;

use super::animation::mix;

pub struct OutputSmoother {
    rise_time: Duration,
    fall_time: Duration,
    rendered_at: Option<Instant>,
    output: Frame,
}

impl OutputSmoother {
    pub fn new(rise_time: Duration, fall_time: Duration) -> Self {
        Self {
            rise_time,
            fall_time,
            rendered_at: None,
            output: Frame::default(),
        }
    }

    pub fn render(
        &mut self,
        target: &Frame,
        now: Instant,
        initialize: impl FnOnce() -> Frame,
    ) -> Frame {
        if self.output.len() != target.len() {
            self.output = initialize();
            self.rendered_at = Some(now);
        }

        let elapsed = self
            .rendered_at
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
        let rise_alpha = smoothing_alpha(elapsed, self.rise_time);
        let fall_alpha = smoothing_alpha(elapsed, self.fall_time);

        self.output.zip_apply(target, |previous, target| {
            smooth_rgb(previous, target, rise_alpha, fall_alpha)
        });

        self.rendered_at = Some(now);
        self.output.clone()
    }
}

pub fn smooth_duration(previous: Duration, measured: Duration, measured_weight: f64) -> Duration {
    Duration::from_secs_f64(
        previous.as_secs_f64() * (1.0 - measured_weight) + measured.as_secs_f64() * measured_weight,
    )
}

fn smoothing_alpha(elapsed: Duration, time_constant: Duration) -> f32 {
    1.0 - (-elapsed.div_duration_f32(time_constant)).exp()
}

fn smooth_rgb(previous: Rgb, target: Rgb, rise_alpha: f32, fall_alpha: f32) -> Rgb {
    previous.zip_map(target, |previous, target| {
        smooth_channel(previous, target, rise_alpha, fall_alpha)
    })
}

fn smooth_channel(previous: f32, target: f32, rise_alpha: f32, fall_alpha: f32) -> f32 {
    let alpha = if target >= previous {
        rise_alpha
    } else {
        fall_alpha
    };

    mix(previous, target, alpha)
}
