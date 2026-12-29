//! Reading the packed files of the legacy renderer.
//!
//! - `legacy/public/people/<Name>.bin`: a Microsoft Rocketbox avatar as packed
//!   by `legacy/figures/make.mjs`: quantised mesh, three levels of detail,
//!   skin weights and the rest pose of 34 joints.
//! - `legacy/public/people/male.bin` and `female.bin`: the joint names, the
//!   hierarchy and the recorded clips (rotations per joint, hip positions).
//! - `legacy/src/engine/players/captures.json`: golf strokes as joint
//!   *targets* (hips, chest, head, feet, wrists, elbows, club) rather than
//!   joint rotations. [`golf_clip`] solves them onto a skeleton.
//!
//! The converter `cargo run -p wurld-anim --example convert_legacy` turns
//! these into the `.wchar` and `.wclips` files of the library.

use crate::clip::bake;
use crate::ik::solve_limb;
use crate::pack::{Character, PackMeta, split};
use crate::pose::{nlerp, rest_pose, set_world_rotation, world_transforms};
use crate::procedural::Figure;
use serde::Deserialize;
use std::collections::BTreeMap;
use wurld_core::{Clip, Joint, Quat, Skeleton, Track, Trs, Vec2, Vec3};

#[derive(Deserialize)]
struct LegacyPart {
    k: String,
    at: usize,
    n: usize,
    t: String,
}

fn part<'a>(parts: &[LegacyPart], payload: &'a [u8], key: &str, ty: &str, size: usize) -> Result<&'a [u8], String> {
    let part = parts
        .iter()
        .find(|p| p.k == key)
        .ok_or_else(|| format!("the legacy file has no part `{key}`"))?;
    if part.t != ty {
        return Err(format!("legacy part `{key}` is {}, expected {ty}", part.t));
    }
    payload
        .get(part.at..part.at + part.n * size)
        .ok_or_else(|| format!("legacy part `{key}` runs past the end of the file"))
}

fn u16s(bytes: &[u8]) -> Vec<u16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect()
}

/// The joint names and parents shared by every legacy figure, and the clips
/// recorded for them.
#[derive(Clone, Debug, PartialEq)]
pub struct LegacyMoves {
    pub bones: Vec<String>,
    /// Parent of each bone; -1 for the root.
    pub parents: Vec<i32>,
    pub clips: Vec<Clip>,
}

#[derive(Deserialize)]
struct MovesHeader {
    bones: Vec<String>,
    up: Vec<i32>,
    clips: Vec<MovesClip>,
    parts: Vec<LegacyPart>,
}

#[derive(Deserialize)]
struct MovesClip {
    name: String,
    at: usize,
    n: usize,
    long: f32,
    speed: f32,
}

/// Reads `male.bin` or `female.bin`. The legacy clips are recorded on the
/// spot and loop from their last frame to their first; here each gets a
/// closing key, and clips with a walking speed get root motion along +Z, so
/// they behave like every other WURLD clip.
pub fn read_moves(bytes: &[u8]) -> Result<LegacyMoves, String> {
    let (header, payload) = split(bytes)?;
    let header: MovesHeader = serde_json::from_slice(header).map_err(|e| e.to_string())?;
    let joints = header.bones.len();
    let rot = part(&header.parts, payload, "rot", "Int16Array", 2)?;
    let hip = part(&header.parts, payload, "hip", "Float32Array", 4)?;
    let rotation = |frame: usize, joint: usize| {
        let at = (frame * joints + joint) * 8;
        let v = |k: usize| i16::from_le_bytes([rot[at + k * 2], rot[at + k * 2 + 1]]) as f32;
        Quat::from_xyzw(v(0), v(1), v(2), v(3)).normalize()
    };
    let hips = |frame: usize| {
        let v = |k: usize| {
            let at = (frame * 3 + k) * 4;
            f32::from_le_bytes([hip[at], hip[at + 1], hip[at + 2], hip[at + 3]])
        };
        Vec3::new(v(0), v(1), v(2))
    };
    let mut clips = Vec::new();
    for clip in &header.clips {
        if (clip.at + clip.n) * joints * 8 > rot.len() || (clip.at + clip.n) * 12 > hip.len() || clip.n == 0 {
            return Err(format!("legacy clip `{}` runs past the recorded frames", clip.name));
        }
        // Frame n is frame 0 again.
        let frames: Vec<usize> = (0..=clip.n).map(|k| clip.at + k % clip.n).collect();
        let times: Vec<f32> = (0..=clip.n).map(|k| clip.long * k as f32 / clip.n as f32).collect();
        let tracks = (0..joints)
            .map(|j| Track {
                joint: header.bones[j].clone(),
                times: times.clone(),
                translations: if j == 0 {
                    frames
                        .iter()
                        .zip(&times)
                        .map(|(&f, &t)| hips(f) + Vec3::Z * clip.speed * t)
                        .collect()
                } else {
                    Vec::new()
                },
                rotations: {
                    // Keep neighbouring keys on the same side of the sphere.
                    let mut out: Vec<Quat> = Vec::with_capacity(frames.len());
                    for &f in &frames {
                        let q = rotation(f, j);
                        out.push(match out.last() {
                            Some(last) if last.dot(q) < 0.0 => -q,
                            _ => q,
                        });
                    }
                    out
                },
                scales: Vec::new(),
            })
            .collect();
        clips.push(Clip {
            name: clip.name.clone(),
            duration: clip.long,
            looped: true,
            tracks,
        });
    }
    Ok(LegacyMoves {
        bones: header.bones,
        parents: header.up,
        clips,
    })
}

