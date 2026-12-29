//! Float images: what renderers return and exporters write.

use crate::math::pow;
use serde::{Deserialize, Serialize};

/// Linear RGBA, row by row from the top left.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[f32; 4]>,
}

impl Image {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![[0.0, 0.0, 0.0, 1.0]; width as usize * height as usize],
        }
    }

    pub fn get(&self, x: u32, y: u32) -> [f32; 4] {
        self.pixels[(y * self.width + x) as usize]
    }

    pub fn set(&mut self, x: u32, y: u32, pixel: [f32; 4]) {
        self.pixels[(y * self.width + x) as usize] = pixel;
    }

    /// 8-bit sRGB bytes (RGBA), clamped, without tone mapping.
    pub fn to_srgb8(&self) -> Vec<u8> {
        let encode = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            let s = if v <= 0.003_130_8 {
                v * 12.92
            } else {
                1.055 * pow(v, 1.0 / 2.4) - 0.055
            };
            (s * 255.0 + 0.5) as u8
        };
        self.pixels
            .iter()
            .flat_map(|p| {
                [
                    encode(p[0]),
                    encode(p[1]),
                    encode(p[2]),
                    (p[3].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                ]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_srgb() {
        let mut image = Image::new(2, 1);
        image.set(1, 0, [0.5, 1.0, 2.0, 1.0]);
        assert_eq!(image.to_srgb8(), [0, 0, 0, 255, 188, 255, 255, 255]);
    }
}
