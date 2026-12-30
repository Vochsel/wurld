//! Wavefront OBJ export, for looking at a cook in any 3D tool.

use crate::IoError;
use std::fmt::Write;
use std::sync::Arc;
use wurld_core::{AttribClass, Geometry, PrimKind, StrColumn, Vec2, Vec3, names};

/// Geometry as OBJ text. Instances are baked into real geometry; polygons
/// become faces and polylines become lines, grouped by material name.
pub fn export_obj(geometry: &Arc<Geometry>) -> Result<String, IoError> {
    // A whole forest may refer to the same shoot billions of times. Check
    // the index space of the realised geometry before allocating the copies.
    if !geometry.instances.is_empty() {
        let census = geometry.census();
        for size in [Geometry::num_points, Geometry::num_vertices, Geometry::num_prims] {
            let count = census.meshes.iter().fold(0u64, |n, (mesh, copies)| {
                n.saturating_add(copies.saturating_mul(size(mesh) as u64))
            });
            if count > u32::MAX as u64 {
                return Err(IoError::Format {
                    format: "obj",
                    message: "Baking this scene exceeds 32-bit geometry indices. Export a smaller layer.".into(),
                });
            }
        }
    }
    let real = geometry.realize()?;
    let mut out = String::from("# WURLD export: metres, Y up\n");
    for p in real.positions() {
        writeln!(out, "v {} {} {}", p.x, p.y, p.z).expect("writing to a string cannot fail");
    }
    let materials = real.prims().strings(names::MATERIAL);
    let mut current = "";
    for prim in 0..real.num_prims() {
        let material = materials.map_or("", |m| m.get(prim));
        if material != current {
            writeln!(out, "usemtl {material}").expect("writing to a string cannot fail");
            current = material;
        }
        out.push(if real.prim_kind(prim) == PrimKind::Polygon {
            'f'
        } else {
            'l'
        });
        for point in real.prim_points(prim) {
            write!(out, " {}", point + 1).expect("writing to a string cannot fail");
        }
        out.push('\n');
    }
    Ok(out)
}