#[derive(Deserialize)]
struct PersonHeader {
    lo: Vec3,
    hi: Vec3,
    rest: Vec<PersonJoint>,
    parts: Vec<LegacyPart>,
}

#[derive(Deserialize)]
struct PersonJoint {
    t: Vec3,
    q: Quat,
}

/// An RGB image, eight bits per channel, rows from the top: the texture of a
/// legacy figure, decoded by the caller.
pub struct Texture<'a> {
    pub width: usize,
    pub height: usize,
    pub rgb: &'a [u8],
}

impl Texture<'_> {
    /// The average colour (still sRGB bytes) of a small square around a uv.
    fn sample(&self, uv: Vec2, radius: usize) -> [u8; 3] {
        let (x, y) = (
            (uv.x * self.width as f32) as isize,
            (uv.y * self.height as f32) as isize,
        );
        let mut sum = [0u32; 3];
        let mut count = 0;
        let r = radius as isize;
        for dy in -r..=r {
            for dx in -r..=r {
                let (px, py) = (
                    (x + dx).clamp(0, self.width as isize - 1) as usize,
                    (y + dy).clamp(0, self.height as isize - 1) as usize,
                );
                let at = (py * self.width + px) * 3;
                for (s, c) in sum.iter_mut().zip(&self.rgb[at..at + 3]) {
                    *s += *c as u32;
                }
                count += 1;
            }
        }
        sum.map(|s| (s / count) as u8)
    }
}

/// Reads a legacy figure. `moves` supplies the joint names and parents. The
/// texture, if given, is baked into a colour per point; without one the
/// figure is grey.
pub fn read_person(
    bytes: &[u8],
    moves: &LegacyMoves,
    texture: Option<&Texture>,
    meta: PackMeta,
) -> Result<Character, String> {
    let (header, payload) = split(bytes)?;
    let header: PersonHeader = serde_json::from_slice(header).map_err(|e| e.to_string())?;
    if header.rest.len() != moves.bones.len() {
        return Err(format!(
            "the figure has {} joints but the moves name {}",
            header.rest.len(),
            moves.bones.len()
        ));
    }
    let skeleton = Skeleton {
        joints: header
            .rest
            .iter()
            .enumerate()
            .map(|(i, j)| Joint {
                name: moves.bones[i].clone(),
                parent: u32::try_from(moves.parents[i]).ok(),
                rest: Trs {
                    translation: j.t,
                    rotation: j.q.normalize(),
                    scale: Vec3::ONE,
                },
            })
            .collect(),
    };
    let size = header.hi - header.lo;
    let positions: Vec<Vec3> = u16s(part(&header.parts, payload, "pos", "Uint16Array", 2)?)
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| header.lo + Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 65535.0 * size)
        .collect();
    let normals = part(&header.parts, payload, "nor", "Int8Array", 1)?
        .as_chunks::<3>()
        .0
        .iter()
        .map(|n| Vec3::new(n[0] as i8 as f32, n[1] as i8 as f32, n[2] as i8 as f32).normalize_or(Vec3::Y))
        .collect();
    let uvs: Vec<Vec2> = u16s(part(&header.parts, payload, "uv", "Uint16Array", 2)?)
        .as_chunks::<2>()
        .0
        .iter()
        .map(|v| Vec2::new(v[0] as f32, v[1] as f32) / 65535.0)
        .collect();
    let quads = |key: &str| -> Result<Vec<[u8; 4]>, String> {
        Ok(part(&header.parts, payload, key, "Uint8Array", 1)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| [b[0], b[1], b[2], b[3]])
            .collect())
    };
    let to_linear = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            wurld_core::math::pow((c + 0.055) / 1.055, 2.4)
        }
    };
    let colors = uvs
        .iter()
        .map(|uv| match texture {
            Some(texture) => Vec3::from_array(texture.sample(*uv, 3).map(to_linear)),
            None => Vec3::splat(0.5),
        })
        .collect();
    let mut lods = Vec::new();
    for key in ["tri0", "tri1", "tri2"] {
        lods.push(
            u16s(part(&header.parts, payload, key, "Uint16Array", 2)?)
                .iter()
                .map(|&i| i as u32)
                .collect(),
        );
    }
    Ok(Character {
        meta,
        skeleton,
        positions,
        normals,
        colors,
        uvs,
        bone_index: quads("bone")?,
        bone_weight: quads("weight")?,
        lods,
    })
}

