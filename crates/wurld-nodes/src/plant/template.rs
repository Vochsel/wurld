//! Packed trees from the landscape survey. The generator in
//! web/scripts/teven-templates.mjs stores one mesh per form and one per
//! species of shoot. Only the requested form and its shoots are inflated.

use crate::util::archive::{pigment, record, take, word};
use crate::util::kit::named_by_content;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};
use wurld_core::{Geometry, Mat4, Material, StrColumn, Vec3, names};
use wurld_graph::{CookError, NodeDef, ParamDef, Registry};
use wurld_io::deflate::zlib_decompress;

const TRANSMISSION: f32 = 0.31;

fn vector(data: &[u8], scale: f32) -> Vec3 {
    let get = |i| i16::from_le_bytes([data[i], data[i + 1]]) as f32;
    Vec3::new(get(0), get(2), get(4)) / scale
}

/// WTR1 stores colour on the points. Distinguish a blade from its stem so
/// only the blades are sampled to make the GPU's distant spray cards.
fn material(kind: usize) -> Material {
    let (part, roughness, subsurface) = match kind {
        0 => ("bark", 0.93, 0.0),
        1 => ("leaf", 0.58, TRANSMISSION),
        2 => ("petal", 0.61, 0.17),
        _ => ("twig", 0.87, 0.0),
    };
    named_by_content(
        "survey",
        part,
        Material {
            base_color: Vec3::ONE,
            double_sided: true,
            roughness,
            subsurface,
            subsurface_color: if kind == 1 {
                Vec3::new(1.0, 1.12, 0.64)
            } else {
                Vec3::ONE
            },
            ..Default::default()
        },
    )
}

fn mesh(mut data: &[u8], twig: bool) -> Result<(Geometry, &[u8]), CookError> {
    let count = word(&mut data)? as usize;
    let indices = word(&mut data)? as usize;
    let shoots = word(&mut data)? as usize;
    if !(3..=500_000).contains(&count)
        || !(3..=3_000_000).contains(&indices)
        || !indices.is_multiple_of(3)
        || shoots > 65_536
        || (twig && shoots != 0)
        || data.len() != 13 * count + 4 * indices + 23 * shoots
    {
        return Err("invalid tree mesh dimensions".into());
    }
    let points = take(&mut data, 6 * count)?;
    let normals = take(&mut data, 3 * count)?;
    let colours = take(&mut data, 3 * count)?;
    let tags = take(&mut data, count)?;
    // Tree coordinates are in millimetres. Twigs are in their local
    // shoot frame and need enough precision for leaf margins and stems.
    let scale = if twig { 16_384.0 } else { 1_000.0 };
    let mut geo = Geometry::from_points(points.as_chunks::<6>().0.iter().map(|v| vector(v, scale)).collect());
    let normals: Vec<Vec3> = normals
        .as_chunks::<3>()
        .0
        .iter()
        .map(|v| Vec3::new(v[0] as i8 as f32, v[1] as i8 as f32, v[2] as i8 as f32).normalize_or(Vec3::Y))
        .collect();
    let colours: Vec<Vec3> = colours
        .as_chunks::<3>()
        .0
        .iter()
        .zip(tags)
        .map(|(v, tag)| {
            let mut c = pigment(v);
            // Leaves share their diffuse reflectance with the transmitted
            // light. On instanced shoots this correction lives in the tint.
            if !twig && tag >> 6 == 1 {
                c /= 1.0 - TRANSMISSION;
            }
            if twig && tag >> 6 == 3 {
                c *= 0.76 * (1.0 - TRANSMISSION);
            }
            c
        })
        .collect();
    let flex: Vec<f32> = tags.iter().map(|tag| ((tag & 63) as f32 / 31.5).min(1.0)).collect();
    geo.points_mut().set(names::N, normals)?;
    geo.points_mut().set(names::CD, colours)?;
    geo.points_mut().set("flex", flex)?;

    let materials = [0, 1, 2, 3].map(material);
    let mut used = [false; 4];
    let mut labels = StrColumn::constant(indices / 3, "");
    let mut previous = 0u32;
    for t in 0..indices / 3 {
        let mut triangle = [0; 3];
        for index in &mut triangle {
            previous = previous.wrapping_add(word(&mut data)?);
            if previous as usize >= count {
                return Err("tree triangle refers to a missing point".into());
            }
            *index = previous;
        }
        geo.add_polygon(&triangle);
        let kind = (tags[triangle[0] as usize] >> 6) as usize;
        used[kind] = true;
        labels.set(t, &materials[kind].name);
    }
    geo.prims_mut().insert(names::MATERIAL, labels.into_column())?;
    for (material, present) in materials.into_iter().zip(used) {
        if present {
            geo.materials.insert(material.name.clone(), Arc::new(material));
        }
    }
    Ok((geo, data))
}

