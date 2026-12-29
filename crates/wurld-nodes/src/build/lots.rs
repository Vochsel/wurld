//! Buildings from footprints and rules: a row of terraces with iron lace,
//! shops under a street awning, a weatherboard cottage, a block of walk-up
//! flats, a corner pub, a brick warehouse, a tin shed. Each stands on the
//! outline it is given, with its front on the edge nearest a road.
//!
//! A building is drawn in its own frame, `s` along its front and `q` back
//! from it, and placed as one packed instance, so that boards, bricks and
//! tiles follow its walls whichever way the street runs.

use super::joinery::{Hole, Kit, Run, inset, v3};
use super::venue::{chimney, hip};
use std::sync::Arc;
use wurld_core::math::atan2;
use wurld_core::{Geometry, HeightField, Mat4, PrimKind, TilePlane, Vec2, Vec3, hash};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

pub const STYLES: [&str; 8] = ["auto", "terrace", "shop", "house", "walkup", "pub", "warehouse", "shed"];

/// One building to make.
pub struct Lot {
    /// The outline in the building's frame: anticlockwise, its front edge from (0, 0) along +s.
    pub outline: Vec<Vec2>,
    pub height: f32,
    pub seed: u32,
    /// Metres of open ground in front, to the kerb.
    pub setback: f32,
    /// Whether the right-hand side (high s) faces a street too.
    pub corner: bool,
    /// Which edge of the outline that second street front is: 1 unless the outline has more corners than four.
    pub side: usize,
    pub name: String,
    /// How far the walls go down below the floor, for sloping ground.
    pub footing: f32,
}

struct Look {
    wall: String,
    trim: &'static str,
    roof: String,
    door: &'static str,
}

fn pick<'a>(list: &[&'a str], seed: u32, salt: u32) -> &'a str {
    list[(hash::rand01(seed, salt) * list.len() as f32) as usize % list.len()]
}

const GLASS: &str = "#0b1015|glaze";
const LIT: &str = "#ffc27a|glow";
const BLIND: &str = "#d8d2c0";
const IRON: &str = "#1b1d1f|steel";
const LACE: &str = "#e9e6dc|lace";

impl Lot {
    fn bounds(&self) -> (Vec2, Vec2) {
        let lo = self.outline.iter().copied().reduce(Vec2::min).unwrap_or(Vec2::ZERO);
        let hi = self.outline.iter().copied().reduce(Vec2::max).unwrap_or(Vec2::ONE);
        (lo, hi)
    }

    fn frontage(&self) -> f32 {
        self.outline[1].x - self.outline[0].x
    }

    fn area(&self) -> f32 {
        let n = self.outline.len();
        (0..n)
            .map(|i| self.outline[i].perp_dot(self.outline[(i + 1) % n]))
            .sum::<f32>()
            * 0.5
    }

    fn rand(&self, salt: u32) -> f32 {
        hash::rand01(self.seed, salt)
    }

    /// The style the rules choose for this lot.
    pub fn choose(&self, main_road: bool) -> &'static str {
        let (lo, hi) = self.bounds();
        let (front, depth, area) = (self.frontage(), hi.y - lo.y, self.area());
        if area < 28.0 {
            "shed"
        } else if area > 900.0 {
            "warehouse"
        } else if main_road && self.setback < 7.0 {
            if self.corner && front > 9.0 && self.height > 6.5 && self.rand(90) < 0.5 {
                "pub"
            } else {
                "shop"
            }
        } else if self.height > 9.5 && front > 9.0 {
            "walkup"
        } else if self.height >= 6.0 && (front < 8.5 || depth > front * 1.3) {
            "terrace"
        } else if area > 420.0 {
            "walkup"
        } else {
            "house"
        }
    }
}

/// A window in a city building: a dark pane by day, and at night some are lit behind a blind.
#[allow(clippy::too_many_arguments)]
fn window(kit: &mut Kit, run: &Run, h: &Hole, cols: usize, rows: usize, lot: &Lot, salt: u32, frame: &str, sill: &str) {
    let lit = kit.glow > 0.0 && lot.rand(1000 + salt) < 0.4;
    kit.sash(
        run,
        h,
        cols,
        rows,
        0.09,
        frame,
        if lit {
            LIT
        } else if lot.rand(2000 + salt) < 0.3 {
            BLIND
        } else {
            GLASS
        },
        Some(sill),
    );
}

/// Evenly spaced openings along a wall: `n` of them `w` wide between `x0` and `x1`.
fn spaced(x0: f32, x1: f32, n: usize, w: f32, sill: f32, head: f32) -> Vec<Hole> {
    (0..n)
        .map(|i| {
            let c = x0 + (x1 - x0) * (i as f32 + 0.5) / n as f32;
            Hole::rect(c - w * 0.5, c + w * 0.5, sill, head)
        })
        .collect()
}

/// All the walls of an outline, with the openings each edge is given.
fn walls(kit: &mut Kit, outline: &[Vec2], y: (f32, f32), holes: &[Vec<Hole>], outer: &str, inner: &str) {
    let n = outline.len();
    for i in 0..n {
        let run = Run::new(outline[i], outline[(i + 1) % n]);
        kit.wall(&run, (0.0, run.len), y, 0.22, &holes[i], outer, inner);
    }
}

/// A gabled roof over a rectangle, its ridge along s, with the gable ends filled.
fn gable(kit: &mut Kit, lo: Vec2, hi: Vec2, y: f32, pitch: f32, roof: &str, wall: &str) {
    let half = (hi.y - lo.y) * 0.5;
    let rise = half * pitch;
    let (r0, r1) = (
        v3(Vec2::new(lo.x, lo.y + half), y + rise),
        v3(Vec2::new(hi.x, lo.y + half), y + rise),
    );
    let c = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)].map(|p| v3(p, y));
    kit.ink(roof, TilePlane::Xz);
    kit.mesh.quad_p(c[0], c[1], r1, r0);
    kit.mesh.quad_p(c[2], c[3], r0, r1);
    // Undersides, so the eaves are not see-through.
    kit.mesh.quad_p(c[1], c[0], r0, r1);
    kit.mesh.quad_p(c[3], c[2], r1, r0);
    kit.ink(wall, TilePlane::Zy);
    kit.mesh.tri_p(c[1], c[2], r1);
    kit.mesh.tri_p(c[3], c[0], r0);
    kit.mesh.tri_p(c[2], c[1], r1);
    kit.mesh.tri_p(c[0], c[3], r0);
}

/// A flat roof behind a parapet: the walls go up past it and are capped.
fn parapet(kit: &mut Kit, outline: &[Vec2], roof_y: f32, top: f32, wall: &str, cap: &str) {
    kit.level(&inset(outline, 0.2), roof_y, false, "#6a6d6e|iron");
    let n = outline.len();
    for i in 0..n {
        let run = Run::new(outline[i], outline[(i + 1) % n]);
        kit.piece(
            &run,
            run.len * 0.5,
            roof_y - 0.3,
            run.len,
            top - roof_y + 0.3,
            0.0,
            -0.22,
            wall,
        );
        kit.piece(&run, run.len * 0.5, top, run.len + 0.1, 0.07, 0.05, -0.27, cap);
    }
}

