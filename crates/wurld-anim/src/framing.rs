//! Shot framing: where to put a camera so a subject fills the frame the way
//! a cinematographer would ask for it. Everything is computed from the
//! subject's bounding box, so it works for a person, a tree or a building.

use crate::keys::bearing;
use wurld_core::math::{cos, sin, tan};
use wurld_core::{Aabb, AttribClass, Camera, Scene, Vec3};

/// How much of the subject the frame holds, by the usual names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShotSize {
    /// The subject small in its surroundings: a fifth of the frame height.
    ExtremeWide,
    /// The whole subject with room around it: about half the frame height.
    #[default]
    Wide,
    /// The whole subject, head to toe, filling the frame.
    Full,
    /// From the waist up.
    Medium,
    /// Head and shoulders.
    CloseUp,
    /// The face alone.
    ExtremeCloseUp,
}

impl ShotSize {
    pub const NAMES: [&'static str; 6] = ["wide", "extreme_wide", "full", "medium", "close_up", "extreme_close_up"];

    pub fn from_name(name: &str) -> Self {
        match name {
            "extreme_wide" => ShotSize::ExtremeWide,
            "full" => ShotSize::Full,
            "medium" => ShotSize::Medium,
            "close_up" => ShotSize::CloseUp,
            "extreme_close_up" => ShotSize::ExtremeCloseUp,
            _ => ShotSize::Wide,
        }
    }

    /// The slice of the subject's height that the frame shows, as (bottom,
    /// top) fractions of the height. Wider than 0 to 1 leaves room around it.
    fn slice(self) -> (f32, f32) {
        match self {
            ShotSize::ExtremeWide => (-2.0, 3.0),
            ShotSize::Wide => (-0.4, 1.6),
            ShotSize::Full => (-0.08, 1.1),
            ShotSize::Medium => (0.5, 1.07),
            ShotSize::CloseUp => (0.76, 1.04),
            ShotSize::ExtremeCloseUp => (0.87, 1.0),
        }
    }
}

/// A request for a framed shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framing {
    pub size: ShotSize,
    /// Compass bearing from the subject to the camera, in degrees: 180 puts
    /// the camera south of the subject, looking north.
    pub bearing: f32,
    /// Degrees the camera sits above (or, negative, below) the level of what it looks at.
    pub elevation: f32,
    /// Rule of thirds: -1 puts the subject on the left third line, 1 on the
    /// right, 0 in the centre. Values between are allowed.
    pub thirds: f32,
    /// The same vertically: 1 puts the subject's centre of interest on the
    /// upper third line, -1 on the lower.
    pub thirds_vertical: f32,
    /// Vertical field of view in degrees.
    pub fov: f32,
    /// Width over height of the picture.
    pub aspect: f32,
}

impl Default for Framing {
    fn default() -> Self {
        Self {
            size: ShotSize::Wide,
            bearing: 180.0,
            elevation: 5.0,
            thirds: 0.0,
            thirds_vertical: 0.0,
            fov: 35.0,
            aspect: 16.0 / 9.0,
        }
    }
}

/// The camera that frames `subject` as asked. Its focus is on the subject.
pub fn frame(subject: &Aabb, framing: &Framing) -> Camera {
    let size = subject.size();
    let height = size.y.max(1e-3);
    let (bottom, top) = framing.size.slice();
    let visible = (top - bottom) * height;
    let centre = subject.centre();
    let look = Vec3::new(centre.x, subject.min.y + (bottom + top) * 0.5 * height, centre.z);
    let half = tan((framing.fov * 0.5).to_radians()).max(1e-4);
    let mut distance = visible * 0.5 / half;
    // Wide and full shots must also hold the subject's width.
    if matches!(framing.size, ShotSize::ExtremeWide | ShotSize::Wide | ShotSize::Full) {
        let width = size.x.max(size.z) * 1.15;
        distance = distance.max(width * 0.5 / (half * framing.aspect));
    }
    let elevation = framing.elevation.to_radians();
    let away = bearing(framing.bearing) * cos(elevation) + Vec3::Y * sin(elevation);
    let position = look + away * distance;
    // Rule of thirds: aim beside the subject so it sits on a third line.
    let forward = (look - position).normalize();
    let right = forward.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = right.cross(forward);
    let (frame_height, frame_width) = (2.0 * distance * half, 2.0 * distance * half * framing.aspect);
    let target =
        look - right * framing.thirds * frame_width / 6.0 + up * (-framing.thirds_vertical) * frame_height / 6.0;
    Camera {
        name: "frame".to_owned(),
        position,
        target,
        fov: framing.fov,
        focus: distance,
        ..Default::default()
    }
}

