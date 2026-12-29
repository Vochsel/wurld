//! Rope and cloth: points joined by links of fixed length, moved by
//! position-based (verlet) dynamics. Pinned points follow the input, so a
//! flag flies from a pole that moves and a rope hangs from hands that move.

use crate::sim::{Collider, colliders, frame_seconds, ground, ground_inputs, start_param};
use std::collections::BTreeSet;
use std::sync::Arc;
use wurld_anim::ground::Ground;
use wurld_core::{AttribClass, Geometry, PrimKind, Vec3, names, noise};
use wurld_graph::{Cook, CookError, NodeDef, ParamDef, Registry, ValueType};

/// Points and the links between them.
#[derive(Clone, Debug, PartialEq)]
pub struct Verlet {
    pub positions: Vec<Vec3>,
    /// Where each point was one step ago, which holds its velocity.
    pub previous: Vec<Vec3>,
    pub pinned: Vec<bool>,
    /// Two points and the length between them at rest.
    pub links: Vec<(u32, u32, f32)>,
}

/// How rope and cloth move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VerletSettings {
    pub gravity: Vec3,
    /// Velocity of the air in metres per second.
    pub wind: Vec3,
    /// How strongly the air drags the points along, per second.
    pub drag: f32,
    /// Gusts and flutter in the wind, as a fraction of its speed.
    pub turbulence: f32,
    /// Fraction of velocity lost per second inside the material.
    pub damping: f32,
    /// Passes over the links per step. More makes it stretch less.
    pub iterations: u32,
    pub substeps: u32,
    /// Half the thickness, which keeps it that far off the ground and colliders.
    pub radius: f32,
    /// Fraction of sliding speed lost where it touches something.
    pub friction: f32,
    pub seed: u32,
}

impl Default for VerletSettings {
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            wind: Vec3::ZERO,
            drag: 1.0,
            turbulence: 0.5,
            damping: 0.3,
            iterations: 12,
            substeps: 2,
            radius: 0.01,
            friction: 0.5,
            seed: 0,
        }
    }
}

impl Verlet {
    /// Points at rest where they are, with `links` between them at their
    /// present lengths times `slack`.
    pub fn new(
        positions: Vec<Vec3>,
        pinned: Vec<bool>,
        pairs: impl IntoIterator<Item = (u32, u32)>,
        slack: f32,
    ) -> Self {
        let links = pairs
            .into_iter()
            .map(|(a, b)| (a, b, positions[a as usize].distance(positions[b as usize]) * slack))
            .collect();
        Self {
            previous: positions.clone(),
            positions,
            pinned,
            links,
        }
    }

    /// Advances by `dt` seconds ending at `time`. `pins` gives where each
    /// pinned point must be now.
    pub fn step(
        &mut self,
        pins: &[Vec3],
        ground: &Ground,
        solids: &[Collider],
        settings: &VerletSettings,
        time: f32,
        dt: f32,
    ) {
        let substeps = settings.substeps.max(1);
        let h = dt / substeps as f32;
        let wind_speed = settings.wind.length();
        for step in 0..substeps {
            let now = time - dt + h * (step + 1) as f32;
            let keep = 1.0 / (1.0 + settings.damping * h);
            for i in 0..self.positions.len() {
                let p = self.positions[i];
                if self.pinned[i] {
                    // Pins move to their place over the substeps.
                    let target = pins.get(i).copied().unwrap_or(p);
                    self.previous[i] = p;
                    self.positions[i] = p + (target - p) / (substeps - step) as f32;
                    continue;
                }
                let velocity = (p - self.previous[i]) / h * keep;
                // The air: steady wind with gusts that roll along it and flutter across it.
                let mut air = settings.wind;
                if settings.turbulence > 0.0 && wind_speed > 0.0 {
                    let q = (p - settings.wind * now) * 0.35;
                    let gust = noise::perlin3(q + Vec3::Y * now * 0.2, settings.seed);
                    let flutter = noise::curl3(p * 1.3 + Vec3::new(0.0, now * 1.7, 0.0), settings.seed ^ 0x1b87_3593);
                    air += (settings.wind * gust + flutter * wind_speed * 0.6) * settings.turbulence;
                }
                let pull = settings.drag * h;
                let velocity = (velocity + settings.gravity * h + air * pull) / (1.0 + pull);
                self.previous[i] = p;
                self.positions[i] = p + velocity * h;
            }
            for _ in 0..settings.iterations.max(1) {
                for &(a, b, rest) in &self.links {
                    let (a, b) = (a as usize, b as usize);
                    let between = self.positions[b] - self.positions[a];
                    let length = between.length();
                    if length < 1e-9 {
                        continue;
                    }
                    let correction = between * ((length - rest) / length);
                    match (self.pinned[a], self.pinned[b]) {
                        (false, false) => {
                            self.positions[a] += correction * 0.5;
                            self.positions[b] -= correction * 0.5;
                        }
                        (true, false) => self.positions[b] -= correction,
                        (false, true) => self.positions[a] += correction,
                        (true, true) => {}
                    }
                }
            }
            for i in (0..self.positions.len()).filter(|&i| !self.pinned[i]) {
                let mut p = self.positions[i];
                let mut touched = false;
                let floor = ground.height(p.x, p.z) + settings.radius;
                if p.y < floor {
                    p.y = floor;
                    touched = true;
                }
                for solid in solids {
                    if let Some((out, _)) = solid.push_out(p, settings.radius) {
                        p = out;
                        touched = true;
                    }
                }
                if touched {
                    // Friction: what touches something keeps less of its slide.
                    let slide = p - self.previous[i];
                    self.previous[i] = p - slide * (1.0 - settings.friction).clamp(0.0, 1.0);
                }
                self.positions[i] = p;
            }
        }
    }

