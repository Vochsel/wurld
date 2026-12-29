//! A measured building from a drawing in a data file: a pub, a hall, a shop
//! that somebody surveyed. The file gives its outline, the openings along
//! each wall and a list of operations for everything else (tiled bands, the
//! roof, an awning with lettering, rooms with their joinery), all in the
//! frame of one wall. Outside and inside read the same openings, so a window
//! seen from the street is the same window seen from the bar.
//!
//! `docs/venue-format.md` beside the first user, `library/places/warrenview`,
//! describes the file.

use super::joinery::{Hole, Kit, Run, hex, inset, ribbon, v3};
use serde_json::Value;
use std::f32::consts::PI;
use std::sync::Arc;
use wurld_core::math::smoothstep;
use wurld_core::math::{cos, sin, tan};
use wurld_core::{Field, Geometry, HeightField, Light, LightKind, Scene};
use wurld_core::{Mat4, Quat, TilePlane, Vec2, Vec3, hash};
use wurld_graph::{Cook, CookError, NodeDef, ParamDef, Registry, ValueType};

/// Something to stand in the building: where an asset is instanced.
#[derive(Clone, Debug)]
pub struct Put {
    pub what: String,
    pub p: Vec3,
    pub yaw: f32,
    pub scale: f32,
    pub tint: Vec3,
    pub seed: u32,
}

/// A lamp in the building.
#[derive(Clone, Debug)]
pub struct Lamp {
    pub p: Vec3,
    pub color: Vec3,
    pub intensity: f32,
    pub radius: f32,
    /// Lamps of the `street` group come on at dusk; `room` lamps are on whenever the venue is open.
    pub group: String,
    /// Full cone angle in degrees of a spot pointing down; 0 for a bare bulb.
    pub cone: f32,
}

/// The ground around a venue as it was measured: heights along the front
/// wall, falling away in front and behind.
#[derive(Clone, Debug, Default)]
pub struct Fall {
    pub profile: Vec<Vec2>,
    pub front: f32,
    pub back: f32,
}

impl Fall {
    /// Height of the footpath `s` metres along the front.
    pub fn street(&self, s: f32) -> f32 {
        let p = &self.profile;
        let Some(first) = p.first() else { return 0.0 };
        if s <= first.x {
            return first.y;
        }
        for w in p.windows(2) {
            if s <= w[1].x {
                return w[0].y + (s - w[0].x) / (w[1].x - w[0].x).max(1e-6) * (w[1].y - w[0].y);
            }
        }
        p[p.len() - 1].y
    }

    /// Height of the ground at a position in the venue's frame.
    pub fn lie(&self, s: f32, q: f32) -> f32 {
        self.street(s) - (1.4f32).min((q - 2.0).max(0.0) * self.back) - (14.0f32).min((-q).max(0.0)) * self.front
    }
}

/// A venue file, read.
pub struct Venue {
    pub at: Vec2,
    pub turn: f32,
    /// World height of the venue's own zero.
    pub lift: f32,
    floor: f32,
    top: f32,
    base: f32,
    skin: f32,
    lining: f32,
    outline: Vec<Vec2>,
    openings: Vec<Vec<(Hole, Value)>>,
    pub fall: Fall,
    root: Value,
}

fn num(v: &Value) -> Option<f32> {
    v.as_f64().map(|n| n as f32)
}

fn get(v: &Value, key: &str) -> Result<f32, String> {
    v.get(key)
        .and_then(num)
        .ok_or_else(|| format!("needs a number `{key}`"))
}

fn or(v: &Value, key: &str, default: f32) -> f32 {
    v.get(key).and_then(num).unwrap_or(default)
}

fn text<'a>(v: &'a Value, key: &str, default: &'a str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or(default)
}

fn numbers(v: &Value) -> Option<Vec<f32>> {
    v.as_array()?.iter().map(num).collect()
}

fn list(v: &Value, key: &str, n: usize) -> Result<Vec<f32>, String> {
    v.get(key)
        .and_then(numbers)
        .filter(|l| l.len() >= n)
        .ok_or_else(|| format!("needs `{key}`, a list of {n} numbers"))
}

fn pair(v: &Value) -> Option<Vec2> {
    let l = numbers(v)?;
    (l.len() >= 2).then(|| Vec2::new(l[0], l[1]))
}

fn points(v: &Value, key: &str) -> Result<Vec<Vec2>, String> {
    v.get(key)
        .and_then(Value::as_array)
        .and_then(|a| a.iter().map(pair).collect::<Option<Vec<Vec2>>>())
        .filter(|p| p.len() >= 2)
        .ok_or_else(|| format!("needs `{key}`, a list of [s, q] positions"))
}

fn rows(v: &Value, key: &str) -> Result<Vec<Vec<f32>>, String> {
    v.get(key)
        .and_then(Value::as_array)
        .and_then(|a| a.iter().map(numbers).collect::<Option<Vec<Vec<f32>>>>())
        .ok_or_else(|| format!("needs `{key}`, a list of lists of numbers"))
}

fn hole_of(v: &Value) -> Result<Hole, String> {
    if let Some(l) = numbers(v) {
        if l.len() < 4 {
            return Err("an opening is [from, to, sill, head]".into());
        }
        return Ok(Hole::rect(l[0], l[1], l[2], l[3]));
    }
    Ok(Hole {
        a: get(v, "a")?,
        b: get(v, "b")?,
        sill: get(v, "sill")?,
        head: get(v, "head")?,
        spring: v.get("spring").and_then(num),
    })
}

impl Venue {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let root: Value = serde_json::from_slice(bytes).map_err(|e| format!("is not a venue file: {e}"))?;
        let frame = root.get("frame").ok_or("needs a `frame` with `at` and `turn`")?;
        let at = frame
            .get("at")
            .and_then(pair)
            .ok_or("`frame.at` is [east, north] in metres")?;
        let outline = points(&root, "outline")?;
        let mut openings = vec![Vec::new(); outline.len()];
        if let Some(map) = root.get("openings").and_then(Value::as_object) {
            for (wall, holes) in map {
                let i: usize = wall
                    .parse()
                    .ok()
                    .filter(|i| *i < outline.len())
                    .ok_or_else(|| format!("`openings` names wall `{wall}`; the outline has {}", outline.len()))?;
                for h in holes.as_array().ok_or("`openings` maps a wall to a list")? {
                    openings[i].push((hole_of(h).map_err(|e| format!("wall {i}: {e}"))?, h.clone()));
                }
            }
        }
        let fall = root
            .get("fall")
            .map_or(Ok(Fall::default()), |f| -> Result<Fall, String> {
                Ok(Fall {
                    profile: points(f, "profile")?,
                    front: or(f, "front", 0.0),
                    back: or(f, "back", 0.0),
                })
            })?;
        Ok(Self {
            at,
            turn: or(frame, "turn", 0.0),
            lift: or(frame, "lift", 0.0),
            floor: or(&root, "floor", 3.6),
            top: or(&root, "top", 6.6),
            base: or(&root, "base", -0.5),
            skin: or(&root, "skin", 0.14),
            lining: or(&root, "lining", 0.3),
            outline,
            openings,
            fall,
            root,
        })
    }

    /// From the venue's frame to the world.
    pub fn to_world(&self) -> Mat4 {
        Mat4::from_translation(Vec3::new(self.at.x, self.lift, -self.at.y))
            * Mat4::from_rotation_y(self.turn.to_radians())
    }

    /// World x and z to the venue's `s` and `q`.
    pub fn frame(&self, x: f32, z: f32) -> Vec2 {
        let (sin, cos) = (
            wurld_core::math::sin(self.turn.to_radians()),
            wurld_core::math::cos(self.turn.to_radians()),
        );
        let d = Vec2::new(x - self.at.x, -z - self.at.y);
        Vec2::new(d.x * cos + d.y * sin, -d.x * sin + d.y * cos)
    }

    pub fn parts(&self) -> Vec<String> {
        self.root
            .get("parts")
            .and_then(Value::as_object)
            .map_or(Vec::new(), |m| m.keys().cloned().collect())
    }

    fn wall(&self, i: usize) -> Result<Run, String> {
        let n = self.outline.len();
        if i >= n {
            return Err(format!("names wall {i}; the outline has {n}"));
        }
        Ok(Run::new(self.outline[i], self.outline[(i + 1) % n]))
    }

    fn upper(&self, h: &Hole) -> bool {
        h.sill > self.floor - 0.6
    }

    fn holes(&self, i: usize) -> Vec<Hole> {
        self.openings[i].iter().map(|(h, _)| *h).collect()
    }

    /// The openings of one storey of a wall, with heights above `drop`.
    fn storey(&self, i: usize, upper: bool, drop: f32) -> Vec<Hole> {
        self.openings[i]
            .iter()
            .filter(|(h, _)| self.upper(h) == upper)
            .map(|(h, _)| h.raised(-drop))
            .collect()
    }

    fn finish<'a>(&'a self, name: &str, default: &'a str) -> &'a str {
        self.root
            .get("finishes")
            .and_then(|f| f.get(name))
            .and_then(Value::as_str)
            .unwrap_or(default)
    }
}

