//! Terrain shadow for distant receivers. Rasterise the actual survey rings
//! in a horizontal basis aligned with the sun, then sweep their heights
//! away from the sun. Each ray visits a single column, so a ridge remains
//! sharp over kilometres without repeatedly interpolating its profile.
//! Store height and blocker distance in the two spare forest alpha planes.
use crate::{field::CanopyField, sky::f16_bits};
use std::sync::Arc;
use wurld_core::{Aabb, Geometry, PrimKind, Vec2, Vec3};

pub(crate) fn surveyed(g: &Geometry) -> bool {
    g.num_prims() >= 16 && g.prim_kind(0) == PrimKind::Polygon && g.points().get::<f32>("canopy").is_some()
}

const OPEN: f32 = -30000.0;

pub(crate) fn bake(field: &mut CanopyField, grids: &[Arc<Geometry>], light: Vec3) -> [[f32; 4]; 2] {
    let mut bounds = Aabb::EMPTY;
    let n = field.side as usize / 2;
    let sun = Vec2::new(light.x, light.z);
    if n < 16 || grids.is_empty() || light.y <= 0.0 || sun.length_squared() < 1e-6 {
        return [[0.0; 4]; 2];
    }
    for g in grids {
        bounds = bounds.union(&g.bounds());
    }
    let size = bounds.size();
    let mid = bounds.centre();
    let axis = sun.normalize();
    let across = Vec2::new(axis.y, -axis.x);
    let horizontal = Vec2::new(size.x, size.z);
    let extent = axis.abs().dot(horizontal).max(across.abs().dot(horizontal));
    if !extent.is_finite() || extent < 100.0 {
        return [[0.0; 4]; 2];
    }
    let pitch = extent / (n - 2) as f32;
    let towards = pitch / sun.length();
    let origin = Vec2::new(mid.x, mid.z);
    let row = |a: Vec2, w| {
        let dir = a / (n as f32 * pitch);
        [dir.x, dir.y, 0.5 - dir.dot(origin), w]
    };
    let mut height = vec![OPEN; n * n];
    for grid in grids {
        let points: Vec<_> = grid
            .positions()
            .iter()
            .map(|p| {
                let d = (Vec2::new(p.x, p.z) - origin) / pitch;
                let centre = (n - 1) as f32 * 0.5;
                Vec3::new(centre + d.dot(across), centre + d.dot(axis), p.y - mid.y)
            })
            .collect();
        for prim in 0..grid.num_prims() {
            let ids = grid.prim_points(prim);
            if ids.len() < 3 || grid.prim_kind(prim) != PrimKind::Polygon {
                continue;
            }
            let a = points[ids[0] as usize];
            for edge in ids[1..].windows(2) {
                triangle(&mut height, n, a, points[edge[0] as usize], points[edge[1] as usize]);
            }
        }
    }
    // The detailed atlas handles local ridges. Ignore the first 39 m
    // of a ray here to avoid shading a coarse slope with itself.
    let skip = (39.0 / pitch).ceil().max(1.0) as usize;
    let mut line = vec![(OPEN, 0.0); n];
    for x in 0..n {
        for (y, sample) in line.iter_mut().enumerate() {
            sample.0 = height[x + y * n];
        }
        sweep(&mut line, towards * light.y, towards, skip);
        for (y, &(top, reach)) in line.iter().enumerate() {
            let a = 4 * (x + (n + y) * (2 * n)) + 3;
            field.texels[a] = f16_bits(top.clamp(OPEN, 30000.0));
            field.texels[a + 4 * n] = f16_bits(reach.min(60000.0));
        }
    }
    [row(across, mid.y), row(axis, pitch)]
}

fn sweep(samples: &mut [(f32, f32)], rise: f32, step: f32, skip: usize) {
    let mut edge = OPEN;
    let mut peak = samples.len();
    for i in (0..samples.len()).rev() {
        let ground = samples[i].0;
        if ground > edge {
            peak = i;
            edge = ground;
        }
        samples[i] = (edge, (peak - i) as f32 * step);
        edge -= rise;
    }
    for i in 0..samples.len() {
        let (top, reach) = samples.get(i + skip).copied().unwrap_or((OPEN, 0.0));
        samples[i] = if top <= OPEN {
            (OPEN, 0.0)
        } else {
            (top - skip as f32 * rise, reach + skip as f32 * step)
        };
    }
}

fn triangle(out: &mut [f32], n: usize, a: Vec3, b: Vec3, c: Vec3) {
    let lo = a.min(b).min(c).ceil();
    let hi = a.max(b).max(c).floor();
    if lo.x > hi.x || lo.y > hi.y {
        return;
    }
    let (u, v) = (b - a, c - a);
    let det = u.x * v.y - u.y * v.x;
    if det.abs() < 1e-10 {
        return;
    }
    let inv = 1.0 / det;
    for y in lo.y as usize..=(hi.y as usize).min(n - 1) {
        for x in lo.x as usize..=(hi.x as usize).min(n - 1) {
            let dx = x as f32 - a.x;
            let dy = y as f32 - a.y;
            let s = (dx * v.y - dy * v.x) * inv;
            let t = (dy * u.x - dx * u.y) * inv;
            if s >= -1e-5 && t >= -1e-5 && s + t <= 1.00001 {
                let h = &mut out[y * n + x];
                *h = h.max(a.z + s * u.z + t * v.z);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_slope_is_excluded_but_a_distant_peak_casts_downhill() {
        let mut line = [(0.0, 0.0); 12];
        line[10].0 = 17.0;
        line[4].0 = 4.0;
        line[1].0 = 23.0;
        sweep(&mut line, 1.0, 5.0, 2);
        assert_eq!(line[0], (7.0, 50.0));
        assert_eq!(line[5], (12.0, 25.0));
        assert_eq!(line[9], (-2.0, 10.0));
        assert_eq!(line[10], (OPEN, 0.0));
    }

    #[test]
    fn triangle_preserves_crest_height_and_leaves_the_valley_open() {
        let mut out = vec![OPEN; 25];
        let a = Vec3::new(0.0, 0.0, 3.0);
        let b = Vec3::new(0.0, 4.0, 7.0);
        let c = Vec3::new(4.0, 0.0, -1.0);
        triangle(&mut out, 5, a, b, c);
        assert_eq!(out[10], 5.0);
        assert_eq!(out[11], 4.0);
        assert_eq!(out[14], OPEN);
        let first = out.clone();
        triangle(&mut out, 5, a, c, b);
        assert_eq!(out, first);
    }
}
