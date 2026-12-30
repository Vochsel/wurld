//! The files of `library/characters` and `library/motions`.
//!
//! Both are one small container: a `u32` (little endian) giving the length
//! of a JSON header, the header, then binary parts that the header lists by
//! name, type, offset and count. A character (`.wchar`) holds a skeleton and
//! a skinned mesh with levels of detail; a motion set (`.wclips`) holds clips
//! for one skeleton. Numbers are quantised (positions to 16 bits inside the
//! bounding box, rotations to 16 bits per component), which keeps a clothed
//! figure under 200 kB.

use crate::skin::{BONE_INDEX, BONE_WEIGHT};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use wurld_core::{
    AttribClass, Clip, Geometry, Joint, Material, PrimKind, Quat, Skeleton, StrColumn, Track, Trs, Vec2, Vec3, Vec4,
    names,
};

/// Who made a file and what may be done with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackMeta {
    /// The id it is loaded by, such as `rocketbox/male-adult-01`.
    pub id: String,
    pub name: String,
    /// SPDX licence identifier.
    pub licence: String,
    #[serde(default)]
    pub author: String,
    /// Where it came from, with enough detail to find it again.
    #[serde(default)]
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Part {
    name: String,
    /// `u8`, `i8`, `u16`, `i16` or `f32`.
    #[serde(rename = "type")]
    ty: String,
    offset: usize,
    count: usize,
}

/// Collects binary parts while a file is written.
#[derive(Default)]
struct Writer {
    parts: Vec<Part>,
    bytes: Vec<u8>,
}

impl Writer {
    fn add(&mut self, name: &str, ty: &str, count: usize, bytes: Vec<u8>) {
        // Keep every part aligned for readers that map the file.
        while !self.bytes.len().is_multiple_of(4) {
            self.bytes.push(0);
        }
        self.parts.push(Part {
            name: name.to_owned(),
            ty: ty.to_owned(),
            offset: self.bytes.len(),
            count,
        });
        self.bytes.extend(bytes);
    }

    fn u8s(&mut self, name: &str, values: &[u8]) {
        self.add(name, "u8", values.len(), values.to_vec());
    }

    fn i8s(&mut self, name: &str, values: &[i8]) {
        self.add(name, "i8", values.len(), values.iter().map(|v| *v as u8).collect());
    }

    fn u16s(&mut self, name: &str, values: &[u16]) {
        self.add(
            name,
            "u16",
            values.len(),
            values.iter().flat_map(|v| v.to_le_bytes()).collect(),
        );
    }

    fn i16s(&mut self, name: &str, values: &[i16]) {
        self.add(
            name,
            "i16",
            values.len(),
            values.iter().flat_map(|v| v.to_le_bytes()).collect(),
        );
    }

    fn f32s(&mut self, name: &str, values: &[f32]) {
        self.add(
            name,
            "f32",
            values.len(),
            values.iter().flat_map(|v| v.to_le_bytes()).collect(),
        );
    }

    fn finish(self, header: &impl Serialize) -> Vec<u8> {
        let mut json = serde_json::to_vec(header).expect("headers always serialise");
        while !(json.len() + 4).is_multiple_of(4) {
            json.push(b' ');
        }
        let mut out = (json.len() as u32).to_le_bytes().to_vec();
        out.extend(json);
        out.extend(self.bytes);
        out
    }
}

/// The header and payload of a container file.
pub(crate) fn split(bytes: &[u8]) -> Result<(&[u8], &[u8]), String> {
    let length = bytes
        .get(..4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .ok_or("the file is too short to hold a header")?;
    let header = bytes
        .get(4..4 + length)
        .ok_or("the header runs past the end of the file")?;
    Ok((header, &bytes[4 + length..]))
}

struct Reader<'a> {
    parts: &'a [Part],
    payload: &'a [u8],
}

impl Reader<'_> {
    fn raw(&self, name: &str, ty: &str, size: usize) -> Result<&[u8], String> {
        let part = self
            .parts
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| format!("the file has no part `{name}`"))?;
        if part.ty != ty {
            return Err(format!("part `{name}` is {}, expected {ty}", part.ty));
        }
        self.payload
            .get(part.offset..part.offset + part.count * size)
            .ok_or_else(|| format!("part `{name}` runs past the end of the file"))
    }

    fn u8s(&self, name: &str) -> Result<Vec<u8>, String> {
        Ok(self.raw(name, "u8", 1)?.to_vec())
    }

    fn i8s(&self, name: &str) -> Result<Vec<i8>, String> {
        Ok(self.raw(name, "i8", 1)?.iter().map(|b| *b as i8).collect())
    }

    fn u16s(&self, name: &str) -> Result<Vec<u16>, String> {
        Ok(self
            .raw(name, "u16", 2)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect())
    }

    fn i16s(&self, name: &str) -> Result<Vec<i16>, String> {
        Ok(self
            .raw(name, "i16", 2)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect())
    }

    fn f32s(&self, name: &str) -> Result<Vec<f32>, String> {
        Ok(self
            .raw(name, "f32", 4)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect())
    }
}

