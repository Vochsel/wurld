//! Adding things to a scene: other scenes, lights, cameras, routes, volumes.

use super::base_scene;
use crate::curve::shapes::{parse_shapes, resample_count, shapes, xz};
use std::sync::Arc;
use wurld_core::math::{lerp, smoothstep, tan};
use wurld_core::noise::perlin3;
use wurld_core::{
    Camera, Geometry, HeightField, Light, LightKind, Mat4, Route, RouteKey, Scene, Vec2, Vec3, Volume, VolumeObject,
};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

/// A position whose y is a height above the ground, in world heights.
fn above(terrain: &Option<Arc<HeightField>>, p: Vec3) -> Vec3 {
    match terrain {
        Some(t) => Vec3::new(p.x, p.y + t.height().linear(p.x, p.z), p.z),
        None => p,
    }
}

pub(super) fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "scene_merge",
            "scene",
            "Joins scenes into one: their geometry, materials, lights, water, volumes, cameras and routes. The sky comes from the first scene, or the last.",
        )
        .multi_input("scenes", ValueType::Scene)
        .output(ValueType::Scene)
        .param(ParamDef::choice("environment", &["first", "last"]).doc("Which scene's sun, sky, fog and clouds the result keeps."))
        .cook(|c| {
            let scenes = c.all::<Arc<Scene>>("scenes")?;
            let Some(keeper) = (if c.str("environment") == "last" { scenes.last() } else { scenes.first() }) else {
                return Err("input `scenes` needs at least one scene".into());
            };
            let mut root = Geometry::new();
            let mut out = Scene { environment: keeper.environment, ..Default::default() };
            for scene in &scenes {
                if !scene.root.is_empty() {
                    let id = root.instances.add_prototype(scene.root.clone());
                    root.instances.push(id, Mat4::IDENTITY);
                }
                for (name, material) in &scene.materials {
                    if out.materials.get(name).is_some_and(|ours| ours != material) {
                        return Err(format!("material `{name}` is defined twice with different settings").into());
                    }
                    out.materials.insert(name.clone(), material.clone());
                }
                out.lights.extend(scene.lights.iter().cloned());
                out.volumes.extend(scene.volumes.iter().cloned());
                out.water.extend(scene.water.iter().cloned());
                // A later camera or route of the same name replaces the earlier one, in its place.
                for camera in &scene.cameras {
                    match out.cameras.iter_mut().find(|c| c.name == camera.name) {
                        Some(slot) => *slot = camera.clone(),
                        None => out.cameras.push(camera.clone()),
                    }
                }
                for route in &scene.routes {
                    match out.routes.iter_mut().find(|r| r.name == route.name) {
                        Some(slot) => *slot = route.clone(),
                        None => out.routes.push(route.clone()),
                    }
                }
            }
            out.root = Arc::new(root);
            Ok(out.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "scene_light",
            "scene",
            "Adds a local light: a point (a lamp), a spot (a torch, a headlight) or an area (a window, a softbox).",
        )
        .optional_input("scene", ValueType::Scene)
        .output(ValueType::Scene)
        .param(ParamDef::string("name", "light").doc("Name of the light."))
        .param(ParamDef::choice("kind", &["point", "spot", "area"]).doc("The shape of the light."))
        .param(ParamDef::vec3("position", [0.0, 3.0, 0.0]).doc("Where the light is, in metres."))
        .param(ParamDef::vec3("target", [0.0, 0.0, 0.0]).doc("What a spot or area light faces."))
        .param(ParamDef::color("color", [1.0, 0.85, 0.7]).doc("Colour of the light."))
        .param(ParamDef::float("intensity", 50.0).range(0.0, 10000.0).doc("Strength, on the scale where sunlight is 1: radiant intensity for point and spot lights, radiance for area lights."))
        .param(ParamDef::float("radius", 0.05).range(0.0, 5.0).doc("Radius of a point light's bulb in metres: larger gives softer shadows."))
        .param(ParamDef::float("cone", 45.0).range(1.0, 179.0).doc("Full angle of a spot's beam in degrees."))
        .param(ParamDef::float("blend", 0.2).range(0.0, 1.0).doc("How soft the edge of a spot's beam is."))
        .param(ParamDef::vec3("size", [1.0, 1.0, 0.0]).doc("Width and height of an area light in metres (x and y)."))
        .cook(|c| {
            let mut scene = base_scene(c)?;
            let (position, target) = (c.vec3("position"), c.vec3("target"));
            let direction = (target - position).normalize_or(Vec3::NEG_Y);
            let kind = match c.str("kind") {
                "spot" => LightKind::Spot { position, direction, cone: c.f32("cone"), blend: c.f32("blend") },
                "area" => {
                    // Half edges u (sideways) and v (up) with u × v along the direction it faces.
                    let u = direction.cross(Vec3::Y).normalize_or(Vec3::X);
                    let v = direction.cross(u);
                    let size = c.vec3("size");
                    LightKind::Area { position, u: u * size.x / 2.0, v: v * size.y / 2.0 }
                }
                _ => LightKind::Point { position, radius: c.f32("radius") },
            };
            scene.lights.push(Light {
                name: c.str("name").to_owned(),
                kind,
                color: c.vec3("color"),
                intensity: c.f32("intensity"),
            });
            Ok(scene.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "scene_camera",
            "scene",
            "Adds a camera, which is also a named view. A camera of the same name is replaced where it stands, so `main` can be redefined. With a `terrain`, heights can be given above the ground.",
        )
        .optional_input("scene", ValueType::Scene)
        .optional_input("terrain", ValueType::HeightField)
        .output(ValueType::Scene)
        .param(ParamDef::string("name", "view").doc("Name of the camera. Stories hold it with `{ \"move\": \"view\", \"view\": \"name\" }`."))
        .param(ParamDef::vec3("position", [0.0, 1.7, 10.0]).doc("Where the camera stands, in metres."))
        .param(ParamDef::vec3("target", [0.0, 1.0, 0.0]).doc("What it looks at."))
        .param(ParamDef::bool("above_ground", false).doc("Read the y of `position` and `target` as heights above the terrain under them. Needs the `terrain` input."))
        .param(ParamDef::float("fov", 45.0).range(5.0, 120.0).doc("Vertical field of view in degrees."))
        .param(ParamDef::float("fstop", 0.0).range(0.0, 22.0).doc("Aperture. 0 keeps everything in focus."))
        .param(ParamDef::float("focus", 0.0).range(0.0, 10000.0).doc("Distance to the plane in focus, in metres. 0 focuses on the target."))
        .cook(|c| {
            let mut scene = base_scene(c)?;
            let terrain = c.opt::<Arc<HeightField>>("terrain")?;
            let relative = c.bool("above_ground");
            if relative && terrain.is_none() {
                return Err("`above_ground` needs the `terrain` input".into());
            }
            let ground = if relative { terrain } else { None };
            let camera = Camera {
                name: c.str("name").to_owned(),
                position: above(&ground, c.vec3("position")),
                target: above(&ground, c.vec3("target")),
                fov: c.f32("fov"),
                fstop: c.f32("fstop"),
                focus: c.f32("focus"),
                ..Default::default()
            };
            if camera.position == camera.target {
                return Err("`position` and `target` are the same point".into());
            }
            match scene.cameras.iter_mut().find(|existing| existing.name == camera.name) {
                Some(slot) => *slot = camera,
                None => scene.cameras.push(camera),
            }
            Ok(scene.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "scene_route",
            "scene",
            "Adds a camera route: a flight along a path that looks ahead through the turns and settles on a target at the end. The path is the `path` curve or the `points` literal. With a `terrain`, the flight is lifted to clear the ground.",
        )
        .optional_input("scene", ValueType::Scene)
        .optional_input("path", ValueType::Geometry)
        .optional_input("terrain", ValueType::HeightField)
        .output(ValueType::Scene)
        .param(ParamDef::string("name", "route").doc("Name of the route. Stories fly it with `{ \"move\": \"route\", \"route\": \"name\" }`."))
        .param(ParamDef::string("points", "").doc("The path as `x y z` triples separated by commas, when no `path` is wired. JSON lists can be pasted."))
        .param(ParamDef::float("speed", 11.0).range(0.1, 200.0).doc("Cruising speed in metres per second. Sets the duration when `duration` is 0."))
        .param(ParamDef::float("duration", 0.0).range(0.0, 600.0).doc("Seconds the flight takes. 0 works it out from `speed`."))
        .param(ParamDef::float("ease", 0.4).range(0.0, 1.0).doc("How gently the flight starts and stops: 0 is constant speed, 1 eases fully in and out."))
        .param(ParamDef::int("keys", 24).range(2.0, 240.0).doc("Number of keys laid along the path."))
        .param(ParamDef::float("look_ahead", 36.0).range(1.0, 500.0).doc("How far along the path the camera looks, in metres."))
        .param(ParamDef::float("pitch", 12.0).range(-45.0, 80.0).doc("Degrees the camera looks down below the path ahead."))
        .param(ParamDef::choice("aim", &["ahead", "target"]).doc("`ahead` looks along the path throughout. `target` turns to `target` over the second half and ends on it."))
        .param(ParamDef::vec3("target", [0.0; 3]).doc("What the camera ends on, for `aim` = `target`."))
        .param(ParamDef::bool("target_above_ground", false).doc("Read the target's y as a height above the terrain."))
        .param(ParamDef::float("clearance", 0.0).range(0.0, 200.0).doc("With a terrain: the least height above the ground along the flight, in metres. The climb to clear a rise is eased. 0 leaves the path alone."))
        .param(ParamDef::float("fov", 43.0).range(5.0, 120.0).doc("Vertical field of view in degrees. It narrows by 4 over the last third of an aimed flight."))
        .param(ParamDef::bool("looped", false).doc("Join the end to the start, for a circuit."))
        .cook(|c| {
            let mut scene = base_scene(c)?;
            let terrain = c.opt::<Arc<HeightField>>("terrain")?;
            let source: Vec<Vec3> = match c.opt::<Arc<Geometry>>("path")? {
                Some(path) => shapes(&path).into_iter().next().map(|s| s.points).unwrap_or_default(),
                None => parse_shapes(c.str("points"), true, 0.0)?.into_iter().next().unwrap_or_default(),
            };
            if source.len() < 2 {
                return Err("a route needs a path of at least two points: wire `path` or fill in `points`".into());
            }
            let looped = c.bool("looped");
            // A smooth, evenly spaced line through the source points.
            let dense = catmull_rom_path(&source, looped, 8);
            let mut line = resample_count(&dense, false, 120);
            let total = crate::curve::shapes::length(&line, false);
            if total <= 0.0 {
                return Err("the route's path has no length".into());
            }
            let step = total / 120.0;
            let clearance = c.f32("clearance");
            if let (Some(t), true) = (&terrain, clearance > 0.0) {
                // A rounded envelope over the ground, so a rise ahead is met with a gentle climb.
                let floor: Vec<f32> = line.iter().map(|p| t.height().linear(p.x, p.z) + clearance).collect();
                for (i, p) in line.iter_mut().enumerate() {
                    for (j, f) in floor.iter().enumerate() {
                        let d = (i as f32 - j as f32) * step;
                        p.y = p.y.max(f - 0.32 * ((d * d + 144.0).sqrt() - 12.0));
                    }
                }
            }
            let at = |s: f32| {
                let u = (s / step).clamp(0.0, 120.0);
                let i = (u.floor() as usize).min(119);
                line[i].lerp(line[i + 1], u - i as f32)
            };
            let end_direction = (xz(line[120]) - xz(line[112])).normalize_or(Vec2::NEG_Y);
            let aimed = c.str("aim") == "target";
            let mut target = c.vec3("target");
            if c.bool("target_above_ground") {
                target = above(&terrain, target);
            }
            let (look_ahead, drop) = (c.f32("look_ahead"), tan(c.f32("pitch").to_radians()));
            let duration = match c.f32("duration") {
                d if d > 0.0 => d,
                _ => total / c.f32("speed").max(1e-3) + 2.5 * c.f32("ease"),
            };
            let ease = c.f32("ease").clamp(0.0, 1.0);
            let progress = |u: f32| lerp(u, smoothstep(0.0, 1.0, u), ease);
            let count = c.usize("keys").clamp(2, 1000);
            let fov = c.f32("fov");
            let keys = (0..count)
                .map(|k| {
                    let u = k as f32 / (count - 1) as f32;
                    let s = progress(u) * total;
                    let eye = at(s);
                    // Past the end of the path, keep looking along its last direction.
                    let over = (s + look_ahead - total).max(0.0);
                    let horizon = at(s + look_ahead) + Vec3::new(end_direction.x, 0.0, end_direction.y) * over;
                    let mut aim = Vec3::new(horizon.x, lerp(eye.y - look_ahead * drop, horizon.y - look_ahead * drop, 0.25), horizon.z);
                    let mut key_fov = fov;
                    if aimed {
                        aim = aim.lerp(target, smoothstep(0.5, 0.98, u));
                        key_fov = lerp(fov, fov - 4.0, smoothstep(0.7, 1.0, u));
                    }
                    RouteKey { time: u * duration, position: eye, target: aim, fov: key_fov }
                })
                .collect();
            let route = Route { name: c.str("name").to_owned(), keys, looped };
            match scene.routes.iter_mut().find(|existing| existing.name == route.name) {
                Some(slot) => *slot = route,
                None => scene.routes.push(route),
            }
            Ok(scene.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "scene_volume",
            "scene",
            "Adds a volume to a scene as smoke, mist or a sculpted cloud.",
        )
        .optional_input("scene", ValueType::Scene)
        .input("volume", ValueType::Volume)
        .output(ValueType::Scene)
        .param(ParamDef::string("name", "volume").doc("Name of the volume in the scene."))
        .param(
            ParamDef::float("density", 1.0)
                .range(0.0, 100.0)
                .doc("How much light a metre of the volume stops where its value is 1."),
        )
        .param(
            ParamDef::color("albedo", [0.9, 0.9, 0.9])
                .doc("Colour of the light it scatters: white for cloud, grey for smoke."),
        )
        .param(ParamDef::color("emission", [0.0, 0.0, 0.0]).doc("Light it gives off, for fire or glow."))
        .param(ParamDef::vec3("translate", [0.0; 3]).doc("Moves the volume, in metres."))
        .param(
            ParamDef::float("scale", 1.0)
                .range(0.01, 1000.0)
                .doc("Scales the volume about the origin before it is moved."),
        )
        .cook(|c| {
            let mut scene = base_scene(c)?;
            scene.volumes.push(VolumeObject {
                name: c.str("name").to_owned(),
                volume: c.get::<Arc<Volume>>("volume")?,
                transform: Mat4::from_translation(c.vec3("translate")) * Mat4::from_scale(Vec3::splat(c.f32("scale"))),
                density: c.f32("density"),
                albedo: c.vec3("albedo"),
                emission: c.vec3("emission"),
            });
            Ok(scene.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "cloud_volume",
            "scene",
            "A puff of cloud or a bank of mist as a volume: noise shaped by a rounded box, densest low down and in the middle.",
        )
        .output(ValueType::Volume)
        .param(ParamDef::vec3("size", [200.0, 60.0, 200.0]).doc("Extent in metres."))
        .param(ParamDef::vec3("centre", [0.0, 30.0, 0.0]).doc("Middle of the volume."))
        .param(ParamDef::float("voxel", 4.0).range(0.1, 200.0).doc("Size of one voxel in metres."))
        .param(ParamDef::float("frequency", 0.02).range(0.0005, 2.0).doc("Billows per metre."))
        .param(ParamDef::float("coverage", 0.5).range(0.0, 1.0).doc("How much of the box is filled: 0 is empty, 1 is solid."))
        .param(ParamDef::float("flatten", 0.5).range(0.0, 1.0).doc("How much denser the bottom is than the top: 1 for ground mist, 0 for a floating puff."))
        .param(ParamDef::int("seed", 0).doc("Changes the shape."))
        .cook(|c| {
            let (size, centre, voxel) = (c.vec3("size"), c.vec3("centre"), c.f32("voxel"));
            if voxel <= 0.0 || size.min_element() <= 0.0 {
                return Err("`size` and `voxel` must be above 0".into());
            }
            let dims = (size / voxel).ceil().max(Vec3::ONE);
            if dims.x * dims.y * dims.z > 64_000_000.0 {
                return Err(format!("{} by {} by {} voxels is too many; raise `voxel`", dims.x, dims.y, dims.z).into());
            }
            let (frequency, coverage, flatten, seed) = (c.f32("frequency"), c.f32("coverage"), c.f32("flatten"), c.seed("seed"));
            let volume = Volume::from_fn([dims.x as u32, dims.y as u32, dims.z as u32], centre - size / 2.0, voxel, |p| {
                // -1 to 1 across the box.
                let q = (p - centre) / (size / 2.0);
                let edge = 1.0 - smoothstep(0.55, 1.0, q.x.abs().max(q.z.abs()));
                let rise = 1.0 - smoothstep(0.3, 1.0, q.y.abs());
                let low = lerp(1.0, 1.0 - smoothstep(-1.0, 1.0, q.y), flatten);
                let mut n = 0.0;
                let (mut f, mut a) = (frequency, 0.5);
                for octave in 0..4 {
                    n += a * perlin3(p * f, seed.wrapping_add(octave));
                    f *= 2.0;
                    a *= 0.5;
                }
                ((n * 0.55 + 0.5 - (1.0 - coverage)) * 3.0).clamp(0.0, 1.0) * edge * rise * low
            });
            Ok(volume.into())
        }),
    );
}

/// Points along the Catmull-Rom curve through `points`, `per_span` to a span.
fn catmull_rom_path(points: &[Vec3], looped: bool, per_span: usize) -> Vec<Vec3> {
    let n = points.len() as isize;
    let get = |i: isize| {
        if looped {
            points[i.rem_euclid(n) as usize]
        } else {
            points[i.clamp(0, n - 1) as usize]
        }
    };
    let spans = if looped { n } else { n - 1 };
    let mut out = Vec::with_capacity(spans as usize * per_span + 1);
    for i in 0..spans {
        let (p0, p1, p2, p3) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        for k in 0..per_span {
            let t = k as f32 / per_span as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                0.5 * (2.0 * p1
                    + (p2 - p0) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3),
            );
        }
    }
    out.push(get(spans));
    out
}

#[cfg(test)]
mod tests {
    use crate::testing::{cook, cook_error};
    use std::sync::Arc;
    use wurld_core::{LightKind, Scene, Vec3};
    use wurld_graph::Value;

    fn scene(nodes: &str) -> Arc<Scene> {
        match cook(nodes) {
            Value::Scene(scene) => scene,
            other => panic!("expected a scene, got {}", other.summary()),
        }
    }

    const SLOPE: &str = r#""flat": { "type": "hf_create", "params": { "size": [400, 0, 400], "cell": 4 } },
        "land": { "type": "hf_wrangle", "inputs": { "in": "flat" }, "params": { "code": "@height = 20 + @P.x * 0.1;" } }"#;

    #[test]
    fn merge_joins_everything_and_keeps_one_sky() {
        let merged = scene(
            r#"{ "box": { "type": "box" },
                 "paint": { "type": "material", "params": { "name": "paint" } },
                 "painted": { "type": "material_assign", "inputs": { "in": "box", "material": "paint" } },
                 "a": { "type": "scene_output", "inputs": { "geometry": "painted" }, "params": { "sun_elevation": 11 } },
                 "b0": { "type": "scene_output", "inputs": { "geometry": "box" }, "params": { "sun_elevation": 77, "fov": 20 } },
                 "b1": { "type": "scene_light", "inputs": { "scene": "b0" } },
                 "b": { "type": "scene_camera", "inputs": { "scene": "b1" }, "params": { "name": "side" } },
                 "c": { "type": "scene_camera", "params": { "name": "top", "position": [0, 30, 0] } },
                 "out": { "type": "scene_merge", "inputs": { "scenes": ["a", "b", "c"] } } }"#,
        );
        assert_eq!(merged.root.instances.len(), 2, "the empty scene adds no geometry");
        assert_eq!(merged.root.flatten().instances.len(), 2);
        assert!(merged.materials.contains_key("paint"));
        assert_eq!(merged.environment.sun.elevation, 11.0);
        assert_eq!(
            merged.cameras.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["main", "side", "top"]
        );
        assert_eq!(
            merged.camera("main").unwrap().fov,
            20.0,
            "a later camera of the same name wins"
        );
        assert_eq!(merged.lights.len(), 1);
        assert!(cook_error(r#"{ "out": { "type": "scene_merge" } }"#).contains("at least one scene"));
    }

    #[test]
    fn lights_of_each_kind() {
        let lit = scene(
            r#"{ "a": { "type": "scene_light", "params": { "name": "lamp", "intensity": 80, "radius": 0.2 } },
                 "b": { "type": "scene_light", "inputs": { "scene": "a" }, "params": { "kind": "spot", "position": [0, 5, 0], "target": [5, 0, 0], "cone": 30 } },
                 "out": { "type": "scene_light", "inputs": { "scene": "b" }, "params": { "kind": "area", "position": [0, 2, 4], "target": [0, 2, 0], "size": [3, 1, 0] } } }"#,
        );
        assert_eq!(lit.lights.len(), 3);
        assert_eq!((lit.lights[0].name.as_str(), lit.lights[0].intensity), ("lamp", 80.0));
        assert!(matches!(lit.lights[0].kind, LightKind::Point { radius, .. } if radius == 0.2));
        let LightKind::Spot { direction, cone, .. } = lit.lights[1].kind else {
            panic!()
        };
        assert!((direction - Vec3::new(1.0, -1.0, 0.0).normalize()).length() < 1e-5 && cone == 30.0);
        let LightKind::Area { u, v, .. } = lit.lights[2].kind else {
            panic!()
        };
        assert!((u.length() - 1.5).abs() < 1e-5 && (v.length() - 0.5).abs() < 1e-5);
        assert!(
            (u.cross(v).normalize() - Vec3::NEG_Z).length() < 1e-5,
            "it shines at its target"
        );
    }

    #[test]
    fn cameras_stand_on_the_ground_and_replace_by_name() {
        let views = scene(&format!(
            r#"{{ {SLOPE}, "box": {{ "type": "box" }},
                 "start": {{ "type": "scene_output", "inputs": {{ "geometry": "box" }} }},
                 "tee": {{ "type": "scene_camera", "inputs": {{ "scene": "start", "terrain": "land" }},
                          "params": {{ "name": "tee", "position": [100, 1.6, 0], "target": [-100, 1, 0], "above_ground": true, "fov": 36, "fstop": 2.8 }} }},
                 "out": {{ "type": "scene_camera", "inputs": {{ "scene": "tee" }}, "params": {{ "name": "main", "position": [0, 50, 0], "target": [0, 0, 1] }} }} }}"#
        ));
        assert_eq!(
            views.cameras.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["main", "tee"]
        );
        assert_eq!(views.cameras[0].position, Vec3::new(0.0, 50.0, 0.0));
        let tee = views.camera("tee").unwrap();
        assert!(
            (tee.position.y - 31.6).abs() < 0.01 && (tee.target.y - 11.0).abs() < 0.01,
            "{tee:?}"
        );
        assert_eq!((tee.fov, tee.fstop), (36.0, 2.8));
        assert!(
            cook_error(r#"{ "out": { "type": "scene_camera", "params": { "above_ground": true } } }"#)
                .contains("needs the `terrain`")
        );
        assert!(
            cook_error(
                r#"{ "out": { "type": "scene_camera", "params": { "position": [1, 1, 1], "target": [1, 1, 1] } } }"#
            )
            .contains("same point")
        );
    }

    #[test]
    fn routes_fly_the_path_and_end_on_the_target() {
        let flown = scene(&format!(
            r#"{{ {SLOPE},
                 "out": {{ "type": "scene_route", "inputs": {{ "terrain": "land" }},
                    "params": {{ "name": "hole1", "points": "-150 40 0, -50 40 30, 50 40 -30, 150 40 0", "speed": 10,
                                "aim": "target", "target": [180, 1, 0], "target_above_ground": true, "clearance": 8 }} }} }}"#
        ));
        let route = flown.route("hole1").unwrap();
        assert_eq!(route.keys.len(), 24);
        let length: f32 = route
            .keys
            .windows(2)
            .map(|w| w[0].position.distance(w[1].position))
            .sum();
        assert!(length > 300.0 && length < 340.0, "{length}");
        assert!(
            (route.duration() - (length / 10.0 + 1.0)).abs() < 1.5,
            "{}",
            route.duration()
        );
        let (first, last) = (route.keys[0], route.keys[23]);
        assert!((first.position - Vec3::new(-150.0, 40.0, 0.0)).length() < 0.5);
        assert!(
            first.target.x > first.position.x + 20.0 && first.target.y < first.position.y,
            "looks ahead and down"
        );
        assert!(
            (last.target - Vec3::new(180.0, 39.0, 0.0)).length() < 0.6,
            "ends on the target: {}",
            last.target
        );
        assert!(last.fov < first.fov);
        assert!(route.keys.windows(2).all(|w| w[1].time > w[0].time));
        // Eased: the first step is shorter than a middle one.
        let step = |i: usize| route.keys[i].position.distance(route.keys[i + 1].position);
        assert!(step(0) < 0.8 * step(11));
        // The ground rises to 35 m in the east; 8 m of clearance lifts the end of the flight.
        assert!((last.position.y - 43.0).abs() < 0.3, "{}", last.position.y);
        assert!(route.keys.iter().all(|k| k.position.y >= 40.0 - 1e-3));

        let from_curve = scene(
            r#"{ "ring": { "type": "curve", "params": { "points": "0 5 0, 40 5 0, 40 5 40, 0 5 40", "components": "xyz" } },
                 "out": { "type": "scene_route", "inputs": { "path": "ring" }, "params": { "duration": 20, "keys": 9, "looped": true, "ease": 0 } } }"#,
        );
        let route = from_curve.route("route").unwrap();
        assert!(route.looped && route.duration() == 20.0);
        assert!(
            (route.keys[0].position - route.keys[8].position).length() < 1e-3,
            "a circuit closes"
        );
        assert!(cook_error(r#"{ "out": { "type": "scene_route" } }"#).contains("at least two points"));
    }

    #[test]
    fn volumes_join_the_scene() {
        let misty = scene(
            r#"{ "mist": { "type": "cloud_volume", "params": { "size": [80, 20, 80], "centre": [0, 10, 0], "voxel": 4, "coverage": 0.7, "seed": 4 } },
                 "out": { "type": "scene_volume", "inputs": { "volume": "mist" }, "params": { "name": "mist", "density": 0.3, "translate": [0, 5, 0] } } }"#,
        );
        let object = &misty.volumes[0];
        assert_eq!((object.name.as_str(), object.density), ("mist", 0.3));
        assert_eq!(object.volume.dims(), [20, 5, 20]);
        assert_eq!(object.transform.w_axis.y, 5.0);
        let data = object.volume.data();
        let filled = data.iter().filter(|v| **v > 0.05).count();
        assert!(
            filled > data.len() / 20 && filled < data.len(),
            "{filled} of {}",
            data.len()
        );
        assert!(data.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(
            object.volume.sample(Vec3::new(39.0, 10.0, 39.0)) < 0.05,
            "it fades out at the sides"
        );
    }
}
