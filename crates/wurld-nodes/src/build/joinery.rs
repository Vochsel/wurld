//! Joinery in plan: walls that run between two points on a drawing, with
//! openings measured along them, and what goes on and in such walls. Bands
//! of tiles, sash windows, doors, glass you can see through, lettering.
//!
//! A drawing has `s` to the right and `q` up the page, in metres; heights
//! are separate. In 3D that is x = s, z = -q, so a drawing with north up
//! lands in the world the right way round. The outward side of a [`Run`] is
//! on the right of the way it goes, so an outline drawn anticlockwise has
//! all its walls facing out.

use crate::util::kit::{Mesh, srgb, triangulate_outline};
use std::collections::HashMap;
use wurld_core::material::PatternLayer;
use wurld_core::math::{atan2, cos, sin};
use wurld_core::{Mat4, Material, NoiseSpec, Pattern, PatternSpace, TilePlane, Vec2, Vec3};

/// A drawing position at a height.
pub fn v3(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, -p.y)
}

/// A straight wall line on the drawing.
#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub a: Vec2,
    /// Unit direction it goes.
    pub t: Vec2,
    /// Unit outward direction, on the right of `t`.
    pub n: Vec2,
    pub len: f32,
}

impl Run {
    pub fn new(a: Vec2, b: Vec2) -> Self {
        let d = b - a;
        let len = d.length().max(1e-6);
        let t = d / len;
        Self {
            a,
            t,
            n: Vec2::new(t.y, -t.x),
            len,
        }
    }

    /// The drawing position `x` metres along and `out` metres outward.
    pub fn at(&self, x: f32, out: f32) -> Vec2 {
        self.a + self.t * x + self.n * out
    }

    pub fn p(&self, x: f32, out: f32, y: f32) -> Vec3 {
        v3(self.at(x, out), y)
    }

    /// The same line seen from the other side, so that `x` runs the other way.
    pub fn reversed(&self) -> Self {
        Self::new(self.at(self.len, 0.0), self.a)
    }

    /// Moved sideways: outward for a positive distance.
    pub fn shifted(&self, out: f32) -> Self {
        Self {
            a: self.at(0.0, out),
            ..*self
        }
    }

    /// The plane tiles on this wall are laid in.
    pub fn plane(&self) -> TilePlane {
        if self.t.x.abs() >= self.t.y.abs() {
            TilePlane::Xy
        } else {
            TilePlane::Zy
        }
    }

    /// Compass-style turn of the wall's outward direction about +Y, for placing things that face out.
    pub fn yaw(&self) -> f32 {
        // A thing built facing +Z (drawing -q) turned to face `n`.
        atan2(self.n.x, -self.n.y)
    }
}

/// An opening in a wall: from `a` to `b` along it, from `sill` up to `head`.
/// With a `spring` below the head, the top is an arch that starts there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    pub a: f32,
    pub b: f32,
    pub sill: f32,
    pub head: f32,
    pub spring: Option<f32>,
}

impl Hole {
    pub fn rect(a: f32, b: f32, sill: f32, head: f32) -> Self {
        Self {
            a,
            b,
            sill,
            head,
            spring: None,
        }
    }

    pub fn mid(&self) -> f32 {
        (self.a + self.b) * 0.5
    }

    pub fn width(&self) -> f32 {
        self.b - self.a
    }

    pub fn raised(&self, by: f32) -> Self {
        Self {
            sill: self.sill + by,
            head: self.head + by,
            spring: self.spring.map(|s| s + by),
            ..*self
        }
    }

    /// As measured from the other end of a wall `len` long.
    pub fn flipped(&self, len: f32) -> Self {
        Self {
            a: len - self.b,
            b: len - self.a,
            ..*self
        }
    }

    /// The outline of the top above the spring, from the right jamb over to the left.
    fn arch(&self) -> Vec<Vec2> {
        let Some(spring) = self.spring.filter(|s| *s < self.head - 0.01) else {
            return vec![Vec2::new(self.b, self.head), Vec2::new(self.a, self.head)];
        };
        let (mid, half, rise) = (self.mid(), self.width() * 0.5, self.head - spring);
        (0..=10)
            .map(|i| {
                let t = i as f32 / 10.0 * std::f32::consts::PI;
                Vec2::new(mid + half * cos(t), spring + rise * sin(t))
            })
            .collect()
    }

    /// The whole outline, anticlockwise seen from the front, starting at the sill's left end.
    pub fn outline(&self) -> Vec<Vec2> {
        let mut out = vec![Vec2::new(self.a, self.sill), Vec2::new(self.b, self.sill)];
        out.extend(self.arch());
        out.dedup_by(|a, b| a.distance(*b) < 1e-4);
        out
    }
}

/// Parses `#rrggbb` (or `#rgb`) to linear colour.
pub fn hex(text: &str) -> Option<Vec3> {
    let h = text.trim().strip_prefix('#')?;
    let n = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        6 => Some(srgb((n >> 16) as u8, (n >> 8) as u8, n as u8)),
        3 => Some(srgb(
            ((n >> 8) & 15) as u8 * 17,
            ((n >> 4) & 15) as u8 * 17,
            (n & 15) as u8 * 17,
        )),
        _ => None,
    }
}

fn layer(pattern: Pattern, color: Vec3, roughness: f32, bump: f32) -> Option<PatternLayer> {
    Some(PatternLayer {
        pattern,
        space: PatternSpace::Object,
        color,
        roughness,
        bump,
    })
}

fn speckle(scale: f32, seed: u32) -> Pattern {
    Pattern::Noise {
        noise: NoiseSpec {
            seed,
            frequency: 1.0 / scale,
            octaves: 4,
            ..Default::default()
        },
    }
}

