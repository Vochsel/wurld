//! Cooking the places of a story, and measuring what is in a cooked scene.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use wurld_anim::story::Shot;
use wurld_core::math::tan;
use wurld_core::{AttribClass, Camera, Geometry, Mat4, Scene, Vec3};
use wurld_graph::{Evaluator, FsResolver, Graph, Value};
use wurld_render::{Frame, RenderSettings};

/// The places of a library, opened as they are asked for. Each keeps its
/// evaluator, so cooking another moment of a place reuses what did not change.
pub struct Places {
    library: PathBuf,
    open: BTreeMap<String, (Arc<Graph>, Evaluator)>,
}

impl Places {
    pub fn new(library: &Path) -> Self {
        Self {
            library: library.to_path_buf(),
            open: BTreeMap::new(),
        }
    }

    pub fn file(library: &Path, place: &str) -> PathBuf {
        library.join(format!("places/{place}/place.json"))
    }

    fn open(&mut self, place: &str) -> Result<&mut (Arc<Graph>, Evaluator), String> {
        if !self.open.contains_key(place) {
            let path = Self::file(&self.library, place);
            let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            let graph = Graph::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            let evaluator = Evaluator::new(
                Arc::new(wurld_nodes::registry()),
                Arc::new(FsResolver::new(&self.library)),
            );
            self.open.insert(place.to_owned(), (Arc::new(graph), evaluator));
        }
        Ok(self.open.get_mut(place).expect("just opened"))
    }

    pub fn graph(&mut self, place: &str) -> Result<Arc<Graph>, String> {
        Ok(self.open(place)?.0.clone())
    }

    /// Plans a shot's place without cooking: every structural mistake is found.
    pub fn check(&mut self, shot: &Shot, fps: f64) -> Result<usize, String> {
        let (graph, evaluator) = self.open(&shot.place)?;
        evaluator
            .check(graph, &shot.cook_context(0.0, fps))
            .map_err(|e| format!("shot `{}`: {e}", shot.id))
    }

    /// The scene of a shot at `local` seconds into it.
    pub fn scene(&mut self, shot: &Shot, local: f64, fps: f64) -> Result<Arc<Scene>, String> {
        let (graph, evaluator) = self.open(&shot.place)?;
        let cooked = evaluator
            .cook(graph, &shot.cook_context(local, fps))
            .map_err(|e| format!("shot `{}`: {e}", shot.id))?;
        match cooked.value {
            Value::Scene(scene) => Ok(scene),
            other => Err(format!(
                "shot `{}`: the place `{}` makes a {:?}, not a scene",
                shot.id,
                shot.place,
                other.ty()
            )),
        }
    }

    /// Drops cooked results, to give memory back between heavy places.
    pub fn close(&mut self) {
        self.open.clear();
    }
}

/// The place's own time at `local` seconds into a shot.
pub fn place_time(shot: &Shot, local: f64) -> f32 {
    ((shot.time + local * shot.speed) as f32).max(0.0)
}

/// The points of a named subject in world space, in a stable order: the
/// members of the group `name` in the root and in anything instanced under
/// it. At most `limit` points are returned.
pub fn subject_points(scene: &Scene, name: &str, limit: usize) -> Vec<Vec3> {
    let mut out = Vec::new();
    collect(&scene.root, name, &Mat4::IDENTITY, false, 0, limit, &mut out);
    out
}

