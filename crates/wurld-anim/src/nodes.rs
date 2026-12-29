//! The animation nodes: skeletons, clips, skinning and things that move.
//!
//! Clips are values, so a walk that is blended, retargeted and given IK is
//! cooked once and shared by every frame. Only the nodes with a `time`
//! parameter (which defaults to `$T`) cook per frame.

use crate::clip::{self, BAKE_FPS, InPlace, Retime, RootMotion};
use crate::ground::Ground;
use crate::ik::{self, ChainSolver, FootPlant};
use crate::keys::{After, Channel, Easing, bearing, wobble};
use crate::path::{Ends, Path, heading};
use crate::pose::{blend, joint_mask, rest_pose, sample_track, world_transforms};
use crate::procedural::{self, Figure, IdleSettings, RunSettings, WalkSettings};
use crate::retarget::require_joint;
use crate::skin::{SkinMethod, skin_with};
use std::sync::Arc;
use wurld_core::math::{cos, sin};
use wurld_core::{AttribClass, Clip, Geometry, Mat4, Material, Pose, Quat, Skeleton, StrColumn, Vec3, Vec4, names};
use wurld_graph::{Cook, CookError, NodeDef, ParamDef, ParamSpec, Registry, ValueType};

/// A `time` parameter in seconds that follows the film unless it is set.
pub(crate) fn time_param() -> ParamDef {
    let mut param = ParamDef::float("time", 0.0)
        .doc("Seconds into the motion. The default follows the film; set a number to hold a moment, or an expression such as `=$T * 0.5` for slow motion.");
    param.default = ParamSpec::Expr("$T".to_owned());
    param
}

fn root_motion_param() -> ParamDef {
    ParamDef::choice("root_motion", &RootMotion::NAMES).doc(
        "`carry`: the figure travels as the clip says and keeps going across loops. `in_place`: it moves on the spot. `loop`: it snaps back each time the clip restarts.",
    )
}

fn skeleton(c: &Cook) -> Result<Arc<Skeleton>, CookError> {
    c.get::<Arc<Skeleton>>("skeleton")
}

/// The pose of the optional `clip` input at the `time` parameter; the rest
/// pose without a clip.
fn pose_at(c: &Cook, skeleton: &Skeleton) -> Result<Pose, CookError> {
    Ok(match c.opt::<Arc<Clip>>("clip")? {
        Some(clip) => RootMotion::from_name(c.str("root_motion")).sample(&clip, skeleton, c.f32("time")),
        None => rest_pose(skeleton),
    })
}

fn figure(skeleton: &Skeleton) -> Result<Figure<'_>, CookError> {
    Ok(Figure::new(skeleton)?)
}

/// Words separated by spaces or commas.
fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty())
        .collect()
}

pub fn register(registry: &mut Registry) {
    rig(registry);
    clips(registry);
    figures(registry);
    motion(registry);
}

fn rig(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "skeleton_humanoid",
            "rig",
            "A procedural human skeleton in a T-pose, facing +Z, with 22 joints named by role (hips, spine, l_thigh, r_hand and so on).",
        )
        .output(ValueType::Skeleton)
        .param(ParamDef::float("height", 1.75).range(0.5, 2.5).doc("Height of the figure in metres."))
        .cook(|c| Ok(procedural::humanoid(c.f32("height").max(0.05)).into())),
    );
    registry.add(
        NodeDef::new(
            "skeleton_load",
            "rig",
            "The skeleton of a library character (`rocketbox/male-adult-01`) or of a BVH file under library/motions (`wurld/walk.bvh`).",
        )
        .output(ValueType::Skeleton)
        .param(ParamDef::string("id", "rocketbox/male-adult-01").doc("Character id, or the path of a `.bvh` file under library/motions."))
        .param(ParamDef::float("scale", 1.0).doc("For BVH files: metres per unit of the file (0.01 for centimetres)."))
        .cook(|c| Ok(crate::library::skeleton(c.str("id"), c.f32("scale"))?.into())),
    );
    registry.add(
        NodeDef::new(
            "character_load",
            "rig",
            "A library character's mesh in its rest pose, bound to its skeleton (`bone_index`, `bone_weight`), with colour per point. Wire it into `skin` with `skeleton_load` of the same id.",
        )
        .param(ParamDef::string("id", "rocketbox/male-adult-01").doc("Character id under library/characters, without the extension."))
        .param(ParamDef::int("lod", 0).range(0.0, 2.0).doc("Level of detail: 0 is the full mesh, higher numbers are coarser. Use 1 or 2 for crowds."))
        .cook(|c| Ok(crate::library::character(c.str("id"))?.geometry(c.usize("lod")).into())),
    );
    registry.add(
        NodeDef::new(
            "mannequin",
            "rig",
            "A jointed figure built for any humanoid skeleton: rounded segments that each follow one joint. Needs no recorded data and is cheap enough for crowds.",
        )
        .input("skeleton", ValueType::Skeleton)
        .param(ParamDef::int("detail", 8).range(4.0, 16.0).doc("Sides of each segment."))
        .param(ParamDef::color("skin", [0.78, 0.57, 0.44]).doc("Colour of head, forearms and hands."))
        .param(ParamDef::color("top", [0.25, 0.38, 0.6]).doc("Colour of the chest and upper arms."))
        .param(ParamDef::color("bottom", [0.16, 0.17, 0.22]).doc("Colour of the hips and legs."))
        .param(ParamDef::color("shoes", [0.05, 0.05, 0.05]).doc("Colour of the feet."))
        .cook(|c| {
            let skeleton = skeleton(c)?;
            let colors = [c.vec3("skin"), c.vec3("top"), c.vec3("bottom"), c.vec3("shoes")];
            let mut geo = procedural::mannequin(&skeleton, c.usize("detail"), colors);
            let name = "character/mannequin";
            geo.prims_mut().set_constant_str(names::MATERIAL, name);
            geo.materials.insert(
                name.to_owned(),
                Arc::new(Material {
                    name: name.to_owned(),
                    base_color: Vec3::ONE,
                    roughness: 0.6,
                    ..Default::default()
                }),
            );
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "skeleton_geometry",
            "rig",
            "A skeleton as geometry: a point per joint (with `name` and `orient`) and a line per bone, in the pose of a clip. Use it to see a rig or to copy things onto joints.",
        )
        .input("skeleton", ValueType::Skeleton)
        .optional_input("clip", ValueType::Clip)
        .param(time_param())
        .param(root_motion_param())
        .cook(|c| {
            let skeleton = skeleton(c)?;
            let pose = pose_at(c, &skeleton)?;
            let (positions, rotations) = world_transforms(&skeleton, &pose);
            let mut geo = Geometry::from_points(positions);
            for (i, joint) in skeleton.joints.iter().enumerate() {
                if let Some(parent) = joint.parent {
                    geo.add_polyline(&[parent, i as u32]);
                }
            }
            let names: StrColumn = skeleton.joints.iter().map(|j| j.name.as_str()).collect();
            geo.points_mut().insert("name", names.into_column())?;
            let orient = rotations.iter().map(|q| Vec4::from_array(q.to_array())).collect();
            geo.points_mut().set(names::ORIENT, orient)?;
            Ok(geo.into())
        }),
    );
}

