//! The ground under things: a height at every x and z, from whatever a
//! graph has to hand: a height field, a field, or a mesh.

use std::sync::Arc;
use wurld_core::field::Grid;
use wurld_core::{Field, Geometry, HeightField, PrimKind, Vec2, Vec3};
use wurld_graph::Value;

/// Something to stand on.
#[derive(Clone, Debug)]
pub enum Ground {
    /// A level floor at this height.
    Flat(f32),
    Field(Arc<Field>),
    HeightField(Arc<HeightField>),
    /// A mesh, sampled into a grid of heights when it was made.
    Mesh(Arc<Field>),
}

impl Ground {
    /// The ground an optional `ground` input describes: a height field, a
    /// field of heights, or geometry whose polygons are the ground. Without
    /// one the ground is flat at `level`.
    pub fn from_value(value: Option<&Value>, level: f32) -> Result<Self, String> {
        match value {
            None => Ok(Ground::Flat(level)),
            Some(Value::HeightField(h)) => Ok(Ground::HeightField(h.clone())),
            Some(Value::Field(f)) => Ok(Ground::Field(f.clone())),
            Some(Value::Geometry(g)) => Ok(Ground::from_mesh(g)),
            Some(other) => Err(format!(
                "the ground is {:?}; it must be a height field, a field or geometry",
                other.ty()
            )),
        }
    }