    /// Velocity of each point, for motion blur.
    pub fn velocities(&self, dt: f32, substeps: u32) -> Vec<Vec3> {
        let h = dt / substeps.max(1) as f32;
        self.positions
            .iter()
            .zip(&self.previous)
            .map(|(p, q)| (*p - *q) / h)
            .collect()
    }
}

/// Which points of a geometry are held.
fn pins(geometry: &Geometry, rule: &str) -> Vec<bool> {
    let n = geometry.num_points();
    let mut pinned = vec![false; n];
    if let Some(group) = geometry.group(AttribClass::Point, "pin") {
        for (flag, member) in pinned.iter_mut().zip(group) {
            *flag = *member != 0;
        }
    }
    let bounds = geometry.bounds();
    let eps = bounds.size().max_element() * 1e-3 + 1e-5;
    let p = geometry.positions();
    match rule {
        "top" => (0..n)
            .filter(|&i| p[i].y > bounds.max.y - eps)
            .for_each(|i| pinned[i] = true),
        "left" => (0..n)
            .filter(|&i| p[i].x < bounds.min.x + eps)
            .for_each(|i| pinned[i] = true),
        "corners" => {
            // The two ends of the top edge.
            let top: Vec<usize> = (0..n).filter(|&i| p[i].y > bounds.max.y - eps).collect();
            let key = |i: &usize| p[*i].x + p[*i].z * 1e-3;
            let (low, high) = (
                top.iter().copied().min_by(|a, b| key(a).total_cmp(&key(b))),
                top.iter().copied().max_by(|a, b| key(a).total_cmp(&key(b))),
            );
            for i in [low, high].into_iter().flatten() {
                pinned[i] = true;
            }
        }
        "start" | "end" | "both" => {
            for prim in (0..geometry.num_prims()).filter(|&prim| geometry.prim_kind(prim) == PrimKind::Polyline) {
                let points = geometry.prim_points(prim);
                if rule != "end" {
                    pinned[points[0] as usize] = true;
                }
                if rule != "start" {
                    pinned[points[points.len() - 1] as usize] = true;
                }
            }
        }
        _ => {}
    }
    pinned
}

/// The links of a geometry: along its polylines, and round its polygons
/// with a link across each quad both ways so it cannot shear flat.
fn links(geometry: &Geometry) -> Vec<(u32, u32)> {
    let mut pairs = BTreeSet::new();
    let mut add = |a: u32, b: u32| {
        if a != b {
            pairs.insert((a.min(b), a.max(b)));
        }
    };
    for prim in 0..geometry.num_prims() {
        let points = geometry.prim_points(prim);
        match geometry.prim_kind(prim) {
            PrimKind::Polyline => points.windows(2).for_each(|w| add(w[0], w[1])),
            PrimKind::Polygon => {
                for k in 0..points.len() {
                    add(points[k], points[(k + 1) % points.len()]);
                }
                if points.len() == 4 {
                    add(points[0], points[2]);
                    add(points[1], points[3]);
                }
            }
        }
    }
    pairs.into_iter().collect()
}

fn settings(c: &Cook) -> VerletSettings {
    VerletSettings {
        gravity: c.vec3("gravity"),
        wind: c.vec3("wind"),
        drag: c.f32("drag"),
        turbulence: c.f32("turbulence"),
        damping: c.f32("damping"),
        iterations: c.usize("iterations") as u32,
        substeps: c.usize("substeps") as u32,
        radius: c.f32("thickness") * 0.5,
        friction: c.f32("friction"),
        seed: c.seed("seed"),
    }
}

