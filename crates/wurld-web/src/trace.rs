//! Path tracing a little at a time, so a page stays live while the picture forms.
//!
//! With WebGPU the picture gains samples: `wurld_gpu::pt` traces a few paths through every
//! pixel per step, and the whole frame sharpens (`PathTrace` in the wasm API wraps it).
//! Without it, the CPU path tracer of `wurld_render` fills the frame tile by tile at the
//! full sample count: that is [`CpuTrace`], plain Rust, tested natively. Tiles do not
//! depend on each other, so several workers, each with a session that cooked the same
//! scene, can share a frame: every worker traces the tiles it is given
//! ([`CpuTrace::render_tile`]) and one of them gathers them ([`CpuTrace::put_tile`]).

use wurld_core::{Image, Scene};
use wurld_render::RenderSettings;
use wurld_render::comp::Grade;
use wurld_render::tiles::TileRender;

/// Pixels along the side of a tile.
pub const TILE: u32 = 32;

/// The settings of a progressive trace. `camera` is JSON, or empty for the scene's first.
pub fn trace_settings(
    width: u32,
    height: u32,
    samples: u32,
    camera: &str,
    time: f32,
) -> Result<RenderSettings, String> {
    let camera = match camera.trim() {
        "" => None,
        text => Some(serde_json::from_str(text).map_err(|e| format!("camera: {e}"))?),
    };
    Ok(RenderSettings {
        width: width.clamp(1, 4096),
        height: height.clamp(1, 4096),
        samples: samples.max(1),
        camera,
        time,
        ..Default::default()
    })
}

/// A linear picture through the default grade, as sRGB bytes (RGBA).
pub fn graded(beauty: &Image, exposure: f32) -> Vec<u8> {
    Grade::default().apply(beauty, exposure, None, 0).to_srgb8()
}

/// A frame the CPU path tracer fills tile by tile.
pub struct CpuTrace {
    tiles: TileRender,
    exposure: f32,
    beauty: Image,
    /// Which tiles are in `beauty`.
    have: Vec<bool>,
    /// The next tile [`Self::step`] traces.
    next: u32,
}

impl CpuTrace {
    /// Builds the scene for tracing. This is the slow start: the BVH of everything.
    pub fn new(scene: &Scene, settings: &RenderSettings) -> Self {
        let tiles = TileRender::new(scene, settings);
        let (width, height) = (tiles.width(), tiles.height());
        let mut beauty = Image::new(width, height);
        // Tiles not traced yet are transparent black.
        beauty.pixels.fill([0.0; 4]);
        Self {
            have: vec![false; (width.div_ceil(TILE) * height.div_ceil(TILE)) as usize],
            tiles,
            exposure: scene.environment.exposure,
            beauty,
            next: 0,
        }
    }

    pub fn width(&self) -> u32 {
        self.beauty.width
    }

    pub fn height(&self) -> u32 {
        self.beauty.height
    }

    pub fn tile_count(&self) -> u32 {
        self.have.len() as u32
    }

    /// A tile's place in the picture: `[x, y, width, height]`. Tiles are numbered along
    /// rows from the top; a host may trace them in any order.
    pub fn tile_rect(&self, index: u32) -> [u32; 4] {
        let (width, height) = (self.width(), self.height());
        let across = width.div_ceil(TILE);
        let index = index.min(self.tile_count().saturating_sub(1));
        let (x, y) = (index % across * TILE, index / across * TILE);
        [x, y, TILE.min(width - x), TILE.min(height - y)]
    }

    /// Traces a tile and returns its linear RGB, row by row. The tile is not kept:
    /// [`Self::put_tile`] puts it in a frame, here or in another worker.
    pub fn render_tile(&self, index: u32) -> Vec<f32> {
        let [x, y, w, h] = self.tile_rect(index);
        self.tiles.tile(x, y, x + w, y + h).into_iter().flatten().collect()
    }

    /// Puts a traced tile in the frame. Fails if `rgb` is not the tile's size.
    pub fn put_tile(&mut self, index: u32, rgb: &[f32]) -> Result<(), String> {
        let [x, y, w, h] = self.tile_rect(index);
        if index >= self.tile_count() || rgb.len() != (w * h * 3) as usize {
            return Err(format!(
                "tile {index} is {w}x{h}: {} numbers, not {}",
                w * h * 3,
                rgb.len()
            ));
        }
        let width = self.width();
        for (i, c) in rgb.as_chunks::<3>().0.iter().enumerate() {
            let (px, py) = (x + i as u32 % w, y + i as u32 / w);
            self.beauty.pixels[(py * width + px) as usize] = [c[0], c[1], c[2], 1.0];
        }
        self.have[index as usize] = true;
        Ok(())
    }

    /// Traces the next tile that is not in the frame, and keeps it. Returns the tile's
    /// number, or `None` when the frame is whole.
    pub fn step(&mut self) -> Option<u32> {
        while self.next < self.tile_count() && self.have[self.next as usize] {
            self.next += 1;
        }
        let index = self.next;
        if index >= self.tile_count() {
            return None;
        }
        let rgb = self.render_tile(index);
        self.put_tile(index, &rgb).expect("a tile is its own size");
        Some(index)
    }

    /// How much of the frame is traced, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.have.iter().filter(|&&h| h).count() as f32 / self.have.len().max(1) as f32
    }

    pub fn done(&self) -> bool {
        self.have.iter().all(|&h| h)
    }

    /// The linear frame so far.
    pub fn beauty(&self) -> &Image {
        &self.beauty
    }

    /// The frame so far through the default grade, as sRGB bytes (RGBA). Pixels of tiles
    /// not traced yet have alpha 0.
    pub fn pixels(&self) -> Vec<u8> {
        let mut bytes = graded(&self.beauty, self.exposure);
        for (pixel, source) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(&self.beauty.pixels) {
            if source[3] == 0.0 {
                *pixel = [0; 4];
            }
        }
        bytes
    }
}
