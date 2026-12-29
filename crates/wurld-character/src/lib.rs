//! Characters for WURLD: faces that act, hair, fur, knitwear and the people
//! made of them.
//!
//! - [`sdf`] sculpts with distance functions and meshes the result.
//! - [`head`] turns a page of proportions into a face; [`eye`] and [`mouth`] fill it.
//! - [`face`] poses it with the 52 channels that ARKit and capture tools use.
//! - [`hair`], [`pelt`] and [`knit`] grow strands: hair, beards, fur and yarn.
//! - [`body`] sculpts hands, trousers and shoes; [`rig`] is the skeleton that poses them.
//! - [`character`] puts one person together from a [`CharacterSpec`].
//! - [`speech`] moves the mouth to timed speech sounds.
//! - [`perform`] turns a few keys into acting, with blinks, darting eyes and breath.
//!
//! Sculpting is in centimetres with the origin in the middle of the head;
//! geometry leaves in metres. The cast is in `library/characters`.

pub mod body;
pub mod character;
pub mod extras;
pub mod eye;
pub mod face;
pub mod hair;
pub mod head;
pub mod knit;
pub mod mouth;
pub mod nodes;
pub mod pelt;
pub mod perform;
pub mod rig;
pub mod sdf;
pub mod speech;

pub use character::{Character, CharacterPose, CharacterSpec};
pub use nodes::register;
pub use perform::Performance;
