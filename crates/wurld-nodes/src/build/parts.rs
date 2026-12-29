//! Walls with openings, the windows and doors that fill them, and roofs.

use crate::util::kit::Mesh;
use wurld_core::material::PatternLayer;
use wurld_core::math::tan;
use wurld_core::{Mat4, Material, NoiseSpec, Pattern, PatternSpace, Vec3};

/// What goes in an opening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fitting {
    /// Nothing: a bare hole.
    Hole,
    /// A framed, glazed window with glazing bars and a sill.
    Window,
    /// A framed, panelled door.
    Door,
    /// Frameless-looking glazing in a thin frame: shopfronts and glass doors.
    Glazing,
}

/// A rectangular opening in a wall. `x` is from the wall's left end to the
/// opening's left edge and `y` from the floor to its sill.
#[derive(Clone, Copy, Debug)]
pub struct Opening {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub fitting: Fitting,
}

/// Parses openings written as `x y width height` rows separated by `;`. An
/// opening that starts at the floor gets a door, any other a window; an
/// optional fifth word (`hole`, `window`, `door`, `glass`) overrides that.
pub fn parse_openings(text: &str) -> Result<Vec<Opening>, String> {
    let mut out = Vec::new();
    for row in text.split(';').filter(|r| !r.trim().is_empty()) {
        let words: Vec<&str> = row
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|w| !w.is_empty())
            .collect();
        if words.len() < 4 {
            return Err(format!("opening `{}` needs `x y width height`", row.trim()));
        }
        let mut numbers = [0.0f32; 4];
        for (slot, word) in numbers.iter_mut().zip(&words) {
            *slot = word.parse().map_err(|_| format!("`{word}` is not a number"))?;
        }
        let [x, y, w, h] = numbers;
        let fitting = match words.get(4).copied() {
            None => {
                if y <= 0.02 {
                    Fitting::Door
                } else {
                    Fitting::Window
                }
            }
            Some("hole") => Fitting::Hole,
            Some("window") => Fitting::Window,
            Some("door") => Fitting::Door,
            Some("glass") => Fitting::Glazing,
            Some(other) => return Err(format!("`{other}` is not one of hole, window, door, glass")),
        };
        if w <= 0.0 || h <= 0.0 {
            return Err(format!("opening `{}` has no size", row.trim()));
        }
        out.push(Opening {
            x,
            y: y.max(0.0),
            w,
            h,
            fitting,
        });
    }
    Ok(out)
}

pub const WALL_FINISHES: [&str; 7] = [
    "render",
    "brick",
    "weatherboard",
    "stone",
    "concrete",
    "timber",
    "metal",
];

/// A wall material for a finish name.
pub fn wall_material(finish: &str, color: Vec3) -> Material {
    let layer = |pattern, tint: f32, roughness, bump| {
        Some(PatternLayer {
            pattern,
            space: PatternSpace::Object,
            color: color * tint,
            roughness,
            bump,
        })
    };
    let noise = |frequency: f32| Pattern::Noise {
        noise: NoiseSpec {
            frequency,
            octaves: 4,
            ..Default::default()
        },
    };
    let (roughness, metallic, pattern) = match finish {
        "brick" => (
            0.85,
            0.0,
            Some(PatternLayer {
                pattern: Pattern::Bricks {
                    size: Vec3::new(0.24, 0.086, 0.115),
                    mortar: 0.012,
                },
                space: PatternSpace::Object,
                color: Vec3::new(0.62, 0.6, 0.55),
                roughness: 0.95,
                bump: -0.003,
            }),
        ),
        "weatherboard" => (
            0.6,
            0.0,
            layer(
                Pattern::Bricks {
                    size: Vec3::new(4.8, 0.17, 20.0),
                    mortar: 0.016,
                },
                0.45,
                0.8,
                -0.006,
            ),
        ),
        "stone" => (
            0.9,
            0.0,
            layer(
                Pattern::Bricks {
                    size: Vec3::new(0.56, 0.28, 0.3),
                    mortar: 0.022,
                },
                0.5,
                0.97,
                -0.008,
            ),
        ),
        "concrete" => (0.8, 0.0, layer(noise(1.3), 0.78, 0.9, 0.0)),
        "timber" => (
            0.7,
            0.0,
            layer(
                Pattern::Stripes {
                    direction: Vec3::new(1.0, 0.0, 1.0),
                    width: 0.14,
                    duty: 0.07,
                },
                0.4,
                0.85,
                -0.004,
            ),
        ),
        "metal" => (
            0.35,
            0.9,
            layer(
                Pattern::Stripes {
                    direction: Vec3::new(1.0, 0.0, 1.0),
                    width: 0.076,
                    duty: 0.5,
                },
                0.8,
                0.4,
                0.008,
            ),
        ),
        _ => (0.85, 0.0, layer(noise(0.9), 0.86, 0.92, 0.0)),
    };
    Material {
        base_color: color,
        roughness,
        metallic,
        pattern,
        ..Default::default()
    }
}

