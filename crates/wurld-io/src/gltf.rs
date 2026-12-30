//! Binary glTF 2.0 (`.glb`) out and in.
//!
//! Export keeps what makes a WURLD scene small: every distinct geometry is
//! written once, and its placements are either one node each or, with
//! [`GlbOptions::instancing`], one node carrying `EXT_mesh_gpu_instancing`.
//! glTF nodes form a tree, so nested instancing is multiplied out: a tree of
//! 300 instanced leaves placed 1000 times would become one leaf mesh with 300 000
//! placements; a prototype small enough is baked into one mesh instead (see
//! [`GlbOptions::merge_below`]).
//!
//! Not written: curves and bare points, volumes, water, procedural patterns
//! (the material's plain base colour is used), the tint (`Cd`) of instances
//! that are not baked, skins and animation.

use crate::IoError;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use wurld_core::attr::StrColumn;
use wurld_core::{Camera, Geometry, LightKind, Mat4, Material, PrimKind, Quat, Scene, Vec2, Vec3, names};

const FORMAT: &str = "glb";

fn error(message: impl Into<String>) -> IoError {
    IoError::Format {
        format: FORMAT,
        message: message.into(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlbOptions {
    /// Write a mesh placed at least this many times as one node with
    /// `EXT_mesh_gpu_instancing` (which the reader must then support).
    /// `None` writes a node for every placement.
    pub instancing: Option<usize>,
    /// A prototype that itself holds instances (a tree with instanced leaves) is baked into one
    /// mesh when it is placed several times and has no more triangles than this, so its
    /// placements are not multiplied by its parts. 0 never bakes.
    pub merge_below: usize,
    pub cameras: bool,
    /// The sun and local lights, as `KHR_lights_punctual`.
    pub lights: bool,
}

impl Default for GlbOptions {
    fn default() -> Self {
        Self {
            instancing: Some(8),
            merge_below: 200_000,
            cameras: true,
            lights: true,
        }
    }
}

/// The binary buffer being built, with its views and accessors.
#[derive(Default)]
struct Writer {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Writer {
    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let mut view = json!({ "buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len() });
        if let Some(target) = target {
            view["target"] = json!(target);
        }
        self.bin.extend_from_slice(bytes);
        self.views.push(view);
        self.views.len() - 1
    }

    /// An accessor of float vectors with `width` components each.
    fn floats(&mut self, data: &[f32], width: usize, kind: &str, target: Option<u32>, bounds: bool) -> usize {
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes, target);
        let mut accessor =
            json!({ "bufferView": view, "componentType": 5126, "count": data.len() / width, "type": kind });
        if bounds && !data.is_empty() {
            let mut min = vec![f32::MAX; width];
            let mut max = vec![f32::MIN; width];
            for item in data.chunks(width) {
                for (i, v) in item.iter().enumerate() {
                    min[i] = min[i].min(*v);
                    max[i] = max[i].max(*v);
                }
            }
            accessor["min"] = json!(min);
            accessor["max"] = json!(max);
        }
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn indices(&mut self, data: &[u32]) -> usize {
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes, Some(34963));
        self.accessors
            .push(json!({ "bufferView": view, "componentType": 5125, "count": data.len(), "type": "SCALAR" }));
        self.accessors.len() - 1
    }
}

fn vec3s(values: &[Vec3]) -> Vec<f32> {
    values.iter().flat_map(|v| v.to_array()).collect()
}

fn material_json(material: &Material) -> Value {
    let c = material.base_color;
    let mut out = json!({
        "name": material.name,
        "pbrMetallicRoughness": {
            "baseColorFactor": [c.x, c.y, c.z, material.alpha.clamp(0.0, 1.0)],
            "metallicFactor": material.metallic.clamp(0.0, 1.0),
            "roughnessFactor": material.roughness.clamp(0.0, 1.0),
        },
        "doubleSided": material.double_sided,
    });
    let mut extensions = Map::new();
    let peak = material.emission.max_element();
    if peak > 0.0 {
        // glTF caps the factor at 1; the strength carries the rest.
        let strength = peak.max(1.0);
        out["emissiveFactor"] = json!((material.emission / strength).to_array());
        if strength > 1.0 {
            extensions.insert(
                "KHR_materials_emissive_strength".into(),
                json!({ "emissiveStrength": strength }),
            );
        }
    }
    if material.alpha < 1.0 {
        out["alphaMode"] = json!("MASK");
        out["alphaCutoff"] = json!(0.5);
    }
    if material.transmission > 0.0 {
        extensions.insert(
            "KHR_materials_transmission".into(),
            json!({ "transmissionFactor": material.transmission.clamp(0.0, 1.0) }),
        );
    }
    if (material.ior - 1.5).abs() > 1e-4 {
        extensions.insert("KHR_materials_ior".into(), json!({ "ior": material.ior }));
    }
    if material.subsurface > 0.0 {
        let s = material.subsurface_color;
        extensions.insert(
            "KHR_materials_diffuse_transmission".into(),
            json!({ "diffuseTransmissionFactor": material.subsurface.clamp(0.0, 1.0), "diffuseTransmissionColorFactor": [s.x, s.y, s.z] }),
        );
    }
    if !extensions.is_empty() {
        out["extensions"] = Value::Object(extensions);
    }
    out
}

/// Rotation that turns a glTF camera or light (looking down -Z, Y up) to look along `forward`.
fn look_rotation(forward: Vec3, up: Vec3) -> Quat {
    let f = forward.normalize_or(Vec3::NEG_Z);
    let mut r = f.cross(up).normalize_or(Vec3::ZERO);
    if r == Vec3::ZERO {
        r = f.cross(Vec3::Z).normalize_or(Vec3::X);
    }
    let u = r.cross(f);
    Quat::from_mat4(&Mat4::from_cols(
        r.extend(0.0),
        u.extend(0.0),
        (-f).extend(0.0),
        wurld_core::Vec4::W,
    ))
    .normalize()
}

/// The distinct shapes under `root` and where each is placed.
#[allow(clippy::type_complexity)]
fn gather(root: &Arc<Geometry>, options: &GlbOptions) -> Result<(Vec<Arc<Geometry>>, Vec<Vec<Mat4>>), IoError> {
    #[derive(Clone, Copy)]
    struct Size {
        triangles: usize,
        placements: u64,
    }
    struct Walk {
        merge_below: usize,
        sizes: HashMap<*const Geometry, Size>,
        index: HashMap<*const Geometry, usize>,
        shapes: Vec<Arc<Geometry>>,
        placed: Vec<Vec<Mat4>>,
    }
    impl Walk {
        /// Count each prototype once. Assume every eligible group is baked
        /// to get a lower bound on the transforms the GLB needs to hold.
        fn size(&mut self, geo: &Arc<Geometry>) -> Size {
            if let Some(&n) = self.sizes.get(&Arc::as_ptr(geo)) {
                return n;
            }
            let mut total: usize = (0..geo.num_prims())
                .filter(|&p| geo.prim_kind(p) == PrimKind::Polygon)
                .map(|p| geo.prim_points(p).len().saturating_sub(2))
                .sum();
            let mut placements = u64::from(total > 0);
            let instances = &geo.instances;
            let mut counts = vec![0usize; instances.prototypes().len()];
            for &id in instances.prototype_ids() {
                counts[id as usize] += 1;
            }
            for (prototype, count) in instances.prototypes().iter().zip(counts) {
                if count == 0 {
                    continue;
                }
                let child = self.size(prototype);
                total = total.saturating_add(child.triangles.saturating_mul(count));
                placements = placements.saturating_add(child.placements.saturating_mul(count as u64));
            }
            let size = Size {
                triangles: total,
                placements: if total <= self.merge_below {
                    placements.min(1)
                } else {
                    placements
                },
            };
            self.sizes.insert(Arc::as_ptr(geo), size);
            size
        }

        fn place(
            &mut self,
            key: *const Geometry,
            shape: impl FnOnce() -> Result<Arc<Geometry>, IoError>,
            at: Mat4,
        ) -> Result<(), IoError> {
            let index = match self.index.get(&key) {
                Some(&i) => i,
                None => {
                    self.shapes.push(shape()?);
                    self.placed.push(Vec::new());
                    self.index.insert(key, self.shapes.len() - 1);
                    self.shapes.len() - 1
                }
            };
            self.placed[index].push(at);
            Ok(())
        }

        /// `copies` is how many times this geometry is placed, counting its parents' placements.
        fn visit(&mut self, geo: &Arc<Geometry>, at: Mat4, copies: usize) -> Result<(), IoError> {
            let nested = !geo.instances.is_empty();
            // Baking pays when the parts would otherwise be placed again for every copy.
            if nested && copies >= 4 && self.size(geo).triangles <= self.merge_below {
                return self.place(Arc::as_ptr(geo), || Ok(Arc::new(geo.realize()?)), at);
            }
            if geo.num_prims() > 0 {
                self.place(Arc::as_ptr(geo), || Ok(geo.clone()), at)?;
            }
            let instances = &geo.instances;
            let mut counts = vec![0usize; instances.prototypes().len()];
            for &id in instances.prototype_ids() {
                counts[id as usize] += 1;
            }
            for (i, transform) in instances.transforms().iter().enumerate() {
                let id = instances.prototype_ids()[i] as usize;
                let prototype = instances.prototypes()[id].clone();
                self.visit(&prototype, at * *transform, copies.saturating_mul(counts[id]))?;
            }
            Ok(())
        }
    }
    let mut walk = Walk {
        merge_below: options.merge_below,
        sizes: HashMap::new(),
        index: HashMap::new(),
        shapes: Vec::new(),
        placed: Vec::new(),
    };
    // GLB has a 32-bit length. The smallest JSON placement is {"mesh":0}
    // and a separator. Each instanced translation, rotation and scale takes
    // 40 bytes. At most threshold-1 placements per shape can use plain JSON.
    let count = walk.size(root).placements;
    let plain = options.instancing.map_or(count, |least| {
        count.min((walk.sizes.len() as u64).saturating_mul(least.max(2) as u64 - 1))
    });
    if plain
        .saturating_mul(11)
        .saturating_add((count - plain).saturating_mul(40))
        > u32::MAX as u64
    {
        return Err(error(
            "The placement data alone exceeds the 32-bit GLB length. Export a smaller layer.",
        ));
    }
    walk.visit(root, Mat4::IDENTITY, 1)?;
    Ok((walk.shapes, walk.placed))
}

/// A scene as binary glTF with the default options.
pub fn export_glb(scene: &Scene) -> Result<Vec<u8>, IoError> {
    export_glb_with(scene, &GlbOptions::default())
}

pub fn export_glb_with(scene: &Scene, options: &GlbOptions) -> Result<Vec<u8>, IoError> {
    let mut writer = Writer::default();
    let mut materials: Vec<Value> = Vec::new();
    let mut material_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut used: BTreeMap<&str, ()> = BTreeMap::new();
    let mut required: BTreeMap<&str, ()> = BTreeMap::new();
    let mut material_for = |name: &str, used: &mut BTreeMap<&str, ()>| -> usize {
        if let Some(&i) = material_index.get(name) {
            return i;
        }
        let material = scene
            .materials
            .get(name)
            .map(|m| (**m).clone())
            .unwrap_or_else(|| Material::named(name));
        let value = material_json(&material);
        if let Some(extensions) = value.get("extensions").and_then(Value::as_object) {
            for key in extensions.keys() {
                for known in [
                    "KHR_materials_emissive_strength",
                    "KHR_materials_transmission",
                    "KHR_materials_ior",
                    "KHR_materials_diffuse_transmission",
                ] {
                    if key == known {
                        used.insert(known, ());
                    }
                }
            }
        }
        materials.push(value);
        material_index.insert(name.to_owned(), materials.len() - 1);
        materials.len() - 1
    };

    let (shapes, placed) = gather(&scene.root, options)?;
    // One glTF mesh per distinct shape that has polygons.
    let mut meshes: Vec<Value> = Vec::new();
    let mut placements: Vec<Vec<Mat4>> = Vec::new();
    for (index, (geometry, transforms)) in shapes.iter().zip(placed).enumerate() {
        let tris = geometry.tri_mesh();
        if tris.indices.is_empty() {
            continue;
        }
        let mut attributes = Map::new();
        attributes.insert(
            "POSITION".into(),
            json!(writer.floats(&vec3s(&tris.positions), 3, "VEC3", Some(34962), true)),
        );
        attributes.insert(
            "NORMAL".into(),
            json!(writer.floats(&vec3s(&tris.normals), 3, "VEC3", Some(34962), false)),
        );
        if let Some(uvs) = &tris.uvs {
            // glTF puts the origin of texture space at the top left.
            let data: Vec<f32> = uvs.iter().flat_map(|uv| [uv.x, 1.0 - uv.y]).collect();
            attributes.insert(
                "TEXCOORD_0".into(),
                json!(writer.floats(&data, 2, "VEC2", Some(34962), false)),
            );
        }
        if let Some(colors) = &tris.colors {
            attributes.insert(
                "COLOR_0".into(),
                json!(writer.floats(&vec3s(colors), 3, "VEC3", Some(34962), false)),
            );
        }
        let mut primitives = Vec::new();
        for (slot, name) in tris.materials.iter().enumerate() {
            let indices: Vec<u32> = tris
                .indices
                .iter()
                .zip(&tris.tri_material)
                .filter(|(_, m)| **m as usize == slot)
                .flat_map(|(t, _)| *t)
                .collect();
            if indices.is_empty() {
                continue;
            }
            primitives.push(json!({
                "attributes": Value::Object(attributes.clone()),
                "indices": writer.indices(&indices),
                "material": material_for(name, &mut used),
                "mode": 4,
            }));
        }
        meshes.push(json!({ "name": format!("mesh{index}"), "primitives": primitives }));
        placements.push(transforms);
    }

    let mut nodes: Vec<Value> = Vec::new();
    for (mesh, transforms) in placements.iter().enumerate() {
        if options.instancing.is_some_and(|least| transforms.len() >= least.max(2)) {
            let (mut translations, mut rotations, mut scales) = (Vec::new(), Vec::new(), Vec::new());
            for m in transforms {
                let (s, r, t) = m.to_scale_rotation_translation();
                translations.extend(t.to_array());
                rotations.extend(r.normalize().to_array());
                scales.extend(s.to_array());
            }
            let attributes = json!({
                "TRANSLATION": writer.floats(&translations, 3, "VEC3", None, false),
                "ROTATION": writer.floats(&rotations, 4, "VEC4", None, false),
                "SCALE": writer.floats(&scales, 3, "VEC3", None, false),
            });
            nodes.push(
                json!({ "mesh": mesh, "extensions": { "EXT_mesh_gpu_instancing": { "attributes": attributes } } }),
            );
            used.insert("EXT_mesh_gpu_instancing", ());
            required.insert("EXT_mesh_gpu_instancing", ());
        } else {
            for m in transforms {
                let mut node = json!({ "mesh": mesh });
                if *m != Mat4::IDENTITY {
                    node["matrix"] = json!(m.to_cols_array());
                }
                nodes.push(node);
            }
        }
    }

    let mut cameras = Vec::new();
    if options.cameras {
        for camera in &scene.cameras {
            cameras.push(json!({
                "name": camera.name,
                "type": "perspective",
                "perspective": { "yfov": camera.fov.to_radians(), "znear": camera.near.max(1e-4), "zfar": camera.far.max(camera.near * 2.0) },
            }));
            nodes.push(json!({
                "name": camera.name,
                "camera": cameras.len() - 1,
                "translation": camera.position.to_array(),
                "rotation": look_rotation(camera.target - camera.position, camera.up).to_array(),
            }));
        }
    }

    let mut lights = Vec::new();
    if options.lights {
        let sun = &scene.environment.sun;
        if sun.intensity > 0.0 {
            // Lux for a clear noon, scaled by the scene's sun.
            lights.push(json!({ "name": "sun", "type": "directional", "color": sun.color.to_array(), "intensity": 100_000.0 * sun.intensity }));
            nodes.push(json!({
                "name": "sun",
                "rotation": look_rotation(-sun.direction(), Vec3::Y).to_array(),
                "extensions": { "KHR_lights_punctual": { "light": lights.len() - 1 } },
            }));
        }
        for light in &scene.lights {
            let (value, position, towards) = match light.kind {
                LightKind::Point { position, .. } => (json!({ "type": "point" }), position, Vec3::NEG_Y),
                LightKind::Spot {
                    position,
                    direction,
                    cone,
                    blend,
                } => {
                    let outer = (cone * 0.5).to_radians().clamp(0.01, std::f32::consts::FRAC_PI_2);
                    let inner = (outer * (1.0 - blend.clamp(0.0, 1.0))).min(outer - 1e-3).max(0.0);
                    (
                        json!({ "type": "spot", "spot": { "innerConeAngle": inner, "outerConeAngle": outer } }),
                        position,
                        direction,
                    )
                }
                // glTF has no area lights.
                LightKind::Area { .. } => continue,
            };
            let mut value = value;
            value["name"] = json!(light.name);
            value["color"] = json!(light.color.to_array());
            // Candela, on the same scale as the sun above.
            value["intensity"] = json!(light.intensity * 100_000.0 / std::f32::consts::PI);
            lights.push(value);
            nodes.push(json!({
                "name": light.name,
                "translation": position.to_array(),
                "rotation": look_rotation(towards, Vec3::Y).to_array(),
                "extensions": { "KHR_lights_punctual": { "light": lights.len() - 1 } },
            }));
        }
        if !lights.is_empty() {
            used.insert("KHR_lights_punctual", ());
        }
    }

    let mut root = json!({
        "asset": { "version": "2.0", "generator": "WURLD" },
        "scene": 0,
        "scenes": [{ "nodes": (0..nodes.len()).collect::<Vec<_>>() }],
    });
    let mut put = |key: &str, values: Vec<Value>| {
        if !values.is_empty() {
            root[key] = Value::Array(values);
        }
    };
    put("nodes", nodes);
    put("meshes", meshes);
    put("materials", materials);
    put("cameras", cameras);
    put("accessors", std::mem::take(&mut writer.accessors));
    put("bufferViews", std::mem::take(&mut writer.views));
    if !lights.is_empty() {
        root["extensions"] = json!({ "KHR_lights_punctual": { "lights": lights } });
    }
    if !used.is_empty() {
        root["extensionsUsed"] = json!(used.keys().collect::<Vec<_>>());
    }
    if !required.is_empty() {
        root["extensionsRequired"] = json!(required.keys().collect::<Vec<_>>());
    }
    while !writer.bin.len().is_multiple_of(4) {
        writer.bin.push(0);
    }
    if !writer.bin.is_empty() {
        root["buffers"] = json!([{ "byteLength": writer.bin.len() }]);
    }

    let mut text = serde_json::to_vec(&root).map_err(|e| error(e.to_string()))?;
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    let total = 12 + 8 + text.len() + if writer.bin.is_empty() { 0 } else { 8 + writer.bin.len() };
    let total = u32::try_from(total).map_err(|_| error("the scene is larger than the 4 GB a .glb file can hold"))?;
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    if !writer.bin.is_empty() {
        out.extend_from_slice(&(writer.bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&writer.bin);
    }
    Ok(out)
}

/// A parsed file: the JSON and the binary chunk.
struct Reader<'a> {
    json: Value,
    bin: &'a [u8],
}

impl Reader<'_> {
    fn list(&self, key: &str) -> &[Value] {
        self.json.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
    }

    /// The numbers of an accessor, as rows of its component count.
    fn accessor(&self, index: usize) -> Result<(Vec<f64>, usize), IoError> {
        let accessor = self
            .list("accessors")
            .get(index)
            .ok_or_else(|| error(format!("no accessor {index}")))?;
        if accessor.get("sparse").is_some() {
            return Err(error("sparse accessors are not supported"));
        }
        let count = accessor["count"]
            .as_u64()
            .ok_or_else(|| error("accessor without a count"))? as usize;
        let width = match accessor["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            Some("MAT4") => 16,
            other => return Err(error(format!("accessor type {other:?} is not supported"))),
        };
        let component = accessor["componentType"].as_u64().unwrap_or(0);
        let size = match component {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            other => return Err(error(format!("component type {other} is not supported"))),
        };
        let normalised = accessor["normalized"].as_bool().unwrap_or(false);
        let Some(view) = accessor.get("bufferView").and_then(Value::as_u64) else {
            return Ok((vec![0.0; count * width], width));
        };
        let view = self
            .list("bufferViews")
            .get(view as usize)
            .ok_or_else(|| error("no such buffer view"))?;
        if view["buffer"].as_u64().unwrap_or(0) != 0 {
            return Err(error("only the file's own binary chunk can be read"));
        }
        let start =
            view["byteOffset"].as_u64().unwrap_or(0) as usize + accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = view["byteStride"].as_u64().map_or(size * width, |s| s as usize);
        if count > 0 && start + stride * (count - 1) + size * width > self.bin.len() {
            return Err(error("an accessor reaches past the end of the file"));
        }
        let mut out = Vec::with_capacity(count * width);
        for row in 0..count {
            for column in 0..width {
                let at = start + row * stride + column * size;
                let b = &self.bin[at..at + size];
                out.push(match component {
                    5120 if normalised => (b[0] as i8 as f64 / 127.0).max(-1.0),
                    5120 => b[0] as i8 as f64,
                    5121 if normalised => b[0] as f64 / 255.0,
                    5121 => b[0] as f64,
                    5122 if normalised => (i16::from_le_bytes([b[0], b[1]]) as f64 / 32767.0).max(-1.0),
                    5122 => i16::from_le_bytes([b[0], b[1]]) as f64,
                    5123 if normalised => u16::from_le_bytes([b[0], b[1]]) as f64 / 65535.0,
                    5123 => u16::from_le_bytes([b[0], b[1]]) as f64,
                    5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                    _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                });
            }
        }
        Ok((out, width))
    }

    fn vec3s(&self, index: usize) -> Result<Vec<Vec3>, IoError> {
        let (data, width) = self.accessor(index)?;
        if width < 3 {
            return Err(error("expected vectors of three numbers"));
        }
        Ok(data
            .chunks(width)
            .map(|c| Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32))
            .collect())
    }
}

fn floats(value: &Value, n: usize) -> Option<Vec<f32>> {
    let list = value.as_array()?;
    (list.len() == n).then(|| list.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect())
}

fn material_from(value: &Value, index: usize) -> Material {
    let name = value["name"]
        .as_str()
        .map_or_else(|| format!("material{index}"), str::to_owned);
    let mut material = Material {
        ior: 1.5,
        ..Material::named(&name)
    };
    let pbr = &value["pbrMetallicRoughness"];
    if let Some(c) = floats(&pbr["baseColorFactor"], 4) {
        material.base_color = Vec3::new(c[0], c[1], c[2]);
        if value["alphaMode"].as_str().is_some_and(|m| m != "OPAQUE") {
            material.alpha = c[3];
        }
    } else {
        material.base_color = Vec3::ONE;
    }
    material.metallic = pbr["metallicFactor"].as_f64().unwrap_or(1.0) as f32;
    material.roughness = pbr["roughnessFactor"].as_f64().unwrap_or(1.0) as f32;
    material.double_sided = value["doubleSided"].as_bool().unwrap_or(false);
    let extensions = &value["extensions"];
    if let Some(e) = floats(&value["emissiveFactor"], 3) {
        let strength = extensions["KHR_materials_emissive_strength"]["emissiveStrength"]
            .as_f64()
            .unwrap_or(1.0) as f32;
        material.emission = Vec3::new(e[0], e[1], e[2]) * strength;
    }
    if let Some(t) = extensions["KHR_materials_transmission"]["transmissionFactor"].as_f64() {
        material.transmission = t as f32;
    }
    if let Some(ior) = extensions["KHR_materials_ior"]["ior"].as_f64() {
        material.ior = ior as f32;
    }
    let through = &extensions["KHR_materials_diffuse_transmission"];
    if let Some(t) = through["diffuseTransmissionFactor"].as_f64() {
        material.subsurface = t as f32;
        if let Some(c) = floats(&through["diffuseTransmissionColorFactor"], 3) {
            material.subsurface_color = Vec3::new(c[0], c[1], c[2]);
        }
    }
    material
}

fn node_transform(node: &Value) -> Mat4 {
    if let Some(m) = floats(&node["matrix"], 16) {
        return Mat4::from_cols_slice(&m);
    }
    let t = floats(&node["translation"], 3).map_or(Vec3::ZERO, |v| Vec3::new(v[0], v[1], v[2]));
    let r =
        floats(&node["rotation"], 4).map_or(Quat::IDENTITY, |v| Quat::from_xyzw(v[0], v[1], v[2], v[3]).normalize());
    let s = floats(&node["scale"], 3).map_or(Vec3::ONE, |v| Vec3::new(v[0], v[1], v[2]));
    Mat4::from_scale_rotation_translation(s, r, t)
}

/// Reads a binary glTF file: triangle meshes with normals, texture
/// coordinates and colours, their materials (factors, not textures), the node
/// tree with `EXT_mesh_gpu_instancing`, and perspective cameras. Each glTF
/// mesh becomes one prototype, instanced once for every node that shows it.
pub fn import_glb(bytes: &[u8]) -> Result<Scene, IoError> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err(error("not a binary glTF file"));
    }
    let word = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
    if word(4) != 2 {
        return Err(error(format!("glTF version {} is not supported", word(4))));
    }
    let (mut json, mut bin): (Option<&[u8]>, &[u8]) = (None, &[]);
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let (length, kind) = (word(at), &bytes[at + 4..at + 8]);
        let end = at + 8 + length;
        if end > bytes.len() {
            return Err(error("a chunk runs past the end of the file"));
        }
        match kind {
            b"JSON" => json = Some(&bytes[at + 8..end]),
            b"BIN\0" => bin = &bytes[at + 8..end],
            _ => {}
        }
        at = end + (4 - end % 4) % 4;
    }
    let json: Value =
        serde_json::from_slice(json.ok_or_else(|| error("no JSON chunk"))?).map_err(|e| error(e.to_string()))?;
    let reader = Reader { json, bin };
    for extension in reader.list("extensionsRequired") {
        let name = extension.as_str().unwrap_or("");
        if name != "EXT_mesh_gpu_instancing" && !name.starts_with("KHR_materials_") && name != "KHR_lights_punctual" {
            return Err(error(format!("the file requires {name}, which is not supported")));
        }
    }

    let materials: Vec<Arc<Material>> = reader
        .list("materials")
        .iter()
        .enumerate()
        .map(|(i, m)| Arc::new(material_from(m, i)))
        .collect();

    let mut prototypes: Vec<Arc<Geometry>> = Vec::new();
    for mesh in reader.list("meshes") {
        let mut geometry = Geometry::new();
        let mut names_of = StrColumn::constant(0, "");
        let (mut normals, mut uvs, mut colors): (Vec<Vec3>, Vec<Vec2>, Vec<Vec3>) =
            (Vec::new(), Vec::new(), Vec::new());
        let (mut any_normals, mut any_uvs, mut any_colors) = (false, false, false);
        for primitive in mesh["primitives"].as_array().map_or(&[][..], Vec::as_slice) {
            if primitive["mode"].as_u64().unwrap_or(4) != 4 {
                continue;
            }
            let attributes = &primitive["attributes"];
            let Some(position) = attributes["POSITION"].as_u64() else {
                continue;
            };
            let positions = reader.vec3s(position as usize)?;
            let count = positions.len();
            let first = geometry.add_points(positions);
            let per_point = |key: &str| {
                attributes[key]
                    .as_u64()
                    .map(|i| reader.accessor(i as usize))
                    .transpose()
            };
            match per_point("NORMAL")? {
                Some((data, 3)) if data.len() == count * 3 => {
                    any_normals = true;
                    normals.extend(data.chunks(3).map(|c| Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32)));
                }
                _ => normals.extend(std::iter::repeat_n(Vec3::ZERO, count)),
            }
            match per_point("TEXCOORD_0")? {
                Some((data, 2)) if data.len() == count * 2 => {
                    any_uvs = true;
                    uvs.extend(data.chunks(2).map(|c| Vec2::new(c[0] as f32, 1.0 - c[1] as f32)));
                }
                _ => uvs.extend(std::iter::repeat_n(Vec2::ZERO, count)),
            }
            match per_point("COLOR_0")? {
                Some((data, width)) if width >= 3 && data.len() == count * width => {
                    any_colors = true;
                    colors.extend(
                        data.chunks(width)
                            .map(|c| Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32)),
                    );
                }
                _ => colors.extend(std::iter::repeat_n(Vec3::ONE, count)),
            }
            let indices: Vec<u32> = match primitive["indices"].as_u64() {
                Some(i) => reader.accessor(i as usize)?.0.iter().map(|v| *v as u32).collect(),
                None => (0..count as u32).collect(),
            };
            let material = primitive["material"].as_u64().and_then(|i| materials.get(i as usize));
            if let Some(material) = material {
                geometry.materials.insert(material.name.clone(), material.clone());
            }
            for tri in indices.as_chunks::<3>().0 {
                if tri.iter().any(|i| *i as usize >= count) {
                    return Err(error("a triangle names a vertex that does not exist"));
                }
                geometry.add_polygon(&[first + tri[0], first + tri[1], first + tri[2]]);
                names_of.push(material.map_or("", |m| m.name.as_str()));
            }
        }
        let invalid = |e: wurld_core::attr::AttribError| error(e.to_string());
        if any_normals {
            geometry.points_mut().set(names::N, normals).map_err(invalid)?;
        }
        if any_uvs {
            geometry.points_mut().set(names::UV, uvs).map_err(invalid)?;
        }
        if any_colors {
            geometry.points_mut().set(names::CD, colors).map_err(invalid)?;
        }
        geometry
            .prims_mut()
            .insert(names::MATERIAL, names_of.into_column())
            .map_err(invalid)?;
        prototypes.push(Arc::new(geometry));
    }

    let mut root = Geometry::new();
    let ids: Vec<u32> = prototypes
        .iter()
        .map(|p| root.instances.add_prototype(p.clone()))
        .collect();
    let mut cameras = Vec::new();
    let nodes = reader.list("nodes");
    let scene_index = reader.json["scene"].as_u64().unwrap_or(0) as usize;
    let starts: Vec<usize> = match reader.list("scenes").get(scene_index) {
        Some(scene) => scene["nodes"].as_array().map_or(Vec::new(), |n| {
            n.iter().filter_map(|v| v.as_u64().map(|v| v as usize)).collect()
        }),
        None => (0..nodes.len()).collect(),
    };
    let mut stack: Vec<(usize, Mat4, u32)> = starts.into_iter().map(|n| (n, Mat4::IDENTITY, 0)).collect();
    while let Some((index, parent, depth)) = stack.pop() {
        let node = nodes.get(index).ok_or_else(|| error(format!("no node {index}")))?;
        if depth > 256 {
            return Err(error("the node tree is too deep, or loops"));
        }
        let world = parent * node_transform(node);
        if let Some(mesh) = node["mesh"].as_u64() {
            let id = *ids
                .get(mesh as usize)
                .ok_or_else(|| error("a node names a mesh that does not exist"))?;
            let attributes = &node["extensions"]["EXT_mesh_gpu_instancing"]["attributes"];
            if attributes.is_object() {
                let read = |key: &str| {
                    attributes[key]
                        .as_u64()
                        .map(|i| reader.accessor(i as usize))
                        .transpose()
                };
                let (t, r, s) = (read("TRANSLATION")?, read("ROTATION")?, read("SCALE")?);
                let count = [&t, &r, &s]
                    .iter()
                    .filter_map(|a| a.as_ref().map(|(d, w)| d.len() / w))
                    .max()
                    .unwrap_or(0);
                for i in 0..count {
                    let part = |a: &Option<(Vec<f64>, usize)>, k: usize, default: f32| {
                        a.as_ref()
                            .and_then(|(d, w)| d.get(i * w + k))
                            .map_or(default, |v| *v as f32)
                    };
                    let translation = Vec3::new(part(&t, 0, 0.0), part(&t, 1, 0.0), part(&t, 2, 0.0));
                    let rotation =
                        Quat::from_xyzw(part(&r, 0, 0.0), part(&r, 1, 0.0), part(&r, 2, 0.0), part(&r, 3, 1.0))
                            .normalize();
                    let scale = Vec3::new(part(&s, 0, 1.0), part(&s, 1, 1.0), part(&s, 2, 1.0));
                    root.instances.push(
                        id,
                        world * Mat4::from_scale_rotation_translation(scale, rotation, translation),
                    );
                }
            } else {
                root.instances.push(id, world);
            }
        }
        if let Some(camera) = node["camera"]
            .as_u64()
            .and_then(|i| reader.list("cameras").get(i as usize))
            && camera["type"].as_str() == Some("perspective")
        {
            let lens = &camera["perspective"];
            let position = world.transform_point3(Vec3::ZERO);
            let forward = world.transform_vector3(Vec3::NEG_Z).normalize_or(Vec3::NEG_Z);
            let name = node["name"].as_str().or(camera["name"].as_str()).unwrap_or("camera");
            cameras.push(Camera {
                name: name.to_owned(),
                position,
                target: position + forward,
                up: world.transform_vector3(Vec3::Y).normalize_or(Vec3::Y),
                fov: (lens["yfov"].as_f64().unwrap_or(0.8) as f32).to_degrees(),
                near: lens["znear"].as_f64().unwrap_or(0.1) as f32,
                far: lens["zfar"].as_f64().unwrap_or(20_000.0) as f32,
                ..Default::default()
            });
        }
        for child in node["children"].as_array().map_or(&[][..], Vec::as_slice) {
            if let Some(child) = child.as_u64() {
                stack.push((child as usize, world, depth + 1));
            }
        }
    }
    let mut scene = Scene::new(Arc::new(root))?;
    // Nodes were taken off a stack; put cameras back in file order.
    cameras.reverse();
    scene.cameras = cameras;
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(material: &str) -> Geometry {
        let mut geo = Geometry::new();
        for (x, z) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)] {
            geo.add_point(Vec3::new(x, 0.0, z));
        }
        geo.add_polygon(&[0, 1, 2, 3]);
        geo.prims_mut().set_constant_str(names::MATERIAL, material);
        geo
    }

    fn sample_scene(copies: usize) -> Scene {
        let glass = Material {
            base_color: Vec3::new(0.9, 0.5, 0.25),
            roughness: 0.25,
            metallic: 0.5,
            transmission: 0.75,
            ior: 1.33,
            emission: Vec3::new(4.0, 2.0, 0.0),
            double_sided: true,
            ..Material::named("glass")
        };
        let leaf = Material {
            subsurface: 0.5,
            subsurface_color: Vec3::new(0.5, 1.0, 0.25),
            alpha: 0.5,
            ..Material::named("leaf")
        };
        // A two-level hierarchy: a plant of two leaves, placed several times, beside a pane.
        let mut leaf_geo = quad("leaf");
        leaf_geo.materials.insert("leaf".into(), Arc::new(leaf));
        let mut plant = Geometry::new();
        let id = plant.instances.add_prototype(Arc::new(leaf_geo));
        plant.instances.push(id, Mat4::from_translation(Vec3::Y));
        plant.instances.push(
            id,
            Mat4::from_scale_rotation_translation(
                Vec3::splat(0.5),
                Quat::from_rotation_y(1.0),
                Vec3::new(0.0, 2.0, 0.0),
            ),
        );
        let mut root = quad("glass");
        root.materials.insert("glass".into(), Arc::new(glass));
        let id = root.instances.add_prototype(Arc::new(plant));
        for i in 0..copies {
            root.instances
                .push(id, Mat4::from_translation(Vec3::new(i as f32 * 3.0, 0.0, 1.0)));
        }
        let mut scene = Scene::new(Arc::new(root)).unwrap();
        scene.cameras.push(Camera {
            name: "hero".into(),
            position: Vec3::new(4.0, 2.0, 8.0),
            target: Vec3::new(0.0, 1.0, 0.0),
            fov: 35.0,
            near: 0.5,
            far: 900.0,
            ..Default::default()
        });
        scene
    }

    fn sorted(mut transforms: Vec<Mat4>) -> Vec<Mat4> {
        transforms.sort_by(|a, b| a.to_cols_array().partial_cmp(&b.to_cols_array()).unwrap());
        transforms
    }

    #[test]
    fn a_scene_survives_the_round_trip() {
        let nested = GlbOptions {
            merge_below: 0,
            ..Default::default()
        };
        for (copies, options) in [
            (
                3,
                GlbOptions {
                    instancing: None,
                    ..nested
                },
            ),
            (
                3,
                GlbOptions {
                    instancing: Some(4),
                    ..nested
                },
            ),
            (3, nested),
            (40, nested),
            (40, GlbOptions::default()),
        ] {
            let scene = sample_scene(copies);
            let bytes = export_glb_with(&scene, &options).unwrap();
            assert_eq!(&bytes[0..4], b"glTF");
            assert_eq!(
                u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize,
                bytes.len()
            );
            let back = import_glb(&bytes).unwrap();

            // The same triangles end up in the same places.
            let (before, after) = (scene.root.realize().unwrap(), back.root.realize().unwrap());
            assert_eq!(before.tri_mesh().indices.len(), after.tri_mesh().indices.len());
            assert_eq!(after.tri_mesh().indices.len(), 2 + copies * 4);
            let (a, b) = (before.bounds(), after.bounds());
            assert!(
                (a.min - b.min).length() < 1e-4 && (a.max - b.max).length() < 1e-4,
                "{a:?} vs {b:?}"
            );

            // Two meshes, however many times they are placed.
            let (flat_before, flat_after) = (scene.root.flatten(), back.root.flatten());
            assert_eq!(flat_after.meshes.len(), 2);
            if options.merge_below == 0 {
                let before: Vec<Mat4> = sorted(flat_before.instances.iter().map(|i| i.transform).collect());
                let after: Vec<Mat4> = sorted(flat_after.instances.iter().map(|i| i.transform).collect());
                assert_eq!(before.len(), after.len());
                for (a, b) in before.iter().zip(&after) {
                    assert!(a.abs_diff_eq(*b, 1e-4), "{a:?} vs {b:?}");
                }
            } else {
                // The plant was baked: one placement each, plus the pane.
                assert_eq!(flat_after.instances.len(), copies + 1);
                assert!(flat_after.meshes.iter().any(|m| m.num_prims() == 4));
            }

            // Materials keep their numbers.
            assert_eq!(back.materials.len(), 2);
            let (glass, original) = (&back.materials["glass"], &scene.materials["glass"]);
            assert_eq!(glass.base_color, original.base_color);
            assert_eq!(
                (glass.roughness, glass.metallic, glass.transmission, glass.ior),
                (0.25, 0.5, 0.75, 1.33)
            );
            assert_eq!(glass.emission, original.emission);
            assert!(glass.double_sided);
            let leaf = &back.materials["leaf"];
            assert_eq!(
                (leaf.subsurface, leaf.subsurface_color, leaf.alpha),
                (0.5, Vec3::new(0.5, 1.0, 0.25), 0.5)
            );

            // The camera looks the same way from the same place.
            let (camera, original) = (&back.cameras[0], &scene.cameras[0]);
            assert_eq!((camera.name.as_str(), camera.near, camera.far), ("hero", 0.5, 900.0));
            assert!((camera.fov - 35.0).abs() < 1e-3);
            assert!((camera.position - original.position).length() < 1e-5);
            let (a, b) = (
                (camera.target - camera.position).normalize(),
                (original.target - original.position).normalize(),
            );
            assert!(a.dot(b) > 0.99999, "{a:?} vs {b:?}");
        }
    }

    #[test]
    fn a_forest_that_exceeds_file_limits_is_counted_before_expansion() {
        let mut group = Arc::new(quad("leaf"));
        for _ in 0..4 {
            let mut next = Geometry::new();
            let id = next.instances.add_prototype(group);
            next.instances.extend(std::iter::repeat_n((id, Mat4::IDENTITY), 256));
            group = Arc::new(next);
        }
        let options = GlbOptions {
            merge_below: 0,
            ..Default::default()
        };
        assert!(gather(&group, &options).unwrap_err().to_string().contains("32-bit GLB"));
        assert!(
            crate::obj::export_obj(&group)
                .unwrap_err()
                .to_string()
                .contains("32-bit geometry")
        );
    }

    #[test]
    fn instancing_keeps_big_scenes_small() {
        let scene = sample_scene(2000);
        let instanced = export_glb(&scene).unwrap();
        let plain = export_glb_with(
            &scene,
            &GlbOptions {
                instancing: None,
                ..Default::default()
            },
        )
        .unwrap();
        // 2000 plants at 40 bytes each, against a node of JSON for every one.
        assert!(instanced.len() < 2000 * 40 + 8000, "{}", instanced.len());
        assert!(plain.len() > 2 * instanced.len());
        let text = String::from_utf8_lossy(&instanced[20..2000]).into_owned();
        assert!(text.contains("EXT_mesh_gpu_instancing") && text.contains("extensionsRequired"));
        assert!(text.contains("KHR_lights_punctual"));
    }

    #[test]
    fn the_structure_is_valid_gltf() {
        let bytes = export_glb(&sample_scene(1)).unwrap();
        let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        assert_eq!(&bytes[16..20], b"JSON");
        assert_eq!(length % 4, 0);
        let json: Value = serde_json::from_slice(&bytes[20..20 + length]).unwrap();
        assert_eq!(json["asset"]["version"], "2.0");
        let bin = &bytes[20 + length..];
        assert_eq!(&bin[4..8], b"BIN\0");
        assert_eq!(
            json["buffers"][0]["byteLength"].as_u64().unwrap() as usize,
            bin.len() - 8
        );
        // Every view lies inside the buffer on a four-byte boundary, and positions carry bounds.
        for view in json["bufferViews"].as_array().unwrap() {
            let (offset, size) = (
                view["byteOffset"].as_u64().unwrap() as usize,
                view["byteLength"].as_u64().unwrap() as usize,
            );
            assert!(offset % 4 == 0 && offset + size <= bin.len() - 8);
        }
        for mesh in json["meshes"].as_array().unwrap() {
            for primitive in mesh["primitives"].as_array().unwrap() {
                let position = primitive["attributes"]["POSITION"].as_u64().unwrap() as usize;
                assert!(json["accessors"][position]["min"].is_array());
                let indices = primitive["indices"].as_u64().unwrap() as usize;
                assert_eq!(json["accessors"][indices]["count"].as_u64().unwrap() % 3, 0);
            }
        }
        let scene_nodes = json["scenes"][0]["nodes"].as_array().unwrap().len();
        assert_eq!(scene_nodes, json["nodes"].as_array().unwrap().len());
    }

    #[test]
    fn bad_files_are_refused() {
        assert!(import_glb(b"not a glb file at all, sorry").is_err());
        let mut bytes = export_glb(&sample_scene(1)).unwrap();
        bytes.truncate(bytes.len() - 40);
        assert!(import_glb(&bytes).is_err());
    }
}
