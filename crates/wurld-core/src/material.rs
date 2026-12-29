//! Principled PBR materials with optional procedural patterns, so assets
//! need no texture files.

use crate::math::{Vec2, Vec3, atan2, lerp, smoothstep};
use crate::noise::{NoiseSpec, perlin3, worley3};
use serde::{Deserialize, Serialize};

/// An image file, relative to the file that names it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Texture {
    pub uri: String,
    /// Repeats per unit of `uv`.
    #[serde(default = "one2")]
    pub scale: Vec2,
}

fn one2() -> Vec2 {
    Vec2::ONE
}

/// Which position a pattern is evaluated at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatternSpace {
    /// The prototype's own space: the pattern follows each instance.
    #[default]
    Object,
    /// World space: the pattern runs across neighbouring objects.
    World,
}

/// A procedural mask in `[0, 1]` over 3D space. Renderers evaluate it per
/// shading point with [`Pattern::eval`], or port that function to a shader.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pattern {
    Noise {
        noise: NoiseSpec,
    },
    /// Running-bond bricks in the XY plane, repeated along Z. 1 in the mortar.
    Bricks {
        size: Vec3,
        mortar: f32,
    },
    /// Growth rings around the Y axis.
    Wood {
        ring: f32,
        wobble: f32,
        seed: u32,
    },
    /// Streaks stretched along Y, like brushed metal or sawn timber.
    Grain {
        scale: f32,
        stretch: f32,
        seed: u32,
    },
    /// Alternating cubes of `size` metres.
    Checker {
        size: f32,
    },
    /// Parallel bands across `direction`, repeating every `width` metres:
    /// corrugated iron, boards with grooves, awning stripes. The mask is 1
    /// for the first `duty` fraction of each band and 0 for the rest.
    Stripes {
        direction: Vec3,
        width: f32,
        duty: f32,
    },
    /// Rectangular units laid in courses in one plane: wall and floor tiles,
    /// bricks, pavers, weatherboards, floor boards. The mask is 1 in the
    /// joints. Inside each unit it is a level of its own between 0 and
    /// `variation`, so every brick or board takes a slightly different tone.
    /// `bond` shifts each course along by that fraction of a unit: 0 stacks
    /// them, 0.5 is running bond.
    Tiles {
        plane: TilePlane,
        /// Length along the course and height of a course, in metres.
        size: Vec2,
        /// Width of the joint in metres.
        gap: f32,
        bond: f32,
        variation: f32,
        seed: u32,
    },
    /// Skin close up: pits about `size` metres apart, over finer and
    /// broader unevenness. 1 at the bottom of a pore.
    Pores {
        size: f32,
        seed: u32,
    },
}

/// The plane a [`Pattern::Tiles`] is laid in: courses run along the first
/// axis and stack along the second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TilePlane {
    /// A wall that runs along X.
    #[default]
    Xy,
    /// A wall that runs along Z.
    Zy,
    /// A floor: courses along X, stacking along Z.
    Xz,
    /// A floor with courses along Z.
    Zx,
}

