use std::time::{Duration, Instant};

use crate::color::Rgb;
use crate::frame::Frame;

#[derive(Debug, Default)]
pub struct OutputSmoother {
    rendered_at: Option<Instant>,
    output: Frame,
}

impl OutputSmoother {
    pub fn render(
        &mut self,
        target: Frame,
        now: Instant,
        rise_time: Duration,
        fall_time: Duration,
        initialize: impl FnOnce(&mut Frame),
    ) -> Frame {
        if self.output.len() != target.len() {
            self.output = Frame::black(target.len());
            initialize(&mut self.output);
            self.rendered_at = Some(now);
        }

        let elapsed = self
            .rendered_at
            .map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
        let rise_alpha = smoothing_alpha(elapsed, rise_time);
        let fall_alpha = smoothing_alpha(elapsed, fall_time);

        for (output, target) in self
            .output
            .as_mut_slice()
            .iter_mut()
            .zip(target.into_pixels())
        {
            *output = smooth_rgb(*output, target, rise_alpha, fall_alpha);
        }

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
    1.0 - (-elapsed.as_secs_f32() / time_constant.as_secs_f32()).exp()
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

    previous + (target - previous) * alpha
}
