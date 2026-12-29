//! A whole character: built once from a [`CharacterSpec`], then posed per frame.

use crate::eye::EyeLook;
use crate::face::{Expression, FaceRig};
use crate::hair::{Brows, HairStyle, Lashes, Strands, hair_color};
use crate::head::{Complexion, FaceShape, Head};
use crate::knit::{Knit, Sweater};
use crate::mouth;
use crate::sdf::{mesh, par_map};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use wurld_core::math::{atan2, smoothstep};
use wurld_core::{Aabb, Fibre, Geometry, Mat4, Material, Quat, Vec2, Vec3};

/// Centimetres to metres. Sculpting is in centimetres; geometry leaves in metres.
pub const UNIT: f32 = 0.01;

/// Everything that makes one character look like themselves.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CharacterSpec {
    pub face: FaceShape,
    pub complexion: Complexion,
    pub eyes: EyeLook,
    pub hair: HairStyle,
    pub hair_pigment: Pigment,
    pub brows: Brows,
    pub lash_length: Lash,
    pub sweater: Sweater,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pigment {
    pub melanin: f32,
    pub redness: f32,
}

impl Default for Pigment {
    fn default() -> Self {
        Self {
            melanin: 0.72,
            redness: 0.55,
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
    hair: Strands,
    brows: Strands,
    lashes: Lashes,
    knit: Knit,
    materials: Vec<Arc<Material>>,
}

/// Where the head turns on the neck.
const PIVOT: Vec3 = Vec3::new(0.0, -9.5, -2.4);

impl Character {
    /// Builds the character. `detail` is the size of the skin's quads in
    /// centimetres: 0.09 for a close-up, 0.2 for the middle distance.
    pub fn build(spec: &CharacterSpec, detail: f32) -> Self {
        let head = Head::new(spec.face.clone());
        let bounds = Aabb::new(Vec3::new(-14.0, -21.0, -14.0), Vec3::new(14.0, 16.0, 14.0));
        let mut skin = mesh(&|p| head.skin(p) - head.relief(p), bounds, detail);
        let colors = par_map(skin.num_points(), |i| spec.complexion.at(&head, skin.positions()[i]));
        skin.points_mut().set("Cd", colors).expect("one colour per point");
        // Fine relief is shaded from the rest position, so pores ride on the face.
        let rest = skin.positions().to_vec();
        skin.points_mut()
            .set("rest", rest)
            .expect("one rest position per point");
        // Hair grows from a coarse mesh, so it stays put when `detail` changes.
        let scalp = mesh(&|p| head.scalp(p), bounds, 0.5);
        let hair = spec.hair.grow(&head, &scalp);
        let named = |name: &str, m: Material| Arc::new(Material { name: name.into(), ..m });
        let pigment = |melanin: f32| Material {
            base_color: hair_color(melanin, spec.hair_pigment.redness),
            roughness: 0.35,
            fibre: Some(Fibre {
                melanin,
                redness: spec.hair_pigment.redness,
                ..Default::default()
            }),
            ..Default::default()
        };
        let white = Vec3::ONE;
        let materials = vec![
            named(
                "character/skin",
                Material {
                    base_color: white,
                    roughness: 0.42,
                    ior: 1.42,
                    scatter_radius: Vec3::new(0.0030, 0.0012, 0.0007),
                    ..Default::default()
                },
            ),
            named(
                "character/teeth",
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
                "character/tongue",
                Material {
                    base_color: white,
                    roughness: 0.3,
                    coat: 0.8,
                    coat_roughness: 0.15,
                    ..Default::default()
                },
            ),
            named(
                "character/eyeball",
                Material {
                    base_color: white,
                    roughness: 0.6,
                    ior: 1.0,
                    ..Default::default()
                },
            ),
            named(
                "character/cornea",
                Material {
                    roughness: 0.02,
                    ior: 1.376,
                    transmission: 1.0,
                    shell: true,
                    ..Default::default()
                },
            ),
            named("character/hair", pigment(spec.hair_pigment.melanin)),
            named("character/brows", pigment((spec.hair_pigment.melanin + 0.08).min(0.95))),
            named("character/lashes", pigment(0.95)),
            named(
                "character/yarn",
                Material {
                    base_color: white,
                    roughness: 0.75,
                    sheen: 1.0,
                    ..Default::default()
                },
            ),
        ];
        let r = head.shape.eye_radius;
        Self {
            skin,
            teeth: [mouth::teeth(&head, true), mouth::teeth(&head, false)],
            tongue: mouth::tongue(&head),
            ball: spec.eyes.ball(r),
            cornea: spec.eyes.cornea(r),
            hair,
            brows: spec.brows.grow(&head),
            knit: spec.sweater.knit(),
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
            let yaw = atan2(d.x, d.z);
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
        let solid = |rest: &Geometry, name: &str, place: &(dyn Fn(Vec3) -> Vec3 + Sync)| {
            let mut geo = rest.clone();
            let moved = par_map(geo.num_points(), |i| place(rest.positions()[i]) * UNIT);
            *geo.positions_mut() = moved;
            geo.compute_normals();
            geo.prims_mut().set_constant_str("material", name);
            geo
        };
        let nod = |p: Vec3| Self::nod(turn, p);
        let stiff = |p: Vec3| PIVOT + turn * (p - PIVOT);
        let mut parts = vec![
            solid(&self.skin, "character/skin", &|p| nod(rig.point(p))),
            solid(&self.teeth[0], "character/teeth", &stiff),
            solid(&self.teeth[1], "character/teeth", &|p| stiff(rig.jaw_point(p))),
            solid(&self.tongue, "character/tongue", &|p| stiff(rig.jaw_point(p))),
        ];
        for side in [1.0f32, -1.0] {
            let gaze = rig.eye_rotation(&pose.expression, side);
            let centre = self.head.eye * Vec3::new(side, 1.0, 1.0);
            for (geo, name) in [(&self.ball, "character/eyeball"), (&self.cornea, "character/cornea")] {
                parts.push(solid(geo, name, &|p| stiff(centre + gaze * p)));
            }
        }
        parts.push(self.hair.geometry("character/hair", UNIT, |_, t, p| {
            let q = turn.slerp(pose.trail, 0.85 * t * t);
            (PIVOT + q * (p - PIVOT)) * UNIT
        }));
        parts.push(
            self.brows
                .geometry("character/brows", UNIT, |_, _, p| stiff(rig.point(p)) * UNIT),
        );
        parts.push(self.lashes.strands.geometry("character/lashes", UNIT, |s, _, p| {
            stiff(self.lashes.place(&rig, s, p)) * UNIT
        }));
        // Breathing lifts the chest and shoulders a little.
        let breathe = |p: Vec3| {
            let w = smoothstep(-13.0, -20.0, p.y);
            p + Vec3::new(p.x * 0.012, 0.32, 0.30) * (w * pose.breath) - Vec3::Y * 1.5
        };
        parts.push(solid(&self.knit.lining, "character/yarn", &breathe));
        let mut yarn = self.knit.yarn.clone();
        let moved = par_map(yarn.num_points(), |i| breathe(self.knit.yarn.positions()[i]) * UNIT);
        *yarn.positions_mut() = moved;
        if let Some(widths) = yarn.points_mut().get_mut::<f32>("pscale") {
            widths.iter_mut().for_each(|w| *w *= UNIT);
        }
        yarn.prims_mut().set_constant_str("material", "character/yarn");
        parts.push(yarn);
        let mut fuzz = self
            .knit
            .fuzz
            .geometry("character/yarn", UNIT, |_, _, p| breathe(p) * UNIT);
        fuzz.points_mut()
            .set("Cd", self.knit.fuzz_colors.clone())
            .expect("one colour per point");
        parts.push(fuzz);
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
