//! Inverse kinematics: two-bone limbs, FABRIK and CCD chains, look-at and
//! planting feet on uneven ground.
//!
//! The solvers come in two layers. The plain functions ([`two_bone`],
//! [`fabrik`]) work on positions. The `solve_*` functions apply them to a
//! [`Pose`] of a [`Skeleton`], changing local rotations.

use crate::pose::{rest_pose, set_world_rotation, world_transforms};
use wurld_core::{Mat4, Pose, Quat, Skeleton, Vec3};

/// Solves a two-bone chain (shoulder, elbow, wrist) so the end reaches
/// `target`, bending towards `pole`. Positions are in one space; the result
/// is the world rotation to apply at the root and at the middle joint: the
/// new world rotation of each is the returned rotation times its old one.
/// A target out of reach leaves the limb almost straight, pointing at it.
pub fn two_bone(root: Vec3, middle: Vec3, end: Vec3, target: Vec3, pole: Vec3) -> (Quat, Quat) {
    let (upper, lower) = (middle - root, end - middle);
    let (a, b) = (upper.length(), lower.length());
    if a < 1e-6 || b < 1e-6 {
        return (Quat::IDENTITY, Quat::IDENTITY);
    }
    let to_target = target - root;
    let reach = to_target.length();
    let d = reach.clamp((a - b).abs() + 1e-4, (a + b) * 0.9995);
    let dir = if reach > 1e-6 { to_target / reach } else { upper / a };
    // The bend direction: the pole seen from the root, squared up to the aim.
    let squared = |v: Vec3| (v - dir * v.dot(dir)).normalize_or_zero();
    let mut bend = squared(pole - root);
    if bend == Vec3::ZERO {
        bend = squared(upper);
    }
    if bend == Vec3::ZERO {
        bend = dir.any_orthonormal_vector();
    }
    let along = (a * a - b * b + d * d) / (2.0 * d);
    let out = (a * a - along * along).max(0.0).sqrt();
    let new_middle = root + dir * along + bend * out;
    let new_end = root + dir * d;
    let q_root = Quat::from_rotation_arc(upper / a, (new_middle - root).normalize());
    let carried = q_root * (lower / b);
    let q_lower = Quat::from_rotation_arc(carried, (new_end - new_middle).normalize());
    (q_root, (q_lower * q_root).normalize())
}

/// Bends the limb that ends at joint `end` (its parent and grandparent are
/// the middle and the root) so `end` reaches `target`. `pole` is a point the
/// middle joint bends towards; without one the limb keeps its current bend.
/// `weight` blends from the current pose (0) to the solved one (1). The end
/// joint keeps its world rotation, so a foot stays flat and a hand level.
pub fn solve_limb(skeleton: &Skeleton, pose: &mut Pose, end: usize, target: Vec3, pole: Option<Vec3>, weight: f32) {
    let Some(middle) = skeleton.joints[end].parent.map(|p| p as usize) else {
        return;
    };
    let Some(root) = skeleton.joints[middle].parent.map(|p| p as usize) else {
        return;
    };
    let (positions, mut rotations) = world_transforms(skeleton, pose);
    let target = positions[end].lerp(target, weight.clamp(0.0, 1.0));
    let pole = pole.unwrap_or(positions[middle]);
    let (q_root, q_middle) = two_bone(positions[root], positions[middle], positions[end], target, pole);
    let end_rotation = rotations[end];
    let (new_root, new_middle) = (q_root * rotations[root], q_middle * rotations[middle]);
    set_world_rotation(skeleton, pose, &mut rotations, root, new_root.normalize());
    set_world_rotation(skeleton, pose, &mut rotations, middle, new_middle.normalize());
    set_world_rotation(skeleton, pose, &mut rotations, end, end_rotation);
}

/// FABRIK on a chain of points: moves them so the last reaches `target`
/// while the first stays put and every segment keeps its length. Returns the
/// distance left between the end and the target.
pub fn fabrik(points: &mut [Vec3], target: Vec3, iterations: usize, tolerance: f32) -> f32 {
    let n = points.len();
    if n < 2 {
        return points.first().map_or(0.0, |p| p.distance(target));
    }
    let lengths: Vec<f32> = points.windows(2).map(|w| w[0].distance(w[1])).collect();
    let root = points[0];
    let total: f32 = lengths.iter().sum();
    if root.distance(target) >= total {
        // Out of reach: a straight line towards the target.
        let dir = (target - root).normalize_or_zero();
        for i in 1..n {
            points[i] = points[i - 1] + dir * lengths[i - 1];
        }
        return points[n - 1].distance(target);
    }
    for _ in 0..iterations {
        if points[n - 1].distance(target) <= tolerance {
            break;
        }
        points[n - 1] = target;
        for i in (0..n - 1).rev() {
            let dir = (points[i] - points[i + 1]).normalize_or_zero();
            points[i] = points[i + 1] + dir * lengths[i];
        }
        points[0] = root;
        for i in 1..n {
            let dir = (points[i] - points[i - 1]).normalize_or_zero();
            points[i] = points[i - 1] + dir * lengths[i - 1];
        }
    }
    points[n - 1].distance(target)
}