/// A recorded golf stroke: 53 numbers per sample, in the golfer's own frame
/// (X to their left along the line of play, Y up, Z towards the ball).
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    /// Samples per second.
    pub hz: f32,
    /// The sample at which the club meets the ball.
    pub impact: usize,
    pub samples: Vec<[f32; 53]>,
}

#[derive(Deserialize)]
struct TakeJson {
    hz: f32,
    count: usize,
    impact: usize,
    data: String,
}

fn base64(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut have) = (0u32, 0);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' => continue,
            _ => return Err("the take's data is not base64".into()),
        };
        bits = (bits << 6) | v as u32;
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
        }
    }
    Ok(out)
}

/// Reads `captures.json` (or `round.json`): takes by name.
pub fn read_takes(json: &str) -> Result<BTreeMap<String, Take>, String> {
    let raw: BTreeMap<String, TakeJson> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut takes = BTreeMap::new();
    for (name, take) in raw {
        let bytes = base64(&take.data)?;
        if bytes.len() != take.count * 53 * 2 {
            return Err(format!(
                "take `{name}` holds {} bytes, expected {}",
                bytes.len(),
                take.count * 106
            ));
        }
        let samples = bytes
            .as_chunks::<106>()
            .0
            .iter()
            .map(|sample| {
                let mut out = [0.0; 53];
                for (v, b) in out.iter_mut().zip(sample.as_chunks::<2>().0) {
                    *v = i16::from_le_bytes([b[0], b[1]]) as f32 / 8192.0;
                }
                out
            })
            .collect();
        takes.insert(
            name,
            Take {
                hz: take.hz,
                impact: take.impact,
                samples,
            },
        );
    }
    Ok(takes)
}

/// The name of the track that carries the golf club: its translation is the
/// grip in the golfer's frame and its rotation turns +Y along the shaft,
/// towards the head.
pub const CLUB_TRACK: &str = "Club";

impl Take {
    pub fn duration(&self) -> f32 {
        self.samples.len().saturating_sub(1) as f32 / self.hz
    }

    /// Seconds from the start of the take to the strike.
    pub fn impact_time(&self) -> f32 {
        self.impact as f32 / self.hz
    }

    fn at(&self, time: f32) -> [f32; 53] {
        let n = (time * self.hz).clamp(0.0, self.samples.len().saturating_sub(1) as f32);
        let i = (n as usize).min(self.samples.len().saturating_sub(2));
        let u = n - i as f32;
        let (a, b) = (&self.samples[i], &self.samples[(i + 1).min(self.samples.len() - 1)]);
        std::array::from_fn(|k| a[k] + (b[k] - a[k]) * u)
    }
}

