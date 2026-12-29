//! Knitted clothes made of real stitches.
//!
//! A garment is a few panels. Each panel is a grid of stitches laid over the
//! body, and each row of stitches is one yarn of three twisted plies, looped
//! through the row below as in stocking stitch. Everything is in centimetres
//! in head space.

use crate::hair::Strands;
use crate::rig::Hang;
use crate::sdf::{cone, ellipsoid, gradient, mesh, par_map, smax, smin};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;
use wurld_core::hash::rand01;
use wurld_core::math::{cos, sin, smoothstep};
use wurld_core::noise::perlin3;
use wurld_core::{Aabb, Geometry, Vec3};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sweater {
    pub color: Vec3,
    /// Colour of the pattern round the yoke.
    pub accent: Vec3,
    pub pattern: KnitPattern,
    /// Height of the rolled neck, 0 (low) to 1.
    pub collar: f32,
    /// Stitches round the body.
    pub stitches: usize,
    /// Loose fibres standing off the yarn.
    pub fuzz: usize,
    /// Draws each yarn as one thick strand rather than three plies, for realtime and the distance.
    pub coarse: bool,
}

impl Default for Sweater {
    fn default() -> Self {
        Self {
            color: Vec3::new(0.022, 0.125, 0.150),
            accent: Vec3::new(0.68, 0.55, 0.37),
            pattern: KnitPattern::Stars,
            collar: 1.0,
            stitches: 120,
            fuzz: 130_000,
            coarse: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnitPattern {
    /// A band of eight-pointed stars round the yoke.
    #[default]
    Stars,
    Stripes,
    Plain,
}

/// What the panels hang on, in order: body, left sleeve, right sleeve, collar.
const HANGS: [Hang; 4] = [Hang::Torso, Hang::Arm(1.0), Hang::Arm(-1.0), Hang::Torso];

/// A grid of points and normals; columns run round, rows run along.
struct Panel {
    cols: usize,
    rows: usize,
    points: Vec<Vec3>,
    normals: Vec<Vec3>,
    /// Takes the colour pattern.
    pattern: bool,
    /// First row of ribbing.
    rib: usize,
}

impl Panel {
    /// The surface at a stitch coordinate, `lift` off it.
    fn at(&self, x: f32, y: f32, lift: f32) -> Vec3 {
        let y = y.clamp(0.0, self.rows as f32 - 1.001);
        let (i, j) = (x.floor(), y as usize);
        let (fx, fy) = (x - i, y - j as f32);
        let a = (i as i64).rem_euclid(self.cols as i64) as usize;
        let b = (a + 1) % self.cols;
        let mix = |v: &[Vec3]| {
            let row = |j: usize| v[j * self.cols + a].lerp(v[j * self.cols + b], fx);
            row(j).lerp(row(j + 1), fy)
        };
        mix(&self.points) + mix(&self.normals).normalize_or(Vec3::Y) * lift
    }
}

/// Distance to the clothed torso, with a belly from 0 to about 1.
pub(crate) fn torso(p: Vec3, belly: f32) -> f32 {
    let m = Vec3::new(p.x.abs(), p.y, p.z);
    let chest = ellipsoid(p, Vec3::new(0.0, -30.0, -3.0), Vec3::new(10.2, 13.5, 7.0));
    let hips = ellipsoid(p, Vec3::new(0.0, -40.5, -3.0), Vec3::new(10.1, 8.2, 7.3));
    let shoulder = cone(m, Vec3::new(0.0, -17.6, -3.2), Vec3::new(9.2, -20.4, -3.2), 3.4, 3.5);
    let folds = 0.28 * perlin3(Vec3::new(p.x * 0.16, p.y * 0.30, p.z * 0.16), 71);
    let mut d = smin(smin(chest, shoulder, 5.0), hips, 5.0);
    if belly > 0.0 {
        let round = Vec3::new(9.2 + 2.6 * belly, 9.0, 6.8 + 3.0 * belly);
        d = smin(d, ellipsoid(p, Vec3::new(0.0, -35.5, -3.0 + 2.6 * belly), round), 4.0);
    }
    d + folds
}

/// Distance to the neck under the collar.
pub(crate) fn neck(p: Vec3) -> f32 {
    cone(p, Vec3::new(0.0, -15.0, -2.8), Vec3::new(0.0, -18.0, -3.0), 3.95, 4.2)
}

pub(crate) const SHOULDER: Vec3 = Vec3::new(9.6, -20.6, -3.1);
pub(crate) const ELBOW: Vec3 = Vec3::new(14.2, -37.0, -2.6);
/// On the line from the shoulder through the elbow.
pub(crate) const WRIST: Vec3 = Vec3::new(18.1, -50.9, -2.176);
/// Height of the bottom of a jumper.
const HEM: f32 = -45.6;

/// Distance to the left sleeve, which narrows into a cuff at the wrist.
pub(crate) fn sleeve(p: Vec3) -> f32 {
    let folds = 0.30 * perlin3(p * 0.33, 72);
    let axis = (WRIST - SHOULDER).normalize();
    let along = (p - ELBOW).dot(axis);
    // The knit bunches above the cuff.
    let bunch = 0.30 * smoothstep(5.0, 10.5, along) * (1.0 - smoothstep(10.5, 12.0, along));
    let cuff = 0.75 * smoothstep(10.8, 12.4, along);
    let upper = cone(p, SHOULDER, ELBOW, 3.55, 3.1);
    let lower = cone(p, ELBOW, WRIST, 3.1, 2.85);
    smin(upper, lower, 0.6) + folds * (1.0 - cuff) - bunch + cuff
}

impl Sweater {
    fn yoke(&self, belly: f32) -> Panel {
        let torso = |p: Vec3| torso(p, belly);
        const EVEN: usize = 40;
        let (cols, rows) = (self.stitches, 92);
        let lines = par_map(cols, |i| {
            let a = i as f32 / cols as f32 * TAU;
            let mut p = Vec3::new(4.5 * sin(a), -15.0, -2.9 + 4.6 * cos(a));
            let snap = |mut p: Vec3| {
                for _ in 0..4 {
                    let g = gradient(&torso, p, 0.05);
                    p -= g * torso(p) / g.length_squared().max(0.1);
                }
                p
            };
            p = snap(p);
            let mut line = vec![p];
            // Even rows over the yoke, then as many again as reach the hem on every side.
            while line.len() < 400 && (line.len() < EVEN || p.y > HEM) {
                let n = gradient(&torso, p, 0.05).normalize_or(Vec3::Y);
                let out = Vec3::new(sin(a), 0.0, cos(a) * 0.9);
                let want = Vec3::NEG_Y + out * smoothstep(0.25, 0.9, n.y);
                let along = (want - n * want.dot(n)).normalize_or(Vec3::NEG_Y);
                p = snap(p + along * 0.40);
                line.push(p);
            }
            let last = (line.len() - 1) as f32;
            let row = |j: usize| {
                let t = if j < EVEN {
                    j as f32
                } else {
                    let k = (j + 1 - EVEN) as f32 / (rows - EVEN) as f32;
                    (EVEN - 1) as f32 + (last - (EVEN - 1) as f32) * k
                };
                let i = (t as usize).min(line.len() - 2);
                line[i].lerp(line[i + 1], t - i as f32)
            };
            (0..rows).map(row).collect::<Vec<Vec3>>()
        });
        let mut points = Vec::with_capacity(cols * rows);
        for j in 0..rows {
            points.extend(lines.iter().map(|l| l[j]));
        }
        let normals = points
            .iter()
            .map(|p| gradient(&torso, *p, 0.05).normalize_or(Vec3::Y))
            .collect();
        Panel {
            cols,
            rows,
            points,
            normals,
            pattern: true,
            rib: rows - 11,
        }
    }

    fn sleeve(&self, side: f32) -> Panel {
        let (cols, rows) = (self.stitches * 5 / 12, 98usize);
        let axis = (WRIST - SHOULDER).normalize();
        let (u, v) = axis.any_orthonormal_pair();
        let (mut points, mut normals) = (Vec::new(), Vec::new());
        for j in 0..rows {
            // The first rows close over the shoulder, then the rest run down the arm.
            const CAP: usize = 14;
            let open = (j as f32 / CAP as f32).min(1.0) * TAU * 0.25;
            let c = SHOULDER + axis * (j.saturating_sub(CAP) as f32 * 0.37);
            for i in 0..cols {
                let a = i as f32 / cols as f32 * TAU * -side;
                let d = (u * cos(a) + v * sin(a)) * sin(open.max(0.25)) - axis * cos(open.max(0.25));
                let mut r = 1.0;
                for _ in 0..24 {
                    r -= sleeve(c + d * r) * 0.9;
                }
                let p = c + d * r;
                let n = gradient(&sleeve, p, 0.05).normalize_or(d);
                points.push(p * Vec3::new(side, 1.0, 1.0));
                normals.push(n * Vec3::new(side, 1.0, 1.0));
            }
        }
        Panel {
            cols,
            rows,
            points,
            normals,
            pattern: false,
            rib: rows - 12,
        }
    }

    fn collar(&self) -> Panel {
        // The profile of a rolled neck: up the inside, over, and down the outside.
        let profile = |t: f32| {
            let over = smoothstep(0.30, 0.62, t);
            let turn = over * std::f32::consts::PI;
            let tall = 0.35 + 0.65 * self.collar;
            let up = -15.6 + 3.3 * tall * smoothstep(0.0, 0.42, t) - 3.0 * tall * smoothstep(0.52, 1.0, t);
            (
                4.05 + 0.62 * (1.0 - cos(turn)) + 0.35 * smoothstep(0.7, 1.0, t),
                up + 0.35 * sin(turn),
            )
        };
        let (cols, rows) = (96, 26);
        let place = |i: f32, t: f32| {
            let a = -i / cols as f32 * TAU;
            let (r, y) = profile(t);
            let r = r + 0.10 * cos(i / 4.0 * TAU);
            let slack = 0.22 * perlin3(Vec3::new(sin(a) * 1.4, t * 1.5, cos(a) * 1.4), 73);
            Vec3::new(sin(a) * r, y + slack + 0.45 * -cos(a), -2.85 + cos(a) * r * 1.03)
        };
        let (mut points, mut normals) = (Vec::new(), Vec::new());
        for j in 0..rows {
            let t = j as f32 / (rows - 1) as f32;
            for i in 0..cols {
                let i = i as f32;
                points.push(place(i, t));
                let du = place(i + 0.5, t) - place(i - 0.5, t);
                let dv = place(i, t + 0.02) - place(i, t - 0.02);
                normals.push(dv.cross(du).normalize_or(Vec3::Y));
            }
        }
        Panel {
            cols,
            rows,
            points,
            normals,
            pattern: false,
            rib: 0,
        }
    }

    /// Colour of the stitch at a column and row of the yoke.
    fn stitch_color(&self, i: usize, j: usize) -> Vec3 {
        match self.pattern {
            KnitPattern::Plain => return self.color,
            KnitPattern::Stripes => return if j / 7 % 2 == 1 { self.accent } else { self.color },
            KnitPattern::Stars => {}
        }
        let k = i % 8;
        let d = k.min(8 - k);
        let light = match j {
            13 | 15 | 33 | 35 => true,
            17 => k.is_multiple_of(2),
            31 => k.is_multiple_of(2),
            // A row of eight-stitch stars.
            20..=28 => {
                let e = (j as i32 - 24).unsigned_abs() as usize;
                d == e || (e == 0 && d < 4) || (d == 0 && e < 4)
            }
            _ => false,
        };
        if light { self.accent } else { self.color }
    }

    /// The yarns, the loose fibres, and the dark lining that stops light between stitches.
    pub fn knit(&self, belly: f32) -> Knit {
        let panels = [self.yoke(belly), self.sleeve(1.0), self.sleeve(-1.0), self.collar()];
        // Samples to a stitch.
        let samples = if self.coarse { 6 } else { 10 };
        let mut yarn = Strands::default();
        let mut colors = Vec::new();
        type Yarn = (Vec<Vec3>, Vec<Vec3>, Vec<f32>);
        let mut paths: Vec<(usize, Yarn)> = Vec::new();
        let mut hang = Vec::new();
        for (which, panel) in panels.iter().enumerate() {
            let rows = par_map(panel.rows - 1, |j| {
                let n = panel.cols * samples;
                let mut path = Vec::with_capacity(n + 1);
                let (mut tint, mut size) = (Vec::with_capacity(n + 1), Vec::with_capacity(n + 1));
                for s in 0..=n {
                    let t = s as f32 / samples as f32;
                    let i = (s / samples) % panel.cols;
                    let f = t - t.floor();
                    let seed = (which * 40_000 + j * 300 + i) as u32;
                    let wide = (panel.at(i as f32 + 1.0, j as f32, 0.0) - panel.at(i as f32, j as f32, 0.0)).length();
                    // Yarn fills out where the rows are far apart, so that the lining does not show.
                    let tall = (panel.at(i as f32, j as f32 + 1.0, 0.0) - panel.at(i as f32, j as f32, 0.0)).length();
                    let radius = (wide * 0.20).clamp(0.045, 0.15) * (tall / 0.40).clamp(1.0, 1.7);
                    // Ribs turn every other pair of stitches to its back.
                    let face = if j >= panel.rib && i % 4 >= 2 { -0.6 } else { 1.0 };
                    let x = t + 0.145 * sin(2.0 * TAU * f);
                    let y = j as f32 + 0.5 - 0.86 * cos(TAU * f);
                    let z = -face * radius * 1.05 * cos(2.0 * TAU * f);
                    let slack = Vec3::new(rand01(501, seed), rand01(502, seed), rand01(503, seed)) - 0.5;
                    path.push(panel.at(x, y, z + radius * 0.6) + slack * 0.030 * sin(TAU * 0.5 * f));
                    let c = if panel.pattern || self.pattern == KnitPattern::Stripes {
                        self.stitch_color(i, j)
                    } else {
                        self.color
                    };
                    tint.push(c * (0.86 + 0.28 * rand01(504, seed)));
                    size.push(radius);
                }
                (path, tint, size)
            });
            paths.extend(rows.into_iter().map(|r| (which, r)));
        }
        let mut geo = Geometry::new();
        let mut width = Vec::new();
        for (which, (path, tint, size)) in &paths {
            let n = path.len();
            let mut frame = Vec3::X;
            let mut turned = vec![(Vec3::X, Vec3::Y); n];
            for s in 0..n {
                let along = (path[(s + 1).min(n - 1)] - path[s.max(1) - 1]).normalize_or(Vec3::X);
                frame = (frame - along * frame.dot(along)).normalize_or(along.any_orthonormal_vector());
                turned[s] = (frame, along.cross(frame));
            }
            let plies = if self.coarse { 1 } else { 3 };
            for ply in 0..plies {
                let mut ids = Vec::with_capacity(n);
                for s in 0..n {
                    let a = s as f32 / samples as f32 * TAU * 1.35 + ply as f32 * TAU / 3.0;
                    let (u, v) = turned[s];
                    ids.push(geo.add_point(
                        path[s] + (u * cos(a) + v * sin(a)) * size[s] * if self.coarse { 0.0 } else { 0.52 },
                    ));
                    hang.push(HANGS[*which]);
                    width.push(size[s] * if self.coarse { 2.1 } else { 1.2 });
                    colors.push(tint[s]);
                }
                geo.add_polyline(&ids);
            }
        }
        geo.points_mut().set("width", width).expect("one width per point");
        geo.points_mut()
            .set("Cd", colors.clone())
            .expect("one colour per point");

        // Loose fibres.
        let points = geo.positions();
        const LOOSE: usize = 5;
        let fibres = par_map(self.fuzz, |i| {
            let r = |k: u32| rand01(520 + k, i as u32);
            let at = (r(0) * points.len() as f32) as usize % points.len();
            let p = points[at];
            let out = (Vec3::new(r(1), r(2), r(3)) - 0.5).normalize_or(Vec3::Y);
            let curl = (Vec3::new(r(4), r(5), r(6)) - 0.5) * 2.2;
            let len = 0.12 + 0.34 * r(7) * r(7);
            let line: [Vec3; LOOSE] = std::array::from_fn(|k| {
                let t = k as f32 / (LOOSE - 1) as f32;
                p + (out * t + curl * t * t) * len
            });
            (line, colors[at], hang[at])
        });
        yarn.per_strand = LOOSE;
        let mut fuzz_colors = Vec::with_capacity(self.fuzz * LOOSE);
        let mut fuzz_hang = Vec::with_capacity(self.fuzz);
        for (line, c, h) in fibres {
            fuzz_hang.push(h);
            yarn.points.extend(line);
            yarn.radius.push(0.0028);
            fuzz_colors.extend([c * 1.25; LOOSE]);
        }

        // The lining is in three pieces, like the panels, so that the arms can swing.
        let line = |f: &(dyn Fn(Vec3) -> f32 + Sync), min: [f32; 3], max: [f32; 3]| {
            let mut geo = mesh(&|p: Vec3| f(p) + 0.10, Aabb::new(min.into(), max.into()), 0.4);
            let n = geo.num_points();
            geo.points_mut()
                .set("Cd", vec![self.color * 0.35; n])
                .expect("one colour per point");
            geo
        };
        let trunk = |p: Vec3| smax(torso(p, belly).min(neck(p)), HEM + 0.3 - p.y, 0.3);
        let arm = |p: Vec3| {
            let end = (p - WRIST).dot((WRIST - SHOULDER).normalize());
            smax(sleeve(p), end + 0.6, 0.3)
        };
        let other = |p: Vec3| arm(p * Vec3::new(-1.0, 1.0, 1.0));
        let lining = vec![
            (line(&trunk, [-17.0, -48.0, -14.0], [17.0, -13.0, 13.0]), HANGS[0]),
            (line(&arm, [3.0, -57.0, -10.0], [25.0, -13.0, 4.0]), HANGS[1]),
            (line(&other, [-25.0, -57.0, -10.0], [-3.0, -13.0, 4.0]), HANGS[2]),
        ];
        Knit {
            yarn: geo,
            hang,
            fuzz_hang,
            fuzz: yarn,
            fuzz_colors,
            lining,
        }
    }
}

/// A knitted garment, at rest.
pub struct Knit {
    pub yarn: Geometry,
    /// What each point of the yarn hangs on, and each loose fibre.
    pub hang: Vec<Hang>,
    pub fuzz_hang: Vec<Hang>,
    pub fuzz: Strands,
    pub fuzz_colors: Vec<Vec3>,
    pub lining: Vec<(Geometry, Hang)>,
}