fn clips(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "clip_load",
            "clip",
            "A recorded clip from library/motions: `rocketbox/male/walk`, `cmu/golf/drive`, or a BVH file such as `wurld/walk.bvh`.",
        )
        .output(ValueType::Clip)
        .param(ParamDef::string("id", "rocketbox/male/walk").doc("`<set>/<clip>` for a clip of a `.wclips` set, or the path of a `.bvh` file."))
        .param(ParamDef::float("scale", 1.0).doc("For BVH files: metres per unit of the file (0.01 for centimetres)."))
        .cook(|c| Ok(crate::library::clip(c.str("id"), c.f32("scale"))?.into())),
    );
    registry.add(
        NodeDef::new(
            "clip_procedural",
            "clip",
            "A looping walk, run, idle or breath made from a few numbers, for any humanoid skeleton. Walks and runs carry root motion along +Z and plant their feet.",
        )
        .input("skeleton", ValueType::Skeleton)
        .output(ValueType::Clip)
        .param(ParamDef::choice("kind", &["walk", "run", "idle", "breathe"]).doc("Which motion to make. `breathe` is a small difference from the rest pose, for `clip_layer` in additive mode."))
        .param(ParamDef::float("speed", 0.0).range(0.0, 8.0).doc("Metres per second for walk and run. 0 picks 1.35 for a walk and 3.6 for a run."))
        .param(ParamDef::float("stride", 0.0).range(0.0, 4.0).doc("Ground covered by one cycle of two steps, in metres. 0 picks a natural stride for the speed."))
        .param(ParamDef::float("arm_swing", 1.0).range(0.0, 2.0).doc("Scales the swing of the arms."))
        .param(ParamDef::float("bounce", 1.0).range(0.0, 3.0).doc("Scales the rise and fall of the hips."))
        .param(ParamDef::float("sway", 1.0).range(0.0, 3.0).doc("Walk: scales the sideways sway and the turn of the hips. Idle: scales the shifting of weight and looking around."))
        .param(ParamDef::float("duration", 8.0).range(1.0, 60.0).doc("Idle: length of the loop in seconds."))
        .param(ParamDef::float("rate", 14.0).range(4.0, 60.0).doc("Breathe: breaths per minute."))
        .param(ParamDef::int("seed", 0).doc("Idle: changes the timing of the small movements."))
        .cook(|c| {
            let skeleton = skeleton(c)?;
            let speed = c.f32("speed");
            if c.str("kind") != "breathe" {
                figure(&skeleton)?;
            }
            Ok(match c.str("kind") {
                "walk" => procedural::walk_clip(
                    &skeleton,
                    &WalkSettings {
                        speed: if speed > 0.0 { speed } else { 1.35 },
                        stride: c.f32("stride"),
                        arm_swing: c.f32("arm_swing"),
                        bounce: c.f32("bounce"),
                        sway: c.f32("sway"),
                    },
                ),
                "run" => procedural::run_clip(
                    &skeleton,
                    &RunSettings {
                        speed: if speed > 0.0 { speed } else { 3.6 },
                        stride: c.f32("stride"),
                        arm_swing: c.f32("arm_swing"),
                        bounce: c.f32("bounce"),
                    },
                ),
                "idle" => procedural::idle_clip(
                    &skeleton,
                    &IdleSettings {
                        duration: c.f32("duration"),
                        amount: c.f32("sway"),
                        seed: c.seed("seed"),
                    },
                ),
                _ => procedural::breathe_clip(&skeleton, c.f32("rate"), c.f32("bounce")),
            }
            .into())
        }),
    );
    registry.add(
        NodeDef::new(
            "clip_blend",
            "clip",
            "Blends two clips of one skeleton. With `sync`, a walk and a run are stretched to a common stride and blend into a jog, root motion included.",
        )
        .input("a", ValueType::Clip)
        .input("b", ValueType::Clip)
        .input("skeleton", ValueType::Skeleton)
        .output(ValueType::Clip)
        .param(ParamDef::float("weight", 0.5).range(0.0, 1.0).doc("0 is clip `a`, 1 is clip `b`."))
        .param(ParamDef::bool("sync", true).doc("Stretch both clips to a common length, so loops blend cycle for cycle. Off, each plays at its own speed."))
        .cook(|c| {
            let (a, b) = (c.get::<Arc<Clip>>("a")?, c.get::<Arc<Clip>>("b")?);
            let skeleton = skeleton(c)?;
            Ok(clip::blend_clips(&a, &b, &skeleton, c.f32("weight"), c.bool("sync"), BAKE_FPS).into())
        }),
    );
    registry.add(
        NodeDef::new(
            "clip_layer",
            "clip",
            "Puts one clip over another on part of the body: a wave over a walk (replace), or breathing over anything (additive). The result keeps the length and travel of `base`.",
        )
        .input("base", ValueType::Clip)
        .input("layer", ValueType::Clip)
        .input("skeleton", ValueType::Skeleton)
        .output(ValueType::Clip)
        .param(ParamDef::string("joints", "").doc("Joints the layer applies to, with everything below them: names or roles separated by spaces, such as `spine2` or `l_clavicle r_clavicle`. Empty means the whole body."))
        .param(ParamDef::float("weight", 1.0).range(0.0, 1.0).doc("How much of the layer is applied."))
        .param(ParamDef::bool("additive", false).doc("Add the layer's difference from the rest pose instead of replacing the base."))
        .cook(|c| {
            let skeleton = skeleton(c)?;
            let roots = words(c.str("joints"));
            for root in &roots {
                require_joint(&skeleton, root)?;
            }
            let mask = joint_mask(&skeleton, &roots);
            let (base, layer) = (c.get::<Arc<Clip>>("base")?, c.get::<Arc<Clip>>("layer")?);
            Ok(clip::layer_clips(&base, &layer, &skeleton, &mask, c.f32("weight"), c.bool("additive"), BAKE_FPS).into())
        }),
    );
    registry.add(
        NodeDef::new(
            "clip_retarget",
            "clip",
            "Moves a clip from the skeleton it was made for onto another. Joints are matched by role, so Mixamo, Biped, BVH and WURLD names all work; both skeletons should rest in the same stance.",
        )
        .input("clip", ValueType::Clip)
        .input("source", ValueType::Skeleton)
        .input("target", ValueType::Skeleton)
        .output(ValueType::Clip)
        .cook(|c| {
            let (source, target) = (c.get::<Arc<Skeleton>>("source")?, c.get::<Arc<Skeleton>>("target")?);
            let clip = c.get::<Arc<Clip>>("clip")?;
            let mapped = crate::retarget::joint_map(&source, &target).iter().flatten().count();
            if mapped == 0 {
                return Err("no joint of the target skeleton matches a joint of the source by name or role".into());
            }
            Ok(crate::retarget::retarget(&clip, &source, &target, BAKE_FPS.max(60.0_f32.min(40.0 / clip.duration.max(0.1)))).into())
        }),
    );
    registry.add(
        NodeDef::new(
            "clip_retime",
            "clip",
            "A piece of a clip at another speed: trim it, speed it up, slow it down, reverse it, or change whether it loops.",
        )
        .input("clip", ValueType::Clip)
        .input("skeleton", ValueType::Skeleton)
        .output(ValueType::Clip)
        .param(ParamDef::float("start", 0.0).doc("Seconds into the clip where the piece starts."))
        .param(ParamDef::float("end", 0.0).doc("Seconds into the clip where the piece ends. 0 means the end of the clip."))
        .param(ParamDef::float("speed", 1.0).range(0.1, 4.0).doc("How many times faster the piece plays; 0.5 is slow motion."))
        .param(ParamDef::bool("reverse", false).doc("Play the piece backwards."))
        .param(ParamDef::choice("loop", &["keep", "on", "off"]).doc("Whether the result loops. `keep` follows the source clip when the whole of it is used."))
        .cook(|c| {
            let clip = c.get::<Arc<Clip>>("clip")?;
            let whole = c.f32("start") <= 0.0 && (c.f32("end") <= 0.0 || c.f32("end") >= clip.duration);
            let how = Retime {
                start: c.f32("start"),
                end: c.f32("end"),
                speed: c.f32("speed"),
                reverse: c.bool("reverse"),
                looped: match c.str("loop") {
                    "on" => true,
                    "off" => false,
                    _ => clip.looped && whole,
                },
            };
            let skeleton = skeleton(c)?;
            Ok(clip::retime(&clip, &skeleton, &how, BAKE_FPS * how.speed.clamp(1.0, 4.0)).into())
        }),
    );
    registry.add(
        NodeDef::new(
            "clip_in_place",
            "clip",
            "Removes root motion, so the figure moves on the spot and a path or a crowd decides where it goes.",
        )
        .input("clip", ValueType::Clip)
        .input("skeleton", ValueType::Skeleton)
        .output(ValueType::Clip)
        .param(ParamDef::choice("mode", &["travel", "pin"]).doc("`travel` removes the steady travel and keeps the sway around it. `pin` holds the root's horizontal position still."))
        .cook(|c| {
            let mode = if c.str("mode") == "pin" { InPlace::Pin } else { InPlace::Travel };
            let (clip, skeleton) = (c.get::<Arc<Clip>>("clip")?, skeleton(c)?);
            Ok(clip::in_place(&clip, &skeleton, mode).into())
        }),
    );
    registry.add(
        NodeDef::new(
            "clip_ik",
            "clip",
            "Makes a joint reach a target through the whole clip: a hand on a rail, a foot on a step. Two-bone IK for arms and legs, FABRIK or CCD for longer chains.",
        )
        .input("clip", ValueType::Clip)
        .input("skeleton", ValueType::Skeleton)
        .output(ValueType::Clip)
        .param(ParamDef::string("joint", "l_hand").doc("The joint that reaches: a name or a role."))
        .param(ParamDef::vec3("target", [0.3, 1.0, 0.4]).doc("Where it reaches to, in the figure's space (X left, Y up, Z forward), in metres."))
        .param(ParamDef::choice("solver", &["two_bone", "fabrik", "ccd"]).doc("`two_bone` bends the joint's parent and grandparent, as an elbow or knee. `fabrik` and `ccd` bend a chain of `chain` bones."))
        .param(ParamDef::vec3("pole", [0.0, 0.0, 0.0]).doc("Two-bone only: a point the elbow or knee bends towards. Leave at zero to keep the clip's own bend."))
        .param(ParamDef::int("chain", 3).range(2.0, 12.0).doc("FABRIK and CCD: how many bones above the joint may bend."))
        .param(ParamDef::float("weight", 1.0).range(0.0, 1.0).doc("Blend from the clip (0) to the full reach (1). Two-bone only."))
        .cook(|c| {
            let skeleton = skeleton(c)?;
            let joint = require_joint(&skeleton, c.str("joint"))?;
            let (target, pole) = (c.vec3("target"), c.vec3("pole"));
            let pole = (pole != Vec3::ZERO).then_some(pole);
            let (weight, length) = (c.f32("weight"), c.usize("chain").max(1));
            let solver = c.str("solver");
            let clip = c.get::<Arc<Clip>>("clip")?;
            Ok(clip::map_poses(&clip, &skeleton, BAKE_FPS, |pose, _| match solver {
                "fabrik" => {
                    ik::solve_chain(&skeleton, pose, joint, length, target, ChainSolver::Fabrik, 16);
                }
                "ccd" => {
                    ik::solve_chain(&skeleton, pose, joint, length, target, ChainSolver::Ccd, 16);
                }
                _ => ik::solve_limb(&skeleton, pose, joint, target, pole, weight),
            })
            .into())
        }),
    );
    registry.add(
        NodeDef::new(
            "clip_look_at",
            "clip",
            "Turns the head (or any joint) to look at a point through the whole clip, sharing the turn with the joints above it.",
        )
        .input("clip", ValueType::Clip)
        .input("skeleton", ValueType::Skeleton)
        .output(ValueType::Clip)
        .param(ParamDef::string("joint", "head").doc("The joint that looks: a name or a role."))
        .param(ParamDef::vec3("target", [0.0, 1.6, 5.0]).doc("The point to look at, in the figure's space, in metres."))
        .param(ParamDef::float("weight", 1.0).range(0.0, 1.0).doc("How far the joint turns towards the target."))
        .param(ParamDef::int("spread", 1).range(0.0, 4.0).doc("How many joints above share the turn: 1 is the neck."))
        .param(ParamDef::float("max_angle", 70.0).range(0.0, 180.0).doc("The largest turn in degrees, so nobody looks through their own back."))
        .cook(|c| {
            let skeleton = skeleton(c)?;
            let joint = require_joint(&skeleton, c.str("joint"))?;
            let (target, weight, spread) = (c.vec3("target"), c.f32("weight"), c.usize("spread"));
            let max = c.f32("max_angle").to_radians();
            let clip = c.get::<Arc<Clip>>("clip")?;
            Ok(clip::map_poses(&clip, &skeleton, BAKE_FPS, |pose, _| {
                ik::solve_look_at(&skeleton, pose, joint, target, weight, spread, max)
            })
            .into())
        }),
    );
    registry.add(
        NodeDef::new(
            "clip_foot_plant",
            "clip",
            "Adapts a clip to the ground where a figure stands: each foot follows the ground under it, the hips drop to let the lower leg reach, and the feet tilt to the slope. For a figure that stays in one place, such as a golfer on a slope; `character_on_path` does this itself for walkers.",
        )
        .input("clip", ValueType::Clip)
        .input("skeleton", ValueType::Skeleton)
        .optional_input("ground", ValueType::Any)
        .output(ValueType::Clip)
        .param(ParamDef::vec3("position", [0.0, 0.0, 0.0]).doc("Where the figure stands in the world. The height is taken from the ground."))
        .param(ParamDef::float("heading", 0.0).range(-180.0, 180.0).doc("Compass bearing the figure faces, in degrees: 0 is north (-Z), 180 is +Z."))
        .param(ParamDef::float("align", 0.7).range(0.0, 1.0).doc("How much the feet tilt to the slope."))
        .param(ParamDef::float("max_offset", 0.45).range(0.0, 1.0).doc("The largest height difference a foot follows, in metres."))
        .cook(|c| {
            let skeleton = skeleton(c)?;
            figure(&skeleton)?;
            let ground = Ground::from_value(c.value("ground"), 0.0)?;
            let position = c.vec3("position");
            let placement = stand(position, ground.height(position.x, position.z), bearing(c.f32("heading")));
            let settings = FootPlant {
                max_offset: c.f32("max_offset"),
                align: c.f32("align"),
                weight: 1.0,
            };
            let clip = c.get::<Arc<Clip>>("clip")?;
            Ok(clip::map_poses(&clip, &skeleton, BAKE_FPS, |pose, _| {
                ik::plant_feet(&skeleton, pose, &placement, &|x, z| ground.height(x, z), &settings)
            })
            .into())
        }),
    );
}

