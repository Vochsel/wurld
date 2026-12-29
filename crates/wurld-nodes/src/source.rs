//! Primitive shapes to start a graph from.

use crate::util::kit::{Mesh, is_convex, parse_pairs, parse_rows, triangulate_outline};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;
use wurld_core::math::{atan2, cos, pow, sin};
use wurld_core::{AttribClass, Geometry, Vec2, Vec3, names};
use wurld_graph::{CookError, NodeDef, ParamDef, Registry, ValueType};

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "box",
            "source",
            "An axis-aligned box of quads. Faces share points, so it deforms without opening.",
        )
        .param(ParamDef::vec3("size", [1.0; 3]).doc("Edge lengths in metres."))
        .param(ParamDef::vec3("centre", [0.0; 3]).doc("Position of the middle of the box."))
        .param(
            ParamDef::int("divisions", 1)
                .range(1.0, 32.0)
                .doc("Quads along each edge."),
        )
        .cook(|c| Ok(make_box(c.vec3("size"), c.vec3("centre"), c.usize("divisions").max(1)).into())),
    );
    registry.add(
        NodeDef::new(
            "grid",
            "source",
            "A flat grid of quads in the ground plane, facing up, with `uv` from 0 to 1.",
        )
        .param(ParamDef::vec3("size", [10.0, 0.0, 10.0]).doc("Extent in metres along X and Z. Y is ignored."))
        .param(ParamDef::vec3("centre", [0.0; 3]).doc("Position of the middle of the grid."))
        .param(ParamDef::int("columns", 10).range(1.0, 512.0).doc("Quads along X."))
        .param(ParamDef::int("rows", 10).range(1.0, 512.0).doc("Quads along Z."))
        .cook(|c| {
            let (size, centre) = (c.vec3("size"), c.vec3("centre"));
            let (columns, rows) = (c.usize("columns").max(1), c.usize("rows").max(1));
            let mut geo = Geometry::new();
            let mut uvs = Vec::new();
            for j in 0..=rows {
                for i in 0..=columns {
                    let uv = Vec2::new(i as f32 / columns as f32, j as f32 / rows as f32);
                    geo.add_point(centre + Vec3::new((uv.x - 0.5) * size.x, 0.0, (uv.y - 0.5) * size.z));
                    uvs.push(uv);
                }
            }
            geo.points_mut().set(names::UV, uvs)?;
            let at = |i: usize, j: usize| (j * (columns + 1) + i) as u32;
            for j in 0..rows {
                for i in 0..columns {
                    geo.add_polygon(&[at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)]);
                }
            }
            Ok(geo.into())
        }),
    );

    registry.add(
        NodeDef::new(
            "sphere",
            "source",
            "A sphere: `uv` has rows and columns with poles on Y, `ico` has even triangles.",
        )
        .param(
            ParamDef::float("radius", 0.5)
                .range(0.01, 10.0)
                .doc("Radius in metres."),
        )
        .param(ParamDef::vec3("scale", [1.0; 3]).doc("Stretches the sphere into an ellipsoid."))
        .param(ParamDef::vec3("centre", [0.0; 3]).doc("Position of the middle."))
        .param(ParamDef::choice("kind", &["uv", "ico"]).doc("The layout of the faces."))
        .param(
            ParamDef::int("columns", 24)
                .range(3.0, 128.0)
                .doc("Faces around, for `uv`."),
        )
        .param(
            ParamDef::int("rows", 12)
                .range(2.0, 64.0)
                .doc("Faces from pole to pole, for `uv`."),
        )
        .param(
            ParamDef::int("subdivisions", 2)
                .range(0.0, 5.0)
                .doc("Times each triangle of the icosahedron is split in four, for `ico`."),
        )
        .cook(|c| {
            let (radii, centre) = (c.vec3("scale") * c.f32("radius"), c.vec3("centre"));
            if c.str("kind") == "ico" {
                let mut geo = icosphere(c.usize("subdivisions").min(6));
                for p in geo.positions_mut() {
                    *p = centre + *p * radii;
                }
                return Ok(geo.into());
            }
            let mut mesh = Mesh::new();
            mesh.ellipsoid(centre, radii, c.usize("columns"), c.usize("rows"));
            Ok(mesh.into_geometry().into())
        }),
    );
    let round = |def: NodeDef| {
        def.param(ParamDef::vec3("from", [0.0; 3]).doc("Centre of the first end, in metres."))
            .param(ParamDef::vec3("to", [0.0, 1.0, 0.0]).doc("Centre of the other end."))
            .param(ParamDef::int("sides", 16).range(3.0, 128.0).doc("Faces around."))
            .param(
                ParamDef::int("rows", 1)
                    .range(1.0, 64.0)
                    .doc("Faces along the length, for bending."),
            )
            .param(ParamDef::bool("caps", true).doc("Close the ends."))
    };
    registry.add(
        round(
            NodeDef::new(
                "cylinder",
                "source",
                "A cylinder between two positions. The side shades smooth and the caps flat.",
            )
            .param(
                ParamDef::float("radius", 0.5)
                    .range(0.001, 10.0)
                    .doc("Radius at `from`."),
            ),
        )
        .param(
            ParamDef::float("radius_top", -1.0)
                .range(-1.0, 10.0)
                .doc("Radius at `to`. Negative means the same as `radius`; 0 gives a cone."),
        )
        .cook(|c| {
            let top = c.f32("radius_top");
            let radius = c.f32("radius");
            Ok(round_solid(c, radius, if top < 0.0 { radius } else { top }, 0.0)?.into())
        }),
    );
    registry.add(
        round(
            NodeDef::new(
                "cone",
                "source",
                "A cone from a base circle at `from` to a point at `to`.",
            )
            .param(
                ParamDef::float("radius", 0.5)
                    .range(0.001, 10.0)
                    .doc("Radius of the base."),
            ),
        )
        .cook(|c| Ok(round_solid(c, c.f32("radius"), 0.0, 0.0)?.into())),
    );
    registry.add(
        round(
            NodeDef::new(
                "tube",
                "source",
                "A hollow cylinder with wall thickness: a pipe, a ring, a tyre blank.",
            )
            .param(ParamDef::float("radius", 0.5).range(0.001, 10.0).doc("Outer radius."))
            .param(
                ParamDef::float("inner_radius", 0.4)
                    .range(0.0, 10.0)
                    .doc("Radius of the hole."),
            ),
        )
        .cook(|c| {
            let radius = c.f32("radius");
            let inner = c.f32("inner_radius").clamp(0.0, radius * 0.999);
            Ok(round_solid(c, radius, radius, inner)?.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "torus",
            "source",
            "A ring of round section about the Y axis: a doughnut.",
        )
        .param(
            ParamDef::float("radius", 0.5)
                .range(0.01, 10.0)
                .doc("From the centre to the middle of the section."),
        )
        .param(
            ParamDef::float("section", 0.15)
                .range(0.001, 5.0)
                .doc("Radius of the round section."),
        )
        .param(ParamDef::vec3("centre", [0.0; 3]).doc("Position of the middle."))
        .param(
            ParamDef::int("segments", 32)
                .range(3.0, 256.0)
                .doc("Faces around the ring."),
        )
        .param(
            ParamDef::int("sides", 12)
                .range(3.0, 64.0)
                .doc("Faces around the section."),
        )
        .param(
            ParamDef::float("arc", 360.0)
                .range(1.0, 360.0)
                .doc("Degrees of the ring to make. Less than 360 leaves an open arc."),
        )
        .cook(|c| {
            let (radius, section, centre) = (c.f32("radius"), c.f32("section"), c.vec3("centre"));
            let (segments, sides) = (c.usize("segments").max(3), c.usize("sides").max(3));
            let arc = c.f32("arc").clamp(1.0, 360.0);
            let closed = arc >= 359.999;
            let rings = if closed { segments } else { segments + 1 };
            let mut mesh = Mesh::new();
            for i in 0..rings {
                let theta = (i as f32 / segments as f32 * arc).to_radians();
                let out = Vec3::new(cos(theta), 0.0, -sin(theta));
                for j in 0..sides {
                    let phi = j as f32 / sides as f32 * TAU;
                    mesh.point(centre + out * (radius + section * cos(phi)) + Vec3::Y * section * sin(phi));
                }
            }
            let n = sides as u32;
            for i in 0..segments as u32 {
                let k = if closed { (i + 1) % segments as u32 } else { i + 1 };
                for j in 0..n {
                    let l = (j + 1) % n;
                    mesh.poly(&[i * n + j, k * n + j, k * n + l, i * n + l]);
                }
            }
            Ok(mesh.into_geometry().into())
        }),
    );
    registry.add(
        NodeDef::new("plane", "source", "A single rectangle facing along an axis, with `uv`.")
            .param(
                ParamDef::float("width", 1.0)
                    .range(0.01, 100.0)
                    .doc("Size along the first axis, in metres."),
            )
            .param(
                ParamDef::float("height", 1.0)
                    .range(0.01, 100.0)
                    .doc("Size along the second axis."),
            )
            .param(ParamDef::vec3("centre", [0.0; 3]).doc("Position of the middle."))
            .param(ParamDef::choice("facing", &["y", "x", "z"]).doc("The axis the front faces along."))
            .cook(|c| {
                let (w, h, centre) = (c.f32("width") * 0.5, c.f32("height") * 0.5, c.vec3("centre"));
                let (u, v) = match c.str("facing") {
                    "x" => (Vec3::NEG_Z, Vec3::Y),
                    "z" => (Vec3::X, Vec3::Y),
                    _ => (Vec3::X, Vec3::NEG_Z),
                };
                let mut geo = Geometry::new();
                geo.add_points([-u * w - v * h, u * w - v * h, u * w + v * h, -u * w + v * h].map(|p| centre + p));
                geo.add_polygon(&[0, 1, 2, 3]);
                geo.points_mut()
                    .set(names::UV, vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y])?;
                Ok(geo.into())
            }),
    );
    registry.add(
        NodeDef::new("disc", "source", "A flat disc or ring in the ground plane, facing up.")
            .param(
                ParamDef::float("radius", 0.5)
                    .range(0.01, 100.0)
                    .doc("Outer radius in metres."),
            )
            .param(
                ParamDef::float("inner_radius", 0.0)
                    .range(0.0, 100.0)
                    .doc("Radius of the hole. 0 gives a full disc."),
            )
            .param(ParamDef::vec3("centre", [0.0; 3]).doc("Position of the middle."))
            .param(ParamDef::int("sides", 24).range(3.0, 256.0).doc("Edges around."))
            .cook(|c| {
                let (radius, centre, sides) = (c.f32("radius"), c.vec3("centre"), c.usize("sides").max(3));
                let inner = c.f32("inner_radius").clamp(0.0, radius * 0.999);
                let ring = |geo: &mut Geometry, r: f32| {
                    geo.add_points((0..sides).map(|i| {
                        let t = i as f32 / sides as f32 * TAU;
                        centre + Vec3::new(cos(t), 0.0, -sin(t)) * r
                    }))
                };
                let mut geo = Geometry::new();
                let outer = ring(&mut geo, radius);
                let n = sides as u32;
                if inner > 0.0 {
                    let hole = ring(&mut geo, inner);
                    for i in 0..n {
                        let j = (i + 1) % n;
                        geo.add_polygon(&[hole + i, outer + i, outer + j, hole + j]);
                    }
                } else {
                    geo.add_polygon(&(outer..outer + n).collect::<Vec<_>>());
                }
                Ok(geo.into())
            }),
    );
    registry.add(
        NodeDef::new(
            "polygon",
            "source",
            "A flat shape from a list of corners, such as a side profile to extrude. Concave shapes are triangulated.",
        )
        .param(
            ParamDef::string("points", "0,0 1,0 1,1 0,1")
                .doc("Corners as pairs of numbers in metres, in order around the shape."),
        )
        .param(
            ParamDef::choice("plane", &["xy", "xz", "zy"])
                .doc("The plane of the shape: `xy` stands upright facing +Z, `xz` lies flat facing up, `zy` faces +X."),
        )
        .param(ParamDef::bool("outline", false).doc("Make a closed polyline instead of a filled face."))
        .param(ParamDef::vec3("centre", [0.0; 3]).doc("Added to every corner."))
        .cook(|c| {
            let mut outline = parse_pairs(c.str("points"))?;
            if outline.len() < 3 {
                return Err("a polygon needs at least 3 corners".into());
            }
            let area: f32 = (0..outline.len())
                .map(|i| outline[i].perp_dot(outline[(i + 1) % outline.len()]))
                .sum();
            if area < 0.0 {
                outline.reverse();
            }
            let centre = c.vec3("centre");
            let place = |p: Vec2| {
                centre
                    + match c.str("plane") {
                        "xz" => Vec3::new(p.x, 0.0, -p.y),
                        "zy" => Vec3::new(0.0, p.y, -p.x),
                        _ => Vec3::new(p.x, p.y, 0.0),
                    }
            };
            let mut geo = Geometry::from_points(outline.iter().map(|&p| place(p)).collect());
            let all: Vec<u32> = (0..outline.len() as u32).collect();
            if c.bool("outline") {
                let mut closed = all;
                closed.push(0);
                geo.add_polyline(&closed);
            } else if is_convex(&outline) {
                geo.add_polygon(&all);
            } else {
                for t in triangulate_outline(&outline) {
                    geo.add_polygon(&t.map(|i| i as u32));
                }
            }
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "circle",
            "source",
            "A circle or arc as a polyline in the ground plane, to sweep or lathe.",
        )
        .param(
            ParamDef::float("radius", 1.0)
                .range(0.01, 100.0)
                .doc("Radius in metres."),
        )
        .param(ParamDef::vec3("centre", [0.0; 3]).doc("Position of the middle."))
        .param(ParamDef::int("segments", 32).range(3.0, 512.0).doc("Straight pieces."))
        .param(
            ParamDef::float("arc", 360.0)
                .range(1.0, 360.0)
                .doc("Degrees to draw, anticlockwise seen from above, starting at +X."),
        )
        .cook(|c| {
            let (radius, centre, segments) = (c.f32("radius"), c.vec3("centre"), c.usize("segments").max(3));
            let arc = c.f32("arc").clamp(1.0, 360.0);
            let closed = arc >= 359.999;
            let count = if closed { segments } else { segments + 1 };
            let mut geo = Geometry::from_points(
                (0..count)
                    .map(|i| {
                        let t = (i as f32 / segments as f32 * arc).to_radians();
                        centre + Vec3::new(cos(t), 0.0, -sin(t)) * radius
                    })
                    .collect(),
            );
            let mut line: Vec<u32> = (0..count as u32).collect();
            if closed {
                line.push(0);
            }
            geo.add_polyline(&line);
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "platonic",
            "source",
            "A regular solid with flat faces, inside a sphere of the given radius.",
        )
        .param(
            ParamDef::choice(
                "kind",
                &["tetrahedron", "octahedron", "dodecahedron", "icosahedron", "cube"],
            )
            .doc("Which solid."),
        )
        .param(
            ParamDef::float("radius", 0.5)
                .range(0.01, 10.0)
                .doc("Distance from the centre to each corner."),
        )
        .param(ParamDef::vec3("centre", [0.0; 3]).doc("Position of the middle."))
        .cook(|c| {
            let mut geo = platonic(c.str("kind"));
            let (radius, centre) = (c.f32("radius"), c.vec3("centre"));
            for p in geo.positions_mut() {
                *p = centre + p.normalize() * radius;
            }
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "superquadric",
            "source",
            "A rounded box, pillow, barrel or star: a sphere whose roundness is set by two exponents.",
        )
        .param(ParamDef::vec3("size", [1.0; 3]).doc("Full extent along each axis, in metres."))
        .param(ParamDef::vec3("centre", [0.0; 3]).doc("Position of the middle."))
        .param(
            ParamDef::float("roundness_side", 0.3)
                .range(0.05, 2.5)
                .doc("Shape seen from above: 1 is round, towards 0 is square, 2 is a diamond."),
        )
        .param(
            ParamDef::float("roundness_top", 0.3)
                .range(0.05, 2.5)
                .doc("Shape seen from the side: 1 is round, towards 0 is square."),
        )
        .param(ParamDef::int("columns", 32).range(4.0, 128.0).doc("Faces around."))
        .param(
            ParamDef::int("rows", 16)
                .range(2.0, 64.0)
                .doc("Faces from top to bottom."),
        )
        .cook(|c| {
            let (half, centre) = (c.vec3("size") * 0.5, c.vec3("centre"));
            let (e_side, e_top) = (c.f32("roundness_side").max(0.02), c.f32("roundness_top").max(0.02));
            let mut mesh = Mesh::new();
            mesh.ellipsoid(
                Vec3::ZERO,
                Vec3::ONE,
                c.usize("columns").max(4) / 4 * 4,
                c.usize("rows").max(2),
            );
            let mut geo = mesh.into_geometry();
            let spow = |v: f32, e: f32| v.signum() * pow(v.abs(), e);
            for p in geo.positions_mut() {
                // Recover the angles of the unit sphere, then apply the exponents.
                let ring = (p.x * p.x + p.z * p.z).sqrt();
                let (cu, su) = if ring > 1e-6 {
                    (p.x / ring, p.z / ring)
                } else {
                    (1.0, 0.0)
                };
                let r = spow(ring, e_top);
                *p = centre + half * Vec3::new(r * spow(cu, e_side), spow(p.y, e_top), r * spow(su, e_side));
            }
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "lathe",
            "source",
            "Spins a profile about the Y axis: vases, posts, domes, wheels. The profile is text, or a wired polyline.",
        )
        .optional_input("profile", ValueType::Geometry)
        .param(
            ParamDef::string("points", "0,0 0.3,0 0.2,0.6 0.25,0.7 0,0.7")
                .doc("Profile as `radius,height` pairs in metres, from bottom to top. Used when nothing is wired."),
        )
        .param(ParamDef::int("sides", 24).range(3.0, 256.0).doc("Faces around."))
        .param(
            ParamDef::float("crease", 35.0)
                .range(0.0, 180.0)
                .doc("Corners of the profile sharper than this many degrees shade as hard edges."),
        )
        .cook(|c| {
            let profile: Vec<Vec2> = match c.opt::<Arc<Geometry>>("profile")? {
                Some(curve) => {
                    if curve.num_prims() == 0 {
                        return Err("input `profile` has no polyline".into());
                    }
                    let p = curve.positions();
                    curve
                        .prim_points(0)
                        .iter()
                        .map(|&i| {
                            Vec2::new(
                                (p[i as usize].x * p[i as usize].x + p[i as usize].z * p[i as usize].z).sqrt(),
                                p[i as usize].y,
                            )
                        })
                        .collect()
                }
                None => parse_pairs(c.str("points"))?,
            };
            if profile.len() < 2 {
                return Err("a lathe profile needs at least 2 points".into());
            }
            Ok(lathe(&profile, c.usize("sides").max(3), c.f32("crease")).into())
        }),
    );
    registry.add(
        NodeDef::new(
            "loft",
            "source",
            "A skin over rounded-rectangle sections placed along X: car bodies, hulls, cushions, bottles on their side.",
        )
        .param(
            ParamDef::string(
                "sections",
                "-1 0.6 0.4 0.3 0.5; 0 1 0.8 0.4 0.4; 1 0.5 0.3 0.25 0.6",
            )
            .doc("One section per `;`: `x width height centre_y roundness`. Roundness 1 is an ellipse, towards 0 a rectangle; an optional sixth number narrows the top (0 to 1)."),
        )
        .param(ParamDef::int("sides", 24).range(4.0, 128.0).doc("Faces around each section."))
        .param(
            ParamDef::int("smooth", 4)
                .range(1.0, 16.0)
                .doc("Rings between neighbouring sections; more than 1 rounds the profile along the length."),
        )
        .param(ParamDef::bool("caps", true).doc("Close the two ends."))
        .cook(|c| {
            let rows = parse_rows(c.str("sections"))?;
            if rows.len() < 2 || rows.iter().any(|r| r.len() < 4) {
                return Err("`sections` needs at least 2 sections of `x width height centre_y [roundness] [narrowing]`".into());
            }
            let sections: Vec<[f32; 6]> = rows
                .iter()
                .map(|r| [r[0], r[1], r[2], r[3], r.get(4).copied().unwrap_or(0.5), r.get(5).copied().unwrap_or(0.0)])
                .collect();
            Ok(loft(&sections, c.usize("sides").max(4), c.usize("smooth").max(1), c.bool("caps")).into())
        }),
    );
}

pub(crate) fn make_box(size: Vec3, centre: Vec3, n: usize) -> Geometry {
    let mut geo = Geometry::new();
    let mut lattice: HashMap<[usize; 3], u32> = HashMap::new();
    let mut point = |geo: &mut Geometry, at: [usize; 3]| {
        *lattice.entry(at).or_insert_with(|| {
            let unit = Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32) / n as f32 - 0.5;
            geo.add_point(centre + unit * size)
        })
    };
    // Each face: the fixed axis, its side, and the two axes that span it,
    // ordered so the quads face outward.
    for (axis, u_axis, v_axis) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
        for side in [0, n] {
            for j in 0..n {
                for i in 0..n {
                    let corner = |du: usize, dv: usize| {
                        let mut at = [0; 3];
                        at[axis] = side;
                        at[u_axis] = i + du;
                        at[v_axis] = j + dv;
                        at
                    };
                    let mut quad =
                        [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)].map(|at| point(&mut geo, at));
                    if side == 0 {
                        quad.reverse();
                    }
                    geo.add_polygon(&quad);
                }
            }
        }
    }
    debug_assert_eq!(geo.attribs(AttribClass::Prim).len(), 6 * n * n);
    geo
}

/// A cylinder, cone or pipe between the `from` and `to` parameters.
fn round_solid(c: &wurld_graph::Cook, radius: f32, radius_top: f32, inner: f32) -> Result<Geometry, CookError> {
    let (from, to) = (c.vec3("from"), c.vec3("to"));
    let (sides, rows, caps) = (c.usize("sides").max(3), c.usize("rows").max(1), c.bool("caps"));
    let length = (to - from).length();
    if length < 1e-6 {
        return Err("`from` and `to` are the same position".into());
    }
    let axis = (to - from) / length;
    let x = axis.any_orthonormal_vector();
    let y = axis.cross(x);
    let mut mesh = Mesh::new();
    let n = sides as u32;
    let wall = |mesh: &mut Mesh, r0: f32, r1: f32, outward: bool| -> (Vec<Vec3>, Vec<Vec3>) {
        let first = mesh.p.len() as u32;
        let (mut bottom, mut top) = (Vec::new(), Vec::new());
        for j in 0..=rows {
            let t = j as f32 / rows as f32;
            let r = r0 + (r1 - r0) * t;
            if r <= 1e-6 {
                let p = from + axis * (length * t);
                mesh.point(p);
                if j == 0 {
                    bottom.push(p)
                } else {
                    top.push(p)
                }
                continue;
            }
            for i in 0..sides {
                let a = i as f32 / sides as f32 * TAU;
                let p = from + axis * (length * t) + (x * cos(a) + y * sin(a)) * r;
                mesh.point(p);
                if j == 0 {
                    bottom.push(p);
                } else if j == rows {
                    top.push(p);
                }
            }
        }
        // A cone has a single point as its last ring.
        let pointed = r1 <= 1e-6;
        for j in 0..rows as u32 {
            for i in 0..n {
                let k = (i + 1) % n;
                let (a, b) = (first + j * n + i, first + j * n + k);
                let face: Vec<u32> = if pointed && j == rows as u32 - 1 {
                    vec![a, b, first + rows as u32 * n]
                } else {
                    vec![a, b, b + n, a + n]
                };
                if outward {
                    mesh.poly(&face);
                } else {
                    mesh.poly(&face.iter().rev().copied().collect::<Vec<_>>());
                }
            }
        }
        (bottom, top)
    };
    let (bottom, top) = wall(&mut mesh, radius, radius_top, true);
    if inner > 0.0 {
        let (hole_bottom, hole_top) = wall(&mut mesh, inner, inner, false);
        if caps {
            for i in 0..sides {
                let j = (i + 1) % sides;
                mesh.quad_p(top[i], top[j], hole_top[j], hole_top[i]);
                mesh.quad_p(bottom[j], bottom[i], hole_bottom[i], hole_bottom[j]);
            }
        }
    } else if caps {
        if bottom.len() >= 3 {
            let mut cap = bottom;
            cap.reverse();
            mesh.poly_p(&cap);
        }
        if top.len() >= 3 {
            mesh.poly_p(&top);
        }
    }
    Ok(mesh.into_geometry())
}

/// A unit icosphere with shared points.
fn icosphere(subdivisions: usize) -> Geometry {
    let base = platonic("icosahedron");
    let mut points: Vec<Vec3> = base.positions().iter().map(|p| p.normalize()).collect();
    // The platonic solid has unshared points; weld them by position.
    let mut weld: Vec<u32> = Vec::new();
    let mut unique: Vec<Vec3> = Vec::new();
    for p in &points {
        let found = unique.iter().position(|q| q.distance(*p) < 1e-4);
        weld.push(found.unwrap_or_else(|| {
            unique.push(*p);
            unique.len() - 1
        }) as u32);
    }
    let mut triangles: Vec<[u32; 3]> = (0..base.num_prims())
        .map(|prim| {
            let f = base.prim_points(prim);
            [weld[f[0] as usize], weld[f[1] as usize], weld[f[2] as usize]]
        })
        .collect();
    points = unique;
    for _ in 0..subdivisions {
        let mut midpoints: HashMap<(u32, u32), u32> = HashMap::new();
        let mut next = Vec::with_capacity(triangles.len() * 4);
        for [a, b, c] in triangles {
            let mut mid = |i: u32, j: u32| {
                *midpoints.entry((i.min(j), i.max(j))).or_insert_with(|| {
                    points.push(((points[i as usize] + points[j as usize]) * 0.5).normalize());
                    points.len() as u32 - 1
                })
            };
            let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
            next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        triangles = next;
    }
    let mut geo = Geometry::from_points(points);
    for t in triangles {
        geo.add_polygon(&t);
    }
    geo
}

/// A regular solid with one set of points per face, corners on the unit sphere.
fn platonic(kind: &str) -> Geometry {
    let phi = (1.0 + 5.0f32.sqrt()) * 0.5;
    let (corners, faces): (Vec<Vec3>, Vec<Vec<usize>>) = match kind {
        "tetrahedron" => (
            vec![
                Vec3::new(1., 1., 1.),
                Vec3::new(1., -1., -1.),
                Vec3::new(-1., 1., -1.),
                Vec3::new(-1., -1., 1.),
            ],
            vec![vec![0, 1, 2], vec![0, 3, 1], vec![0, 2, 3], vec![1, 3, 2]],
        ),
        "octahedron" => (
            vec![Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z],
            vec![
                vec![2, 4, 0],
                vec![2, 0, 5],
                vec![2, 5, 1],
                vec![2, 1, 4],
                vec![3, 0, 4],
                vec![3, 5, 0],
                vec![3, 1, 5],
                vec![3, 4, 1],
            ],
        ),
        "cube" => {
            let geo = make_box(Vec3::ONE, Vec3::ZERO, 1);
            let faces = (0..6)
                .map(|f| geo.prim_points(f).iter().map(|&i| i as usize).collect())
                .collect();
            (geo.positions().to_vec(), faces)
        }
        _ => {
            let ico: Vec<Vec3> = vec![
                Vec3::new(-1., phi, 0.),
                Vec3::new(1., phi, 0.),
                Vec3::new(-1., -phi, 0.),
                Vec3::new(1., -phi, 0.),
                Vec3::new(0., -1., phi),
                Vec3::new(0., 1., phi),
                Vec3::new(0., -1., -phi),
                Vec3::new(0., 1., -phi),
                Vec3::new(phi, 0., -1.),
                Vec3::new(phi, 0., 1.),
                Vec3::new(-phi, 0., -1.),
                Vec3::new(-phi, 0., 1.),
            ];
            let ico_faces: Vec<Vec<usize>> = [
                [0, 11, 5],
                [0, 5, 1],
                [0, 1, 7],
                [0, 7, 10],
                [0, 10, 11],
                [1, 5, 9],
                [5, 11, 4],
                [11, 10, 2],
                [10, 7, 6],
                [7, 1, 8],
                [3, 9, 4],
                [3, 4, 2],
                [3, 2, 6],
                [3, 6, 8],
                [3, 8, 9],
                [4, 9, 5],
                [2, 4, 11],
                [6, 2, 10],
                [8, 6, 7],
                [9, 8, 1],
            ]
            .iter()
            .map(|f| f.to_vec())
            .collect();
            if kind == "icosahedron" {
                (ico, ico_faces)
            } else {
                // The dodecahedron is the dual: a corner per face of the
                // icosahedron, a face per corner.
                let centres: Vec<Vec3> = ico_faces
                    .iter()
                    .map(|f| (ico[f[0]] + ico[f[1]] + ico[f[2]]) / 3.0)
                    .collect();
                let faces = (0..12)
                    .map(|corner| {
                        let axis = ico[corner].normalize();
                        let x = axis.any_orthonormal_vector();
                        let y = axis.cross(x);
                        let mut around: Vec<usize> = (0..20).filter(|&f| ico_faces[f].contains(&corner)).collect();
                        around.sort_by(|&a, &b| {
                            let angle = |f: usize| atan2(centres[f].dot(y), centres[f].dot(x));
                            angle(a).total_cmp(&angle(b))
                        });
                        around
                    })
                    .collect();
                (centres, faces)
            }
        }
    };
    let mut mesh = Mesh::new();
    for face in faces {
        let points: Vec<Vec3> = face.iter().map(|&i| corners[i]).collect();
        mesh.poly_p(&points);
    }
    mesh.into_geometry()
}

/// Spins `radius, height` pairs about Y. Profile corners sharper than
/// `crease` degrees get their own ring of points, so they shade hard.
pub(crate) fn lathe(profile: &[Vec2], sides: usize, crease: f32) -> Geometry {
    let limit = cos(crease.clamp(0.0, 180.0).to_radians());
    let mut mesh = Mesh::new();
    let n = sides as u32;
    let ring = |mesh: &mut Mesh, at: Vec2| -> (u32, bool) {
        let first = mesh.p.len() as u32;
        if at.x.abs() < 1e-6 {
            mesh.point(Vec3::new(0.0, at.y, 0.0));
            return (first, true);
        }
        for i in 0..sides {
            let t = i as f32 / sides as f32 * TAU;
            mesh.point(Vec3::new(cos(t) * at.x, at.y, -sin(t) * at.x));
        }
        (first, false)
    };
    let mut previous = ring(&mut mesh, profile[0]);
    for i in 1..profile.len() {
        let (a, b) = (profile[i - 1], profile[i]);
        if a.distance(b) < 1e-7 {
            continue;
        }
        let next = ring(&mut mesh, b);
        // Going up the profile with the surface outside means anticlockwise
        // faces seen from outside.
        for s in 0..n {
            let t = (s + 1) % n;
            match (previous.1, next.1) {
                (false, false) => mesh.poly(&[previous.0 + s, previous.0 + t, next.0 + t, next.0 + s]),
                (true, false) => mesh.poly(&[previous.0, next.0 + t, next.0 + s]),
                (false, true) => mesh.poly(&[previous.0 + s, previous.0 + t, next.0]),
                (true, true) => {}
            }
        }
        previous = next;
        // A sharp corner ahead: start the next band from a fresh ring.
        if i + 1 < profile.len() {
            let (d0, d1) = ((b - a).normalize_or_zero(), (profile[i + 1] - b).normalize_or_zero());
            if d0.dot(d1) < limit {
                previous = ring(&mut mesh, b);
            }
        }
    }
    mesh.into_geometry()
}

/// Skins sections `[x, width, height, centre_y, roundness, narrowing]`.
fn loft(sections: &[[f32; 6]], sides: usize, smooth: usize, caps: bool) -> Geometry {
    // Catmull-Rom between sections, so the body curves along its length.
    let at = |i: isize| sections[i.clamp(0, sections.len() as isize - 1) as usize];
    let mut rings: Vec<[f32; 6]> = Vec::new();
    for i in 0..sections.len() - 1 {
        let (p0, p1, p2, p3) = (
            at(i as isize - 1),
            at(i as isize),
            at(i as isize + 1),
            at(i as isize + 2),
        );
        for step in 0..smooth {
            let t = step as f32 / smooth as f32;
            let mut ring = [0.0; 6];
            for k in 0..6 {
                let linear = p1[k] + (p2[k] - p1[k]) * t;
                let spline = 0.5
                    * (2.0 * p1[k]
                        + (p2[k] - p0[k]) * t
                        + (2.0 * p0[k] - 5.0 * p1[k] + 4.0 * p2[k] - p3[k]) * t * t
                        + (3.0 * p1[k] - p0[k] - 3.0 * p2[k] + p3[k]) * t * t * t);
                // Position along X stays linear so rings never cross.
                ring[k] = if k == 0 {
                    linear
                } else {
                    spline.clamp(p1[k].min(p2[k]), p1[k].max(p2[k]))
                };
            }
            rings.push(ring);
        }
    }
    rings.push(sections[sections.len() - 1]);
    let mut mesh = Mesh::new();
    let spow = |v: f32, e: f32| v.signum() * pow(v.abs(), e);
    for ring in &rings {
        let [x, width, height, centre_y, roundness, narrowing] = *ring;
        let e = roundness.clamp(0.05, 2.0);
        for s in 0..sides {
            let t = s as f32 / sides as f32 * TAU;
            let (cy, cz) = (spow(sin(t), e), spow(cos(t), e));
            let narrow = 1.0 - narrowing.clamp(0.0, 0.95) * (cy * 0.5 + 0.5);
            mesh.point(Vec3::new(
                x,
                centre_y + cy * height.max(1e-4) * 0.5,
                cz * width.max(1e-4) * 0.5 * narrow,
            ));
        }
    }
    let n = sides as u32;
    for i in 0..rings.len() as u32 - 1 {
        for s in 0..n {
            let t = (s + 1) % n;
            mesh.poly(&[i * n + s, (i + 1) * n + s, (i + 1) * n + t, i * n + t]);
        }
    }
    if caps {
        let first: Vec<Vec3> = (0..sides).map(|s| mesh.p[s]).collect();
        let last: Vec<Vec3> = (0..sides).map(|s| mesh.p[(rings.len() - 1) * sides + s]).collect();
        mesh.poly_p(&first);
        mesh.poly_p(&last.into_iter().rev().collect::<Vec<_>>());
    }
    mesh.into_geometry()
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::testing::cook_geometry;
    use wurld_core::{Vec2, Vec3};

    #[test]
    fn box_faces_point_outward() {
        let geo = cook_geometry(
            r#"{ "out": { "type": "box", "params": { "size": [2, 4, 6], "centre": [1, 0, 0], "divisions": 3 } } }"#,
        );
        assert_eq!((geo.num_points(), geo.num_prims()), (56, 54));
        assert_eq!(geo.bounds().min, Vec3::new(0.0, -2.0, -3.0));
        assert_eq!(geo.bounds().max, Vec3::new(2.0, 2.0, 3.0));
        let centre = Vec3::X;
        for prim in 0..geo.num_prims() {
            let on_face = geo.positions()[geo.prim_points(prim)[0] as usize];
            assert!(
                geo.prim_area_normal(prim).dot(on_face - centre) > 0.0,
                "prim {prim} faces inward"
            );
        }
    }

    #[test]
    fn grid_faces_up() {
        let geo =
            cook_geometry(r#"{ "out": { "type": "grid", "params": { "size": [4, 0, 2], "columns": 4, "rows": 2 } } }"#);
        assert_eq!((geo.num_points(), geo.num_prims()), (15, 8));
        assert!((0..8).all(|prim| geo.prim_area_normal(prim).y > 0.0));
        assert_eq!(geo.positions()[14], Vec3::new(2.0, 0.0, 1.0));
        assert_eq!(geo.points().get::<Vec2>("uv").unwrap()[14], Vec2::ONE);
    }

    use wurld_core::{Geometry, PrimKind};

    /// Signed volume by the divergence theorem: positive when faces point outward.
    pub(crate) fn volume(geo: &Geometry) -> f32 {
        let p = geo.positions();
        let mut v = 0.0;
        for prim in 0..geo.num_prims() {
            let f = geo.prim_points(prim);
            for i in 1..f.len() - 1 {
                v += p[f[0] as usize].dot(p[f[i] as usize].cross(p[f[i + 1] as usize])) / 6.0;
            }
        }
        v
    }

    /// True if every edge is used once in each direction: a closed, consistently wound surface.
    pub(crate) fn is_closed(geo: &Geometry) -> bool {
        use std::collections::HashMap;
        // Compare by position, because flat faces do not share points.
        let key = |i: u32| {
            let p = geo.positions()[i as usize];
            [
                (p.x * 2e3).round() as i64,
                (p.y * 2e3).round() as i64,
                (p.z * 2e3).round() as i64,
            ]
        };
        let mut edges: HashMap<([i64; 3], [i64; 3]), i32> = HashMap::new();
        for prim in 0..geo.num_prims() {
            let f = geo.prim_points(prim);
            for i in 0..f.len() {
                let (a, b) = (key(f[i]), key(f[(i + 1) % f.len()]));
                if a == b {
                    continue;
                }
                *edges.entry((a, b)).or_default() += 1;
                *edges.entry((b, a)).or_default() -= 1;
            }
        }
        edges.values().all(|&n| n == 0)
    }

    fn one(node: &str) -> std::sync::Arc<Geometry> {
        cook_geometry(&format!(r#"{{ "out": {node} }}"#))
    }

    #[test]
    fn spheres_are_closed_and_the_right_size() {
        for (kind, prims) in [("uv", 24 * 12), ("ico", 20 * 16)] {
            let geo = one(&format!(
                r#"{{ "type": "sphere", "params": {{ "kind": "{kind}", "radius": 2, "centre": [0, 2, 0] }} }}"#
            ));
            assert_eq!(geo.num_prims(), prims, "{kind}");
            assert!(is_closed(&geo), "{kind}");
            let v = volume(&geo);
            let exact = 4.0 / 3.0 * std::f32::consts::PI * 8.0;
            assert!(v > exact * 0.93 && v <= exact, "{kind}: {v} vs {exact}");
            assert!((geo.bounds().max.y - 4.0).abs() < 1e-4 && geo.bounds().min.y.abs() < 1e-4);
        }
    }

    #[test]
    fn cylinder_cone_and_tube() {
        let cylinder = one(
            r#"{ "type": "cylinder", "params": { "from": [0, 0, 0], "to": [0, 2, 0], "radius": 1, "sides": 32 } }"#,
        );
        assert!(is_closed(&cylinder));
        assert!((volume(&cylinder) - std::f32::consts::TAU).abs() < 0.1);
        let lying = one(
            r#"{ "type": "cylinder", "params": { "from": [0, 1, 0], "to": [3, 1, 0], "radius": 0.5, "radius_top": 0.25, "rows": 3 } }"#,
        );
        assert!(is_closed(&lying) && volume(&lying) > 0.0);
        assert!(
            (lying.bounds().size() - wurld_core::Vec3::new(3.0, 1.0, 1.0))
                .abs()
                .max_element()
                < 0.02
        );
        let cone = one(r#"{ "type": "cone", "params": { "radius": 1, "to": [0, 3, 0], "sides": 32, "rows": 2 } }"#);
        assert!(is_closed(&cone));
        assert!((volume(&cone) - std::f32::consts::PI).abs() < 0.08, "{}", volume(&cone));
        let tube = one(r#"{ "type": "tube", "params": { "radius": 1, "inner_radius": 0.5, "sides": 32 } }"#);
        assert!(is_closed(&tube));
        assert!(
            (volume(&tube) - std::f32::consts::PI * 0.75).abs() < 0.05,
            "{}",
            volume(&tube)
        );
        let open = one(r#"{ "type": "cylinder", "params": { "caps": false } }"#);
        assert!(!is_closed(&open));
        assert!(
            crate::testing::cook_error(r#"{ "out": { "type": "cylinder", "params": { "to": [0, 0, 0] } } }"#)
                .contains("same position")
        );
    }

    #[test]
    fn torus_disc_plane_circle() {
        let torus =
            one(r#"{ "type": "torus", "params": { "radius": 2, "section": 0.5, "segments": 48, "sides": 24 } }"#);
        assert!(is_closed(&torus));
        let exact = 2.0 * std::f32::consts::PI * std::f32::consts::PI * 2.0 * 0.25;
        assert!((volume(&torus) - exact).abs() < exact * 0.03, "{}", volume(&torus));
        let arc = one(r#"{ "type": "torus", "params": { "arc": 90 } }"#);
        assert!(!is_closed(&arc) && arc.bounds().min.x > -0.2);
        let disc = one(r#"{ "type": "disc", "params": { "radius": 2, "sides": 16 } }"#);
        assert_eq!(disc.num_prims(), 1);
        assert!(disc.prim_area_normal(0).y > 0.0);
        let ring = one(r#"{ "type": "disc", "params": { "radius": 2, "inner_radius": 1, "sides": 16 } }"#);
        assert!((0..16).all(|i| ring.prim_area_normal(i).y > 0.0));
        for (facing, axis) in [("y", Vec3::Y), ("x", Vec3::X), ("z", Vec3::Z)] {
            let plane = one(&format!(
                r#"{{ "type": "plane", "params": {{ "width": 2, "height": 4, "facing": "{facing}" }} }}"#
            ));
            assert!((plane.prim_area_normal(0) - axis * 16.0).length() < 1e-4, "{facing}");
            assert_eq!(plane.points().get::<Vec2>("uv").unwrap()[2], Vec2::ONE);
        }
        let circle = one(r#"{ "type": "circle", "params": { "radius": 3, "segments": 12 } }"#);
        assert_eq!(
            (circle.prim_kind(0), circle.prim_points(0).len()),
            (PrimKind::Polyline, 13)
        );
        let half = one(r#"{ "type": "circle", "params": { "arc": 180, "segments": 12 } }"#);
        assert_eq!(half.num_points(), 13);
        assert!(half.bounds().max.z < 1e-4, "anticlockwise from +X goes through -Z");
    }

    #[test]
    fn polygon_fills_concave_shapes() {
        let l = one(r#"{ "type": "polygon", "params": { "points": "0,0 2,0 2,1 1,1 1,2 0,2" } }"#);
        assert_eq!(l.num_prims(), 4);
        let area: f32 = (0..4).map(|i| l.prim_area_normal(i).z * 0.5).sum();
        assert!((area - 3.0).abs() < 1e-5);
        // Clockwise input is turned to face the front.
        let flat = one(r#"{ "type": "polygon", "params": { "points": "0,0 0,1 1,1 1,0", "plane": "xz" } }"#);
        assert_eq!(flat.num_prims(), 1);
        assert!(flat.prim_area_normal(0).y > 0.0);
        let side = one(r#"{ "type": "polygon", "params": { "points": "0,0 1,0 0,1", "plane": "zy" } }"#);
        assert!(side.prim_area_normal(0).x > 0.0);
        let outline = one(r#"{ "type": "polygon", "params": { "points": "0,0 1,0 0,1", "outline": true } }"#);
        assert_eq!(outline.prim_points(0), [0, 1, 2, 0]);
        assert!(
            crate::testing::cook_error(r#"{ "out": { "type": "polygon", "params": { "points": "0,0 1,z" } } }"#)
                .contains("not a number")
        );
    }

    #[test]
    fn platonic_solids_have_the_right_faces() {
        for (kind, faces, corners) in [
            ("tetrahedron", 4, 3),
            ("octahedron", 8, 3),
            ("dodecahedron", 12, 5),
            ("icosahedron", 20, 3),
            ("cube", 6, 4),
        ] {
            let geo = one(&format!(
                r#"{{ "type": "platonic", "params": {{ "kind": "{kind}", "radius": 2 }} }}"#
            ));
            assert_eq!(geo.num_prims(), faces, "{kind}");
            assert!((0..faces).all(|f| geo.prim_points(f).len() == corners), "{kind}");
            assert!(is_closed(&geo), "{kind}");
            assert!(volume(&geo) > 0.0, "{kind} faces outward");
            assert!(geo.positions().iter().all(|p| (p.length() - 2.0).abs() < 1e-4));
        }
    }

    #[test]
    fn superquadric_goes_from_box_to_ball() {
        let graph = |e: f32| {
            format!(
                r#"{{ "type": "superquadric", "params": {{ "size": [2, 2, 2], "roundness_side": {e}, "roundness_top": {e} }} }}"#
            )
        };
        let (boxy, ball) = (one(&graph(0.1)), one(&graph(1.0)));
        assert!(is_closed(&boxy) && is_closed(&ball));
        assert!(volume(&boxy) > 7.0 && volume(&boxy) <= 8.0, "{}", volume(&boxy));
        assert!((volume(&ball) - 4.19).abs() < 0.2, "{}", volume(&ball));
        assert!((boxy.bounds().size() - Vec3::splat(2.0)).abs().max_element() < 1e-3);
    }

    #[test]
    fn lathe_spins_a_profile() {
        let cone = one(r#"{ "type": "lathe", "params": { "points": "0,0 1,0 0,3", "sides": 32 } }"#);
        assert!(is_closed(&cone));
        assert!((volume(&cone) - std::f32::consts::PI).abs() < 0.08, "{}", volume(&cone));
        // The base ring is doubled so the rim is a hard edge.
        assert_eq!(cone.num_points(), 1 + 32 + 32 + 1);
        let wired = cook_geometry(
            r#"{ "curve": { "type": "polygon", "params": { "points": "0.5,0 0.5,1 0.5,2", "outline": true } },
                 "out": { "type": "lathe", "inputs": { "profile": "curve" }, "params": { "sides": 8 } } }"#,
        );
        assert!((wired.bounds().size() - Vec3::new(1.0, 2.0, 1.0)).abs().max_element() < 0.08);
    }

    #[test]
    fn loft_skins_sections() {
        let geo = one(
            r#"{ "type": "loft", "params": { "sections": "-2 1 1 0.5 0.3; 0 2 1.5 0.75 0.5; 2 1 1 0.5 1", "smooth": 3 } }"#,
        );
        assert!(is_closed(&geo) && volume(&geo) > 3.0);
        let b = geo.bounds();
        assert!((b.min.x + 2.0).abs() < 1e-4 && (b.max.x - 2.0).abs() < 1e-4);
        assert!(b.min.y > -0.05 && (b.max.y - 1.5).abs() < 0.05, "{b:?}");
        assert!((b.max.z - 1.0).abs() < 0.05);
        assert!(
            crate::testing::cook_error(r#"{ "out": { "type": "loft", "params": { "sections": "0 1 1" } } }"#)
                .contains("at least 2 sections")
        );
    }
}
