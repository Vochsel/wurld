//! Static builders output one mesh per surface. The stones, bank plants
//! and parked cars keep their prototype transforms and instance tints.
use super::{number, vector};
use crate::util::archive::{pigment, record, take, word};
use crate::util::kit::named_by_content;
use std::sync::Arc;
use wurld_core::material::PatternLayer;
use wurld_core::noise::NoiseSpec;
use wurld_core::{Geometry, Mat4, Material, Pattern, PatternSpace, StrColumn, Vec3, names};
use wurld_graph::{CookError, NodeDef, ParamDef, Registry};
use wurld_io::deflate::zlib_decompress;

fn finish(surface: &str, roughness: f32, metallic: f32, subsurface: f32) -> Material {
    let mut material = Material {
        base_color: Vec3::ONE,
        double_sided: true,
        roughness,
        metallic,
        subsurface,
        ..Default::default()
    };
    match surface {
        "glass" => {
            // A single sheet in the shop windows. The reflection tint in
            // the browser is not the colour of the transmitted light.
            material.shell = true;
            material.ior = 1.51;
            material.roughness = 0.08;
        }
        "luminaire" => material.emission = Vec3::new(2.4, 1.92, 1.4),
        "rush" | "sedge" => {
            // Tussocks resolve many different waxy faces in one pixel.
            // Match the small coherent reflection in the source materials.
            let rush = surface == "rush";
            material.ior = if rush { 1.13 } else { 1.15 };
            material.subsurface_color = if rush {
                Vec3::new(1.14, 1.31, 0.93)
            } else {
                Vec3::new(1.02, 1.31, 0.94)
            };
        }
        "barkchips" | "bitumen" | "wornRoad" => {
            // The survey carries the road and bank colour. Use the
            // positive relief of the loose material above it for glancing
            // light, retaining a finer aggregate on the sealed road.
            let loose = surface == "barkchips";
            material.roughness = roughness.clamp(0.87, 0.98);
            material.pattern = Some(PatternLayer {
                space: PatternSpace::Object,
                pattern: Pattern::Noise {
                    noise: NoiseSpec {
                        frequency: if loose { 26.0 } else { 8.0 },
                        octaves: 3,
                        seed: 71,
                        ..Default::default()
                    },
                },
                color: if loose {
                    Vec3::new(0.78, 0.66, 0.54)
                } else {
                    Vec3::splat(0.72)
                },
                roughness: 0.94,
                bump: if loose { 0.009 } else { 0.0025 },
            });
        }
        "riverstone" | "stone" | "block" | "ledge" | "cobble" | "shingle" => {
            material.roughness = roughness.clamp(0.68, 0.91);
            material.pattern = Some(PatternLayer {
                space: PatternSpace::Object,
                pattern: Pattern::Noise {
                    noise: NoiseSpec {
                        frequency: 5.7,
                        octaves: 3,
                        seed: 23,
                        ..Default::default()
                    },
                },
                color: Vec3::new(0.61, 0.59, 0.56),
                roughness: 0.98,
                bump: -0.0028,
            });
        }
        "boards" | "wood" => {
            // The fitted cabinets carry satin varnish over the timber.
            // Leave the structural wood and the posts unfinished.
            if surface == "boards" {
                material.coat = 0.5;
                material.coat_roughness = 0.35;
                material.roughness = roughness.min(0.45);
            }
            material.pattern = Some(PatternLayer {
                space: PatternSpace::Object,
                pattern: Pattern::Grain {
                    scale: 0.019,
                    stretch: 7.5,
                    seed: 87,
                },
                color: Vec3::new(0.79, 0.76, 0.72),
                roughness: if surface == "boards" { 0.53 } else { 0.81 },
                bump: -0.00032,
            });
        }
        "paint" => {
            material.coat = 0.82;
            material.coat_roughness = 0.12;
        }
        _ => {}
    }
    named_by_content("survey", surface, material)
}

fn normals(n: &[u8]) -> Vec3 {
    let component = |i| i16::from_le_bytes([n[i], n[i + 1]]) as f32;
    Vec3::new(component(0), component(2), component(4)).normalize_or(Vec3::Y)
}

fn mesh(src: &mut &[u8], material: Material, count: usize, faces: usize) -> Result<Geometry, CookError> {
    if !(3..=2_000_000).contains(&count) || !(1..=4_000_000).contains(&faces) {
        return Err("invalid structure mesh size".into());
    }
    let verts = take(src, count * 22)?.as_chunks::<22>().0;
    let mut pos = Vec::with_capacity(count);
    let mut tint = Vec::with_capacity(count);
    let mut normal = Vec::with_capacity(count);
    let mut flex = Vec::with_capacity(count);
    for data in verts {
        pos.push(vector(&mut &data[..12])?);
        normal.push(normals(&data[12..18]));
        tint.push(pigment(&data[18..21]));
        flex.push(data[21] as f32 / 255.0);
    }
    let mut geo = Geometry::from_points(pos);
    geo.points_mut().set(names::N, normal)?;
    geo.points_mut().set(names::CD, tint)?;
    if flex.iter().any(|&w| w > 0.0) {
        geo.points_mut().set("flex", flex)?;
    }
    for _ in 0..faces {
        let face = [word(src)?, word(src)?, word(src)?];
        if face.iter().any(|&i| i as usize >= count) {
            return Err("invalid structure index".into());
        }
        geo.add_polygon(&face);
    }
    let labels = StrColumn::constant(faces, &material.name);
    geo.prims_mut().insert(names::MATERIAL, labels.into_column())?;
    geo.materials.insert(material.name.clone(), Arc::new(material));
    Ok(geo)
}