/// The matrix that stands a figure (built at the origin, facing +Z) at
/// `position` on ground of height `y`, facing along `direction`.
pub(crate) fn stand(position: Vec3, y: f32, direction: Vec3) -> Mat4 {
    Mat4::from_rotation_translation(
        Quat::from_rotation_y(heading(direction)),
        Vec3::new(position.x, y, position.z),
    )
}

fn skin_method(c: &Cook) -> SkinMethod {
    if c.str("method") == "dual_quaternion" {
        SkinMethod::DualQuaternion
    } else {
        SkinMethod::Linear
    }
}

fn method_param() -> ParamDef {
    ParamDef::choice("method", &["linear", "dual_quaternion"]).doc(
        "`linear` is standard skinning. `dual_quaternion` keeps volume where joints twist, such as forearms and necks.",
    )
}

/// Records which way a moving thing faces and how fast it goes, for cameras that follow it.
fn set_travel(geo: &mut Geometry, direction: Vec3, speed: f32) -> Result<(), CookError> {
    let detail = geo.attribs_mut(AttribClass::Detail);
    detail.set("heading", vec![direction])?;
    detail.set(names::V, vec![direction * speed])?;
    Ok(())
}

fn figures(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "skin",
            "rig",
            "Deforms a bound mesh with a skeleton in the pose of a clip. Without a clip the mesh stays in its rest pose.",
        )
        .input("geometry", ValueType::Geometry)
        .input("skeleton", ValueType::Skeleton)
        .optional_input("clip", ValueType::Clip)
        .param(time_param())
        .param(method_param())
        .param(root_motion_param())
        .cook(|c| {
            let skeleton = skeleton(c)?;
            let pose = pose_at(c, &skeleton)?;
            Ok(skin_with(&*c.geometry("geometry")?, &skeleton, &pose, skin_method(c), &Mat4::IDENTITY)?.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "joint_attach",
            "rig",
            "Moves a prop with a joint: a hat on a head, a club in a hand. The prop is built at the origin; the joint's transform carries it. A track of the clip that has no joint in the skeleton (the `Club` of the golf clips) also works.",
        )
        .input("geometry", ValueType::Geometry)
        .input("skeleton", ValueType::Skeleton)
        .optional_input("clip", ValueType::Clip)
        .param(ParamDef::string("joint", "r_hand").doc("The joint to follow: a name, a role, or the name of a clip track."))
        .param(time_param())
        .param(root_motion_param())
        .param(ParamDef::vec3("offset", [0.0, 0.0, 0.0]).doc("Moves the prop in the joint's own space, in metres."))
        .param(ParamDef::vec3("rotate", [0.0, 0.0, 0.0]).doc("Turns the prop in the joint's own space: degrees about X, Y and Z."))
        .param(ParamDef::bool("figure_axes", true).doc("Ignore the joint's rest rotation, so the prop's axes are the figure's (X left, Y up, Z forward) when the joint is at rest. Off, the prop takes the joint's own axes."))
        .cook(|c| {
            let skeleton = skeleton(c)?;
            let name = c.str("joint");
            let clip = c.opt::<Arc<Clip>>("clip")?;
            let r = c.vec3("rotate") * std::f32::consts::PI / 180.0;
            let local = Mat4::from_translation(c.vec3("offset"))
                * Mat4::from_quat(Quat::from_rotation_y(r.y) * Quat::from_rotation_x(r.x) * Quat::from_rotation_z(r.z));
            let world = match crate::retarget::find_joint(&skeleton, name) {
                Some(joint) => {
                    let (positions, rotations) = world_transforms(&skeleton, &pose_at(c, &skeleton)?);
                    let mut rotation = rotations[joint];
                    if c.bool("figure_axes") {
                        rotation *= world_transforms(&skeleton, &rest_pose(&skeleton)).1[joint].inverse();
                    }
                    Mat4::from_rotation_translation(rotation, positions[joint])
                }
                None => {
                    let track = clip
                        .as_ref()
                        .and_then(|clip| clip.tracks.iter().find(|t| t.joint == name).map(|t| (clip, t)));
                    let Some((clip, track)) = track else {
                        return Err(format!("neither the skeleton nor the clip has `{name}`: {}", require_joint(&skeleton, name).unwrap_err()).into());
                    };
                    let key = sample_track(track, crate::pose::clip_time(clip, c.f32("time")), Default::default());
                    Mat4::from_rotation_translation(key.rotation, key.translation)
                }
            };
            let mut geo = (*c.geometry("geometry")?).clone();
            geo.transform(&(world * local));
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "character_on_path",
            "rig",
            "Walks a figure along a path on the ground. The clip plays as fast as the figure travels, so feet do not slide; the feet follow the ground with IK; the figure turns with the path. Without a path it walks along +Z from the origin.",
        )
        .input("geometry", ValueType::Geometry)
        .input("skeleton", ValueType::Skeleton)
        .input("clip", ValueType::Clip)
        .optional_input("path", ValueType::Geometry)
        .optional_input("ground", ValueType::Any)
        .optional_input("idle", ValueType::Clip)
        .param(time_param())
        .param(ParamDef::float("speed", 0.0).range(0.0, 8.0).doc("Metres per second along the path. 0 uses the speed the clip was made for."))
        .param(ParamDef::float("start", 0.0).doc("Distance along the path at time 0, in metres."))
        .param(ParamDef::choice("ends", &["stop", "loop", "turn"]).doc("At the end of the path: stop (and stand, with the `idle` clip if one is wired), start again, or turn round."))
        .param(ParamDef::bool("foot_ik", true).doc("Adapt the feet and hips to the ground under them."))
        .param(ParamDef::float("scale", 1.0).range(0.5, 1.5).doc("Size of the figure. Stride and speed scale with it."))
        .param(method_param())
        .cook(|c| {
            let skeleton = skeleton(c)?;
            let clip = c.get::<Arc<Clip>>("clip")?;
            let ground = Ground::from_value(c.value("ground"), 0.0)?;
            let (time, scale) = (c.f32("time"), c.f32("scale").max(0.01));
            let natural = clip::natural_speed(&clip, &skeleton) * scale;
            let speed = if c.f32("speed") > 0.0 { c.f32("speed") } else { natural };
            let ends = Ends::from_name(c.str("ends"));
            let travelled = c.f32("start") + speed * time.max(0.0);
            let (position, direction, left) = match c.opt::<Arc<Geometry>>("path")? {
                Some(path) => {
                    let path = Path::first(&path, "path")?;
                    let (position, direction) = path.travel(travelled, ends);
                    let left = if ends == Ends::Stop { path.length() - travelled } else { f32::INFINITY };
                    (position, direction, left)
                }
                None => (Vec3::Z * travelled, Vec3::Z, f32::INFINITY),
            };
            // The clip advances with the ground covered, so feet stay put.
            let clip_time = if natural > 1e-4 { travelled / natural } else { time };
            let mut pose = clip::sample_in_place(&clip, &skeleton, clip_time);
            // Arriving: ease into standing over the last stride.
            let arriving = 1.0 - (left / 0.6).clamp(0.0, 1.0);
            if arriving > 0.0 {
                let standing = match c.opt::<Arc<Clip>>("idle")? {
                    Some(idle) => clip::sample_in_place(&idle, &skeleton, time),
                    None => clip::sample_in_place(&clip, &skeleton, 0.0),
                };
                pose = blend(&pose, &standing, arriving * arriving * (3.0 - 2.0 * arriving));
            }
            let placement = stand(position, ground.height(position.x, position.z), direction) * Mat4::from_scale(Vec3::splat(scale));
            if c.bool("foot_ik") && !matches!(ground, Ground::Flat(_)) && Figure::new(&skeleton).is_ok() {
                // Heights in the figure's own scale.
                let at = |x: f32, z: f32| ground.height(x, z);
                let settings = FootPlant::default();
                let local_ground = |x: f32, z: f32| {
                    // The pose is in unscaled metres: bring heights into that space.
                    let base = placement.transform_point3(Vec3::ZERO).y;
                    base + (at(x, z) - base) / scale
                };
                ik::plant_feet(&skeleton, &mut pose, &placement, &local_ground, &settings);
            }
            let mut geo = skin_with(&*c.geometry("geometry")?, &skeleton, &pose, skin_method(c), &placement)?;
            let moving = if left > 0.0 { speed } else { 0.0 };
            set_travel(&mut geo, direction, moving)?;
            Ok(geo.into())
        }),
    );
}

fn motion(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "follow_path",
            "motion",
            "Moves geometry along a path: its origin rides the curve and its +Z turns to the direction of travel. For vehicles, boats, birds and anything else without legs.",
        )
        .input("geometry", ValueType::Geometry)
        .input("path", ValueType::Geometry)
        .optional_input("ground", ValueType::Any)
        .param(time_param())
        .param(ParamDef::float("speed", 2.0).doc("Metres per second along the path."))
        .param(ParamDef::float("start", 0.0).doc("Distance along the path at time 0, in metres."))
        .param(ParamDef::choice("ends", &["stop", "loop", "turn"]).doc("At the end of the path: stop, start again, or turn round."))
        .param(ParamDef::bool("level", false).doc("Keep the geometry upright instead of pitching it up and down slopes of the path."))
        .param(ParamDef::float("bank", 0.0).range(0.0, 2.0).doc("How much it leans into turns: 1 is the lean of something balancing, such as a bicycle."))
        .param(ParamDef::float("height", 0.0).doc("Metres above the path, or above the ground if one is wired."))
        .cook(|c| {
            let path = Path::first(&*c.geometry("path")?, "path")?;
            let ends = Ends::from_name(c.str("ends"));
            let (speed, time) = (c.f32("speed"), c.f32("time"));
            let travelled = c.f32("start") + speed * time;
            let (mut position, mut direction) = path.travel(travelled, ends);
            if let Some(ground) = c.value("ground") {
                let ground = Ground::from_value(Some(ground), 0.0)?;
                position.y = ground.height(position.x, position.z);
                if !c.bool("level") {
                    // Follow the slope of the ground along the way.
                    let ahead = position + direction * Vec3::new(1.0, 0.0, 1.0) * 0.5;
                    direction = (Vec3::new(ahead.x, ground.height(ahead.x, ahead.z), ahead.z) - position).normalize_or(direction);
                }
            }
            position.y += c.f32("height");
            if c.bool("level") {
                direction = (direction * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z);
            }
            let mut rotation = Quat::from_rotation_y(heading(direction))
                * Quat::from_rotation_x(-wurld_core::math::atan2(direction.y, Vec3::new(direction.x, 0.0, direction.z).length()));
            if c.f32("bank") > 0.0 && speed != 0.0 {
                // The turn rate from the headings a little behind and ahead.
                let (_, before) = path.travel(travelled - 1.0, ends);
                let (_, after) = path.travel(travelled + 1.0, ends);
                let turn = before.cross(after).y / 2.0;
                let lean = wurld_core::math::atan2(speed * speed * turn, 9.81) * c.f32("bank");
                rotation *= Quat::from_rotation_z(-lean);
            }
            let stopped = ends == Ends::Stop && (travelled <= 0.0 && speed < 0.0 || travelled >= path.length());
            let mut geo = (*c.geometry("geometry")?).clone();
            geo.transform(&Mat4::from_rotation_translation(rotation, position));
            set_travel(&mut geo, direction, if stopped { 0.0 } else { speed })?;
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "transform_keys",
            "motion",
            "Animates geometry with keyframes: translate, rotate and scale channels written as `time:x,y,z` keys, with easing between them and optional noise on top. For doors, lifts, bobbing boats, spinning signs.",
        )
        .input("geometry", ValueType::Geometry)
        .param(time_param())
        .param(ParamDef::string("translate", "").doc("Position keys in metres, such as `0:0,0,0 2:0,1.5,0`. Empty leaves the geometry where it is."))
        .param(ParamDef::string("rotate", "").doc("Rotation keys in degrees about X, Y and Z, such as `0:0,0,0 4:0,360,0`."))
        .param(ParamDef::string("scale", "").doc("Scale keys, such as `0:1 1:1.2 2:1`. One number scales all axes."))
        .param(ParamDef::choice("ease", &Easing::NAMES).doc("How values move between keys: `in_out` starts and stops gently, `smooth` flows through the keys, `step` jumps, `back`, `bounce` and `elastic` overshoot."))
        .param(ParamDef::choice("after", &["hold", "loop", "ping_pong"]).doc("What happens after the last key."))
        .param(ParamDef::vec3("pivot", [0.0, 0.0, 0.0]).doc("The point rotation and scale act about, in metres."))
        .param(ParamDef::vec3("noise_translate", [0.0, 0.0, 0.0]).doc("Size of a smooth random drift added to the position, in metres per axis."))
        .param(ParamDef::vec3("noise_rotate", [0.0, 0.0, 0.0]).doc("Size of a smooth random wobble added to the rotation, in degrees per axis."))
        .param(ParamDef::float("noise_frequency", 1.0).range(0.0, 20.0).doc("Wobbles per second."))
        .param(ParamDef::int("seed", 0).doc("Changes the noise."))
        .cook(|c| {
            let time = c.f32("time");
            let (ease, after) = (Easing::from_name(c.str("ease")), After::from_name(c.str("after")));
            let channel = |name: &str| -> Result<Option<Vec3>, CookError> {
                let channel = Channel::parse(c.str(name)).map_err(|e| format!("parameter `{name}`: {e}"))?;
                Ok(channel.sample(time, ease, after))
            };
            let seed = c.seed("seed");
            let frequency = c.f32("noise_frequency");
            let translate = channel("translate")?.unwrap_or(Vec3::ZERO) + wobble(time, frequency, seed) * c.vec3("noise_translate");
            let degrees = channel("rotate")?.unwrap_or(Vec3::ZERO) + wobble(time, frequency, seed ^ 0x9e37_79b9) * c.vec3("noise_rotate");
            let scale = channel("scale")?.unwrap_or(Vec3::ONE);
            let r = degrees * std::f32::consts::PI / 180.0;
            let rotation = Quat::from_rotation_y(r.y) * Quat::from_rotation_x(r.x) * Quat::from_rotation_z(r.z);
            let pivot = c.vec3("pivot");
            let matrix = Mat4::from_translation(translate + pivot)
                * Mat4::from_scale_rotation_translation(scale, rotation, Vec3::ZERO)
                * Mat4::from_translation(-pivot);
            let mut geo = (*c.geometry("geometry")?).clone();
            geo.transform(&matrix);
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "sway",
            "motion",
            "Wind. Points bend downwind by their `flex` attribute (0 is rigid, 1 moves most), in gusts that travel across the scene; packed instances lean about their base. Without `flex`, points flex with their height.",
        )
        .input("geometry", ValueType::Geometry)
        .param(time_param())
        .param(ParamDef::float("strength", 0.15).range(0.0, 2.0).doc("How far a point with `flex` 1 moves in a gust, in metres."))
        .param(ParamDef::float("direction", 270.0).range(0.0, 360.0).doc("Compass bearing the wind blows towards, in degrees."))
        .param(ParamDef::float("gust_size", 12.0).range(0.5, 100.0).doc("Distance between gusts, in metres."))
        .param(ParamDef::float("speed", 4.0).range(0.0, 30.0).doc("How fast gusts cross the scene, in metres per second."))
        .param(ParamDef::float("flutter", 0.3).range(0.0, 1.0).doc("Small fast movement across the wind, as a fraction of the strength."))
        .param(ParamDef::float("instance_lean", 2.0).range(0.0, 20.0).doc("Degrees that packed instances lean in a gust."))
        .param(ParamDef::int("seed", 0).doc("Changes the pattern of gusts."))
        .cook(|c| {
            let mut geo = (*c.geometry("geometry")?).clone();
            let (time, strength, flutter) = (c.f32("time"), c.f32("strength"), c.f32("flutter"));
            let wind = bearing(c.f32("direction"));
            let across = Vec3::new(-wind.z, 0.0, wind.x);
            let (size, speed, seed) = (c.f32("gust_size").max(0.01), c.f32("speed"), c.seed("seed"));
            // A gust: 0 in a lull, about 1 at its height, travelling downwind.
            let gust = move |p: Vec3| {
                let q = (p - wind * speed * time) / size;
                let slow = wurld_core::noise::perlin3(Vec3::new(q.x, time * 0.11, q.z), seed);
                let fine = wurld_core::noise::perlin3(Vec3::new(q.x * 3.1, time * 0.37, q.z * 3.1), seed ^ 0xa511_e9b3);
                (0.45 + 0.55 * slow + 0.2 * fine).max(0.0)
            };
            let bounds = geo.bounds();
            let height = bounds.size().y.max(1e-3);
            let flex: Option<Vec<f32>> = geo.points().get::<f32>("flex").map(<[f32]>::to_vec);
            for (i, p) in geo.positions_mut().iter_mut().enumerate() {
                let f = match &flex {
                    Some(flex) => flex[i],
                    None => {
                        let h = ((p.y - bounds.min.y) / height).clamp(0.0, 1.0);
                        h * h
                    }
                };
                if f <= 0.0 {
                    continue;
                }
                let g = gust(*p);
                let quick = sin(time * 9.0 + p.x * 3.7 + p.z * 2.9 + p.y * 5.3);
                let push = wind * g * strength * f + across * quick * g * strength * f * flutter * 0.5;
                // Bending keeps length: what moves sideways also comes down a little.
                let drop = push.length_squared() / (2.0 * (f * height).max(0.05));
                *p += push - Vec3::Y * drop.min(push.length() * 0.5);
            }
            let lean = c.f32("instance_lean").to_radians();
            if lean > 0.0 && !geo.instances.is_empty() {
                let transforms: Vec<Mat4> = geo
                    .instances
                    .transforms()
                    .iter()
                    .map(|m| {
                        let base = m.transform_point3(Vec3::ZERO);
                        let g = gust(base);
                        let tilt = Quat::from_axis_angle(across, lean * g + lean * 0.15 * cos(time * 2.3 + base.x + base.z));
                        Mat4::from_translation(base) * Mat4::from_quat(tilt) * Mat4::from_translation(-base) * *m
                    })
                    .collect();
                let (ids, attribs) = (geo.instances.prototype_ids().to_vec(), geo.instances.attribs.clone());
                let prototypes = geo.instances.prototypes().to_vec();
                let mut instances = wurld_core::Instances::default();
                for prototype in prototypes {
                    instances.add_prototype(prototype);
                }
                instances.extend(ids.into_iter().zip(transforms));
                instances.attribs = attribs;
                geo.instances = instances;
            }
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "subject",
            "camera",
            "Names geometry as a subject: puts its points and instances in a group that the camera nodes and the story move `frame` find by name.",
        )
        .input("in", ValueType::Geometry)
        .param(ParamDef::string("name", "hero").doc("The subject's name."))
        .cook(|c| {
            let mut geo = (*c.geometry("in")?).clone();
            let name = c.str("name");
            if name.is_empty() {
                return Err("a subject needs a name".into());
            }
            crate::framing::mark_subject(&mut geo, name);
            Ok(geo.into())
        }),
    );
}
