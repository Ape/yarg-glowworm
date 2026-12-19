use std::ops::Range;

use crate::color::Rgb;

#[derive(Clone, Default, PartialEq)]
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

    pub fn map(self, operation: impl Fn(Rgb) -> Rgb) -> Self {
        self.pixels.into_iter().map(operation).collect()
    }

    pub fn len(&self) -> usize {
        self.pixels.len()
    }

    pub fn zip(&self, other: &Self) -> impl Iterator<Item = (Rgb, Rgb)> {
        self.pixels
            .iter()
            .copied()
            .zip(other.pixels.iter().copied())
    }

    pub fn zip_apply(&mut self, other: &Self, operation: impl Fn(Rgb, Rgb) -> Rgb) {
        for (pixel, &other) in self.pixels.iter_mut().zip(&other.pixels) {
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
