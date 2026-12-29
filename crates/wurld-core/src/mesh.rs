//! Triangle buffers for renderers and exporters.

use crate::attr::AttribClass;
use crate::geometry::{Geometry, PrimKind};
use crate::math::{Vec2, Vec3};
use crate::names;
use std::collections::HashMap;

/// Indexed triangles with one normal per vertex. Built by [`Geometry::tri_mesh`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TriMesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Option<Vec<Vec2>>,
    pub colors: Option<Vec<Vec3>>,
    pub indices: Vec<[u32; 3]>,
    /// For each triangle, an index into `materials`.
    pub tri_material: Vec<u32>,
    /// Material names. Entry 0 is `""`, the default material.
    pub materials: Vec<String>,
}

impl Geometry {
    /// The polygons of this geometry as triangles (fans; polygons must be
    /// convex). Polylines and instances are not included.
    ///
    /// `N`, `uv` and `Cd` are read from vertices first, then points. `Cd` may
    /// also be on primitives. Missing normals are computed smooth. Points are
    /// shared between triangles unless a vertex attribute splits them.
    pub fn tri_mesh(&self) -> TriMesh {
        let (points, vertices, prims) = (
            self.attribs(AttribClass::Point),
            self.attribs(AttribClass::Vertex),
            self.attribs(AttribClass::Prim),
        );
        let smooth;
        let point_normals = match points.get::<Vec3>(names::N) {
            Some(n) => n,
            None => {
                let mut copy = self.clone();
                copy.compute_normals();
                smooth = copy;
                smooth
                    .points()
                    .get::<Vec3>(names::N)
                    .expect("normals were just computed")
            }
        };
        let vertex_normals = vertices.get::<Vec3>(names::N);
        let (vertex_uvs, point_uvs) = (vertices.get::<Vec2>(names::UV), points.get::<Vec2>(names::UV));
        let (vertex_colors, point_colors, prim_colors) = (
            vertices.get::<Vec3>(names::CD),
            points.get::<Vec3>(names::CD),
            prims.get::<Vec3>(names::CD),
        );
        let split =
            vertex_normals.is_some() || vertex_uvs.is_some() || vertex_colors.is_some() || prim_colors.is_some();
        let prim_materials = prims.strings(names::MATERIAL);

        let mut mesh = TriMesh {
            uvs: (vertex_uvs.is_some() || point_uvs.is_some()).then(Vec::new),
            colors: (vertex_colors.is_some() || point_colors.is_some() || prim_colors.is_some()).then(Vec::new),
            materials: vec![String::new()],
            ..Default::default()
        };
        let mut material_ids: HashMap<&str, u32> = HashMap::from([("", 0)]);
        let mut shared: HashMap<u32, u32> = HashMap::new();
        let positions = self.positions();
        let vertex_points = self.vertex_points();

        for prim in 0..self.num_prims() {
            if self.prim_kind(prim) != PrimKind::Polygon {
                continue;
            }
            let material = prim_materials.map_or(0, |m| {
                let name = m.get(prim);
                *material_ids.entry(name).or_insert_with(|| {
                    mesh.materials.push(name.to_owned());
                    mesh.materials.len() as u32 - 1
                })
            });
            let mut corner = |vertex: usize| -> u32 {
                let point = vertex_points[vertex];
                if !split && let Some(&index) = shared.get(&point) {
                    return index;
                }
                let index = mesh.positions.len() as u32;
                let p = point as usize;
                mesh.positions.push(positions[p]);
                mesh.normals
                    .push(vertex_normals.map_or(point_normals[p], |n| n[vertex]));
                if let Some(uvs) = &mut mesh.uvs {
                    uvs.push(vertex_uvs.map_or_else(|| point_uvs.map_or(Vec2::ZERO, |uv| uv[p]), |uv| uv[vertex]));
                }
                if let Some(colors) = &mut mesh.colors {
                    colors.push(match (vertex_colors, point_colors, prim_colors) {
                        (Some(c), _, _) => c[vertex],
                        (_, Some(c), _) => c[p],
                        (_, _, Some(c)) => c[prim],
                        _ => Vec3::ONE,
                    });
                }
                if !split {
                    shared.insert(point, index);
                }
                index
            };
            let range = self.prim_vertices(prim);
            let first = corner(range.start);
            let mut previous = corner(range.start + 1);
            for vertex in range.start + 2..range.end {
                let next = corner(vertex);
                mesh.indices.push([first, previous, next]);
                mesh.tri_material.push(material);
                previous = next;
            }
        }
        mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad() -> Geometry {
        let mut geo = Geometry::new();
        geo.add_points([Vec3::ZERO, Vec3::Z, Vec3::new(1.0, 0.0, 1.0), Vec3::X]);
        geo.add_polygon(&[0, 1, 2, 3]);
        geo.add_polygon(&[0, 3, 2, 1]);
        geo
    }

    #[test]
    fn shares_points_when_it_can() {
        let mut geo = quad();
        geo.prims_mut()
            .insert(
                names::MATERIAL,
                ["top", "under"].into_iter().collect::<crate::StrColumn>().into_column(),
            )
            .unwrap();
        let mesh = geo.tri_mesh();
        assert_eq!(mesh.positions.len(), 4);
        assert_eq!(mesh.indices, [[0, 1, 2], [0, 2, 3], [0, 3, 2], [0, 2, 1]]);
        assert_eq!(mesh.tri_material, [1, 1, 2, 2]);
        assert_eq!(mesh.materials, ["", "top", "under"]);
        assert!(mesh.uvs.is_none() && mesh.colors.is_none());
        assert_eq!(mesh.normals.len(), 4);
    }

    #[test]
    fn splits_for_vertex_attributes() {
        let mut geo = quad();
        let uvs: Vec<Vec2> = (0..8).map(|i| Vec2::splat(i as f32)).collect();
        geo.attribs_mut(AttribClass::Vertex).set(names::UV, uvs).unwrap();
        geo.prims_mut().set(names::CD, vec![Vec3::X, Vec3::Y]).unwrap();
        let mesh = geo.tri_mesh();
        assert_eq!(mesh.positions.len(), 8);
        assert_eq!(mesh.uvs.unwrap()[5], Vec2::splat(5.0));
        assert_eq!(mesh.colors.unwrap()[4], Vec3::Y);
    }
}