fn collect(
    geometry: &Geometry,
    name: &str,
    to_world: &Mat4,
    whole: bool,
    depth: usize,
    limit: usize,
    out: &mut Vec<Vec3>,
) {
    let group = geometry.group(AttribClass::Point, name);
    for (i, p) in geometry.positions().iter().enumerate() {
        if out.len() >= limit {
            return;
        }
        if whole || group.is_some_and(|g| g[i] != 0) {
            out.push(to_world.transform_point3(*p));
        }
    }
    let instances = &geometry.instances;
    if instances.is_empty() || depth > 8 {
        return;
    }
    let key = format!("{}{name}", wurld_core::names::GROUP_PREFIX);
    let members = instances.attribs.get::<i32>(&key);
    // Whether a prototype holds any member at all, looked up once each.
    let mut holds: Vec<Option<bool>> = vec![None; instances.prototypes().len()];
    for (i, transform) in instances.transforms().iter().enumerate() {
        if out.len() >= limit {
            return;
        }
        let prototype = instances.prototype_ids()[i] as usize;
        let inside = whole || members.is_some_and(|m| m[i] != 0);
        let proto = &instances.prototypes()[prototype];
        if !inside && !*holds[prototype].get_or_insert_with(|| has_member(proto, name, depth + 1)) {
            continue;
        }
        collect(proto, name, &(*to_world * *transform), inside, depth + 1, limit, out);
    }
}

fn has_member(geometry: &Geometry, name: &str, depth: usize) -> bool {
    if geometry
        .group(AttribClass::Point, name)
        .is_some_and(|g| g.iter().any(|&v| v != 0))
    {
        return true;
    }
    let instances = &geometry.instances;
    if instances.is_empty() || depth > 8 {
        return false;
    }
    let key = format!("{}{name}", wurld_core::names::GROUP_PREFIX);
    if instances
        .attribs
        .get::<i32>(&key)
        .is_some_and(|m| m.iter().any(|&v| v != 0))
    {
        return true;
    }
    instances.prototypes().iter().any(|p| has_member(p, name, depth + 1))
}

/// A quick render for measuring: one path per pixel, no clouds. What matters
/// is the depth image.
pub fn probe(scene: &Scene, camera: &Camera, width: u32, height: u32, time: f32) -> Frame {
    let camera = Camera {
        fstop: 0.0,
        ..camera.clone()
    };
    wurld_render::render_frame(
        scene,
        &RenderSettings {
            width,
            height,
            samples: 1,
            max_bounces: 1,
            max_volume_bounces: 1,
            camera: Some(camera),
            time,
            no_clouds: true,
            ..Default::default()
        },
    )
}

/// A camera looking straight down from `eye`, north at the top of the picture.
pub fn down_camera(eye: Vec3, fov: f32) -> Camera {
    Camera {
        name: "probe".to_owned(),
        position: eye,
        target: eye - Vec3::Y * 10.0,
        up: -Vec3::Z,
        fov,
        fstop: 0.0,
        ..Default::default()
    }
}

/// The world position seen at a pixel of a probe, or `None` for sky.
pub fn probe_hit(frame: &Frame, camera: &Camera, x: u32, y: u32) -> Option<Vec3> {
    let depth = frame.depth[(y * frame.width + x) as usize];
    if !depth.is_finite() {
        return None;
    }
    let forward = (camera.target - camera.position).normalize();
    let right = forward.cross(camera.up).normalize();
    let up = right.cross(forward);
    let half = tan((camera.fov * 0.5).to_radians());
    let aspect = frame.width as f32 / frame.height as f32;
    let u = ((x as f32 + 0.5) / frame.width as f32 * 2.0 - 1.0) * half * aspect;
    let v = (1.0 - (y as f32 + 0.5) / frame.height as f32 * 2.0) * half;
    let direction = (forward + right * u + up * v).normalize();
    Some(camera.position + direction * depth)
}

/// Metres from a point straight down to the first surface, or `None` when
/// nothing lies below: the point is under the ground or off the edge of the place.
pub fn clearance_below(scene: &Scene, point: Vec3, time: f32) -> Option<f32> {
    let camera = down_camera(point, 4.0);
    let frame = probe(scene, &camera, 3, 3, time);
    let depth = frame.depth[4];
    depth.is_finite().then_some(depth)
}

