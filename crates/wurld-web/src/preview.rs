//! Turning any cooked value into something a viewport can show.

use std::sync::Arc;
use wurld_core::math::{cos, sin};
use wurld_core::{Aabb, AttribClass, Camera, Environment, Geometry, HeightField, Material, Scene, Vec2, Vec3, names};
use wurld_graph::Value;

/// A scene for a cooked value: scenes as they are, geometry under a default
/// sky, a height field as a mesh, a material on a ball. `None` for values with
/// nothing to draw (numbers, strings, clips).
pub fn scene_of(value: &Value) -> Result<Option<Arc<Scene>>, String> {
    let lit = |geometry: Geometry| -> Result<Option<Arc<Scene>>, String> {
        let mut scene = Scene::new(Arc::new(geometry)).map_err(|e| e.to_string())?;
        scene.environment = Environment {
            sky_intensity: 1.0,
            ..Default::default()
        };
        Ok(Some(Arc::new(scene)))
    };
    match value {
        Value::Scene(scene) => Ok(Some(scene.clone())),
        Value::Geometry(geometry) => {
            let mut scene = Scene::new(geometry.clone()).map_err(|e| e.to_string())?;
            scene.environment.sky_intensity = 1.0;
            Ok(Some(Arc::new(scene)))
        }
        Value::HeightField(field) => lit(terrain_mesh(field, 192)),
        Value::Material(material) => lit(material_ball(material)),
        _ => Ok(None),
    }
}

/// The extent and size of a scene with its instancing resolved.
#[derive(Clone, Copy, Debug)]
pub struct SceneExtent {
    /// Bounds of everything, instances and water included.
    pub bounds: Aabb,
    /// Distinct meshes.
    pub meshes: usize,
    /// Placements of those meshes.
    pub instances: usize,
    /// Polygons after instancing.
    pub polygons: u64,
}

pub fn scene_extent(scene: &Scene) -> SceneExtent {
    // Counted and bounded level by level, never flattened: a forest holds
    // more placements than fit in a browser's memory.
    let census = scene.root.census();
    let mut bounds = scene.root.bounds();
    let polygons = census.prims();
    for water in &scene.water {
        let b = Aabb::from_points(water.surface.positions());
        if !b.is_empty() {
            bounds = bounds.union(&b);
        }
    }
    SceneExtent {
        bounds,
        meshes: census.meshes.len(),
        instances: census.placements() as usize,
        polygons,
    }
}

/// A camera that frames bounds from the south-east, slightly above.
pub fn framing_camera(bounds: &Aabb) -> Camera {
    if bounds.is_empty() {
        return Camera::default();
    }
    let centre = bounds.centre();
    let radius = (bounds.size().length() * 0.5).max(0.05);
    let fov: f32 = 40.0;
    let distance = radius / sin(fov.to_radians() * 0.5) * 1.05;
    let direction = Vec3::new(0.55, 0.42, 0.72).normalize();
    Camera {
        name: "framed".into(),
        position: centre + direction * distance,
        target: centre,
        fov,
        near: (distance * 0.002).clamp(0.005, 1.0),
        ..Default::default()
    }
}

/// The `height` layer as a grid of quads, at most `limit` cells a side.
fn terrain_mesh(field: &HeightField, limit: u32) -> Geometry {
    let grid = field.grid();
    let height = field.height();
    let step = (grid.nx.max(grid.nz).div_ceil(limit)).max(1);
    let (nx, nz) = ((grid.nx - 1) / step + 1, (grid.nz - 1) / step + 1);
    let mut geo = Geometry::new();
    let mut positions = Vec::with_capacity((nx * nz) as usize);
    let mut normals = Vec::with_capacity((nx * nz) as usize);
    for j in 0..nz {
        for i in 0..nx {
            let c: Vec2 = grid.centre((i * step).min(grid.nx - 1), (j * step).min(grid.nz - 1));
            positions.push(Vec3::new(c.x, height.linear(c.x, c.y), c.y));
            normals.push(height.normal(c.x, c.y));
        }
    }
    geo.add_points(positions);
    for j in 0..nz.saturating_sub(1) {
        for i in 0..nx.saturating_sub(1) {
            let a = j * nx + i;
            // Rows run north to south, so this order faces up.
            geo.add_polygon(&[a, a + nx, a + nx + 1, a + 1]);
        }
    }
    let _ = geo.points_mut().set(names::N, normals);
    let material = Material {
        base_color: Vec3::new(0.42, 0.45, 0.36),
        roughness: 0.9,
        ..Material::named("preview/terrain")
    };
    assign(&mut geo, material);
    geo
}

/// A ball on a small floor, wearing the material.
fn material_ball(material: &Arc<Material>) -> Geometry {
    const RINGS: u32 = 32;
    const SEGMENTS: u32 = 64;
    let radius = 0.5;
    let mut ball = Geometry::new();
    let mut positions = Vec::new();
    for ring in 0..=RINGS {
        let polar = std::f32::consts::PI * ring as f32 / RINGS as f32;
        for segment in 0..SEGMENTS {
            let turn = std::f32::consts::TAU * segment as f32 / SEGMENTS as f32;
            positions.push(Vec3::new(
                sin(polar) * cos(turn) * radius,
                cos(polar) * radius + radius,
                sin(polar) * sin(turn) * radius,
            ));
        }
    }
    let normals: Vec<Vec3> = positions
        .iter()
        .map(|p| (*p - Vec3::Y * radius).normalize_or(Vec3::Y))
        .collect();
    ball.add_points(positions);
    for ring in 0..RINGS {
        for segment in 0..SEGMENTS {
            let next = (segment + 1) % SEGMENTS;
            let (a, b) = (ring * SEGMENTS + segment, ring * SEGMENTS + next);
            ball.add_polygon(&[a, b, b + SEGMENTS, a + SEGMENTS]);
        }
    }
    let _ = ball.points_mut().set(names::N, normals);
    let mut worn = (**material).clone();
    if worn.name.is_empty() {
        worn.name = "preview/material".into();
    }
    assign(&mut ball, worn);

    let mut floor = Geometry::new();
    let h = 2.0;
    floor.add_points([
        Vec3::new(-h, 0.0, -h),
        Vec3::new(-h, 0.0, h),
        Vec3::new(h, 0.0, h),
        Vec3::new(h, 0.0, -h),
    ]);
    floor.add_polygon(&[0, 1, 2, 3]);
    assign(
        &mut floor,
        Material {
            base_color: Vec3::splat(0.35),
            roughness: 0.8,
            ..Material::named("preview/floor")
        },
    );
    let _ = ball.merge(&floor);
    ball
}

fn assign(geo: &mut Geometry, material: Material) {
    let prims = geo.num_prims();
    geo.attribs_mut(AttribClass::Prim)
        .set_constant_str(names::MATERIAL, &material.name);
    debug_assert_eq!(geo.num_prims(), prims);
    geo.materials.insert(material.name.clone(), Arc::new(material));
}
