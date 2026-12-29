//! Reading and writing BVH motion capture files.
//!
//! BVH is the common text format for skeletal motion: a hierarchy of joints
//! with offsets, then one line of channel values per frame. Rotations are in
//! degrees, as Euler angles in the order the channels are listed. Offsets are
//! in whatever unit the author chose, often centimetres or inches: pass a
//! `scale` to get metres.

use crate::pose::{rest_pose, sample_clip, world_transforms};
use std::fmt::Write;
use wurld_core::{Clip, Joint, Quat, Skeleton, Track, Trs, Vec3};

/// What a BVH file holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Bvh {
    /// Joints rest unrotated at their offsets. End sites become joints named
    /// `<parent>_end`, so the last bone of each chain has a length.
    pub skeleton: Skeleton,
    pub clip: Clip,
}

#[derive(Clone, Copy, PartialEq)]
enum Channel {
    Position(usize),
    Rotation(usize),
}

/// Parses BVH text. Offsets and positions are multiplied by `scale`.
pub fn parse(text: &str, name: &str, scale: f32) -> Result<Bvh, String> {
    let mut tokens = text.split_whitespace().peekable();
    let mut next = |what: &str| {
        tokens
            .next()
            .ok_or_else(|| format!("the BVH ends where {what} should be"))
    };
    let number = |token: &str| token.parse::<f32>().map_err(|_| format!("`{token}` is not a number"));
    if next("HIERARCHY")? != "HIERARCHY" {
        return Err("a BVH file starts with HIERARCHY".into());
    }
    let mut joints: Vec<Joint> = Vec::new();
    // The channels of each joint, in file order.
    let mut channels: Vec<(usize, Vec<Channel>)> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    loop {
        let token = next("a joint")?;
        match token {
            "ROOT" | "JOINT" | "End" => {
                let joint_name = next("a joint name")?;
                let joint_name = if token == "End" {
                    let parent = stack.last().ok_or("an End Site has no parent")?;
                    format!("{}_end", joints[*parent].name)
                } else {
                    joint_name.to_owned()
                };
                if next("{")? != "{" {
                    return Err(format!("expected `{{` after `{joint_name}`"));
                }
                if next("OFFSET")? != "OFFSET" {
                    return Err(format!("joint `{joint_name}` has no OFFSET"));
                }
                let offset = Vec3::new(number(next("x")?)?, number(next("y")?)?, number(next("z")?)?) * scale;
                joints.push(Joint {
                    name: joint_name,
                    parent: stack.last().map(|p| *p as u32),
                    rest: Trs {
                        translation: offset,
                        ..Trs::IDENTITY
                    },
                });
                stack.push(joints.len() - 1);
            }
            "CHANNELS" => {
                let count = number(next("a channel count")?)? as usize;
                let joint = *stack.last().ok_or("CHANNELS outside a joint")?;
                let mut list = Vec::with_capacity(count);
                for _ in 0..count {
                    let channel = next("a channel name")?;
                    let axis = match channel.as_bytes().first() {
                        Some(b'X') => 0,
                        Some(b'Y') => 1,
                        Some(b'Z') => 2,
                        _ => return Err(format!("unknown channel `{channel}`")),
                    };
                    list.push(if channel.ends_with("position") {
                        Channel::Position(axis)
                    } else if channel.ends_with("rotation") {
                        Channel::Rotation(axis)
                    } else {
                        return Err(format!("unknown channel `{channel}`"));
                    });
                }
                channels.push((joint, list));
            }
            "}" => {
                stack.pop();
            }
            "MOTION" => break,
            other => return Err(format!("unexpected `{other}` in the hierarchy")),
        }
    }
    if joints.is_empty() {
        return Err("the BVH has no joints".into());
    }
    if next("Frames:")? != "Frames:" {
        return Err("expected `Frames:` after MOTION".into());
    }
    let frames = number(next("the frame count")?)? as usize;
    if (next("Frame")?, next("Time:")?) != ("Frame", "Time:") {
        return Err("expected `Frame Time:`".into());
    }
    let frame_time = number(next("the frame time")?)?;
    let per_frame: usize = channels.iter().map(|(_, c)| c.len()).sum();
    let mut values = Vec::with_capacity(frames * per_frame);
    for token in tokens {
        values.push(number(token)?);
    }
    if values.len() != frames * per_frame {
        return Err(format!(
            "the motion has {} values; {frames} frames of {per_frame} channels need {}",
            values.len(),
            frames * per_frame
        ));
    }
    let times: Vec<f32> = (0..frames).map(|f| f as f32 * frame_time).collect();
    let mut tracks = Vec::new();
    let mut column = 0;
    for (joint, list) in &channels {
        let mut track = Track {
            joint: joints[*joint].name.clone(),
            times: times.clone(),
            ..Default::default()
        };
        let moves = list.iter().any(|c| matches!(c, Channel::Position(_)));
        for frame in 0..frames {
            let row = &values[frame * per_frame + column..];
            let (mut position, mut rotation) = (joints[*joint].rest.translation, Quat::IDENTITY);
            for (k, channel) in list.iter().enumerate() {
                match *channel {
                    Channel::Position(axis) => position[axis] = row[k] * scale,
                    Channel::Rotation(axis) => {
                        let angle = row[k].to_radians();
                        rotation *= match axis {
                            0 => Quat::from_rotation_x(angle),
                            1 => Quat::from_rotation_y(angle),
                            _ => Quat::from_rotation_z(angle),
                        };
                    }
                }
            }
            if moves {
                track.translations.push(position);
            }
            // Keep neighbouring keys on the same side of the sphere.
            let rotation = match track.rotations.last() {
                Some(last) if last.dot(rotation) < 0.0 => -rotation,
                _ => rotation,
            };
            track.rotations.push(rotation.normalize());
        }
        column += list.len();
        tracks.push(track);
    }
    Ok(Bvh {
        skeleton: Skeleton { joints },
        clip: Clip {
            name: name.to_owned(),
            duration: frames.saturating_sub(1) as f32 * frame_time,
            looped: false,
            tracks,
        },
    })
}

