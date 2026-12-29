//! Import and export for WURLD. Everything works on bytes and strings, not
//! paths, so it runs the same natively and in wasm.
//!
//! Images: [`png`] and [`exr`] (with its own [`deflate`]). Scenes: [`gltf`]
//! (binary glTF out and in) and [`obj`]. [`survey`] reads legacy course data.

pub mod deflate;
pub mod exr;
pub mod gltf;
pub mod obj;
pub mod png;
pub mod survey;

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum IoError {
    #[error("{format}: {message}")]
    Format { format: &'static str, message: String },
    #[error(transparent)]
    Geometry(#[from] wurld_core::GeometryError),
}

pub use gltf::{GlbOptions, export_glb, export_glb_with, import_glb};
pub use obj::{export_obj, import_obj};
pub use png::{decode_png, encode_png};

pub use exr::encode_exr;