/// The height of the ground around a box: seen from above, the median of
/// what lies just outside the box on every side.
pub fn ground_around(scene: &Scene, min: Vec3, max: Vec3, time: f32) -> Option<f32> {
    let centre = (min + max) * 0.5;
    let reach = ((max.x - min.x).max(max.z - min.z) * 0.5 + 0.6).max(0.8);
    let eye = Vec3::new(centre.x, max.y + 25.0, centre.z);
    let fov = 2.0 * libm::atanf(reach * 1.15 / 25.0).to_degrees();
    let camera = down_camera(eye, fov);
    let frame = probe(scene, &camera, 24, 24, time);
    let mut heights = Vec::new();
    for y in 0..24 {
        for x in 0..24 {
            if let Some(hit) = probe_hit(&frame, &camera, x, y) {
                let outside =
                    hit.x < min.x - 0.15 || hit.x > max.x + 0.15 || hit.z < min.z - 0.15 || hit.z > max.z + 0.15;
                let near = (hit.x - centre.x).abs() <= reach && (hit.z - centre.z).abs() <= reach;
                // Only what is at or below the subject's feet can be the ground it stands on.
                if outside && near && hit.y < min.y + 0.5 {
                    heights.push(hit.y);
                }
            }
        }
    }
    if heights.len() < 8 {
        return None;
    }
    heights.sort_by(f32::total_cmp);
    Some(heights[heights.len() / 2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_anim::framing::mark_subject;

    fn floor_and_post() -> Scene {
        let mut floor = Geometry::new();
        let first = floor.add_points([
            Vec3::new(-20.0, 0.0, -20.0),
            Vec3::new(-20.0, 0.0, 20.0),
            Vec3::new(20.0, 0.0, 20.0),
            Vec3::new(20.0, 0.0, -20.0),
        ]);
        floor.add_polygon(&[first, first + 1, first + 2, first + 3]);
        // A post standing 0.3 m above the floor, as a subject one level down.
        let mut post = Geometry::new();
        let base = post.add_points([
            Vec3::new(-0.2, 0.3, -0.2),
            Vec3::new(-0.2, 0.3, 0.2),
            Vec3::new(0.2, 0.3, 0.2),
            Vec3::new(0.2, 0.3, -0.2),
            Vec3::new(0.0, 2.0, 0.0),
        ]);
        post.add_polygon(&[base, base + 1, base + 2, base + 3]);
        for i in 0..4 {
            post.add_polygon(&[base + i, base + (i + 1) % 4, base + 4]);
        }
        mark_subject(&mut post, "hero");
        let mut root = floor;
        root.instances.add_prototype(Arc::new(post));
        root.instances.push(0, Mat4::from_translation(Vec3::new(3.0, 0.0, 1.0)));
        Scene::new(Arc::new(root)).unwrap()
    }

    #[test]
    fn subjects_are_found_through_instances() {
        let scene = floor_and_post();
        let points = subject_points(&scene, "hero", 100);
        assert_eq!(points.len(), 5);
        assert_eq!(points[4], Vec3::new(3.0, 2.0, 1.0));
        assert!(subject_points(&scene, "nobody", 100).is_empty());
    }

    #[test]
    fn probes_measure_the_ground() {
        let scene = floor_and_post();
        let above = clearance_below(&scene, Vec3::new(-5.0, 1.7, 2.0), 0.0).unwrap();
        assert!((above - 1.7).abs() < 0.01, "clearance {above}");
        assert_eq!(clearance_below(&scene, Vec3::new(-5.0, -1.0, 2.0), 0.0), None);
        assert_eq!(clearance_below(&scene, Vec3::new(50.0, 2.0, 0.0), 0.0), None);
        let ground = ground_around(&scene, Vec3::new(2.8, 0.3, 0.8), Vec3::new(3.2, 2.0, 1.2), 0.0).unwrap();
        assert!(ground.abs() < 0.02, "ground {ground}");
    }
}