/// Glass seen from outside by day: dark and glossy. Buildings have no
/// interiors, so the panes are opaque rather than see-through.
pub fn glass_material() -> Material {
    Material {
        base_color: Vec3::new(0.035, 0.05, 0.065),
        roughness: 0.04,
        ior: 1.52,
        ..Default::default()
    }
}

pub fn paint(color: Vec3, roughness: f32) -> Material {
    Material {
        base_color: color,
        roughness,
        ..Default::default()
    }
}

/// The materials of a building's parts.
#[derive(Clone, Debug)]
pub struct Style {
    pub prefix: String,
    pub wall: Material,
    pub trim: Material,
    pub door: Material,
    pub glass: Material,
    /// Panes across and up in each window.
    pub panes: (usize, usize),
    pub sills: bool,
}

impl Style {
    pub fn new(prefix: &str, finish: &str, wall: Vec3, trim: Vec3, door: Vec3) -> Self {
        Self {
            prefix: prefix.to_owned(),
            wall: wall_material(finish, wall),
            trim: paint(trim, 0.45),
            door: paint(door, 0.4),
            glass: glass_material(),
            panes: (2, 2),
            sills: true,
        }
    }
}

/// Adds a wall from x = 0 to `length`, standing on y = 0, centred on z = 0
/// with its front to +Z. `gable` raises the top to a peak in the middle.
pub fn wall(
    mesh: &mut Mesh,
    length: f32,
    height: f32,
    thickness: f32,
    gable: f32,
    openings: &[Opening],
    style: &Style,
) {
    let half = thickness * 0.5;
    // Keep openings inside the wall.
    let openings: Vec<Opening> = openings
        .iter()
        .filter_map(|o| {
            let x0 = o.x.clamp(0.0, length);
            let x1 = (o.x + o.w).clamp(0.0, length);
            let y1 = (o.y + o.h).min(height);
            (x1 - x0 > 0.02 && y1 - o.y > 0.02).then_some(Opening {
                x: x0,
                w: x1 - x0,
                h: y1 - o.y,
                ..*o
            })
        })
        .collect();
    let mut xs = vec![0.0, length];
    let mut ys = vec![0.0, height];
    for o in &openings {
        xs.extend([o.x, o.x + o.w]);
        ys.extend([o.y, o.y + o.h]);
    }
    let tidy = |v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    };
    tidy(&mut xs);
    tidy(&mut ys);
    let open = |x: f32, y: f32| {
        openings
            .iter()
            .any(|o| x > o.x && x < o.x + o.w && y > o.y && y < o.y + o.h)
    };
    mesh.define(&style.prefix, "wall", style.wall.clone());
    mesh.group("wall");
    for j in 0..ys.len() - 1 {
        let (y0, y1) = (ys[j], ys[j + 1]);
        let mut i = 0;
        while i < xs.len() - 1 {
            if open((xs[i] + xs[i + 1]) * 0.5, (y0 + y1) * 0.5) {
                i += 1;
                continue;
            }
            // Join the solid cells of a row into one long face.
            let start = i;
            while i < xs.len() - 1 && !open((xs[i] + xs[i + 1]) * 0.5, (y0 + y1) * 0.5) {
                i += 1;
            }
            let (x0, x1) = (xs[start], xs[i]);
            mesh.quad_p(
                Vec3::new(x0, y0, half),
                Vec3::new(x1, y0, half),
                Vec3::new(x1, y1, half),
                Vec3::new(x0, y1, half),
            );
            mesh.quad_p(
                Vec3::new(x1, y0, -half),
                Vec3::new(x0, y0, -half),
                Vec3::new(x0, y1, -half),
                Vec3::new(x1, y1, -half),
            );
        }
    }
    // Ends and top.
    mesh.quad_p(
        Vec3::new(length, 0.0, half),
        Vec3::new(length, 0.0, -half),
        Vec3::new(length, height, -half),
        Vec3::new(length, height, half),
    );
    mesh.quad_p(
        Vec3::new(0.0, 0.0, -half),
        Vec3::new(0.0, 0.0, half),
        Vec3::new(0.0, height, half),
        Vec3::new(0.0, height, -half),
    );
    if gable > 0.0 {
        let (a, b, c) = (
            Vec3::new(0.0, height, 0.0),
            Vec3::new(length, height, 0.0),
            Vec3::new(length * 0.5, height + gable, 0.0),
        );
        let z = Vec3::Z * half;
        mesh.tri_p(a + z, b + z, c + z);
        mesh.tri_p(b - z, a - z, c - z);
        mesh.quad_p(b + z, b - z, c - z, c + z);
        mesh.quad_p(a - z, a + z, c + z, c - z);
    } else {
        mesh.quad_p(
            Vec3::new(0.0, height, half),
            Vec3::new(length, height, half),
            Vec3::new(length, height, -half),
            Vec3::new(0.0, height, -half),
        );
    }
    for o in &openings {
        let (x0, x1, y0, y1) = (o.x, o.x + o.w, o.y, o.y + o.h);
        mesh.material_of("wall", &style.prefix, &style.wall).group("wall");
        // The reveals: the cut faces of the wall around the opening.
        mesh.quad_p(
            Vec3::new(x0, y0, half),
            Vec3::new(x0, y0, -half),
            Vec3::new(x0, y1, -half),
            Vec3::new(x0, y1, half),
        );
        mesh.quad_p(
            Vec3::new(x1, y0, -half),
            Vec3::new(x1, y0, half),
            Vec3::new(x1, y1, half),
            Vec3::new(x1, y1, -half),
        );
        mesh.quad_p(
            Vec3::new(x0, y1, half),
            Vec3::new(x0, y1, -half),
            Vec3::new(x1, y1, -half),
            Vec3::new(x1, y1, half),
        );
        if y0 > 0.02 {
            mesh.quad_p(
                Vec3::new(x0, y0, -half),
                Vec3::new(x0, y0, half),
                Vec3::new(x1, y0, half),
                Vec3::new(x1, y0, -half),
            );
        }
        let place = Mat4::from_translation(Vec3::new(x0, y0, 0.0));
        fitting(mesh, o.fitting, o.w, o.h, thickness, style, &place, y0 > 0.02);
    }
}