/// The joints of a chain that ends at `end` and has `length` bones, from
/// its root down to `end`.
pub fn chain(skeleton: &Skeleton, end: usize, length: usize) -> Vec<usize> {
    let mut joints = vec![end];
    let mut at = end;
    while joints.len() <= length {
        match skeleton.joints[at].parent {
            Some(parent) => {
                at = parent as usize;
                joints.push(at);
            }
            None => break,
        }
    }
    joints.reverse();
    joints
}

/// Which chain solver [`solve_chain`] runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainSolver {
    /// Forward and backward reaching: even bends, good for tails, spines and ropes.
    Fabrik,
    /// Cyclic coordinate descent: turns the joints nearest the end most.
    Ccd,
}

/// Bends a chain of `length` bones ending at `end` so `end` reaches
/// `target`. Returns the distance left over.
pub fn solve_chain(
    skeleton: &Skeleton,
    pose: &mut Pose,
    end: usize,
    length: usize,
    target: Vec3,
    solver: ChainSolver,
    iterations: usize,
) -> f32 {
    let joints = chain(skeleton, end, length);
    if joints.len() < 2 {
        return 0.0;
    }
    match solver {
        ChainSolver::Fabrik => {
            let (positions, _) = world_transforms(skeleton, pose);
            let mut points: Vec<Vec3> = joints.iter().map(|&j| positions[j]).collect();
            fabrik(&mut points, target, iterations, 1e-4);
            // Turn each joint so its bone points along the solved chain.
            for (k, &joint) in joints[..joints.len() - 1].iter().enumerate() {
                let (positions, mut rotations) = world_transforms(skeleton, pose);
                let have = (positions[joints[k + 1]] - positions[joint]).normalize_or_zero();
                let want = (points[k + 1] - points[k]).normalize_or_zero();
                if have != Vec3::ZERO && want != Vec3::ZERO {
                    let turned = Quat::from_rotation_arc(have, want) * rotations[joint];
                    set_world_rotation(skeleton, pose, &mut rotations, joint, turned.normalize());
                }
            }
        }
        ChainSolver::Ccd => {
            for _ in 0..iterations {
                for &joint in joints[..joints.len() - 1].iter().rev() {
                    let (positions, mut rotations) = world_transforms(skeleton, pose);
                    let have = (positions[end] - positions[joint]).normalize_or_zero();
                    let want = (target - positions[joint]).normalize_or_zero();
                    if have != Vec3::ZERO && want != Vec3::ZERO {
                        let turned = Quat::from_rotation_arc(have, want) * rotations[joint];
                        set_world_rotation(skeleton, pose, &mut rotations, joint, turned.normalize());
                    }
                }
                if world_transforms(skeleton, pose).0[end].distance(target) < 1e-4 {
                    break;
                }
            }
        }
    }
    world_transforms(skeleton, pose).0[end].distance(target)
}

/// Turns `joint` (a head, say) so the figure's forward axis at that joint
/// points at `target`. The turn is shared with `spread` joints above it (the
/// neck), limited to `max_angle` radians in total, and scaled by `weight`.
/// Forward is +Z of the rest pose, as for every WURLD figure.
pub fn solve_look_at(
    skeleton: &Skeleton,
    pose: &mut Pose,
    joint: usize,
    target: Vec3,
    weight: f32,
    spread: usize,
    max_angle: f32,
) {
    let (_, rest) = world_transforms(skeleton, &rest_pose(skeleton));
    let joints = chain(skeleton, joint, spread);
    // The turn still allowed, shared out down the chain.
    let mut allowed = f32::INFINITY;
    for (k, &j) in joints.iter().enumerate() {
        let (positions, mut rotations) = world_transforms(skeleton, pose);
        // Where the joint we are aiming faces now, and where it should.
        let forward = rotations[joint] * rest[joint].inverse() * Vec3::Z;
        let want = (target - positions[joint]).normalize_or_zero();
        if want == Vec3::ZERO {
            return;
        }
        let (axis, angle) = Quat::from_rotation_arc(forward.normalize(), want).to_axis_angle();
        if k == 0 {
            allowed = angle.min(max_angle) * weight.clamp(0.0, 1.0);
        }
        // Each joint takes an equal share of what is left.
        let step = angle.min(allowed) / (joints.len() - k) as f32;
        allowed -= step;
        let turned = (Quat::from_axis_angle(axis, step) * rotations[j]).normalize();
        set_world_rotation(skeleton, pose, &mut rotations, j, turned);
    }
}

