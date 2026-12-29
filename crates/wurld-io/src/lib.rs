//! Import and export for WURLD. Everything works on bytes and strings, not
//! paths, so it runs the same natively and in wasm.
//!
//! [`obj`] and [`survey`] are complete. glTF, PNG and EXR are signatures for
//! the owner of this crate to fill in.

pub mod obj;
pub mod survey;

use wurld_core::{Image, Scene};

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum IoError {
    #[error("{format}: {message}")]
    Format { format: &'static str, message: String },
    #[error(transparent)]
    Geometry(#[from] wurld_core::GeometryError),
}

/// A scene as binary glTF (`.glb`): instanced meshes, materials (procedural
/// patterns baked to textures), cameras and the sun.
pub fn export_glb(_scene: &Scene) -> Result<Vec<u8>, IoError> {
    todo!("wurld-io: export_glb")
}

/// An image as 8-bit sRGB PNG bytes.
pub fn encode_png(_image: &Image) -> Result<Vec<u8>, IoError> {
    todo!("wurld-io: encode_png")
}

/// An image as linear half-float OpenEXR bytes.
pub fn encode_exr(_image: &Image) -> Result<Vec<u8>, IoError> {
    todo!("wurld-io: encode_exr")
}
