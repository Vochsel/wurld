//! The path tracer a tile at a time, for hosts that must stay responsive while it works:
//! the browser without WebGPU renders this way, in a worker or several.
//!
//! A [`TileRender`] builds the scene once. Each [`TileRender::tile`] is the beauty of a
//! rectangle of the picture, bit for bit what [`crate::render`] gives there: a pixel's
//! samples depend on the seed and the pixel alone, so tiles may be traced in any order,
//! and by different workers that each built the same scene.

use crate::integrator::World;
use crate::sampler::Sampler;
use crate::{Lens, RenderSettings, mix_camera, prepare, render_camera};
use wurld_core::{Camera, Scene, Vec3};

/// A scene built for rendering in tiles.
pub struct TileRender {
    world: World,
    camera: Camera,
    close: Option<Camera>,
    open: Lens,
    camera_water: Option<usize>,
    width: u32,
    height: u32,
    samples: u32,
    seed: u32,
    shutter: f32,
}

impl TileRender {
    /// Builds what [`crate::render`] builds for the same scene and settings.
    pub fn new(scene: &Scene, settings: &RenderSettings) -> Self {
        let (width, height) = (settings.width.max(1), settings.height.max(1));
        let camera = render_camera(scene, settings);
        let world = prepare(scene, settings, &camera);
        let shutter = settings.shutter.max(0.0);
        Self {
            camera_water: world.water_at(camera.position),
            open: Lens::new(&camera, width as f32 / height as f32),
            close: settings.camera_close.clone().filter(|_| shutter > 0.0),
            world,
            camera,
            width,
            height,
            samples: settings.samples.max(1),
            seed: settings.seed,
            shutter,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// The linear colour of one pixel, all its samples averaged.
    fn pixel(&self, x: u32, y: u32) -> Vec3 {
        let aspect = self.width as f32 / self.height as f32;
        let mut beauty = Vec3::ZERO;
        for s in 0..self.samples {
            let mut sampler = Sampler::new(self.seed, y * self.width + x, s);
            let jitter = sampler.next2();
            let lens_sample = sampler.next2();
            let shutter_sample = sampler.next1();
            let (jx, jy) = if s == 0 { (0.5, 0.5) } else { (jitter[0], jitter[1]) };
            let sx = (x as f32 + jx) / self.width as f32 * 2.0 - 1.0;
            let sy = 1.0 - (y as f32 + jy) / self.height as f32 * 2.0;
            let time = self.shutter * shutter_sample;
            let (o, d) = match &self.close {
                Some(end) if shutter_sample > 0.0 => {
                    Lens::new(&mix_camera(&self.camera, end, shutter_sample), aspect).ray(sx, sy, lens_sample)
                }
                _ => self.open.ray(sx, sy, lens_sample),
            };
            let (radiance, _) = self.world.trace(o, d, time, self.camera_water, &mut sampler);
            beauty += radiance;
        }
        beauty * (1.0 / self.samples as f32)
    }

    /// The pixels of columns `x0..x1` of rows `y0..y1`, row by row, as linear RGB.
    /// The rectangle is clipped to the picture.
    pub fn tile(&self, x0: u32, y0: u32, x1: u32, y1: u32) -> Vec<[f32; 3]> {
        let (x1, y1) = (x1.min(self.width), y1.min(self.height));
        let mut out = Vec::with_capacity((x1.saturating_sub(x0) * y1.saturating_sub(y0)) as usize);
        for y in y0..y1 {
            for x in x0..x1 {
                let c = self.pixel(x, y);
                out.push([c.x, c.y, c.z]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::Geometry;

    #[test]
    fn tiles_are_the_whole_render_bit_for_bit() {
        let mut geo = Geometry::new();
        geo.add_points([
            Vec3::new(-4.0, 0.0, -4.0),
            Vec3::new(4.0, 0.0, -4.0),
            Vec3::new(0.0, 0.0, 4.0),
        ]);
        geo.add_polygon(&[0, 1, 2]);
        let scene = Scene::new(std::sync::Arc::new(geo)).unwrap();
        let settings = RenderSettings {
            width: 20,
            height: 12,
            samples: 3,
            shutter: 0.02,
            seed: 7,
            ..Default::default()
        };
        let whole = crate::render(&scene, &settings);
        let tiles = TileRender::new(&scene, &settings);
        // Out of order, and past the edge.
        for (x0, y0, x1, y1) in [(8, 4, 99, 99), (0, 0, 8, 12), (8, 0, 20, 4)] {
            let got = tiles.tile(x0, y0, x1, y1);
            let (x1, y1) = (x1.min(20), y1.min(12));
            let mut i = 0;
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = whole.pixels[(y * 20 + x) as usize];
                    assert_eq!(
                        got[i].map(f32::to_bits),
                        [p[0], p[1], p[2]].map(f32::to_bits),
                        "{x},{y}"
                    );
                    i += 1;
                }
            }
            assert_eq!(i, got.len());
        }
    }
}
