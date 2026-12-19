use std::ops::Range;

use itertools::izip;

use crate::color::Rgb;

#[derive(Clone, PartialEq)]
pub struct Frame {
    pixels: Box<[Rgb]>,
}

impl Frame {
    pub fn black(pixel_count: usize) -> Self {
        Self::solid(pixel_count, Rgb::BLACK)
    }

    pub fn solid(pixel_count: usize, color: Rgb) -> Self {
        Self {
            pixels: vec![color; pixel_count].into_boxed_slice(),
        }
    }

    pub fn as_slice(&self) -> &[Rgb] {
        &self.pixels
    }

    pub fn zip(&self, other: &Self) -> impl Iterator<Item = (Rgb, Rgb)> {
        izip!(&self.pixels, &other.pixels).map(|(&left, &right)| (left, right))
    }

    pub fn zip_apply(&mut self, other: &Self, operation: impl Fn(Rgb, Rgb) -> Rgb) {
        for (pixel, &other) in izip!(&mut self.pixels, &other.pixels) {
            *pixel = operation(*pixel, other);
        }
    }

    pub fn fill(&mut self, range: Range<usize>, color: Rgb) {
        self.pixels[range].fill(color);
    }
}

impl FromIterator<Rgb> for Frame {
    fn from_iter<T: IntoIterator<Item = Rgb>>(iter: T) -> Self {
        Self {
            pixels: iter.into_iter().collect(),
        }
    }
}