/// An over-the-shoulder shot: the camera behind `shoulder` (the listener),
/// looking past their head at `subject` (the speaker). `side` is 1 to look
/// over the right shoulder, -1 over the left. The subject sits on the third
/// line away from the shoulder, which fills the other edge of the frame.
pub fn over_shoulder(subject: &Aabb, shoulder: &Aabb, side: f32, fov: f32) -> Camera {
    let eye = |b: &Aabb| Vec3::new(b.centre().x, b.min.y + b.size().y * 0.92, b.centre().z);
    let (speaker, listener) = (eye(subject), eye(shoulder));
    let line = (speaker - listener) * Vec3::new(1.0, 0.0, 1.0);
    let between = line.length().max(1e-3);
    let forward = line / between;
    let right = forward.cross(Vec3::Y);
    let scale = shoulder.size().y.max(0.5) / 1.75;
    // Back and to the side of the listener's head, a little above it.
    let position = listener - forward * 0.75 * scale + right * side * 0.38 * scale + Vec3::Y * 0.08 * scale;
    let distance = position.distance(speaker);
    let half = tan((fov * 0.5).to_radians());
    // The speaker a third of the way in from the far edge.
    let target = speaker + right * side * distance * half * 0.35;
    Camera {
        name: "over_shoulder".to_owned(),
        position,
        target,
        fov,
        focus: distance,
        ..Default::default()
    }
}

/// The bounds of a named subject in a scene: the points, primitives and
/// instances that are in the group `name`, in the root geometry or in
/// anything instanced under it (scenes pack their inputs, so a subject is
/// usually one level down). An empty name means the whole scene.
pub fn subject_bounds(scene: &Scene, name: &str) -> Option<Aabb> {
    let root = &scene.root;
    if name.is_empty() {
        let bounds = root.bounds();
        return (!bounds.is_empty()).then_some(bounds);
    }
    let bounds = group_bounds(root, name, 0);
    (!bounds.is_empty()).then_some(bounds)
}

/// The box around the members of a group within a geometry, in its own space.
fn group_bounds(geometry: &wurld_core::Geometry, name: &str, depth: usize) -> Aabb {
    let mut bounds = Aabb::default();
    if let Some(group) = geometry.group(AttribClass::Point, name) {
        for (p, _) in geometry.positions().iter().zip(group).filter(|(_, g)| **g != 0) {
            bounds.add(*p);
        }
    }
    if let Some(group) = geometry.group(AttribClass::Prim, name) {
        for prim in (0..geometry.num_prims()).filter(|&i| group[i] != 0) {
            for &point in geometry.prim_points(prim) {
                bounds.add(geometry.positions()[point as usize]);
            }
        }
    }
    let instances = &geometry.instances;
    if instances.is_empty() || depth > 8 {
        return bounds;
    }
    let key = format!("{}{name}", wurld_core::names::GROUP_PREFIX);
    let members = instances.attribs.get::<i32>(&key);
    // Each prototype is looked into once, however many instances it has.
    let mut whole: Vec<Option<Aabb>> = vec![None; instances.prototypes().len()];
    let mut within: Vec<Option<Aabb>> = vec![None; instances.prototypes().len()];
    for (i, transform) in instances.transforms().iter().enumerate() {
        let prototype = instances.prototype_ids()[i] as usize;
        let inner = if members.is_some_and(|m| m[i] != 0) {
            *whole[prototype].get_or_insert_with(|| instances.prototypes()[prototype].bounds())
        } else {
            *within[prototype].get_or_insert_with(|| group_bounds(&instances.prototypes()[prototype], name, depth + 1))
        };
        if !inner.is_empty() {
            bounds = bounds.union(&inner.transformed(transform));
        }
    }
    bounds
}

