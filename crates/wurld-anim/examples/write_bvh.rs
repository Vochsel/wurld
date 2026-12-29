//! Writes the procedural walk as a BVH file: the sample BVH of the library.
//!
//! ```sh
//! cargo run -p wurld-anim --example write_bvh -- library/motions/wurld/walk.bvh
//! ```

use wurld_anim::procedural::{WalkSettings, humanoid, walk_clip};

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| "walk.bvh".to_owned());
    let skeleton = humanoid(1.75);
    let walk = walk_clip(&skeleton, &WalkSettings::default());
    let text = wurld_anim::bvh::write(&skeleton, &walk, 30.0);
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("cannot write {path}: {e}"));
    println!("wrote {path}");
}
