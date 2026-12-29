//! 2D scalar grids over the ground plane, for heightfields and masks.
//!
//! Samples lie at cell centres. Rows run north to south (increasing Z) and
//! columns west to east (increasing X), the layout of the legacy survey grids.

use crate::math::{Vec2, Vec3, lerp};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The shape and placement of a grid: `nx` by `nz` square cells of `cell`
/// metres, starting at the corner `min` (x, z).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grid {
    pub nx: u32,
    pub nz: u32,
    pub min: Vec2,
    pub cell: f32,
}

impl Grid {
    /// An `n` by `n` grid spanning `span` metres, centred on the origin.
    pub fn square(span: f32, n: u32) -> Self {
        Self {
            nx: n,
            nz: n,
            min: Vec2::splat(-span / 2.0),
            cell: span / n as f32,
        }
    }

    pub fn len(&self) -> usize {
        self.nx as usize * self.nz as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Size in metres (x, z).
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.nx as f32, self.nz as f32) * self.cell
    }

    /// World position (x, z) of the centre of cell `(i, j)`.
    pub fn centre(&self, i: u32, j: u32) -> Vec2 {
        self.min + (Vec2::new(i as f32, j as f32) + 0.5) * self.cell
    }

    /// Continuous cell coordinates of a world position: 0 at the first cell centre.
    fn cell_coords(&self, x: f32, z: f32) -> (f32, f32) {
        ((x - self.min.x) / self.cell - 0.5, (z - self.min.y) / self.cell - 0.5)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Field {
    grid: Grid,
    data: Arc<Vec<f32>>,
}

impl Field {
    pub fn new(grid: Grid, fill: f32) -> Self {
        Self {
            grid,
            data: Arc::new(vec![fill; grid.len()]),
        }
    }

    /// Wraps existing samples, row by row. Returns `None` if the length does not fit the grid.
    pub fn from_data(grid: Grid, data: Vec<f32>) -> Option<Self> {
        (data.len() == grid.len()).then(|| Self {
            grid,
            data: Arc::new(data),
        })
    }

    /// Samples `f(x, z)` at every cell centre.
    pub fn from_fn(grid: Grid, mut f: impl FnMut(f32, f32) -> f32) -> Self {
        let mut data = Vec::with_capacity(grid.len());
        for j in 0..grid.nz {
            for i in 0..grid.nx {
                let c = grid.centre(i, j);
                data.push(f(c.x, c.y));
            }
        }
        Self {
            grid,
            data: Arc::new(data),
        }
    }

    pub fn grid(&self) -> Grid {
        self.grid
    }

    pub fn data(&self) -> &[f32] {
        &self.data
    }

    /// Mutable samples. Copies the grid if it is shared.
    pub fn data_mut(&mut self) -> &mut [f32] {
        Arc::make_mut(&mut self.data).as_mut_slice()
    }

    /// The sample at cell `(i, j)`, with indices clamped to the grid.
    pub fn at(&self, i: i32, j: i32) -> f32 {
        let i = i.clamp(0, self.grid.nx as i32 - 1) as usize;
        let j = j.clamp(0, self.grid.nz as i32 - 1) as usize;
        self.data[j * self.grid.nx as usize + i]
    }

    /// Bilinear read at a world position. Clamps at the edges.
    pub fn linear(&self, x: f32, z: f32) -> f32 {
        let (u, v) = self.grid.cell_coords(x, z);
        let (i, j) = (u.floor(), v.floor());
        let (f, g) = (u - i, v - j);
        let (i, j) = (i as i32, j as i32);
        lerp(
            lerp(self.at(i, j), self.at(i + 1, j), f),
            lerp(self.at(i, j + 1), self.at(i + 1, j + 1), f),
            g,
        )
    }

    /// Smooth cubic B-spline read at a world position. It has continuous
    /// second derivatives, at the cost of slightly softening the samples.
    pub fn cubic(&self, x: f32, z: f32) -> f32 {
        fn weights(t: f32) -> [f32; 4] {
            let (t2, t3) = (t * t, t * t * t);
            let one_minus = 1.0 - t;
            [
                one_minus * one_minus * one_minus / 6.0,
                (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0,
                (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0,
                t3 / 6.0,
            ]
        }
        let (u, v) = self.grid.cell_coords(x, z);
        let (i, j) = (u.floor(), v.floor());
        let (a, b) = (weights(u - i), weights(v - j));
        let (i, j) = (i as i32, j as i32);
        let mut sum = 0.0;
        for (q, wb) in b.iter().enumerate() {
            for (p, wa) in a.iter().enumerate() {
                sum += wa * wb * self.at(i + p as i32 - 1, j + q as i32 - 1);
            }
        }
        sum
    }

    /// Slope (d/dx, d/dz) of the cubic surface, by central differences one cell apart.
    pub fn gradient(&self, x: f32, z: f32) -> Vec2 {
        let h = self.grid.cell;
        Vec2::new(
            self.cubic(x + h, z) - self.cubic(x - h, z),
            self.cubic(x, z + h) - self.cubic(x, z - h),
        ) / (2.0 * h)
    }

    /// Upward unit normal of the surface `y = field(x, z)`.
    pub fn normal(&self, x: f32, z: f32) -> Vec3 {
        let g = self.gradient(x, z);
        Vec3::new(-g.x, 1.0, -g.y).normalize()
    }

    /// The smallest and largest sample, or `None` for an empty grid.
    pub fn range(&self) -> Option<(f32, f32)> {
        self.data.iter().fold(None, |r, &v| {
            Some(r.map_or((v, v), |(lo, hi): (f32, f32)| (lo.min(v), hi.max(v))))
        })
    }

    /// Signed distance in metres to closed outlines (x, z): negative inside,
    /// by the even-odd rule. Distances are clamped to `max_distance`.
    pub fn sdf_polygons(grid: Grid, polygons: &[Vec<Vec2>], max_distance: f32) -> Field {
        let mut out = Field::new(grid, max_distance);
        let mut inside = vec![false; grid.len()];
        let data = Arc::make_mut(&mut out.data);
        for polygon in polygons {
            for (i, &a) in polygon.iter().enumerate() {
                let b = polygon[(i + 1) % polygon.len()];
                near_segment(grid, a, b, max_distance, |k, d| data[k] = data[k].min(d));
            }
            fill_polygon(grid, polygon, &mut inside);
        }
        for (d, inside) in data.iter_mut().zip(inside) {
            if inside {
                *d = -*d;
            }
        }
        out
    }

    /// Distance in metres to the edge of open lines (x, z) with a half width
    /// each: negative within the width. Clamped to `max_distance`.
    pub fn sdf_polylines(grid: Grid, lines: &[(&[Vec2], f32)], max_distance: f32) -> Field {
        let mut out = Field::new(grid, max_distance);
        let data = Arc::make_mut(&mut out.data);
        for &(points, half_width) in lines {
            for pair in points.windows(2) {
                near_segment(grid, pair[0], pair[1], max_distance + half_width, |k, d| {
                    data[k] = data[k].min(d - half_width);
                });
            }
        }
        out
    }
}

/// Calls `hit(cell index, distance)` for every cell centre within `reach` of the segment.
fn near_segment(grid: Grid, a: Vec2, b: Vec2, reach: f32, mut hit: impl FnMut(usize, f32)) {
    let origin = grid.min + grid.cell / 2.0;
    let lo = (a.min(b) - reach - origin) / grid.cell;
    let hi = (a.max(b) + reach - origin) / grid.cell;
    let clamp = |v: f32, n: u32| v.clamp(0.0, n as f32) as u32;
    let (i0, i1) = (clamp(lo.x.floor(), grid.nx), clamp(hi.x.ceil() + 1.0, grid.nx));
    let (j0, j1) = (clamp(lo.y.floor(), grid.nz), clamp(hi.y.ceil() + 1.0, grid.nz));
    let ab = b - a;
    let length_squared = ab.length_squared().max(1e-9);
    for j in j0..j1 {
        for i in i0..i1 {
            let p = grid.centre(i, j) - a;
            let t = (p.dot(ab) / length_squared).clamp(0.0, 1.0);
            let d = (p - ab * t).length();
            if d < reach {
                hit((j * grid.nx + i) as usize, d);
            }
        }
    }
}

/// Marks the cells whose centres are inside a polygon, by the even-odd rule.
fn fill_polygon(grid: Grid, polygon: &[Vec2], inside: &mut [bool]) {
    let origin = grid.min + grid.cell / 2.0;
    let (z0, z1) = polygon
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
    let row = |z: f32| ((z - origin.y) / grid.cell).ceil().clamp(0.0, grid.nz as f32) as u32;
    let column = |x: f32| ((x - origin.x) / grid.cell).ceil().clamp(0.0, grid.nx as f32) as u32;
    let mut crossings = Vec::new();
    for j in row(z0)..row(z1) {
        let z = origin.y + j as f32 * grid.cell;
        crossings.clear();
        for (i, &a) in polygon.iter().enumerate() {
            let b = polygon[(i + 1) % polygon.len()];
            if (a.y > z) != (b.y > z) {
                crossings.push(a.x + (z - a.y) * (b.x - a.x) / (b.y - a.y));
            }
        }
        crossings.sort_by(f32::total_cmp);
        for pair in crossings.as_chunks::<2>().0 {
            for i in column(pair[0])..column(pair[1]) {
                inside[(j * grid.nx + i) as usize] = true;
            }
        }
    }
}

/// True if the point (x, z) is inside the outline, by the even-odd rule.
pub fn point_in_polygon(polygon: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    let mut b = match polygon.last() {
        Some(&last) => last,
        None => return false,
    };
    for &a in polygon {
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        b = a;
    }
    inside
}

/// Named layers on one grid. The layer `height` is the terrain surface in
/// metres; others are masks such as `water`, `sand` or `flow`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeightField {
    grid: Grid,
    layers: BTreeMap<String, Arc<Field>>,
}

impl HeightField {
    pub const HEIGHT: &'static str = "height";

    /// A flat terrain at height zero.
    pub fn new(grid: Grid) -> Self {
        Self::from_height(Field::new(grid, 0.0))
    }

    pub fn from_height(height: Field) -> Self {
        Self {
            grid: height.grid(),
            layers: BTreeMap::from([(Self::HEIGHT.to_owned(), Arc::new(height))]),
        }
    }

    pub fn grid(&self) -> Grid {
        self.grid
    }

    pub fn height(&self) -> &Field {
        &self.layers[Self::HEIGHT]
    }

    pub fn layer(&self, name: &str) -> Option<&Arc<Field>> {
        self.layers.get(name)
    }

    pub fn layers(&self) -> impl Iterator<Item = (&str, &Arc<Field>)> {
        self.layers.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// Adds or replaces a layer. Returns the field back if its grid differs.
    pub fn set_layer(&mut self, name: &str, field: Arc<Field>) -> Result<(), Arc<Field>> {
        if field.grid() != self.grid {
            return Err(field);
        }
        self.layers.insert(name.to_owned(), field);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_match_legacy_conventions() {
        // A plane is reproduced exactly by both reads away from the clamped edge.
        let grid = Grid::square(100.0, 50);
        let plane = Field::from_fn(grid, |x, z| 2.0 * x - 0.5 * z + 3.0);
        assert_eq!(grid.centre(0, 0), Vec2::splat(-49.0));
        for (x, z) in [(0.0, 0.0), (12.3, -7.7), (-40.1, 33.9)] {
            let want = 2.0 * x - 0.5 * z + 3.0;
            assert!((plane.linear(x, z) - want).abs() < 1e-3);
            assert!((plane.cubic(x, z) - want).abs() < 1e-3);
        }
        assert!((plane.gradient(5.0, 5.0) - Vec2::new(2.0, -0.5)).length() < 1e-3);
        assert!(plane.normal(0.0, 0.0).y > 0.0);
        // Row-major, north (negative z) first.
        assert_eq!(plane.data()[1], plane.linear(-47.0, -49.0));
        // Outside the grid the edge value is held.
        assert_eq!(plane.linear(-500.0, -49.0), plane.at(0, 0));
        assert_eq!(plane.range().unwrap().0, plane.at(0, 49));
    }

    #[test]
    fn cubic_softens_a_spike() {
        let grid = Grid::square(8.0, 8);
        let mut spike = Field::new(grid, 0.0);
        spike.data_mut()[4 * 8 + 4] = 1.0;
        let c = grid.centre(4, 4);
        assert_eq!(spike.linear(c.x, c.y), 1.0);
        assert!((spike.cubic(c.x, c.y) - 4.0 / 9.0).abs() < 1e-6);
    }

    #[test]
    fn signed_distance_to_a_square() {
        let grid = Grid::square(40.0, 80);
        let square = vec![
            Vec2::new(-5.0, -5.0),
            Vec2::new(5.0, -5.0),
            Vec2::new(5.0, 5.0),
            Vec2::new(-5.0, 5.0),
        ];
        let sdf = Field::sdf_polygons(grid, std::slice::from_ref(&square), 8.0);
        assert!((sdf.linear(0.0, 0.0) + 5.0).abs() < 0.3);
        assert!((sdf.linear(8.0, 0.0) - 3.0).abs() < 0.3);
        assert_eq!(sdf.linear(19.0, 19.0), 8.0);
        for j in 0..80 {
            for i in 0..80 {
                let c = grid.centre(i, j);
                assert_eq!(sdf.at(i as i32, j as i32) < 0.0, point_in_polygon(&square, c), "{c}");
            }
        }
    }

    #[test]
    fn distance_to_a_path() {
        let grid = Grid::square(40.0, 80);
        let path = [Vec2::new(-10.0, 0.0), Vec2::new(10.0, 0.0)];
        let sdf = Field::sdf_polylines(grid, &[(&path, 2.0)], 6.0);
        assert!((sdf.linear(0.0, 0.0) + 2.0).abs() < 0.3);
        assert!((sdf.linear(0.0, 5.0) - 3.0).abs() < 0.3);
        assert!((sdf.linear(13.0, 0.0) - 1.0).abs() < 0.3);
        assert_eq!(sdf.linear(0.0, 18.0), 6.0);
    }

    #[test]
    fn layers_share_a_grid() {
        let grid = Grid::square(10.0, 4);
        let mut terrain = HeightField::new(grid);
        terrain.set_layer("sand", Arc::new(Field::new(grid, 1.0))).unwrap();
        assert!(
            terrain
                .set_layer("bad", Arc::new(Field::new(Grid::square(10.0, 5), 0.0)))
                .is_err()
        );
        assert_eq!(
            terrain.layers().map(|(name, _)| name).collect::<Vec<_>>(),
            ["height", "sand"]
        );
        assert_eq!(terrain.height().at(0, 0), 0.0);
    }
}