/// Writes a clip as BVH at `fps` frames per second, in metres. Any skeleton
/// can be written: BVH joints have no rest rotation, so each joint is given
/// its rest offset in world directions and its rotation relative to the rest
/// pose. Reading the file back gives a skeleton with the same rest shape and
/// a clip that moves it the same way.
pub fn write(skeleton: &Skeleton, clip: &Clip, fps: f32) -> String {
    let (rest_p, rest_r) = world_transforms(skeleton, &rest_pose(skeleton));
    let mut out = String::from("HIERARCHY\n");
    fn joint(out: &mut String, skeleton: &Skeleton, rest_p: &[Vec3], index: usize, depth: usize) {
        let pad = "  ".repeat(depth);
        let j = &skeleton.joints[index];
        let offset = rest_p[index] - j.parent.map_or(Vec3::ZERO, |p| rest_p[p as usize]);
        let kind = if j.parent.is_none() { "ROOT" } else { "JOINT" };
        let _ = writeln!(out, "{pad}{kind} {}\n{pad}{{", j.name.replace(' ', "_"));
        let _ = writeln!(out, "{pad}  OFFSET {:.6} {:.6} {:.6}", offset.x, offset.y, offset.z);
        if j.parent.is_none() {
            let _ = writeln!(
                out,
                "{pad}  CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation"
            );
        } else {
            let _ = writeln!(out, "{pad}  CHANNELS 3 Zrotation Xrotation Yrotation");
        }
        let children = crate::pose::children(skeleton, index);
        if children.is_empty() {
            let _ = writeln!(out, "{pad}  End Site\n{pad}  {{\n{pad}    OFFSET 0 0 0\n{pad}  }}");
        }
        for child in children {
            joint(out, skeleton, rest_p, child, depth + 1);
        }
        let _ = writeln!(out, "{pad}}}");
    }
    // Depth-first order, which is also the order of the motion columns.
    fn order(skeleton: &Skeleton, index: usize, out: &mut Vec<usize>) {
        out.push(index);
        for child in crate::pose::children(skeleton, index) {
            order(skeleton, child, out);
        }
    }
    let mut columns = Vec::new();
    for (index, j) in skeleton.joints.iter().enumerate() {
        if j.parent.is_none() {
            joint(&mut out, skeleton, &rest_p, index, 0);
            order(skeleton, index, &mut columns);
        }
    }
    let frames = ((clip.duration * fps).round() as usize) + 1;
    let _ = writeln!(out, "MOTION\nFrames: {frames}\nFrame Time: {:.6}", 1.0 / fps);
    let held = Clip {
        looped: false,
        ..clip.clone()
    };
    for frame in 0..frames {
        let pose = sample_clip(&held, skeleton, (frame as f32 / fps).min(clip.duration));
        let (p, r) = world_transforms(skeleton, &pose);
        let delta: Vec<Quat> = r.iter().zip(&rest_r).map(|(now, rest)| *now * rest.inverse()).collect();
        let mut line = String::new();
        for &index in &columns {
            let local = match skeleton.joints[index].parent {
                Some(parent) => delta[parent as usize].inverse() * delta[index],
                None => {
                    let _ = write!(line, "{:.6} {:.6} {:.6} ", p[index].x, p[index].y, p[index].z);
                    delta[index]
                }
            };
            let (z, x, y) = local.normalize().to_euler(glam_euler());
            let _ = write!(
                line,
                "{:.5} {:.5} {:.5} ",
                z.to_degrees(),
                x.to_degrees(),
                y.to_degrees()
            );
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

fn glam_euler() -> glam::EulerRot {
    glam::EulerRot::ZXY
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::procedural::{WalkSettings, humanoid, walk_clip};
    use crate::retarget::retarget;

    const SMALL: &str = "HIERARCHY
ROOT Hips
{
  OFFSET 0 90 0
  CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation
  JOINT Spine
  {
    OFFSET 0 20 0
    CHANNELS 3 Zrotation Xrotation Yrotation
    End Site
    {
      OFFSET 0 30 0
    }
  }
}
MOTION
Frames: 3
Frame Time: 0.5
0 90 0  0 0 0  0 0 0
0 92 10  0 0 90  90 0 0
0 90 20  0 0 0  0 0 0
";

    #[test]
    fn parses_hierarchy_and_motion() {
        let bvh = parse(SMALL, "small", 0.01).unwrap();
        let names: Vec<&str> = bvh.skeleton.joints.iter().map(|j| j.name.as_str()).collect();
        assert_eq!(names, ["Hips", "Spine", "Spine_end"]);
        assert_eq!(bvh.skeleton.joints[2].parent, Some(1));
        assert!((bvh.skeleton.joints[1].rest.translation.y - 0.2).abs() < 1e-6);
        assert_eq!((bvh.clip.duration, bvh.clip.tracks.len()), (1.0, 2));
        let (p, _) = world_transforms(&bvh.skeleton, &sample_clip(&bvh.clip, &bvh.skeleton, 0.5));
        // Hips turned 90 degrees about Y, spine 90 about Z: the tip points along -X... then turned to +Z.
        assert!((p[0] - Vec3::new(0.0, 0.92, 0.1)).length() < 1e-5);
        assert!((p[1] - Vec3::new(0.0, 1.12, 0.1)).length() < 1e-5);
        assert!((p[2] - Vec3::new(0.0, 1.12, 0.4)).length() < 1e-4, "{}", p[2]);
        assert!(
            parse(
                "HIERARCHY ROOT a { OFFSET 0 0 0 } MOTION Frames: 2 Frame Time: 1 5",
                "x",
                1.0
            )
            .is_err()
        );
        assert!(parse("nonsense", "x", 1.0).unwrap_err().contains("HIERARCHY"));
        assert!(
            parse(&SMALL.replace("Frames: 3", "Frames: 4"), "x", 1.0)
                .unwrap_err()
                .contains("values")
        );
    }

    #[test]
    fn a_walk_survives_bvh_and_retargets_back() {
        let skeleton = humanoid(1.8);
        let walk = walk_clip(&skeleton, &WalkSettings::default());
        let text = write(&skeleton, &walk, 30.0);
        let bvh = parse(&text, "walk", 1.0).unwrap();
        // The humanoid's joints plus an end site for each of its five tips.
        assert_eq!(bvh.skeleton.joints.len(), 22 + 5);
        let back = retarget(&bvh.clip, &bvh.skeleton, &skeleton, 30.0);
        for time in [0.0, 0.4, 0.8] {
            let (a, _) = world_transforms(&skeleton, &sample_clip(&walk, &skeleton, time));
            let (b, _) = world_transforms(&skeleton, &sample_clip(&back, &skeleton, time));
            for (i, joint) in skeleton.joints.iter().enumerate() {
                assert!(
                    (a[i] - b[i]).length() < 0.01,
                    "{} at {time}: {} against {}",
                    joint.name,
                    a[i],
                    b[i]
                );
            }
        }
    }
}