/// Puts everything in a geometry (points and instances) into the group
/// `name`, so cameras and stories can find it as a subject.
pub fn mark_subject(geometry: &mut wurld_core::Geometry, name: &str) {
    let points = geometry.num_points();
    if points > 0 {
        *geometry.group_mut(AttribClass::Point, name) = vec![1; points];
    }
    let instances = geometry.instances.len();
    if instances > 0 {
        let key = format!("{}{name}", wurld_core::names::GROUP_PREFIX);
        geometry
            .instances
            .attribs
            .set(&key, vec![1i32; instances])
            .expect("one value per instance");
    }
}

/// Where a point lands in the picture: x and y from -1 (left, bottom) to 1
/// (right, top), or `None` behind the camera.
pub fn project(camera: &Camera, aspect: f32, point: Vec3) -> Option<(f32, f32)> {
    let forward = (camera.target - camera.position).normalize();
    let right = forward.cross(camera.up).normalize();
    let up = right.cross(forward);
    let d = point - camera.position;
    let depth = d.dot(forward);
    if depth <= 0.0 {
        return None;
    }
    let half = tan((camera.fov * 0.5).to_radians());
    Some((d.dot(right) / (depth * half * aspect), d.dot(up) / (depth * half)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use wurld_core::{Geometry, Mat4};

    fn person() -> Aabb {
        Aabb::new(Vec3::new(9.7, 0.0, 4.8), Vec3::new(10.3, 1.8, 5.2))
    }

    #[test]
    fn shot_sizes_show_the_right_slice() {
        let subject = person();
        let (feet, head) = (Vec3::new(10.0, 0.0, 5.0), Vec3::new(10.0, 1.8, 5.0));
        let mut last_distance = f32::INFINITY;
        for (size, head_in, feet_in) in [
            (ShotSize::ExtremeWide, true, true),
            (ShotSize::Wide, true, true),
            (ShotSize::Full, true, true),
            (ShotSize::Medium, true, false),
            (ShotSize::CloseUp, true, false),
            (ShotSize::ExtremeCloseUp, true, false),
        ] {
            let framing = Framing {
                size,
                elevation: 0.0,
                ..Default::default()
            };
            let camera = frame(&subject, &framing);
            let distance = camera.position.distance(camera.target);
            assert!(distance < last_distance, "{size:?} is closer than the size before");
            last_distance = distance;
            assert!((camera.focus - distance).abs() < 1e-4);
            let inside =
                |p: Vec3| project(&camera, framing.aspect, p).is_some_and(|(x, y)| x.abs() <= 1.0 && y.abs() <= 1.0);
            assert_eq!(inside(head), head_in, "{size:?}: head");
            assert_eq!(inside(feet), feet_in, "{size:?}: feet");
            // Bearing 180: the camera is south (+Z) of the subject.
            assert!(camera.position.z > 5.0 && (camera.position.x - 10.0).abs() < 1e-3);
        }
        // A full shot fills most of the frame height with the subject.
        let camera = frame(
            &subject,
            &Framing {
                size: ShotSize::Full,
                elevation: 0.0,
                ..Default::default()
            },
        );
        let (top, bottom) = (
            project(&camera, 1.78, head).unwrap().1,
            project(&camera, 1.78, feet).unwrap().1,
        );
        assert!(
            top > 0.7 && top < 1.0 && bottom < -0.7 && bottom > -1.0,
            "{top} {bottom}"
        );
        for name in ShotSize::NAMES {
            assert_eq!(
                serde_json::to_string(&ShotSize::from_name(name)).unwrap(),
                format!("\"{name}\"")
            );
        }
    }

    #[test]
    fn thirds_bearing_and_elevation_place_the_subject() {
        let subject = person();
        let chest = Vec3::new(10.0, 1.41, 5.0);
        let on = |thirds: f32, vertical: f32| {
            let framing = Framing {
                size: ShotSize::Medium,
                thirds,
                thirds_vertical: vertical,
                elevation: 0.0,
                ..Default::default()
            };
            project(&frame(&subject, &framing), framing.aspect, chest).unwrap()
        };
        let (x, y) = on(-1.0, 0.0);
        assert!((x + 1.0 / 3.0).abs() < 0.02 && y.abs() < 0.02, "left third: {x} {y}");
        assert!((on(1.0, 0.0).0 - 1.0 / 3.0).abs() < 0.02);
        assert!((on(0.0, 1.0).1 - 1.0 / 3.0).abs() < 0.02, "upper third");
        let east = frame(
            &subject,
            &Framing {
                bearing: 90.0,
                elevation: 30.0,
                ..Default::default()
            },
        );
        assert!(east.position.x > 12.0 && (east.position.z - 5.0).abs() < 1e-3);
        assert!(east.position.y > east.target.y + 1.0, "raised 30 degrees");
        // A wide subject is held in a wide shot.
        let wall = Aabb::new(Vec3::new(-20.0, 0.0, 0.0), Vec3::new(20.0, 2.0, 0.5));
        let framing = Framing::default();
        let camera = frame(&wall, &framing);
        let (x, _) = project(&camera, framing.aspect, Vec3::new(20.0, 1.0, 0.0)).unwrap();
        assert!(x.abs() < 1.0, "the end of the wall is in frame: {x}");
    }

    #[test]
    fn over_the_shoulder_sees_past_the_listener() {
        let speaker = person();
        let listener = Aabb::new(Vec3::new(9.7, 0.0, 6.3), Vec3::new(10.3, 1.75, 6.7));
        let camera = over_shoulder(&speaker, &listener, 1.0, 40.0);
        assert!(camera.position.z > 6.9, "behind the listener: {}", camera.position);
        let (sx, sy) = project(&camera, 1.78, Vec3::new(10.0, 1.66, 5.0)).unwrap();
        let (lx, _) = project(&camera, 1.78, Vec3::new(10.0, 1.61, 6.5)).unwrap();
        assert!(
            sx.abs() < 0.6 && sy.abs() < 0.5,
            "the speaker's face is in frame: {sx} {sy}"
        );
        assert!(
            lx.signum() != sx.signum() || lx.abs() > sx.abs(),
            "the listener is to the side: {lx} against {sx}"
        );
        let other = over_shoulder(&speaker, &listener, -1.0, 40.0);
        assert!((other.position.x - 10.0).signum() != (camera.position.x - 10.0).signum());
    }

    #[test]
    fn subjects_are_found_by_group() {
        let mut hero = Geometry::from_points(vec![Vec3::new(1.0, 0.0, 1.0), Vec3::new(2.0, 2.0, 2.0)]);
        mark_subject(&mut hero, "hero");
        let mut prop = Geometry::from_points(vec![Vec3::ZERO, Vec3::ONE]);
        prop.add_polygon(&[0, 1, 0]);
        let mut packed = Geometry::packed(Arc::new(prop), Mat4::from_translation(Vec3::X * 50.0));
        mark_subject(&mut packed, "tree");
        let mut root = Geometry::from_points(vec![Vec3::splat(-9.0)]);
        root.merge(&hero).unwrap();
        root.merge(&packed).unwrap();
        let scene = Scene::new(Arc::new(root)).unwrap();
        let hero = subject_bounds(&scene, "hero").unwrap();
        assert_eq!((hero.min, hero.max), (Vec3::new(1.0, 0.0, 1.0), Vec3::splat(2.0)));
        let tree = subject_bounds(&scene, "tree").unwrap();
        assert_eq!((tree.min.x, tree.max.x), (50.0, 51.0));
        assert!(subject_bounds(&scene, "nobody").is_none());
        assert_eq!(subject_bounds(&scene, "").unwrap().min, Vec3::splat(-9.0));
    }
}
