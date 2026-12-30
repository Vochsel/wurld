//! Ground cover: mown turf, meadow grass, wildflowers, leaf litter, moss,
//! ferns and reeds, as a few small clumps instanced by the thousand over a
//! surface. A clump is half a metre of real blades and leaves; a hectare of
//! meadow stores a dozen clumps and a list of places.
//!
//! Clumps carry `flex`, so the `wind` node leans every copy with the gust
//! that passes over it.

use super::foliage::leaf_material;
use super::leaves::Soup;
use crate::util::kit::named_by_content;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use wurld_core::hash::{rand01, unit_f32};
use wurld_core::math::{cos, pow, sin, smoothstep};
use wurld_core::noise::value2;
use wurld_core::{AttribClass, Geometry, Mat4, Material, PrimKind, Quat, Rng, Vec2, Vec3, names};

pub const KINDS: [&str; 9] = [
    "meadow",
    "turf",
    "rough",
    "wildflowers",
    "litter",
    "moss",
    "ferns",
    "reeds",
    "forest_floor",
];

#[derive(Clone, Debug)]
pub struct CoverParams {
    pub kind: String,
    /// Scales the number of clumps for each square metre.
    pub density: f32,
    /// Height of the cover in metres. 0 takes the kind's own.
    pub height: f32,
    /// Side of the square covered when no surface is wired, in metres.
    pub size: f32,
    /// 0 covers evenly; 1 leaves bare ground between patches.
    pub patchiness: f32,
    pub patch_size: f32,
    /// Fraction of meadow clumps that are flowers.
    pub flowers: f32,
    /// Multiplies the kind's own colours.
    pub tint: Vec3,
    /// Filled in for each kind: the fresh and the dry or pale colour.
    pub color: Vec3,
    pub color2: Vec3,
    /// Point attribute of the surface, 0 to 1, that thins the cover.
    pub mask: String,
    pub lod: usize,
    pub limit: usize,
    pub seed: u32,
    pub prefix: String,
}

/// A grass shoot rolls about its midrib. On a mown blade the oblique
/// end left by the mower still has some width. A fresh shoot ends in a point.
#[derive(Clone, Copy)]
struct Shoot {
    twist: f32,
    cut: f32,
}

/// One blade: a tapered strip from `base` that leans towards `out` and arches over.
#[allow(clippy::too_many_arguments)]
fn blade(
    soup: &mut Soup,
    base: Vec3,
    out: Vec3,
    length: f32,
    width: f32,
    lean: f32,
    arch: f32,
    steps: usize,
    shoot: Option<Shoot>,
    colour: Vec3,
) {
    let out = out.normalize_or(Vec3::X);
    let side = Vec3::Y.cross(out).normalize_or(Vec3::Z);
    let steps = steps.max(1);
    let mut at = base;
    // Occlusion at the sheath falls off towards the thin, backlit end.
    let root = if shoot.is_some() {
        colour * Vec3::new(0.47, 0.4, 0.31)
    } else {
        colour * 0.7
    };
    let mut previous = (
        soup.point(base - side * (width * 0.5), root, 0.0),
        soup.point(base + side * (width * 0.5), root, 0.0),
    );
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let pitch = lean + arch * t * t;
        let along = Vec3::Y * cos(pitch) + out * sin(pitch);
        at += along * (length / steps as f32);
        at.y = at.y.max(0.004);
        let flex = pow(t, 1.4);
        let shade = if shoot.is_some() {
            colour * Vec3::new(0.68 + 0.69 * t, 0.78 + 0.46 * t, 0.7 + 0.32 * t)
        } else {
            colour * (0.8 + 0.3 * t)
        };
        if i == steps && shoot.is_none_or(|s| s.cut == 0.0) {
            let tip = soup.point(at, shade, flex);
            soup.tri(previous.0, previous.1, tip);
        } else {
            let half = if let Some(s) = shoot {
                let angle = s.twist * t;
                let across = side * cos(angle) + side.cross(along) * sin(angle);
                let taper = if s.cut > 0.0 { 1.0 - s.cut } else { 0.87 };
                // A sloping cut breaks up the perfectly horizontal top line of turf.
                let slope = if i == steps {
                    along * (0.26 * s.twist)
                } else {
                    Vec3::ZERO
                };
                (across + slope) * (width * 0.5 * (1.0 - taper * t * t))
            } else {
                side * (width * 0.5 * (1.0 - 0.7 * t * t))
            };
            let row = (soup.point(at - half, shade, flex), soup.point(at + half, shade, flex));
            soup.quad(previous.0, previous.1, row.1, row.0);
            previous = row;
        }
    }
}

/// A narrow blade has a shallow fold down the middle. Interpolate the two
/// edge normals to give it a curved highlight without an extra row of triangles.
fn rolled_normals(soup: &Soup) -> Vec<Vec3> {
    let mut normals = vec![Vec3::ZERO; soup.p.len()];
    let mut start = 0;
    for &count in &soup.count {
        let face = &soup.index[start..start + count as usize];
        start += face.len();
        let a = face[0] as usize;
        let b = face[1] as usize;
        let c = face[2] as usize;
        let d = *face.last().expect("a blade has at least three points") as usize;
        let up = soup.p[c] + soup.p[d] - soup.p[a] - soup.p[b];
        let edge = (soup.p[b] - soup.p[a]).normalize_or(Vec3::X);
        let n = edge.cross(up).normalize_or(Vec3::Y);
        normals[a] += n - 0.24 * edge;
        normals[b] += n + 0.24 * edge;
        if c == d {
            normals[c] += n;
        } else {
            let edge = (soup.p[c] - soup.p[d]).normalize_or(edge);
            let n = edge.cross(up).normalize_or(n);
            normals[c] += n + 0.24 * edge;
            normals[d] += n - 0.24 * edge;
        }
    }
    for n in &mut normals {
        *n = n.normalize_or(Vec3::Y);
    }
    normals
}

