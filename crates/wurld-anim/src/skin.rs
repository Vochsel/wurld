//! Deforming geometry with a posed skeleton.

use crate::pose::{rest_pose, world_matrices};
use wurld_core::attr::AttribError;
use wurld_core::{Geometry, GeometryError, Mat4, Pose, Quat, Skeleton, Vec3, Vec4, names};

/// The point attribute with four joint indices per point.
pub const BONE_INDEX: &str = "bone_index";
/// The point attribute with the four weights that go with [`BONE_INDEX`].
pub const BONE_WEIGHT: &str = "bone_weight";

/// How [`skin_with`] combines the joints that pull on a point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkinMethod {
    /// Linear blend skinning: fast and what every engine does. Joints that
    /// twist far (a forearm, a neck) lose volume, the "candy wrapper".
    #[default]
    Linear,
    /// Dual quaternion skinning: keeps volume through twists, at the price
    /// of a slight bulge at bent joints. Joint scale is ignored.
    DualQuaternion,
}

/// For every joint, the matrix that takes a point of the rest pose to its
/// place in `pose`: the joint's world matrix times its inverse rest matrix.
pub fn skin_matrices(skeleton: &Skeleton, pose: &Pose) -> Vec<Mat4> {
    let rest = world_matrices(skeleton, &rest_pose(skeleton));
    world_matrices(skeleton, pose)
        .iter()
        .zip(&rest)
        .map(|(now, rest)| *now * rest.inverse())
        .collect()
}

/// Linear blend skinning. Reads the point attributes `bone_index` and
/// `bone_weight` (vec4 each) and returns the geometry with `P` and `N` moved
/// from the rest pose to `pose`.
pub fn skin(geometry: &Geometry, skeleton: &Skeleton, pose: &Pose) -> Result<Geometry, GeometryError> {
    skin_with(geometry, skeleton, pose, SkinMethod::Linear, &Mat4::IDENTITY)
}

/// A rigid transform as a dual quaternion: rotation and half the translation
/// times the rotation.
fn dual_quat(m: &Mat4) -> (Quat, Quat) {
    let (_, rotation, translation) = m.to_scale_rotation_translation();
    let t = Quat::from_xyzw(translation.x, translation.y, translation.z, 0.0);
    (rotation, (t * rotation) * 0.5)
}

fn dual_matrix(real: Quat, dual: Quat) -> Mat4 {
    let length = real.length();
    let (real, dual) = (real / length, dual / length);
    let t = (dual * real.conjugate()) * 2.0;
    Mat4::from_rotation_translation(real, Vec3::new(t.x, t.y, t.z))
}

/// Skinning with a choice of method. `placement` is applied after the
/// skeleton, to stand the figure somewhere in the world.
pub fn skin_with(
    geometry: &Geometry,
    skeleton: &Skeleton,
    pose: &Pose,
    method: SkinMethod,
    placement: &Mat4,
) -> Result<Geometry, GeometryError> {
    let missing = |name: &str| {
        GeometryError::Attrib(AttribError::Length {
            name: name.to_owned(),
            got: 0,
            expected: geometry.num_points(),
        })
    };
    let indices = geometry
        .points()
        .get::<Vec4>(BONE_INDEX)
        .ok_or_else(|| missing(BONE_INDEX))?;
    let weights = geometry
        .points()
        .get::<Vec4>(BONE_WEIGHT)
        .ok_or_else(|| missing(BONE_WEIGHT))?;
    let mut matrices: Vec<Mat4> = skin_matrices(skeleton, pose).iter().map(|m| *placement * *m).collect();
    if matrices.is_empty() {
        return Ok(geometry.clone());
    }
    let duals: Vec<(Quat, Quat)> = match method {
        SkinMethod::DualQuaternion => matrices.iter().map(dual_quat).collect(),
        SkinMethod::Linear => Vec::new(),
    };
    // Most Rocketbox points are rigidly bound to one joint. Reuse the matrix
    // storage for its normalised dual quaternion, which drops joint scale.
    for (m, &(real, dual)) in matrices.iter_mut().zip(&duals) {
        *m = dual_matrix(real, dual);
    }
    let last = matrices.len() - 1;
    // What moves a point: a matrix, or a rotation and translation from a blended dual quaternion.
    let transform_of = |point: usize| -> Mat4 {
        if method == SkinMethod::DualQuaternion && weights[point] == Vec4::X {
            return matrices[(indices[point].x.max(0.0) as usize).min(last)];
        }
        let (index, weight) = (indices[point].to_array(), weights[point].to_array());
        let total: f32 = weight.iter().sum();
        if total <= 1e-6 {
            return *placement;
        }
        match method {
            SkinMethod::Linear => {
                let mut m = Mat4::ZERO;
                for k in 0..4 {
                    if weight[k] > 0.0 {
                        m += matrices[(index[k].max(0.0) as usize).min(last)] * (weight[k] / total);
                    }
                }
                m
            }
            SkinMethod::DualQuaternion => {
                let (mut real, mut dual) = (Quat::from_xyzw(0.0, 0.0, 0.0, 0.0), Quat::from_xyzw(0.0, 0.0, 0.0, 0.0));
                let mut pivot: Option<Quat> = None;
                for k in 0..4 {
                    if weight[k] > 0.0 {
                        let (r, d) = duals[(index[k].max(0.0) as usize).min(last)];
                        // Keep every rotation on the same side as the first.
                        let sign = if pivot.get_or_insert(r).dot(r) < 0.0 { -1.0 } else { 1.0 };
                        real += r * (weight[k] * sign);
                        dual += d * (weight[k] * sign);
                    }
                }
                dual_matrix(real, dual)
            }
        }
    };
    let mut out = geometry.clone();
    let transforms: Vec<Mat4> = (0..geometry.num_points()).map(transform_of).collect();
    for (p, m) in out.positions_mut().iter_mut().zip(&transforms) {
        *p = m.transform_point3(*p);
    }
    if let Some(normals) = out.points_mut().get_mut::<Vec3>(names::N) {
        for (n, m) in normals.iter_mut().zip(&transforms) {
            *n = m.transform_vector3(*n).normalize_or(Vec3::Y);
        }
    }
    // Vertex normals follow the point they sit on.
    if geometry.attribs(wurld_core::AttribClass::Vertex).has(names::N) {
        let vertex_points = geometry.vertex_points().to_vec();
        if let Some(normals) = out
            .attribs_mut(wurld_core::AttribClass::Vertex)
            .get_mut::<Vec3>(names::N)
        {
            for (n, &point) in normals.iter_mut().zip(&vertex_points) {
                *n = transforms[point as usize].transform_vector3(*n).normalize_or(Vec3::Y);
            }
        }
    }
    Ok(out)
}