/// Adds a window, door or glazing that fills an opening `w` by `h`, with
/// its lower left corner at the origin of `place` and the wall centred on z = 0.
#[allow(clippy::too_many_arguments)]
pub fn fitting(
    mesh: &mut Mesh,
    kind: Fitting,
    w: f32,
    h: f32,
    thickness: f32,
    style: &Style,
    place: &Mat4,
    sill: bool,
) {
    if kind == Fitting::Hole {
        return;
    }
    let mut part = Mesh::new();
    let half = thickness * 0.5;
    let depth = (thickness * 0.5).clamp(0.04, 0.09);
    // The frame sits towards the front of the wall.
    let zc = (half - depth * 0.5 - 0.03).max(0.0);
    let slim = kind == Fitting::Glazing;
    let fw = f32::min(if slim { 0.035 } else { 0.055 }, w * 0.2).min(h * 0.2);
    let bar = |part: &mut Mesh, x0: f32, y0: f32, x1: f32, y1: f32, d: f32, z: f32| {
        part.cuboid(Vec3::new(x0, y0, z - d * 0.5), Vec3::new(x1, y1, z + d * 0.5));
    };
    part.define(&style.prefix, "trim", style.trim.clone());
    part.group("frame");
    bar(&mut part, 0.0, 0.0, fw, h, depth, zc);
    bar(&mut part, w - fw, 0.0, w, h, depth, zc);
    bar(&mut part, fw, h - fw, w - fw, h, depth, zc);
    let floor_level = !sill;
    if !floor_level || kind == Fitting::Window {
        bar(&mut part, fw, 0.0, w - fw, fw, depth, zc);
    }
    match kind {
        Fitting::Window | Fitting::Glazing => {
            let bottom = if floor_level && kind == Fitting::Glazing {
                0.0
            } else {
                fw
            };
            let (nx, ny) = if slim {
                (((w / 1.6).round() as usize).max(1), 1)
            } else {
                style.panes
            };
            let bw = if slim { 0.03 } else { 0.028 };
            for i in 1..nx.max(1) {
                let x = fw + (w - 2.0 * fw) * i as f32 / nx as f32;
                bar(&mut part, x - bw * 0.5, bottom, x + bw * 0.5, h - fw, depth * 0.6, zc);
            }
            for j in 1..ny.max(1) {
                let y = bottom + (h - fw - bottom) * j as f32 / ny as f32;
                bar(&mut part, fw, y - bw * 0.5, w - fw, y + bw * 0.5, depth * 0.6, zc);
            }
            if slim && floor_level {
                // A glass door: a push bar across it.
                part.define(&style.prefix, "metal", metal());
                bar(
                    &mut part,
                    w * 0.2,
                    1.0f32.min(h * 0.5),
                    w * 0.8,
                    1.04f32.min(h * 0.5 + 0.04),
                    0.03,
                    zc + depth * 0.5 + 0.03,
                );
            }
            part.define(&style.prefix, "glass", style.glass.clone());
            part.group("glass");
            bar(&mut part, fw, bottom, w - fw, h - fw, 0.012, zc);
            if sill && style.sills && kind == Fitting::Window {
                part.define(&style.prefix, "trim", style.trim.clone());
                part.group("sill");
                part.cuboid(
                    Vec3::new(-0.05, -0.05, half - 0.02),
                    Vec3::new(w + 0.05, 0.0, half + 0.07),
                );
            }
        }
        Fitting::Door => {
            part.define(&style.prefix, "door", style.door.clone());
            part.group("door");
            let leaf = 0.045;
            let z = zc - 0.01;
            bar(&mut part, fw, 0.0, w - fw, h - fw, leaf, z);
            // Raised panels: two columns, a tall pair over a short pair.
            let (inner_w, inner_h) = (w - 2.0 * fw, h - fw);
            let stile = (inner_w * 0.14).min(0.12);
            let columns = if inner_w > 1.3 { 3 } else { 2 };
            let pw = (inner_w - stile * (columns as f32 + 1.0)) / columns as f32;
            for column in 0..columns {
                let x = fw + stile + (pw + stile) * column as f32;
                for (y0, y1) in [(0.12, 0.42), (0.47, 0.93)] {
                    bar(
                        &mut part,
                        x,
                        inner_h * y0,
                        x + pw,
                        inner_h * y1,
                        0.012,
                        z + leaf * 0.5 + 0.006,
                    );
                }
            }
            part.define(&style.prefix, "metal", metal());
            part.group("handle");
            let knob = Vec3::new(w - fw - stile * 0.5, (1.0f32).min(h * 0.48), z + leaf * 0.5);
            part.cylinder(knob, knob + Vec3::Z * 0.05, 0.012, 0.012, 8, false);
            part.ellipsoid(knob + Vec3::Z * 0.06, Vec3::splat(0.028), 8, 5);
        }
        Fitting::Hole => {}
    }
    mesh.append(&part, place);
}