impl Pattern {
    /// The mask at a position in metres.
    pub fn eval(&self, p: Vec3) -> f32 {
        match *self {
            Pattern::Noise { noise } => noise.sample(p),
            Pattern::Bricks { size, mortar } => {
                let row = (p.y / size.y).floor();
                let layer = (p.z / size.z).floor();
                let shift = 0.5 * (row + layer).rem_euclid(2.0);
                let cell = Vec3::new(p.x / size.x + shift, p.y / size.y, p.z / size.z);
                let f = (cell - cell.floor() - 0.5).abs() * size;
                let edge = (size * 0.5 - f).min_element();
                1.0 - smoothstep(mortar * 0.5, mortar * 0.5 + 0.002, edge)
            }
            Pattern::Wood { ring, wobble, seed } => {
                let noise = NoiseSpec {
                    seed,
                    frequency: 0.6 / ring.max(1e-4),
                    octaves: 2,
                    ..Default::default()
                };
                let radius = Vec2::new(p.x, p.z).length() + wobble * ring * noise.sample_signed(p);
                let t = radius / ring.max(1e-4);
                let f = t - t.floor();
                // A slow rise through the early wood and a sharp dark late ring.
                smoothstep(0.0, 0.8, f) * (1.0 - smoothstep(0.8, 1.0, f))
            }
            Pattern::Grain { scale, stretch, seed } => {
                let noise = NoiseSpec {
                    seed,
                    frequency: 1.0 / scale.max(1e-4),
                    octaves: 3,
                    ..Default::default()
                };
                let angle = atan2(p.z, p.x) * 0.05;
                noise.sample(Vec3::new(p.x, p.y / stretch.max(1e-4) + angle, p.z))
            }
            Pattern::Checker { size } => {
                let c = (p / size).floor();
                (c.x + c.y + c.z).rem_euclid(2.0)
            }
            Pattern::Stripes { direction, width, duty } => {
                let t = p.dot(direction.normalize_or(Vec3::X)) / width.max(1e-4);
                let f = t - t.floor();
                // Soft edges a twentieth of a band wide, so the bump has a slope.
                let (duty, soft) = (duty.clamp(0.02, 0.98), 0.05);
                smoothstep(0.0, soft, f) * (1.0 - smoothstep(duty, duty + soft, f))
            }
            Pattern::Tiles {
                plane,
                size,
                gap,
                bond,
                variation,
                seed,
            } => {
                let (u, v) = match plane {
                    TilePlane::Xy => (p.x, p.y),
                    TilePlane::Zy => (p.z, p.y),
                    TilePlane::Xz => (p.x, p.z),
                    TilePlane::Zx => (p.z, p.x),
                };
                let size = size.max(Vec2::splat(1e-4));
                let row = (v / size.y).floor();
                let along = u / size.x + bond * row;
                let column = along.floor();
                let (fu, fv) = (along - column, v / size.y - row);
                let edge = (fu.min(1.0 - fu) * size.x).min(fv.min(1.0 - fv) * size.y);
                let joint = 1.0 - smoothstep(gap * 0.5, gap * 0.5 + 0.002, edge);
                let tone = variation.clamp(0.0, 1.0)
                    * crate::hash::unit_f32(crate::hash::hash_coords(seed, column as i32, row as i32, 0));
                tone + (1.0 - tone) * joint
            }
            Pattern::Pores { size, seed } => {
                let q = p / size.max(1e-5);
                let pit = (0.35 - worley3(q, seed)).max(0.0) * 1.3;
                let fine = perlin3(q * 2.0, seed ^ 1) * 0.16 + perlin3(q * 0.46, seed ^ 2) * 0.3;
                (0.4 + pit - fine).clamp(0.0, 1.0)
            }
        }
    }
}

/// A pattern and what it changes. Where the mask is 0 the material's own
/// values apply; where it is 1 these do.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PatternLayer {
    pub pattern: Pattern,
    #[serde(default)]
    pub space: PatternSpace,
    pub color: Vec3,
    pub roughness: f32,
    /// Height in metres of the mask, for bump shading. Negative for grooves.
    #[serde(default)]
    pub bump: f32,
}

/// The surface values at one shading point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatternSample {
    pub base_color: Vec3,
    pub roughness: f32,
    /// Bump height in metres. Renderers take its gradient to tilt the normal.
    pub height: f32,
}

/// The light-scattering of a single fibre: hair, fur or eyelashes. It applies
/// to polylines, which renderers draw as round curves of diameter `width`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fibre {
    /// Pigment, from 0 (white) to 1 (black).
    pub melanin: f32,
    /// Share of the pigment that is red.
    pub redness: f32,
    /// Roughness along the fibre, which spreads the highlight.
    pub roughness: f32,
    /// Roughness around the fibre: low is glassy, high is matt.
    pub radial_roughness: f32,
    /// Tilt of the cuticle scales, in degrees. It parts the two highlights.
    pub tilt: f32,
    /// Strength of the white highlight off the surface. 1 is a clean, smooth
    /// fibre; less keeps dark hair dark, as grooming and dust do.
    pub shine: f32,
}

impl Default for Fibre {
    fn default() -> Self {
        Self {
            melanin: 0.6,
            redness: 0.3,
            roughness: 0.28,
            radial_roughness: 0.35,
            tilt: 2.0,
            shine: 0.4,
        }
    }
}