/// A skinned figure: a skeleton, and a mesh in its rest pose with a few
/// levels of detail that share one set of points.
#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    pub meta: PackMeta,
    pub skeleton: Skeleton,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// Linear colour per point, baked from the source texture.
    pub colors: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub bone_index: Vec<[u8; 4]>,
    pub bone_weight: Vec<[u8; 4]>,
    /// Triangle indices of each level of detail, finest first.
    pub lods: Vec<Vec<u32>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CharacterHeader {
    wurld: u32,
    kind: String,
    meta: PackMeta,
    joints: Vec<JointHeader>,
    /// Corners of the box that positions are quantised in.
    min: Vec3,
    max: Vec3,
    lods: usize,
    parts: Vec<Part>,
}

#[derive(Serialize, Deserialize)]
struct JointHeader {
    name: String,
    parent: Option<u32>,
    t: Vec3,
    q: Quat,
}

fn joints_header(skeleton: &Skeleton) -> Vec<JointHeader> {
    skeleton
        .joints
        .iter()
        .map(|j| JointHeader {
            name: j.name.clone(),
            parent: j.parent,
            t: j.rest.translation,
            q: j.rest.rotation,
        })
        .collect()
}

fn skeleton_of(joints: &[JointHeader]) -> Result<Skeleton, String> {
    for (i, joint) in joints.iter().enumerate() {
        if joint.parent.is_some_and(|p| p as usize >= i) {
            return Err(format!("joint `{}` comes before its parent", joint.name));
        }
    }
    Ok(Skeleton {
        joints: joints
            .iter()
            .map(|j| Joint {
                name: j.name.clone(),
                parent: j.parent,
                rest: Trs {
                    translation: j.t,
                    rotation: j.q.normalize(),
                    scale: Vec3::ONE,
                },
            })
            .collect(),
    })
}

/// sRGB byte to linear, with the deterministic maths.
fn to_linear(byte: u8) -> f32 {
    let c = byte as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        wurld_core::math::pow((c + 0.055) / 1.055, 2.4)
    }
}