fn structure(archive: &[u8], key: &str) -> Result<Geometry, CookError> {
    let buffer = zlib_decompress(record(archive, b"WSM1", key)?)?;
    let mut src = buffer.as_slice();
    let mut out = Geometry::new();
    let mut tint = Vec::new();
    let count = word(&mut src)?;
    for _ in 0..count {
        let len = take(&mut src, 1)?[0] as usize;
        let surface = std::str::from_utf8(take(&mut src, len)?)?;
        let material = finish(surface, number(&mut src)?, number(&mut src)?, number(&mut src)?);
        let vertices = word(&mut src)? as usize;
        let faces = word(&mut src)? as usize;
        let copies = word(&mut src)? as usize;
        let part = mesh(&mut src, material, vertices, faces)?;
        if copies == 0 {
            out.merge(&part)?;
            continue;
        }
        if copies > 1_000_000 {
            return Err("too many structure copies".into());
        }
        let prototype = out.instances.add_prototype(Arc::new(part));
        for record in take(&mut src, 52 * copies)?.as_chunks::<52>().0 {
            let mut columns = &record[..48];
            let m = Mat4::from_cols(
                vector(&mut columns)?.extend(0.0),
                vector(&mut columns)?.extend(0.0),
                vector(&mut columns)?.extend(0.0),
                vector(&mut columns)?.extend(1.0),
            );
            out.instances.push(prototype, m);
            tint.push(pigment(&record[48..51]));
        }
    }
    if !tint.is_empty() {
        out.instances.attribs.set(names::CD, tint)?;
    }
    if !src.is_empty() {
        return Err("extra structure data".into());
    }
    Ok(out)
}

pub(super) fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new("survey_structure", "terrain", "Loads a named layer of built or planted geometry from a surveyed place, preserving repeated parts as instances.")
            .param(ParamDef::string("path", "places/teven/survey/structures.bin").doc("Library path to a WSM1 structure archive."))
            .param(ParamDef::string("layer", "bridges").doc("Name of the layer to load."))
            .reads_data(|p| vec![p.str("path").to_owned()])
            .cook(|c| Ok(structure(&c.data(c.str("path"))?,c.str("layer"))?.into())),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_io::deflate::zlib_compress;

    fn archive(n: u32) -> Vec<u8> {
        let mut body = 2u32.to_le_bytes().to_vec();
        for instances in [0u32, 1] {
            body.extend(b"\x05stone");
            body.extend([0.77, 0., 0.].into_iter().flat_map(f32::to_le_bytes));
            body.extend([3, 1, instances].into_iter().flat_map(u32::to_le_bytes));
            for p in [Vec3::Y, Vec3::Z, Vec3::ZERO] {
                body.extend(p.to_array().into_iter().flat_map(f32::to_le_bytes));
                body.extend([32767, 0, 0].into_iter().flat_map(i16::to_le_bytes));
                body.extend([128, 255, 64, 0]);
            }
            body.extend([0, 1, n].into_iter().flat_map(u32::to_le_bytes));
            if instances != 0 {
                body.extend(
                    [1., 0., 0., 0., 1., 0., 0., 0., 1., 2., 3., 4.]
                        .into_iter()
                        .flat_map(f32::to_le_bytes),
                );
                body.extend([255, 0, 255, 0]);
            }
        }
        let stream = zlib_compress(&body);
        let mut bytes = b"WSM1\x04deck".to_vec();
        bytes.extend((stream.len() as u32).to_le_bytes());
        bytes.extend(stream);
        bytes
    }

    #[test]
    fn only_finished_boards_reflect_through_a_coat() {
        let board = finish("boards", 0.61, 0.0, 0.0);
        let post = finish("wood", 0.8, 0.0, 0.0);
        assert!(board.coat > 0.0 && board.coat_roughness < board.roughness);
        assert_eq!(post.coat, 0.0);
        assert!(board.pattern.is_some() && post.pattern.is_some());
        assert_ne!(board.name, post.name);
    }

    #[test]
    fn static_and_instanced_surfaces_keep_materials_and_transforms() {
        let bytes = archive(2);
        let model = structure(&bytes, "deck").unwrap();
        assert_eq!(model.num_prims(), 1);
        assert_eq!(model.points().get::<Vec3>(names::N).unwrap()[0], Vec3::X);
        let rgb = model.points().get::<Vec3>(names::CD).unwrap()[0];
        assert!((rgb.x - 0.251965).abs() < 1e-5);
        assert_eq!(model.instances.len(), 1);
        assert_eq!(
            model.instances.transforms()[0].transform_point3(Vec3::Y),
            Vec3::new(2., 4., 4.)
        );
        assert_eq!(
            model.instances.attribs.get::<Vec3>(names::CD).unwrap(),
            &[Vec3::new(1., 0., 1.)]
        );
        assert!(model.materials.values().next().unwrap().pattern.is_some());
        assert!(structure(&bytes, "path").is_err());
        assert!(structure(&archive(3), "deck").is_err());
        assert!(structure(&bytes[..bytes.len() - 1], "deck").is_err());
    }
}