fn tiles(plane: TilePlane, length: f32, height: f32, gap: f32, bond: f32, variation: f32) -> Pattern {
    Pattern::Tiles {
        plane,
        size: Vec2::new(length, height),
        gap,
        bond,
        variation,
        seed: 11,
    }
}

/// The finishes a spec may name after a colour, as in `#7a5a46|walltile`.
pub const FINISHES: [&str; 30] = [
    "paint",
    "render",
    "wood",
    "boards",
    "steel",
    "brass",
    "walltile",
    "glaze",
    "brick",
    "oldbrick",
    "concrete",
    "rooftile",
    "iron",
    "lino",
    "carpet",
    "leather",
    "velvet",
    "cloth",
    "tile",
    "encaustic",
    "marble",
    "herring",
    "persian",
    "glass",
    "mirror",
    "glow",
    "asphalt",
    "weatherboard",
    "lace",
    "chalk",
];

/// A finish written as `#rrggbb|kind`: the material for it on a surface laid in `plane`.
/// `glow` scales what `glow` finishes emit.
pub fn finish(spec: &str, plane: TilePlane, glow: f32) -> Result<Material, String> {
    let (colour, kind) = spec.split_once('|').unwrap_or((spec, "paint"));
    let c = hex(colour).ok_or_else(|| format!("`{spec}` does not start with a colour like #7a8d59"))?;
    let floor = match plane {
        TilePlane::Xy | TilePlane::Xz => TilePlane::Xz,
        _ => TilePlane::Zx,
    };
    let base = Material {
        base_color: c,
        roughness: 0.8,
        ..Default::default()
    };
    Ok(match kind {
        // Painted render: flat, with the patchiness of old paint.
        "paint" => Material {
            roughness: 0.82,
            pattern: layer(speckle(0.9, 5), c * 0.84, 0.9, 0.0),
            ..base
        },
        // Painted render out of doors: rain has streaked it and dirt has settled in the float marks.
        "render" => Material {
            roughness: 0.78,
            pattern: layer(
                Pattern::Grain {
                    scale: 0.34,
                    stretch: 7.0,
                    seed: 5,
                },
                c * 0.6 + Vec3::new(0.012, 0.011, 0.009),
                0.96,
                0.0025,
            ),
            ..base
        },
        "wood" => Material {
            roughness: 0.5,
            pattern: layer(
                Pattern::Grain {
                    scale: 0.03,
                    stretch: 14.0,
                    seed: 3,
                },
                c * 0.55,
                0.62,
                0.0,
            ),
            ..base
        },
        "boards" => Material {
            roughness: 0.55,
            pattern: layer(tiles(floor, 2.7, 0.13, 0.004, 0.37, 0.45), c * 0.42, 0.7, -0.002),
            ..base
        },
        "steel" => Material {
            roughness: 0.32,
            metallic: 1.0,
            ..base
        },
        "brass" => Material {
            roughness: 0.28,
            metallic: 1.0,
            ..base
        },
        "walltile" => Material {
            roughness: 0.1,
            pattern: layer(tiles(plane, 0.152, 0.152, 0.004, 0.0, 0.3), c * 0.4, 0.5, -0.0012),
            ..base
        },
        "glaze" => Material { roughness: 0.1, ..base },
        "brick" | "oldbrick" => Material {
            roughness: 0.9,
            pattern: layer(
                tiles(plane, 0.23, 0.086, 0.011, 0.5, if kind == "brick" { 0.3 } else { 0.55 }),
                if kind == "brick" {
                    Vec3::new(0.5, 0.48, 0.44)
                } else {
                    Vec3::new(0.62, 0.57, 0.5)
                },
                0.95,
                -0.004,
            ),
            ..base
        },
        "concrete" => Material {
            roughness: 0.9,
            pattern: layer(speckle(0.35, 8), c * 0.72, 0.95, 0.0015),
            ..base
        },
        "asphalt" => Material {
            roughness: 0.88,
            pattern: layer(speckle(0.04, 2), c * 1.9 + 0.015, 0.7, 0.002),
            ..base
        },
        "rooftile" => Material {
            roughness: 0.7,
            pattern: layer(tiles(floor, 0.25, 0.33, 0.03, 0.5, 0.5), c * 0.5, 0.85, -0.012),
            ..base
        },
        "iron" => Material {
            roughness: 0.45,
            metallic: 0.6,
            pattern: layer(
                Pattern::Stripes {
                    direction: if floor == TilePlane::Xz { Vec3::X } else { Vec3::Z },
                    width: 0.076,
                    duty: 0.5,
                },
                c * 0.7,
                0.5,
                0.016,
            ),
            ..base
        },
        "weatherboard" => Material {
            roughness: 0.6,
            pattern: layer(tiles(plane, 4.2, 0.17, 0.012, 0.37, 0.12), c * 0.35, 0.8, -0.01),
            ..base
        },
        "lino" => Material {
            roughness: 0.35,
            ..base
        },
        "carpet" | "velvet" | "cloth" => Material {
            roughness: 0.97,
            pattern: layer(speckle(0.012, 4), c * 0.7, 1.0, 0.0),
            ..base
        },
        "leather" => Material {
            roughness: 0.45,
            pattern: layer(speckle(0.05, 6), c * 0.7, 0.6, 0.0),
            ..base
        },
        "tile" => Material {
            roughness: 0.25,
            pattern: layer(tiles(floor, 0.3, 0.3, 0.005, 0.0, 0.2), c * 0.5, 0.7, -0.001),
            ..base
        },
        "encaustic" => Material {
            roughness: 0.4,
            pattern: layer(
                Pattern::Checker { size: 0.1 },
                c * 0.32 + Vec3::new(0.0, 0.01, 0.03),
                0.4,
                0.0,
            ),
            ..base
        },
        "herring" => Material {
            roughness: 0.85,
            pattern: layer(tiles(floor, 0.23, 0.115, 0.008, 0.5, 0.5), c * 0.55, 0.9, -0.003),
            ..base
        },
        "marble" => Material {
            roughness: 0.12,
            pattern: layer(
                Pattern::Noise {
                    noise: NoiseSpec {
                        seed: 9,
                        frequency: 3.0,
                        octaves: 5,
                        ridged: true,
                        ..Default::default()
                    },
                },
                c * 0.55,
                0.15,
                0.0,
            ),
            ..base
        },
        // A patterned rug: a border of small squares in a second colour.
        "persian" => Material {
            roughness: 0.95,
            pattern: layer(
                tiles(floor, 0.17, 0.17, 0.05, 0.5, 0.9),
                Vec3::new(0.42, 0.12, 0.08),
                0.97,
                0.0,
            ),
            ..base
        },
        "chalk" => Material {
            roughness: 0.95,
            ..base
        },
        "lace" => Material {
            roughness: 0.5,
            alpha: 0.45,
            double_sided: true,
            ..base
        },
        "glass" => Material {
            base_color: c.lerp(Vec3::ONE, 0.6),
            roughness: 0.0,
            transmission: 1.0,
            ior: 1.5,
            ..Default::default()
        },
        "mirror" => Material {
            roughness: 0.06,
            metallic: 1.0,
            ..base
        },
        "glow" => Material {
            emission: c * glow,
            roughness: 0.6,
            ..base
        },
        other => {
            return Err(format!(
                "`{spec}` names the finish `{other}`; the finishes are {}",
                FINISHES.join(", ")
            ));
        }
    })
}

