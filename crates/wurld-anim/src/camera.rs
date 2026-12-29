//! Camera nodes. Each takes a scene and returns it with one camera set, so
//! they chain after `scene_output`; each also works with nothing wired,
//! starting from an empty scene. The camera replaces any camera of the same
//! name, and the default name is `main`, the view renderers use.
//!
//! A subject is what the shot is about. Wire geometry into `subject`, or
//! name a group of the scene with `subject_name` (the node `subject` makes
//! one); with neither, the subject is the whole scene.

use crate::framing::{Framing, ShotSize, frame, over_shoulder, subject_bounds};
use crate::keys::{Easing, bearing};
use crate::nodes::time_param;
use crate::path::Path;
use crate::story::Handheld;
use std::sync::Arc;
use wurld_core::math::{lerp, tan};
use wurld_core::{Aabb, AttribClass, Camera, Geometry, Route, RouteKey, Scene, Vec3};
use wurld_graph::{Cook, CookError, NodeDef, ParamDef, Registry, ValueType};

/// A camera node: the shared inputs and parameters.
fn camera_node(name: &str, doc: &str) -> NodeDef {
    NodeDef::new(name, "camera", doc)
        .optional_input("scene", ValueType::Scene)
        .optional_input("subject", ValueType::Geometry)
        .output(ValueType::Scene)
        .param(
            ParamDef::string("name", "main")
                .doc("Name of the camera. It replaces a camera of the same name; `main` is the view renderers use."),
        )
        .param(
            ParamDef::string("subject_name", "")
                .doc("Group of the scene to look at when nothing is wired into `subject`. Empty is the whole scene."),
        )
        .param(
            ParamDef::float("fstop", 0.0)
                .range(0.0, 22.0)
                .doc("Aperture as an f-number, focused on the subject. 0 keeps everything sharp."),
        )
        .param(
            ParamDef::float("handheld", 0.0)
                .range(0.0, 0.3)
                .doc("Size of a hand-held wander added to the camera, in metres. 0 is a tripod."),
        )
}

fn base_scene(c: &Cook) -> Result<Scene, CookError> {
    Ok(match c.opt::<Arc<Scene>>("scene")? {
        Some(scene) => (*scene).clone(),
        None => Scene::new(Arc::new(Geometry::new()))?,
    })
}

/// The box around the node's subject.
fn subject(c: &Cook, scene: &Scene) -> Result<Aabb, CookError> {
    if let Some(geometry) = c.opt::<Arc<Geometry>>("subject")? {
        let bounds = geometry.bounds();
        if bounds.is_empty() {
            return Err("the subject is empty".into());
        }
        return Ok(bounds);
    }
    let name = c.str("subject_name");
    subject_bounds(scene, name).ok_or_else(|| {
        if name.is_empty() {
            "nothing to look at: wire a subject or a scene".into()
        } else {
            format!("the scene has no subject named `{name}`").into()
        }
    })
}

/// Which way the wired subject is travelling, if it says (`follow_path`,
/// `character_on_path` and the crowd record it as the detail attribute `heading`).
fn subject_heading(c: &Cook) -> Result<Option<Vec3>, CookError> {
    Ok(c.opt::<Arc<Geometry>>("subject")?.and_then(|g| {
        let heading = g
            .attribs(AttribClass::Detail)
            .get::<Vec3>("heading")?
            .first()
            .copied()?;
        (heading * Vec3::new(1.0, 0.0, 1.0)).try_normalize()
    }))
}

/// Puts the camera into the scene under the node's name, with its aperture
/// and hand-held wander, and returns the scene.
fn finish(c: &Cook, mut scene: Scene, mut camera: Camera, time: f32) -> Result<wurld_graph::Value, CookError> {
    camera.name = c.str("name").to_owned();
    camera.fstop = c.f32("fstop");
    if camera.focus <= 0.0 {
        camera.focus = camera.position.distance(camera.target);
    }
    let amount = c.f32("handheld");
    if amount > 0.0 {
        let hand = Handheld {
            amount,
            frequency: 1.2,
            seed: 0,
        };
        hand.apply(&mut camera, time);
    }
    set_camera(&mut scene, camera);
    Ok(scene.into())
}