/// A thin stem of three sides from `a` to `b`.
fn stem(soup: &mut Soup, a: Vec3, b: Vec3, radius: f32, colour: Vec3, flex: (f32, f32)) {
    let along = (b - a).normalize_or(Vec3::Y);
    let x = along.any_orthonormal_vector();
    let y = along.cross(x);
    let ring = |soup: &mut Soup, at: Vec3, r: f32, f: f32| -> [u32; 3] {
        std::array::from_fn(|k| {
            let angle = k as f32 / 3.0 * TAU;
            soup.point(at + (x * cos(angle) + y * sin(angle)) * r, colour, f)
        })
    };
    let (lower, upper) = (ring(soup, a, radius, flex.0), ring(soup, b, radius * 0.6, flex.1));
    for k in 0..3 {
        let n = (k + 1) % 3;
        soup.quad(lower[k], lower[n], upper[n], upper[k]);
    }
}

fn grass(rng: &mut Rng, p: &CoverParams, height: f32, radius: f32, count: usize, cut: bool, coarse: bool) -> Soup {
    let mut soup = Soup::default();
    let (thin, fat) = match p.lod {
        0 => (1.0, 1.0),
        1 => (0.55, 1.4),
        2 => (0.24, 2.3),
        _ => (0.1, 3.8),
    };
    let blades = ((count as f32 * thin).ceil() as usize).max(3);
    let spin = rng.f32() * TAU;
    // Shoots share a crown and a water supply. Older leaves spread further
    // from it. A new shoot and a bent older blade together cost four triangles,
    // the same as a pair of the straight cut blades.
    let mut crown = Vec2::ZERO;
    let (mut bearing, mut age, mut vigour) = (0.0, 0.0, 1.0);
    for i in 0..blades {
        if i % 4 == 0 {
            // Mown turf needs the footprint filled even when few clumps overlap.
            // Rougher grass can keep the gaps between neighbouring bunches.
            crown = if cut {
                let j = (i / 4) as f32;
                let r = ((j + rng.f32()) / blades.div_ceil(4) as f32).sqrt();
                let a = spin + j * 2.399_963_1 + rng.range(-0.12, 0.12);
                Vec2::new(cos(a), sin(a)) * (r * radius)
            } else {
                rng.in_disc() * radius
            };
            bearing = rng.f32() * TAU;
            age = rng.f32();
            vigour = rng.range(0.85, 1.12);
        }
        let d = crown + rng.in_disc() * radius * if cut { 0.12 } else { 0.18 };
        let turn = bearing + i as f32 * 2.4 + rng.range(-0.4, 0.4);
        let out = Vec3::new(cos(turn), 0.0, sin(turn));
        let dry = pow(0.61 * age + 0.39 * rng.f32(), 3.0);
        let colour = p.color.lerp(p.color2, dry) * rng.range(0.84, 1.18);
        // Young leaves between cuts alternate with older, broader ones.
        // A pointed tip costs one triangle less than a mower cut. Spend
        // each pair of saved triangles on a curved blade next to it.
        let clipped = cut && i % 4 >= 2;
        let (length, width, lean, arch, steps) = if cut {
            let regrowth = i % 4 == 0;
            let bowed = i % 4 == 1 || i % 8 == 2;
            (
                height
                    * vigour
                    * if regrowth {
                        rng.range(0.47, 0.92)
                    } else {
                        rng.range(0.81, 1.13)
                    },
                rng.range(0.0023, 0.0038) * fat,
                rng.range(0.02, 0.47),
                if bowed {
                    rng.range(0.43, 1.23)
                } else {
                    rng.range(0.0, 0.39)
                },
                if bowed { 2 } else { 1 },
            )
        } else {
            let tall = rng.range(0.4, 1.0) * vigour;
            (
                height * tall,
                height * if coarse { 0.03 } else { 0.016 } * (0.6 + 0.6 * tall) * fat,
                rng.range(0.05, 0.4),
                rng.range(0.3, 1.5) * tall,
                [4, 3, 2, 1][p.lod.min(3)],
            )
        };
        blade(
            &mut soup,
            Vec3::new(d.x, 0.0, d.y),
            out,
            length,
            width.max(0.002).min(length * (0.13 + 0.07 * fat)),
            lean,
            arch,
            steps,
            Some(Shoot {
                twist: rng.range(-0.95, 0.95),
                // Keep the original sample order for the bearing and
                // placement of every following shoot, even for regrowth.
                cut: if clipped {
                    let width = rng.range(0.32, 0.64);
                    if i % 8 >= 6 { width } else { 0.0 }
                } else {
                    0.0
                },
            }),
            colour,
        );
    }
    if !cut && p.lod <= 2 {
        // Seed heads stand above the leaves on thin stalks.
        let heads = if coarse { 2 } else { 3 };
        for _ in 0..heads {
            let d = rng.in_disc() * (radius * 0.8);
            let turn = rng.f32() * TAU;
            let tilt = Vec3::new(cos(turn), 0.0, sin(turn)) * rng.range(0.03, 0.22);
            let straw = p.color2.lerp(Vec3::new(0.3, 0.26, 0.13), 0.6) * rng.range(0.85, 1.2);
            let base = Vec3::new(d.x, 0.0, d.y);
            let top = base + (Vec3::Y + tilt).normalize() * (height * rng.range(1.0, 1.35));
            let side = Vec3::Y.cross(tilt).normalize_or(Vec3::X) * (height * 0.006 * fat);
            if coarse {
                // A slender culm widens just beneath the grain and tapers
                // to one point. Shared vertices keep the ear attached when
                // the tip bows in the wind, even at a grazing angle.
                let mut row = |t: f32, width: f32, light: f32| {
                    let p = base.lerp(top, t);
                    let half = side * width;
                    let pigment = straw * light;
                    (soup.point(p - half, pigment, t), soup.point(p + half, pigment, t))
                };
                let (a, b) = row(0.0, 0.8, 0.35);
                let (c, d) = row(0.84, 0.52, 0.52);
                let (e, f) = row(0.9, 1.33, 0.8);
                let tip = soup.point(top, straw, 1.0);
                soup.quad(a, b, d, c);
                soup.quad(c, d, f, e);
                soup.tri(e, f, tip);
                continue;
            }
            let (a, b) = (
                soup.point(base - side, straw * 0.8, 0.0),
                soup.point(base + side, straw * 0.8, 0.0),
            );
            let c = soup.point(top, straw, 1.0);
            soup.tri(a, b, c);
            // The head: a few awned spikelets.
            for k in 0..3 {
                let spin = Quat::from_axis_angle(Vec3::Y, k as f32 * 2.1 + turn);
                let lean = spin * Vec3::new(0.35, 1.0, 0.0).normalize();
                let wide = spin * Vec3::Z * (height * 0.018 * fat);
                let low = top - Vec3::Y * (height * 0.12);
                let (a, b) = (soup.point(low - wide, straw, 0.9), soup.point(low + wide, straw, 0.9));
                let c = soup.point(low + lean * (height * 0.15), straw * 1.15, 1.0);
                soup.tri(a, b, c);
            }
        }
    }
    soup
}

