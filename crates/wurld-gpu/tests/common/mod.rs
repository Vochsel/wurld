//! Shared by the GPU tests: a renderer if this machine has an adapter, and small scenes.
#![allow(dead_code)]

use std::sync::Arc;
use wurld_core::{Geometry, Mat4, Material, Scene, Vec3};
use wurld_gpu::{GpuError, GpuSettings, Renderer};

const LAVAPIPE: &str = "/usr/share/vulkan/icd.d/lvp_icd.json";

/// A headless renderer, or `None` (with a note) on a machine without a
/// graphics adapter. Set `WURLD_REQUIRE_GPU=1` to fail instead of skipping.
/// Mesa's software Vulkan is used when it is installed and nothing else is chosen.
pub fn renderer(width: u32, height: u32) -> Option<Renderer> {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if std::env::var_os("VK_ICD_FILENAMES").is_none() && std::path::Path::new(LAVAPIPE).exists() {
            // SAFETY: runs once, before any test thread creates a graphics instance or reads this variable.
            unsafe { std::env::set_var("VK_ICD_FILENAMES", LAVAPIPE) };
        }
    });
    let settings = GpuSettings {
        width,
        height,
        ..Default::default()
    };
    match pollster::block_on(Renderer::new_headless(settings)) {
        Ok(renderer) => Some(renderer),
        Err(GpuError::NoAdapter(reason)) if std::env::var_os("WURLD_REQUIRE_GPU").is_none() => {
            eprintln!("skipped: no graphics adapter ({reason})");
            None
        }
        Err(error) => panic!("{error}"),
    }
}

/// A path tracer on whatever adapter there is (software included), or `None` with a note.
pub fn tracer() -> Option<wurld_gpu::pt::PathTracer> {
    if std::env::var_os("VK_ICD_FILENAMES").is_none() && std::path::Path::new(LAVAPIPE).exists() {
        // SAFETY: set before the first graphics instance of this thread is made; tests that
        // run beside this one set the same value.
        unsafe { std::env::set_var("VK_ICD_FILENAMES", LAVAPIPE) };
    }
    let options = wurld_gpu::pt::PtOptions {
        allow_software: true,
        ..Default::default()
    };
    match pollster::block_on(wurld_gpu::pt::PathTracer::new(options)) {
        Ok(tracer) => Some(tracer),
        Err(GpuError::NoAdapter(reason)) if std::env::var_os("WURLD_REQUIRE_GPU").is_none() => {
            eprintln!("skipped: no graphics adapter ({reason})");
            None
        }
        Err(error) => panic!("{error}"),
    }
}

/// An axis-aligned box standing on the ground plane.
pub fn cube(size: Vec3, material: &Material) -> Geometry {
    let h = size * Vec3::new(0.5, 1.0, 0.5);
    let mut geo = Geometry::new();
    geo.add_points([
        Vec3::new(-h.x, 0.0, -h.z),
        Vec3::new(h.x, 0.0, -h.z),
        Vec3::new(h.x, 0.0, h.z),
        Vec3::new(-h.x, 0.0, h.z),
        Vec3::new(-h.x, h.y, -h.z),
        Vec3::new(h.x, h.y, -h.z),
        Vec3::new(h.x, h.y, h.z),
        Vec3::new(-h.x, h.y, h.z),
    ]);
    for face in [
        [0, 1, 2, 3],
        [7, 6, 5, 4],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ] {
        geo.add_polygon(&face);
    }
    // Flat shading: a normal per vertex.
    let mut normals = Vec::new();
    for prim in 0..geo.num_prims() {
        let n = geo.prim_area_normal(prim).normalize();
        normals.extend(std::iter::repeat_n(n, 4));
    }
    geo.attribs_mut(wurld_core::AttribClass::Vertex)
        .set(wurld_core::names::N, normals)
        .unwrap();
    assign(&mut geo, material);
    geo
}

/// A square of ground centred on the origin, facing up.
pub fn ground(size: f32, material: &Material) -> Geometry {
    let h = size * 0.5;
    let mut geo = Geometry::new();
    geo.add_points([
        Vec3::new(-h, 0.0, -h),
        Vec3::new(-h, 0.0, h),
        Vec3::new(h, 0.0, h),
        Vec3::new(h, 0.0, -h),
    ]);
    geo.add_polygon(&[0, 1, 2, 3]);
    assign(&mut geo, material);
    geo
}

pub fn assign(geo: &mut Geometry, material: &Material) {
    geo.prims_mut()
        .set_constant_str(wurld_core::names::MATERIAL, &material.name);
    geo.materials.insert(material.name.clone(), Arc::new(material.clone()));
}

/// A scene of geometries, each placed by a list of transforms.
pub fn scene(parts: &[(Arc<Geometry>, Vec<Mat4>)]) -> Scene {
    let mut root = Geometry::new();
    for (geometry, transforms) in parts {
        let prototype = root.instances.add_prototype(geometry.clone());
        root.instances.extend(transforms.iter().map(|m| (prototype, *m)));
    }
    Scene::new(Arc::new(root)).unwrap()
}

/// Writes a frame as a binary PPM, for looking at when a test fails.
pub fn save_ppm(path: &str, width: u32, height: u32, rgba: &[u8]) {
    let mut out = format!("P6\n{width} {height}\n255\n").into_bytes();
    for pixel in rgba.as_chunks::<4>().0 {
        out.extend_from_slice(&pixel[..3]);
    }
    std::fs::write(path, out).unwrap();
}