/// One frame of a rope or cloth node: steps the stored body, or makes it
/// from the input on the first frame, and returns the input moved to it.
fn simulate(c: &mut Cook, input: &str, slack: f32) -> Result<Geometry, CookError> {
    let geometry = c.get::<Arc<Geometry>>(input)?;
    let settings = settings(c);
    let pinned = pins(&geometry, c.str("pin"));
    let body = match c
        .state::<Verlet>()
        .filter(|b| b.positions.len() == geometry.num_points())
    {
        None => Verlet::new(geometry.positions().to_vec(), pinned, links(&geometry), slack),
        Some(before) => {
            let mut body = before.clone();
            body.pinned = pinned;
            body.step(
                geometry.positions(),
                &ground(c)?,
                &colliders(c)?,
                &settings,
                c.time() as f32,
                frame_seconds(c),
            );
            body
        }
    };
    let mut out = (*geometry).clone();
    out.positions_mut().copy_from_slice(&body.positions);
    out.points_mut()
        .set(names::V, body.velocities(frame_seconds(c), settings.substeps))?;
    c.set_state(body);
    Ok(out)
}

fn shared_params(def: NodeDef, pin: &[&str], pin_doc: &str, thickness: f64) -> NodeDef {
    ground_inputs(def.optional_input("collider", ValueType::Geometry))
        .param(start_param(0))
        .param(ParamDef::choice("pin", pin).doc(pin_doc))
        .param(ParamDef::vec3("gravity", [0.0, -9.81, 0.0]).doc("Acceleration in metres per second squared."))
        .param(ParamDef::vec3("wind", [0.0, 0.0, 0.0]).doc("Velocity of the air in metres per second."))
        .param(
            ParamDef::float("drag", 1.0)
                .range(0.0, 30.0)
                .doc("How strongly the air carries it along, per second: 0.5 for heavy rope, 4 for silk."),
        )
        .param(
            ParamDef::float("turbulence", 0.5)
                .range(0.0, 3.0)
                .doc("Gusts and flutter in the wind, as a fraction of its speed."),
        )
        .param(
            ParamDef::float("damping", 0.3)
                .range(0.0, 10.0)
                .doc("Fraction of its own motion lost per second. More makes it heavier and calmer."),
        )
        .param(
            ParamDef::int("iterations", 12)
                .range(1.0, 200.0)
                .doc("Passes over the links per step. More makes it stretch less."),
        )
        .param(
            ParamDef::int("substeps", 2)
                .range(1.0, 16.0)
                .doc("Steps per frame. More for fast motion and fine meshes."),
        )
        .param(
            ParamDef::float("thickness", thickness)
                .range(0.0, 1.0)
                .doc("Thickness in metres, which keeps it that far off the ground and colliders."),
        )
        .param(
            ParamDef::float("friction", 0.5)
                .range(0.0, 1.0)
                .doc("Fraction of sliding speed lost where it touches something."),
        )
        .param(ParamDef::int("seed", 0).doc("Changes the gusts."))
        .feedback()
}