fn flowers(rng: &mut Rng, p: &CoverParams, height: f32, variant: usize) -> Soup {
    let mut soup = Soup::default();
    // White, yellow, violet and red, like daisies, buttercups, knapweed and poppies.
    let palette = [
        (Vec3::new(0.9, 0.9, 0.85), Vec3::new(0.85, 0.6, 0.05), 9),
        (Vec3::new(0.9, 0.7, 0.03), Vec3::new(0.7, 0.5, 0.02), 5),
        (Vec3::new(0.35, 0.12, 0.55), Vec3::new(0.2, 0.06, 0.3), 12),
        (Vec3::new(0.75, 0.04, 0.03), Vec3::new(0.02, 0.02, 0.02), 4),
    ];
    let (petal, eye, petals) = palette[variant % palette.len()];
    let stems = if p.lod >= 2 { 3 } else { 7 };
    let green = p.color * 1.1;
    for _ in 0..stems {
        let d = rng.in_disc() * 0.2;
        let base = Vec3::new(d.x, 0.0, d.y);
        let turn = rng.f32() * TAU;
        let tilt = Vec3::new(cos(turn), 0.0, sin(turn)) * rng.range(0.0, 0.3);
        let top = base + (Vec3::Y + tilt).normalize() * (height * rng.range(0.55, 1.0));
        if p.lod == 0 {
            stem(&mut soup, base, top, 0.0022, green, (0.0, 0.9));
        } else {
            let side = Vec3::new(-tilt.z, 0.0, tilt.x).normalize_or(Vec3::X) * 0.004;
            let (a, b) = (soup.point(base - side, green, 0.0), soup.point(base + side, green, 0.0));
            let c = soup.point(top, green, 0.9);
            soup.tri(a, b, c);
        }
        // A few leaves low on the stem.
        for k in 0..if p.lod == 0 { 3 } else { 1 } {
            let a = turn + k as f32 * 2.3;
            blade(
                &mut soup,
                base.lerp(top, 0.1 + 0.12 * k as f32),
                Vec3::new(cos(a), 0.0, sin(a)),
                height * 0.3,
                height * 0.05,
                0.7,
                0.8,
                2,
                None,
                green,
            );
        }
        // The flower faces the sky, tipped a little.
        let face = (Vec3::Y + tilt * 1.5).normalize();
        let x = face.any_orthonormal_vector();
        let y = face.cross(x);
        let size = height * rng.range(0.05, 0.085) * if p.lod >= 2 { 1.6 } else { 1.0 };
        let centre = soup.point(top, eye, 1.0);
        let count = if p.lod >= 2 { 4 } else { petals };
        let cup = if petals <= 5 { 0.45 } else { 0.1 };
        for k in 0..count {
            let a = k as f32 / count as f32 * TAU;
            let half = PI / count as f32 * 0.85;
            let dir = |a: f32, r: f32| top + (x * cos(a) + y * sin(a)) * (size * r) + face * (size * r * cup);
            let (l, r) = (
                soup.point(dir(a - half, 0.75), petal, 1.0),
                soup.point(dir(a + half, 0.75), petal, 1.0),
            );
            let tip = soup.point(dir(a, 1.0), petal * 0.95, 1.0);
            soup.tri(centre, l, r);
            soup.tri(l, tip, r);
        }
    }
    soup
}