/// Words for shop awnings: plain trades, nobody's brand.
const TRADES: [&str; 16] = [
    "FRUIT & VEG",
    "BOOKS",
    "CHEMIST",
    "BAKERY",
    "MILK BAR",
    "HARDWARE",
    "RECORDS",
    "BARBER",
    "LAUNDRY",
    "NEWSAGENT",
    "TAILOR",
    "BUTCHER",
    "FLOWERS",
    "CAFE",
    "SHOE REPAIRS",
    "FISH & CHIPS",
];

#[allow(clippy::too_many_lines, clippy::needless_range_loop)]
pub fn build_lot(kit: &mut Kit, lot: &Lot, style: &str) {
    let (lo, hi) = lot.bounds();
    let (front, depth) = (lot.frontage(), hi.y - lo.y);
    let n = lot.outline.len();
    let base = -lot.footing;
    let run0 = Run::new(lot.outline[0], lot.outline[1]);
    let back = (2..n).max_by(|&a, &b| {
        let mid = |i: usize| (lot.outline[i].y + lot.outline[(i + 1) % n].y) * 0.5;
        mid(a).total_cmp(&mid(b))
    });
    let mut holes: Vec<Vec<Hole>> = vec![Vec::new(); n];
    let edge = |i: usize| Run::new(lot.outline[i], lot.outline[(i + 1) % n]);
    let inner = "#b9b3a4";
    match style {
        "terrace" | "house" => {
            let two = style == "terrace" && lot.height >= 5.5;
            let weatherboard = style == "house" && lot.rand(1) < 0.6;
            let look = Look {
                wall: if weatherboard {
                    format!(
                        "{}|weatherboard",
                        pick(
                            &[
                                "#e6dfc8", "#cfd8c4", "#c9d3d8", "#e8cfc0", "#f0eee6", "#bfc9b0", "#d9c8a0"
                            ],
                            lot.seed,
                            2
                        )
                    )
                } else if style == "house" {
                    format!(
                        "{}|brick",
                        pick(&["#8a4a3a", "#9a5a40", "#7a4436", "#a0694a"], lot.seed, 2)
                    )
                } else {
                    pick(
                        &[
                            "#d9cdb4", "#c9b8a0", "#e2ddd0", "#b8a890", "#cfc0b0", "#a9b3a0", "#d8b8a0", "#e8e0c8",
                        ],
                        lot.seed,
                        2,
                    )
                    .to_owned()
                },
                trim: pick(&["#f1eee4", "#e9e6dc", "#2a3a2c", "#3a2420", "#f4f1e8"], lot.seed, 3),
                roof: format!(
                    "{}|iron",
                    pick(&["#8a8d8c", "#7a3b30", "#5e6a5c", "#9a9c98", "#6a3a32"], lot.seed, 4)
                ),
                door: pick(
                    &[
                        "#3a1f1a|wood",
                        "#1f3a2c|wood",
                        "#22303f|wood",
                        "#5a1d1a|wood",
                        "#1b1d1f|wood",
                    ],
                    lot.seed,
                    5,
                ),
            };
            let floor_h = if two {
                (lot.height * 0.5).clamp(2.9, 3.5)
            } else {
                lot.height.clamp(3.0, 3.9)
            };
            let eave = if two { floor_h * 2.0 } else { floor_h };
            let verandah = (depth * 0.22).clamp(1.2, 1.9);
            // The front wall stands back by the verandah.
            let mut house = lot.outline.clone();
            house[0].y += verandah;
            house[1].y += verandah;
            let bays = if style == "terrace" {
                (front / 5.2).round().max(1.0) as usize
            } else {
                1
            };
            let bw = front / bays as f32;
            let x0 = lot.outline[0].x;
            let frun = Run::new(house[0], house[1]);
            for k in 0..bays {
                let b0 = bw * k as f32;
                let salt = k as u32 * 16;
                if style == "terrace" {
                    let flip = (lot.rand(40) < 0.5) == (k % 2 == 0);
                    let (door_x, win_x) = if flip {
                        (bw * 0.24, bw * 0.66)
                    } else {
                        (bw * 0.76, bw * 0.34)
                    };
                    holes[0].push(Hole::rect(b0 + door_x - 0.47, b0 + door_x + 0.47, 0.18, 2.75));
                    holes[0].push(Hole::rect(b0 + win_x - 0.55, b0 + win_x + 0.55, 0.85, 2.6));
                    if two {
                        for c in spaced(b0 + 0.35, b0 + bw - 0.35, 2, 0.95, floor_h + 0.12, floor_h + 2.45) {
                            holes[0].push(c);
                        }
                    }
                } else {
                    holes[0].push(Hole::rect(b0 + bw * 0.5 - 0.47, b0 + bw * 0.5 + 0.47, 0.18, 2.5));
                    let wings = if bw > 9.0 { 2 } else { 1 };
                    for side in [(b0 + 0.4, b0 + bw * 0.5 - 0.8), (b0 + bw * 0.5 + 0.8, b0 + bw - 0.4)] {
                        if side.1 - side.0 > 1.4 {
                            holes[0].extend(spaced(side.0, side.1, wings, 1.1, 0.8, 2.3));
                        }
                    }
                }
                let _ = salt;
            }
            // Side and back windows where the building stands free.
            for i in 1..n {
                let run = edge(i);
                let free = style == "house" || Some(i) == back;
                if free && run.len > 3.5 {
                    let count = (run.len / 4.5).floor().max(1.0) as usize;
                    holes[i] = spaced(0.6, run.len - 0.6, count, 0.95, 0.9, 2.3);
                    if two {
                        holes[i].extend(spaced(0.6, run.len - 0.6, count, 0.95, floor_h + 0.9, floor_h + 2.3));
                    }
                }
            }
            walls(kit, &house, (base, eave), &holes, &look.wall, inner);
            for i in 0..n {
                let run = Run::new(house[i], house[(i + 1) % n]);
                for (j, h) in holes[i].iter().enumerate() {
                    if i == 0 && h.sill < 0.3 {
                        kit.doors(&run, h, 1, 0.08, Some(2.12), None, look.door, GLASS);
                        kit.piece(
                            &run,
                            h.mid(),
                            base,
                            h.width() + 0.3,
                            0.16 - base,
                            0.0,
                            0.32,
                            "#8a8a84|concrete",
                        );
                    } else {
                        window(kit, &run, h, 2, 1, lot, (i * 40 + j) as u32, look.trim, look.trim);
                    }
                }
            }
            let _ = frun;
            // The verandah.
            let post = |kit: &mut Kit, s: f32, y1: f32| {
                kit.block(
                    Vec2::new(s - 0.05, 0.02),
                    Vec2::new(s + 0.05, 0.12),
                    base,
                    y1,
                    look.trim,
                )
            };
            kit.block(
                Vec2::new(x0, 0.0),
                Vec2::new(x0 + front, verandah),
                base,
                0.16,
                "#8a8880|concrete",
            );
            if style == "terrace" {
                for k in 0..=bays {
                    // Party walls come forward as fins.
                    let s = (x0 + bw * k as f32).clamp(x0 + 0.11, x0 + front - 0.11);
                    kit.block(
                        Vec2::new(s - 0.11, -0.02),
                        Vec2::new(s + 0.11, verandah),
                        base,
                        eave + 0.55,
                        &look.wall,
                    );
                    kit.block(
                        Vec2::new(s - 0.15, -0.06),
                        Vec2::new(s + 0.15, 0.2),
                        eave + 0.2,
                        eave + 0.3,
                        look.trim,
                    );
                }
                for k in 0..bays {
                    let (a, b) = (x0 + bw * k as f32 + 0.11, x0 + bw * (k + 1) as f32 - 0.11);
                    let face = Run::new(Vec2::new(a, 0.04), Vec2::new(b, 0.04));
                    let lace = |kit: &mut Kit, y0: f32, y1: f32| {
                        kit.ink(LACE, TilePlane::Xy);
                        kit.mesh.quad_p(
                            face.p(0.0, 0.0, y0),
                            face.p(face.len, 0.0, y0),
                            face.p(face.len, 0.0, y1),
                            face.p(0.0, 0.0, y1),
                        );
                    };
                    if two {
                        // A balcony with a lace balustrade and a frieze under it.
                        kit.block(
                            Vec2::new(a, 0.0),
                            Vec2::new(b, verandah),
                            floor_h - 0.16,
                            floor_h,
                            "#6d655b|boards",
                        );
                        kit.piece(
                            &face,
                            face.len * 0.5,
                            floor_h - 0.2,
                            face.len,
                            0.2,
                            -0.03,
                            0.03,
                            look.trim,
                        );
                        lace(kit, floor_h, floor_h + 0.92);
                        kit.piece(&face, face.len * 0.5, floor_h + 0.92, face.len, 0.05, -0.03, 0.03, IRON);
                        lace(kit, floor_h - 0.55, floor_h - 0.2);
                    }
                    lace(kit, eave - 0.8, eave - 0.42);
                    for s in spaced(a, b, 2, 0.0, 0.0, 0.0) {
                        post(kit, s.a, eave - 0.4);
                    }
                    // A bullnose of corrugated iron over it.
                    kit.ink(&look.roof, TilePlane::Zx);
                    let (w0, w1) = (
                        v3(Vec2::new(a, verandah), eave - 0.05),
                        v3(Vec2::new(b, verandah), eave - 0.05),
                    );
                    let (m0, m1) = (v3(Vec2::new(a, 0.5), eave - 0.26), v3(Vec2::new(b, 0.5), eave - 0.26));
                    let (f0, f1) = (v3(Vec2::new(a, -0.05), eave - 0.5), v3(Vec2::new(b, -0.05), eave - 0.5));
                    for q in [[m0, m1, w1, w0], [f0, f1, m1, m0]] {
                        kit.mesh.quad_p(q[0], q[1], q[2], q[3]);
                        kit.mesh.quad_p(q[1], q[0], q[3], q[2]);
                    }
                }
                // A low wall and iron palisade on the street, if there is a front yard.
                if lot.setback > 2.6 {
                    let q = -(lot.setback - 0.5).min(2.2);
                    let fence = Run::new(Vec2::new(x0, q), Vec2::new(x0 + front, q));
                    kit.piece(&fence, front * 0.5, base, front, 0.45 - base, -0.1, 0.1, &look.wall);
                    kit.ink("#1b1d1f|lace", TilePlane::Xy);
                    kit.mesh.quad_p(
                        fence.p(0.0, 0.0, 0.45),
                        fence.p(front, 0.0, 0.45),
                        fence.p(front, 0.0, 1.15),
                        fence.p(0.0, 0.0, 1.15),
                    );
                    kit.mesh.quad_p(
                        fence.p(front, 0.0, 0.45),
                        fence.p(0.0, 0.0, 0.45),
                        fence.p(0.0, 0.0, 1.15),
                        fence.p(front, 0.0, 1.15),
                    );
                    for k in 0..=bays {
                        let s = bw * k as f32;
                        kit.piece(
                            &fence,
                            s.clamp(0.12, front - 0.12),
                            base,
                            0.24,
                            1.3 - base,
                            -0.12,
                            0.12,
                            &look.wall,
                        );
                    }
                    kit.block(
                        Vec2::new(x0, q),
                        Vec2::new(x0 + front, 0.0),
                        base,
                        -0.02,
                        "#4f5a3a|carpet",
                    );
                }
                gable(
                    kit,
                    Vec2::new(lo.x, verandah - 0.1),
                    Vec2::new(hi.x, hi.y + 0.25),
                    eave,
                    0.5,
                    &look.roof,
                    &look.wall,
                );
                for k in 0..=bays {
                    let s = (x0 + bw * k as f32).clamp(x0 + 0.4, x0 + front - 0.4);
                    if k % 2 == 0 || bays == 1 {
                        chimney(
                            kit,
                            Vec2::new(s, verandah + (hi.y - verandah) * 0.35),
                            0.6,
                            0.9,
                            eave,
                            eave + (hi.y - verandah) * 0.25 + 1.5,
                            &look.wall,
                        );
                    }
                }
            } else {
                // A cottage: the hipped roof comes down over the verandah on timber posts.
                let posts = (front / 2.6).round().max(2.0) as usize;
                for k in 0..=posts {
                    let s = x0 + 0.08 + (front - 0.16) * k as f32 / posts as f32;
                    post(kit, s, eave);
                    if k < posts && (k as f32 + 0.5 - posts as f32 * 0.5).abs() > 0.6 {
                        let s1 = x0 + 0.08 + (front - 0.16) * (k + 1) as f32 / posts as f32;
                        let rail = Run::new(Vec2::new(s, 0.07), Vec2::new(s1, 0.07));
                        kit.piece(&rail, rail.len * 0.5, 0.95, rail.len, 0.06, -0.03, 0.03, look.trim);
                        kit.piece(&rail, rail.len * 0.5, 0.3, rail.len, 0.05, -0.02, 0.02, look.trim);
                        for b in spaced(0.0, rail.len, (rail.len / 0.14) as usize, 0.03, 0.3, 0.95) {
                            kit.piece(&rail, b.mid(), 0.3, 0.03, 0.65, -0.015, 0.015, look.trim);
                        }
                    }
                }
                kit.piece(
                    &Run::new(Vec2::new(x0, 0.07), Vec2::new(x0 + front, 0.07)),
                    front * 0.5,
                    eave - 0.18,
                    front,
                    0.18,
                    -0.04,
                    0.04,
                    look.trim,
                );
                kit.level(
                    &[
                        Vec2::new(lo.x - 0.4, lo.y - 0.4),
                        Vec2::new(hi.x + 0.4, lo.y - 0.4),
                        Vec2::new(hi.x + 0.4, hi.y + 0.4),
                        Vec2::new(lo.x - 0.4, hi.y + 0.4),
                    ],
                    eave,
                    true,
                    look.trim,
                );
                if lot.rand(7) < 0.5 {
                    hip(
                        kit,
                        lo - Vec2::splat(0.45),
                        hi + Vec2::splat(0.45),
                        eave + 0.02,
                        0.48,
                        &look.roof,
                        &look.roof,
                    );
                } else {
                    gable(
                        kit,
                        lo - Vec2::splat(0.45),
                        hi + Vec2::splat(0.45),
                        eave + 0.02,
                        0.55,
                        &look.roof,
                        &look.wall,
                    );
                }
                chimney(
                    kit,
                    Vec2::new(lo.x + (hi.x - lo.x) * 0.3, lo.y + depth * 0.6),
                    0.55,
                    0.8,
                    eave,
                    eave + depth.min(hi.x - lo.x) * 0.15 + 1.7,
                    "#8a4a3a|brick",
                );
                // A picket fence and a hedge on the street.
                if lot.setback > 2.5 {
                    let q = -(lot.setback - 0.4).min(4.0);
                    let fence = Run::new(Vec2::new(x0, q), Vec2::new(x0 + front, q));
                    kit.ink("#efece2|lace", TilePlane::Xy);
                    kit.mesh.quad_p(
                        fence.p(0.0, 0.0, 0.05),
                        fence.p(front, 0.0, 0.05),
                        fence.p(front, 0.0, 1.0),
                        fence.p(0.0, 0.0, 1.0),
                    );
                    kit.mesh.quad_p(
                        fence.p(front, 0.0, 0.05),
                        fence.p(0.0, 0.0, 0.05),
                        fence.p(0.0, 0.0, 1.0),
                        fence.p(front, 0.0, 1.0),
                    );
                    for k in 0..=(front / 2.4) as usize {
                        kit.piece(
                            &fence,
                            (k as f32 * 2.4).min(front - 0.05),
                            base,
                            0.1,
                            1.1 - base,
                            -0.05,
                            0.05,
                            "#efece2",
                        );
                    }
                    kit.block(
                        Vec2::new(x0, q),
                        Vec2::new(x0 + front, 0.0),
                        base,
                        -0.02,
                        "#4f6a3a|carpet",
                    );
                    if lot.rand(8) < 0.6 {
                        kit.block(
                            Vec2::new(x0 + 0.2, q + 0.15),
                            Vec2::new(x0 + front * 0.42, q + 0.85),
                            -0.1,
                            1.2 + lot.rand(9) * 0.5,
                            "#2f4a25|carpet",
                        );
                    }
                    for k in 0..3 {
                        let c = Vec2::new(
                            x0 + front * (0.55 + 0.18 * k as f32),
                            q * (0.35 + 0.4 * lot.rand(10 + k)),
                        );
                        let r = 0.45 + 0.4 * lot.rand(20 + k);
                        kit.ink(
                            pick(
                                &["#33502a|carpet", "#3d5a2a|carpet", "#4a6230|carpet"],
                                lot.seed,
                                30 + k,
                            ),
                            TilePlane::Xy,
                        );
                        kit.mesh.ellipsoid(v3(c, r * 0.8), Vec3::new(r, r * 0.9, r), 10, 6);
                    }
                }
            }
        }
        "shop" | "pub" => {
            let is_pub = style == "pub";
            let two = lot.height >= 6.0 || is_pub;
            let ground_h = 3.7;
            let top = if two {
                lot.height.clamp(7.2, 9.0)
            } else {
                ground_h + 0.6
            };
            let wall = if is_pub {
                pick(&["#7a8d59", "#b8a888", "#8a3a30", "#d8d0b8", "#40545c"], lot.seed, 2).to_owned()
            } else if lot.rand(1) < 0.35 {
                format!("{}|brick", pick(&["#8a4a3a", "#7a4436", "#9a6a50"], lot.seed, 2))
            } else {
                pick(
                    &[
                        "#d9cdb4", "#c8c0b0", "#e2ddd0", "#b8a890", "#c0c8c8", "#d8b0a0", "#e8e0c8", "#a8b0a0",
                        "#d0c090",
                    ],
                    lot.seed,
                    2,
                )
                .to_owned()
            };
            let trim = pick(&["#f1eee4", "#2a2c2e", "#e9e6dc", "#3a2420"], lot.seed, 3);
            let dark = "#1c1f22|wood";
            let bays = if is_pub {
                1
            } else {
                (front / 5.4).round().max(1.0) as usize
            };
            let bw = front / bays as f32;
            let x0 = lot.outline[0].x;
            // Which other edge is a street front too.
            let side = if lot.corner {
                Some(lot.side.clamp(1, n - 1))
            } else {
                None
            };
            let mut shopfronts: Vec<(Hole, bool, usize)> = Vec::new();
            for k in 0..bays {
                let b0 = bw * k as f32;
                if is_pub {
                    // Doors at the quarters, windows between, above a tiled dado.
                    for d in spaced(
                        0.8,
                        front - 0.8,
                        (front / 7.0).round().max(2.0) as usize,
                        1.25,
                        0.1,
                        2.9,
                    ) {
                        holes[0].push(d);
                    }
                    let doors = holes[0].clone();
                    for w in doors.windows(2) {
                        holes[0].extend(spaced(
                            w[0].b + 0.5,
                            w[1].a - 0.5,
                            ((w[1].a - w[0].b) / 2.6).floor().max(1.0) as usize,
                            0.95,
                            1.55,
                            2.9,
                        ));
                    }
                } else {
                    let door_left = lot.rand(50 + k as u32) < 0.5;
                    let (g0, g1) = if door_left {
                        (b0 + 1.45, b0 + bw - 0.3)
                    } else {
                        (b0 + 0.3, b0 + bw - 1.45)
                    };
                    let glazing = Hole::rect(g0, g1, 0.55, 2.75);
                    let door = if door_left {
                        Hole::rect(b0 + 0.35, b0 + 1.3, 0.08, 2.75)
                    } else {
                        Hole::rect(b0 + bw - 1.3, b0 + bw - 0.35, 0.08, 2.75)
                    };
                    holes[0].push(glazing);
                    holes[0].push(door);
                    shopfronts.push((glazing, lot.rand(60 + k as u32) < 0.55, k));
                }
                if two {
                    holes[0].extend(spaced(
                        b0 + 0.5,
                        b0 + bw - 0.5,
                        if bw > 6.5 { 3 } else { 2 },
                        0.95,
                        ground_h + 1.0,
                        (ground_h + 2.9).min(top - 0.9),
                    ));
                }
            }
            // A shop on a corner trades to both streets: the side has its own row of fronts.
            let mut side_fronts: Vec<(Hole, bool, usize)> = Vec::new();
            let side_bays = side.map_or(0, |i| (edge(i).len / 5.4).round().max(1.0) as usize);
            if let Some(i) = side.filter(|_| !is_pub) {
                let run = edge(i);
                let sw = run.len / side_bays as f32;
                for k in 0..side_bays {
                    let b0 = sw * k as f32;
                    let door_left = lot.rand(150 + k as u32) < 0.5;
                    let (g0, g1) = if door_left {
                        (b0 + 1.45, b0 + sw - 0.3)
                    } else {
                        (b0 + 0.3, b0 + sw - 1.45)
                    };
                    let glazing = Hole::rect(g0, g1, 0.55, 2.75);
                    let door = if door_left {
                        Hole::rect(b0 + 0.35, b0 + 1.3, 0.08, 2.75)
                    } else {
                        Hole::rect(b0 + sw - 1.3, b0 + sw - 0.35, 0.08, 2.75)
                    };
                    holes[i].push(glazing);
                    holes[i].push(door);
                    side_fronts.push((glazing, lot.rand(160 + k as u32) < 0.55, 40 + k));
                }
            }
            if let Some(i) = side {
                let run = edge(i);
                if is_pub {
                    holes[i] = spaced(
                        1.0,
                        run.len - 1.0,
                        (run.len / 5.0).floor().max(1.0) as usize,
                        1.0,
                        1.55,
                        2.9,
                    );
                }
                if two {
                    holes[i].extend(spaced(
                        0.8,
                        run.len - 0.8,
                        (run.len / 3.6).floor().max(1.0) as usize,
                        0.95,
                        ground_h + 1.0,
                        (ground_h + 2.9).min(top - 0.9),
                    ));
                }
            }
            // A side wall that is not a party wall is seldom quite blank: a few small windows upstairs.
            for i in 1..n {
                let run = edge(i);
                if two && Some(i) != side && Some(i) != back && run.len > 7.0 && lot.rand(300 + i as u32) < 0.7 {
                    holes[i] = spaced(
                        1.5,
                        run.len - 1.5,
                        (run.len / 6.5).floor().max(1.0) as usize,
                        0.8,
                        ground_h + 1.2,
                        (ground_h + 2.5).min(top - 0.9),
                    );
                }
            }
            if let Some(i) = back {
                let run = edge(i);
                holes[i] = spaced(
                    0.6,
                    run.len - 0.6,
                    (run.len / 4.0).floor().max(1.0) as usize,
                    0.9,
                    1.0,
                    2.3,
                );
            }
            walls(kit, &lot.outline, (base, top - 0.25), &holes, &wall, inner);
            parapet(kit, &lot.outline, top - 0.55, top + 0.45, &wall, trim);
            let fronts: Vec<usize> = std::iter::once(0).chain(side).collect();
            // Shops stand at the back of the footpath. Where the map leaves a gap between the two, it is paved:
            // a forecourt of concrete flags from the wall out towards the kerb.
            let apron = (lot.setback - 2.4).min(6.0);
            if apron > 0.4 {
                for &i in &fronts {
                    let run = edge(i);
                    kit.piece(
                        &run,
                        run.len * 0.5,
                        base,
                        run.len + if i == 0 && side.is_some() { apron } else { 0.0 },
                        0.02 - base,
                        0.0,
                        apron,
                        "#8c8983|tile",
                    );
                }
            }
            for &i in &fronts {
                let run = edge(i);
                // A cornice under the parapet and a string course over the awning.
                kit.band(&run, (0.0, run.len), (top - 0.1, top + 0.12), 0.14, &[], trim);
                kit.band(&run, (0.0, run.len), (top - 0.26, top - 0.1), 0.07, &[], trim);
                if two {
                    kit.band(&run, (0.0, run.len), (ground_h + 0.55, ground_h + 0.7), 0.05, &[], trim);
                }
                if is_pub {
                    // The tiled dado of a pub.
                    let low: Vec<Hole> = holes[i].iter().copied().filter(|h| h.sill < ground_h).collect();
                    for (y0, y1, out, spec) in [
                        (base, 0.25, 0.05, "#15171b|walltile"),
                        (0.25, 1.32, 0.045, "#7a5a46|walltile"),
                        (1.32, 1.5, 0.055, "#14161a|glaze"),
                    ] {
                        kit.band(&run, (0.0, run.len), (y0, y1), out, &low, spec);
                    }
                }
            }
            for i in 0..n {
                let run = edge(i);
                for (j, h) in holes[i].iter().enumerate() {
                    let salt = (i * 40 + j) as u32;
                    if h.sill > ground_h {
                        window(kit, &run, h, 2, 2, lot, salt, trim, trim);
                    } else if is_pub && h.sill < 0.3 {
                        kit.cased(&run, h, 0.08, 0.0, 0.16, "#43201a|wood");
                        kit.doors(
                            &run,
                            h,
                            2,
                            0.07,
                            Some(2.2),
                            Some(1.0),
                            "#5b2a1b|wood",
                            if kit.glow > 0.0 && lot.rand(70) < 0.8 {
                                "#ffd9a0|glow"
                            } else {
                                GLASS
                            },
                        );
                    } else if is_pub || Some(i) == back {
                        window(kit, &run, h, 2, 1, lot, salt, dark, trim);
                    }
                }
            }
            // Shopfronts: plate glass over a tiled stall riser, a door set in beside it.
            let rows = [
                (0usize, &shopfronts, bw),
                (
                    side.unwrap_or(0),
                    &side_fronts,
                    side.map_or(bw, |i| edge(i).len / side_bays.max(1) as f32),
                ),
            ];
            for (wall_i, row, bay) in rows {
                let on = edge(wall_i);
                for (glazing, lit, k) in row {
                    let riser = pick(
                        &[
                            "#2a3a34|walltile",
                            "#3a2a2a|walltile",
                            "#22303f|walltile",
                            "#d8d4c8|walltile",
                            "#14161a|walltile",
                        ],
                        lot.seed,
                        80 + *k as u32,
                    );
                    kit.band(
                        &on,
                        (glazing.a - 0.25, glazing.b + 0.25),
                        (base, 0.55),
                        0.03,
                        &[],
                        riser,
                    );
                    kit.fixed(
                        &on,
                        glazing,
                        (glazing.width() / 1.4).round().max(1.0) as usize,
                        Some(2.25),
                        0.1,
                        dark,
                        if *lit && kit.glow > 0.0 { "#ffe9c4|glow" } else { GLASS },
                    );
                    let door = holes[wall_i]
                        .iter()
                        .find(|h| h.sill < 0.3 && (h.mid() - glazing.mid()).abs() < bay)
                        .copied();
                    if let Some(door) = door {
                        kit.doors(
                            &on,
                            &door,
                            1,
                            0.35,
                            Some(2.1),
                            Some(0.9),
                            dark,
                            if *lit && kit.glow > 0.0 { "#ffe9c4|glow" } else { GLASS },
                        );
                    }
                }
            }
            // The awning over the footpath, hung on rods, with a name on its fascia.
            let reach = (lot.setback - 0.4).clamp(0.0, 3.0);
            if reach > 1.2 {
                let (lo_y, hi_y) = (3.05, 3.45);
                let colours = ["#15181a|steel", "#e9e6dc", "#6a2420", "#1f3a34", "#27477c", "#d8c890"];
                let mut edges = vec![(run0, 0.0, front)];
                if let Some(i) = side {
                    edges.push((edge(i), 0.0, edge(i).len));
                }
                for (e, (run, a, b)) in edges.iter().enumerate() {
                    let fascia = if is_pub {
                        colours[0]
                    } else {
                        pick(&colours, lot.seed, 100 + e as u32)
                    };
                    // One awning per shop, or one right round a pub.
                    let pieces = if is_pub {
                        1
                    } else if e > 0 {
                        side_bays.max(1)
                    } else {
                        bays
                    };
                    for k in 0..pieces {
                        let (p0, p1) = (
                            a + (b - a) * k as f32 / pieces as f32,
                            a + (b - a) * (k + 1) as f32 / pieces as f32,
                        );
                        let fascia = if is_pub {
                            fascia
                        } else {
                            pick(&colours, lot.seed, 110 + k as u32)
                        };
                        let ext = if lot.corner && is_pub { reach } else { 0.0 };
                        let mid = (p0 + p1) * 0.5 + if e == 0 { ext * 0.5 } else { -ext * 0.5 };
                        let len = p1 - p0 - 0.06 + ext;
                        kit.piece(run, mid, lo_y + 0.1, len, 0.12, 0.0, reach, "#4a4d4e|iron");
                        kit.piece(run, mid, lo_y, len, hi_y - lo_y, reach - 0.06, reach, fascia);
                        for end in [mid - len * 0.5 + 0.03, mid + len * 0.5 - 0.03] {
                            kit.piece(run, end, lo_y, 0.06, hi_y - lo_y, 0.0, reach, fascia);
                        }
                        for x in [p0 + 0.6, p1 - 0.6] {
                            kit.pole(
                                run.p(x, 0.02, lo_y + 2.0),
                                run.p(x, reach - 0.2, hi_y),
                                0.012,
                                "#b9bdb4|steel",
                            );
                        }
                        let pale = hash::rand01(lot.seed, 110 + k as u32) > 0.0 && fascia.starts_with("#e")
                            || fascia.starts_with("#d");
                        let word = if is_pub {
                            lot.name.as_str()
                        } else {
                            pick(&TRADES, lot.seed, 120 + k as u32 + e as u32 * 7)
                        };
                        let front_face = run.shifted(reach);
                        kit.letters(
                            &front_face,
                            word,
                            (p0 + p1) * 0.5,
                            lo_y + 0.1,
                            0.2,
                            (p1 - p0) * 0.8,
                            0.008,
                            0.8,
                            if pale { "#1f2326" } else { "#f4f3ee|glaze" },
                        );
                        // A light under it.
                        kit.ink("#fff0d0|glow", TilePlane::Xz);
                        let lamp = run.at((p0 + p1) * 0.5, reach * 0.5);
                        kit.mesh
                            .cylinder(v3(lamp, lo_y + 0.07), v3(lamp, lo_y + 0.1), 0.09, 0.09, 10, true);
                    }
                }
            }
            if is_pub {
                kit.letters(
                    &run0,
                    &lot.name,
                    front * 0.5,
                    top - 0.02 + 0.14,
                    0.26,
                    front * 0.7,
                    0.012,
                    0.8,
                    "#f4f3ee|glaze",
                );
                let _ = x0;
            }
        }
        "walkup" | "warehouse" => {
            let flats = style == "walkup";
            let floors = if flats {
                (lot.height / 3.0).round().clamp(2.0, 5.0) as usize
            } else {
                1
            };
            let top = if flats {
                floors as f32 * 3.0
            } else {
                lot.height.clamp(5.0, 9.0)
            };
            let wall = format!(
                "{}|brick",
                pick(
                    &["#8a4a3a", "#a0694a", "#7a4436", "#b0906a", "#c0a888", "#6a3a30"],
                    lot.seed,
                    2
                )
            );
            let trim = pick(&["#f1eee4", "#e9e6dc", "#c8c4b8"], lot.seed, 3);
            for i in 0..n {
                let run = edge(i);
                if run.len < 3.0 {
                    continue;
                }
                if flats {
                    let count = (run.len / 3.4).floor().max(1.0) as usize;
                    for f in 0..floors {
                        let y = f as f32 * 3.0;
                        holes[i].extend(spaced(0.7, run.len - 0.7, count, 1.3, y + 0.95, y + 2.3));
                    }
                    if i == 0 {
                        // The middle ground-floor window is the way in.
                        let mid = count / 2;
                        holes[0][mid] = Hole::rect(holes[0][mid].mid() - 0.6, holes[0][mid].mid() + 0.6, 0.1, 2.4);
                    }
                } else {
                    holes[i] = spaced(
                        1.0,
                        run.len - 1.0,
                        (run.len / 5.0).floor().max(1.0) as usize,
                        1.6,
                        top - 2.3,
                        top - 1.0,
                    );
                    if i == 0 {
                        holes[0].push(Hole::rect(
                            run.len * 0.5 - 1.7,
                            run.len * 0.5 + 1.7,
                            0.05,
                            (top - 2.6).min(3.6),
                        ));
                    }
                }
            }
            walls(kit, &lot.outline, (base, top), &holes, &wall, inner);
            for i in 0..n {
                let run = edge(i);
                for (j, h) in holes[i].iter().enumerate() {
                    if i == 0 && h.sill < 0.3 {
                        if flats {
                            kit.doors(&run, h, 2, 0.1, Some(2.1), Some(0.9), "#2a2c2e|wood", GLASS);
                            kit.piece(&run, h.mid(), 2.55, h.width() + 1.2, 0.12, 0.0, 1.3, trim);
                        } else {
                            // A roller door.
                            kit.piece(
                                &run,
                                h.mid(),
                                h.sill,
                                h.width(),
                                h.head - h.sill,
                                -0.12,
                                -0.08,
                                "#6a7074|iron",
                            );
                        }
                    } else {
                        window(
                            kit,
                            &run,
                            h,
                            if flats { 2 } else { 4 },
                            if flats { 1 } else { 2 },
                            lot,
                            (i * 60 + j) as u32,
                            trim,
                            trim,
                        );
                    }
                }
            }
            let area_ratio = lot.area() / ((hi.x - lo.x) * (hi.y - lo.y)).max(1.0);
            if flats && area_ratio > 0.8 && lot.rand(6) < 0.7 {
                kit.level(&inset(&lot.outline, -0.5), top, true, trim);
                hip(
                    kit,
                    lo - Vec2::splat(0.5),
                    hi + Vec2::splat(0.5),
                    top + 0.02,
                    0.42,
                    &format!("{}|rooftile", pick(&["#94614a", "#7a4a3a", "#5a5a5c"], lot.seed, 4)),
                    "#a85a3d|concrete",
                );
            } else {
                parapet(kit, &lot.outline, top - 0.1, top + 0.7, &wall, trim);
            }
        }
        _ => {
            // A tin shed with one slope.
            let h = lot.height.clamp(2.4, 3.4);
            let wall = format!(
                "{}|iron",
                pick(&["#9a9c98", "#7a8a80", "#b8b0a0", "#6a7074"], lot.seed, 2)
            );
            holes[0].push(Hole::rect(front * 0.5 - 0.45, front * 0.5 + 0.45, 0.05, 2.05));
            walls(kit, &lot.outline, (base, h), &holes, &wall, &wall);
            kit.doors(&run0, &holes[0][0], 1, 0.05, None, None, "#5a5a54|wood", GLASS);
            kit.ink(&wall, TilePlane::Zx);
            let c = [
                lo - Vec2::splat(0.2),
                Vec2::new(hi.x + 0.2, lo.y - 0.2),
                hi + Vec2::splat(0.2),
                Vec2::new(lo.x - 0.2, hi.y + 0.2),
            ];
            kit.mesh.quad_p(
                v3(c[0], h + 0.4),
                v3(c[1], h + 0.4),
                v3(c[2], h + 0.02),
                v3(c[3], h + 0.02),
            );
            kit.block(lo, Vec2::new(hi.x, lo.y + 0.05), h, h + 0.4, &wall);
        }
    }
}