/// A mesh being built from finishes written as text.
pub struct Kit {
    pub mesh: Mesh,
    pub prefix: String,
    /// Scales what `glow` finishes emit: 0 by day, 1 at night.
    pub glow: f32,
    names: HashMap<(String, u8), String>,
    /// The first finish that could not be read, to report when the build ends.
    pub error: Option<String>,
}

impl Kit {
    pub fn new(prefix: &str, glow: f32) -> Self {
        Self {
            mesh: Mesh::new(),
            prefix: prefix.to_owned(),
            glow,
            names: HashMap::new(),
            error: None,
        }
    }

    /// Makes a finish the current material, for a surface laid in `plane`.
    pub fn ink(&mut self, spec: &str, plane: TilePlane) -> &mut Self {
        let key = (spec.to_owned(), plane as u8);
        if let Some(name) = self.names.get(&key) {
            self.mesh.material(name);
            return self;
        }
        match finish(spec, plane, self.glow) {
            Ok(material) => {
                let part = spec.split_once('|').map_or("paint", |(_, kind)| kind);
                let name = self.mesh.define(&self.prefix, part, material);
                self.names.insert(key, name);
            }
            Err(e) => {
                self.error.get_or_insert(e);
            }
        }
        self
    }

    /// A box on a wall: `w` wide about `x`, from `y` up by `h`, standing from `out0` to `out1` off the wall line.
    #[allow(clippy::too_many_arguments)]
    pub fn piece(&mut self, run: &Run, x: f32, y: f32, w: f32, h: f32, out0: f32, out1: f32, spec: &str) {
        self.ink(spec, run.plane());
        let (lo, hi) = (out0.min(out1), out0.max(out1));
        let centre = run.p(x, (lo + hi) * 0.5, y + h * 0.5);
        let m = Mat4::from_cols(
            (v3(run.t, 0.0) * w).extend(0.0),
            (Vec3::Y * h).extend(0.0),
            (v3(run.n, 0.0) * (hi - lo)).extend(0.0),
            centre.extend(1.0),
        );
        self.mesh.cuboid_m(&m);
    }