fn to_srgb(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * wurld_core::math::pow(c, 1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

impl Character {
    /// Writes the `.wchar` bytes.
    pub fn encode(&self) -> Vec<u8> {
        let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for p in &self.positions {
            (min, max) = (min.min(*p), max.max(*p));
        }
        let size = (max - min).max(Vec3::splat(1e-6));
        let mut w = Writer::default();
        let quantised: Vec<u16> = self
            .positions
            .iter()
            .flat_map(|p| ((*p - min) / size * 65535.0).round().to_array())
            .map(|v| v as u16)
            .collect();
        w.u16s("position", &quantised);
        let normals: Vec<i8> = self
            .normals
            .iter()
            .flat_map(|n| (*n * 127.0).round().to_array())
            .map(|v| v as i8)
            .collect();
        w.i8s("normal", &normals);
        let colors: Vec<u8> = self.colors.iter().flat_map(|c| c.to_array().map(to_srgb)).collect();
        w.u8s("color", &colors);
        let uvs: Vec<u16> = self
            .uvs
            .iter()
            .flat_map(|uv| (uv.clamp(Vec2::ZERO, Vec2::ONE) * 65535.0).round().to_array())
            .map(|v| v as u16)
            .collect();
        w.u16s("uv", &uvs);
        w.u8s("bone_index", &self.bone_index.concat());
        w.u8s("bone_weight", &self.bone_weight.concat());
        for (i, lod) in self.lods.iter().enumerate() {
            let narrow: Vec<u16> = lod.iter().map(|&i| i as u16).collect();
            w.u16s(&format!("lod{i}"), &narrow);
        }
        let header = CharacterHeader {
            wurld: 1,
            kind: "character".into(),
            meta: self.meta.clone(),
            joints: joints_header(&self.skeleton),
            min,
            max,
            lods: self.lods.len(),
            parts: w.parts.clone(),
        };
        w.finish(&header)
    }

    /// Reads `.wchar` bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let (header, payload) = split(bytes)?;
        let header: CharacterHeader = serde_json::from_slice(header).map_err(|e| e.to_string())?;
        if header.kind != "character" {
            return Err(format!("this file holds {}, not a character", header.kind));
        }
        let r = Reader {
            parts: &header.parts,
            payload,
        };
        let size = header.max - header.min;
        let positions: Vec<Vec3> = r
            .u16s("position")?
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| header.min + Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 65535.0 * size)
            .collect();
        let n = positions.len();
        let normals: Vec<Vec3> = r
            .i8s("normal")?
            .as_chunks::<3>()
            .0
            .iter()
            .map(|v| Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32).normalize_or(Vec3::Y))
            .collect();
        let colors: Vec<Vec3> = r
            .u8s("color")?
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| Vec3::new(to_linear(c[0]), to_linear(c[1]), to_linear(c[2])))
            .collect();
        let uvs: Vec<Vec2> = r
            .u16s("uv")?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|v| Vec2::new(v[0] as f32, v[1] as f32) / 65535.0)
            .collect();
        let quads = |bytes: Vec<u8>| -> Vec<[u8; 4]> {
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| [b[0], b[1], b[2], b[3]])
                .collect()
        };
        let (bone_index, bone_weight) = (quads(r.u8s("bone_index")?), quads(r.u8s("bone_weight")?));
        let mut lods = Vec::new();
        for i in 0..header.lods {
            let lod: Vec<u32> = r.u16s(&format!("lod{i}"))?.iter().map(|&i| i as u32).collect();
            if !lod.len().is_multiple_of(3) || lod.iter().any(|&i| i as usize >= n) {
                return Err(format!("level of detail {i} has bad triangle indices"));
            }
            lods.push(lod);
        }
        let skeleton = skeleton_of(&header.joints)?;
        if [
            normals.len(),
            colors.len(),
            uvs.len(),
            bone_index.len(),
            bone_weight.len(),
        ] != [n; 5]
        {
            return Err("the mesh parts do not have one value per point".into());
        }
        if bone_index
            .iter()
            .flatten()
            .any(|&b| b as usize >= skeleton.joints.len().max(1))
        {
            return Err("a point is bound to a joint the skeleton does not have".into());
        }
        Ok(Self {
            meta: header.meta,
            skeleton,
            positions,
            normals,
            colors,
            uvs,
            bone_index,
            bone_weight,
            lods,
        })
    }

    /// The mesh at a level of detail (0 is finest; higher levels clamp to the
    /// coarsest) as triangles in the rest pose, with `N`, `Cd`, `uv`,
    /// `bone_index` and `bone_weight` on points and a matte material named
    /// after the character.
    pub fn geometry(&self, lod: usize) -> Geometry {
        let mut geo = Geometry::new();
        let Some(triangles) = self.lods.get(lod.min(self.lods.len().saturating_sub(1))) else {
            return geo;
        };
        // Coarser levels use fewer of the points: keep only those.
        let mut remap = vec![u32::MAX; self.positions.len()];
        let mut used = Vec::new();
        for &i in triangles {
            if remap[i as usize] == u32::MAX {
                remap[i as usize] = used.len() as u32;
                used.push(i as usize);
            }
        }
        geo.add_points(used.iter().map(|&i| self.positions[i]));
        for t in triangles.as_chunks::<3>().0 {
            geo.add_polygon(&[remap[t[0] as usize], remap[t[1] as usize], remap[t[2] as usize]]);
        }
        let quad = |v: [u8; 4], scale: f32| Vec4::new(v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32) * scale;
        let points = geo.points_mut();
        let set = "one value per point";
        points
            .set(names::N, used.iter().map(|&i| self.normals[i]).collect())
            .expect(set);
        points
            .set(names::CD, used.iter().map(|&i| self.colors[i]).collect())
            .expect(set);
        points
            .set(names::UV, used.iter().map(|&i| self.uvs[i]).collect())
            .expect(set);
        points
            .set(
                BONE_INDEX,
                used.iter().map(|&i| quad(self.bone_index[i], 1.0)).collect(),
            )
            .expect(set);
        points
            .set(
                BONE_WEIGHT,
                used.iter().map(|&i| quad(self.bone_weight[i], 1.0 / 255.0)).collect(),
            )
            .expect(set);
        let material = format!("character/{}", self.meta.id);
        geo.prims_mut().set_constant_str(names::MATERIAL, &material);
        geo.materials.insert(
            material.clone(),
            Arc::new(Material {
                name: material,
                base_color: Vec3::ONE,
                roughness: 0.75,
                ..Default::default()
            }),
        );
        geo
    }
}

