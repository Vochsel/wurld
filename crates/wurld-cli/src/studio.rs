//! The neutral studio that assets are shown in: a matte floor, a clear sky,
//! a soft sun from over the camera's shoulder, and a camera that frames the asset.

use std::sync::Arc;
use wurld_core::math::atan2;
use wurld_core::{Camera, Environment, Geometry, Material, Scene, Sky, Sun, Vec3, names};

/// A camera that frames `bounds` from the front right, a little above.
pub fn framing_camera(min: Vec3, max: Vec3) -> Camera {
    let centre = (min + max) * 0.5;
    let radius = ((max - min).length() * 0.5).max(0.01);
    let fov = 32.0f32;
    let distance = radius / wurld_core::math::sin((fov * 0.5).to_radians()) * 1.08;
    let direction = Vec3::new(0.58, 0.36, 0.73).normalize();
    Camera {
        name: "preview".to_owned(),
        position: centre + direction * distance,
        target: centre,
        fov,
        near: distance * 0.01,
        far: distance * 100.0,
        ..Default::default()
    }
}

/// A scene showing `geometry` in the studio. `preview` is the asset's own
/// preview camera, if it has one; otherwise the camera frames the bounds.
pub fn studio(geometry: Arc<Geometry>, preview: Option<&Camera>) -> Result<Scene, String> {
    let bounds = geometry.bounds();
    let (min, max) = if bounds.is_empty() {
        (Vec3::splat(-0.5), Vec3::splat(0.5))
    } else {
        (bounds.min, bounds.max)
    };
    let size = (max - min).length().max(0.01);
    let mut camera = preview.cloned().unwrap_or_else(|| framing_camera(min, max));
    camera.name = "preview".to_owned();

    // The floor reaches far enough to meet the horizon haze.
    let reach = (size * 400.0).max(200.0);
    let mut floor = Geometry::new();
    floor.add_points([
        Vec3::new(-reach, 0.0, -reach),
        Vec3::new(-reach, 0.0, reach),
        Vec3::new(reach, 0.0, reach),
        Vec3::new(reach, 0.0, -reach),
    ]);
    floor.add_polygon(&[0, 1, 2, 3]);
    floor.prims_mut().set_constant_str(names::MATERIAL, "studio/floor");
    floor.materials.insert(
        "studio/floor".to_owned(),
        Arc::new(Material {
            base_color: Vec3::splat(0.3),
            roughness: 0.85,
            ..Material::named("studio/floor")
        }),
    );
    let mut root = Geometry::new();
    let asset = root.instances.add_prototype(geometry);
    root.instances.push(asset, wurld_core::Mat4::IDENTITY);
    let floor = root.instances.add_prototype(Arc::new(floor));
    root.instances.push(floor, wurld_core::Mat4::IDENTITY);

    let mut scene = Scene::new(Arc::new(root)).map_err(|e| e.to_string())?;
    // The sun sits behind the camera and 50 degrees to its left.
    let back = camera.position - camera.target;
    let bearing = atan2(back.x, -back.z).to_degrees();
    scene.environment = Environment {
        sun: Sun {
            azimuth: bearing - 50.0,
            elevation: 42.0,
            color: Vec3::new(1.0, 0.97, 0.92),
            intensity: 1.0,
            // Much larger than the real sun, for soft-edged shadows.
            size: 6.0,
        },
        sky: Sky::Physical {
            turbidity: 2.6,
            ground: Vec3::splat(0.3),
        },
        sky_intensity: 1.0,
        ..Default::default()
    };
    scene.cameras = vec![camera];
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_frames_the_asset() {
        let mut geo = Geometry::new();
        geo.add_points([
            Vec3::new(-1.0, 0.0, -1.0),
            Vec3::new(1.0, 2.0, 1.0),
            Vec3::new(1.0, 0.0, -1.0),
        ]);
        geo.add_polygon(&[0, 1, 2]);
        let scene = studio(Arc::new(geo), None).unwrap();
        let camera = &scene.cameras[0];
        assert_eq!(camera.name, "preview");
        assert_eq!(camera.target, Vec3::new(0.0, 1.0, 0.0));
        let distance = camera.position.distance(camera.target);
        assert!(distance > 3.0 && distance < 12.0, "{distance}");
        assert!(scene.materials.contains_key("studio/floor"));
        assert!(
            scene.environment.sun.direction().dot(camera.position - camera.target) > 0.0,
            "lit from the front"
        );
        let own = Camera {
            position: Vec3::new(9.0, 9.0, 9.0),
            ..Default::default()
        };
        let scene = studio(scene.root.clone(), Some(&own)).unwrap();
        assert_eq!(scene.cameras[0].position, Vec3::new(9.0, 9.0, 9.0));
    }
}