// Forms and even species share identical shoots. Reusing the Arc also
// reuses the GPU buffers, LODs and draw batches. Key by the compressed
// record, not its name, so replacing the archive cannot return stale leaves.
// The registry keeps only weak references to the decoded geometry.
type Shoots = Mutex<BTreeMap<Vec<u8>, Weak<Geometry>>>;

fn shoot(cache: &Shoots, source: &[u8]) -> Result<Arc<Geometry>, CookError> {
    let mut entries = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(geometry) = entries.get(source).and_then(Weak::upgrade) {
        return Ok(geometry);
    }
    entries.retain(|_, mesh| mesh.strong_count() != 0);
    let data = zlib_decompress(source)?;
    let (twig, _) = mesh(&data, true)?;
    let twig = Arc::new(twig);
    entries.insert(source.to_vec(), Arc::downgrade(&twig));
    Ok(twig)
}

fn template(archive: &[u8], kind: &str, form: usize, cache: &Shoots) -> Result<Geometry, CookError> {
    if kind == "sprig" || !(1..=2).contains(&form) {
        return Err("expected a tree kind and form 1 or 2".into());
    }
    let bytes = zlib_decompress(record(archive, b"WTR1", &format!("{kind}/{form}"))?)?;
    let (mut tree, shoots) = mesh(&bytes, false)?;
    let mut prototypes = [None; 16];
    let mut tints = Vec::with_capacity(shoots.len() / 23);
    for s in shoots.as_chunks::<23>().0 {
        let code = s[0] as usize;
        let slot = prototypes.get_mut(code).ok_or("invalid shoot type")?;
        let id = match *slot {
            Some(id) => id,
            None => {
                let source = record(archive, b"WTR1", &format!("sprig/{code}"))?;
                let id = tree.instances.add_prototype(shoot(cache, source)?);
                *slot = Some(id);
                id
            }
        };
        let root = vector(&s[1..], 1000.0);
        let x = vector(&s[7..], 8192.0);
        let y = vector(&s[13..], 8192.0);
        let z = x.cross(y).try_normalize().ok_or("invalid shoot axes")? * y.length();
        tree.instances.push(
            id,
            Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), root.extend(1.0)),
        );
        // The prototype holds the local pigment and each shoot its own
        // growth tint and exposure to the sky. Match pigment.js in linear RGB.
        let sky = s[22] as f32 / 255.0;
        let reflectance = pigment(&s[19..]) * Vec3::new(2.86, 2.51, 8.37);
        tints.push(reflectance * ((0.78 + 0.22 * sky) / (1.0 - TRANSMISSION)));
    }
    if !tints.is_empty() {
        tree.instances.attribs.set(names::CD, tints)?;
    }
    Ok(tree)
}

