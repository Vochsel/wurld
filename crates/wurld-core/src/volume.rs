//! Dense 3D scalar grids, for clouds and smoke.

use crate::math::{Aabb, Vec3, lerp};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// `dims` cubic voxels of `voxel` metres starting at the corner `min`.
/// Samples lie at voxel centres, stored x fastest, then y, then z.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Volume {
    dims: [u32; 3],
    min: Vec3,
    voxel: f32,
    data: Arc<Vec<f32>>,
}

impl Volume {
    pub fn new(dims: [u32; 3], min: Vec3, voxel: f32) -> Self {
        let len = dims.iter().map(|&d| d as usize).product();
        Self {
            dims,
            min,
            voxel,
            data: Arc::new(vec![0.0; len]),
        }
    }

    /// Samples `f(position)` at every voxel centre.
    pub fn from_fn(dims: [u32; 3], min: Vec3, voxel: f32, mut f: impl FnMut(Vec3) -> f32) -> Self {
        let mut volume = Self::new(dims, min, voxel);
        let data = Arc::make_mut(&mut volume.data);
        let mut k = 0;
        for z in 0..dims[2] {
            for y in 0..dims[1] {
                for x in 0..dims[0] {
                    data[k] = f(min + (Vec3::new(x as f32, y as f32, z as f32) + 0.5) * voxel);
                    k += 1;
                }
            }
        }
        volume
    }

    pub fn dims(&self) -> [u32; 3] {
        self.dims
    }

    pub fn voxel(&self) -> f32 {
        self.voxel
    }

    pub fn bounds(&self) -> Aabb {
        Aabb::new(
            self.min,
            self.min + Vec3::new(self.dims[0] as f32, self.dims[1] as f32, self.dims[2] as f32) * self.voxel,
        )
    }

    pub fn data(&self) -> &[f32] {
        &self.data
    }

    /// Mutable samples. Copies the grid if it is shared.
    pub fn data_mut(&mut self) -> &mut [f32] {
        Arc::make_mut(&mut self.data).as_mut_slice()
    }

    /// The sample at a voxel, or 0 outside the grid.
    pub fn at(&self, x: i32, y: i32, z: i32) -> f32 {
        let [nx, ny, nz] = self.dims.map(|d| d as i32);
        if x < 0 || y < 0 || z < 0 || x >= nx || y >= ny || z >= nz {
            return 0.0;
        }
        self.data[((z * ny + y) * nx + x) as usize]
    }

    /// Trilinear read at a position in metres. Zero outside the grid.
    pub fn sample(&self, p: Vec3) -> f32 {
        let q = (p - self.min) / self.voxel - 0.5;
        let base = q.floor();
        let f = q - base;
        let (x, y, z) = (base.x as i32, base.y as i32, base.z as i32);
        let row = |dy, dz| lerp(self.at(x, y + dy, z + dz), self.at(x + 1, y + dy, z + dz), f.x);
        lerp(lerp(row(0, 0), row(1, 0), f.y), lerp(row(0, 1), row(1, 1), f.y), f.z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_a_ramp() {
        let v = Volume::from_fn([4, 4, 4], Vec3::ZERO, 2.0, |p| p.y);
        assert_eq!(v.bounds().max, Vec3::splat(8.0));
        assert_eq!(v.at(0, 1, 0), 3.0);
        assert!((v.sample(Vec3::new(4.0, 4.0, 4.0)) - 4.0).abs() < 1e-5);
        assert_eq!(v.sample(Vec3::splat(-10.0)), 0.0);
        let mut w = v.clone();
        w.data_mut()[0] = 9.0;
        assert_eq!(v.data()[0], 1.0);
    }
}
