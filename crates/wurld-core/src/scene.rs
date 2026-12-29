//! What a cook produces and renderers consume.

use crate::geometry::{Geometry, GeometryError};
use crate::material::Material;
use crate::math::{Mat4, Vec2, Vec3, cos, sin};
use crate::volume::Volume;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A camera pose and lens. Cameras double as named views.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Camera {
    pub name: String,
    pub position: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    /// Vertical field of view in degrees.
    pub fov: f32,
    /// Aperture as an f-number. 0 is a pinhole: everything in focus.
    pub fstop: f32,
    /// Distance to the plane in focus, in metres. 0 focuses on `target`.
    pub focus: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            name: "main".to_owned(),
            position: Vec3::new(0.0, 1.7, 10.0),
            target: Vec3::new(0.0, 1.0, 0.0),
            up: Vec3::Y,
            fov: 45.0,
            fstop: 0.0,
            focus: 0.0,
            near: 0.1,
            far: 20_000.0,
        }
    }
}

impl Camera {
    /// World-to-view matrix (right-handed, looking down -Z).
    pub fn view_matrix(&self) -> Mat4 {
        glam::camera::rh::view::look_at_mat4(self.position, self.target, self.up)
    }

    pub fn focus_distance(&self) -> f32 {
        if self.focus > 0.0 {
            self.focus
        } else {
            self.position.distance(self.target)
        }
    }
}

/// One key of a camera move.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RouteKey {
    /// Seconds from the start of the route.
    pub time: f32,
    pub position: Vec3,
    pub target: Vec3,
    #[serde(default = "default_fov")]
    pub fov: f32,
}

fn default_fov() -> f32 {
    45.0
}

/// A named camera path. `wurld-anim` samples it into a [`Camera`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub name: String,
    /// Keys in increasing time. The path is a smooth curve through them.
    pub keys: Vec<RouteKey>,
    #[serde(default)]
    pub looped: bool,
}