pub(super) fn register(registry: &mut Registry) {
    let cache = Shoots::default();
    registry.add(
        NodeDef::new(
            "survey_tree_template",
            "plant",
            "Reads a tree form from a survey archive, with its original limbs, instanced leaf sprays and flex weights. Copy it to surveyed points at the tree's measured scale and bearing.",
        )
        .param(ParamDef::string("path", "places/teven/survey/trees.bin").doc("Library path to a WTR1 tree archive."))
        .param(ParamDef::string("kind", "camphor").doc("Template name in the survey, such as gum, camphor or rain."))
        .param(ParamDef::int("form", 1).range(1.0, 2.0).doc("Growth form of this species."))
        .reads_data(|p| vec![p.str("path").to_owned()])
        .cook(move |c| {
            let archive = c.data(c.str("path"))?;
            Ok(template(&archive, c.str("kind"), c.usize("form"), &cache)?.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_io::deflate::zlib_compress;

    fn triangle(unit: i16, kind: u8, shoots: u32) -> Vec<u8> {
        let mut data: Vec<u8> = [3, 3, shoots].into_iter().flat_map(u32::to_le_bytes).collect();
        data.extend([0, 0, 0, unit, 0, 0, 0, unit, 0].into_iter().flat_map(i16::to_le_bytes));
        data.extend([0, 0, 127].repeat(3));
        data.extend([64, 128, 32].repeat(3));
        data.extend([kind << 6; 3]);
        data.extend([0, 2, -1].into_iter().flat_map(i32::to_le_bytes));
        data
    }

    fn add(archive: &mut Vec<u8>, key: &str, data: &[u8]) {
        let packed = zlib_compress(data);
        archive.push(key.len() as u8);
        archive.extend(key.as_bytes());
        archive.extend((packed.len() as u32).to_le_bytes());
        archive.extend(packed);
    }

    #[test]
    fn survey_uses_one_prototype_for_both_shoots_in_their_own_frames() {
        let mut data = triangle(1000, 0, 2);
        for sky in [0, 255] {
            data.push(8);
            let axes = [-500, 1000, 250, 0, 4096, 0, -8192, 0, 0];
            data.extend(axes.into_iter().flat_map(i16::to_le_bytes));
            data.extend([64, 128, 32, sky]);
        }
        let mut archive = b"WTR1".to_vec();
        add(&mut archive, "sprig/8", &triangle(16_384, 1, 0));
        add(&mut archive, "gum/2", &data);
        let cache = Shoots::default();
        let tree = template(&archive, "gum", 2, &cache).unwrap();
        assert_eq!(tree.prim_points(0), &[0, 2, 1]);
        assert_eq!(tree.positions(), &[Vec3::ZERO, Vec3::X, Vec3::Y]);
        let shoots = tree.instances;
        assert_eq!(shoots.prototype_ids(), &[0, 0]);
        assert_eq!(shoots.prototypes().len(), 1);
        let twig = &shoots.prototypes()[0];
        assert!(twig.points().has("flex"));
        assert!(twig.materials.values().all(|m| m.double_sided && m.subsurface > 0.0));
        let pose = shoots.transforms()[0];
        let root = Vec3::new(-0.5, 1.0, 0.25);
        assert_eq!(pose.transform_point3(twig.positions()[1]), root + Vec3::Y * 0.5);
        assert_eq!(pose.transform_point3(twig.positions()[2]), root - Vec3::X);
        assert_eq!(pose.transform_vector3(Vec3::Z), Vec3::Z);
        let colours = shoots.attribs.get::<Vec3>(names::CD).unwrap();
        assert!(colours[0].cmplt(colours[1]).all());
        assert!(template(&archive, "gum", 1, &cache).is_err());
        assert!(template(&archive[..archive.len() - 1], "gum", 2, &cache).is_err());
        add(&mut archive, "gum/1", &data);
        let other = template(&archive, "gum", 1, &cache).unwrap();
        assert!(Arc::ptr_eq(twig, &other.instances.prototypes()[0]));
    }

    #[test]
    fn changed_shoots_replace_old_geometry_and_unused_ones_are_released() {
        let cache = Shoots::default();
        let first = shoot(&cache, &zlib_compress(&triangle(16_384, 1, 0))).unwrap();
        let second = shoot(&cache, &zlib_compress(&triangle(8192, 1, 0))).unwrap();
        assert_ne!(first.positions(), second.positions());
        let old = Arc::downgrade(&first);
        drop(first);
        assert!(old.upgrade().is_none());
    }

    #[test]
    fn rejects_invalid_indices_and_truncated_shoots() {
        let mut data = triangle(1000, 0, 0);
        let end = data.len();
        data[end - 4..].copy_from_slice(&1i32.to_le_bytes());
        assert!(mesh(&data, false).is_err());
        assert!(mesh(&triangle(1000, 0, 1), false).is_err());
    }
}
