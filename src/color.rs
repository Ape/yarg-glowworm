use std::ops::{Add, Mul};

use palette::{LinSrgb, Mix, Srgb};

/// Floating-point, sRGB-encoded color used by rendering and effects.
///
/// Components are normally in `0.0..=1.0`. Intermediate effect calculations may carry values
/// outside that range; conversion to [`LedRgb`] clamps only at the output boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(transparent)]
pub struct Rgb(Srgb<f32>);

impl Rgb {
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0);
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0);

    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self(Srgb::new(r, g, b))
    }

    pub fn from_u8(r: u8, g: u8, b: u8) -> Self {
        Self(Srgb::new(r, g, b).into_format())
    }

    pub fn is_on(self) -> bool {
        self.0.red != 0.0 || self.0.green != 0.0 || self.0.blue != 0.0
    }

    pub fn max_channel(self) -> f32 {
        self.0.red.max(self.0.green).max(self.0.blue)
    }

    pub const fn into_array(self) -> [f32; 3] {
        [self.0.red, self.0.green, self.0.blue]
    }

    pub fn map(self, mut operation: impl FnMut(f32) -> f32) -> Self {
        Self::new(
            operation(self.0.red),
            operation(self.0.green),
            operation(self.0.blue),
        )
    }

    pub fn zip_map(self, other: Self, mut operation: impl FnMut(f32, f32) -> f32) -> Self {
        Self::new(
            operation(self.0.red, other.0.red),
            operation(self.0.green, other.0.green),
            operation(self.0.blue, other.0.blue),
        )
    }

    pub fn blend(self, target: Self, progress: f32) -> Self {
        Self(Mix::mix(self.0, target.0, progress))
    }

    pub fn max(self, other: Self) -> Self {
        self.zip_map(other, f32::max)
    }

    pub fn add_clamped(self, other: Self) -> Self {
        self.zip_map(other, |left, right| (left + right).min(1.0))
    }

    pub fn compensate_for_led_output(self, amount: f32) -> Self {
        let channels = self
            .map(|channel| channel.clamp(0.0, 1.0))
            .0
            .into_components();
        let compensated = Self(Srgb::from_linear(LinSrgb::from_components(channels)));

        self.blend(compensated, amount)
    }

    pub fn to_led_rgb(self) -> LedRgb {
        let encoded = self.map(|channel| channel.clamp(0.0, 1.0)).0;
        let linear: LinSrgb<f32> = encoded.into_linear();

        LedRgb(linear.into_format())
    }
}

impl Add for Rgb {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

impl Mul<f32> for Rgb {
    type Output = Self;

    fn mul(self, scale: f32) -> Self {
        Self(self.0 * scale)
    }
}

impl From<Srgb<f32>> for Rgb {
    fn from(rgb: Srgb<f32>) -> Self {
        Self(rgb)
    }
}

/// Quantized, approximately linear LED/PWM values sent to Glow Worm.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(transparent)]
pub struct LedRgb(LinSrgb<u8>);

impl LedRgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self(LinSrgb::new(r, g, b))
    }

    pub const fn to_u24(self) -> u32 {
        ((self.0.red as u32) << 16) | ((self.0.green as u32) << 8) | self.0.blue as u32
    }
}