/// Separate the undyed body from clothing on a Rocketbox mesh from
/// [`Character::geometry`]. Run once after dyeing and before attaching trim
/// or posing. Leave custom meshes with other materials or corners alone.
pub fn shade_rocketbox(geo: &mut Geometry, original: &[Vec3], fabric: Arc<Material>) {
    let Some(dyed) = geo.points().get::<Vec3>(names::CD) else {
        return;
    };
    if dyed.len() != original.len()
        || geo.materials.len() != 1
        || !geo.materials.keys().any(|k| k.starts_with("character/rocketbox/"))
        || !geo.instances.is_empty()
        || geo.attribs(AttribClass::Vertex).names().next().is_some()
        || !geo.prims().names().eq([names::MATERIAL])
    {
        return;
    }
    // Dyeing copies uncovered samples exactly. This includes the original
    // facial detail and distinguishes a gloved hand without a skin-tone test.
    let bare: Vec<_> = original.iter().zip(dyed).map(|(a, b)| a == b).collect();
    let mut out = Geometry::new();
    *out.points_mut() = geo.points().clone();
    *out.attribs_mut(AttribClass::Detail) = geo.attribs(AttribClass::Detail).clone();
    // Keep the point stream and winding intact. Two stable runs let the
    // actor batch draw the clothes and any following fabric trim together.
    let mut covered = Vec::new();
    for i in 0..geo.num_prims() {
        let tri = geo.prim_points(i);
        if geo.prim_kind(i) != PrimKind::Polygon || tri.len() != 3 {
            return;
        }
        if tri.iter().filter(|&&p| bare[p as usize]).count() >= 2 {
            out.add_polygon(tri);
        } else {
            covered.push(i);
        }
    }
    let skin = Material {
        // The atlas reaches 0.74 linear red on a hand in the sports kit.
        // Attenuate through the material, keeping the baked detail in Cd.
        base_color: Vec3::new(0.60, 0.51, 0.45),
        roughness: 0.55,
        ior: 1.42,
        scatter_radius: Vec3::new(0.0024, 0.0010, 0.0006),
        ..Material::named("rocketbox/skin")
    };
    let mut materials = StrColumn::constant(out.num_prims(), &skin.name);
    for i in covered {
        out.add_polygon(geo.prim_points(i));
        materials.push(&fabric.name);
    }
    out.prims_mut()
        .insert(names::MATERIAL, materials.into_column())
        .expect("one material per triangle");
    out.materials.insert(skin.name.clone(), Arc::new(skin));
    out.materials.insert(fabric.name.clone(), fabric);
    *geo = out;
}

/// Clips that share a skeleton's joint names.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipSet {
    pub meta: PackMeta,
    pub clips: Vec<Clip>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClipSetHeader {
    wurld: u32,
    kind: String,
    meta: PackMeta,
    clips: Vec<ClipHeader>,
    parts: Vec<Part>,
}

#[derive(Serialize, Deserialize)]
struct ClipHeader {
    name: String,
    duration: f32,
    looped: bool,
    /// Names of the animated joints, in the order of the tracks.
    joints: Vec<String>,
    /// For each joint, whether it has translation keys.
    moves: Vec<bool>,
    keys: usize,
}

