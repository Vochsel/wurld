//! WURLD core data model.
//!
//! Conventions: metres, Y up, right-handed, X east, Z south, linear colour.
//! Everything here is plain data that cooks produce and renderers consume.
//! See `docs/ARCHITECTURE.md` for the contract.

pub mod attr;
pub mod field;
pub mod geometry;
pub mod hash;
pub mod image;
pub mod material;
pub mod math;
pub mod mesh;
pub mod noise;
pub mod rig;
pub mod rng;
pub mod scene;
pub mod volume;

pub use attr::{AttribClass, AttribSet, AttribType, AttribValue, Column, StrColumn};
pub use field::{Field, HeightField};
pub use geometry::{Census, FlatInstance, FlatScene, GeoStats, Geometry, GeometryError, Instances, PrimKind};
pub use hash::StableHasher;
pub use image::Image;
pub use material::{Fibre, Material, Pattern, PatternSample, PatternSpace, Texture, TilePlane};
pub use math::{Aabb, Mat4, Quat, Vec2, Vec3, Vec4};
pub use mesh::TriMesh;
pub use noise::{NoiseKind, NoiseSpec};
pub use rig::{Clip, Joint, Pose, Skeleton, Track, Trs};
pub use rng::Rng;
pub use scene::{
    Camera, Clouds, Environment, Fog, Light, LightKind, Route, RouteKey, Scene, Sky, Sun, VolumeObject, WaterSurface,
};
pub use volume::Volume;

/// Well-known attribute names. The full table is in `docs/ARCHITECTURE.md`.
pub mod names {
    /// Position, vec3, point class. Always present.
    pub const P: &str = "P";
    /// Normal, vec3, point or vertex class.
    pub const N: &str = "N";
    /// Linear colour, vec3. On instances it is a tint multiplied into the base colour.
    pub const CD: &str = "Cd";
    /// Texture coordinate, vec2, vertex or point class.
    pub const UV: &str = "uv";
    /// Uniform scale, f32. Default 1.
    pub const PSCALE: &str = "pscale";
    /// Per-axis scale, vec3. Default 1.
    pub const SCALE: &str = "scale";
    /// Rotation quaternion (x, y, z, w), vec4. Default identity.
    pub const ORIENT: &str = "orient";
    /// Stable element id, i32.
    pub const ID: &str = "id";
    /// Which prototype a copy uses, i32.
    pub const VARIANT: &str = "variant";
    /// Material name, string, prim class. Looked up in the geometry's material table.
    pub const MATERIAL: &str = "material";
    /// Velocity in metres per second, vec3.
    pub const V: &str = "v";
    /// Angular velocity of an instance in radians per second, about its origin.
    pub const W: &str = "w";
    /// Prefix of group attributes: `group:<name>` is an i32 column of 0 or 1.
    pub const GROUP_PREFIX: &str = "group:";
}