fn set_camera(scene: &mut Scene, camera: Camera) {
    match scene.cameras.iter_mut().find(|k| k.name == camera.name) {
        Some(slot) => *slot = camera,
        None => scene.cameras.push(camera),
    }
}

/// Progress from 0 to 1 of a move that starts at `start` and lasts `duration` seconds.
fn progress(c: &Cook) -> f32 {
    let duration = c.f32("duration");
    let t = if duration > 0.0 {
        ((c.f32("time") - c.f32("start")) / duration).clamp(0.0, 1.0)
    } else {
        1.0
    };
    Easing::from_name(c.str("ease")).apply(t)
}

fn move_params(def: NodeDef, duration: f64) -> NodeDef {
    def.param(time_param())
        .param(ParamDef::float("start", 0.0).doc("Second at which the move begins."))
        .param(
            ParamDef::float("duration", duration)
                .range(0.0, 120.0)
                .doc("Seconds the move takes. Before and after, the camera holds its end positions."),
        )
        .param(
            ParamDef::choice("ease", &Easing::NAMES)
                .doc("How the move starts and stops: `in_out` gently at both ends, `linear` at constant speed."),
        )
}

fn size_param(name: &str, doc: &str) -> ParamDef {
    ParamDef::choice(name, &ShotSize::NAMES).doc(doc)
}

fn framing(c: &Cook, size: &str) -> Framing {
    Framing {
        size: ShotSize::from_name(c.str(size)),
        bearing: c.f32("bearing"),
        elevation: c.f32("elevation"),
        thirds: c.f32("thirds"),
        thirds_vertical: c.f32("thirds_vertical"),
        fov: c.f32("fov"),
        aspect: c.f32("aspect").max(0.1),
    }
}

fn framing_params(def: NodeDef) -> NodeDef {
    def.param(ParamDef::float("bearing", 180.0).range(0.0, 360.0).doc(
        "Compass bearing from the subject to the camera, in degrees: 180 stands the camera south of it, looking north.",
    ))
    .param(
        ParamDef::float("elevation", 5.0)
            .range(-80.0, 89.0)
            .doc("Degrees the camera sits above what it looks at. Negative looks up from below."),
    )
    .param(
        ParamDef::float("thirds", 0.0)
            .range(-1.0, 1.0)
            .doc("Rule of thirds: -1 puts the subject on the left third line, 1 on the right, 0 in the centre."),
    )
    .param(
        ParamDef::float("thirds_vertical", 0.0)
            .range(-1.0, 1.0)
            .doc("The same vertically: 1 puts the subject on the upper third line, -1 on the lower."),
    )
    .param(
        ParamDef::float("fov", 35.0)
            .range(2.0, 120.0)
            .doc("Vertical field of view in degrees."),
    )
    .param(
        ParamDef::float("aspect", 16.0 / 9.0)
            .range(0.3, 4.0)
            .doc("Width over height of the picture, which decides how far back a wide shot must stand."),
    )
}