    /// An upright box on the drawing between two corners, from `y0` to `y1`.
    pub fn block(&mut self, lo: Vec2, hi: Vec2, y0: f32, y1: f32, spec: &str) {
        // Each side is laid in its own plane, so that bricks and tiles keep their shape round a pier.
        let (lo, hi) = (lo.min(hi), lo.max(hi));
        let (y0, y1) = (y0.min(y1), y0.max(y1));
        let ring = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)];
        self.ink(spec, TilePlane::Xz);
        let p = ring.map(|c| v3(c, y1));
        self.mesh.quad_p(p[0], p[1], p[2], p[3]);
        let p = ring.map(|c| v3(c, y0));
        self.mesh.quad_p(p[3], p[2], p[1], p[0]);
        for i in 0..4 {
            let (a, b) = (ring[(i + 1) % 4], ring[i]);
            self.ink(spec, Run::new(a, b).plane());
            self.mesh.quad_p(v3(a, y0), v3(b, y0), v3(b, y1), v3(a, y1));
        }
    }

    /// A flat ellipse on a wall face: centred `x` along and `y` up, standing `out` off the line, turned by `turn` radians.
    #[allow(clippy::too_many_arguments)]
    pub fn blob(&mut self, run: &Run, x: f32, y: f32, rx: f32, ry: f32, turn: f32, out: f32, spec: &str) {
        self.ink(spec, run.plane());
        let (s, c) = (sin(turn), cos(turn));
        let ring: Vec<Vec3> = (0..14)
            .map(|i| {
                let a = i as f32 / 14.0 * std::f32::consts::TAU;
                let (u, v) = (cos(a) * rx, sin(a) * ry);
                run.p(x + u * c - v * s, out, y + u * s + v * c)
            })
            .collect();
        self.mesh.poly_p(&ring);
    }

    /// A flat shape on the floor at height `y`: a ring of `lobes` scallops between radii `r0` and `r1` about `centre`,
    /// over the angles `from..to` in radians. With no lobes it is a plain disc or sector.
    #[allow(clippy::too_many_arguments)]
    pub fn rosette(&mut self, centre: Vec2, y: f32, r0: f32, r1: f32, lobes: usize, from: f32, to: f32, spec: &str) {
        self.ink(spec, TilePlane::Xz);
        let steps = if lobes == 0 { 24 } else { lobes * 6 };
        let whole = (to - from) >= std::f32::consts::TAU - 1e-3;
        let at = |i: usize| {
            let u = i as f32 / steps as f32;
            let a = from + (to - from) * u;
            let r = if lobes == 0 {
                r1
            } else {
                r0 + (r1 - r0) * (sin(u * lobes as f32 * std::f32::consts::PI)).abs()
            };
            v3(centre + Vec2::new(cos(a), sin(a)) * r, y)
        };
        let c = v3(centre, y);
        for i in 0..steps {
            let (a, b) = (at(i), at(if whole { (i + 1) % steps } else { i + 1 }));
            // Facing up whichever way the drawing's axes turn.
            if (a - c).cross(b - c).y > 0.0 {
                self.mesh.tri_p(c, a, b);
            } else {
                self.mesh.tri_p(c, b, a);
            }
        }
    }

    /// A round bar between two points.
    pub fn pole(&mut self, a: Vec3, b: Vec3, radius: f32, spec: &str) {
        self.ink(spec, TilePlane::Xy);
        self.mesh.cylinder(a, b, radius, radius, 8, true);
    }

    /// A flat polygon on the drawing at a height, facing up, or down when `under`.
    pub fn level(&mut self, outline: &[Vec2], y: f32, under: bool, spec: &str) {
        self.ink(spec, TilePlane::Xz);
        for tri in triangulate_outline(outline) {
            let mut p = tri.map(|i| v3(outline[i], y));
            let up = (p[1] - p[0]).cross(p[2] - p[0]).y > 0.0;
            if up == under {
                p.swap(1, 2);
            }
            self.mesh.tri_p(p[0], p[1], p[2]);
        }
    }

    /// A solid with any outline: its top and its sides.
    pub fn mass(&mut self, outline: &[Vec2], y0: f32, y1: f32, spec: &str) {
        self.level(outline, y1, false, spec);
        let area: f32 = (0..outline.len())
            .map(|i| outline[i].perp_dot(outline[(i + 1) % outline.len()]))
            .sum();
        for i in 0..outline.len() {
            let (mut a, mut b) = (outline[i], outline[(i + 1) % outline.len()]);
            if area < 0.0 {
                std::mem::swap(&mut a, &mut b);
            }
            let run = Run::new(a, b);
            self.ink(spec, run.plane());
            self.mesh.quad_p(v3(a, y0), v3(b, y0), v3(b, y1), v3(a, y1));
        }
    }

    /// The face of a wall at `out`, between `x0..x1` and `y0..y1`, with holes
    /// cut. It faces outward, or inward when `inside`.
    #[allow(clippy::too_many_arguments)]
    pub fn sheet(&mut self, run: &Run, out: f32, x: (f32, f32), y: (f32, f32), holes: &[Hole], inside: bool) {
        let holes: Vec<Hole> = holes
            .iter()
            .filter(|h| h.b > x.0 + 1e-3 && h.a < x.1 - 1e-3 && h.head > y.0 + 1e-3 && h.sill < y.1 - 1e-3)
            .map(|h| Hole {
                a: h.a.max(x.0),
                b: h.b.min(x.1),
                sill: h.sill.max(y.0),
                head: h.head.min(y.1),
                spring: h.spring,
            })
            .collect();
        let mut xs = vec![x.0, x.1];
        let mut ys = vec![y.0, y.1];
        for h in &holes {
            xs.extend([h.a, h.b]);
            ys.extend([h.sill, h.head]);
        }
        for v in [&mut xs, &mut ys] {
            v.sort_by(f32::total_cmp);
            v.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        }
        let quad = |mesh: &mut Mesh, p: [Vec2; 4]| {
            let p = p.map(|c| run.p(c.x, out, c.y));
            if inside {
                mesh.quad_p(p[1], p[0], p[3], p[2]);
            } else {
                mesh.quad_p(p[0], p[1], p[2], p[3]);
            }
        };
        for row in ys.windows(2) {
            // Merge the cells of a row that are not in a hole into as few quads as possible.
            let mut start: Option<f32> = None;
            for (i, col) in xs.windows(2).enumerate() {
                let (cx, cy) = ((col[0] + col[1]) * 0.5, (row[0] + row[1]) * 0.5);
                let open = holes.iter().any(|h| cx > h.a && cx < h.b && cy > h.sill && cy < h.head);
                if !open && start.is_none() {
                    start = Some(col[0]);
                }
                if let Some(s) = start.filter(|_| open || i + 2 == xs.len()) {
                    let end = if open { col[0] } else { col[1] };
                    quad(
                        &mut self.mesh,
                        [
                            Vec2::new(s, row[0]),
                            Vec2::new(end, row[0]),
                            Vec2::new(end, row[1]),
                            Vec2::new(s, row[1]),
                        ],
                    );
                    start = None;
                }
            }
        }
        // The spandrels beside an arch.
        for h in holes.iter().filter(|h| h.spring.is_some_and(|s| s < h.head - 0.01)) {
            let arch = h.arch();
            for (corner, part) in [
                (Vec2::new(h.b, h.head), &arch[..=arch.len() / 2]),
                (Vec2::new(h.a, h.head), &arch[arch.len() / 2..]),
            ] {
                for pair in part.windows(2) {
                    let p = [corner, pair[1], pair[0]].map(|c| run.p(c.x, out, c.y));
                    if inside {
                        self.mesh.tri_p(p[0], p[2], p[1]);
                    } else {
                        self.mesh.tri_p(p[0], p[1], p[2]);
                    }
                }
            }
        }
    }

    /// The sides of an opening through a wall, from `out0` back to `out1`.
    pub fn reveal(&mut self, run: &Run, hole: &Hole, out0: f32, out1: f32) {
        let ring = hole.outline();
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            // Seen from inside the opening.
            self.mesh.quad_p(
                run.p(a.x, out0, a.y),
                run.p(a.x, out1, a.y),
                run.p(b.x, out1, b.y),
                run.p(b.x, out0, b.y),
            );
        }
    }

    /// A wall with thickness: an outer face on the line, an inner face `t`
    /// behind it, the sides of its openings and a top.
    #[allow(clippy::too_many_arguments)]
    pub fn wall(&mut self, run: &Run, x: (f32, f32), y: (f32, f32), t: f32, holes: &[Hole], outer: &str, inner: &str) {
        self.ink(outer, run.plane());
        self.sheet(run, 0.0, x, y, holes, false);
        for h in holes.iter().filter(|h| h.b > x.0 && h.a < x.1) {
            self.reveal(run, h, 0.0, -t);
        }
        self.mesh.quad_p(
            run.p(x.0, 0.0, y.1),
            run.p(x.1, 0.0, y.1),
            run.p(x.1, -t, y.1),
            run.p(x.0, -t, y.1),
        );
        self.mesh.quad_p(
            run.p(x.0, -t, y.0),
            run.p(x.0, 0.0, y.0),
            run.p(x.0, 0.0, y.1),
            run.p(x.0, -t, y.1),
        );
        self.mesh.quad_p(
            run.p(x.1, 0.0, y.0),
            run.p(x.1, -t, y.0),
            run.p(x.1, -t, y.1),
            run.p(x.1, 0.0, y.1),
        );
        self.ink(inner, run.plane());
        self.sheet(run, -t, x, y, holes, true);
    }

    /// A course standing `out` proud of a wall between two heights: its face,
    /// its top and bottom, and its returns into the openings.
    #[allow(clippy::too_many_arguments)]
    pub fn band(&mut self, run: &Run, x: (f32, f32), y: (f32, f32), out: f32, holes: &[Hole], spec: &str) {
        self.ink(spec, run.plane());
        self.sheet(run, out, x, y, holes, false);
        let mut spans = vec![x];
        // Top and bottom lips, and the cheeks at each end and beside each opening.
        for h in holes.iter().filter(|h| h.head > y.0 && h.sill < y.1) {
            spans = spans
                .into_iter()
                .flat_map(|(a, b)| [(a, b.min(h.a)), (a.max(h.b), b)])
                .filter(|(a, b)| b - a > 1e-3)
                .collect();
        }
        for (a, b) in spans {
            self.mesh.quad_p(
                run.p(a, out, y.1),
                run.p(b, out, y.1),
                run.p(b, 0.0, y.1),
                run.p(a, 0.0, y.1),
            );
            self.mesh.quad_p(
                run.p(a, 0.0, y.0),
                run.p(b, 0.0, y.0),
                run.p(b, out, y.0),
                run.p(a, out, y.0),
            );
            self.mesh.quad_p(
                run.p(a, 0.0, y.0),
                run.p(a, out, y.0),
                run.p(a, out, y.1),
                run.p(a, 0.0, y.1),
            );
            self.mesh.quad_p(
                run.p(b, out, y.0),
                run.p(b, 0.0, y.0),
                run.p(b, 0.0, y.1),
                run.p(b, out, y.1),
            );
        }
    }

    /// A pane you can see through: a slab of glass `set` behind the wall line.
    pub fn pane(&mut self, run: &Run, hole: &Hole, set: f32, spec: &str) {
        self.ink(spec, run.plane());
        let ring = hole.outline();
        let centre = ring.iter().copied().sum::<Vec2>() / ring.len() as f32;
        for (out, flip) in [(-set, false), (-set - 0.006, true)] {
            for i in 0..ring.len() {
                let p = [centre, ring[i], ring[(i + 1) % ring.len()]].map(|c| run.p(c.x, out, c.y));
                if flip {
                    self.mesh.tri_p(p[0], p[2], p[1]);
                } else {
                    self.mesh.tri_p(p[0], p[1], p[2]);
                }
            }
        }
    }

    /// A timber sash window in an opening: frame, a meeting rail, glazing
    /// bars `cols` by `rows` in each sash, a sill, and glass.
    #[allow(clippy::too_many_arguments)]
    pub fn sash(
        &mut self,
        run: &Run,
        hole: &Hole,
        cols: usize,
        rows: usize,
        set: f32,
        frame: &str,
        glass: &str,
        sill: Option<&str>,
    ) {
        let (w, h, mid) = (hole.width(), hole.head - hole.sill, hole.mid());
        let (f, d0, d1) = (0.055, -set + 0.03, -set - 0.05);
        let top = hole.spring.unwrap_or(hole.head);
        for x in [hole.a + f * 0.5, hole.b - f * 0.5] {
            self.piece(run, x, hole.sill, f, top - hole.sill, d0, d1, frame);
        }
        self.piece(run, mid, hole.sill, w, f, d0, d1, frame);
        if hole.spring.is_none() {
            self.piece(run, mid, hole.head - f, w, f, d0, d1, frame);
        } else {
            // A curved head, in short straight lengths.
            let arch = hole.arch();
            self.ink(frame, run.plane());
            for pair in arch.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let inner = |p: Vec2| p + (Vec2::new(mid, top) - p).normalize_or_zero() * f;
                self.mesh.quad_p(
                    run.p(a.x, d0, a.y),
                    run.p(b.x, d0, b.y),
                    run.p(inner(b).x, d0, inner(b).y),
                    run.p(inner(a).x, d0, inner(a).y),
                );
            }
        }
        // The meeting rail, and the bars of each sash.
        let rail = hole.sill + h * 0.5;
        self.piece(run, mid, rail - 0.025, w - f, 0.05, d0, d1 + 0.02, frame);
        let bar = 0.022;
        for c in 1..cols.max(1) {
            let x = hole.a + w * c as f32 / cols as f32;
            self.piece(
                run,
                x,
                hole.sill + f,
                bar,
                hole.head - hole.sill - f * 1.5,
                d0 - 0.01,
                d1 + 0.03,
                frame,
            );
        }
        for half in 0..2 {
            let (y0, y1) = if half == 0 {
                (hole.sill + f, rail)
            } else {
                (rail, hole.head - f)
            };
            for r in 1..rows.max(1) {
                let y = y0 + (y1 - y0) * r as f32 / rows as f32;
                self.piece(run, mid, y - bar * 0.5, w - f, bar, d0 - 0.01, d1 + 0.03, frame);
            }
        }
        self.pane(run, hole, set, glass);
        if let Some(sill) = sill {
            self.piece(run, mid, hole.sill - 0.07, w + 0.12, 0.07, 0.05, -set, sill);
        }
    }

    /// A fixed light with mullions, and a transom at a height if one is given.
    #[allow(clippy::too_many_arguments)]
    pub fn fixed(
        &mut self,
        run: &Run,
        hole: &Hole,
        cols: usize,
        transom: Option<f32>,
        set: f32,
        frame: &str,
        glass: &str,
    ) {
        let (w, mid, f) = (hole.width(), hole.mid(), 0.05);
        let (d0, d1) = (-set + 0.03, -set - 0.04);
        for x in [hole.a + f * 0.5, hole.b - f * 0.5] {
            self.piece(run, x, hole.sill, f, hole.head - hole.sill, d0, d1, frame);
        }
        for y in [hole.sill, hole.head - f] {
            self.piece(run, mid, y, w, f, d0, d1, frame);
        }
        for c in 1..cols.max(1) {
            self.piece(
                run,
                hole.a + w * c as f32 / cols as f32,
                hole.sill,
                0.04,
                hole.head - hole.sill,
                d0,
                d1,
                frame,
            );
        }
        if let Some(y) = transom {
            self.piece(run, mid, y - 0.02, w, 0.04, d0, d1, frame);
        }
        self.pane(run, hole, set, glass);
    }

    /// Door leaves in an opening: panelled below, glazed above `glazed`
    /// (a height above the sill) when given, with a fanlight over a `head` lower than the opening's.
    #[allow(clippy::too_many_arguments)]
    pub fn doors(
        &mut self,
        run: &Run,
        hole: &Hole,
        leaves: usize,
        set: f32,
        head: Option<f32>,
        glazed: Option<f32>,
        col: &str,
        glass: &str,
    ) {
        let leaves = leaves.max(1);
        let (w, top) = (hole.width(), head.map_or(hole.head, |h| hole.sill + h).min(hole.head));
        let lw = w / leaves as f32;
        for i in 0..leaves {
            let x0 = hole.a + lw * i as f32;
            let leaf = Hole::rect(x0 + 0.008, x0 + lw - 0.008, hole.sill + 0.01, top);
            let (stile, rail) = (0.11, 0.13);
            let (d0, d1) = (-set, -set - 0.045);
            // Stiles and rails round two panels.
            for x in [leaf.a + stile * 0.5, leaf.b - stile * 0.5] {
                self.piece(run, x, leaf.sill, stile, leaf.head - leaf.sill, d0, d1, col);
            }
            let split = glazed.map_or(leaf.sill + (leaf.head - leaf.sill) * 0.45, |g| hole.sill + g);
            for y in [leaf.sill, split - rail * 0.5, leaf.head - rail] {
                self.piece(
                    run,
                    leaf.mid(),
                    y,
                    leaf.width() - stile * 2.0,
                    rail + if y == leaf.sill { 0.09 } else { 0.0 },
                    d0,
                    d1,
                    col,
                );
            }
            let lower = Hole::rect(
                leaf.a + stile,
                leaf.b - stile,
                leaf.sill + rail + 0.09,
                split - rail * 0.5,
            );
            self.piece(
                run,
                lower.mid(),
                lower.sill,
                lower.width(),
                lower.head - lower.sill,
                d0 - 0.014,
                d1 + 0.01,
                col,
            );
            let upper = Hole::rect(leaf.a + stile, leaf.b - stile, split + rail * 0.5, leaf.head - rail);
            if glazed.is_some() {
                self.pane(run, &upper, set + 0.02, glass);
            } else {
                self.piece(
                    run,
                    upper.mid(),
                    upper.sill,
                    upper.width(),
                    upper.head - upper.sill,
                    d0 - 0.014,
                    d1 + 0.01,
                    col,
                );
            }
            // A pull.
            let hx = if i * 2 < leaves {
                leaf.b - stile * 0.5
            } else {
                leaf.a + stile * 0.5
            };
            self.piece(run, hx, hole.sill + 0.95, 0.025, 0.28, d0 + 0.05, d0, "#b9bcbd|steel");
        }
        if top < hole.head - 0.08 {
            self.piece(run, hole.mid(), top, w, 0.06, -set + 0.02, -set - 0.05, col);
            self.pane(
                run,
                &Hole::rect(hole.a, hole.b, top + 0.06, hole.head),
                set + 0.02,
                glass,
            );
        }
    }

    /// Upright iron bars across an opening.
    pub fn bars(&mut self, run: &Run, hole: &Hole, out: f32, spec: &str) {
        let n = (hole.width() / 0.115).round().max(2.0) as usize;
        for i in 1..n {
            let x = hole.a + hole.width() * i as f32 / n as f32;
            // Under an arch each bar stops at the curve.
            let top = match hole.spring {
                Some(s) => {
                    let u = ((x - hole.mid()) / (hole.width() * 0.5)).clamp(-1.0, 1.0);
                    s + (hole.head - s) * (1.0 - u * u).sqrt()
                }
                None => hole.head,
            };
            self.pole(run.p(x, out, hole.sill), run.p(x, out, top), 0.008, spec);
        }
        for y in [hole.sill + 0.12, hole.spring.unwrap_or(hole.head) - 0.1] {
            self.piece(run, hole.mid(), y, hole.width(), 0.03, out - 0.006, out + 0.006, spec);
        }
    }

    /// Dark timber down both sides of an opening and over it.
    pub fn cased(&mut self, run: &Run, hole: &Hole, wide: f32, out: f32, back: f32, spec: &str) {
        for x in [hole.a - wide * 0.5 + 0.01, hole.b + wide * 0.5 - 0.01] {
            self.piece(run, x, hole.sill, wide, hole.head - hole.sill, out, -back, spec);
        }
        self.piece(
            run,
            hole.mid(),
            hole.head - 0.01,
            hole.width() + wide * 2.0 - 0.02,
            wide,
            out,
            -back,
            spec,
        );
    }

    /// Lettering on a wall, centred on `x`, its capitals `height` tall with
    /// their feet at `y`, standing `out` off the wall line. Returns the
    /// width it took. The letters are little flat plates, one per run of
    /// ink in each row of a drawing of the text.
    #[allow(clippy::too_many_arguments)]
    pub fn letters(
        &mut self,
        run: &Run,
        text: &str,
        x: f32,
        y: f32,
        height: f32,
        max_width: f32,
        out: f32,
        bold: f32,
        spec: &str,
    ) -> f32 {
        let font = wurld_render::text::Font::builtin();
        // Rows of ink per capital height. Liberation Sans capitals are 0.73 of the em.
        let cap_px = 30.0f32;
        let size = cap_px / 0.729;
        let pad = 4usize;
        let text_w = font.width(text, size);
        let (w, h) = (text_w.ceil() as usize + pad * 2, (size * 1.3) as usize + pad * 2);
        let baseline = pad as f32 + size;
        let mut mask = vec![0.0f32; w * h];
        font.rasterise(&mut mask, w, h, text, pad as f32, baseline, size);
        // Bolder: every row and column of ink grows by `bold` pixels.
        let grow = (bold * cap_px * 0.06).round() as i32;
        let ink = |i: i32, j: i32| -> bool {
            (-grow..=grow).any(|dj| {
                (-grow..=grow).any(|di| {
                    let (a, b) = (i + di, j + dj);
                    a >= 0 && b >= 0 && (a as usize) < w && (b as usize) < h && mask[b as usize * w + a as usize] > 0.5
                })
            })
        };
        let mut metre = height / cap_px;
        let mut squeeze = 1.0;
        let natural = text_w * metre;
        if max_width > 0.0 && natural > max_width {
            squeeze = max_width / natural;
            if squeeze < 0.8 {
                metre *= squeeze / 0.8;
                squeeze = 0.8;
            }
        }
        let width = text_w * metre * squeeze;
        self.ink(spec, run.plane());
        // Runs of ink in a row join the same run in the rows above into one plate.
        let mut open: Vec<(i32, i32, i32)> = Vec::new();
        for j in 0..=h as i32 {
            let mut runs = Vec::new();
            if j < h as i32 {
                let mut i = 0;
                while i < w as i32 {
                    if ink(i, j) {
                        let start = i;
                        while i < w as i32 && ink(i, j) {
                            i += 1;
                        }
                        runs.push((start, i));
                    } else {
                        i += 1;
                    }
                }
            }
            let mut next = Vec::new();
            for &(a, b, from) in &open {
                if runs.contains(&(a, b)) {
                    next.push((a, b, from));
                } else {
                    let px = |i: i32| x - width * 0.5 + (i as f32 - pad as f32) * metre * squeeze;
                    let py = |j: i32| y + (baseline - j as f32) * metre;
                    self.mesh.quad_p(
                        run.p(px(a), out, py(j)),
                        run.p(px(b), out, py(j)),
                        run.p(px(b), out, py(from)),
                        run.p(px(a), out, py(from)),
                    );
                }
            }
            for &(a, b) in &runs {
                if !next.iter().any(|&(c, d, _)| (c, d) == (a, b)) {
                    next.push((a, b, j));
                }
            }
            open = next;
        }
        width
    }
}