/// Solves a golf take onto a humanoid skeleton and bakes it as a clip at
/// `fps` keys per second. The hips, spine and head take the recorded
/// rotations; the legs are solved to the recorded ankles; both hands are
/// solved onto the grip of the club, with the recorded elbows as poles. The
/// clip also carries the track [`CLUB_TRACK`] for the club itself.
pub fn golf_clip(take: &Take, skeleton: &Skeleton, name: &str, fps: f32) -> Result<Clip, String> {
    let figure = Figure::new(skeleton)?;
    let roles = &figure.roles;
    let (rest_p, rest_r) = (&figure.rest_positions, &figure.rest_rotations);
    let hips = roles["hips"];
    let floor = figure.floor();
    let vec = |s: &[f32; 53], at: usize| Vec3::new(s[at], s[at + 1], s[at + 2]);
    let quat = |s: &[f32; 53], at: usize| Quat::from_xyzw(s[at], s[at + 1], s[at + 2], s[at + 3]).normalize();
    let mut club_keys = Vec::new();
    let mut clip = bake(skeleton, name, take.duration(), false, fps, |time| {
        let s = take.at(time);
        let (q_hips, q_chest, q_head) = (quat(&s, 3), quat(&s, 7), quat(&s, 11));
        // Recorded rotations are of the whole body part in the golfer's
        // frame; a joint's world rotation is that times its rest rotation.
        let mut absolute: BTreeMap<usize, Quat> = BTreeMap::new();
        for (role, q) in [
            ("hips", q_hips),
            ("spine", q_hips),
            ("spine1", nlerp(q_hips, q_chest, 0.626)),
            ("spine2", nlerp(q_hips, q_chest, 0.894)),
            ("neck", q_chest),
            ("head", q_head),
        ] {
            if let Some(&joint) = roles.get(role) {
                absolute.insert(joint, q);
            }
        }
        let mut pose = rest_pose(skeleton);
        let n = skeleton.joints.len();
        let (mut delta, mut world): (Vec<Quat>, Vec<Quat>) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for (i, joint) in skeleton.joints.iter().enumerate() {
            let parent = joint.parent.map(|p| p as usize);
            let d = absolute
                .get(&i)
                .copied()
                .unwrap_or_else(|| parent.map_or(Quat::IDENTITY, |p| delta[p]));
            let w = (d * rest_r[i]).normalize();
            pose.local[i].rotation = match parent {
                Some(p) => (world[p].inverse() * w).normalize(),
                None => w,
            };
            delta.push(d);
            world.push(w);
        }
        pose.local[hips].translation += vec(&s, 0);
        // Arms down from the T-pose before solving, so elbows bend the right way.
        for (side, x) in [("l", 1.0f32), ("r", -1.0)] {
            if let Some(&upper) = roles.get(format!("{side}_upper_arm").as_str()) {
                let (_, mut rotations) = world_transforms(skeleton, &pose);
                let hung = (delta[upper] * Quat::from_rotation_z(-1.2 * x) * rest_r[upper]).normalize();
                set_world_rotation(skeleton, &mut pose, &mut rotations, upper, hung);
            }
        }
        // Feet: ankle x and z, yaw, pitch, heel lift, and where the knee is.
        for (side, at) in [("l", 15), ("r", 22)] {
            let foot = roles[format!("{side}_foot").as_str()];
            let ankle = rest_p[foot].y - floor;
            let target = Vec3::new(s[at], floor + ankle + 0.7 * s[at + 4].max(0.0), s[at + 1]);
            let knee = Vec3::new(target.x + s[at + 5], rest_p[hips].y * 0.5, target.z + s[at + 6] + 0.4);
            solve_limb(skeleton, &mut pose, foot, target, Some(knee), 1.0);
            let (_, mut rotations) = world_transforms(skeleton, &pose);
            let turned = Quat::from_rotation_y(s[at + 2]) * Quat::from_rotation_x(s[at + 3]) * rest_r[foot];
            set_world_rotation(skeleton, &mut pose, &mut rotations, foot, turned.normalize());
            if let Some(&toe) = roles.get(format!("{side}_toe").as_str()) {
                let flat = Quat::from_rotation_y(s[at + 2]) * rest_r[toe];
                set_world_rotation(skeleton, &mut pose, &mut rotations, toe, flat.normalize());
            }
        }
        // Hands: both on the grip, the lead (left) hand nearer the butt.
        let (grip, shaft) = (vec(&s, 35), vec(&s, 38).normalize_or(Vec3::NEG_Y));
        for (side, along, elbow, wrist) in [("l", -0.045, 29, 41), ("r", 0.045, 32, 44)] {
            if let Some(&hand) = roles.get(format!("{side}_hand").as_str()) {
                let rest_local = skeleton.joints[hand].rest.rotation;
                // The hand joint is the wrist: a palm's length from the grip,
                // on the side where the wrist was recorded.
                let hold = grip + shaft * along;
                let target = hold + (vec(&s, wrist) - hold).normalize_or(Vec3::Y) * 0.08;
                solve_limb(skeleton, &mut pose, hand, target, Some(vec(&s, elbow)), 1.0);
                // The hand follows the forearm rather than staying level.
                pose.local[hand].rotation = rest_local;
            }
        }
        club_keys.push((time, grip, Quat::from_rotation_arc(Vec3::Y, shaft)));
        pose
    });
    let mut rotations: Vec<Quat> = Vec::with_capacity(club_keys.len());
    for (_, _, q) in &club_keys {
        rotations.push(match rotations.last() {
            Some(last) if last.dot(*q) < 0.0 => -*q,
            _ => *q,
        });
    }
    clip.tracks.push(Track {
        joint: CLUB_TRACK.to_owned(),
        times: club_keys.iter().map(|k| k.0).collect(),
        translations: club_keys.iter().map(|k| k.1).collect(),
        rotations,
        scales: Vec::new(),
    });
    Ok(clip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::sample_clip;
    use crate::procedural::humanoid;

    #[test]
    fn base64_decodes() {
        assert_eq!(base64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64("AAEC").unwrap(), [0, 1, 2]);
        assert!(base64("a?").is_err());
    }

    /// A take in which nothing moves: standing at address.
    fn still_take() -> Take {
        let mut s = [0.0; 53];
        for at in [3, 7, 11] {
            s[at + 3] = 1.0;
        }
        (s[15], s[22]) = (0.2, -0.2);
        s[35..38].copy_from_slice(&[0.0, 1.05, 0.35]);
        s[41..44].copy_from_slice(&[0.05, 1.12, 0.3]);
        s[44..47].copy_from_slice(&[-0.05, 1.12, 0.3]);
        s[38..41].copy_from_slice(&[0.0, -0.76, 0.65]);
        s[29..32].copy_from_slice(&[0.3, 1.1, 0.1]);
        s[32..35].copy_from_slice(&[-0.3, 1.1, 0.1]);
        Take {
            hz: 60.0,
            impact: 30,
            samples: vec![s; 61],
        }
    }

    #[test]
    fn golf_takes_solve_onto_a_skeleton() {
        let take = still_take();
        assert_eq!((take.duration(), take.impact_time()), (1.0, 0.5));
        let skeleton = humanoid(1.8);
        let clip = golf_clip(&take, &skeleton, "address", 30.0).unwrap();
        assert_eq!((clip.duration, clip.looped), (1.0, false));
        let pose = sample_clip(&clip, &skeleton, 0.5);
        let (p, _) = world_transforms(&skeleton, &pose);
        let at = |name: &str| p[skeleton.joint_index(name).unwrap()];
        // Feet where the take puts them, hands together on the grip.
        assert!((at("l_foot").x - 0.2).abs() < 0.01 && (at("r_foot").x + 0.2).abs() < 0.01);
        assert!((at("l_foot").y - 0.072).abs() < 0.01);
        let grip = Vec3::new(0.0, 1.05, 0.35);
        assert!(at("l_hand").distance(grip) < 0.14 && at("r_hand").distance(grip) < 0.14);
        assert!(at("l_hand").distance(at("r_hand")) < 0.15, "the hands meet");
        assert!(
            at("l_forearm").x > 0.1 && at("r_forearm").x < -0.1,
            "elbows point outwards"
        );
        // The club rides along as its own track.
        let club = clip.tracks.iter().find(|t| t.joint == CLUB_TRACK).unwrap();
        assert_eq!(club.translations[0], grip);
        assert!((club.rotations[0] * Vec3::Y - Vec3::new(0.0, -0.76, 0.65).normalize()).length() < 1e-4);
        assert!(golf_clip(&take, &crate::pose::tests::arm(), "x", 30.0).is_err());
    }
}
