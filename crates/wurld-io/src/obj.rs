//! Wavefront OBJ export, for looking at a cook in any 3D tool.

use crate::IoError;
use std::fmt::Write;
use std::sync::Arc;
use wurld_core::{Geometry, PrimKind, names};

/// Geometry as OBJ text. Instances are baked into real geometry; polygons
/// become faces and polylines become lines, grouped by material name.
pub fn export_obj(geometry: &Arc<Geometry>) -> Result<String, IoError> {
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
}