/// The strip between two offsets of a bent line, its corners mitred.
/// Positive offsets are to the right of the way the line goes.
pub fn ribbon(line: &[Vec2], a: f32, b: f32) -> Vec<Vec2> {
    let normals: Vec<Vec2> = line.windows(2).map(|w| Run::new(w[0], w[1]).n).collect();
    let side = |o: f32| -> Vec<Vec2> {
        line.iter()
            .enumerate()
            .map(|(i, &p)| {
                let m = normals[i.saturating_sub(1).min(normals.len() - 1)];
                let n = normals[i.min(normals.len() - 1)];
                let d = (1.0 + m.dot(n)).max(0.2);
                p + (m + n) / d * o
            })
            .collect()
    };
    let mut out = side(b);
    out.extend(side(a).into_iter().rev());
    out
}

/// A closed outline moved inward by `d` (outward for a negative `d`), its corners mitred.
pub fn inset(outline: &[Vec2], d: f32) -> Vec<Vec2> {
    let n = outline.len();
    let area: f32 = (0..n).map(|i| outline[i].perp_dot(outline[(i + 1) % n])).sum();
    let sign = if area >= 0.0 { 1.0 } else { -1.0 };
    (0..n)
        .map(|i| {
            let (prev, here, next) = (outline[(i + n - 1) % n], outline[i], outline[(i + 1) % n]);
            let (m, k) = (Run::new(prev, here).n, Run::new(here, next).n);
            let scale = (1.0 + m.dot(k)).max(0.25);
            here - (m + k) / scale * d * sign
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_lays_each_face_in_its_own_plane() {
        // A brick pier: its sides along X and along Z must not share one tile plane, or bricks stretch into stripes.
        let mut kit = Kit::new("t", 0.0);
        kit.block(Vec2::new(0.0, 0.0), Vec2::new(0.3, 1.5), 0.0, 3.0, "#96694a|oldbrick");
        assert!(kit.error.is_none());
        let geo = kit.mesh.into_geometry();
        geo.validate().unwrap();
        assert_eq!(geo.num_prims(), 6);
        let planes: std::collections::BTreeSet<String> = geo
            .materials
            .iter()
            .filter_map(|m| m.1.pattern.as_ref())
            .filter_map(|l| match l.pattern {
                Pattern::Tiles { plane, .. } => Some(format!("{plane:?}")),
                _ => None,
            })
            .collect();
        assert_eq!(planes.len(), 3, "{planes:?}");
        let b = geo.bounds();
        assert!((b.max - b.min - Vec3::new(0.3, 3.0, 1.5)).length() < 1e-4, "{b:?}");
    }

    #[test]
    fn render_is_streaked_and_a_finish_must_be_known() {
        let m = finish("#5a6847|render", TilePlane::Xy, 0.0).unwrap();
        let layer = m.pattern.unwrap();
        assert!(matches!(layer.pattern, Pattern::Grain { .. }) && layer.bump > 0.0 && layer.color.y < m.base_color.y);
        assert!(finish("#5a6847|stucco", TilePlane::Xy, 0.0).is_err());
    }

    #[test]
    fn a_run_faces_right_of_its_way() {
        let run = Run::new(Vec2::ZERO, Vec2::new(4.0, 0.0));
        assert_eq!(run.at(1.0, 0.5), Vec2::new(1.0, -0.5));
        // North is up the page, so outward (south) is +Z.
        assert_eq!(run.p(1.0, 0.5, 2.0), Vec3::new(1.0, 2.0, 0.5));
        assert!(run.yaw().abs() < 1e-6);
    }

    #[test]
    fn a_wall_with_a_window_is_closed_round_the_hole() {
        let mut kit = Kit::new("t", 1.0);
        let run = Run::new(Vec2::ZERO, Vec2::new(4.0, 0.0));
        let hole = Hole::rect(1.0, 2.0, 1.0, 2.0);
        kit.wall(&run, (0.0, 4.0), (0.0, 3.0), 0.2, &[hole], "#808080|brick", "#ffffff");
        kit.sash(&run, &hole, 2, 2, 0.1, "#222222|wood", "#a0c0c0|glass", Some("#808080"));
        assert!(kit.error.is_none());
        let geo = kit.mesh.into_geometry();
        geo.validate().unwrap();
        let bounds = geo.bounds();
        assert!(bounds.min.z >= -0.21 && bounds.max.z <= 0.06, "{bounds:?}");
        // Nothing of the wall's faces crosses the middle of the hole.
        let glass: Vec<&str> = geo
            .materials
            .keys()
            .map(String::as_str)
            .filter(|n| n.contains("glass"))
            .collect();
        assert_eq!(glass.len(), 1);
        assert!(geo.materials[glass[0]].transmission == 1.0);
    }

    #[test]
    fn an_arch_keeps_the_wall_above_it() {
        let mut kit = Kit::new("t", 1.0);
        let run = Run::new(Vec2::ZERO, Vec2::new(2.0, 0.0));
        let hole = Hole {
            spring: Some(1.5),
            ..Hole::rect(0.5, 1.5, 0.0, 2.0)
        };
        kit.ink("#808080", TilePlane::Xy)
            .sheet(&run, 0.0, (0.0, 2.0), (0.0, 3.0), &[hole], false);
        let geo = kit.mesh.into_geometry();
        let p = geo.positions();
        let area: f32 = (0..geo.num_prims())
            .map(|i| {
                let v = geo.prim_points(i);
                (1..v.len() - 1)
                    .map(|k| {
                        (p[v[k] as usize] - p[v[0] as usize])
                            .cross(p[v[k + 1] as usize] - p[v[0] as usize])
                            .length()
                            * 0.5
                    })
                    .sum::<f32>()
            })
            .sum();
        // The wall less a rectangle and half an ellipse.
        let want = 6.0 - 1.5 - std::f32::consts::PI * 0.5 * 0.5 * 0.5;
        assert!((area - want).abs() < 0.02, "{area} against {want}");
    }

    #[test]
    fn lettering_is_as_wide_as_asked() {
        let mut kit = Kit::new("t", 1.0);
        let run = Run::new(Vec2::ZERO, Vec2::new(8.0, 0.0));
        let width = kit.letters(&run, "THE WAZZA", 4.0, 1.0, 0.4, 0.0, 0.02, 1.0, "#ffffff");
        let geo = kit.mesh.into_geometry();
        let b = geo.bounds();
        assert!(width > 1.5 && width < 3.5, "{width}");
        assert!((b.max.y - b.min.y - 0.4).abs() < 0.06, "{b:?}");
        assert!(b.min.x > 4.0 - width * 0.5 - 0.1 && b.max.x < 4.0 + width * 0.5 + 0.1);
        assert!(geo.num_prims() > 50 && geo.num_prims() < 3000, "{}", geo.num_prims());
    }

    #[test]
    fn every_finish_is_read() {
        for kind in FINISHES {
            finish(&format!("#7a8d59|{kind}"), TilePlane::Zy, 1.0).unwrap();
        }
        assert!(
            finish("#7a8d59|nonsense", TilePlane::Xy, 1.0)
                .unwrap_err()
                .contains("walltile")
        );
        assert!(finish("green", TilePlane::Xy, 1.0).is_err());
    }
}