pub fn metal() -> Material {
    Material {
        base_color: Vec3::new(0.55, 0.52, 0.47),
        roughness: 0.3,
        metallic: 1.0,
        ..Default::default()
    }
}

pub const ROOF_KINDS: [&str; 4] = ["gable", "hip", "skillion", "flat"];
pub const ROOF_FINISHES: [&str; 5] = ["corrugated", "tiles", "shingles", "slate", "membrane"];

/// A roof covering whose pattern runs down a slope when the ridge is along X.
pub fn roof_material(finish: &str, color: Vec3, ridge_along_x: bool) -> Material {
    let along = if ridge_along_x { Vec3::X } else { Vec3::Z };
    let course = |size: Vec3, mortar: f32| Pattern::Bricks {
        // Courses step down the slope; the brick pattern's rows are in Y.
        size: if ridge_along_x {
            size
        } else {
            Vec3::new(size.z, size.y, size.x)
        },
        mortar,
    };
    let (roughness, metallic, pattern, tint, bump) = match finish {
        "tiles" => (0.7, 0.0, course(Vec3::new(0.3, 0.16, 20.0), 0.02), 0.5, -0.012),
        "shingles" => (0.9, 0.0, course(Vec3::new(0.18, 0.09, 20.0), 0.008), 0.6, -0.004),
        "slate" => (0.55, 0.0, course(Vec3::new(0.3, 0.12, 20.0), 0.006), 0.55, -0.003),
        "membrane" => (
            0.9,
            0.0,
            Pattern::Noise {
                noise: NoiseSpec {
                    frequency: 0.8,
                    octaves: 3,
                    ..Default::default()
                },
            },
            0.8,
            0.0,
        ),
        _ => (
            0.38,
            0.85,
            Pattern::Stripes {
                direction: along,
                width: 0.076,
                duty: 0.5,
            },
            0.72,
            0.012,
        ),
    };
    Material {
        base_color: color,
        roughness,
        metallic,
        pattern: Some(PatternLayer {
            pattern,
            space: PatternSpace::Object,
            color: color * tint,
            roughness: (roughness + 0.1f32).min(1.0),
            bump,
        }),
        ..Default::default()
    }
}