fn litter(rng: &mut Rng, p: &CoverParams) -> Soup {
    let mut soup = Soup::default();
    let count = [44, 28, 12, 5][p.lod.min(3)];
    let grow = [1.0, 1.25, 1.9, 3.0][p.lod.min(3)];
    for _ in 0..count {
        let d = rng.in_disc() * 0.45;
        let turn = rng.f32() * TAU;
        let along = Vec3::new(cos(turn), rng.range(-0.15, 0.3), sin(turn)).normalize();
        let side = Vec3::Y.cross(along).normalize_or(Vec3::X);
        let up = along.cross(side);
        let length = rng.range(0.05, 0.1) * grow;
        let width = length * rng.range(0.45, 0.65);
        // Browns, with the odd yellow or red leaf not long down.
        let fresh = pow(rng.f32(), 4.0);
        let colour =
            p.color.lerp(p.color2, rng.f32()) * rng.range(0.6, 1.2) * Vec3::new(1.0 + fresh, 1.0 + 0.5 * fresh, 1.0);
        let base = Vec3::new(d.x, rng.range(0.004, 0.03), d.y);
        let curl = rng.range(-0.3, 0.5) * length;
        let a = soup.point(base, colour * 0.8, 0.0);
        let l = soup.point(
            base + along * (length * 0.5) - side * (width * 0.5) + up * curl * 0.5,
            colour,
            0.0,
        );
        let r = soup.point(
            base + along * (length * 0.55) + side * (width * 0.5) + up * curl * 0.4,
            colour,
            0.0,
        );
        let tip = soup.point(base + along * length + up * curl, colour * 1.1, 0.0);
        soup.tri(a, r, l);
        soup.tri(l, r, tip);
    }
    if p.lod <= 1 {
        for _ in 0..5 {
            let d = rng.in_disc() * 0.4;
            let turn = rng.f32() * TAU;
            let a = Vec3::new(d.x, 0.006, d.y);
            let b = a + Vec3::new(cos(turn), rng.range(0.0, 0.12), sin(turn)) * rng.range(0.1, 0.32);
            let bark = Vec3::new(0.11, 0.085, 0.06) * rng.range(0.7, 1.3);
            stem(&mut soup, a, b, rng.range(0.002, 0.006), bark, (0.0, 0.0));
        }
    }
    soup
}

fn moss(rng: &mut Rng, p: &CoverParams, seed: u32) -> Soup {
    let mut soup = Soup::default();
    let (columns, rows) = [(14, 5), (10, 4), (7, 3), (5, 2)][p.lod.min(3)];
    for cushion in 0..rng.below(3) + 2 {
        let d = rng.in_disc() * 0.2;
        let centre = Vec3::new(d.x, 0.0, d.y);
        let radius = rng.range(0.07, 0.2);
        let tall = radius * rng.range(0.25, 0.5);
        let tone = rng.range(0.7, 1.25);
        let bump = |p: Vec3| value2(Vec2::new(p.x, p.z) * 60.0, seed + cushion) - 0.5;
        let top = soup.point(centre + Vec3::Y * tall, p.color2 * tone, 0.0);
        let mut previous: Vec<u32> = Vec::new();
        for row in 1..=rows {
            let v = row as f32 / rows as f32 * PI * 0.5;
            let ring: Vec<u32> = (0..columns)
                .map(|c| {
                    let a = c as f32 / columns as f32 * TAU;
                    let flat = Vec3::new(cos(a), 0.0, sin(a)) * (radius * sin(v));
                    let at = centre + flat + Vec3::Y * (tall * cos(v));
                    let n = bump(at);
                    let colour = p.color.lerp(p.color2, (0.5 + n * 1.6 + 0.3 * cos(v)).clamp(0.0, 1.0)) * tone;
                    soup.point(
                        at + (flat.normalize_or(Vec3::Y) + Vec3::Y) * (n * radius * 0.16),
                        colour,
                        0.0,
                    )
                })
                .collect();
            for c in 0..columns {
                let n = (c + 1) % columns;
                if previous.is_empty() {
                    soup.tri(top, ring[n], ring[c]);
                } else {
                    soup.quad(previous[c], previous[n], ring[n], ring[c]);
                }
            }
            previous = ring;
        }
    }
    soup
}

fn fern(rng: &mut Rng, p: &CoverParams, height: f32) -> Soup {
    let mut soup = Soup::default();
    let fronds = if p.lod >= 2 { 5 } else { 8 };
    let pairs = [16, 10, 6, 4][p.lod.min(3)];
    let spin = rng.f32() * TAU;
    for f in 0..fronds {
        let turn = spin + f as f32 / fronds as f32 * TAU + rng.range(-0.3, 0.3);
        let out = Vec3::new(cos(turn), 0.0, sin(turn));
        let side = Vec3::Y.cross(out);
        let length = height * rng.range(0.75, 1.15);
        let rise = rng.range(0.5, 1.0);
        let colour = p.color.lerp(p.color2, rng.f32()) * rng.range(0.8, 1.2);
        let mut at = Vec3::ZERO;
        let mut spine = Vec::with_capacity(pairs + 1);
        for i in 0..=pairs {
            let t = i as f32 / pairs as f32;
            let pitch = rise - 1.7 * t * t;
            if i > 0 {
                at += (out * cos(pitch) + Vec3::Y * sin(pitch)) * (length / pairs as f32);
            }
            spine.push((at, (out * cos(pitch) + Vec3::Y * sin(pitch)).normalize(), t));
        }
        for window in spine.windows(2) {
            let ((a, dir, t), (b, _, t2)) = (window[0], window[1]);
            if t < 0.12 {
                // The bare stalk.
                let w = side * 0.004;
                let (p0, p1) = (soup.point(a - w, colour * 0.8, t), soup.point(a + w, colour * 0.8, t));
                let (p2, p3) = (soup.point(b + w, colour * 0.8, t2), soup.point(b - w, colour * 0.8, t2));
                soup.quad(p0, p1, p2, p3);
                continue;
            }
            let reach = length * 0.2 * pow(sin(PI * pow(t, 0.6)), 0.8).max(0.08);
            for sign in [-1.0f32, 1.0] {
                let tip = a + side * (sign * reach) + dir * (reach * 0.35) - Vec3::Y * (reach * 0.2);
                let (p0, p1) = (soup.point(a, colour, t), soup.point(b, colour, t2));
                let p2 = soup.point(tip, colour * 1.12, (t + 0.15).min(1.0));
                if sign > 0.0 {
                    soup.tri(p0, p2, p1);
                } else {
                    soup.tri(p0, p1, p2);
                }
            }
        }
    }
    soup
}

