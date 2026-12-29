//! A whole character: built once from a [`CharacterSpec`], then posed per frame.

use crate::extras::{Glasses, Horns};
use crate::eye::EyeLook;
use crate::face::{Expression, FaceRig};
use crate::hair::{Brows, HairStyle, Lashes, Strands, hair_color};
use crate::head::{Complexion, FaceShape, Head};
use crate::knit::{self, Knit, Sweater};
use crate::mouth;
use crate::pelt::{Grown, Pelt, Region};
use crate::sdf::{mesh, par_map};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use wurld_core::material::{PatternLayer, PatternSpace};
use wurld_core::math::{atan2, smoothstep};
use wurld_core::{Aabb, Fibre, Geometry, Mat4, Material, Pattern, Quat, Vec2, Vec3};

/// Centimetres to metres. Sculpting is in centimetres; geometry leaves in metres.
pub const UNIT: f32 = 0.01;

/// Everything that makes one character look like themselves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CharacterSpec {
    /// Prefixes the names of the materials, so several characters can share a scene.
    pub name: String,
    pub face: FaceShape,
    pub complexion: Complexion,
    pub eyes: EyeLook,
    /// The hair of the head. `null` is none.
    pub hair: Option<HairStyle>,
    pub hair_pigment: Pigment,
    pub brow_pigment: Option<Pigment>,
    /// Moustache, beard, stubble or fur.
    pub pelts: Vec<Pelt>,
    pub brows: Brows,
    pub lash_length: Lash,
    /// Width, height and depth of the body against the standard build.
    pub build: Vec3,
    /// Without a sweater the body shows, and grows any fur there is.
    pub sweater: Option<Sweater>,
    pub glasses: Option<Glasses>,
    pub horns: Option<Horns>,
}