#[derive(Clone, Debug)]
pub struct RoofSpec {
    pub kind: String,
    /// Size of the building under the roof, along X and Z.
    pub width: f32,
    pub depth: f32,
    pub pitch: f32,
    pub overhang: f32,
    pub thickness: f32,
    pub ridge_along_x: bool,
    /// Height of the wall around a flat roof.
    pub parapet: f32,
    pub covering: Material,
    pub trim: Material,
    /// Fill the gable ends with this wall material.
    pub infill: Option<Material>,
    pub prefix: String,
}

/// Adds a roof centred on the origin, with the top of the walls at y = 0.
pub fn roof(mesh: &mut Mesh, spec: &RoofSpec) {
    let mut part = Mesh::new();
    // Build with the ridge along X, then turn if asked.
    let (w, d) = if spec.ridge_along_x {
        (spec.width, spec.depth)
    } else {
        (spec.depth, spec.width)
    };
    let (hw, hd, ov, th) = (w * 0.5, d * 0.5, spec.overhang.max(0.0), spec.thickness.max(0.01));
    let slope = tan(spec.pitch.clamp(0.0, 80.0).to_radians());
    let drop = Vec3::Y * (th * (1.0 + slope * slope).sqrt());
    let cover = |part: &mut Mesh| {
        part.define(&spec.prefix, "roof", spec.covering.clone());
        part.group("roof");
    };
    let trim = |part: &mut Mesh| {
        part.define(&spec.prefix, "trim", spec.trim.clone());
        part.group("fascia");
    };
    // A sloping slab: covering on top, trim on the underside and edges.
    let slab = |part: &mut Mesh, top: &[Vec3]| {
        cover(part);
        part.poly_p(top);
        trim(part);
        let under: Vec<Vec3> = top.iter().rev().map(|&p| p - drop).collect();
        part.poly_p(&under);
        for i in 0..top.len() {
            let (a, b) = (top[i], top[(i + 1) % top.len()]);
            part.quad_p(a - drop, b - drop, b, a);
        }
    };
    match spec.kind.as_str() {
        "hip" => {
            let rise = hd * slope;
            let ridge = (hw - hd).max(0.0);
            let (ex, ez, ey) = (hw + ov, hd + ov, -ov * slope);
            let (r0, r1) = (Vec3::new(-ridge, rise, 0.0), Vec3::new(ridge, rise, 0.0));
            let corner = |sx: f32, sz: f32| Vec3::new(sx * ex, ey, sz * ez);
            if ridge > 1e-3 {
                slab(&mut part, &[corner(-1.0, 1.0), corner(1.0, 1.0), r1, r0]);
                slab(&mut part, &[corner(1.0, -1.0), corner(-1.0, -1.0), r0, r1]);
            } else {
                slab(&mut part, &[corner(-1.0, 1.0), corner(1.0, 1.0), r1]);
                slab(&mut part, &[corner(1.0, -1.0), corner(-1.0, -1.0), r0]);
            }
            slab(&mut part, &[corner(1.0, 1.0), corner(1.0, -1.0), r1]);
            slab(&mut part, &[corner(-1.0, -1.0), corner(-1.0, 1.0), r0]);
            if ridge > 1e-3 {
                trim(&mut part);
                part.beam(r0 - Vec3::X * 0.05, r1 + Vec3::X * 0.05, 0.14, 0.07, Vec3::Y);
            }
        }
        "skillion" => {
            // High at the back (-Z), low at the front.
            let rise = d * slope;
            let (ex, z0, z1) = (hw + ov, -hd - ov, hd + ov);
            let y_at = |z: f32| rise * (hd - z) / d;
            slab(
                &mut part,
                &[
                    Vec3::new(-ex, y_at(z1), z1),
                    Vec3::new(ex, y_at(z1), z1),
                    Vec3::new(ex, y_at(z0), z0),
                    Vec3::new(-ex, y_at(z0), z0),
                ],
            );
            if let Some(wall) = &spec.infill {
                part.define(&spec.prefix, "wall", wall.clone());
                part.group("wall");
                let (a, b, c) = (
                    Vec3::new(hw, 0.0, hd),
                    Vec3::new(hw, 0.0, -hd),
                    Vec3::new(hw, rise, -hd),
                );
                part.tri_p(a, b, c);
                let m = Vec3::new(-1.0, 1.0, 1.0);
                part.tri_p(b * m, a * m, c * m);
                part.quad_p(b, b * m, c * m, c);
            }
        }
        "flat" => {
            let (ex, ez) = (hw + ov, hd + ov);
            cover(&mut part);
            part.quad_p(
                Vec3::new(-ex, th, ez),
                Vec3::new(ex, th, ez),
                Vec3::new(ex, th, -ez),
                Vec3::new(-ex, th, -ez),
            );
            trim(&mut part);
            part.cuboid(Vec3::new(-ex, 0.0, -ez), Vec3::new(ex, th - 0.002, ez));
            if spec.parapet > 0.0 {
                let (p, t) = (spec.parapet + th, 0.2f32.min(hw * 0.2));
                if let Some(wall) = &spec.infill {
                    part.define(&spec.prefix, "wall", wall.clone());
                }
                part.group("parapet");
                part.cuboid(Vec3::new(-ex, 0.0, ez - t), Vec3::new(ex, p, ez));
                part.cuboid(Vec3::new(-ex, 0.0, -ez), Vec3::new(ex, p, -ez + t));
                part.cuboid(Vec3::new(-ex, 0.0, -ez + t), Vec3::new(-ex + t, p, ez - t));
                part.cuboid(Vec3::new(ex - t, 0.0, -ez + t), Vec3::new(ex, p, ez - t));
                // A coping caps the parapet.
                trim(&mut part);
                let c = 0.04;
                part.cuboid(Vec3::new(-ex - c, p, ez - t - c), Vec3::new(ex + c, p + 0.06, ez + c));
                part.cuboid(Vec3::new(-ex - c, p, -ez - c), Vec3::new(ex + c, p + 0.06, -ez + t + c));
                part.cuboid(
                    Vec3::new(-ex - c, p, -ez + t + c),
                    Vec3::new(-ex + t + c, p + 0.06, ez - t - c),
                );
                part.cuboid(
                    Vec3::new(ex - t - c, p, -ez + t + c),
                    Vec3::new(ex + c, p + 0.06, ez - t - c),
                );
            }
        }
        _ => {
            let rise = hd * slope;
            let (ex, ez, ey) = (hw + ov, hd + ov, -ov * slope);
            let (r0, r1) = (Vec3::new(-ex, rise, 0.0), Vec3::new(ex, rise, 0.0));
            slab(&mut part, &[Vec3::new(-ex, ey, ez), Vec3::new(ex, ey, ez), r1, r0]);
            slab(&mut part, &[Vec3::new(ex, ey, -ez), Vec3::new(-ex, ey, -ez), r0, r1]);
            trim(&mut part);
            part.beam(r0, r1, 0.16, 0.07, Vec3::Y);
            if let Some(wall) = &spec.infill {
                part.define(&spec.prefix, "wall", wall.clone());
                part.group("wall");
                let (a, b, c) = (
                    Vec3::new(hw, 0.0, hd),
                    Vec3::new(hw, 0.0, -hd),
                    Vec3::new(hw, rise, 0.0),
                );
                part.tri_p(a, b, c);
                let m = Vec3::new(-1.0, 1.0, 1.0);
                part.tri_p(b * m, a * m, c * m);
            }
        }
    }
    let turn = if spec.ridge_along_x {
        Mat4::IDENTITY
    } else {
        Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)
    };
    mesh.append(&part, &turn);
}

/// The height of a roof's highest point above the top of the walls.
#[cfg(test)]
pub fn roof_rise(spec: &RoofSpec) -> f32 {
    let span = if spec.ridge_along_x { spec.depth } else { spec.width };
    let slope = tan(spec.pitch.clamp(0.0, 80.0).to_radians());
    match spec.kind.as_str() {
        "flat" => spec.thickness + spec.parapet,
        "skillion" => span * slope,
        "hip" => spec.depth.min(spec.width) * 0.5 * slope,
        _ => span * 0.5 * slope,
    }
}