/// What a build collects besides the mesh.
#[derive(Default)]
pub struct Fitout {
    pub puts: Vec<Put>,
    pub lamps: Vec<Lamp>,
}

/// Builds the named parts of a venue (all of them for an empty list) in the venue's own frame.
pub fn build(venue: &Venue, parts: &[&str], kit: &mut Kit, fitout: &mut Fitout) -> Result<(), String> {
    let all = venue
        .root
        .get("parts")
        .and_then(Value::as_object)
        .ok_or("needs `parts`")?;
    for name in parts {
        if !all.contains_key(*name) {
            return Err(format!(
                "has no part `{name}`; its parts are {}",
                all.keys().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
    }
    for (name, part) in all {
        if !parts.is_empty() && !parts.contains(&name.as_str()) {
            continue;
        }
        let y = or(part, "y", 0.0);
        let ops = part
            .get("ops")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("part `{name}` needs `ops`"))?;
        for (index, op) in ops.iter().enumerate() {
            let kind = text(op, "op", "");
            run_op(venue, kit, fitout, kind, op, y)
                .map_err(|e| format!("part `{name}`, operation {index} (`{kind}`): {e}"))?;
        }
    }
    match kit.error.take() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn run_of(venue: &Venue, op: &Value) -> Result<Run, String> {
    if let Some(i) = op.get("wall").and_then(Value::as_u64) {
        let run = venue.wall(i as usize)?;
        // `inside` turns it round to face the room, on the lining.
        return Ok(if op.get("inside").and_then(Value::as_bool) == Some(true) {
            run.shifted(-venue.lining).reversed()
        } else {
            run
        });
    }
    let p = points(op, "run").map_err(|_| "needs `wall` (an index) or `run` (two positions)".to_owned())?;
    Ok(Run::new(p[0], p[1]))
}

fn holes_of(op: &Value) -> Result<Vec<Hole>, String> {
    match op.get("holes").and_then(Value::as_array) {
        None => Ok(Vec::new()),
        Some(a) => a.iter().map(hole_of).collect(),
    }
}

fn span(op: &Value, key: &str, default: (f32, f32)) -> (f32, f32) {
    op.get(key)
        .and_then(numbers)
        .filter(|l| l.len() >= 2)
        .map_or(default, |l| (l[0], l[1]))
}

#[allow(clippy::too_many_lines)]
fn run_op(venue: &Venue, kit: &mut Kit, fitout: &mut Fitout, kind: &str, op: &Value, y: f32) -> Result<(), String> {
    let fin = text(op, "finish", "#808080");
    match kind {
        "shell" => shell(venue, kit, fitout, op),
        "bands" => {
            let courses = rows(op, "courses")?;
            for wall in rows(op, "walls")? {
                let i = wall[0] as usize;
                let run = venue.wall(i)?;
                let x = (
                    wall.get(1).copied().unwrap_or(0.0),
                    wall.get(2).copied().unwrap_or(run.len),
                );
                let holes: Vec<Hole> = venue.holes(i).into_iter().filter(|h| !venue.upper(h)).collect();
                for (c, course) in courses.iter().enumerate() {
                    let spec = op
                        .get("finishes")
                        .and_then(|f| f.get(c))
                        .and_then(Value::as_str)
                        .ok_or("needs one of `finishes` for each of `courses`")?;
                    kit.band(&run, x, (course[0] + y, course[1] + y), course[2], &holes, spec);
                }
            }
            Ok(())
        }
        "band" => {
            let run = run_of(venue, op)?;
            let yy = list(op, "y", 2)?;
            let mut holes: Vec<Hole> = holes_of(op)?.iter().map(|h| h.raised(y)).collect();
            // `auto` takes a storey's openings from the wall named.
            if let (Some(storey), Some(i)) = (
                op.get("auto").and_then(Value::as_str),
                op.get("wall").and_then(Value::as_u64),
            ) {
                let inside = op.get("inside").and_then(Value::as_bool) == Some(true);
                holes.extend(
                    venue
                        .storey(i as usize, storey == "upper", 0.0)
                        .iter()
                        .map(|h| if inside { h.flipped(run.len) } else { *h }),
                );
            }
            kit.band(
                &run,
                span(op, "x", (0.0, run.len)),
                (yy[0] + y, yy[1] + y),
                or(op, "out", 0.03),
                &holes,
                fin,
            );
            Ok(())
        }
        "eaves" => {
            eaves(
                kit,
                &venue.outline,
                get(op, "y")? + y,
                or(op, "reach", 0.5),
                text(op, "soffit", "#4b5640"),
                text(op, "gutter", "#1b1d1f|steel"),
            );
            Ok(())
        }
        "piece" => {
            let run = run_of(venue, op)?;
            let out = span(op, "out", (0.0, 0.05));
            kit.piece(
                &run,
                get(op, "x")?,
                get(op, "y")? + y,
                get(op, "w")?,
                get(op, "h")?,
                out.0,
                out.1,
                fin,
            );
            Ok(())
        }
        "box" => {
            let r = list(op, "rect", 4)?;
            let yy = list(op, "y", 2)?;
            kit.block(Vec2::new(r[0], r[1]), Vec2::new(r[2], r[3]), yy[0] + y, yy[1] + y, fin);
            Ok(())
        }
        "boxes" => {
            for r in rows(op, "rects")? {
                if r.len() < 6 {
                    return Err("each of `rects` is [s0, q0, s1, q1, y0, y1]".into());
                }
                kit.block(Vec2::new(r[0], r[1]), Vec2::new(r[2], r[3]), r[4] + y, r[5] + y, fin);
            }
            Ok(())
        }
        "pole" => {
            let (a, b) = (list(op, "from", 3)?, list(op, "to", 3)?);
            kit.pole(
                v3(Vec2::new(a[0], a[1]), a[2] + y),
                v3(Vec2::new(b[0], b[1]), b[2] + y),
                or(op, "r", 0.02),
                fin,
            );
            Ok(())
        }
        "cyl" => {
            // An upright drum or cone: [s, q, y, radius, height] each.
            for c in rows(op, "at")? {
                if c.len() < 5 {
                    return Err("each of `at` is [s, q, y, radius, height]".into());
                }
                kit.ink(fin, TilePlane::Xy);
                let p = Vec2::new(c[0], c[1]);
                let top = c.get(5).copied().unwrap_or(c[3]);
                kit.mesh
                    .cylinder(v3(p, c[2] + y), v3(p, c[2] + c[4] + y), c[3], top, 20, true);
            }
            Ok(())
        }
        "rug" => {
            let r = list(op, "rect", 4)?;
            let colours: Vec<String> = op
                .get("colors")
                .and_then(Value::as_array)
                .map(|c| c.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                .filter(|c: &Vec<String>| !c.is_empty())
                .unwrap_or_else(|| vec!["#5d7078".into(), "#3a2a2a".into(), "#a5523c".into(), "#d8cfb8".into()]);
            rug(
                kit,
                Vec2::new(r[0], r[1]),
                Vec2::new(r[2], r[3]),
                or(op, "y", 0.03) + y,
                &colours,
                or(op, "seed", 1.0) as u32,
            );
            Ok(())
        }
        "level" => {
            kit.level(
                &points(op, "poly")?,
                get(op, "y")? + y,
                op.get("under").and_then(Value::as_bool) == Some(true),
                fin,
            );
            Ok(())
        }
        "mass" => {
            let yy = list(op, "y", 2)?;
            kit.mass(&points(op, "poly")?, yy[0] + y, yy[1] + y, fin);
            Ok(())
        }
        "ribbon" => {
            let line = points(op, "line")?;
            let o = list(op, "offsets", 2)?;
            // Layers: [y0, y1, extra offset out, finish index].
            let layers = rows(op, "layers")?;
            for (i, l) in layers.iter().enumerate() {
                let spec = op
                    .get("finishes")
                    .and_then(|f| f.get(i))
                    .and_then(Value::as_str)
                    .ok_or("needs one of `finishes` for each of `layers`")?;
                let extra = l.get(2).copied().unwrap_or(0.0);
                let back = l.get(3).copied().unwrap_or(0.0);
                kit.mass(&ribbon(&line, o[0] + extra, o[1] - back), l[0] + y, l[1] + y, spec);
            }
            Ok(())
        }
        "wall" => {
            let run = run_of(venue, op)?;
            let yy = list(op, "y", 2)?;
            let holes: Vec<Hole> = holes_of(op)?.iter().map(|h| h.raised(y)).collect();
            kit.wall(
                &run,
                span(op, "x", (0.0, run.len)),
                (yy[0] + y, yy[1] + y),
                or(op, "t", 0.12),
                &holes,
                fin,
                text(op, "inner", fin),
            );
            if let Some(trim) = op.get("trim").and_then(Value::as_str) {
                for h in &holes {
                    kit.cased(&run, h, 0.1, 0.03, or(op, "t", 0.12) + 0.03, trim);
                }
            }
            for (h, v) in holes
                .iter()
                .zip(op.get("holes").and_then(Value::as_array).into_iter().flatten())
            {
                if v.get("kind").is_some() {
                    fit(venue, kit, &run, h, v)?;
                }
            }
            Ok(())
        }
        "lining" => lining(venue, kit, op, y),
        "hips" => {
            let pitch = tan(or(op, "pitch", 30.0).to_radians());
            for r in rows(op, "rects")? {
                hip(
                    kit,
                    Vec2::new(r[0], r[1]),
                    Vec2::new(r[2], r[3]),
                    get(op, "y")? + y,
                    pitch,
                    fin,
                    text(op, "ridge", fin),
                );
            }
            Ok(())
        }
        "chimney" => {
            for c in rows(op, "at")? {
                chimney(
                    kit,
                    Vec2::new(c[0], c[1]),
                    c[2],
                    c[3],
                    or(op, "from", venue.top),
                    c[4],
                    fin,
                );
            }
            Ok(())
        }
        "awning" => awning(venue, kit, fitout, op),
        "letters" => {
            let run = run_of(venue, op)?;
            kit.letters(
                &run,
                text(op, "text", ""),
                get(op, "x")?,
                get(op, "y")? + y,
                or(op, "height", 0.3),
                or(op, "width", 0.0),
                or(op, "out", 0.012),
                or(op, "bold", 0.0),
                fin,
            );
            Ok(())
        }
        "picture" => {
            let run = run_of(venue, op)?;
            picture(
                kit,
                &run,
                get(op, "x")?,
                get(op, "y")? + y,
                get(op, "w")?,
                get(op, "h")?,
                op,
            );
            Ok(())
        }
        "beams" => {
            let r = list(op, "rect", 4)?;
            let yy = list(op, "y", 2)?;
            let (along_s, spacing, width) = (
                text(op, "along", "s") == "s",
                or(op, "spacing", 0.6),
                or(op, "width", 0.09),
            );
            let (lo, hi) = if along_s { (r[1], r[3]) } else { (r[0], r[2]) };
            let n = ((hi - lo) / spacing).round().max(1.0) as usize;
            for i in 0..=n {
                let c = lo + (hi - lo) * i as f32 / n as f32;
                let (a, b) = if along_s {
                    (Vec2::new(r[0], c - width * 0.5), Vec2::new(r[2], c + width * 0.5))
                } else {
                    (Vec2::new(c - width * 0.5, r[1]), Vec2::new(c + width * 0.5, r[3]))
                };
                kit.block(a, b, yy[0] + y, yy[1] + y, fin);
            }
            Ok(())
        }
        "curtain" => {
            let p = points(op, "run")?;
            let yy = list(op, "y", 2)?;
            let run = Run::new(p[0], p[1]);
            let folds = (run.len / 0.11).round().max(2.0) as usize;
            kit.ink(fin, run.plane());
            for i in 0..folds {
                let (x0, x1) = (
                    run.len * i as f32 / folds as f32,
                    run.len * (i + 1) as f32 / folds as f32,
                );
                let (o0, o1) = if i % 2 == 0 { (-0.07, 0.07) } else { (0.07, -0.07) };
                let q = [
                    run.p(x0, o0, yy[0] + y),
                    run.p(x1, o1, yy[0] + y),
                    run.p(x1, o1, yy[1] + y),
                    run.p(x0, o0, yy[1] + y),
                ];
                kit.mesh.quad_p(q[0], q[1], q[2], q[3]);
                kit.mesh.quad_p(q[1], q[0], q[3], q[2]);
            }
            Ok(())
        }
        "stairs" => {
            // A straight flight: `rect` is its plan, rising along +s or -s.
            let r = list(op, "rect", 4)?;
            let yy = list(op, "y", 2)?;
            let n = or(op, "steps", 11.0).max(1.0) as usize;
            let down = text(op, "rise", "+s") == "-s";
            for i in 0..n {
                let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
                let (s0, s1) = if down {
                    (r[2] - (r[2] - r[0]) * t1, r[2] - (r[2] - r[0]) * t0)
                } else {
                    (r[0] + (r[2] - r[0]) * t0, r[0] + (r[2] - r[0]) * t1)
                };
                let top = yy[0] + (yy[1] - yy[0]) * t1;
                kit.block(
                    Vec2::new(s0, r[1]),
                    Vec2::new(s1, r[3]),
                    (top - 0.35).max(yy[0]) + y,
                    top + y,
                    fin,
                );
            }
            Ok(())
        }
        "put" => {
            let what = text(op, "what", "");
            // `ground` stands things on the measured street instead of the part's floor.
            let on_ground = op.get("ground").and_then(Value::as_bool) == Some(true);
            let tint = op
                .get("tint")
                .and_then(Value::as_str)
                .and_then(hex)
                .unwrap_or(Vec3::ONE);
            for (i, at) in rows(op, "at")?.iter().enumerate() {
                if at.len() < 3 {
                    return Err("each of `at` is [s, q, y] or [s, q, y, turn in degrees]".into());
                }
                fitout.puts.push(Put {
                    what: what.to_owned(),
                    p: v3(
                        Vec2::new(at[0], at[1]),
                        at[2] + if on_ground { venue.fall.lie(at[0], at[1]) } else { y },
                    ),
                    yaw: at.get(3).copied().unwrap_or(0.0).to_radians(),
                    scale: or(op, "scale", 1.0),
                    tint,
                    seed: or(op, "seed", 0.0) as u32 * 977 + i as u32,
                });
            }
            Ok(())
        }
        "ring" => {
            // Seats round a table: [s, q, count, phase] each.
            let tint = op
                .get("tint")
                .and_then(Value::as_str)
                .and_then(hex)
                .unwrap_or(Vec3::ONE);
            for (j, t) in rows(op, "at")?.iter().enumerate() {
                let n = t[2].max(1.0) as usize;
                for i in 0..n {
                    let a = t.get(3).copied().unwrap_or(0.0) + i as f32 / n as f32 * 2.0 * PI;
                    let p = Vec2::new(t[0] + cos(a) * or(op, "r", 0.68), t[1] + sin(a) * or(op, "r", 0.68));
                    fitout.puts.push(Put {
                        what: text(op, "what", "").to_owned(),
                        p: v3(p, or(op, "y", 0.0) + y),
                        // Facing the table.
                        yaw: a - PI * 0.5,
                        scale: or(op, "scale", 1.0),
                        tint,
                        seed: (j * 31 + i) as u32,
                    });
                }
            }
            Ok(())
        }
        "row" => {
            let (a, b) = (list(op, "from", 2)?, list(op, "to", 2)?);
            let (a, b) = (Vec2::new(a[0], a[1]), Vec2::new(b[0], b[1]));
            let gap = or(op, "gap", 0.1).max(0.01);
            let n = (a.distance(b) / gap).floor() as usize;
            let seed = or(op, "seed", 1.0) as u32;
            let palette: Vec<Vec3> = op
                .get("tints")
                .and_then(Value::as_array)
                .map(|t| t.iter().filter_map(|c| c.as_str().and_then(hex)).collect())
                .unwrap_or_default();
            for i in 0..n {
                let t = (i as f32 + 0.5) / n as f32;
                let r = hash::rand01(seed, i as u32);
                fitout.puts.push(Put {
                    what: text(op, "what", "").to_owned(),
                    p: v3(a.lerp(b, t), get(op, "y")? + y),
                    yaw: r * std::f32::consts::TAU,
                    scale: or(op, "scale", 1.0) * (0.9 + 0.2 * hash::rand01(seed + 1, i as u32)),
                    tint: if palette.is_empty() {
                        Vec3::ONE
                    } else {
                        palette[(r * palette.len() as f32) as usize % palette.len()]
                    },
                    seed: seed * 131 + i as u32,
                });
            }
            Ok(())
        }
        "light" => {
            let color = op
                .get("color")
                .and_then(Value::as_str)
                .and_then(hex)
                .unwrap_or(Vec3::new(1.0, 0.78, 0.5));
            for at in rows(op, "at")? {
                if at.len() < 3 {
                    return Err("each of `at` is [s, q, y]".into());
                }
                fitout.lamps.push(Lamp {
                    p: v3(Vec2::new(at[0], at[1]), at[2] + y),
                    color,
                    intensity: or(op, "intensity", 2.0),
                    radius: or(op, "radius", 0.04),
                    group: text(op, "group", "room").to_owned(),
                    cone: or(op, "cone", 0.0),
                });
            }
            Ok(())
        }
        other => Err(format!("is not an operation (`{other}`)")),
    }
}

/// The outer walls, with every opening fitted and steps up to the doors.
fn shell(venue: &Venue, kit: &mut Kit, fitout: &mut Fitout, op: &Value) -> Result<(), String> {
    let wall_fin = venue.finish("wall", "#b8b0a0");
    let inner = venue.finish("inner", "#cfc8b8");
    let iron = venue.finish("iron", "#1b1d1f|steel");
    let n = venue.outline.len();
    for i in 0..n {
        let run = venue.wall(i)?;
        let holes = venue.holes(i);
        kit.wall(
            &run,
            (0.0, run.len),
            (venue.base, venue.top),
            venue.skin,
            &holes,
            wall_fin,
            inner,
        );
        for (h, v) in &venue.openings[i] {
            fit(venue, kit, &run, h, v).map_err(|e| format!("wall {i} {e}"))?;
        }
    }
    // Coach lamps: [wall, x, y].
    if let Some(lamps) = op.get("lamps") {
        let lamps = lamps
            .as_array()
            .and_then(|a| a.iter().map(numbers).collect::<Option<Vec<_>>>())
            .ok_or("`lamps` is a list of [wall, x, y]")?;
        for l in lamps {
            let run = venue.wall(l[0] as usize)?;
            kit.piece(&run, l[1], l[2], 0.11, 0.24, 0.09, 0.2, "#ffe6bf|glow");
            for (dy, w) in [(0.24, 0.17), (-0.03, 0.15)] {
                kit.piece(&run, l[1], l[2] + dy, w, 0.03, 0.14 - w * 0.5, 0.14 + w * 0.5, iron);
            }
            kit.piece(&run, l[1], l[2] + 0.1, 0.03, 0.04, 0.0, 0.09, iron);
            fitout.lamps.push(Lamp {
                p: run.p(l[1], 0.3, l[2] + 0.1),
                color: Vec3::new(1.0, 0.75, 0.48),
                intensity: 0.6,
                radius: 0.05,
                group: "street".into(),
                cone: 0.0,
            });
        }
    }
    Ok(())
}

/// Fits what an opening's `kind` says into it, and steps up to a door.
fn fit(venue: &Venue, kit: &mut Kit, run: &Run, h: &Hole, v: &Value) -> Result<(), String> {
    let wall_fin = venue.finish("wall", "#b8b0a0");
    let frame = venue.finish("frame", "#1f2326");
    let glass = venue.finish("glass", "#a9c6cc|glass");
    let door = venue.finish("door", "#5b2a1b|wood");
    let iron = venue.finish("iron", "#1b1d1f|steel");
    let step = venue.finish("step", "#6b675f|concrete");
    let kind = text(v, "kind", "sash");
    let cols = or(v, "cols", 2.0) as usize;
    let rows = or(v, "rows", 1.0) as usize;
    let col = text(v, "col", door);
    match kind {
        "sash" => kit.sash(run, h, cols, rows, 0.09, frame, glass, Some(wall_fin)),
        "barred" => {
            kit.sash(run, h, 2, 1, 0.09, frame, glass, Some(wall_fin));
            kit.bars(run, h, -0.03, iron);
        }
        "fixed" | "wide" => {
            kit.cased(run, h, 0.07, 0.0, 0.15, text(v, "case", "#1c1f22|wood"));
            kit.fixed(run, h, cols, v.get("transom").and_then(num), 0.08, frame, glass);
        }
        "door" => {
            kit.cased(run, h, 0.08, 0.0, 0.155, text(v, "case", "#43201a|wood"));
            kit.doors(
                run,
                h,
                or(v, "leaves", 1.0) as usize,
                0.07,
                Some(or(v, "leaf", 2.2)),
                Some(or(v, "glazed", 1.0)),
                col,
                glass,
            );
        }
        "way" => {
            // The way in: open, with a light over it.
            kit.cased(run, h, 0.08, 0.0, 0.2, text(v, "case", "#202326|wood"));
            kit.piece(
                run,
                h.mid(),
                h.sill + 2.2,
                h.width(),
                0.07,
                -0.02,
                -0.14,
                text(v, "case", "#202326|wood"),
            );
            kit.pane(run, &Hole::rect(h.a, h.b, h.sill + 2.27, h.head), 0.1, glass);
        }
        "porch" => porch(venue, kit, run, h, v, wall_fin, glass),
        "hole" => {}
        other => {
            return Err(format!(
                "has an opening of kind `{other}`; the kinds are sash, barred, fixed, wide, door, way, porch and hole"
            ));
        }
    }
    // Steps from the footpath where it is lower than the floor.
    if matches!(kind, "door" | "way") && !venue.upper(h) {
        let foot = run.at(h.mid(), 0.3);
        let ground = venue.fall.lie(foot.x, foot.y) - 0.03;
        let count = ((h.sill - ground) / 0.17).round() as i32;
        for s in 0..(count - 1).max(0) {
            let out = 0.3 * (count - 1 - s) as f32;
            let top = ground + (h.sill - ground) * (s + 1) as f32 / count as f32;
            kit.piece(
                run,
                h.mid(),
                ground - 0.4,
                h.width() + 0.1,
                top - ground + 0.4,
                0.0,
                out,
                step,
            );
        }
        kit.piece(
            run,
            h.mid(),
            h.sill - 0.084,
            h.width(),
            0.09,
            0.03,
            -venue.skin - 0.05,
            "#4b4843|concrete",
        );
    }
    Ok(())
}

/// A deep recess with steps going up inside it to a half-glazed door.
fn porch(venue: &Venue, kit: &mut Kit, run: &Run, h: &Hole, v: &Value, wall: &str, glass: &str) {
    let deep = or(v, "deep", 1.15);
    let up = or(v, "floor", 0.0);
    let foot = run.at(h.mid(), 0.3);
    let ground = venue.fall.lie(foot.x, foot.y) - 0.03;
    let (mid, w) = (h.mid(), h.width());
    for x in [h.a - 0.04, h.b + 0.04] {
        kit.piece(
            run,
            x,
            ground - 0.3,
            0.08,
            h.head - ground + 0.38,
            -venue.skin,
            -deep,
            wall,
        );
    }
    kit.piece(run, mid, h.head, w + 0.16, 0.08, -venue.skin, -deep, wall);
    let n = 4;
    for i in 0..n {
        let top = ground + (up - ground) * (i + 1) as f32 / n as f32;
        kit.piece(
            run,
            mid,
            ground - 0.5,
            w - 0.01,
            top - ground + 0.5,
            -0.02 - i as f32 * 0.29,
            -deep,
            "#66774a|concrete",
        );
    }
    let back = run.shifted(-deep);
    let door = Hole::rect(h.a + 0.42, h.b - 0.03, up + 0.01, h.head - 0.1);
    kit.wall(&back, (h.a, h.b), (up, h.head), 0.1, &[door], wall, wall);
    kit.doors(
        &back,
        &door,
        1,
        0.02,
        Some(2.05),
        Some(1.02),
        text(v, "col", "#17191b|wood"),
        glass,
    );
}

/// The room side of outer walls: a lining behind the skin with the same openings, and the reveals between.
fn lining(venue: &Venue, kit: &mut Kit, op: &Value, y: f32) -> Result<(), String> {
    let h = get(op, "h")?;
    let upper = text(op, "storey", "lower") == "upper";
    let fin = text(op, "finish", "#cfc8b8");
    let reveal = text(op, "reveal", venue.finish("inner", "#cfc8b8"));
    for wall in rows(op, "walls")? {
        let i = wall[0] as usize;
        let run = venue.wall(i)?;
        let x = (
            wall.get(1).copied().unwrap_or(-venue.lining),
            wall.get(2).copied().unwrap_or(run.len + venue.lining),
        );
        // Heights in the room are above its own floor; the openings are in the venue's.
        let holes: Vec<Hole> = venue
            .storey(i, upper, 0.0)
            .into_iter()
            .filter(|o| o.b > x.0 && o.a < x.1)
            .collect();
        kit.ink(fin, run.plane());
        kit.sheet(&run, -venue.lining, x, (y, y + h), &holes, true);
        kit.ink(reveal, run.plane());
        for o in &holes {
            kit.reveal(&run, o, -venue.skin + 0.001, -venue.lining);
        }
        if let Some(trim) = op.get("trim").and_then(Value::as_str) {
            let inside = run.shifted(-venue.lining).reversed();
            for o in &holes {
                kit.cased(&inside, &o.flipped(run.len), 0.1, 0.035, 0.0, trim);
            }
        }
    }
    Ok(())
}

/// A hipped roof over a rectangle of the drawing, its eaves at `y`.
pub(super) fn hip(kit: &mut Kit, lo: Vec2, hi: Vec2, y: f32, pitch: f32, tiles: &str, ridge: &str) {
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    let half = w.min(d) * 0.5;
    let rise = half * pitch;
    let corners = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)].map(|c| v3(c, y));
    // The ridge runs along the longer side.
    let (r0, r1) = if w >= d {
        (Vec2::new(lo.x + half, lo.y + half), Vec2::new(hi.x - half, lo.y + half))
    } else {
        (Vec2::new(lo.x + half, lo.y + half), Vec2::new(lo.x + half, hi.y - half))
    };
    let (r0, r1) = (v3(r0, y + rise), v3(r1, y + rise));
    let (along_s, across) = (TilePlane::Xz, TilePlane::Zx);
    if w >= d {
        kit.ink(tiles, along_s);
        kit.mesh.quad_p(corners[0], corners[1], r1, r0);
        kit.mesh.quad_p(corners[2], corners[3], r0, r1);
        kit.ink(tiles, across);
        kit.mesh.tri_p(corners[1], corners[2], r1);
        kit.mesh.tri_p(corners[3], corners[0], r0);
    } else {
        kit.ink(tiles, across);
        kit.mesh.quad_p(corners[1], corners[2], r1, r0);
        kit.mesh.quad_p(corners[3], corners[0], r0, r1);
        kit.ink(tiles, along_s);
        kit.mesh.tri_p(corners[0], corners[1], r0);
        kit.mesh.tri_p(corners[2], corners[3], r1);
    }
    // Capping along the ridge and down the hips.
    kit.ink(ridge, TilePlane::Xy);
    kit.mesh.cylinder(r0, r1, 0.09, 0.09, 6, true);
    let ends = if w >= d {
        [(0, r0), (3, r0), (1, r1), (2, r1)]
    } else {
        [(0, r0), (1, r0), (2, r1), (3, r1)]
    };
    for (c, r) in ends {
        kit.mesh.cylinder(corners[c], r, 0.075, 0.075, 6, false);
    }
}

/// A rendered stack with moulded courses and a hood.
pub(super) fn chimney(kit: &mut Kit, at: Vec2, w: f32, d: f32, from: f32, top: f32, fin: &str) {
    let half = Vec2::new(w, d) * 0.5;
    kit.block(at - half, at + half, from, top - 0.9, fin);
    for (y, o, t) in [
        (top - 1.42, 0.1, 0.09),
        (top - 1.33, 0.18, 0.12),
        (top - 0.95, 0.08, 0.08),
    ] {
        let h = half + Vec2::splat(o * 0.5);
        kit.block(at - h, at + h, y, y + t, fin);
    }
    // The hood: a barrel across the stack, open at its ends.
    kit.ink(fin, TilePlane::Xy);
    let r = d * 0.43;
    let n = 10;
    for i in 0..n {
        let (a0, a1) = (i as f32 / n as f32 * PI, (i + 1) as f32 / n as f32 * PI);
        let ring = |a: f32, s: f32, k: f32| {
            v3(
                Vec2::new(at.x + s * (w * 0.5 - 0.04), at.y + cos(a) * r * k),
                top - 0.5 + sin(a) * 0.5 * k,
            )
        };
        kit.mesh.quad_p(
            ring(a0, -1.0, 1.0),
            ring(a0, 1.0, 1.0),
            ring(a1, 1.0, 1.0),
            ring(a1, -1.0, 1.0),
        );
        for s in [-1.0, 1.0] {
            // The end walls, with a dark arch in each.
            let p = [ring(a0, s, 1.0), ring(a1, s, 1.0), ring(a1, s, 0.55), ring(a0, s, 0.55)];
            if s > 0.0 {
                kit.mesh.quad_p(p[1], p[0], p[3], p[2]);
            } else {
                kit.mesh.quad_p(p[0], p[1], p[2], p[3]);
            }
        }
    }
    kit.block(
        at - half * Vec2::new(0.9, 0.86),
        at + half * Vec2::new(0.9, 0.86),
        top - 0.9,
        top - 0.5,
        fin,
    );
    kit.block(
        at - half * Vec2::new(1.02, 0.4),
        at + half * Vec2::new(1.02, 0.4),
        top - 0.86,
        top - 0.3,
        "#23251d",
    );
}

/// A street awning hung on rods: a deck between the wall and a lip, a deep fascia with lettering, lights under it.
fn awning(venue: &Venue, kit: &mut Kit, fitout: &mut Fitout, op: &Value) -> Result<(), String> {
    let (lip, wall) = (points(op, "lip")?, points(op, "wall")?);
    let (lo, hi) = (get(op, "lo")?, get(op, "hi")?);
    let fascia = text(op, "fascia", "#15181a|steel");
    let mut deck = lip.clone();
    deck.extend(wall.iter().rev());
    kit.level(&deck, lo + 0.1, true, text(op, "soffit", "#3a3e3f"));
    kit.level(&deck, hi - 0.14, false, text(op, "deck", "#6f7473|concrete"));
    let edges: Vec<Run> = lip.windows(2).map(|w| Run::new(w[0], w[1])).collect();
    for run in &edges {
        kit.piece(run, run.len * 0.5, lo, run.len + 0.06, hi - lo, -0.06, 0.0, fascia);
        kit.piece(
            run,
            run.len * 0.5,
            hi,
            run.len + 0.12,
            0.04,
            -0.1,
            0.02,
            "#a9aeac|steel",
        );
        kit.piece(
            run,
            run.len * 0.5,
            lo - 0.03,
            run.len + 0.08,
            0.04,
            -0.09,
            0.01,
            "#0f1112|steel",
        );
        // Downlights under the deck.
        let n = (run.len / 2.6).floor() as usize;
        for j in 0..n {
            let p = run.at(1.3 + j as f32 * 2.6, -0.7);
            kit.ink("#fff0d0|glow", TilePlane::Xz);
            kit.mesh
                .cylinder(v3(p, lo + 0.07), v3(p, lo + 0.099), 0.05, 0.05, 10, true);
            fitout.lamps.push(Lamp {
                p: v3(p, lo + 0.03),
                color: Vec3::new(1.0, 0.86, 0.66),
                intensity: or(op, "light", 1.6),
                radius: 0.04,
                group: "street".into(),
                cone: 150.0,
            });
        }
    }
    // The ends, back to the wall.
    for (a, b) in [(lip[0], wall[0]), (lip[lip.len() - 1], wall[wall.len() - 1])] {
        let run = Run::new(a, b);
        kit.piece(&run, run.len * 0.5, lo, run.len, hi - lo, -0.03, 0.03, fascia);
    }
    // Lettering on the fascia: { edge, x, width, text, bold }.
    if let Some(signs) = op.get("signs").and_then(Value::as_array) {
        for s in signs {
            let e = or(s, "edge", 0.0) as usize;
            let run = edges
                .get(e)
                .ok_or_else(|| format!("a sign names edge {e}; the lip has {}", edges.len()))?;
            kit.letters(
                run,
                text(s, "text", ""),
                get(s, "x")?,
                lo + (hi - lo - or(s, "height", 0.34)) * 0.5,
                or(s, "height", 0.34),
                or(s, "width", 0.0),
                0.012,
                or(s, "bold", 1.0),
                text(s, "ink", "#f4f3ee|glaze"),
            );
        }
    }
    // Rods from the wall above down to the lip: [wall, x, reach, y].
    for r in op.get("rods").map_or(Ok(Vec::new()), |_| rows(op, "rods"))? {
        let run = venue.wall(r[0] as usize)?;
        kit.pole(
            run.p(r[1], 0.02, r[3]),
            run.p(r[1] + 0.15, r[2], hi + 0.02),
            0.013,
            "#b9bdb4|steel",
        );
        kit.piece(&run, r[1], r[3] - 0.06, 0.13, 0.13, 0.0, 0.04, "#8f9a78|steel");
    }
    Ok(())
}

/// A framed picture of our own: blocks of colour laid by a seed.
fn picture(kit: &mut Kit, run: &Run, x: f32, y: f32, w: f32, h: f32, op: &Value) {
    let frame = text(op, "frame", "#2a1c14|wood");
    kit.piece(run, x, y, w, h, 0.0, 0.028, frame);
    let colours: Vec<&str> = op
        .get("colors")
        .and_then(Value::as_array)
        .map(|c| c.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let colours = if colours.is_empty() {
        vec!["#1c1412", "#7a2a1c", "#d9b45c"]
    } else {
        colours
    };
    let seed = or(op, "seed", 1.0) as u32;
    let (iw, ih) = (w - 0.07, h - 0.07);
    kit.piece(run, x, y + 0.035, iw, ih, 0.028, 0.031, colours[0]);
    let motif = text(op, "motif", "blocks");
    if motif != "blocks" {
        painted(kit, run, x, y + 0.035 + ih * 0.5, iw, ih, &colours, seed, motif);
        return;
    }
    for i in 0..7u32 {
        let r = |k: u32| hash::rand01(seed * 7 + k, i);
        let (bw, bh) = (iw * (0.15 + 0.45 * r(0)), ih * (0.12 + 0.4 * r(1)));
        let (cx, cy) = (x - iw * 0.5 + bw * 0.5 + (iw - bw) * r(2), y + 0.035 + (ih - bh) * r(3));
        kit.piece(
            run,
            cx,
            cy,
            bw,
            bh,
            0.031,
            0.0315 + 0.0004 * i as f32,
            colours[1 + i as usize % (colours.len() - 1).max(1)],
        );
    }
}

/// What a picture shows, painted in flat shapes a few tenths of a millimetre proud of its ground. `cx, cy` is its
/// centre on the wall. Every one is our own: `blooms` (flowers on a speckled ground), `bird` (a cockatoo with its
/// crest up among flowers), `shoes` (a pair of dancing shoes), `rays` (a sunburst behind a disc), `glass` (a full
/// glass) and `words` (bars of lettering-like blocks over flowers).
#[allow(clippy::too_many_arguments)]
fn painted(kit: &mut Kit, run: &Run, cx: f32, cy: f32, w: f32, h: f32, colours: &[&str], seed: u32, motif: &str) {
    let ink = |i: usize| colours[1 + i % (colours.len() - 1).max(1)];
    let r = |k: u32, i: u32| hash::rand01(seed.wrapping_mul(13).wrapping_add(k), i);
    let m = w.min(h);
    let mut out = 0.0312;
    let mut next = || {
        out += 0.0003;
        out
    };
    // A speckle of small marks over the ground, kept inside the edge.
    let speckle = |kit: &mut Kit, n: u32, out: f32| {
        for i in 0..n {
            let (u, v) = (r(40, i) - 0.5, r(41, i) - 0.5);
            let size = m * (0.012 + 0.02 * r(42, i));
            kit.blob(
                run,
                cx + u * (w - 4.0 * size),
                cy + v * (h - 4.0 * size),
                size,
                size * (0.6 + r(43, i)),
                r(44, i) * 3.0,
                out,
                ink(i as usize + 2),
            );
        }
    };
    let bloom = |kit: &mut Kit, u: f32, v: f32, size: f32, petal: &str, heart: &str, o: f32| {
        for k in 0..6 {
            let a = k as f32 / 6.0 * std::f32::consts::TAU + u * 3.0;
            kit.blob(
                run,
                cx + u * w + cos(a) * size * 0.55,
                cy + v * h + sin(a) * size * 0.55,
                size * 0.5,
                size * 0.3,
                a,
                o,
                petal,
            );
        }
        kit.blob(
            run,
            cx + u * w,
            cy + v * h,
            size * 0.3,
            size * 0.3,
            0.0,
            o + 0.0003,
            heart,
        );
    };
    match motif {
        "bird" => {
            let o = next();
            speckle(kit, 26, o);
            let (white, yellow, dark) = (colours.last().copied().unwrap_or("#f1eee4"), ink(1), "#15171b");
            let (bx, by, s) = (cx - w * 0.14, cy - h * 0.06, m * 0.27);
            let o = next();
            // The crest: feathers fanned back from the crown.
            for k in 0..6 {
                let a = 1.35 + k as f32 * 0.3;
                kit.blob(
                    run,
                    bx + cos(a) * s * 0.7,
                    by + s * 0.95 + sin(a) * s * 0.62,
                    s * 0.42,
                    s * 0.085,
                    a,
                    o,
                    yellow,
                );
            }
            let o = next();
            kit.blob(run, bx - s * 0.12, by - s * 0.25, s * 0.62, s * 1.0, 0.25, o, white);
            kit.blob(run, bx - s * 0.5, by - s * 0.75, s * 0.3, s * 0.8, 0.5, o, white);
            kit.blob(run, bx + s * 0.12, by + s * 0.72, s * 0.46, s * 0.42, 0.0, o, white);
            let o = next();
            kit.blob(run, bx + s * 0.55, by + s * 0.62, s * 0.2, s * 0.13, -0.6, o, dark);
            kit.blob(run, bx + s * 0.24, by + s * 0.8, s * 0.055, s * 0.055, 0.0, o, dark);
            kit.blob(run, bx - s * 0.2, by - s * 0.3, s * 0.3, s * 0.62, 0.3, o, "#d9d6cc");
            let o = next();
            for (i, (u, v, size)) in [
                (0.27, 0.24, 0.2),
                (-0.26, -0.3, 0.17),
                (0.2, -0.27, 0.19),
                (0.36, -0.02, 0.12),
            ]
            .into_iter()
            .enumerate()
            {
                bloom(kit, u, v, m * size, ink(i * 2), yellow, o);
            }
        }
        "shoes" => {
            let o = next();
            speckle(kit, 30, o);
            let o = next();
            for (side, tilt) in [(-1.0f32, -0.25f32), (1.0, 0.12)] {
                let (sx, sy) = (cx + side * w * 0.17, cy + h * 0.02);
                kit.blob(run, sx, sy, m * 0.12, m * 0.34, tilt, o, ink(1));
                kit.blob(
                    run,
                    sx + sin(tilt) * m * 0.2,
                    sy - cos(tilt) * m * 0.2,
                    m * 0.15,
                    m * 0.17,
                    tilt,
                    o,
                    ink(1),
                );
                kit.blob(
                    run,
                    sx - sin(tilt) * m * 0.12,
                    sy + cos(tilt) * m * 0.12,
                    m * 0.07,
                    m * 0.14,
                    tilt,
                    o + 0.0003,
                    colours[0],
                );
            }
        }
        "rays" => {
            let o = next();
            for k in 0..12 {
                let a = k as f32 / 12.0 * std::f32::consts::PI;
                kit.blob(run, cx, cy + h * 0.02, m * 0.02, m * 0.47, a, o, ink(0));
            }
            let o = next();
            kit.blob(run, cx, cy + h * 0.02, m * 0.33, m * 0.33, 0.0, o, ink(1));
            let o = next();
            kit.blob(run, cx, cy + h * 0.02, m * 0.22, m * 0.22, 0.0, o, ink(2));
            for k in 0..3 {
                kit.piece(
                    run,
                    cx,
                    cy - h * 0.42 + k as f32 * h * 0.045,
                    w * (0.7 - 0.12 * k as f32),
                    h * 0.022,
                    o,
                    o + 0.0003,
                    ink(1),
                );
            }
        }
        "glass" => {
            let o = next();
            kit.blob(run, cx, cy, m * 0.46, m * 0.5, 0.0, o, ink(0));
            let o = next();
            kit.piece(run, cx, cy - h * 0.26, w * 0.34, h * 0.5, o, o + 0.0003, ink(1));
            kit.blob(run, cx, cy - h * 0.26, w * 0.17, h * 0.03, 0.0, o, ink(1));
            let o = next();
            kit.piece(
                run,
                cx,
                cy + h * 0.24,
                w * 0.36,
                h * 0.1,
                o,
                o + 0.0003,
                colours.last().copied().unwrap_or("#f1eee4"),
            );
            kit.blob(
                run,
                cx - w * 0.07,
                cy + h * 0.33,
                w * 0.12,
                h * 0.05,
                0.0,
                o,
                colours.last().copied().unwrap_or("#f1eee4"),
            );
            kit.blob(
                run,
                cx + w * 0.08,
                cy + h * 0.34,
                w * 0.1,
                h * 0.045,
                0.0,
                o,
                colours.last().copied().unwrap_or("#f1eee4"),
            );
        }
        "words" => {
            let o = next();
            speckle(kit, 24, o);
            let o = next();
            kit.piece(
                run,
                cx - w * 0.2,
                cy + h * 0.14,
                w * 0.5,
                h * 0.26,
                o,
                o + 0.0003,
                "#101215",
            );
            let o = next();
            // Lettering stood in for by blocks: no words are copied.
            for (row, tone) in [(0.21f32, colours.last().copied().unwrap_or("#f3efe6")), (0.09, ink(1))] {
                for k in 0..7 {
                    let bw = w * (0.03 + 0.03 * r(60 + k, 1));
                    kit.piece(
                        run,
                        cx - w * 0.41 + k as f32 * w * 0.062,
                        cy + h * row,
                        bw,
                        h * 0.08,
                        o,
                        o + 0.0003,
                        tone,
                    );
                }
            }
            for (i, (u, v, size)) in [(0.3, 0.18, 0.2), (0.22, -0.26, 0.22), (-0.28, -0.27, 0.18)]
                .into_iter()
                .enumerate()
            {
                bloom(kit, u, v, m * size, ink(i * 2), ink(1), o);
            }
        }
        _ => {
            // blooms
            let o = next();
            speckle(kit, 28, o);
            let o = next();
            let n = 4 + (r(1, 0) * 3.0) as u32;
            for i in 0..n {
                let (u, v) = ((r(2, i) - 0.5) * 0.66, (r(3, i) - 0.5) * 0.66);
                bloom(
                    kit,
                    u,
                    v,
                    m * (0.13 + 0.12 * r(4, i)),
                    ink(i as usize * 2),
                    ink(i as usize * 2 + 1),
                    o + 0.0006 * i as f32,
                );
            }
        }
    }
}

/// A patterned rug on the floor: a dark border with a pale stripe and a row of diamonds, a field of small diamonds,
/// a scalloped medallion in the middle and a quarter of one in each corner. `colours` are field, border, accent, pale.
fn rug(kit: &mut Kit, lo: Vec2, hi: Vec2, y: f32, colours: &[String], seed: u32) {
    let fin = |i: usize| {
        format!(
            "{}|carpet",
            colours[i % colours.len()].split('|').next().unwrap_or("#6f7f80")
        )
    };
    let (field, border, accent, pale) = (fin(0), fin(1), fin(2), fin(3));
    let (lo, hi) = (lo.min(hi), lo.max(hi));
    let size = hi - lo;
    let b = (size.min_element() * 0.09).clamp(0.12, 0.34);
    let centre = (lo + hi) * 0.5;
    let mm = 0.0007;
    kit.block(lo, hi, y, y + 0.008, &border);
    let (flo, fhi) = (lo + Vec2::splat(b), hi - Vec2::splat(b));
    kit.level(
        &[
            flo - 0.035,
            Vec2::new(fhi.x + 0.035, flo.y - 0.035),
            fhi + 0.035,
            Vec2::new(flo.x - 0.035, fhi.y + 0.035),
        ],
        y + 0.008 + mm,
        false,
        &pale,
    );
    kit.level(
        &[flo, Vec2::new(fhi.x, flo.y), fhi, Vec2::new(flo.x, fhi.y)],
        y + 0.008 + 2.0 * mm,
        false,
        &field,
    );
    let diamond = |kit: &mut Kit, c: Vec2, r: Vec2, yy: f32, spec: &str| {
        kit.level(
            &[
                c - Vec2::new(r.x, 0.0),
                c - Vec2::new(0.0, r.y),
                c + Vec2::new(r.x, 0.0),
                c + Vec2::new(0.0, r.y),
            ],
            yy,
            false,
            spec,
        );
    };
    // Diamonds along the border.
    for (axis, n) in [
        (0usize, (size.x / 0.3).round() as usize),
        (1, (size.y / 0.3).round() as usize),
    ] {
        for i in 0..n {
            let u = (i as f32 + 0.5) / n as f32;
            for edge in [0.0, 1.0] {
                let c = if axis == 0 {
                    Vec2::new(
                        lo.x + size.x * u,
                        if edge == 0.0 { lo.y + b * 0.45 } else { hi.y - b * 0.45 },
                    )
                } else {
                    Vec2::new(
                        if edge == 0.0 { lo.x + b * 0.45 } else { hi.x - b * 0.45 },
                        lo.y + size.y * u,
                    )
                };
                diamond(
                    kit,
                    c,
                    Vec2::splat(b * 0.27),
                    y + 0.008 + mm,
                    if i % 2 == 0 { &accent } else { &pale },
                );
            }
        }
    }
    // The field: a lattice of small diamonds, left out where the medallions lie.
    let big = (fhi - flo).min_element() * 0.42;
    let step = 0.27;
    let (nx, ny) = (((fhi.x - flo.x) / step) as usize, ((fhi.y - flo.y) / step) as usize);
    for i in 0..nx {
        for j in 0..ny {
            let c = flo + Vec2::new((i as f32 + 0.5) / nx as f32, (j as f32 + 0.5) / ny as f32) * (fhi - flo);
            let corner = [flo, fhi, Vec2::new(flo.x, fhi.y), Vec2::new(fhi.x, flo.y)]
                .iter()
                .any(|k| k.distance(c) < big * 0.62);
            if c.distance(centre) < big * 1.04 || corner {
                continue;
            }
            let pick = hash::rand01(seed.wrapping_add(i as u32 * 131), j as u32);
            let tone = if (i + j) % 2 == 0 { &accent } else { &pale };
            diamond(kit, c, Vec2::splat(0.035 + 0.03 * pick), y + 0.008 + 3.0 * mm, tone);
        }
    }
    // The medallion, ring inside ring, and a quarter of it in each corner.
    let tau = std::f32::consts::TAU;
    let rings: [(f32, f32, usize, &str); 6] = [
        (0.9, 1.0, 16, &border),
        (0.82, 0.9, 16, &pale),
        (0.62, 0.8, 12, &accent),
        (0.5, 0.6, 12, &field),
        (0.3, 0.46, 8, &pale),
        (0.12, 0.2, 8, &border),
    ];
    for (k, (r0, r1, lobes, spec)) in rings.into_iter().enumerate() {
        let yy = y + 0.008 + (4 + k) as f32 * mm;
        kit.rosette(centre, yy, big * r0, big * r1, lobes, 0.0, tau, spec);
        for (c, from) in [
            (flo, 0.0),
            (Vec2::new(fhi.x, flo.y), tau * 0.25),
            (fhi, tau * 0.5),
            (Vec2::new(flo.x, fhi.y), tau * 0.75),
        ] {
            kit.rosette(
                c,
                yy,
                big * 0.6 * r0,
                big * 0.6 * r1,
                (lobes / 4).max(2),
                from,
                from + tau * 0.25,
                spec,
            );
        }
    }
}

/// The roof's eaves and gutter round an outline.
fn eaves(kit: &mut Kit, outline: &[Vec2], y: f32, reach: f32, soffit: &str, gutter: &str) {
    let out = inset(outline, -reach);
    let mut ring = out.clone();
    ring.push(out[0]);
    kit.level(&out, y, true, soffit);
    for w in ring.windows(2) {
        let run = Run::new(w[0], w[1]);
        kit.piece(&run, run.len * 0.5, y - 0.02, run.len + 0.24, 0.14, 0.0, 0.13, gutter);
    }
}

/// The yaw of an instance in the world, as a quaternion.
pub fn facing(yaw: f32) -> Quat {
    Quat::from_rotation_y(yaw)
}

// ---- nodes

fn path_param() -> ParamDef {
    ParamDef::string("path", "").doc("The venue file in the library, such as `places/warrenview/hotel.json`.")
}

fn parts_param() -> ParamDef {
    ParamDef::string("parts", "")
        .doc("Names of the parts to take, separated by spaces: `shell`, a room. Empty takes all of them.")
}

fn read(c: &Cook<'_>) -> Result<Venue, CookError> {
    let path = c.str("path");
    let bytes = c.data(path)?;
    Venue::parse(&bytes).map_err(|e| format!("{path} {e}").into())
}

fn built(c: &Cook<'_>, venue: &Venue, glow: f32) -> Result<(Kit, Fitout), CookError> {
    let parts: Vec<&str> = c.str("parts").split_whitespace().collect();
    let mut kit = Kit::new(c.str("materials"), glow);
    let mut fitout = Fitout::default();
    build(venue, &parts, &mut kit, &mut fitout).map_err(|e| format!("{} {e}", c.str("path")))?;
    Ok((kit, fitout))
}

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "venue",
            "build",
            "A measured building from a venue file: its shell to its surveyed openings, and its rooms with their joinery. One packed instance in the world, so its tiles and bricks follow its walls.",
        )
        .param(path_param())
        .param(parts_param())
        .param(ParamDef::string("materials", "venue").doc("Prefix of the material names this node makes."))
        .param(ParamDef::float("glow", 1.0).range(0.0, 20.0).doc("Strength of lamps, light boxes and other `glow` finishes. 0 by day."))
        .cook(|c| {
            let venue = read(c)?;
            let (kit, _) = built(c, &venue, c.f32("glow"))?;
            let mut out = Geometry::new();
            let proto = out.instances.add_prototype(Arc::new(kit.mesh.into_geometry()));
            out.instances.push(proto, venue.to_world());
            Ok(out.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "venue_points",
            "build",
            "Where a venue file stands its furniture: a point for each `put`, `ring` and `row` of one kind, with `orient`, `pscale`, `Cd` and `id`, ready for `copy_to_points`.",
        )
        .param(path_param())
        .param(parts_param())
        .param(ParamDef::string("what", "stool").doc("The kind of thing: the `what` of the file's operations."))
        .param(ParamDef::string("materials", "venue").doc("Unused; kept so the node reads like `venue`."))
        .cook(|c| {
            let venue = read(c)?;
            let (_, fitout) = built(c, &venue, 0.0)?;
            let m = venue.to_world();
            let turn = venue.turn.to_radians();
            let puts: Vec<&Put> = fitout.puts.iter().filter(|p| p.what == c.str("what")).collect();
            let mut geo = Geometry::new();
            geo.add_points(puts.iter().map(|p| m.transform_point3(p.p)));
            let points = geo.points_mut();
            let quats: Vec<wurld_core::Vec4> = puts
                .iter()
                .map(|p| {
                    let q = facing(p.yaw + turn);
                    wurld_core::Vec4::new(q.x, q.y, q.z, q.w)
                })
                .collect();
            points.set("orient", quats)?;
            points.set("pscale", puts.iter().map(|p| p.scale).collect::<Vec<f32>>())?;
            points.set("Cd", puts.iter().map(|p| p.tint).collect::<Vec<Vec3>>())?;
            points.set("id", puts.iter().map(|p| p.seed as i32).collect::<Vec<i32>>())?;
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "venue_lights",
            "build",
            "Adds a venue file's lamps to a scene: the `room` lamps of its bars and the `street` lamps under its awning and beside its doors.",
        )
        .input("scene", ValueType::Scene)
        .output(ValueType::Scene)
        .param(path_param())
        .param(parts_param())
        .param(ParamDef::string("materials", "venue").doc("Unused; kept so the node reads like `venue`."))
        .param(ParamDef::float("room", 1.0).range(0.0, 10.0).doc("Scales the lamps inside. Bars are lit whenever they are open."))
        .param(ParamDef::float("street", 1.0).range(0.0, 10.0).doc("Scales the lamps outside. 0 by day."))
        .cook(|c| {
            let venue = read(c)?;
            let (_, fitout) = built(c, &venue, 0.0)?;
            let m = venue.to_world();
            let mut scene: Scene = (*c.get::<Arc<Scene>>("scene")?).clone();
            for (i, lamp) in fitout.lamps.iter().enumerate() {
                let level = if lamp.group == "street" { c.f32("street") } else { c.f32("room") };
                if level <= 0.0 {
                    continue;
                }
                let position = m.transform_point3(lamp.p);
                scene.lights.push(Light {
                    name: format!("{}-{i}", lamp.group),
                    kind: if lamp.cone > 0.0 {
                        LightKind::Spot {
                            position,
                            direction: -Vec3::Y,
                            cone: lamp.cone,
                            blend: 0.5,
                        }
                    } else {
                        LightKind::Point {
                            position,
                            radius: lamp.radius,
                        }
                    },
                    color: lamp.color,
                    intensity: lamp.intensity * level,
                });
            }
            Ok(scene.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "venue_terrain",
            "build",
            "Lays the ground a venue file measured into a heightfield: the fall of the street along its front, blended into the land further out.",
        )
        .input("in", ValueType::HeightField)
        .output(ValueType::HeightField)
        .param(path_param())
        .param(ParamDef::float("inner", 60.0).range(0.0, 2000.0).doc("Within this distance of the venue, in metres, the ground is the measured one."))
        .param(ParamDef::float("outer", 140.0).range(0.0, 4000.0).doc("Beyond this distance the ground is the input's."))
        .cook(|c| {
            let venue = read(c)?;
            let mut terrain: HeightField = (*c.get::<Arc<HeightField>>("in")?).clone();
            let grid = terrain.grid();
            let old = terrain.height().clone();
            let (inner, outer) = (c.f32("inner"), c.f32("outer").max(c.f32("inner") + 0.1));
            let centre = Vec2::new(venue.at.x, -venue.at.y);
            let field = Field::from_fn(grid, |x, z| {
                let f = venue.frame(x, z);
                let w = smoothstep(inner, outer, Vec2::new(x, z).distance(centre));
                let measured = venue.lift + venue.fall.lie(f.x, f.y);
                measured + (old.linear(x, z) - measured) * w
            });
            terrain
                .set_layer(HeightField::HEIGHT, Arc::new(field))
                .map_err(|_| "the height layer does not fit its grid")?;
            Ok(terrain.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = r##"{
        "venue": 1, "frame": { "at": [10, 20], "turn": 90 },
        "floor": 3, "top": 6, "base": -0.5,
        "outline": [[0, 0], [8, 0], [8, 6], [0, 6]],
        "openings": { "0": [ { "a": 1, "b": 2, "sill": 1, "head": 2.2 }, { "a": 4, "b": 5.2, "sill": 0.05, "head": 2.6, "kind": "door", "leaves": 2 },
                             { "a": 1, "b": 2, "sill": 4, "head": 5.4, "cols": 3, "rows": 2 } ] },
        "fall": { "profile": [[0, -0.5], [8, 0]], "front": 0.04 },
        "parts": {
            "shell": { "ops": [ { "op": "shell", "lamps": [[0, 3, 2]] },
                                { "op": "hips", "rects": [[-0.5, -0.5, 8.5, 6.5]], "y": 6.1, "pitch": 30, "finish": "#94614a|rooftile" },
                                { "op": "awning", "lip": [[0, -2], [8, -2]], "wall": [[0, 0], [8, 0]], "lo": 3, "hi": 3.6,
                                  "signs": [ { "edge": 0, "x": 4, "text": "THE BAR" } ], "rods": [[0, 2, 1.9, 5.5]] } ] },
            "bar": { "y": 0.06, "ops": [ { "op": "lining", "walls": [[0]], "h": 2.9, "finish": "#aeb0ac" },
                                         { "op": "level", "poly": [[0.3, 0.3], [7.7, 0.3], [7.7, 5.7], [0.3, 5.7]], "y": 0, "finish": "#3f2a1e|boards" },
                                         { "op": "ring", "what": "stool", "at": [[4, 3, 4, 0]], "y": 0 },
                                         { "op": "row", "what": "bottle", "from": [1, 5], "to": [3, 5], "y": 1.1, "gap": 0.1 },
                                         { "op": "light", "at": [[4, 3, 2.4]], "intensity": 3 } ] }
        }
    }"##;

    #[test]
    fn a_small_venue_builds_with_its_fitout() {
        let venue = Venue::parse(SMALL.as_bytes()).unwrap();
        let mut kit = Kit::new("t", 1.0);
        let mut fitout = Fitout::default();
        build(&venue, &[], &mut kit, &mut fitout).unwrap();
        let geo = kit.mesh.into_geometry();
        geo.validate().unwrap();
        let b = geo.bounds();
        // The awning reaches 2 m in front (+z), the roof stands above the eaves.
        assert!(
            b.max.z > 1.9 && b.max.z < 2.3 && b.max.y > 7.5 && b.min.y < -0.4,
            "{b:?}"
        );
        assert_eq!(fitout.puts.iter().filter(|p| p.what == "stool").count(), 4);
        assert_eq!(fitout.puts.iter().filter(|p| p.what == "bottle").count(), 20);
        // One coach lamp, three downlights under 8 m of awning, one room lamp.
        assert_eq!(fitout.lamps.len(), 5);
        assert_eq!(fitout.lamps.iter().filter(|l| l.group == "room").count(), 1);
        // Only the bar when asked for it.
        let mut kit = Kit::new("t", 1.0);
        build(&venue, &["bar"], &mut kit, &mut Fitout::default()).unwrap();
        assert!(kit.mesh.into_geometry().bounds().max.y < 3.1);
    }

    #[test]
    fn rugs_and_painted_pictures_are_flat_and_stay_in_their_bounds() {
        let venue = Venue::parse(SMALL.as_bytes()).unwrap();
        let run = Run::new(Vec2::new(0.0, 6.0), Vec2::new(8.0, 6.0));
        for motif in ["blocks", "blooms", "bird", "shoes", "rays", "glass", "words"] {
            let mut kit = Kit::new("t", 1.0);
            let op: Value = serde_json::from_str(&format!(
                r##"{{ "motif": "{motif}", "colors": ["#241018", "#a5324a", "#c23a2e", "#e8dfca"], "seed": 3 }}"##
            ))
            .unwrap();
            picture(&mut kit, &run, 4.0, 1.0, 1.0, 1.4, &op);
            assert!(kit.error.is_none(), "{motif}: {:?}", kit.error);
            let geo = kit.mesh.into_geometry();
            geo.validate().unwrap();
            let b = geo.bounds();
            // Inside its frame, and no more than the frame's depth off the wall.
            assert!(
                b.min.x > 3.49 && b.max.x < 4.51 && b.min.y > 0.99 && b.max.y < 2.41,
                "{motif}: {b:?}"
            );
            assert!(b.max.z - b.min.z < 0.04, "{motif}: {b:?}");
            assert!(geo.num_prims() > 12, "{motif}");
        }
        let mut kit = Kit::new("t", 1.0);
        let mut fitout = Fitout::default();
        let op: Value = serde_json::from_str(r#"{ "op": "rug", "rect": [1, 1, 5, 4], "y": 0.03 }"#).unwrap();
        run_op(&venue, &mut kit, &mut fitout, "rug", &op, 0.06).unwrap();
        let geo = kit.mesh.into_geometry();
        geo.validate().unwrap();
        let b = geo.bounds();
        assert!(
            b.min.x > 0.99 && b.max.x < 5.01 && b.max.z < -0.99 && b.min.z > -4.01,
            "{b:?}"
        );
        assert!(b.min.y > 0.08 && b.max.y < 0.12, "a rug is a centimetre thick: {b:?}");
        assert!(
            geo.materials.len() == 4,
            "field, border, accent and pale: {}",
            geo.materials.len()
        );
    }

    #[test]
    fn the_frame_turns_about_its_pin() {
        let venue = Venue::parse(SMALL.as_bytes()).unwrap();
        // One metre along the front of a venue turned 90 degrees is one metre north of its pin.
        let p = venue.to_world().transform_point3(v3(Vec2::new(1.0, 0.0), 0.0));
        assert!((p - Vec3::new(10.0, 0.0, -21.0)).length() < 1e-4, "{p}");
        assert!((venue.frame(p.x, p.z) - Vec2::new(1.0, 0.0)).length() < 1e-4);
        assert!((venue.fall.lie(4.0, -5.0) - (-0.25 - 0.2)).abs() < 1e-5);
    }

    #[test]
    fn mistakes_are_named() {
        let bad = SMALL.replace("\"op\": \"hips\"", "\"op\": \"hipz\"");
        let venue = Venue::parse(bad.as_bytes()).unwrap();
        let e = build(&venue, &[], &mut Kit::new("t", 1.0), &mut Fitout::default()).unwrap_err();
        assert!(e.contains("part `shell`, operation 1") && e.contains("hipz"), "{e}");
        let venue = Venue::parse(SMALL.as_bytes()).unwrap();
        let e = build(&venue, &["cellar"], &mut Kit::new("t", 1.0), &mut Fitout::default()).unwrap_err();
        assert!(e.contains("cellar") && e.contains("bar"), "{e}");
    }
}
