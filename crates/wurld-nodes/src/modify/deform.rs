//! Deformers and other nodes that move, copy or annotate what they are given.

// Loops here walk several parallel arrays by one index.
#![allow(clippy::needless_range_loop)]

use crate::util::kit::{crease_normals, prim_centres, prim_normals, refresh_normals, subset};
use std::sync::Arc;
use wurld_core::math::{cos, sin};
use wurld_core::{Aabb, AttribClass, AttribType, Column, Geometry, Mat4, PrimKind, Quat, Vec2, Vec3, names};
use wurld_graph::{CookError, NodeDef, ParamDef, Registry, ValueType};

const AXES: [&str; 3] = ["y", "x", "z"];

fn axis_index(name: &str) -> usize {
    match name {
        "x" => 0,
        "z" => 2,
        _ => 1,
    }
}

/// Position along the axis from 0 at the low end of the bounds to 1 at the high end.
fn along(bounds: &Aabb, axis: usize, p: Vec3) -> f32 {
    let size = bounds.size()[axis];
    if size < 1e-9 {
        0.0
    } else {
        (p[axis] - bounds.min[axis]) / size
    }
}

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "mirror",
            "modify",
            "Reflects geometry across a plane square to an axis, keeping faces the right way round.",
        )
        .input("in", ValueType::Geometry)
        .param(ParamDef::choice("axis", &["x", "y", "z"]).doc("The axis the mirror plane is square to."))
        .param(
            ParamDef::float("offset", 0.0)
                .range(-10.0, 10.0)
                .doc("Where the plane crosses the axis, in metres."),
        )
        .param(ParamDef::bool("keep", true).doc("Keep the original as well as the reflection."))
        .cook(|c| {
            let geo = c.geometry("in")?;
            let axis = axis_index(c.str("axis"));
            let mut scale = Vec3::ONE;
            scale[axis] = -1.0;
            let mut shift = Vec3::ZERO;
            shift[axis] = 2.0 * c.f32("offset");
            let m = Mat4::from_translation(shift) * Mat4::from_scale(scale);
            let mut copy = reversed(&geo);
            copy.transform(&m);
            if !c.bool("keep") {
                return Ok(copy.into());
            }
            let mut out = (*geo).clone();
            out.merge(&copy)?;
            Ok(out.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "array",
            "modify",
            "Repeats geometry, each copy moved, turned and scaled a step further than the last: rows, rings, spirals.",
        )
        .input("in", ValueType::Geometry)
        .param(
            ParamDef::int("count", 3)
                .range(1.0, 1000.0)
                .doc("Copies, including the original."),
        )
        .param(ParamDef::vec3("translate", [1.0, 0.0, 0.0]).doc("Move per copy, in metres."))
        .param(ParamDef::vec3("rotate", [0.0; 3]).doc("Degrees about X, Y and Z per copy, about `pivot`."))
        .param(
            ParamDef::float("scale", 1.0)
                .range(0.5, 1.5)
                .doc("Scale per copy, about `pivot`."),
        )
        .param(ParamDef::vec3("pivot", [0.0; 3]).doc("Centre of the turning and scaling."))
        .param(ParamDef::bool("centred", false).doc("Shift the row so its middle is where the original was."))
        .param(
            ParamDef::bool("pack", false).doc("Make the copies instances of one prototype instead of real geometry."),
        )
        .cook(|c| {
            let geo = c.geometry("in")?;
            let count = c.usize("count").max(1);
            let (translate, rotate, pivot) = (c.vec3("translate"), c.vec3("rotate"), c.vec3("pivot"));
            let step_scale = c.f32("scale");
            let start = if c.bool("centred") {
                -(count as f32 - 1.0) * 0.5
            } else {
                0.0
            };
            let matrices: Vec<Mat4> = (0..count)
                .map(|i| {
                    let k = start + i as f32;
                    let r = rotate * k * std::f32::consts::PI / 180.0;
                    let rotation = Mat4::from_rotation_z(r.z) * Mat4::from_rotation_y(r.y) * Mat4::from_rotation_x(r.x);
                    let scale = wurld_core::math::pow(step_scale.max(1e-4), k);
                    Mat4::from_translation(translate * k + pivot)
                        * rotation
                        * Mat4::from_scale(Vec3::splat(scale))
                        * Mat4::from_translation(-pivot)
                })
                .collect();
            let mut out = Geometry::new();
            if c.bool("pack") {
                let id = out.instances.add_prototype(geo.clone());
                out.instances.extend(matrices.into_iter().map(|m| (id, m)));
                let ids: Vec<i32> = (0..count as i32).collect();
                out.instances.attribs.set(names::ID, ids)?;
            } else {
                for m in &matrices {
                    let mut copy = (*geo).clone();
                    copy.transform(m);
                    out.merge(&copy)?;
                }
            }
            Ok(out.into())
        }),
    );
    let deformer = |name: &str, doc: &str| {
        NodeDef::new(name, "modify", doc)
            .input("in", ValueType::Geometry)
            .param(
                ParamDef::choice("axis", &AXES)
                    .doc("The axis the effect runs along, from the low end of the bounds to the high end."),
            )
    };
    registry.add(
        deformer(
            "twist",
            "Turns geometry about an axis, more the further along the axis it is.",
        )
        .param(
            ParamDef::float("angle", 90.0)
                .range(-720.0, 720.0)
                .doc("Degrees of turn at the far end."),
        )
        .cook(|c| {
            let axis = axis_index(c.str("axis"));
            let angle = c.f32("angle").to_radians();
            deform(c, |bounds, p| {
                let centre = bounds.centre();
                let mut unit = Vec3::ZERO;
                unit[axis] = 1.0;
                let q = Quat::from_axis_angle(unit, angle * along(bounds, axis, p));
                let mut pivot = centre;
                pivot[axis] = p[axis];
                pivot + q * (p - pivot)
            })
        }),
    );
    registry.add(
        deformer(
            "bend",
            "Bends geometry into an arc, like a rod bent over a knee. The low end stays put.",
        )
        .param(
            ParamDef::float("angle", 45.0)
                .range(-360.0, 360.0)
                .doc("Degrees the far end turns through."),
        )
        .param(
            ParamDef::choice("towards", &["x", "y", "z"])
                .doc("The direction the far end leans towards. Must differ from `axis`."),
        )
        .cook(|c| {
            let (axis, towards) = (axis_index(c.str("axis")), axis_index(c.str("towards")));
            if axis == towards {
                return Err("`towards` must be a different axis from `axis`".into());
            }
            let angle = c.f32("angle").to_radians();
            deform(c, |bounds, p| {
                let length = bounds.size()[axis];
                if angle.abs() < 1e-5 || length < 1e-9 {
                    return p;
                }
                // The axis line becomes an arc of the same length.
                let radius = length / angle;
                let t = along(bounds, axis, p);
                let a = angle * t;
                let side = p[towards] - bounds.centre()[towards];
                let mut out = p;
                out[axis] = bounds.min[axis] + (radius - side) * sin(a);
                out[towards] = bounds.centre()[towards] + radius - (radius - side) * cos(a);
                out
            })
        }),
    );
    registry.add(
        deformer("taper", "Narrows or widens geometry along an axis.")
            .param(
                ParamDef::float("scale", 0.5)
                    .range(0.0, 4.0)
                    .doc("Scale of the cross-section at the far end; the near end keeps its size."),
            )
            .param(
                ParamDef::float("curve", 1.0)
                    .range(0.2, 5.0)
                    .doc("1 tapers evenly; more keeps the base wide for longer."),
            )
            .cook(|c| {
                let axis = axis_index(c.str("axis"));
                let (scale, curve) = (c.f32("scale"), c.f32("curve").max(0.01));
                deform(c, |bounds, p| {
                    let t = wurld_core::math::pow(along(bounds, axis, p).clamp(0.0, 1.0), curve);
                    let s = 1.0 + (scale - 1.0) * t;
                    let centre = bounds.centre();
                    let mut out = centre + (p - centre) * s;
                    out[axis] = p[axis];
                    out
                })
            }),
    );
    registry.add(
        deformer(
            "bulge",
            "Swells or pinches the middle of geometry along an axis, like a barrel or a waist.",
        )
        .param(
            ParamDef::float("amount", 0.3)
                .range(-0.9, 3.0)
                .doc("Extra scale of the cross-section at the middle: 0.3 is 30% wider, negative pinches."),
        )
        .param(
            ParamDef::float("centre", 0.5)
                .range(0.0, 1.0)
                .doc("Where along the axis the effect peaks, from 0 to 1."),
        )
        .cook(|c| {
            let axis = axis_index(c.str("axis"));
            let (amount, peak) = (c.f32("amount"), c.f32("centre").clamp(0.01, 0.99));
            deform(c, |bounds, p| {
                let t = along(bounds, axis, p).clamp(0.0, 1.0);
                // A smooth bump that is 1 at the peak and 0 at both ends.
                let u = if t < peak { t / peak } else { (1.0 - t) / (1.0 - peak) };
                let s = 1.0 + amount * sin(u * std::f32::consts::FRAC_PI_2);
                let centre = bounds.centre();
                let mut out = centre + (p - centre) * s;
                out[axis] = p[axis];
                out
            })
        }),
    );
    registry.add(
        NodeDef::new(
            "smooth",
            "modify",
            "Relaxes a mesh: each point moves towards the average of its neighbours.",
        )
        .input("in", ValueType::Geometry)
        .param(
            ParamDef::int("iterations", 5)
                .range(0.0, 100.0)
                .doc("Passes. More is smoother."),
        )
        .param(
            ParamDef::float("strength", 0.5)
                .range(0.0, 1.0)
                .doc("How far a point moves towards its neighbours each pass."),
        )
        .param(ParamDef::bool("keep_boundary", true).doc("Leave points on open edges where they are."))
        .cook(|c| {
            let mut geo = (*c.geometry("in")?).clone();
            let n = geo.num_points();
            let mut neighbours: Vec<Vec<u32>> = vec![Vec::new(); n];
            let mut edge_use: std::collections::HashMap<(u32, u32), u32> = std::collections::HashMap::new();
            for prim in 0..geo.num_prims() {
                let f = geo.prim_points(prim);
                let closed = geo.prim_kind(prim) == PrimKind::Polygon;
                for i in 0..if closed { f.len() } else { f.len() - 1 } {
                    let (a, b) = (f[i], f[(i + 1) % f.len()]);
                    neighbours[a as usize].push(b);
                    neighbours[b as usize].push(a);
                    *edge_use.entry((a.min(b), a.max(b))).or_default() += 1;
                }
            }
            let mut fixed = vec![false; n];
            if c.bool("keep_boundary") {
                for (&(a, b), &uses) in &edge_use {
                    if uses == 1 {
                        fixed[a as usize] = true;
                        fixed[b as usize] = true;
                    }
                }
            }
            for list in &mut neighbours {
                list.sort_unstable();
                list.dedup();
            }
            let strength = c.f32("strength").clamp(0.0, 1.0);
            for _ in 0..c.usize("iterations") {
                let old = geo.positions().to_vec();
                for (i, p) in geo.positions_mut().iter_mut().enumerate() {
                    if fixed[i] || neighbours[i].is_empty() {
                        continue;
                    }
                    let mean =
                        neighbours[i].iter().map(|&j| old[j as usize]).sum::<Vec3>() / neighbours[i].len() as f32;
                    *p = old[i].lerp(mean, strength);
                }
            }
            refresh_normals(&mut geo);
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "normals",
            "modify",
            "Sets shading normals: smooth across gentle edges, hard across edges sharper than the crease angle.",
        )
        .input("in", ValueType::Geometry)
        .param(
            ParamDef::float("crease", 40.0)
                .range(0.0, 180.0)
                .doc("Edges that turn by more than this many degrees shade hard. 0 is fully flat, 180 fully smooth."),
        )
        .cook(|c| {
            let mut geo = (*c.geometry("in")?).clone();
            let angle = c.f32("crease");
            if angle >= 180.0 {
                geo.attribs_mut(AttribClass::Vertex).remove(names::N);
                geo.compute_normals();
            } else {
                crease_normals(&mut geo, angle);
                geo.attribs_mut(AttribClass::Detail).set("crease_angle", vec![angle])?;
            }
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "uv_project",
            "modify",
            "Writes the vertex attribute `uv` by projecting positions: flat along an axis, box (by facing) or cylindrical.",
        )
        .input("in", ValueType::Geometry)
        .param(ParamDef::choice("kind", &["box", "planar", "cylinder"]).doc("`box` projects each face along the axis it faces most."))
        .param(ParamDef::choice("axis", &AXES).doc("The projection axis for `planar`, or the axis of the cylinder."))
        .param(ParamDef::float("scale", 1.0).range(0.01, 100.0).doc("Metres per unit of `uv`. For `cylinder`, the height that maps to 1."))
        .cook(|c| {
            let mut geo = (*c.geometry("in")?).clone();
            let scale = 1.0 / c.f32("scale").max(1e-6);
            let (kind, axis) = (c.str("kind"), axis_index(c.str("axis")));
            let normals = prim_normals(&geo);
            let flat = |p: Vec3, axis: usize| match axis {
                0 => Vec2::new(-p.z, p.y),
                1 => Vec2::new(p.x, -p.z),
                _ => Vec2::new(p.x, p.y),
            };
            let mut uvs = vec![Vec2::ZERO; geo.num_vertices()];
            for prim in 0..geo.num_prims() {
                let n = normals[prim].abs();
                let facing = if n.x >= n.y && n.x >= n.z { 0 } else if n.y >= n.z { 1 } else { 2 };
                for vertex in geo.prim_vertices(prim) {
                    let p = geo.positions()[geo.vertex_points()[vertex] as usize];
                    uvs[vertex] = match kind {
                        "planar" => flat(p, axis) * scale,
                        "cylinder" => {
                            let (a, b) = match axis {
                                0 => (p.y, p.z),
                                1 => (p.x, -p.z),
                                _ => (p.x, p.y),
                            };
                            let turn = wurld_core::math::atan2(b, a) / std::f32::consts::TAU;
                            Vec2::new(turn - turn.floor(), p[axis] * scale)
                        }
                        _ => flat(p, facing) * scale,
                    };
                }
            }
            geo.points_mut().remove(names::UV);
            geo.attribs_mut(AttribClass::Vertex).set(names::UV, uvs)?;
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "group",
            "modify",
            "Puts primitives in a named group by which way they face, where they are, or code. Later nodes act on the group.",
        )
        .input("in", ValueType::Geometry)
        .param(ParamDef::string("name", "group").doc("The group to make or replace."))
        .param(ParamDef::vec3("facing", [0.0; 3]).doc("Keep faces whose normal is within `angle` of this direction. Zero skips the test."))
        .param(ParamDef::float("angle", 30.0).range(0.0, 180.0).doc("Degrees of tolerance for `facing`."))
        .param(ParamDef::vec3("min", [-1e9; 3]).doc("Keep faces whose centre is above this corner."))
        .param(ParamDef::vec3("max", [1e9; 3]).doc("Keep faces whose centre is below this corner."))
        .param(ParamDef::code("where", "").doc("Optional code run per primitive that sets `@keep`, with `@P` the face centre and `@N` its normal: `@keep = @P.y > 1;`"))
        .cook(|c| {
            let mut geo = (*c.geometry("in")?).clone();
            let (centres, normals) = (prim_centres(&geo), prim_normals(&geo));
            let facing = c.vec3("facing").normalize_or_zero();
            let limit = cos(c.f32("angle").to_radians()) - 1e-5;
            let (min, max) = (c.vec3("min"), c.vec3("max"));
            let mut members: Vec<i32> = (0..geo.num_prims())
                .map(|i| {
                    let faces = facing == Vec3::ZERO || normals[i].dot(facing) >= limit;
                    let inside = centres[i].cmpge(min).all() && centres[i].cmple(max).all();
                    (faces && inside) as i32
                })
                .collect();
            if let Some(coded) = run_per_prim(c.program("where"), &geo, || (centres, normals), "keep")? {
                for (member, keep) in members.iter_mut().zip(coded) {
                    if keep == 0.0 {
                        *member = 0;
                    }
                }
            }
            let name = c.str("name");
            if name.is_empty() {
                return Err("a group needs a name".into());
            }
            *geo.group_mut(AttribClass::Prim, name) = members;
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new("blast", "modify", "Deletes primitives by group or by code, and the points nothing uses any more.")
            .input("in", ValueType::Geometry)
            .param(ParamDef::string("group", "").doc("Primitive group to delete. Empty means decide by `where` alone."))
            .param(ParamDef::code("where", "").doc("Optional code run per primitive that sets `@blast`, with `@P` the face centre and `@N` its normal: `@blast = @P.y < 0;`"))
            .param(ParamDef::bool("invert", false).doc("Delete everything else instead."))
            .cook(|c| {
                let geo = c.geometry("in")?;
                let group = match c.str("group") {
                    "" => None,
                    name => Some(
                        geo.group(AttribClass::Prim, name)
                            .ok_or_else(|| format!("there is no primitive group `{name}`"))?,
                    ),
                };
                let coded = run_per_prim(c.program("where"), &geo, || (prim_centres(&geo), prim_normals(&geo)), "blast")?;
                let invert = c.bool("invert");
                let keep: Vec<u32> = (0..geo.num_prims() as u32)
                    .filter(|&i| {
                        let hit = group.is_some_and(|g| g[i as usize] != 0)
                            || coded.as_ref().is_some_and(|k| k[i as usize] != 0.0);
                        hit == invert
                    })
                    .collect();
                Ok(keep_prims(&geo, &keep).into())
            }),
    );
    registry.add(
        NodeDef::new(
            "bounds",
            "modify",
            "Replaces geometry with the box around it: a stand-in, a collision shape, a crate to pack it in.",
        )
        .input("in", ValueType::Geometry)
        .param(
            ParamDef::float("padding", 0.0)
                .range(-1.0, 10.0)
                .doc("Metres added on every side."),
        )
        .cook(|c| {
            let bounds = c.geometry("in")?.bounds();
            if bounds.is_empty() {
                return Err("the input is empty, so it has no bounds".into());
            }
            let size = bounds.size() + Vec3::splat(2.0 * c.f32("padding"));
            Ok(crate::source::make_box(size.max(Vec3::ZERO), bounds.centre(), 1).into())
        }),
    );
    registry.add(
        NodeDef::new(
            "pack",
            "modify",
            "Wraps geometry as one instance, so copies of it downstream share its mesh.",
        )
        .input("in", ValueType::Geometry)
        .cook(|c| Ok(Geometry::packed(c.geometry("in")?, Mat4::IDENTITY).into())),
    );
    registry.add(
        NodeDef::new(
            "attribute_promote",
            "modify",
            "Moves an attribute between points and primitives, averaging where several values meet.",
        )
        .input("in", ValueType::Geometry)
        .param(ParamDef::string("name", "Cd").doc("The attribute to move. It must be a number or a vector."))
        .param(
            ParamDef::choice("to", &["point", "prim"]).doc("The class to move it to; it is read from the other one."),
        )
        .param(
            ParamDef::choice("method", &["average", "max", "min"])
                .doc("How to combine the values that meet at an element."),
        )
        .param(ParamDef::bool("keep", false).doc("Keep the original attribute as well."))
        .cook(|c| {
            let mut geo = (*c.geometry("in")?).clone();
            let name = c.str("name");
            let to_point = c.str("to") == "point";
            let (from, to) = if to_point {
                (AttribClass::Prim, AttribClass::Point)
            } else {
                (AttribClass::Point, AttribClass::Prim)
            };
            let column = geo
                .attribs(from)
                .column(name)
                .ok_or_else(|| {
                    format!(
                        "there is no {} attribute `{name}`",
                        if to_point { "primitive" } else { "point" }
                    )
                })?
                .clone();
            let (values, width) = to_rows(&column).ok_or_else(|| format!("`{name}` is not a number or a vector"))?;
            let count = if to_point { geo.num_points() } else { geo.num_prims() };
            let method = c.str("method");
            let start = match method {
                "max" => f32::MIN,
                "min" => f32::MAX,
                _ => 0.0,
            };
            let mut out = vec![[start; 4]; count];
            let mut hits = vec![0u32; count];
            for prim in 0..geo.num_prims() {
                for &point in geo.prim_points(prim) {
                    let (source, target) = if to_point {
                        (prim, point as usize)
                    } else {
                        (point as usize, prim)
                    };
                    hits[target] += 1;
                    for k in 0..width {
                        let v = values[source][k];
                        out[target][k] = match method {
                            "max" => out[target][k].max(v),
                            "min" => out[target][k].min(v),
                            _ => out[target][k] + v,
                        };
                    }
                }
            }
            for (row, &n) in out.iter_mut().zip(&hits) {
                if n == 0 {
                    *row = [0.0; 4];
                } else if method == "average" {
                    row.iter_mut().for_each(|v| *v /= n as f32);
                }
            }
            geo.attribs_mut(to).insert(name, from_rows(&out, column.ty()))?;
            if !c.bool("keep") {
                geo.attribs_mut(from).remove(name);
            }
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new("attribute_transfer", "modify", "Copies a point attribute from the nearest points of another geometry, blended over a distance.")
            .input("in", ValueType::Geometry)
            .input("from", ValueType::Geometry)
            .param(ParamDef::string("name", "Cd").doc("The point attribute to copy. It must be a number or a vector."))
            .param(ParamDef::float("radius", 0.0).range(0.0, 100.0).doc("Blend the values of every source point within this many metres, nearer ones counting more. 0 takes the single nearest."))
            .cook(|c| {
                let mut geo = (*c.geometry("in")?).clone();
                let source = c.geometry("from")?;
                let name = c.str("name");
                let column = source
                    .points()
                    .column(name)
                    .ok_or_else(|| format!("input `from` has no point attribute `{name}`"))?;
                let (values, width) = to_rows(column).ok_or_else(|| format!("`{name}` is not a number or a vector"))?;
                if source.num_points() == 0 {
                    return Err("input `from` has no points".into());
                }
                let radius = c.f32("radius");
                let from = source.positions();
                let out: Vec<[f32; 4]> = geo
                    .positions()
                    .iter()
                    .map(|&p| {
                        let (mut nearest, mut best) = (0, f32::MAX);
                        let (mut sum, mut weight) = ([0.0f32; 4], 0.0f32);
                        for (i, &q) in from.iter().enumerate() {
                            let d = p.distance(q);
                            if d < best {
                                (nearest, best) = (i, d);
                            }
                            if d < radius {
                                let w = 1.0 - d / radius;
                                weight += w * w;
                                for k in 0..width {
                                    sum[k] += values[i][k] * w * w;
                                }
                            }
                        }
                        if weight > 0.0 { sum.map(|v| v / weight) } else { values[nearest] }
                    })
                    .collect();
                geo.points_mut().insert(name, from_rows(&out, column.ty()))?;
                Ok(geo.into())
            }),
    );
}

/// The numeric rows of a column, and how many components each has.
fn to_rows(column: &Column) -> Option<(Vec<[f32; 4]>, usize)> {
    Some(match column {
        Column::F32(v) => (v.iter().map(|&x| [x, 0.0, 0.0, 0.0]).collect(), 1),
        Column::I32(v) => (v.iter().map(|&x| [x as f32, 0.0, 0.0, 0.0]).collect(), 1),
        Column::Vec2(v) => (v.iter().map(|x| [x.x, x.y, 0.0, 0.0]).collect(), 2),
        Column::Vec3(v) => (v.iter().map(|x| [x.x, x.y, x.z, 0.0]).collect(), 3),
        Column::Vec4(v) => (v.iter().map(|x| x.to_array()).collect(), 4),
        Column::Str(_) => return None,
    })
}

fn from_rows(rows: &[[f32; 4]], ty: AttribType) -> Column {
    match ty {
        AttribType::F32 => rows.iter().map(|r| r[0]).collect::<Vec<f32>>().into(),
        AttribType::I32 => rows.iter().map(|r| r[0].round() as i32).collect::<Vec<i32>>().into(),
        AttribType::Vec2 => rows.iter().map(|r| Vec2::new(r[0], r[1])).collect::<Vec<Vec2>>().into(),
        AttribType::Vec3 => rows
            .iter()
            .map(|r| Vec3::new(r[0], r[1], r[2]))
            .collect::<Vec<Vec3>>()
            .into(),
        AttribType::Vec4 => rows
            .iter()
            .map(|r| wurld_core::Vec4::from_array(*r))
            .collect::<Vec<wurld_core::Vec4>>()
            .into(),
        AttribType::Str => unreachable!("string columns have no rows"),
    }
}

/// Runs optional code once per primitive with `@P` and `@N` set, and returns
/// the attribute it wrote as numbers. `None` if the code is empty.
fn run_per_prim(
    program: &wurld_graph::Program,
    geo: &Geometry,
    columns: impl FnOnce() -> (Vec<Vec3>, Vec<Vec3>),
    result: &str,
) -> Result<Option<Vec<f32>>, CookError> {
    if program.source().trim().is_empty() {
        return Ok(None);
    }
    let mut attribs = geo.prims().clone();
    let (centres, normals) = columns();
    attribs.set(names::P, centres)?;
    attribs.set(names::N, normals)?;
    attribs.remove(result);
    program.run(&mut attribs)?;
    Ok(match attribs.remove(result) {
        Some(Column::F32(v)) => Some(Arc::unwrap_or_clone(v)),
        Some(Column::I32(v)) => Some(v.iter().map(|&x| x as f32).collect()),
        _ => None,
    })
}

/// The geometry with only the listed primitives and the points they use.
pub(crate) fn keep_prims(geo: &Geometry, prims: &[u32]) -> Geometry {
    let mut used = vec![false; geo.num_points()];
    for &prim in prims {
        for &point in geo.prim_points(prim as usize) {
            used[point as usize] = true;
        }
    }
    // Loose points of a geometry without primitives are kept: they are data.
    if geo.num_prims() == 0 {
        used.iter_mut().for_each(|u| *u = true);
    }
    let points: Vec<u32> = (0..geo.num_points() as u32).filter(|&i| used[i as usize]).collect();
    subset(geo, prims, &points)
}

/// The same geometry with every polygon wound the other way.
pub(crate) fn reversed(geo: &Geometry) -> Geometry {
    let mut out = Geometry::new();
    *out.points_mut() = geo.points().clone();
    let mut vertex_order = Vec::with_capacity(geo.num_vertices());
    let mut face = Vec::new();
    for prim in 0..geo.num_prims() {
        face.clear();
        face.extend_from_slice(geo.prim_points(prim));
        let range = geo.prim_vertices(prim);
        if geo.prim_kind(prim) == PrimKind::Polygon {
            face.reverse();
            vertex_order.extend(range.rev().map(|v| v as u32));
        } else {
            vertex_order.extend(range.map(|v| v as u32));
        }
        out.add_prim(geo.prim_kind(prim), &face);
    }
    *out.attribs_mut(AttribClass::Vertex) = geo.attribs(AttribClass::Vertex).gather(&vertex_order);
    *out.prims_mut() = geo.prims().clone();
    *out.attribs_mut(AttribClass::Detail) = geo.attribs(AttribClass::Detail).clone();
    out.instances = geo.instances.clone();
    out.materials = geo.materials.clone();
    out
}

/// Moves every point through `f`, given the bounds of the points.
fn deform(c: &wurld_graph::Cook, f: impl Fn(&Aabb, Vec3) -> Vec3) -> wurld_graph::CookResult {
    let mut geo: Geometry = (*c.geometry("in")?).clone();
    let bounds = Aabb::from_points(geo.positions());
    for p in geo.positions_mut() {
        *p = f(&bounds, *p);
    }
    refresh_normals(&mut geo);
    Ok(Arc::new(geo).into())
}

#[cfg(test)]
mod tests {
    use crate::source::tests::{is_closed, volume};
    use crate::testing::{cook_error, cook_geometry};
    use wurld_core::{AttribClass, Vec2, Vec3};

    fn on(source: &str, node: &str) -> std::sync::Arc<wurld_core::Geometry> {
        cook_geometry(&format!(r#"{{ "src": {source}, "out": {node} }}"#))
    }
    const BOX: &str = r#"{ "type": "box", "params": { "size": [1, 2, 1], "centre": [0, 1, 0], "divisions": 4 } }"#;

    #[test]
    fn mirror_keeps_faces_outward() {
        let geo = on(
            r#"{ "type": "box", "params": { "centre": [2, 0, 0] } }"#,
            r#"{ "type": "mirror", "inputs": { "in": "src" } }"#,
        );
        assert_eq!(geo.num_prims(), 12);
        assert_eq!((geo.bounds().min.x, geo.bounds().max.x), (-2.5, 2.5));
        assert!((volume(&geo) - 2.0).abs() < 1e-5, "both halves face outward");
        let only = on(
            r#"{ "type": "box", "params": { "centre": [2, 0, 0] } }"#,
            r#"{ "type": "mirror", "inputs": { "in": "src" }, "params": { "keep": false, "offset": 1 } }"#,
        );
        assert_eq!((only.bounds().min.x, only.bounds().max.x), (-0.5, 0.5));
        assert!(volume(&only) > 0.0);
    }

    #[test]
    fn array_repeats_and_packs() {
        let row = on(
            r#"{ "type": "box" }"#,
            r#"{ "type": "array", "inputs": { "in": "src" }, "params": { "count": 4, "translate": [2, 0, 0], "centred": true } }"#,
        );
        assert_eq!(row.num_prims(), 24);
        assert_eq!((row.bounds().min.x, row.bounds().max.x), (-3.5, 3.5));
        let ring = on(
            r#"{ "type": "box", "params": { "centre": [3, 0, 0] } }"#,
            r#"{ "type": "array", "inputs": { "in": "src" }, "params": { "count": 4, "translate": [0, 0, 0], "rotate": [0, 90, 0], "pack": true } }"#,
        );
        assert_eq!(
            (
                ring.num_prims(),
                ring.instances.len(),
                ring.instances.prototypes().len()
            ),
            (0, 4, 1)
        );
        let b = ring.bounds();
        assert!((b.min.x + 3.5).abs() < 1e-4 && (b.max.z - 3.5).abs() < 1e-4);
    }

    #[test]
    fn deformers_move_the_far_end() {
        let twist = on(
            BOX,
            r#"{ "type": "twist", "inputs": { "in": "src" }, "params": { "angle": 90 } }"#,
        );
        assert!(is_closed(&twist));
        assert!((volume(&twist) - 2.0).abs() < 0.15);
        let top: Vec<Vec3> = twist.positions().iter().copied().filter(|p| p.y > 1.99).collect();
        assert!(
            top.iter().any(|p| (p.x - 0.5).abs() < 1e-4 && (p.z + 0.5).abs() < 1e-4),
            "{top:?}"
        );

        let bend = on(
            BOX,
            r#"{ "type": "bend", "inputs": { "in": "src" }, "params": { "angle": 90, "towards": "x" } }"#,
        );
        let b = bend.bounds();
        assert!(b.max.x > 1.2 && b.max.y < 1.9 && b.min.y > -1e-3, "{b:?}");
        assert!(cook_error(&format!(r#"{{ "src": {BOX}, "out": {{ "type": "bend", "inputs": {{ "in": "src" }}, "params": {{ "towards": "y" }} }} }}"#)).contains("different axis"));

        let taper = on(
            BOX,
            r#"{ "type": "taper", "inputs": { "in": "src" }, "params": { "scale": 0 } }"#,
        );
        assert!(
            (volume(&taper) - 2.0 / 3.0).abs() < 0.05,
            "a pyramid: {}",
            volume(&taper)
        );
        let bulge = on(
            BOX,
            r#"{ "type": "bulge", "inputs": { "in": "src" }, "params": { "amount": 1 } }"#,
        );
        assert!((bulge.bounds().size() - Vec3::new(2.0, 2.0, 2.0)).abs().max_element() < 1e-3);
        assert!(
            bulge
                .positions()
                .iter()
                .filter(|p| p.y == 0.0)
                .all(|p| p.x.abs() <= 0.5)
        );
    }

    #[test]
    fn smooth_shrinks_noise() {
        let rough = r#"{ "type": "noise_displace", "inputs": { "in": "g" }, "params": { "amplitude": 1, "frequency": 3, "direction": "up" } }"#;
        let graph = |iterations: u32| {
            format!(
                r#"{{ "g": {{ "type": "grid", "params": {{ "columns": 20, "rows": 20 }} }}, "src": {rough},
                "out": {{ "type": "smooth", "inputs": {{ "in": "src" }}, "params": {{ "iterations": {iterations} }} }} }}"#
            )
        };
        let (before, after) = (cook_geometry(&graph(0)), cook_geometry(&graph(20)));
        let inner = |geo: &wurld_core::Geometry| {
            let ys = geo
                .positions()
                .iter()
                .filter(|p| p.x.abs() < 4.0 && p.z.abs() < 4.0)
                .map(|p| p.y);
            ys.fold((f32::MAX, f32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)))
        };
        let ((lo0, hi0), (lo1, hi1)) = (inner(&before), inner(&after));
        assert!(hi1 - lo1 < (hi0 - lo0) * 0.6, "{} vs {}", hi1 - lo1, hi0 - lo0);
        assert_eq!(after.bounds().size().x, 10.0, "the boundary stays put");
    }

    #[test]
    fn normals_and_uvs_are_per_vertex() {
        let geo = on(
            r#"{ "type": "box" }"#,
            r#"{ "type": "normals", "inputs": { "in": "src" } }"#,
        );
        let n = geo.attribs(AttribClass::Vertex).get::<Vec3>("N").unwrap();
        for prim in 0..6 {
            let face = geo.prim_area_normal(prim).normalize();
            assert!(geo.prim_vertices(prim).all(|v| (n[v] - face).length() < 1e-5));
        }
        assert_eq!(geo.tri_mesh().positions.len(), 24);
        let smooth = on(
            r#"{ "type": "box" }"#,
            r#"{ "type": "normals", "inputs": { "in": "src" }, "params": { "crease": 180 } }"#,
        );
        assert!(smooth.points().has("N") && !smooth.attribs(AttribClass::Vertex).has("N"));

        let uv = on(
            r#"{ "type": "box", "params": { "size": [2, 2, 2] } }"#,
            r#"{ "type": "uv_project", "inputs": { "in": "src" }, "params": { "scale": 2 } }"#,
        );
        let uvs = uv.attribs(AttribClass::Vertex).get::<Vec2>("uv").unwrap();
        for prim in 0..6 {
            let range = uv.prim_vertices(prim);
            let (lo, hi) = range.fold((Vec2::MAX, Vec2::MIN), |(lo, hi), v| (lo.min(uvs[v]), hi.max(uvs[v])));
            assert_eq!(hi - lo, Vec2::ONE, "every face spans one tile");
        }
        let wrap = on(
            r#"{ "type": "cylinder" }"#,
            r#"{ "type": "uv_project", "inputs": { "in": "src" }, "params": { "kind": "cylinder" } }"#,
        );
        let uvs = wrap.attribs(AttribClass::Vertex).get::<Vec2>("uv").unwrap();
        assert!(
            uvs.iter()
                .all(|uv| (0.0..=1.0).contains(&uv.x) && (0.0..=1.0).contains(&uv.y))
        );
    }

    #[test]
    fn group_and_blast_select_faces() {
        let grouped = on(
            r#"{ "type": "box" }"#,
            r#"{ "type": "group", "inputs": { "in": "src" }, "params": { "name": "top", "facing": [0, 1, 0] } }"#,
        );
        assert_eq!(grouped.group(AttribClass::Prim, "top").unwrap().iter().sum::<i32>(), 1);
        let graph = |params: &str| {
            format!(
                r#"{{ "box": {{ "type": "box" }}, "src": {{ "type": "group", "inputs": {{ "in": "box" }}, "params": {{ "name": "top", "facing": [0, 1, 0] }} }},
                "out": {{ "type": "blast", "inputs": {{ "in": "src" }}, "params": {params} }} }}"#
            )
        };
        let open = cook_geometry(&graph(r#"{ "group": "top" }"#));
        assert_eq!((open.num_prims(), open.num_points()), (5, 8));
        let empty = cook_geometry(&graph(r#"{ "where": "   " }"#));
        assert_eq!(empty.num_prims(), 6);
        let integer = cook_geometry(&graph(r#"{ "where": "i@blast = @N.y > 0.5;" }"#));
        assert_eq!(integer.num_prims(), open.num_prims());
        assert_eq!(integer.positions(), open.positions());
        let lid = cook_geometry(&graph(r#"{ "group": "top", "invert": true }"#));
        assert_eq!((lid.num_prims(), lid.num_points()), (1, 4));
        lid.validate().unwrap();
        let coded = cook_geometry(&graph(r#"{ "where": "@blast = @N.y < -0.5 || @P.x > 0.4;" }"#));
        assert_eq!(coded.num_prims(), 4);
        assert!(cook_error(&graph(r#"{ "group": "lid" }"#)).contains("no primitive group `lid`"));
        let by_code = on(
            r#"{ "type": "box" }"#,
            r#"{ "type": "group", "inputs": { "in": "src" }, "params": { "name": "low", "where": "@keep = @P.y < -0.1;", "min": [-1, -1, 0] } }"#,
        );
        assert_eq!(by_code.group(AttribClass::Prim, "low").unwrap().iter().sum::<i32>(), 1);
    }

    #[test]
    fn bounds_and_pack() {
        let b = on(
            r#"{ "type": "sphere", "params": { "radius": 2, "centre": [1, 0, 0] } }"#,
            r#"{ "type": "bounds", "inputs": { "in": "src" }, "params": { "padding": 0.5 } }"#,
        );
        assert_eq!(b.num_prims(), 6);
        assert!((b.bounds().min - Vec3::new(-1.5, -2.5, -2.5)).length() < 1e-3);
        let packed = on(
            r#"{ "type": "box" }"#,
            r#"{ "type": "pack", "inputs": { "in": "src" } }"#,
        );
        assert_eq!((packed.num_points(), packed.instances.len()), (0, 1));
        assert_eq!(packed.bounds().size(), Vec3::ONE);
    }

    #[test]
    fn attributes_move_between_classes_and_geometries() {
        let graph = |out: &str| {
            format!(
                r#"{{ "box": {{ "type": "box" }},
            "src": {{ "type": "wrangle", "inputs": {{ "in": "box" }}, "params": {{ "code": "f@heat = @P.y > 0; @Cd = vec3(@P.y + 0.5, 0, 0);" }} }},
            "prim": {{ "type": "attribute_promote", "inputs": {{ "in": "src" }}, "params": {{ "name": "heat", "to": "prim" }} }},
            "back": {{ "type": "attribute_promote", "inputs": {{ "in": "prim" }}, "params": {{ "name": "heat", "to": "point", "method": "max", "keep": true }} }},
            "grid": {{ "type": "grid", "params": {{ "size": [1, 0, 1], "centre": [0, 0.6, 0], "columns": 1, "rows": 1 }} }},
            "moved": {{ "type": "attribute_transfer", "inputs": {{ "in": "grid", "from": "back" }} }},
            "bad": {{ "type": "attribute_promote", "inputs": {{ "in": "src" }}, "params": {{ "name": "nope", "to": "prim" }} }},
            "out": {{ "type": "merge", "inputs": {{ "in": ["{out}"] }} }} }}"#
            )
        };
        let prim = cook_geometry(&graph("prim"));
        assert!(!prim.points().has("heat"));
        let mut heat = prim.prims().get::<f32>("heat").unwrap().to_vec();
        heat.sort_by(f32::total_cmp);
        assert_eq!(heat, [0.0, 0.5, 0.5, 0.5, 0.5, 1.0]);
        let back = cook_geometry(&graph("back"));
        assert!(back.prims().has("heat"));
        assert_eq!(back.points().get::<f32>("heat").unwrap().iter().sum::<f32>(), 6.0);
        let moved = cook_geometry(&graph("moved"));
        assert_eq!(
            moved.points().get::<Vec3>("Cd").unwrap(),
            [Vec3::X; 4],
            "the nearest points are the top corners"
        );
        assert!(cook_error(&graph("bad")).contains("no point attribute `nope`"));
    }
}