/// A principled surface. Colours are linear.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Material {
    pub name: String,
    pub base_color: Vec3,
    pub roughness: f32,
    pub metallic: f32,
    /// Fraction of light refracted through the surface (glass, water).
    pub transmission: f32,
    pub ior: f32,
    /// Emitted radiance.
    pub emission: Vec3,
    /// Fraction of diffuse light that passes through a thin surface, as in leaves.
    pub subsurface: f32,
    pub subsurface_color: Vec3,
    /// How far light travels under the surface of a solid, per colour
    /// channel, in metres. Skin is about `[0.004, 0.0015, 0.0008]`. Zero is an
    /// opaque surface. This is separate from `subsurface`, which is for sheets.
    pub scatter_radius: Vec3,
    /// A clear layer on top, such as varnish, saliva or tears.
    pub coat: f32,
    pub coat_roughness: f32,
    /// Soft light caught by the fuzz of cloth at grazing angles.
    pub sheen: f32,
    pub sheen_roughness: f32,
    /// A thin clear shell: it reflects, and lets the rest of the light through
    /// without bending it. For corneas, bubbles and window panes.
    pub shell: bool,
    /// Shades polylines as fibres. The colour then comes from the pigment.
    pub fibre: Option<Fibre>,
    /// Coverage. Below 1 the surface is cut out stochastically.
    pub alpha: f32,
    pub double_sided: bool,
    pub pattern: Option<PatternLayer>,
    pub base_color_texture: Option<Texture>,
    pub normal_texture: Option<Texture>,
    /// Occlusion (R), roughness (G), metallic (B), as in glTF.
    pub orm_texture: Option<Texture>,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: String::new(),
            base_color: Vec3::splat(0.8),
            roughness: 0.5,
            metallic: 0.0,
            transmission: 0.0,
            ior: 1.45,
            emission: Vec3::ZERO,
            subsurface: 0.0,
            subsurface_color: Vec3::ONE,
            scatter_radius: Vec3::ZERO,
            coat: 0.0,
            coat_roughness: 0.05,
            sheen: 0.0,
            sheen_roughness: 0.5,
            shell: false,
            fibre: None,
            alpha: 1.0,
            double_sided: false,
            pattern: None,
            base_color_texture: None,
            normal_texture: None,
            orm_texture: None,
        }
    }
}

