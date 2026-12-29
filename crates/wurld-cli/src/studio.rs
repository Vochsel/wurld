//! The neutral studio that assets are shown in: a pale seamless backdrop that
//! sweeps up behind the asset, a large soft key from over the camera's
//! shoulder, an even fill, and a camera that frames the asset.

use std::sync::Arc;
use wurld_core::math::atan2;
use wurld_core::{Camera, Environment, Geometry, Material, Scene, Sky, Sun, Vec3, names};

/// The name of the backdrop's material. A scene that has it is a studio scene.
pub const BACKDROP: &str = "studio/backdrop";

/// Whether `scene` is an asset in the studio. The studio is lit to the light
/// scale, so its pictures are exposed as lit and not metered: a black piano
/// stays black and a white vase white.
pub fn is_studio(scene: &Scene) -> bool {
    scene.materials.contains_key(BACKDROP)
}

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

    // The backdrop is a photographer's sweep: floor under the asset that curves
    // up into a wall behind it, as the camera sees it, so no horizon shows.
    let back = camera.position - camera.target;
    let toward = Vec3::new(back.x, 0.0, back.z).try_normalize().unwrap_or(Vec3::Z);
    let side = Vec3::new(toward.z, 0.0, -toward.x);
    let centre = Vec3::new((min.x + max.x) * 0.5, 0.0, (min.z + max.z) * 0.5);
    let standoff = Vec3::new(back.x, 0.0, back.z).length();
    let (flat, radius) = (size * 1.2, size * 2.4);
    // The sweep's profile: distance away from the camera, and height.
    let mut profile = vec![(-(standoff * 1.5 + size * 6.0), 0.0), (-size, 0.0)];
    let steps = 64;
    for i in 0..=steps {
        let angle = std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
        profile.push((
            flat + radius * wurld_core::math::sin(angle),
            radius * (1.0 - wurld_core::math::cos(angle)),
        ));
    }
    profile.push((flat + radius, radius + size * 14.0));
    let half_width = (standoff + size) * 4.0;
    // Squarish quads: long slivers let grazing rays slip between them.
    let columns = 48u32;
    let mut sweep = Geometry::new();
    for &(away, up) in &profile {
        let at = centre - toward * away + Vec3::Y * up;
        sweep.add_points((0..=columns).map(|c| at + side * half_width * (c as f32 / columns as f32 * 2.0 - 1.0)));
    }
    let row = columns + 1;
    for i in 0..profile.len() as u32 - 1 {
        for c in 0..columns {
            let a = i * row + c;
            sweep.add_polygon(&[a, a + 1, a + row + 1, a + row]);
        }
    }
    sweep.compute_normals();
    sweep.prims_mut().set_constant_str(names::MATERIAL, BACKDROP);
    sweep.materials.insert(
        BACKDROP.to_owned(),
        Arc::new(Material {
            base_color: Vec3::new(0.47, 0.465, 0.455),
            roughness: 0.9,
            double_sided: true,
            ..Material::named(BACKDROP)
        }),
    );
    let mut root = Geometry::new();
    let asset = root.instances.add_prototype(geometry);
    root.instances.push(asset, wurld_core::Mat4::IDENTITY);
    let sweep = root.instances.add_prototype(Arc::new(sweep));
    root.instances.push(sweep, wurld_core::Mat4::IDENTITY);

    let mut scene = Scene::new(Arc::new(root)).map_err(|e| e.to_string())?;
    // The key is a large soft light behind the camera and 50 degrees to its left;
    // the fill is an even white tent, a third as bright as the key.
    let bearing = atan2(back.x, -back.z).to_degrees();
    scene.environment = Environment {
        sun: Sun {
            azimuth: bearing - 50.0,
            elevation: 44.0,
            color: Vec3::new(1.0, 0.975, 0.94),
            intensity: 1.0,
            // Much larger than the real sun, for soft-edged shadows.
            size: 9.0,
        },
        sky: Sky::Gradient {
            zenith: Vec3::new(0.36, 0.38, 0.41),
            horizon: Vec3::new(0.3, 0.31, 0.32),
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
        assert!(is_studio(&scene));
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