fn reeds(rng: &mut Rng, p: &CoverParams, height: f32) -> Soup {
    let mut soup = Soup::default();
    let stems = [9, 6, 4, 2][p.lod.min(3)];
    let fat = [1.0, 1.3, 2.0, 3.0][p.lod.min(3)];
    for _ in 0..stems {
        let d = rng.in_disc() * 0.22;
        let base = Vec3::new(d.x, 0.0, d.y);
        let turn = rng.f32() * TAU;
        let tilt = Vec3::new(cos(turn), 0.0, sin(turn)) * rng.range(0.02, 0.14);
        let tall = height * rng.range(0.6, 1.0);
        let top = base + (Vec3::Y + tilt).normalize() * tall;
        let green = p.color.lerp(p.color2, pow(rng.f32(), 2.0)) * rng.range(0.8, 1.15);
        if p.lod == 0 {
            stem(&mut soup, base, top, 0.0035, green, (0.0, 0.8));
        } else {
            let side = Vec3::new(-tilt.z, 0.0, tilt.x).normalize_or(Vec3::X) * (0.004 * fat);
            let (a, b) = (soup.point(base - side, green, 0.0), soup.point(base + side, green, 0.0));
            let c = soup.point(top, green, 0.8);
            soup.tri(a, b, c);
        }
        for k in 0..if p.lod >= 2 { 2 } else { 4 } {
            let a = turn + k as f32 * 2.4 + rng.range(-0.4, 0.4);
            blade(
                &mut soup,
                base.lerp(top, 0.08 + 0.17 * k as f32),
                Vec3::new(cos(a), 0.0, sin(a)),
                tall * rng.range(0.45, 0.7),
                0.011 * fat,
                0.18,
                rng.range(0.3, 0.9),
                [4, 3, 2, 1][p.lod.min(3)],
                None,
                green,
            );
        }
        if rng.chance(0.55) {
            // A soft brown plume.
            let straw = Vec3::new(0.3, 0.2, 0.11) * rng.range(0.7, 1.2);
            for k in 0..3 {
                let spin = Quat::from_axis_angle(Vec3::Y, k as f32 * 2.1);
                let wide = spin * Vec3::X * (0.012 * fat);
                let (a, b) = (soup.point(top - wide, straw, 0.9), soup.point(top + wide, straw, 0.9));
                let c = soup.point(
                    top + (Vec3::Y + tilt * 3.0).normalize() * (tall * 0.12),
                    straw * 1.2,
                    1.0,
                );
                soup.tri(a, b, c);
            }
        }
    }
    soup
}

/// Clump prototypes of a kind, each with its share of the copies.
fn clumps(p: &CoverParams, kind: &str, material: &Material, out: &mut Vec<(Arc<Geometry>, f32, f32)>, share: f32) {
    let h = |own: f32| if p.height > 0.0 { p.height } else { own };
    let mut add = |soup: Soup, footprint: f32, share: f32| {
        let normals = matches!(kind, "turf" | "rough" | "meadow").then(|| rolled_normals(&soup));
        let mut geo = soup.into_geometry(&material.name);
        // Mark the prototype itself so packing and transforming its placements
        // preserves the distinction between cut grass and taller herbs. The
        // point count invalidates the marker if several meshes are baked into one.
        if matches!(p.kind.as_str(), "turf" | "rough") {
            let count = geo.num_points() as i32;
            geo.attribs_mut(AttribClass::Detail)
                .set("grass_blade_points", vec![count])
                .expect("one point count per clump");
        }
        if let Some(normals) = normals {
            geo.points_mut()
                .set(names::N, normals)
                .expect("one normal per blade point");
        }
        geo.materials.insert(material.name.clone(), Arc::new(material.clone()));
        out.push((Arc::new(geo), footprint, share));
    };
    let variants = if p.lod >= 2 { 2 } else { 4 };
    for v in 0..variants {
        let mut rng = Rng::new(p.seed as u64 * 977 + v as u64 * 31 + kind.len() as u64 * 7919);
        let part = share / variants as f32;
        match kind {
            "turf" => add(grass(&mut rng, p, h(0.035), 0.22, 300, true, false), 0.22, part),
            "rough" => add(grass(&mut rng, p, h(0.3), 0.3, 80, false, true), 0.3, part),
            "wildflowers" => add(flowers(&mut rng, p, h(0.38), v), 0.25, part),
            "litter" => add(litter(&mut rng, p), 0.45, part),
            "moss" => add(moss(&mut rng, p, p.seed + v as u32), 0.25, part),
            "ferns" => add(fern(&mut rng, p, h(0.55)), 0.5, part),
            "reeds" => add(reeds(&mut rng, p, h(1.2)), 0.25, part),
            _ => add(grass(&mut rng, p, h(0.42), 0.3, 170, false, false), 0.3, part),
        }
    }
}

/// Clumps for each square metre at density 1, by kind.
fn base_density(kind: &str) -> f32 {
    match kind {
        "turf" => 42.0,
        "rough" => 7.0,
        "wildflowers" => 2.2,
        "litter" => 8.0,
        "moss" => 1.6,
        "ferns" => 0.45,
        "reeds" => 3.0,
        "forest_floor" => 9.0,
        _ => 9.0,
    }
}