/// How [`plant_feet`] adapts a pose to the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FootPlant {
    /// Largest height difference, in metres, a foot is moved to follow the ground.
    pub max_offset: f32,
    /// How much the feet tilt to the slope: 0 keeps them level, 1 lays them flat on it.
    pub align: f32,
    /// Blend from the unplanted pose (0) to the planted one (1).
    pub weight: f32,
}

impl Default for FootPlant {
    fn default() -> Self {
        Self {
            max_offset: 0.45,
            align: 0.7,
            weight: 1.0,
        }
    }
}

/// Adapts a pose made for flat ground to the ground under the figure.
///
/// `placement` puts the figure in the world (a translation and a turn about
/// Y) and `ground` gives the height of the ground at a world x and z. The
/// pose is assumed to stand on a floor at the height of the placement. Each
/// foot is raised or lowered by the height of the ground under it relative to
/// that floor, the hips drop so the lower foot can reach, the legs are solved
/// with two-bone IK and the feet tilt to the slope. Feet that were above the
/// floor stay that far above the ground, so a step still swings clear.
pub fn plant_feet(
    skeleton: &Skeleton,
    pose: &mut Pose,
    placement: &Mat4,
    ground: &dyn Fn(f32, f32) -> f32,
    settings: &FootPlant,
) {
    let roles = crate::retarget::roles(skeleton);
    let feet: Vec<usize> = ["l_foot", "r_foot"]
        .iter()
        .filter_map(|r| roles.get(r).copied())
        .collect();
    let Some(&hips) = roles.get("hips") else { return };
    if feet.is_empty() || settings.weight <= 0.0 {
        return;
    }
    let floor = placement.transform_point3(Vec3::ZERO).y;
    let (positions, rotations) = world_transforms(skeleton, pose);
    let height_at = |p: Vec3| {
        let world = placement.transform_point3(p);
        ground(world.x, world.z)
    };
    let offsets: Vec<f32> = feet
        .iter()
        .map(|&f| (height_at(positions[f]) - floor).clamp(-settings.max_offset, settings.max_offset) * settings.weight)
        .collect();
    // The hips follow the lower foot, so that leg is not stretched.
    let drop = offsets.iter().copied().fold(f32::INFINITY, f32::min);
    let mut parent_rotation = Quat::IDENTITY;
    if let Some(parent) = skeleton.joints[hips].parent {
        parent_rotation = rotations[parent as usize];
    }
    pose.local[hips].translation += parent_rotation.inverse() * Vec3::new(0.0, drop, 0.0);
    for (&foot, &offset) in feet.iter().zip(&offsets) {
        let target = positions[foot] + Vec3::new(0.0, offset, 0.0);
        let knee = skeleton.joints[foot].parent.map(|k| positions[k as usize]);
        // Knees bend forwards: push the pole ahead of the current knee.
        let forward = rotations[hips] * world_transforms(skeleton, &rest_pose(skeleton)).1[hips].inverse() * Vec3::Z;
        if offset.abs() > 1e-5 || drop.abs() > 1e-5 {
            solve_limb(
                skeleton,
                pose,
                foot,
                target,
                knee.map(|k| k + forward * 0.5 + Vec3::Y * drop),
                1.0,
            );
        }
        if settings.align > 0.0 {
            // The slope under the foot, from heights a hand's width apart.
            let e = 0.12;
            let p = positions[foot];
            let dx = height_at(p + Vec3::X * e) - height_at(p - Vec3::X * e);
            let dz = height_at(p + Vec3::Z * e) - height_at(p - Vec3::Z * e);
            // The gradient is in world axes; turn it back into the figure's.
            let world_normal = Vec3::new(-dx / (2.0 * e), 1.0, -dz / (2.0 * e)).normalize();
            let (_, turn, _) = placement.to_scale_rotation_translation();
            let normal = turn.inverse() * world_normal;
            let tilt = Quat::IDENTITY.slerp(
                Quat::from_rotation_arc(Vec3::Y, normal),
                settings.align * settings.weight,
            );
            let (_, mut now) = world_transforms(skeleton, pose);
            let tilted = (tilt * now[foot]).normalize();
            set_world_rotation(skeleton, pose, &mut now, foot, tilted);
        }
    }
}