impl Default for CharacterSpec {
    fn default() -> Self {
        Self {
            name: "character".into(),
            face: FaceShape::default(),
            complexion: Complexion::default(),
            eyes: EyeLook::default(),
            hair: Some(HairStyle::default()),
            hair_pigment: Pigment::default(),
            brow_pigment: None,
            pelts: Vec::new(),
            brows: Brows::default(),
            lash_length: Lash::default(),
            build: Vec3::ONE,
            sweater: Some(Sweater::default()),
            glasses: None,
            horns: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pigment {
    pub melanin: f32,
    pub redness: f32,
    /// A dye over the pigment. Greys are easier to reach this way.
    pub dye: Vec3,
}

impl Default for Pigment {
    fn default() -> Self {
        Self {
            melanin: 0.72,
            redness: 0.55,
            dye: Vec3::ONE,
        }
    }
}

/// Length of the longest eyelashes, in centimetres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Lash(pub f32);

impl Default for Lash {
    fn default() -> Self {
        Self(1.05)
    }
}

/// How a character holds themselves at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct CharacterPose {
    pub expression: Expression,
    /// Turn of the head on the neck.
    pub head: Quat,
    /// Where the head was a moment ago, which the tips of the hair still follow.
    pub trail: Quat,
    /// How full the lungs are, 0 to 1.
    pub breath: f32,
}

impl Default for CharacterPose {
    fn default() -> Self {
        Self {
            expression: Expression::default(),
            head: Quat::IDENTITY,
            trail: Quat::IDENTITY,
            breath: 0.0,
        }
    }
}

/// A built character at rest.
pub struct Character {
    pub head: Head,
    skin: Geometry,
    teeth: [Geometry; 2],
    tongue: Geometry,
    ball: Geometry,
    cornea: Geometry,
    hair: Option<Strands>,
    pelts: Vec<(Grown, String)>,
    body: Option<(Geometry, Vec<(Grown, String)>)>,
    dyes: [Vec3; 2],
    glasses: Option<Geometry>,
    horns: Option<Geometry>,
    name: String,
    build: Vec3,
    brows: Strands,
    lashes: Lashes,
    knit: Option<Knit>,
    materials: Vec<Arc<Material>>,
}

/// Gives every point of a strand geometry one dye.
fn dyed(geo: &mut Geometry, dye: Vec3) {
    let colors = vec![dye; geo.num_points()];
    geo.points_mut().set("Cd", colors).expect("one colour per point");
}

/// Where the head turns on the neck.
const PIVOT: Vec3 = Vec3::new(0.0, -9.5, -2.4);

impl Character {
    /// Builds the character. `detail` is the size of the skin's quads in
    /// centimetres: 0.09 for a close-up, 0.2 for the middle distance.
    pub fn build(spec: &CharacterSpec, detail: f32) -> Self {
        let head = Head::new(spec.face.clone());
        let bounds = Aabb::new(Vec3::new(-26.0, -21.0, -18.0), Vec3::new(26.0, 26.0, 18.0));
        let mut skin = mesh(&|p| head.skin(p) - head.relief(p), bounds, detail);
        let colors = par_map(skin.num_points(), |i| spec.complexion.at(&head, skin.positions()[i]));
        skin.points_mut().set("Cd", colors).expect("one colour per point");
        // Fine relief is shaded from the rest position, so pores ride on the face.
        let rest = skin.positions().iter().map(|p| *p * UNIT).collect();
        skin.points_mut()
            .set("rest", rest)
            .expect("one rest position per point");
        // Hair grows from a coarse mesh, so it stays put when `detail` changes.
        let scalp = mesh(&|p| head.scalp(p), bounds, 0.5);
        let hair = spec.hair.as_ref().map(|h| h.grow(&head, &scalp));
        let pelt_name = |i: usize| format!("{}/pelt{i}", spec.name);
        let coarse = mesh(&|p| head.skin(p), bounds, 0.3);
        let pelts = (spec.pelts.iter().enumerate())
            .map(|(i, p)| (p.grow(&head, &coarse, 4000 + 100 * i as u32), pelt_name(i)))
            .collect();
        // A bare body, with fur if the head has any.
        let body = spec.sweater.is_none().then(|| {
            let bounds = Aabb::new(Vec3::new(-20.0, -48.0, -14.0), Vec3::new(20.0, -10.0, 8.0));
            let mut skin = mesh(&knit::body, bounds, 0.3);
            let colors = vec![spec.complexion.base; skin.num_points()];
            skin.points_mut().set("Cd", colors).expect("one colour per point");
            let fur = (spec.pelts.iter().enumerate())
                .filter(|(_, p)| p.region == Region::Fur)
                .map(|(i, p)| {
                    let thick = Pelt {
                        length: p.length * 1.35,
                        ..p.clone()
                    };
                    let belly = |p: Vec3| {
                        smoothstep(5.8, 4.2, ((p.x * p.x) + 0.10 * (p.y + 30.0) * (p.y + 30.0)).sqrt())
                            * smoothstep(0.0, 2.0, p.z)
                    };
                    let lie = |p: Vec3| (Vec3::new(p.x * 0.03, -1.0, 0.05), 1.0, belly(p));
                    (
                        thick.grow_on(&skin, 6000 + 100 * i as u32, &knit::body, |_| 1.0, lie),
                        pelt_name(i),
                    )
                })
                .collect();
            (skin, fur)
        });
        let named = |name: &str, m: Material| {
            Arc::new(Material {
                name: format!("{}/{name}", spec.name),
                ..m
            })
        };
        let pigment = |melanin: f32, redness: f32| Material {
            base_color: hair_color(melanin, redness),
            roughness: 0.35,
            fibre: Some(Fibre {
                melanin,
                redness,
                ..Default::default()
            }),
            ..Default::default()
        };
        let white = Vec3::ONE;
        let brow = spec.brow_pigment.unwrap_or(Pigment {
            melanin: (spec.hair_pigment.melanin + 0.08).min(0.95),
            ..spec.hair_pigment
        });
        let mut materials = vec![
            named(
                "skin",
                Material {
                    base_color: white,
                    roughness: 0.42,
                    ior: 1.42,
                    scatter_radius: Vec3::new(0.0030, 0.0012, 0.0007),
                    // Skin's oil: a second, tighter highlight.
                    coat: 0.35,
                    coat_roughness: 0.28,
                    pattern: Some(PatternLayer {
                        pattern: Pattern::Pores {
                            size: 0.00077,
                            seed: 91,
                        },
                        space: PatternSpace::Object,
                        color: white,
                        roughness: 0.42,
                        bump: -0.0001,
                    }),
                    ..Default::default()
                },
            ),
            named(
                "teeth",
                Material {
                    base_color: white,
                    roughness: 0.18,
                    ior: 1.5,
                    coat: 1.0,
                    scatter_radius: Vec3::new(0.0012, 0.0010, 0.0008),
                    ..Default::default()
                },
            ),
            named(
                "tongue",
                Material {
                    base_color: white,
                    roughness: 0.3,
                    coat: 0.8,
                    coat_roughness: 0.15,
                    ..Default::default()
                },
            ),
            named(
                "eyeball",
                Material {
                    base_color: white,
                    roughness: 0.6,
                    ior: 1.0,
                    ..Default::default()
                },
            ),
            named(
                "cornea",
                Material {
                    roughness: 0.02,
                    // Glassier than a real cornea (1.376), for the bright catchlights of animation.
                    ior: 1.6,
                    transmission: 1.0,
                    shell: true,
                    ..Default::default()
                },
            ),
            named("hair", pigment(spec.hair_pigment.melanin, spec.hair_pigment.redness)),
            named("brows", pigment(brow.melanin, brow.redness)),
            named("lashes", pigment(0.95, 0.0)),
            named(
                "yarn",
                Material {
                    base_color: white,
                    roughness: 0.75,
                    sheen: 0.12,
                    ..Default::default()
                },
            ),
        ];
        for (i, p) in spec.pelts.iter().enumerate() {
            materials.push(named(&format!("pelt{i}"), pigment(p.melanin, p.redness)));
        }
        if let Some(g) = &spec.glasses {
            materials.push(named(
                "glasses",
                Material {
                    base_color: g.color,
                    roughness: 0.22,
                    coat: 0.6,
                    ior: 1.8,
                    ..Default::default()
                },
            ));
        }
        materials.push(named(
            "horn",
            Material {
                base_color: white,
                roughness: 0.38,
                coat: 0.3,
                coat_roughness: 0.25,
                ..Default::default()
            },
        ));
        let r = head.shape.eye_radius;
        Self {
            skin,
            teeth: [mouth::teeth(&head, true), mouth::teeth(&head, false)],
            tongue: mouth::tongue(&head),
            ball: spec.eyes.ball(r),
            cornea: spec.eyes.cornea(r),
            hair,
            pelts,
            body,
            glasses: spec.glasses.map(|g| g.build(&head)),
            horns: spec.horns.map(|h| h.build(&head)),
            dyes: [spec.hair_pigment.dye, brow.dye],
            name: spec.name.clone(),
            build: spec.build,
            brows: spec.brows.grow(&head),
            knit: spec.sweater.as_ref().map(Sweater::knit),
            lashes: Lashes::grow(&head, spec.lash_length.0),
            materials,
            head,
        }
    }

    /// Points both eyes at a target in metres in head space, for a head turned by `turn`.
    pub fn look_at(&self, e: &mut Expression, turn: Quat, target: Vec3) {
        let local = PIVOT + turn.inverse() * (target / UNIT - PIVOT);
        for (s, side) in [("Left", 1.0f32), ("Right", -1.0)] {
            let d = local - self.head.eye * Vec3::new(side, 1.0, 1.0);
            // The lids open a little outwards. Turning the eyes out part of the way with them hides
            // the white at the outer corners, which otherwise makes big eyes look crossed.
            let yaw = atan2(d.x, d.z) + side * 0.11;
            let pitch = atan2(d.y, Vec2::new(d.x, d.z).length());
            e.look_one(s, side, yaw, pitch);
        }
    }

    /// Turns a point with the head; the neck follows part of the way.
    fn nod(turn: Quat, p: Vec3) -> Vec3 {
        let w = smoothstep(-15.5, -8.0, p.y + 0.35 * p.z.min(4.0));
        PIVOT + Quat::IDENTITY.slerp(turn, w) * (p - PIVOT)
    }

    /// The character's geometry in a pose, in metres, with its materials. The
    /// same points come out in the same order for every pose.
    pub fn pose(&self, pose: &CharacterPose) -> Geometry {
        let rig = FaceRig::new(&self.head, &pose.expression);
        let turn = pose.head;
        let named = |part: &str| format!("{}/{part}", self.name);
        let solid = |rest: &Geometry, name: &str, place: &(dyn Fn(Vec3) -> Vec3 + Sync)| {
            let mut geo = rest.clone();
            let moved = par_map(geo.num_points(), |i| place(rest.positions()[i]) * UNIT);
            *geo.positions_mut() = moved;
            geo.compute_normals();
            geo.prims_mut().set_constant_str("material", &named(name));
            geo
        };
        let nod = |p: Vec3| Self::nod(turn, p);
        let stiff = |p: Vec3| PIVOT + turn * (p - PIVOT);
        let mut parts = vec![
            solid(&self.skin, "skin", &|p| nod(rig.point(p))),
            solid(&self.teeth[0], "teeth", &stiff),
            solid(&self.teeth[1], "teeth", &|p| stiff(rig.jaw_point(p))),
            solid(&self.tongue, "tongue", &|p| stiff(rig.jaw_point(p))),
        ];
        for side in [1.0f32, -1.0] {
            let gaze = rig.eye_rotation(&pose.expression, side);
            let centre = self.head.eye * Vec3::new(side, 1.0, 1.0);
            for (geo, name) in [(&self.ball, "eyeball"), (&self.cornea, "cornea")] {
                parts.push(solid(geo, name, &|p| stiff(centre + gaze * p)));
            }
        }
        if let Some(hair) = &self.hair {
            let mut geo = hair.geometry(&named("hair"), UNIT, |_, t, p| {
                let q = turn.slerp(pose.trail, 0.85 * t * t);
                (PIVOT + q * (p - PIVOT)) * UNIT
            });
            dyed(&mut geo, self.dyes[0]);
            parts.push(geo);
        }
        let grown = |g: &Grown, name: &str, place: &(dyn Fn(Vec3) -> Vec3 + Sync)| {
            let feet = par_map(g.roots.len(), |i| place(g.roots[i]));
            let mut geo = g.strands.geometry(name, UNIT, |s, _, p| {
                // Each hair keeps its shape and rides on its root.
                (feet[s] + turn * (p - g.roots[s])) * UNIT
            });
            geo.points_mut()
                .set("Cd", g.colors.clone())
                .expect("one colour per point");
            geo
        };
        for (g, name) in &self.pelts {
            parts.push(grown(g, name, &|p| nod(rig.point(p))));
        }
        for part in [&self.glasses, &self.horns].into_iter().zip(["glasses", "horn"]) {
            if let (Some(geo), name) = part {
                parts.push(solid(geo, name, &stiff));
            }
        }
        let mut brows = self
            .brows
            .geometry(&named("brows"), UNIT, |_, _, p| stiff(rig.point(p)) * UNIT);
        dyed(&mut brows, self.dyes[1]);
        parts.push(brows);
        parts.push(self.lashes.strands.geometry(&named("lashes"), UNIT, |s, _, p| {
            stiff(self.lashes.place(&rig, s, p)) * UNIT
        }));
        // Breathing lifts the chest and shoulders a little.
        let breathe = |p: Vec3| {
            let w = smoothstep(-13.0, -20.0, p.y);
            let c = Vec3::new(0.0, -15.0, -3.0);
            let p = c + (p - c) * self.build;
            p + Vec3::new(p.x * 0.012, 0.32, 0.30) * (w * pose.breath) - Vec3::Y * 1.5
        };
        if let Some(knit) = &self.knit {
            parts.push(solid(&knit.lining, "yarn", &breathe));
            let mut yarn = knit.yarn.clone();
            let moved = par_map(yarn.num_points(), |i| breathe(knit.yarn.positions()[i]) * UNIT);
            *yarn.positions_mut() = moved;
            let wide = UNIT * (self.build.x + self.build.y) * 0.5;
            if let Some(widths) = yarn.points_mut().get_mut::<f32>("width") {
                widths.iter_mut().for_each(|w| *w *= wide);
            }
            yarn.prims_mut().set_constant_str("material", &named("yarn"));
            parts.push(yarn);
            let mut fuzz = knit.fuzz.geometry(&named("yarn"), UNIT, |_, _, p| breathe(p) * UNIT);
            fuzz.points_mut()
                .set("Cd", knit.fuzz_colors.clone())
                .expect("one colour per point");
            parts.push(fuzz);
        }
        if let Some((skin, fur)) = &self.body {
            parts.push(solid(skin, "skin", &breathe));
            for (g, name) in fur {
                let mut geo = g
                    .strands
                    .geometry(name, UNIT, |s, _, p| (breathe(g.roots[s]) + p - g.roots[s]) * UNIT);
                geo.points_mut()
                    .set("Cd", g.colors.clone())
                    .expect("one colour per point");
                parts.push(geo);
            }
        }
        let mut all = Geometry::new();
        for part in &parts {
            all.merge(part).expect("parts agree on their attributes");
        }
        for m in &self.materials {
            all.materials.insert(m.name.clone(), m.clone());
        }
        all
    }

    /// The pose's geometry moved so the character's feet would be at the origin.
    pub fn standing(geo: &mut Geometry, eye_height: f32) {
        geo.transform(&Mat4::from_translation(Vec3::Y * eye_height));
    }
}