/// Scatters instanced clumps of ground cover over a surface.
pub fn ground_cover(surface: Option<&Geometry>, p: &CoverParams) -> Result<Geometry, String> {
    let grass = matches!(p.kind.as_str(), "turf" | "rough");
    let mut leaf = leaf_material(Vec3::ONE, 0.3);
    if grass {
        leaf.roughness = 0.65;
        leaf.ior = 1.39;
        leaf.subsurface_color = Vec3::new(0.84, 1.0, 0.49);
    }
    let blade_material = named_by_content(&p.prefix, "blade", leaf);
    let litter_material = named_by_content(
        &p.prefix,
        "litter",
        Material {
            base_color: Vec3::ONE,
            roughness: 0.85,
            double_sided: true,
            ..Default::default()
        },
    );
    let green = (Vec3::new(0.035, 0.095, 0.022), Vec3::new(0.09, 0.15, 0.045));
    let with = |color: Vec3, color2: Vec3| CoverParams {
        color: color * p.tint,
        color2: color2 * p.tint,
        ..p.clone()
    };
    let mut prototypes: Vec<(Arc<Geometry>, f32, f32)> = Vec::new();
    match p.kind.as_str() {
        "forest_floor" => {
            let brown = with(Vec3::new(0.075, 0.048, 0.028), Vec3::new(0.17, 0.11, 0.05));
            clumps(&brown, "litter", &litter_material, &mut prototypes, 0.74);
            let mossy = with(Vec3::new(0.02, 0.05, 0.012), Vec3::new(0.06, 0.11, 0.02));
            clumps(&mossy, "moss", &litter_material, &mut prototypes, 0.08);
            clumps(&with(green.0, green.1), "ferns", &blade_material, &mut prototypes, 0.06);
            clumps(
                &with(green.0, green.1 * 1.2),
                "rough",
                &blade_material,
                &mut prototypes,
                0.12,
            );
        }
        "meadow" => {
            let grass = with(Vec3::new(0.04, 0.105, 0.025), Vec3::new(0.13, 0.17, 0.06));
            clumps(
                &grass,
                "meadow",
                &blade_material,
                &mut prototypes,
                1.0 - p.flowers.clamp(0.0, 1.0),
            );
            if p.flowers > 0.0 {
                clumps(
                    &with(green.0, green.1),
                    "wildflowers",
                    &blade_material,
                    &mut prototypes,
                    p.flowers.clamp(0.0, 1.0),
                );
            }
        }
        "turf" => clumps(
            &with(Vec3::new(0.03, 0.1, 0.022), Vec3::new(0.07, 0.15, 0.04)),
            "turf",
            &blade_material,
            &mut prototypes,
            1.0,
        ),
        "rough" => clumps(
            &with(Vec3::new(0.04, 0.1, 0.025), Vec3::new(0.14, 0.16, 0.06)),
            "rough",
            &blade_material,
            &mut prototypes,
            1.0,
        ),
        "litter" => clumps(
            &with(Vec3::new(0.075, 0.048, 0.028), Vec3::new(0.17, 0.11, 0.05)),
            "litter",
            &litter_material,
            &mut prototypes,
            1.0,
        ),
        "moss" => clumps(
            &with(Vec3::new(0.02, 0.05, 0.012), Vec3::new(0.06, 0.11, 0.02)),
            "moss",
            &litter_material,
            &mut prototypes,
            1.0,
        ),
        "reeds" => clumps(
            &with(Vec3::new(0.06, 0.12, 0.03), Vec3::new(0.2, 0.2, 0.09)),
            "reeds",
            &blade_material,
            &mut prototypes,
            1.0,
        ),
        kind => clumps(&with(green.0, green.1), kind, &blade_material, &mut prototypes, 1.0),
    }

    // The ground to cover, as triangles.
    let flat;
    let surface = match surface {
        Some(surface) => surface,
        None => {
            let half = p.size * 0.5;
            let mut square = Geometry::from_points(vec![
                Vec3::new(-half, 0.0, -half),
                Vec3::new(-half, 0.0, half),
                Vec3::new(half, 0.0, half),
                Vec3::new(half, 0.0, -half),
            ]);
            square.add_polygon(&[0, 1, 2, 3]);
            flat = square;
            &flat
        }
    };
    let positions = surface.positions();
    // Optional point scale along the local up axis. A cut edge can lose height
    // gradually and independently of the number of clumps left by the mask.
    let cover_height = surface.points().get::<f32>("cover_height");
    let mask = (!p.mask.is_empty())
        .then(|| {
            surface
                .points()
                .get::<f32>(&p.mask)
                .ok_or_else(|| format!("the surface has no number attribute `{}` on its points", p.mask))
        })
        .transpose()?;
    // Keep the authored blade palette, but carry the lawn's local colour
    // variation through the blades. The mask keeps sand, paths and water out
    // of the reference tone. A flat paint layer leaves the tint alone.
    let lawn = surface
        .points()
        .get::<Vec3>(names::CD)
        .filter(|_| grass)
        .map(|colours| {
            let mut sum = Vec3::ZERO;
            let mut total = 0.0;
            for (i, &colour) in colours.iter().enumerate() {
                let weight = mask.map_or(1.0, |m| m[i].clamp(0.0, 1.0));
                sum += (colour - colours[0]) * weight;
                total += weight;
            }
            let mean = colours.first().copied().unwrap_or_default() + sum / total.max(1e-6);
            (colours, mean)
        });
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut total = 0.0f64;
    let mut cumulative: Vec<f64> = Vec::new();
    for prim in 0..surface.num_prims() {
        if surface.prim_kind(prim) != PrimKind::Polygon {
            continue;
        }
        let points = surface.prim_points(prim);
        for k in 1..points.len().saturating_sub(1) {
            let t = [points[0], points[k], points[k + 1]];
            let [a, b, c] = t.map(|i| positions[i as usize]);
            let area = 0.5 * (b - a).cross(c - a).length() as f64;
            if area > 0.0 {
                total += area;
                triangles.push(t);
                cumulative.push(total);
            }
        }
    }
    let mut geo = Geometry::new();
    if triangles.is_empty() {
        return Ok(geo);
    }
    let per_metre = base_density(&p.kind) * p.density.max(0.0);
    let count = ((total * per_metre as f64) as usize).min(p.limit);
    let ids: Vec<u32> = prototypes
        .iter()
        .map(|(g, _, _)| geo.instances.add_prototype(g.clone()))
        .collect();
    let shares: Vec<f32> = prototypes
        .iter()
        .scan(0.0, |sum, (_, _, share)| {
            *sum += share;
            Some(*sum)
        })
        .collect();
    let whole = *shares.last().expect("there are prototypes");
    let (mut placed, mut tints, mut numbers) = (Vec::new(), Vec::new(), Vec::new());
    let area_per_clump = total / count.max(1) as f64;
    let mut cell = 0;
    for i in 0..count as u32 {
        let r = |k: u32| rand01(p.seed ^ 0xc0fe, i.wrapping_mul(8).wrapping_add(k));
        // Stratify neighbouring triangles on lawns. This keeps accidental
        // gaps smaller than the authored patches without a spatial hash.
        let (index, u, v) = if grass {
            // The samples are ordered by area. Walk the surface once.
            let pick = (i as f64 + r(0) as f64) * area_per_clump;
            while cell + 1 < triangles.len() && cumulative[cell] < pick {
                cell += 1;
            }
            // Equally spaced areas fan out from the first corner. The second
            // coordinate advances by the golden ratio, with a different offset
            // on each face and enough jitter to break up any repeating rows.
            let start = if cell == 0 { 0.0 } else { cumulative[cell - 1] };
            let area = (cumulative[cell] - start).max(f64::EPSILON);
            let span = ((pick - start) / area).clamp(0.0, 1.0).sqrt() as f32;
            let lane = unit_f32(i.wrapping_mul(0x9e37_79b9));
            let u = span * (lane + rand01(p.seed, cell as u32) + 0.14 * r(1)).fract();
            (cell, u, span - u)
        } else {
            let pick = r(0) as f64 * total;
            let index = cumulative.partition_point(|&c| c < pick).min(triangles.len() - 1);
            let (u, v) = (r(1), r(2));
            if u + v > 1.0 {
                (index, 1.0 - u, 1.0 - v)
            } else {
                (index, u, v)
            }
        };
        let t = triangles[index];
        let sample = |values: &[f32]| {
            let [a, b, c] = t.map(|i| values[i as usize]);
            a + (b - a) * u + (c - a) * v
        };
        let allowed = mask.map_or(1.0, sample).clamp(0.0, 1.0);
        let roll = r(3);
        if roll >= allowed {
            continue;
        }
        let height = cover_height.map_or(1.0, sample).max(0.0);
        if height == 0.0 {
            continue;
        }
        let [a, b, c] = t.map(|i| positions[i as usize]);
        let at = a + (b - a) * u + (c - a) * v;
        let mut normal = (b - a).cross(c - a).normalize_or(Vec3::Y);
        if normal.y < 0.0 {
            normal = -normal;
        }
        if normal.y < 0.45 {
            continue;
        }
        let patch = value2(Vec2::new(at.x, at.z) / p.patch_size.max(0.05), p.seed ^ 0x9a7c);
        if p.patchiness > 0.0 && roll >= allowed * (1.0 - p.patchiness * (1.0 - smoothstep(0.38, 0.62, patch))) {
            continue;
        }
        let choice = shares.partition_point(|&s| s < r(4) * whole).min(ids.len() - 1);
        // Short blades on a slope need their entire footprint against the soil.
        let upright = if grass {
            normal
        } else {
            Vec3::Y.lerp(normal, 0.7).normalize()
        };
        let tilt = Quat::from_rotation_arc(Vec3::Y, upright);
        let turn = Quat::from_rotation_y(r(5) * TAU);
        // Cover grows taller in some patches than others.
        let size = (0.85 + 0.3 * r(6)) * (0.85 + 0.3 * patch);
        placed.push((
            ids[choice],
            Mat4::from_scale_rotation_translation(
                Vec3::new(size, size * height * (0.9 + 0.2 * r(7)), size),
                tilt * turn,
                at,
            ),
        ));
        let tone = 0.85 + 0.3 * patch;
        let mut tint = Vec3::new(tone * (0.95 + 0.1 * r(7)), tone, tone * (0.9 + 0.2 * r(6)));
        if let Some((colours, mean)) = lawn {
            let [a, b, c] = t.map(|i| colours[i as usize]);
            let local = a + (b - a) * u + (c - a) * v;
            let contrast = (local - mean) / mean.max(Vec3::splat(0.02));
            tint *= Vec3::ONE + 0.67 * contrast.clamp(Vec3::splat(-0.6), Vec3::splat(0.8));
        }
        tints.push(tint);
        numbers.push(i as i32);
    }
    geo.instances.extend(placed);
    if !numbers.is_empty() {
        geo.instances.attribs.set(names::CD, tints).expect("one tint per clump");
        geo.instances.attribs.set(names::ID, numbers).expect("one id per clump");
    }
    let detail = geo.attribs_mut(AttribClass::Detail);
    detail.set("cover_area", vec![total as f32]).expect("one value");
    Ok(geo)
}