/// Binds geometry to a skeleton by distance: every point gets the (up to
/// four) nearest bones, weighted by inverse distance with a sharp falloff.
/// It is crude next to painted weights but enough for props, plants and the
/// procedural mannequin. Bones are the segments from each joint to its parent.
pub fn bind_by_distance(geometry: &mut Geometry, skeleton: &Skeleton, falloff: f32) {
    let (positions, _) = crate::pose::world_transforms(skeleton, &rest_pose(skeleton));
    // A bone belongs to the joint at its upper end, which is the one that turns it.
    let bones: Vec<(usize, Vec3, Vec3)> = skeleton
        .joints
        .iter()
        .enumerate()
        .filter_map(|(i, j)| j.parent.map(|p| (p as usize, positions[p as usize], positions[i])))
        .collect();
    let (mut indices, mut weights) = (Vec::new(), Vec::new());
    for &p in geometry.positions() {
        let mut best: Vec<(f32, usize)> = Vec::new();
        for &(joint, a, b) in &bones {
            let ab = b - a;
            let t = if ab.length_squared() > 0.0 {
                ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = p.distance(a + ab * t);
            match best.iter_mut().find(|(_, j)| *j == joint) {
                Some(entry) => entry.0 = entry.0.min(d),
                None => best.push((d, joint)),
            }
        }
        if best.is_empty() {
            best.push((0.0, 0));
        }
        best.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        best.truncate(4);
        let nearest = best[0].0;
        let mut w = [0.0f32; 4];
        let mut idx = [0.0f32; 4];
        for (k, (d, joint)) in best.iter().enumerate() {
            let x = (d - nearest) / falloff.max(1e-4);
            w[k] = (1.0 - x).max(0.0) * (1.0 - x).max(0.0);
            idx[k] = *joint as f32;
        }
        let total: f32 = w.iter().sum();
        indices.push(Vec4::from_array(idx));
        weights.push(Vec4::from_array(w) / total);
    }
    let points = geometry.points_mut();
    points.set(BONE_INDEX, indices).expect("one value per point");
    points.set(BONE_WEIGHT, weights).expect("one value per point");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::sample_clip;
    use crate::pose::tests::{arm, bend_clip};

    /// A strip of points along the arm, bound by distance.
    fn sleeve() -> (Skeleton, Geometry) {
        let skeleton = arm();
        let mut geo = Geometry::from_points((0..=20).map(|i| Vec3::new(i as f32 * 0.1, 0.1, 0.0)).collect());
        geo.points_mut().set(names::N, vec![Vec3::Y; 21]).unwrap();
        bind_by_distance(&mut geo, &skeleton, 0.2);
        (skeleton, geo)
    }

    #[test]
    fn rest_pose_leaves_geometry_alone() {
        let (skeleton, geo) = sleeve();
        for method in [SkinMethod::Linear, SkinMethod::DualQuaternion] {
            let skinned = skin_with(&geo, &skeleton, &rest_pose(&skeleton), method, &Mat4::IDENTITY).unwrap();
            for (a, b) in geo.positions().iter().zip(skinned.positions()) {
                assert!((*a - *b).length() < 1e-5, "{method:?}");
            }
        }
    }

    #[test]
    fn bent_arm_moves_the_far_points_and_normals() {
        let (skeleton, geo) = sleeve();
        let pose = sample_clip(&bend_clip(), &skeleton, 2.0);
        let skinned = skin(&geo, &skeleton, &pose).unwrap();
        // The first bone does not move; the second is turned 90 degrees up.
        assert!((skinned.positions()[3] - geo.positions()[3]).length() < 1e-5);
        assert!(
            (skinned.positions()[20] - Vec3::new(0.9, 1.0, 0.0)).length() < 1e-4,
            "{}",
            skinned.positions()[20]
        );
        let normals = skinned.points().get::<Vec3>(names::N).unwrap();
        assert!((normals[20] - Vec3::NEG_X).length() < 1e-4);
        // Weights sum to one and blend across the elbow.
        let weights = geo.points().get::<Vec4>(BONE_WEIGHT).unwrap();
        assert!(
            weights
                .iter()
                .all(|w| (w.to_array().iter().sum::<f32>() - 1.0).abs() < 1e-5)
        );
        assert!(weights[10].y > 0.2, "the elbow is shared: {}", weights[10]);
        let placed = skin_with(
            &geo,
            &skeleton,
            &pose,
            SkinMethod::Linear,
            &Mat4::from_translation(Vec3::Z * 3.0),
        )
        .unwrap();
        assert!((placed.positions()[20] - Vec3::new(0.9, 1.0, 3.0)).length() < 1e-4);
    }

    #[test]
    fn rigid_points_match_a_full_dual_quaternion_blend() {
        use wurld_core::AttribClass;

        let rig = arm();
        let pose = sample_clip(&bend_clip(), &rig, 1.3);
        let placement = Mat4::from_scale_rotation_translation(
            Vec3::splat(1.7),
            Quat::from_rotation_y(0.42),
            Vec3::new(-0.3, 1.0, 2.5),
        );
        let mut geo = Geometry::from_points(vec![Vec3::X, Vec3::Y, Vec3::Z, Vec3::ONE]);
        geo.add_polygon(&[2, 1, 0, 3]);
        geo.points_mut().set(names::N, vec![Vec3::Y; 4]).unwrap();
        geo.attribs_mut(AttribClass::Vertex)
            .set(names::N, vec![Vec3::X; 4])
            .unwrap();
        // The first two slots point at the same bone. Splitting its weight
        // equally between them forces the ordinary blend for the reference.
        geo.points_mut()
            .set(BONE_INDEX, vec![Vec4::new(1.0, 1.0, 0.0, 0.0); 4])
            .unwrap();
        let mut weights = vec![Vec4::X, Vec4::X * 0.3, Vec4::X + Vec4::Z * 0.25, Vec4::ZERO];
        geo.points_mut().set(BONE_WEIGHT, weights.clone()).unwrap();
        let actual = skin_with(&geo, &rig, &pose, SkinMethod::DualQuaternion, &placement).unwrap();
        for w in &mut weights {
            w.x *= 0.5;
            w.y = w.x;
        }
        geo.points_mut().set(BONE_WEIGHT, weights).unwrap();
        let expected = skin_with(&geo, &rig, &pose, SkinMethod::DualQuaternion, &placement).unwrap();
        assert_eq!(actual.positions(), expected.positions());
        assert_eq!(actual.positions()[3], placement.transform_point3(Vec3::ONE));
        for class in [AttribClass::Point, AttribClass::Vertex] {
            assert_eq!(
                actual.attribs(class).get::<Vec3>(names::N).unwrap(),
                expected.attribs(class).get::<Vec3>(names::N).unwrap()
            );
        }
    }

    #[test]
    fn dual_quaternions_keep_volume_in_a_twist() {
        // Points on a ring around the bone, half way between two joints, with
        // the second joint twisted half a turn about the bone.
        let skeleton = arm();
        let ring: Vec<Vec3> = [Vec3::Y, Vec3::Z, Vec3::NEG_Y, Vec3::NEG_Z]
            .iter()
            .map(|d| Vec3::X + *d * 0.1)
            .collect();
        let mut geo = Geometry::from_points(ring);
        geo.points_mut()
            .set(BONE_INDEX, vec![Vec4::new(0.0, 1.0, 0.0, 0.0); 4])
            .unwrap();
        geo.points_mut()
            .set(BONE_WEIGHT, vec![Vec4::new(0.5, 0.5, 0.0, 0.0); 4])
            .unwrap();
        let mut pose = rest_pose(&skeleton);
        pose.local[1].rotation = Quat::from_rotation_x(std::f32::consts::PI * 0.999);
        let radius = |method| {
            let skinned = skin_with(&geo, &skeleton, &pose, method, &Mat4::IDENTITY).unwrap();
            let p = skinned.positions()[0];
            Vec3::new(0.0, p.y, p.z).length()
        };
        assert!(radius(SkinMethod::Linear) < 0.01, "linear blending collapses the ring");
        assert!(
            (radius(SkinMethod::DualQuaternion) - 0.1).abs() < 1e-3,
            "dual quaternions keep it round"
        );
    }

    #[test]
    fn unbound_geometry_is_an_error() {
        let geo = Geometry::from_points(vec![Vec3::ZERO]);
        let error = skin(&geo, &arm(), &rest_pose(&arm())).unwrap_err();
        assert!(error.to_string().contains("bone_index"), "{error}");
    }
}