/// The lowest point the feet reach over a clip: the height of the floor the
/// clip was made for is this minus the ankle height. Useful to check that a
/// figure stands on the ground.
pub fn lowest_foot(skeleton: &Skeleton, pose: &Pose) -> f32 {
    let roles = crate::retarget::roles(skeleton);
    let (positions, _) = world_transforms(skeleton, pose);
    ["l_foot", "r_foot", "l_toe", "r_toe"]
        .iter()
        .filter_map(|r| roles.get(r).map(|&j| positions[j].y))
        .fold(f32::INFINITY, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::tests::arm;
    use crate::procedural::humanoid;
    use wurld_core::{Joint, Trs};

    fn limb_after(target: Vec3, pole: Vec3) -> (Vec3, Vec3) {
        let (root, middle, end) = (Vec3::ZERO, Vec3::X, Vec3::X * 2.0);
        let (q_root, q_middle) = two_bone(root, middle, end, target, pole);
        let new_middle = root + q_root * (middle - root);
        (new_middle, new_middle + q_middle * (end - middle))
    }

    #[test]
    fn two_bone_reaches_and_bends_to_the_pole() {
        let target = Vec3::new(1.0, 1.0, 0.0);
        let (middle, end) = limb_after(target, Vec3::new(0.0, 5.0, 0.0));
        assert!((end - target).length() < 1e-4, "{end}");
        assert!((middle.length() - 1.0).abs() < 1e-4 && (end - middle).length() - 1.0 < 1e-4);
        assert!(middle.y > middle.x, "the elbow is on the pole's side: {middle}");
        let (other, end) = limb_after(target, Vec3::new(5.0, 0.0, 0.0));
        assert!((end - target).length() < 1e-4 && other.x > other.y);
        // Out of reach: nearly straight, pointing at the target.
        let (middle, end) = limb_after(Vec3::new(0.0, 0.0, 9.0), Vec3::Y);
        assert!(end.z > 1.99 && end.z <= 2.0 && middle.z > 0.95, "{middle} {end}");
        // A target on the root does not produce NaN.
        let (_, end) = limb_after(Vec3::ZERO, Vec3::Y);
        assert!(end.is_finite());
    }

    #[test]
    fn limbs_solve_inside_a_pose() {
        let skeleton = arm();
        let mut pose = rest_pose(&skeleton);
        let target = Vec3::new(0.5, 1.2, 0.3);
        solve_limb(&skeleton, &mut pose, 2, target, Some(Vec3::new(0.0, 0.0, 5.0)), 1.0);
        let (positions, rotations) = world_transforms(&skeleton, &pose);
        assert!((positions[2] - target).length() < 1e-4);
        assert!(positions[1].z > 0.3, "bent towards the pole");
        assert!(
            rotations[2].angle_between(Quat::IDENTITY) < 1e-4,
            "the end keeps its world rotation"
        );
        // Half weight goes half way.
        let mut half = rest_pose(&skeleton);
        solve_limb(&skeleton, &mut half, 2, Vec3::new(1.0, 1.0, 0.0), None, 0.5);
        let end = world_transforms(&skeleton, &half).0[2];
        assert!((end - Vec3::new(1.5, 0.5, 0.0)).length() < 1e-3, "{end}");
    }

    fn tail(n: usize) -> Skeleton {
        Skeleton {
            joints: (0..n)
                .map(|i| Joint {
                    name: format!("j{i}"),
                    parent: i.checked_sub(1).map(|p| p as u32),
                    rest: Trs {
                        translation: if i == 0 { Vec3::ZERO } else { Vec3::Y * 0.5 },
                        ..Trs::IDENTITY
                    },
                })
                .collect(),
        }
    }

    #[test]
    fn chains_reach_with_both_solvers() {
        let mut points: Vec<Vec3> = (0..6).map(|i| Vec3::Y * 0.5 * i as f32).collect();
        let target = Vec3::new(1.2, 1.0, 0.4);
        assert!(fabrik(&mut points, target, 20, 1e-4) < 1e-3);
        assert_eq!(points[0], Vec3::ZERO);
        for pair in points.windows(2) {
            assert!((pair[0].distance(pair[1]) - 0.5).abs() < 1e-4);
        }
        let mut far: Vec<Vec3> = (0..3).map(|i| Vec3::Y * i as f32).collect();
        assert!((fabrik(&mut far, Vec3::X * 10.0, 10, 1e-4) - 8.0).abs() < 1e-4);
        assert!((far[2] - Vec3::X * 2.0).length() < 1e-5);

        let skeleton = tail(6);
        assert_eq!(chain(&skeleton, 5, 3), vec![2, 3, 4, 5]);
        assert_eq!(chain(&skeleton, 5, 99).len(), 6);
        for solver in [ChainSolver::Fabrik, ChainSolver::Ccd] {
            let mut pose = rest_pose(&skeleton);
            let left = solve_chain(&skeleton, &mut pose, 5, 5, target, solver, 30);
            assert!(left < 5e-3, "{solver:?} leaves {left}");
            let (positions, _) = world_transforms(&skeleton, &pose);
            assert!(positions[0] == Vec3::ZERO && (positions[1].length() - 0.5).abs() < 1e-4);
        }
    }

    #[test]
    fn heads_turn_to_look() {
        let skeleton = humanoid(1.8);
        let head = skeleton.joint_index("head").unwrap();
        let forward = |pose: &Pose| world_transforms(&skeleton, pose).1[head] * Vec3::Z;
        let mut pose = rest_pose(&skeleton);
        let eye = world_transforms(&skeleton, &pose).0[head];
        solve_look_at(&skeleton, &mut pose, head, eye + Vec3::new(5.0, 0.0, 5.0), 1.0, 1, 3.0);
        assert!(
            (forward(&pose) - Vec3::new(1.0, 0.0, 1.0).normalize()).length() < 0.02,
            "{}",
            forward(&pose)
        );
        let neck = skeleton.joint_index("neck").unwrap();
        assert!(
            pose.local[neck].rotation.angle_between(Quat::IDENTITY) > 0.2,
            "the neck shares the turn"
        );
        // The turn is limited, and scaled by the weight.
        let mut limited = rest_pose(&skeleton);
        solve_look_at(
            &skeleton,
            &mut limited,
            head,
            eye - Vec3::Z * 5.0 + Vec3::X * 0.1,
            1.0,
            1,
            1.0,
        );
        assert!((forward(&limited).angle_between(Vec3::Z) - 1.0).abs() < 0.02);
        let mut none = rest_pose(&skeleton);
        solve_look_at(&skeleton, &mut none, head, eye + Vec3::X, 0.0, 1, 3.0);
        assert!(forward(&none).angle_between(Vec3::Z) < 1e-4);
    }

    #[test]
    fn feet_follow_a_slope() {
        let skeleton = humanoid(1.8);
        let rest = rest_pose(&skeleton);
        let (l, r) = (
            skeleton.joint_index("l_foot").unwrap(),
            skeleton.joint_index("r_foot").unwrap(),
        );
        let before = world_transforms(&skeleton, &rest).0;
        // The ground rises 0.5 m per metre towards +X, the figure's left.
        let slope = |x: f32, _z: f32| x * 0.5;
        let mut pose = rest.clone();
        plant_feet(&skeleton, &mut pose, &Mat4::IDENTITY, &slope, &FootPlant::default());
        let after = world_transforms(&skeleton, &pose).0;
        for foot in [l, r] {
            let want = before[foot].y + slope(before[foot].x, 0.0);
            assert!((after[foot].y - want).abs() < 0.01, "{} against {want}", after[foot].y);
            assert!((after[foot].x - before[foot].x).abs() < 0.01);
        }
        assert!(after[0].y < before[0].y, "the hips drop towards the lower foot");
        // The left foot rolls with the slope.
        let up = world_transforms(&skeleton, &pose).1[l] * Vec3::Y;
        assert!(up.x < -0.1, "{up}");
        // Flat ground at the figure's own height changes nothing.
        let mut flat = rest.clone();
        let placed = Mat4::from_translation(Vec3::new(3.0, 7.0, 1.0));
        plant_feet(&skeleton, &mut flat, &placed, &|_, _| 7.0, &FootPlant::default());
        assert!((world_transforms(&skeleton, &flat).0[l] - before[l]).length() < 1e-4);
        assert!((lowest_foot(&skeleton, &rest) - 0.0).abs() < 0.03);
    }
}