#[cfg(test)]
mod tests {
    use crate::testing::cook_geometry;
    use wurld_core::{AttribClass, Vec3, names};

    #[test]
    fn mown_grass_keeps_the_lawns_colour_variation_and_placement() {
        let lawn = |red: &str| {
            cook_geometry(&format!(
                r#"{{
                    "soil": {{"type":"grid","params":{{"size":[4,0,4],"columns":3,"rows":3}}}},
                    "paint": {{"type":"wrangle","inputs":{{"in":"soil"}},
                        "params":{{"code":"@Cd = vec3({red}, 0.2, 0.1);"}}}},
                    "out": {{"type":"ground_cover","inputs":{{"surface":"paint"}},"params":{{"kind":"turf"}}}}
                }}"#
            ))
        };
        let flat = lawn("0.5");
        let striped = lawn("0.5 + 0.2 * @P.x");
        assert_eq!(flat.instances.transforms(), striped.instances.transforms());
        let a = flat.instances.attribs.get::<Vec3>(names::CD).unwrap();
        let b = striped.instances.attribs.get::<Vec3>(names::CD).unwrap();
        assert!(a.len() > 100);
        for ((a, b), transform) in a.iter().zip(b).zip(flat.instances.transforms()) {
            assert_eq!((a.y, a.z), (b.y, b.z));
            let x = transform.w_axis.x;
            if x.abs() > 1.0 {
                assert!((b.x - a.x) * x > 0.0);
            }
        }
        for kind in ["rough", "turf", "meadow", "reeds"] {
            let out = cook_geometry(&format!(
                r#"{{"out": {{"type":"ground_cover", "params":{{"kind":"{kind}", "size":2}}}}}}"#
            ));
            for clump in out.instances.prototypes() {
                let count = clump.attribs(AttribClass::Detail).get::<i32>("grass_blade_points");
                assert_eq!(count.is_some(), matches!(kind, "rough" | "turf"));
            }
        }
    }

    #[test]
    fn ground_cover_rolls_and_tapers_blades_within_the_turf_budget() {
        for (lod, budget) in [600, 330, 144, 60].into_iter().enumerate() {
            let geo = cook_geometry(&format!(
                r#"{{"out": {{"type":"ground_cover", "params":{{"kind":"turf", "size":1, "lod":{lod}, "seed":3}}}}}}"#
            ));
            for clump in geo.instances.prototypes() {
                let mesh = clump.tri_mesh();
                assert!(mesh.indices.len() <= budget);
                assert!(mesh.normals.iter().all(|n| (n.length_squared() - 1.0).abs() < 1e-4));
                let colours = clump.points().get::<Vec3>(names::CD).unwrap();
                let normals = clump.points().get::<Vec3>(names::N).unwrap();
                let flex = clump.points().get::<f32>("flex").unwrap();
                let mut regrowth = false;
                let mut cut = false;
                for i in 0..clump.num_prims() {
                    let face = clump.prim_points(i);
                    let a = face[0] as usize;
                    let b = face[1] as usize;
                    let c = face[2] as usize;
                    if flex[a] == 0.0 {
                        assert!(colours[a].y < colours[c].y);
                        assert!(normals[a].dot(normals[b]) < 0.99);
                        regrowth |= face.len() == 3;
                        cut |= face.len() == 4 && flex[c] == 1.0;
                    }
                }
                assert!(regrowth && cut);
            }
        }
    }

    #[test]
    fn rough_seed_heads_taper_from_the_same_vertices_as_the_stem() {
        for lod in 0..=2 {
            let geo = cook_geometry(&format!(
                r#"{{"out": {{"type":"ground_cover", "params":{{"kind":"rough", "size":2, "lod":{lod}}}}}}}"#
            ));
            for clump in geo.instances.prototypes() {
                for stem in (clump.num_prims() - 6..clump.num_prims()).step_by(3) {
                    let base = clump.prim_points(stem);
                    let ear = clump.prim_points(stem + 1);
                    let tip = clump.prim_points(stem + 2);
                    assert_eq!((base.len(), ear.len(), tip.len()), (4, 4, 3));
                    assert_eq!([base[3], base[2]], ear[..2]);
                    assert_eq!([ear[3], ear[2]], tip[..2]);
                    let [a, b, c] = [tip[0], tip[1], tip[2]].map(|i| clump.positions()[i as usize]);
                    assert!(a.distance(b) < 0.4 * (c.y - a.y));
                }
            }
        }
    }

    #[test]
    fn ground_cover_interpolates_height_along_the_slope_normal() {
        let grow = |height: &str| {
            cook_geometry(&format!(
                r#"{{
                    "soil": {{"type":"grid", "params":{{"size":[4,0,4], "columns":3, "rows":3}}}},
                    "slope": {{"type":"wrangle", "inputs":{{"in":"soil"}},
                        "params":{{"code":"@P.y = 0.2 * @P.x; @cover_height = {height};"}}}},
                    "out": {{"type":"ground_cover", "inputs":{{"surface":"slope"}}, "params":{{"kind":"turf"}}}}
                }}"#
            ))
        };
        let plain = grow("1.0");
        let ramp = grow("1.25 + 0.2 * @P.x");
        assert!(grow("0.0").instances.is_empty());
        assert!(!plain.instances.is_empty());
        assert_eq!(plain.instances.len(), ramp.instances.len());
        for (a, b) in plain.instances.transforms().iter().zip(ramp.instances.transforms()) {
            assert_eq!(a.w_axis, b.w_axis);
            assert_eq!(a.x_axis, b.x_axis);
            assert!((a.y_axis.x + 0.2 * a.y_axis.y).abs() < 1e-5);
            let factor = 1.25 + 0.2 * a.w_axis.x;
            assert!((a.y_axis * factor - b.y_axis).length() < 1e-5);
        }
    }
}