impl ClipSet {
    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.name == name)
    }

    /// Writes the `.wclips` bytes. Every track of a clip must share one list
    /// of key times, evenly spaced from 0 to the duration, as baked clips do.
    /// Scale keys are not stored.
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let mut w = Writer::default();
        let mut headers = Vec::new();
        for (index, clip) in self.clips.iter().enumerate() {
            let keys = clip.tracks.first().map_or(0, |t| t.times.len());
            let (mut rotations, mut translations) = (Vec::new(), Vec::new());
            for track in &clip.tracks {
                if track.times.len() != keys || track.rotations.len() != keys {
                    return Err(format!(
                        "clip `{}`: track `{}` does not share the clip's keys; bake it first",
                        clip.name, track.joint
                    ));
                }
                rotations.extend(
                    track
                        .rotations
                        .iter()
                        .flat_map(|q| q.to_array())
                        .map(|v| (v * 32767.0).round() as i16),
                );
                translations.extend(track.translations.iter().flat_map(|t| t.to_array()));
            }
            w.i16s(&format!("rotation{index}"), &rotations);
            w.f32s(&format!("translation{index}"), &translations);
            headers.push(ClipHeader {
                name: clip.name.clone(),
                duration: clip.duration,
                looped: clip.looped,
                joints: clip.tracks.iter().map(|t| t.joint.clone()).collect(),
                moves: clip.tracks.iter().map(|t| !t.translations.is_empty()).collect(),
                keys,
            });
        }
        let header = ClipSetHeader {
            wurld: 1,
            kind: "clips".into(),
            meta: self.meta.clone(),
            clips: headers,
            parts: w.parts.clone(),
        };
        Ok(w.finish(&header))
    }

    /// Reads `.wclips` bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let (header, payload) = split(bytes)?;
        let header: ClipSetHeader = serde_json::from_slice(header).map_err(|e| e.to_string())?;
        if header.kind != "clips" {
            return Err(format!("this file holds {}, not clips", header.kind));
        }
        let r = Reader {
            parts: &header.parts,
            payload,
        };
        let mut clips = Vec::new();
        for (index, h) in header.clips.iter().enumerate() {
            let rotations = r.i16s(&format!("rotation{index}"))?;
            let translations = r.f32s(&format!("translation{index}"))?;
            let moving = h.moves.iter().filter(|m| **m).count();
            if rotations.len() != h.joints.len() * h.keys * 4
                || translations.len() != moving * h.keys * 3
                || h.moves.len() != h.joints.len()
            {
                return Err(format!("clip `{}` has the wrong amount of key data", h.name));
            }
            let times: Vec<f32> = (0..h.keys)
                .map(|k| {
                    if h.keys > 1 {
                        h.duration * k as f32 / (h.keys - 1) as f32
                    } else {
                        0.0
                    }
                })
                .collect();
            let mut moved = 0;
            let tracks = h
                .joints
                .iter()
                .enumerate()
                .map(|(j, joint)| {
                    let rotations = rotations[j * h.keys * 4..(j + 1) * h.keys * 4]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|q| Quat::from_xyzw(q[0] as f32, q[1] as f32, q[2] as f32, q[3] as f32).normalize())
                        .collect();
                    let translations = if h.moves[j] {
                        moved += 1;
                        translations[(moved - 1) * h.keys * 3..moved * h.keys * 3]
                            .as_chunks::<3>()
                            .0
                            .iter()
                            .map(|t| Vec3::new(t[0], t[1], t[2]))
                            .collect()
                    } else {
                        Vec::new()
                    };
                    Track {
                        joint: joint.clone(),
                        times: times.clone(),
                        translations,
                        rotations,
                        scales: Vec::new(),
                    }
                })
                .collect();
            clips.push(Clip {
                name: h.name.clone(),
                duration: h.duration,
                looped: h.looped,
                tracks,
            });
        }
        Ok(Self {
            meta: header.meta,
            clips,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::sample_clip;
    use crate::procedural::{WalkSettings, humanoid, mannequin, walk_clip};

    fn sample_character() -> Character {
        let skeleton = humanoid(1.7);
        let mut body = mannequin(
            &skeleton,
            6,
            [Vec3::new(0.8, 0.6, 0.5), Vec3::X, Vec3::Z, Vec3::splat(0.05)],
        );
        body.triangulate();
        let points = body.points();
        let quad = |v: &Vec4, scale: f32| (*v * scale).to_array().map(|x| x.round() as u8);
        Character {
            meta: PackMeta {
                id: "test/figure".into(),
                name: "Figure".into(),
                licence: "CC0-1.0".into(),
                ..Default::default()
            },
            positions: body.positions().to_vec(),
            normals: points.get::<Vec3>(names::N).unwrap().to_vec(),
            colors: points.get::<Vec3>(names::CD).unwrap().to_vec(),
            uvs: vec![Vec2::new(0.25, 0.75); body.num_points()],
            bone_index: points
                .get::<Vec4>(BONE_INDEX)
                .unwrap()
                .iter()
                .map(|v| quad(v, 1.0))
                .collect(),
            bone_weight: points
                .get::<Vec4>(BONE_WEIGHT)
                .unwrap()
                .iter()
                .map(|v| quad(v, 255.0))
                .collect(),
            lods: vec![
                body.vertex_points().to_vec(),
                body.vertex_points()[..body.num_vertices() / 6 * 3].to_vec(),
            ],
            skeleton,
        }
    }

    #[test]
    fn characters_survive_the_file() {
        let character = sample_character();
        let bytes = character.encode();
        assert_eq!(bytes.len() % 2, 0);
        let back = Character::decode(&bytes).unwrap();
        assert_eq!(back.meta, character.meta);
        assert_eq!(back.skeleton, character.skeleton);
        assert_eq!(
            (back.lods.clone(), back.bone_index.clone()),
            (character.lods.clone(), character.bone_index.clone())
        );
        for (a, b) in character.positions.iter().zip(&back.positions) {
            assert!(
                (*a - *b).length() < 1e-4,
                "positions are quantised to a fraction of a millimetre"
            );
        }
        for (a, b) in character.colors.iter().zip(&back.colors) {
            assert!((*a - *b).length() < 0.02);
        }
        assert!((back.uvs[0] - Vec2::new(0.25, 0.75)).length() < 1e-4);

        let fine = back.geometry(0);
        fine.validate().unwrap();
        assert_eq!(fine.num_prims(), character.lods[0].len() / 3);
        assert!(fine.materials.contains_key("character/test/figure"));
        let coarse = back.geometry(7);
        coarse.validate().unwrap();
        assert!(coarse.num_points() < fine.num_points() && coarse.num_prims() == character.lods[1].len() / 3);
        assert!(
            coarse
                .points()
                .get::<Vec4>(BONE_WEIGHT)
                .unwrap()
                .iter()
                .all(|w| (w.x - 1.0).abs() < 1e-6)
        );
    }

    #[cfg(feature = "samples")]
    #[test]
    fn dressing_keeps_the_point_stream_and_triangle_winding_at_each_lod() {
        let figure = crate::library::character("rocketbox/male-adult-01").unwrap();
        for lod in 0..figure.lods.len() {
            let source = figure.geometry(lod);
            let mut dyed = source.clone();
            for (p, colour) in source
                .positions()
                .iter()
                .zip(dyed.points_mut().get_mut::<Vec3>(names::CD).unwrap())
            {
                if p.y < 1.0 {
                    *colour = Vec3::Y;
                }
            }
            let before = dyed.clone();
            let original = source.points().get::<Vec3>(names::CD).unwrap();
            shade_rocketbox(&mut dyed, original, Arc::new(Material::named("cloth")));
            dyed.validate().unwrap();
            assert_eq!(dyed.points(), before.points());
            let triangles = |g: &Geometry| {
                let mut faces = g.vertex_points().as_chunks::<3>().0.to_vec();
                faces.sort_unstable();
                faces
            };
            assert_eq!(triangles(&dyed), triangles(&source));
            let mut runs: Vec<_> = dyed.prims().strings(names::MATERIAL).unwrap().iter().collect();
            runs.dedup();
            assert_eq!(runs, ["rocketbox/skin", "cloth"]);
        }
    }

    #[test]
    fn clips_survive_the_file() {
        let skeleton = humanoid(1.7);
        let walk = walk_clip(&skeleton, &WalkSettings::default());
        let set = ClipSet {
            meta: PackMeta {
                id: "test/moves".into(),
                name: "Moves".into(),
                licence: "CC0-1.0".into(),
                ..Default::default()
            },
            clips: vec![walk.clone()],
        };
        let back = ClipSet::decode(&set.encode().unwrap()).unwrap();
        let clip = back.clip("walk").unwrap();
        assert_eq!(
            (clip.duration, clip.looped, clip.tracks.len()),
            (walk.duration, true, walk.tracks.len())
        );
        assert!(back.clip("run").is_none());
        for time in [0.0, 0.31, 0.9] {
            let (a, b) = (sample_clip(&walk, &skeleton, time), sample_clip(clip, &skeleton, time));
            for (x, y) in a.local.iter().zip(&b.local) {
                assert!(x.rotation.angle_between(y.rotation) < 2e-3);
                assert!((x.translation - y.translation).length() < 1e-5);
            }
        }
    }

    #[test]
    fn broken_files_are_errors() {
        assert!(Character::decode(&[1, 2]).unwrap_err().contains("too short"));
        assert!(
            Character::decode(&[200, 0, 0, 0, 1])
                .unwrap_err()
                .contains("past the end")
        );
        let clips = ClipSet {
            meta: PackMeta::default(),
            clips: Vec::new(),
        }
        .encode()
        .unwrap();
        assert!(Character::decode(&clips).is_err());
        let mut short = sample_character().encode();
        short.truncate(short.len() - 100);
        assert!(Character::decode(&short).unwrap_err().contains("past the end"));
    }
}
