//! Deforming geometry with a posed skeleton.

use wurld_core::{Geometry, GeometryError, Pose, Skeleton};

/// Linear blend skinning. Reads the point attributes `bone_index` and
/// `bone_weight` (vec4 each) and returns the geometry with `P` and `N` moved
/// from the rest pose to `pose`.
pub fn skin(_geometry: &Geometry, _skeleton: &Skeleton, _pose: &Pose) -> Result<Geometry, GeometryError> {
    todo!("wurld-anim: skin")
}