    /// Samples the top of a mesh into a grid of up to 256 by 256 heights.
    /// Instances are not looked into.
    pub fn from_mesh(geometry: &Geometry) -> Self {
        let p = geometry.positions();
        let mut bounds = wurld_core::Aabb::default();
        let mut triangles: Vec<[Vec3; 3]> = Vec::new();
        for prim in 0..geometry.num_prims() {
            if geometry.prim_kind(prim) != PrimKind::Polygon {
                continue;
            }
            let points = geometry.prim_points(prim);
            for k in 1..points.len().saturating_sub(1) {
                let triangle = [p[points[0] as usize], p[points[k] as usize], p[points[k + 1] as usize]];
                triangle.iter().for_each(|v| bounds.add(*v));
                triangles.push(triangle);
            }
        }
        if triangles.is_empty() {
            return Ground::Flat(if p.is_empty() { 0.0 } else { geometry.bounds().min.y });
        }
        let size = bounds.size();
        let span = size.x.max(size.z).max(1e-3);
        // About two cells per triangle edge, within limits.
        let wanted = ((triangles.len() as f32 / 2.0).sqrt() * 2.0).clamp(16.0, 256.0);
        let cell = span / wanted;
        let (nx, nz) = (
            ((size.x / cell).ceil() as u32).max(1) + 1,
            ((size.z / cell).ceil() as u32).max(1) + 1,
        );
        let grid = Grid {
            nx,
            nz,
            min: Vec2::new(bounds.min.x - cell * 0.5, bounds.min.z - cell * 0.5),
            cell,
        };
        let mut data = vec![f32::NEG_INFINITY; grid.len()];
        for [a, b, c] in &triangles {
            let (lo, hi) = (a.min(*b).min(*c), a.max(*b).max(*c));
            let cells = |v: f32, min: f32, n: u32| (((v - min) / cell - 0.5).floor().max(0.0) as u32).min(n - 1);
            let (i0, i1) = (
                cells(lo.x, grid.min.x, nx),
                (cells(hi.x, grid.min.x, nx) + 1).min(nx - 1),
            );
            let (j0, j1) = (
                cells(lo.z, grid.min.y, nz),
                (cells(hi.z, grid.min.y, nz) + 1).min(nz - 1),
            );
            let (e1, e2) = (Vec2::new(b.x - a.x, b.z - a.z), Vec2::new(c.x - a.x, c.z - a.z));
            let det = e1.x * e2.y - e1.y * e2.x;
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let centre = grid.centre(i, j);
                    let d = centre - Vec2::new(a.x, a.z);
                    // Inside the triangle, with a little slack so shared edges leave no holes.
                    let (u, v) = if det.abs() > 1e-12 {
                        ((d.x * e2.y - d.y * e2.x) / det, (e1.x * d.y - e1.y * d.x) / det)
                    } else {
                        continue;
                    };
                    let slack = 0.75 * cell / (e1.length().max(e2.length()).max(1e-6));
                    if u >= -slack && v >= -slack && u + v <= 1.0 + slack {
                        let y = a.y + (b.y - a.y) * u + (c.y - a.y) * v;
                        let at = (j * nx + i) as usize;
                        data[at] = data[at].max(y.clamp(lo.y, hi.y));
                    }
                }
            }
        }
        // Cells no triangle covers take the height of the nearest covered cell in their row, or the lowest point.
        for row in data.chunks_mut(nx as usize) {
            let mut last = None;
            for v in row.iter_mut() {
                match (*v > f32::NEG_INFINITY, last) {
                    (true, _) => last = Some(*v),
                    (false, Some(l)) => *v = l,
                    _ => {}
                }
            }
            let mut last = None;
            for v in row.iter_mut().rev() {
                match (*v > f32::NEG_INFINITY, last) {
                    (true, _) => last = Some(*v),
                    (false, Some(l)) => *v = l,
                    _ => {}
                }
            }
        }
        for v in &mut data {
            if *v == f32::NEG_INFINITY {
                *v = bounds.min.y;
            }
        }
        Ground::Mesh(Arc::new(Field::from_data(grid, data).expect("one height per cell")))
    }

    fn field(&self) -> Option<&Field> {
        match self {
            Ground::Flat(_) => None,
            Ground::Field(f) | Ground::Mesh(f) => Some(f),
            Ground::HeightField(h) => Some(h.height()),
        }
    }

    /// Height of the ground at a point, in metres.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        match self {
            Ground::Flat(y) => *y,
            _ => self.field().expect("not flat").linear(x, z),
        }
    }

    /// The upward normal of the ground at a point.
    pub fn normal(&self, x: f32, z: f32) -> Vec3 {
        match self.field() {
            None => Vec3::Y,
            Some(field) => {
                let e = field.grid().cell.max(1e-3);
                let dx = field.linear(x + e, z) - field.linear(x - e, z);
                let dz = field.linear(x, z + e) - field.linear(x, z - e);
                Vec3::new(-dx, 2.0 * e, -dz).normalize()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of two triangles sloping up towards +X.
    fn ramp() -> Geometry {
        let mut geo = Geometry::new();
        geo.add_points([
            Vec3::new(-5.0, 0.0, -5.0),
            Vec3::new(5.0, 5.0, -5.0),
            Vec3::new(5.0, 5.0, 5.0),
            Vec3::new(-5.0, 0.0, 5.0),
        ]);
        geo.add_polygon(&[0, 3, 2, 1]);
        geo
    }

    #[test]
    fn meshes_fields_and_floors_give_heights() {
        let ground = Ground::from_mesh(&ramp());
        for (x, z) in [(0.0, 0.0), (-3.0, 2.0), (4.0, -4.0)] {
            let want = (x + 5.0) * 0.5;
            assert!(
                (ground.height(x, z) - want).abs() < 0.25,
                "{} at {x}, {z}",
                ground.height(x, z)
            );
        }
        let n = ground.normal(0.0, 0.0);
        assert!(n.x < -0.3 && n.y > 0.8, "{n}");
        assert_eq!(Ground::Flat(2.0).height(9.0, 9.0), 2.0);
        assert_eq!(Ground::Flat(2.0).normal(0.0, 0.0), Vec3::Y);
        let field = Field::from_fn(Grid::square(10.0, 16), |x, _| x);
        let from_field = Ground::from_value(Some(&Value::Field(Arc::new(field.clone()))), 0.0).unwrap();
        assert!((from_field.height(2.0, 1.0) - 2.0).abs() < 1e-4);
        let from_height = Ground::from_value(
            Some(&Value::HeightField(Arc::new(HeightField::from_height(field)))),
            0.0,
        )
        .unwrap();
        assert!((from_height.height(-3.0, 0.0) + 3.0).abs() < 1e-4);
        assert!(matches!(Ground::from_value(None, 1.5).unwrap(), Ground::Flat(y) if y == 1.5));
        assert!(Ground::from_value(Some(&Value::Number(1.0)), 0.0).is_err());
        assert!(matches!(Ground::from_mesh(&Geometry::new()), Ground::Flat(_)));
    }
}
