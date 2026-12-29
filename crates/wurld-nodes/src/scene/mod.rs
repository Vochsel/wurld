//! Assembling what was built into a scene for renderers: geometry and water,
//! then lights, cameras, routes, the sun, the weather and volumes.
//!
//! `scene_output` starts a scene. The other `scene_*` nodes take a scene and
//! return it with something added, so a place chains them; each also works
//! with nothing wired, starting from an empty scene, and `scene_merge` joins
//! the results.

mod environment;
mod parts;

use std::sync::Arc;
use wurld_core::{Camera, Geometry, Mat4, Scene, Sky, Sun};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

/// The scene wired to the optional input `scene`, or an empty one.
pub(crate) fn base_scene(c: &wurld_graph::Cook) -> Result<Scene, wurld_graph::CookError> {
    Ok(match c.opt::<Arc<Scene>>("scene")? {
        Some(scene) => (*scene).clone(),
        None => Scene::new(Arc::new(Geometry::new()))?,
    })
}

pub fn register(registry: &mut Registry) {
    environment::register(registry);
    parts::register(registry);
    registry.add(
        NodeDef::new(
            "scene_output",
            "scene",
            "Gathers geometry and water surfaces into a scene with a sun, sky, fog and a camera named `main`. Connect a small group of moving opaque meshes to `actors` for separate playback in the viewer.",
        )
        .multi_input("geometry", ValueType::Geometry)
        .multi_input("water", ValueType::Geometry)
        .optional_input("actors", ValueType::Geometry)
        .output(ValueType::Scene)
        .param(
            ParamDef::float("sun_azimuth", 60.0)
                .range(0.0, 360.0)
                .doc("Compass bearing of the sun in degrees: 0 north, 90 east."),
        )
        .param(
            ParamDef::float("sun_elevation", 40.0)
                .range(-10.0, 90.0)
                .doc("Degrees of the sun above the horizon."),
        )
        .param(
            ParamDef::float("sun_intensity", 1.0)
                .range(0.0, 2.0)
                .doc("1 is direct sun on a clear day."),
        )
        .param(ParamDef::color("sun_color", [1.0, 0.96, 0.9]).doc("Colour of direct sunlight."))
        .param(
            ParamDef::float("turbidity", 3.0)
                .range(2.0, 10.0)
                .doc("Haze in the sky: 2 is clear, 10 is hazy."),
        )
        .param(
            ParamDef::float("sky_intensity", 1.0)
                .range(0.0, 2.0)
                .doc("Multiplies light from the sky."),
        )
        .param(
            ParamDef::float("fog_density", 0.0)
                .range(0.0, 0.05)
                .doc("Fog per metre at ground level. 0 is none."),
        )
        .param(
            ParamDef::float("exposure", 0.0)
                .range(-5.0, 5.0)
                .doc("Stops of exposure."),
        )
        .param(ParamDef::vec3("camera_position", [0.0, 1.7, 10.0]).doc("Where the `main` camera stands."))
        .param(ParamDef::vec3("camera_target", [0.0, 1.0, 0.0]).doc("What the `main` camera looks at."))
        .param(
            ParamDef::float("fov", 45.0)
                .range(5.0, 120.0)
                .doc("Vertical field of view in degrees."),
        )
        .param(
            ParamDef::float("fstop", 0.0)
                .range(0.0, 22.0)
                .doc("Aperture. 0 keeps everything in focus."),
        )
        .cook(|c| {
            // Each input becomes a packed instance of the root, so nothing is copied.
            let mut root = Geometry::new();
            let actors = c.opt::<Arc<Geometry>>("actors")?;
            for geo in c.all::<Arc<Geometry>>("geometry")?.into_iter().chain(actors) {
                let id = root.instances.add_prototype(geo);
                root.instances.push(id, Mat4::IDENTITY);
            }
            let mut scene = Scene::new(Arc::new(root))?;
            // Each water geometry is one surface; `water_*` nodes describe its look.
            for (index, surface) in c.all::<Arc<Geometry>>("water")?.into_iter().enumerate() {
                scene
                    .water
                    .push(crate::water::surface(surface, &format!("water{}", index + 1)));
            }
            let environment = &mut scene.environment;
            environment.sun = Sun {
                azimuth: c.f32("sun_azimuth"),
                elevation: c.f32("sun_elevation"),
                intensity: c.f32("sun_intensity"),
                color: c.vec3("sun_color"),
                ..Default::default()
            };
            environment.sky = Sky::Physical {
                turbidity: c.f32("turbidity"),
                ground: wurld_core::Vec3::splat(0.2),
            };
            environment.sky_intensity = c.f32("sky_intensity");
            environment.fog.density = c.f32("fog_density");
            environment.exposure = c.f32("exposure");
            scene.cameras.push(Camera {
                position: c.vec3("camera_position"),
                target: c.vec3("camera_target"),
                fov: c.f32("fov"),
                fstop: c.f32("fstop"),
                ..Default::default()
            });
            Ok(scene.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use crate::testing::{cook, cook_error};
    use wurld_graph::Value;

    #[test]
    fn actors_are_ordinary_geometry_in_a_full_cook() {
        let Value::Scene(scene) = cook(
            r#"{
            "actor": { "type": "box" },
            "ground": { "type": "grid" },
            "out": { "type": "scene_output", "inputs": { "geometry": ["ground"], "actors": "actor" } }
        }"#,
        ) else {
            panic!()
        };
        assert_eq!(scene.root.instances.len(), 2);
        assert_eq!(scene.root.flatten().meshes.len(), 2);
    }

    #[test]
    fn scene_gathers_geometry_materials_and_camera() {
        let nodes = r#"{
            "box": { "type": "box" },
            "paint": { "type": "material", "params": { "name": "paint" } },
            "painted": { "type": "material_assign", "inputs": { "in": "box", "material": "paint" } },
            "ground": { "type": "grid" },
            "out": { "type": "scene_output", "inputs": { "geometry": ["ground", "painted"] },
                     "params": { "sun_elevation": 12, "camera_position": [0, 2, 8], "fstop": 2.8 } } }"#;
        let Value::Scene(scene) = cook(nodes) else { panic!() };
        assert_eq!(scene.root.instances.len(), 2);
        assert_eq!(scene.root.flatten().meshes.len(), 2);
        assert!(scene.materials.contains_key("paint"));
        assert_eq!(scene.environment.sun.elevation, 12.0);
        let camera = scene.camera("main").unwrap();
        assert_eq!((camera.position.z, camera.fstop), (8.0, 2.8));

        // Two different materials of one name cannot share a scene.
        let clash = nodes.replace(
            r#""ground": { "type": "grid" }"#,
            r#""other": { "type": "material", "params": { "name": "paint", "roughness": 1 } },
               "ground": { "type": "material_assign", "inputs": { "in": "box", "material": "other" } }"#,
        );
        assert_eq!(
            cook_error(&clash),
            "node `out` failed to cook: material `paint` is defined twice with different settings"
        );
    }
}