pub fn register(registry: &mut Registry) {
    registry.add(
        shared_params(
            NodeDef::new(
                "rope",
                "fx",
                "Hangs and swings curves as rope, chain, cable or vine: each polyline keeps its length, falls under gravity, blows in the wind and drapes over the ground and colliders. Pinned ends follow the input curve, so they can be animated.",
            )
            .input("curve", ValueType::Geometry),
            &["both", "start", "end", "none"],
            "Which ends of each curve are held: `both`, the `start`, the `end`, or `none`. Points in the group `pin` are always held.",
            0.03,
        )
        .param(ParamDef::float("slack", 1.05).range(0.5, 3.0).doc("Length of the rope as a multiple of the curve's: above 1 it sags, below 1 it is taut."))
        .cook(|c| {
            let slack = c.f32("slack");
            let mut out = simulate(c, "curve", slack)?;
            let n = out.num_points();
            if !out.points().has("width") {
                out.points_mut().set("width", vec![c.f32("thickness"); n])?;
            }
            Ok(out.into())
        }),
    );
    registry.add(
        shared_params(
            NodeDef::new(
                "cloth",
                "fx",
                "Makes a mesh behave as cloth: a flag, a sail, a curtain, washing on a line. It keeps its size, falls, flies in the wind and drapes over the ground and colliders. Pinned points follow the input mesh, so a flag follows its pole. Use a mesh of even quads, about 20 to 60 across.",
            )
            .input("mesh", ValueType::Geometry),
            &["top", "left", "corners", "none"],
            "Which points are held: the `top` edge (a curtain), the `left` edge (a flag on its pole, at the lowest x), the two top `corners` (washing), or `none`. Points in the group `pin` are always held.",
            0.01,
        )
        .cook(|c| {
            let mut out = simulate(c, "mesh", 1.0)?;
            out.compute_normals();
            Ok(out.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rope(points: usize, length: f32) -> Verlet {
        let positions: Vec<Vec3> = (0..points)
            .map(|i| Vec3::new(i as f32 / (points - 1) as f32 * length, 5.0, 0.0))
            .collect();
        let mut pinned = vec![false; points];
        pinned[0] = true;
        Verlet::new(positions, pinned, (0..points as u32 - 1).map(|i| (i, i + 1)), 1.0)
    }

    fn run(body: &mut Verlet, frames: usize, settings: &VerletSettings, ground: &Ground) {
        let pins = body.positions.clone();
        for frame in 0..frames {
            body.step(&pins, ground, &[], settings, (frame + 1) as f32 / 24.0, 1.0 / 24.0);
        }
    }

    #[test]
    fn a_rope_held_at_one_end_swings_down_and_hangs() {
        let mut body = rope(21, 2.0);
        let settings = VerletSettings {
            iterations: 30,
            damping: 2.0,
            ..Default::default()
        };
        run(&mut body, 400, &settings, &Ground::Flat(0.0));
        assert_eq!(body.positions[0], Vec3::new(0.0, 5.0, 0.0));
        let end = body.positions[20];
        assert!(end.distance(Vec3::new(0.0, 3.0, 0.0)) < 0.12, "hanging end at {end:?}");
        // It has kept its length.
        let length: f32 = body.positions.windows(2).map(|w| w[0].distance(w[1])).sum();
        assert!((length - 2.0).abs() < 0.06, "length {length}");
    }

    #[test]
    fn a_long_rope_lies_on_the_ground() {
        let mut body = rope(31, 8.0);
        let settings = VerletSettings {
            radius: 0.02,
            ..Default::default()
        };
        run(&mut body, 300, &settings, &Ground::Flat(0.0));
        assert!(body.positions.iter().all(|p| p.y >= 0.02 - 1e-5 && p.is_finite()));
        assert!(body.positions.iter().filter(|p| p.y < 0.03).count() >= 8);
    }

    #[test]
    fn wind_blows_a_hanging_rope_downwind() {
        let mut still = rope(11, 1.0);
        let mut blown = still.clone();
        let calm = VerletSettings {
            damping: 2.0,
            turbulence: 0.0,
            ..Default::default()
        };
        run(&mut still, 300, &calm, &Ground::Flat(0.0));
        run(
            &mut blown,
            300,
            &VerletSettings {
                wind: Vec3::new(0.0, 0.0, 6.0),
                drag: 3.0,
                ..calm
            },
            &Ground::Flat(0.0),
        );
        assert!(still.positions[10].z.abs() < 0.02);
        assert!(blown.positions[10].z > 0.4, "blown to {:?}", blown.positions[10]);
    }

    #[test]
    fn pins_and_links_come_from_the_geometry() {
        // A 3 by 3 sheet of quads standing upright.
        let mut sheet = Geometry::new();
        let first = sheet.add_points((0..16).map(|i| Vec3::new((i % 4) as f32, (i / 4) as f32, 0.0)));
        for j in 0..3u32 {
            for i in 0..3u32 {
                let a = first + j * 4 + i;
                sheet.add_polygon(&[a, a + 1, a + 5, a + 4]);
            }
        }
        // 24 edges and two diagonals in each of 9 quads.
        assert_eq!(links(&sheet).len(), 24 + 18);
        assert_eq!(pins(&sheet, "top").iter().filter(|p| **p).count(), 4);
        assert_eq!(pins(&sheet, "left").iter().filter(|p| **p).count(), 4);
        let corners = pins(&sheet, "corners");
        assert!(corners[12] && corners[15] && corners.iter().filter(|p| **p).count() == 2);
        assert_eq!(pins(&sheet, "none").iter().filter(|p| **p).count(), 0);
        // A curtain hung by its top keeps its size and stays under the rail.
        let mut body = Verlet::new(sheet.positions().to_vec(), pins(&sheet, "top"), links(&sheet), 1.0);
        let settings = VerletSettings {
            wind: Vec3::new(0.0, 0.0, 3.0),
            ..Default::default()
        };
        run(&mut body, 120, &settings, &Ground::Flat(-10.0));
        assert!(body.positions.iter().all(|p| p.y <= 3.0 + 0.05));
        assert!(body.positions[0].z.abs() > 0.05, "the hem moves in the wind");
        let stretch = body
            .links
            .iter()
            .map(|&(a, b, rest)| body.positions[a as usize].distance(body.positions[b as usize]) / rest)
            .fold(0.0f32, f32::max);
        assert!(stretch < 1.08, "stretched by {stretch}");
    }
}