impl Material {
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            ..Default::default()
        }
    }

    /// Base colour, roughness and bump height after the procedural pattern.
    /// Textures are not applied here.
    pub fn sample(&self, object_position: Vec3, world_position: Vec3) -> PatternSample {
        match &self.pattern {
            None => PatternSample {
                base_color: self.base_color,
                roughness: self.roughness,
                height: 0.0,
            },
            Some(layer) => {
                let t = layer.pattern.eval(match layer.space {
                    PatternSpace::Object => object_position,
                    PatternSpace::World => world_position,
                });
                PatternSample {
                    base_color: self.base_color.lerp(layer.color, t),
                    roughness: lerp(self.roughness, layer.roughness, t),
                    height: layer.bump * t,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_stay_in_range() {
        let patterns = [
            Pattern::Noise {
                noise: NoiseSpec::default(),
            },
            Pattern::Bricks {
                size: Vec3::new(0.23, 0.076, 0.11),
                mortar: 0.01,
            },
            Pattern::Wood {
                ring: 0.02,
                wobble: 0.5,
                seed: 1,
            },
            Pattern::Grain {
                scale: 0.01,
                stretch: 20.0,
                seed: 1,
            },
            Pattern::Checker { size: 0.5 },
            Pattern::Stripes {
                direction: Vec3::new(1.0, 0.0, 1.0),
                width: 0.3,
                duty: 0.5,
            },
            Pattern::Tiles {
                plane: TilePlane::Xy,
                size: Vec2::new(0.23, 0.076),
                gap: 0.01,
                bond: 0.5,
                variation: 0.4,
                seed: 3,
            },
        ];
        for pattern in patterns {
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for i in 0..4000 {
                let t = i as f32;
                let v = pattern.eval(Vec3::new(t * 0.0137 - 20.0, t * 0.0071 - 3.0, t * 0.0093));
                assert!((0.0..=1.0).contains(&v), "{pattern:?} gave {v}");
                lo = lo.min(v);
                hi = hi.max(v);
            }
            assert!(hi - lo > 0.5, "{pattern:?} is nearly constant: {lo}..{hi}");
        }
    }

    #[test]
    fn bricks_have_mortar_between_them() {
        let bricks = Pattern::Bricks {
            size: Vec3::new(0.2, 0.1, 0.1),
            mortar: 0.01,
        };
        assert_eq!(bricks.eval(Vec3::new(0.1, 0.05, 0.05)), 0.0);
        assert_eq!(bricks.eval(Vec3::new(0.1, 0.1, 0.05)), 1.0);
    }

    #[test]
    fn stripes_repeat_across_their_direction() {
        let stripes = Pattern::Stripes {
            direction: Vec3::X,
            width: 0.2,
            duty: 0.5,
        };
        assert_eq!(stripes.eval(Vec3::new(0.05, 3.0, -7.0)), 1.0);
        assert_eq!(stripes.eval(Vec3::new(0.15, 0.0, 0.0)), 0.0);
        assert_eq!(
            stripes.eval(Vec3::new(-0.15, 0.0, 0.0)),
            1.0,
            "bands continue below zero"
        );
        assert_eq!(
            stripes.eval(Vec3::new(2.05, 9.0, 9.0)),
            stripes.eval(Vec3::new(0.05, 0.0, 0.0))
        );
    }

    #[test]
    fn tiles_have_joints_and_each_its_own_tone() {
        let tiles = |plane| Pattern::Tiles {
            plane,
            size: Vec2::new(0.2, 0.1),
            gap: 0.01,
            bond: 0.5,
            variation: 0.5,
            seed: 1,
        };
        let wall = tiles(TilePlane::Xy);
        assert_eq!(wall.eval(Vec3::new(0.1, 0.1, 7.0)), 1.0, "a bed joint");
        assert_eq!(
            wall.eval(Vec3::new(0.2, 0.05, 7.0)),
            1.0,
            "a head joint in an even course"
        );
        assert!(wall.eval(Vec3::new(0.2, 0.15, 7.0)) <= 0.5, "courses break joint");
        // One tile has one tone, whatever the depth; its neighbours differ somewhere.
        let a = wall.eval(Vec3::new(0.05, 0.05, 0.0));
        assert_eq!(a, wall.eval(Vec3::new(0.15, 0.06, 3.0)));
        assert!((0..8).any(|i| (wall.eval(Vec3::new(0.1 + 0.2 * i as f32, 0.05, 0.0)) - a).abs() > 0.05));
        // The same tiles on a wall along Z and on a floor.
        assert_eq!(tiles(TilePlane::Zy).eval(Vec3::new(7.0, 0.05, 0.05)), a);
        assert_eq!(tiles(TilePlane::Xz).eval(Vec3::new(0.05, 7.0, 0.05)), a);
        assert_eq!(tiles(TilePlane::Zx).eval(Vec3::new(0.05, 7.0, 0.05)), a);
    }

    #[test]
    fn sample_blends_towards_the_layer() {
        let mut material = Material {
            base_color: Vec3::ZERO,
            roughness: 0.2,
            ..Material::named("tiles")
        };
        assert_eq!(material.sample(Vec3::ZERO, Vec3::ZERO).roughness, 0.2);
        material.pattern = Some(PatternLayer {
            pattern: Pattern::Checker { size: 1.0 },
            space: PatternSpace::World,
            color: Vec3::ONE,
            roughness: 0.8,
            bump: -0.01,
        });
        let dark = material.sample(Vec3::splat(1.5), Vec3::splat(0.5));
        let light = material.sample(Vec3::splat(0.5), Vec3::new(1.5, 0.5, 0.5));
        assert_eq!((dark.base_color, dark.roughness, dark.height), (Vec3::ZERO, 0.2, 0.0));
        assert_eq!(
            (light.base_color, light.roughness, light.height),
            (Vec3::ONE, 0.8, -0.01)
        );
    }

    #[test]
    fn json_is_hand_writable() {
        let json = r#"{ "name": "brick", "base_color": [0.5, 0.2, 0.15],
            "pattern": { "pattern": { "kind": "bricks", "size": [0.23, 0.076, 0.11], "mortar": 0.01 },
                         "color": [0.7, 0.7, 0.68], "roughness": 0.9 } }"#;
        let material: Material = serde_json::from_str(json).unwrap();
        assert_eq!(material.roughness, 0.5);
        assert_eq!(material.pattern.unwrap().space, PatternSpace::Object);
        let again: Material = serde_json::from_str(&serde_json::to_string(&material).unwrap()).unwrap();
        assert_eq!(again, material);
    }
}