pub fn register(registry: &mut Registry) {
    registry.add(
        framing_params(
            camera_node(
                "camera_frame",
                "Frames a subject by the name of the shot: wide, full, medium, close-up and so on, from a compass bearing, with the rule of thirds. With `shoulder` wired it is an over-the-shoulder shot past that figure.",
            )
            .optional_input("shoulder", ValueType::Geometry)
            .param(size_param("size", "How much of the subject fills the frame: `wide` leaves room around it, `full` is head to toe, `medium` from the waist up, `close_up` head and shoulders."))
            .param(ParamDef::float("side", 1.0).range(-1.0, 1.0).doc("For over-the-shoulder shots: 1 looks over the right shoulder, -1 over the left.")),
        )
        .cook(|c| {
            let scene = base_scene(c)?;
            let subject = subject(c, &scene)?;
            let camera = match c.opt::<Arc<Geometry>>("shoulder")? {
                Some(shoulder) => over_shoulder(&subject, &shoulder.bounds(), if c.f32("side") < 0.0 { -1.0 } else { 1.0 }, c.f32("fov")),
                None => frame(&subject, &framing(c, "size")),
            };
            finish(c, scene, camera, 0.0)
        }),
    );
    registry.add(
        framing_params(move_params(
            camera_node(
                "camera_dolly",
                "Dollies between two framings of a subject: push in from wide to close-up, pull back, or track round by changing the bearing. With `hold_size` it is a dolly zoom: the lens changes while the subject stays the same size.",
            )
            .param(size_param("size", "Framing at the start of the move."))
            .param(size_param("to_size", "Framing at the end of the move."))
            .param(ParamDef::float("to_bearing", 180.0).range(-360.0, 720.0).doc("Bearing from the subject to the camera at the end, in degrees. The camera swings round the subject between the two."))
            .param(ParamDef::float("to_fov", 35.0).range(2.0, 120.0).doc("Field of view at the end of the move, in degrees."))
            .param(ParamDef::bool("hold_size", false).doc("Dolly zoom: ignore `to_size` and move the camera so the subject stays as large as at the start while the field of view changes.")),
            4.0,
        ))
        .cook(|c| {
            let scene = base_scene(c)?;
            let subject = subject(c, &scene)?;
            let t = progress(c);
            let from = framing(c, "size");
            let fov = lerp(from.fov, c.f32("to_fov"), t);
            let mut now = Framing { bearing: lerp(from.bearing, c.f32("to_bearing"), t), fov, ..from };
            let start = frame(&subject, &Framing { bearing: now.bearing, ..from });
            let camera = if c.bool("hold_size") {
                // The same width of scene at the subject: distance times tan(fov / 2) is constant.
                let mut camera = frame(&subject, &now);
                let look = camera.target;
                let away = (camera.position - look).normalize_or(Vec3::Z);
                let distance = start.position.distance(start.target) * tan((from.fov * 0.5).to_radians()) / tan((fov * 0.5).to_radians()).max(1e-4);
                camera.position = look + away * distance;
                camera.focus = distance;
                camera
            } else {
                now.size = ShotSize::from_name(c.str("to_size"));
                let end = frame(&subject, &Framing { fov: c.f32("to_fov"), ..now });
                Camera {
                    position: start.position.lerp(end.position, t),
                    target: start.target.lerp(end.target, t),
                    fov,
                    focus: lerp(start.focus, end.focus, t),
                    ..start
                }
            };
            finish(c, scene, camera, c.f32("time"))
        }),
    );
    registry.add(
        move_params(
            camera_node(
                "camera_crane",
                "A crane shot: the camera rises (or sinks) and swings on an arm about the subject, looking at it all the way.",
            )
            .param(ParamDef::float("distance", 8.0).range(0.1, 500.0).doc("Distance over the ground from the subject at the start, in metres."))
            .param(ParamDef::float("to_distance", 8.0).range(0.1, 500.0).doc("Distance over the ground from the subject at the end, in metres."))
            .param(ParamDef::float("height", 1.0).doc("Height of the camera above the subject's base at the start, in metres."))
            .param(ParamDef::float("to_height", 6.0).doc("Height of the camera above the subject's base at the end, in metres."))
            .param(ParamDef::float("bearing", 180.0).range(0.0, 360.0).doc("Compass bearing from the subject to the camera at the start, in degrees."))
            .param(ParamDef::float("to_bearing", 180.0).range(-360.0, 720.0).doc("Bearing at the end. The arm swings between the two."))
            .param(ParamDef::float("look_height", 0.6).range(0.0, 1.5).doc("What the camera looks at, as a fraction of the subject's height: 0 its base, 1 its top."))
            .param(ParamDef::float("fov", 35.0).range(2.0, 120.0).doc("Vertical field of view in degrees.")),
            6.0,
        )
        .cook(|c| {
            let scene = base_scene(c)?;
            let subject = subject(c, &scene)?;
            let t = progress(c);
            let centre = subject.centre();
            let base = Vec3::new(centre.x, subject.min.y, centre.z);
            let arm = bearing(lerp(c.f32("bearing"), c.f32("to_bearing"), t)) * lerp(c.f32("distance"), c.f32("to_distance"), t);
            let camera = Camera {
                position: base + arm + Vec3::Y * lerp(c.f32("height"), c.f32("to_height"), t),
                target: base + Vec3::Y * subject.size().y * c.f32("look_height"),
                fov: c.f32("fov"),
                ..Default::default()
            };
            finish(c, scene, camera, c.f32("time"))
        }),
    );
    registry.add(
        camera_node(
            "camera_follow",
            "Follows a moving subject at a fixed distance: behind it, ahead of it looking back, beside it, or from a compass bearing. The subject says which way it travels (`follow_path`, `character_on_path` and `crowd` record it).",
        )
        .param(time_param())
        .param(ParamDef::choice("from", &["behind", "ahead", "left", "right", "compass"]).doc("Where the camera rides relative to the subject's direction of travel. `compass` uses `bearing` instead."))
        .param(ParamDef::float("bearing", 180.0).range(0.0, 360.0).doc("For `compass`, and for subjects that do not say where they are going: bearing from the subject to the camera, in degrees."))
        .param(ParamDef::float("distance", 5.0).range(0.1, 500.0).doc("Distance over the ground from the subject, in metres."))
        .param(ParamDef::float("height", 1.8).doc("Height of the camera above the subject's base, in metres."))
        .param(ParamDef::float("look_height", 0.8).range(0.0, 1.5).doc("What the camera looks at, as a fraction of the subject's height."))
        .param(ParamDef::float("lead", 0.0).range(-20.0, 20.0).doc("Metres ahead of the subject that the camera aims, which leaves room in the frame in front of it."))
        .param(ParamDef::float("fov", 40.0).range(2.0, 120.0).doc("Vertical field of view in degrees."))
        .cook(|c| {
            let scene = base_scene(c)?;
            let subject = subject(c, &scene)?;
            let centre = subject.centre();
            let base = Vec3::new(centre.x, subject.min.y, centre.z);
            let heading = subject_heading(c)?;
            let compass = bearing(c.f32("bearing"));
            let forward = heading.unwrap_or(-compass);
            // Right of travel: with Y up and right-handed, forward × up.
            let right = forward.cross(Vec3::Y);
            let away = match (c.str("from"), heading) {
                ("compass", _) | (_, None) => compass,
                ("ahead", _) => forward,
                ("left", _) => -right,
                ("right", _) => right,
                _ => -forward,
            };
            let camera = Camera {
                position: base + away * c.f32("distance") + Vec3::Y * c.f32("height"),
                target: base + Vec3::Y * subject.size().y * c.f32("look_height") + forward * c.f32("lead"),
                fov: c.f32("fov"),
                ..Default::default()
            };
            finish(c, scene, camera, c.f32("time"))
        }),
    );
    registry.add(
        move_params(
            camera_node(
                "camera_rail",
                "Rides the camera along a curve, like a camera on rails or a drone on a planned line. It looks at the subject, along the rail, or at a fixed point, and also records the move as a route of the same name for viewers to play.",
            )
            .input("path", ValueType::Geometry)
            .param(ParamDef::choice("look", &["subject", "ahead", "target"]).doc("What the camera looks at: the subject, the rail ahead of it, or the point `target`."))
            .param(ParamDef::vec3("target", [0.0, 1.0, 0.0]).doc("For `target`: the point to look at, in metres."))
            .param(ParamDef::float("look_height", 0.6).range(0.0, 1.5).doc("For `subject`: what to look at, as a fraction of the subject's height."))
            .param(ParamDef::float("height", 0.0).doc("Metres the camera rides above the curve."))
            .param(ParamDef::float("fov", 40.0).range(2.0, 120.0).doc("Vertical field of view at the start, in degrees."))
            .param(ParamDef::float("to_fov", 40.0).range(2.0, 120.0).doc("Field of view at the end: a different value zooms during the ride."))
            .param(ParamDef::int("route_keys", 13).range(2.0, 200.0).doc("Number of keys in the recorded route.")),
            8.0,
        )
        .cook(|c| {
            let mut scene = base_scene(c)?;
            let path = Path::first(&*c.geometry("path")?, "path")?;
            let look = c.str("look");
            let aim = match look {
                "subject" => {
                    let subject = subject(c, &scene)?;
                    let centre = subject.centre();
                    Some(Vec3::new(centre.x, subject.min.y + subject.size().y * c.f32("look_height"), centre.z))
                }
                "target" => Some(c.vec3("target")),
                _ => None,
            };
            let (length, lift) = (path.length(), Vec3::Y * c.f32("height"));
            let (fov, to_fov) = (c.f32("fov"), c.f32("to_fov"));
            let at = |t: f32| -> (Vec3, Vec3, f32) {
                let position = path.smooth_at(t * length) + lift;
                let target = aim.unwrap_or_else(|| {
                    let ahead = path.smooth_at((t * length + 2.0).min(length)) + lift;
                    let behind = path.smooth_at((t * length + 2.0).min(length) - 2.0) + lift;
                    position + (ahead - behind).normalize_or(Vec3::NEG_Z) * 10.0
                });
                (position, target, lerp(fov, to_fov, t))
            };
            let (position, target, fov_now) = at(progress(c));
            let camera = Camera { position, target, fov: fov_now, ..Default::default() };
            // The same move as a route, so a viewer can play it without cooking each frame.
            let (start, duration) = (c.f32("start"), c.f32("duration").max(0.0));
            let ease = Easing::from_name(c.str("ease"));
            let keys = c.usize("route_keys").max(2);
            let route = Route {
                name: c.str("name").to_owned(),
                keys: (0..keys)
                    .map(|i| {
                        let u = i as f32 / (keys - 1) as f32;
                        let (position, target, fov) = at(ease.apply(u));
                        RouteKey { time: start + u * duration.max(1e-3), position, target, fov }
                    })
                    .collect(),
                looped: false,
            };
            scene.routes.retain(|r| r.name != route.name);
            scene.routes.push(route);
            finish(c, scene, camera, c.f32("time"))
        }),
    );
    registry.add(
        NodeDef::new(
            "camera_handheld",
            "camera",
            "Makes a camera of the scene hand-held: a slow wander of position and aim, with an optional quicker tremor, the same every time for the same seed.",
        )
        .input("scene", ValueType::Scene)
        .output(ValueType::Scene)
        .param(time_param())
        .param(ParamDef::string("name", "main").doc("Name of the camera to move."))
        .param(ParamDef::float("amount", 0.03).range(0.0, 0.5).doc("Size of the wander, in metres. 0.02 is a steady hand, 0.1 is someone walking."))
        .param(ParamDef::float("frequency", 1.2).range(0.05, 10.0).doc("Wanders per second."))
        .param(ParamDef::float("tremor", 0.0).range(0.0, 1.0).doc("A fast shake on top, as a fraction of the amount: for running, impacts, engines."))
        .param(ParamDef::int("seed", 0).doc("Changes the movement."))
        .cook(|c| {
            let mut scene = (*c.get::<Arc<Scene>>("scene")?).clone();
            let name = c.str("name");
            let Some(mut camera) = scene.camera(name).cloned() else {
                return Err(format!("the scene has no camera named `{name}`").into());
            };
            let (time, seed) = (c.f32("time"), c.seed("seed"));
            let hand = Handheld { amount: c.f32("amount"), frequency: c.f32("frequency"), seed };
            hand.apply(&mut camera, time);
            let tremor = Handheld { amount: hand.amount * c.f32("tremor") * 0.3, frequency: hand.frequency * 9.0, seed: seed ^ 0x7f4a_7c15 };
            tremor.apply(&mut camera, time);
            set_camera(&mut scene, camera);
            Ok(scene.into())
        }),
    );
}