impl Route {
    pub fn duration(&self) -> f32 {
        self.keys.last().map_or(0.0, |k| k.time)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LightKind {
    Point {
        position: Vec3,
        radius: f32,
    },
    /// `cone` is the full angle in degrees; `blend` softens the edge, 0 to 1.
    Spot {
        position: Vec3,
        direction: Vec3,
        cone: f32,
        blend: f32,
    },
    /// A rectangle at `position` spanned by the half edges `u` and `v`, lit on the side of `u × v`.
    Area {
        position: Vec3,
        u: Vec3,
        v: Vec3,
    },
}

/// A local light. `color * intensity` is radiant intensity for point and spot
/// lights and radiance for area lights, on the scale where sunlight is 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Light {
    #[serde(default)]
    pub name: String,
    #[serde(flatten)]
    pub kind: LightKind,
    pub color: Vec3,
    pub intensity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sun {
    /// Compass bearing of the sun in degrees: 0 north (-Z), 90 east (+X).
    pub azimuth: f32,
    /// Degrees above the horizon.
    pub elevation: f32,
    pub color: Vec3,
    /// 1 is direct sun on a clear day.
    pub intensity: f32,
    /// Angular diameter in degrees, for soft shadows.
    pub size: f32,
}

impl Default for Sun {
    fn default() -> Self {
        Self {
            azimuth: 60.0,
            elevation: 40.0,
            color: Vec3::new(1.0, 0.96, 0.9),
            intensity: 1.0,
            size: 0.53,
        }
    }
}

impl Sun {
    /// Unit vector from the ground towards the sun.
    pub fn direction(&self) -> Vec3 {
        let (azimuth, elevation) = (self.azimuth.to_radians(), self.elevation.to_radians());
        Vec3::new(
            sin(azimuth) * cos(elevation),
            sin(elevation),
            -cos(azimuth) * cos(elevation),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Sky {
    /// Scattering atmosphere lit by the sun. `turbidity` runs from 2 (clear) to 10 (hazy).
    Physical {
        turbidity: f32,
        ground: Vec3,
    },
    Gradient {
        zenith: Vec3,
        horizon: Vec3,
        ground: Vec3,
    },
    Uniform {
        color: Vec3,
    },
}

impl Default for Sky {
    fn default() -> Self {
        Sky::Physical {
            turbidity: 3.0,
            ground: Vec3::splat(0.2),
        }
    }
}

/// Height fog: `density` per metre at `base` metres, halving every `falloff` metres up.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fog {
    pub density: f32,
    pub base: f32,
    pub falloff: f32,
    pub color: Vec3,
}

impl Default for Fog {
    fn default() -> Self {
        Self {
            density: 0.0,
            base: 0.0,
            falloff: 200.0,
            color: Vec3::splat(0.8),
        }
    }
}

/// A procedural cloud layer between `base` and `top` metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clouds {
    /// Fraction of sky covered, 0 to 1. 0 disables the layer.
    pub coverage: f32,
    pub base: f32,
    pub top: f32,
    pub density: f32,
    /// Drift in metres per second (x, z).
    pub wind: Vec2,
    pub seed: u32,
}

impl Default for Clouds {
    fn default() -> Self {
        Self {
            coverage: 0.0,
            base: 1200.0,
            top: 2200.0,
            density: 1.0,
            wind: Vec2::new(4.0, 1.0),
            seed: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Environment {
    pub sun: Sun,
    pub sky: Sky,
    /// Multiplies sky light.
    pub sky_intensity: f32,
    pub fog: Fog,
    pub clouds: Clouds,
    /// Stops of exposure applied by renderers before tone mapping.
    pub exposure: f32,
}

/// A volume placed in the world, for smoke or a sculpted cloud.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VolumeObject {
    pub name: String,
    pub volume: Arc<Volume>,
    pub transform: Mat4,
    /// Extinction per metre at a sample value of 1.
    pub density: f32,
    pub albedo: Vec3,
    pub emission: Vec3,
}

/// A body of water. Renderers add waves, reflection and depth colour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaterSurface {
    pub name: String,
    /// The still surface as polygons.
    pub surface: Arc<Geometry>,
    /// Colour the water takes on with depth.
    pub color: Vec3,
    /// Metres of depth at which the bed is half hidden.
    pub clarity: f32,
    /// Wave height in metres.
    pub wave_height: f32,
    /// Dominant wavelength in metres.
    pub wave_length: f32,
    /// Surface flow in metres per second (x, z).
    pub flow: Vec2,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    /// All surfaces, usually mostly packed instances.
    pub root: Arc<Geometry>,
    /// Every material used under `root`, by name.
    pub materials: BTreeMap<String, Arc<Material>>,
    pub lights: Vec<Light>,
    pub environment: Environment,
    pub volumes: Vec<VolumeObject>,
    pub water: Vec<WaterSurface>,
    /// Named views. The first is the default.
    pub cameras: Vec<Camera>,
    pub routes: Vec<Route>,
}

impl Scene {
    /// A scene around a geometry, with its materials collected and default light.
    pub fn new(root: Arc<Geometry>) -> Result<Self, GeometryError> {
        let materials = root.collect_materials()?;
        Ok(Self {
            root,
            materials,
            environment: Environment {
                sky_intensity: 1.0,
                ..Default::default()
            },
            ..Default::default()
        })
    }

    pub fn camera(&self, name: &str) -> Option<&Camera> {
        self.cameras.iter().find(|c| c.name == name)
    }

    pub fn route(&self, name: &str) -> Option<&Route> {
        self.routes.iter().find(|r| r.name == name)
    }

    /// The material of a name, or the default material if it is unknown.
    pub fn material(&self, name: &str) -> Arc<Material> {
        self.materials.get(name).cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names;

    #[test]
    fn sun_follows_the_compass() {
        let sun = |azimuth, elevation| {
            Sun {
                azimuth,
                elevation,
                ..Default::default()
            }
            .direction()
        };
        assert!((sun(0.0, 0.0) - Vec3::NEG_Z).length() < 1e-6, "north is -Z");
        assert!((sun(90.0, 0.0) - Vec3::X).length() < 1e-6, "east is +X");
        assert!((sun(123.0, 90.0) - Vec3::Y).length() < 1e-6);
    }

    #[test]
    fn scene_collects_materials_through_instances() {
        let mut leaf = Geometry::new();
        leaf.add_points([Vec3::ZERO, Vec3::X, Vec3::Y]);
        leaf.add_polygon(&[0, 1, 2]);
        leaf.prims_mut().set_constant_str(names::MATERIAL, "leaf");
        leaf.materials.insert(
            "leaf".into(),
            Arc::new(Material {
                subsurface: 0.5,
                ..Material::named("leaf")
            }),
        );
        let scene = Scene::new(Arc::new(Geometry::packed(Arc::new(leaf), Mat4::IDENTITY))).unwrap();
        assert_eq!(scene.material("leaf").subsurface, 0.5);
        assert_eq!(scene.material("missing").name, "");
        assert!(scene.camera("main").is_none());
    }

    #[test]
    fn json_has_readable_defaults() {
        let camera: Camera = serde_json::from_str(r#"{ "name": "low", "position": [0, 1, 5], "fstop": 2.8 }"#).unwrap();
        assert_eq!((camera.fov, camera.fstop, camera.focus_distance()), (45.0, 2.8, 5.0));
        let light: Light = serde_json::from_str(
            r#"{ "kind": "point", "position": [0, 3, 0], "radius": 0.1, "color": [1, 0.8, 0.6], "intensity": 50 }"#,
        )
        .unwrap();
        assert!(matches!(light.kind, LightKind::Point { .. }));
        let sky: Sky = serde_json::from_str(r#"{ "kind": "uniform", "color": [1, 1, 1] }"#).unwrap();
        assert_eq!(sky, Sky::Uniform { color: Vec3::ONE });
    }
}