/// Reads OBJ text: points, faces, lines and material names. Normals and
/// texture coordinates are kept (as vertex attributes) when every face
/// corner has one. Groups, smoothing and `.mtl` files are ignored.
pub fn import_obj(text: &str) -> Result<Geometry, IoError> {
    let error = |line: usize, message: &str| IoError::Format {
        format: "obj",
        message: format!("line {}: {message}", line + 1),
    };
    let mut geometry = Geometry::new();
    let (mut normals, mut uvs): (Vec<Vec3>, Vec<Vec2>) = (Vec::new(), Vec::new());
    let (mut corner_normals, mut corner_uvs): (Vec<Vec3>, Vec<Vec2>) = (Vec::new(), Vec::new());
    let (mut all_normals, mut all_uvs) = (true, true);
    let mut materials = StrColumn::constant(0, "");
    let mut current = String::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("");
        let mut words = line.split_whitespace();
        let Some(keyword) = words.next() else {
            continue;
        };
        let mut numbers = |n: usize| -> Result<Vec<f32>, IoError> {
            let values: Vec<f32> = words.by_ref().take(n).filter_map(|w| w.parse().ok()).collect();
            if values.len() == n {
                Ok(values)
            } else {
                Err(error(number, "expected numbers"))
            }
        };
        match keyword {
            "v" => {
                let v = numbers(3)?;
                geometry.add_point(Vec3::new(v[0], v[1], v[2]));
            }
            "vn" => {
                let v = numbers(3)?;
                normals.push(Vec3::new(v[0], v[1], v[2]));
            }
            "vt" => {
                let v = numbers(2)?;
                uvs.push(Vec2::new(v[0], v[1]));
            }
            "usemtl" => current = words.next().unwrap_or("").to_owned(),
            "f" | "l" => {
                // Indices count from 1, or back from the end when negative.
                let index = |word: &str, len: usize| -> Option<usize> {
                    let i: i64 = word.parse().ok()?;
                    let i = if i < 0 { len as i64 + i } else { i - 1 };
                    (i >= 0 && (i as usize) < len).then_some(i as usize)
                };
                let mut points = Vec::new();
                for word in words {
                    let mut parts = word.split('/');
                    let point = parts.next().and_then(|w| index(w, geometry.num_points()));
                    points
                        .push(point.ok_or_else(|| error(number, "a corner names a point that does not exist"))? as u32);
                    let uv = parts.next().and_then(|w| index(w, uvs.len()));
                    let normal = parts.next().and_then(|w| index(w, normals.len()));
                    all_uvs &= uv.is_some();
                    all_normals &= normal.is_some();
                    corner_uvs.push(uv.map_or(Vec2::ZERO, |i| uvs[i]));
                    corner_normals.push(normal.map_or(Vec3::ZERO, |i| normals[i]));
                }
                if keyword == "f" {
                    if points.len() < 3 {
                        return Err(error(number, "a face needs three corners"));
                    }
                    geometry.add_polygon(&points);
                } else {
                    if points.len() < 2 {
                        return Err(error(number, "a line needs two points"));
                    }
                    geometry.add_polyline(&points);
                }
                materials.push(&current);
            }
            _ => {}
        }
    }
    let invalid = |e: wurld_core::attr::AttribError| IoError::Format {
        format: "obj",
        message: e.to_string(),
    };
    if geometry.num_prims() > 0 {
        geometry
            .prims_mut()
            .insert(names::MATERIAL, materials.into_column())
            .map_err(invalid)?;
        let vertices = geometry.attribs_mut(AttribClass::Vertex);
        if all_normals {
            vertices.set(names::N, corner_normals).map_err(invalid)?;
        }
        if all_uvs {
            vertices.set(names::UV, corner_uvs).map_err(invalid)?;
        }
    }
    geometry.validate()?;
    Ok(geometry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::{Mat4, Vec3};

    #[test]
    fn writes_faces_lines_and_instances() {
        let mut tri = Geometry::new();
        tri.add_points([Vec3::ZERO, Vec3::X, Vec3::Y]);
        tri.add_polygon(&[0, 1, 2]);
        tri.prims_mut().set_constant_str(names::MATERIAL, "paint");
        tri.add_polyline(&[0, 2]);
        let mut world = Geometry::new();
        let id = world.instances.add_prototype(Arc::new(tri));
        world.instances.push(id, Mat4::IDENTITY);
        world.instances.push(id, Mat4::from_translation(Vec3::Z * 2.0));
        let obj = export_obj(&Arc::new(world)).unwrap();
        assert_eq!(obj.lines().filter(|l| l.starts_with("v ")).count(), 6);
        assert!(obj.contains("v 1 0 2\n"));
        assert!(
            obj.contains("usemtl paint\nf 1 2 3\nusemtl \nl 1 3\nusemtl paint\nf 4 5 6\n"),
            "{obj}"
        );
    }

    #[test]
    fn reads_what_it_writes_and_what_others_write() {
        let mut geo = Geometry::new();
        for p in [Vec3::ZERO, Vec3::X, Vec3::new(1.0, 0.0, 1.0), Vec3::Z, Vec3::Y] {
            geo.add_point(p);
        }
        geo.add_polygon(&[0, 1, 2, 3]);
        geo.add_polygon(&[0, 1, 4]);
        geo.add_polyline(&[3, 4]);
        geo.prims_mut().set_constant_str(names::MATERIAL, "stone");
        let back = import_obj(&export_obj(&Arc::new(geo.clone())).unwrap()).unwrap();
        assert_eq!(back.positions(), geo.positions());
        assert_eq!(back.num_prims(), 3);
        assert_eq!(back.prim_points(1), [0, 1, 4]);
        assert_eq!(back.prim_kind(2), PrimKind::Polyline);
        assert_eq!(back.prims().strings(names::MATERIAL).unwrap().get(0), "stone");

        // Corners with normals and texture coordinates, relative indices, comments.
        let text = "# a triangle\nv 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nvn 0 0 1\nusemtl red\nf 1/1/1 2/2/1 -1/3/1\n";
        let tri = import_obj(text).unwrap();
        assert_eq!(tri.prim_points(0), [0, 1, 2]);
        let vertices = tri.attribs(AttribClass::Vertex);
        assert_eq!(vertices.get::<Vec3>(names::N).unwrap()[2], Vec3::Z);
        assert_eq!(vertices.get::<Vec2>(names::UV).unwrap()[1], Vec2::new(1.0, 0.0));
        assert_eq!(tri.tri_mesh().indices.len(), 1);
        assert!(import_obj("v 0 0 0\nf 1 2 3\n").is_err());
    }
}