/// Moves an outline into a frame whose s axis runs along edge `front`, starting at that edge's first corner.
/// Returns the outline in the frame, the frame's origin on the map and its turn in radians.
fn framed(outline: &[Vec2], front: usize) -> (Vec<Vec2>, Vec2, f32) {
    let n = outline.len();
    let (a, b) = (outline[front], outline[(front + 1) % n]);
    let t = (b - a).normalize_or(Vec2::X);
    let inward = Vec2::new(-t.y, t.x);
    let local = (0..n)
        .map(|k| {
            let d = outline[(front + k) % n] - a;
            Vec2::new(d.dot(t), d.dot(inward))
        })
        .collect();
    (local, a, atan2(t.y, t.x))
}

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "lot_buildings",
            "build",
            "Buildings from footprints by rule: terraces with iron lace, shops under awnings, cottages, walk-up flats, pubs, warehouses and sheds, each fronting the nearest road. With no `footprints` it makes one building `width` by `depth`, its front along +Z. Each building is a packed instance in its own frame.",
        )
        .optional_input("footprints", ValueType::Geometry)
        .optional_input("roads", ValueType::Geometry)
        .optional_input("terrain", ValueType::HeightField)
        .param(ParamDef::string("materials", "lot").doc("Prefix of the material names this node makes."))
        .param(ParamDef::choice("style", &STYLES).doc("`auto` chooses by the size of each footprint, its height and the road it stands on; or make them all a `terrace`, `shop`, `house`, `walkup`, `pub`, `warehouse` or `shed`."))
        .param(ParamDef::float("width", 10.0).range(2.0, 80.0).doc("Width of the front in metres, when no footprint is wired."))
        .param(ParamDef::float("depth", 12.0).range(2.0, 80.0).doc("Depth in metres, when no footprint is wired."))
        .param(ParamDef::float("height", 7.0).range(2.0, 30.0).doc("Height to the eaves in metres, where a footprint has no `height`."))
        .param(ParamDef::float("setback", 3.2).range(0.0, 20.0).doc("Open ground in front of a building with no road to measure to, in metres: room for an awning or a front fence."))
        .param(ParamDef::bool("corner", false).doc("With no footprint wired: the right-hand side faces a street as well."))
        .param(ParamDef::string("name", "THE CORNER HOTEL").doc("Lettering for a pub."))
        .param(ParamDef::float("glow", 0.0).range(0.0, 20.0).doc("Strength of lit windows and shop lights. 0 by day."))
        .param(ParamDef::float("main_road", 4.5).range(0.0, 20.0).doc("Roads with at least this half-width are shopping streets."))
        .param(ParamDef::float("footing", 1.6).range(0.0, 6.0).doc("How far the walls go down below the floor, in metres, so that no gap shows on sloping ground."))
        .param(ParamDef::int("seed", 0).doc("Changes colours and details."))
        .cook(|c| {
            let seed = c.seed("seed");
            let footprints = c.opt::<Arc<Geometry>>("footprints")?;
            let terrain = c.opt::<Arc<HeightField>>("terrain")?;
            // Roads as map lines with half-widths.
            let roads: Vec<(Vec<Vec2>, f32)> = match c.opt::<Arc<Geometry>>("roads")? {
                None => Vec::new(),
                Some(g) => {
                    let widths = g.prims().get::<f32>("width");
                    (0..g.num_prims())
                        .filter(|&p| g.prim_kind(p) == PrimKind::Polyline)
                        .map(|p| (g.prim_points(p).iter().map(|&i| Vec2::new(g.positions()[i as usize].x, -g.positions()[i as usize].z)).collect(), widths.map_or(3.5, |w| w[p])))
                        .collect()
                }
            };
            let to_kerb = |p: Vec2| -> (f32, f32) {
                roads
                    .iter()
                    .map(|(line, half)| {
                        let d = line
                            .windows(2)
                            .map(|w| {
                                let s = w[1] - w[0];
                                let t = ((p - w[0]).dot(s) / s.length_squared().max(1e-9)).clamp(0.0, 1.0);
                                p.distance(w[0] + s * t)
                            })
                            .fold(f32::MAX, f32::min);
                        (d - half, *half)
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .unwrap_or((c.f32("setback"), 0.0))
            };
            // The widest road a front looks onto. The nearest line on the map is often the footpath of a road, mapped
            // on its own and a metre or two wide, with the road it belongs to just beyond.
            let widest_near = |p: Vec2, within: f32| -> f32 {
                roads
                    .iter()
                    .filter(|(line, half)| {
                        line.windows(2).any(|w| {
                            let s = w[1] - w[0];
                            let t = ((p - w[0]).dot(s) / s.length_squared().max(1e-9)).clamp(0.0, 1.0);
                            p.distance(w[0] + s * t) - half < within
                        })
                    })
                    .map(|(_, half)| *half)
                    .fold(0.0, f32::max)
            };
            let mut out = Geometry::new();
            let Some(footprints) = footprints else {
                let (w, d) = (c.f32("width"), c.f32("depth"));
                let lot = Lot {
                    outline: vec![Vec2::new(-w * 0.5, 0.0), Vec2::new(w * 0.5, 0.0), Vec2::new(w * 0.5, d), Vec2::new(-w * 0.5, d)],
                    height: c.f32("height"),
                    seed,
                    setback: c.f32("setback"),
                    corner: c.bool("corner"),
                    side: 1,
                    name: c.str("name").to_owned(),
                    footing: c.f32("footing"),
                };
                let style = if c.str("style") == "auto" { lot.choose(false) } else { c.str("style") };
                let mut kit = Kit::new(c.str("materials"), c.f32("glow"));
                build_lot(&mut kit, &lot, style);
                // Centred on the origin, as an asset should be.
                let mut geo = kit.mesh.into_geometry();
                geo.transform(&Mat4::from_translation(Vec3::new(0.0, 0.0, d * 0.5)));
                return Ok(geo.into());
            };
            let heights = footprints.prims().get::<f32>("height");
            let ids = footprints.prims().get::<i32>("id");
            for p in 0..footprints.num_prims() {
                let mut outline: Vec<Vec2> = footprints.prim_points(p).iter().map(|&i| Vec2::new(footprints.positions()[i as usize].x, -footprints.positions()[i as usize].z)).collect();
                outline.dedup_by(|a, b| a.distance(*b) < 0.05);
                if outline.len() < 3 {
                    continue;
                }
                let n = outline.len();
                let area: f32 = (0..n).map(|i| outline[i].perp_dot(outline[(i + 1) % n])).sum();
                if area < 0.0 {
                    outline.reverse();
                }
                // The front is the long edge nearest a kerb that looks out at it.
                let longest = (0..n).map(|i| outline[i].distance(outline[(i + 1) % n])).fold(0.0, f32::max);
                let score = |i: usize| -> f32 {
                    let (a, b) = (outline[i], outline[(i + 1) % n]);
                    let run = Run::new(a, b);
                    let mid = (a + b) * 0.5;
                    let (near, _) = to_kerb(mid);
                    let (further, _) = to_kerb(mid + run.n * 1.0);
                    let faces = further < near;
                    // Of two edges on streets, the one on the wider street is the front.
                    near + if faces { 0.0 } else { 40.0 } + if run.len < longest * 0.35 { 25.0 } else { 0.0 } - widest_near(mid, near.max(0.0) + 9.0) * 1.6
                };
                let front = (0..n).min_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap_or(0);
                let (local, origin, turn) = framed(&outline, front);
                let mid = (outline[front] + outline[(front + 1) % n]) * 0.5;
                let (setback, half) = to_kerb(mid);
                let half = half.max(widest_near(mid, setback.max(0.0) + 9.0));
                // A corner: another long edge looks out at a road as well.
                let on_street = |i: usize| {
                    let run = Run::new(outline[i], outline[(i + 1) % n]);
                    let side_mid = (outline[i] + outline[(i + 1) % n]) * 0.5;
                    run.len > 4.0 && to_kerb(side_mid).0 < 7.0 && to_kerb(side_mid + run.n).0 < to_kerb(side_mid).0
                };
                let side = (0..n)
                    .filter(|&i| i != front && !roads.is_empty() && on_street(i))
                    .max_by(|&a, &b| outline[a].distance(outline[(a + 1) % n]).total_cmp(&outline[b].distance(outline[(b + 1) % n])));
                let corner = side.is_some();
                let side = side.map_or(1, |i| (i + n - front) % n);
                let id = ids.map_or(p as u32, |i| i[p] as u32);
                let lot = Lot {
                    outline: local,
                    height: heights.map_or(c.f32("height"), |h| h[p]),
                    seed: seed.wrapping_mul(31).wrapping_add(id.wrapping_mul(2_654_435_761)),
                    setback: setback.max(0.0),
                    corner,
                    side,
                    name: c.str("name").to_owned(),
                    footing: c.f32("footing"),
                };
                let style = if c.str("style") == "auto" { lot.choose(half >= c.f32("main_road")) } else { c.str("style") };
                let mut kit = Kit::new(c.str("materials"), c.f32("glow"));
                build_lot(&mut kit, &lot, style);
                // It stands on the lowest ground under its outline.
                let y = terrain.as_ref().map_or(0.0, |t| outline.iter().map(|p| t.height().linear(p.x, -p.y)).fold(f32::MAX, f32::min));
                let y = if style == "shop" || style == "pub" { terrain.as_ref().map_or(0.0, |t| t.height().linear(mid.x, -mid.y)) + 0.02 } else { y + 0.25 };
                let proto = out.instances.add_prototype(Arc::new(kit.mesh.into_geometry()));
                out.instances.push(proto, Mat4::from_translation(Vec3::new(origin.x, y, -origin.y)) * Mat4::from_rotation_y(turn));
            }
            Ok(out.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::cook_geometry;

    #[test]
    fn every_style_builds_a_closed_looking_building() {
        for style in &STYLES[1..] {
            let geo = cook_geometry(&format!(
                r#"{{ "out": {{ "type": "lot_buildings", "params": {{ "style": "{style}", "width": 10.4, "depth": 12, "height": 7, "corner": true }} }} }}"#
            ));
            let b = geo.bounds();
            assert!(geo.num_prims() > 60, "{style}: {} faces", geo.num_prims());
            assert!(b.max.y > 2.5 && b.max.y < 14.0, "{style}: {b:?}");
            assert!(
                b.min.x > -9.5 && b.max.x < 9.5 && b.min.z > -7.0 && b.max.z < 10.5,
                "{style}: {b:?}"
            );
            assert!(geo.materials.len() >= 3, "{style}");
        }
    }

    #[test]
    fn footprints_front_the_road_and_keep_their_place() {
        // A lot north of an east-west road: its front is its south edge, wherever its outline starts.
        let geo = cook_geometry(
            r#"{ "lots": { "type": "curve", "params": { "points": "22 -24, 10 -24, 10 -6, 22 -6; 40 -30, 40 -6, 46 -6, 46 -30", "closed": true } },
                 "tall": { "type": "wrangle", "inputs": { "in": "lots" }, "params": { "class": "prim", "code": "f@height = 7;" } },
                 "roads": { "type": "curve", "params": { "points": "-100 0, 100 0" } },
                 "out": { "type": "lot_buildings", "inputs": { "footprints": "tall", "roads": "roads" }, "params": { "style": "terrace" } } }"#,
        );
        assert_eq!(geo.instances.len(), 2);
        let m = geo.instances.transforms()[0];
        // Its s axis runs east and its outward side is +z, towards the road.
        assert!((m.transform_vector3(Vec3::X) - Vec3::X).length() < 1e-4, "{m:?}");
        assert!(
            (m.transform_point3(Vec3::ZERO) - Vec3::new(10.0, 0.25, -6.0)).length() < 1e-3,
            "{m:?}"
        );
        let all = geo.realize().unwrap();
        let b = all.bounds();
        assert!(
            b.min.x > 9.0 && b.max.x < 47.0 && b.max.z < 9.0 && b.min.z > -31.5,
            "{b:?}"
        );
        // Two bays in a 12 m frontage: three party walls stand forward of the front wall.
        assert!(all.materials.keys().any(|k| k.contains("lace")));
    }

    #[test]
    fn the_rules_tell_a_shop_from_a_cottage() {
        let lot = |w: f32, d: f32, h: f32, setback: f32| Lot {
            outline: vec![Vec2::ZERO, Vec2::new(w, 0.0), Vec2::new(w, d), Vec2::new(0.0, d)],
            height: h,
            seed: 1,
            setback,
            corner: false,
            side: 1,
            name: String::new(),
            footing: 1.6,
        };
        assert_eq!(lot(5.0, 20.0, 7.0, 4.0).choose(true), "shop");
        assert_eq!(lot(5.0, 20.0, 7.0, 4.0).choose(false), "terrace");
        assert_eq!(lot(12.0, 11.0, 4.0, 6.0).choose(false), "house");
        assert_eq!(lot(18.0, 14.0, 12.0, 5.0).choose(false), "walkup");
        assert_eq!(lot(3.0, 4.0, 3.0, 5.0).choose(false), "shed");
        assert_eq!(lot(40.0, 30.0, 8.0, 12.0).choose(true), "warehouse");
    }

    #[test]
    fn a_shop_on_a_corner_has_fronts_and_a_forecourt_on_both_streets() {
        let lot = |corner: bool, setback: f32| Lot {
            outline: vec![
                Vec2::new(0.0, 0.0),
                Vec2::new(16.0, 0.0),
                Vec2::new(16.0, 6.0),
                Vec2::new(8.0, 12.0),
                Vec2::new(0.0, 12.0),
            ],
            height: 7.0,
            seed: 5,
            setback,
            corner,
            // The slanted edge is the one on the side street.
            side: 2,
            name: String::new(),
            footing: 1.0,
        };
        let build = |lot: &Lot| {
            let mut kit = Kit::new("t", 0.0);
            build_lot(&mut kit, lot, "shop");
            assert!(kit.error.is_none(), "{:?}", kit.error);
            let geo = kit.mesh.into_geometry();
            geo.validate().unwrap();
            geo
        };
        let (plain, corner) = (build(&lot(false, 1.0)), build(&lot(true, 1.0)));
        assert!(
            corner.num_prims() > plain.num_prims() + 60,
            "{} against {}",
            corner.num_prims(),
            plain.num_prims()
        );
        // With open ground in front, flags are laid from the wall out towards the kerb.
        let paved = build(&lot(false, 5.5));
        assert!(
            paved.bounds().max.z > plain.bounds().max.z + 2.0,
            "{:?} against {:?}",
            paved.bounds(),
            plain.bounds()
        );
    }
}
