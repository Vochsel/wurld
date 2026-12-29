//! The WURLD node library.
//!
//! Each module registers its node types with [`wurld_graph::Registry`]. A node
//! is one [`wurld_graph::NodeDef`] expression: its schema and its cook
//! function together. See `docs/ARCHITECTURE.md`, "Adding a node".

pub mod build;
pub mod curve;
mod golf;
pub mod material;
pub mod modify;
pub mod plant;
pub mod scatter;
pub mod scene;
pub mod source;
pub mod terrain;
pub mod testing;
pub mod util;
pub mod water;

use wurld_graph::Registry;

/// Registers every node type of the library, including those of
/// `wurld-anim`, `wurld-fx` and `wurld-character`.
pub fn register_all(registry: &mut Registry) {
    source::register(registry);
    modify::register(registry);
    curve::register(registry);
    scatter::register(registry);
    terrain::register(registry);
    plant::register(registry);
    build::register(registry);
    golf::register(registry);
    water::register(registry);
    material::register(registry);
    scene::register(registry);
    util::register(registry);
    wurld_anim::register(registry);
    wurld_fx::register(registry);
    wurld_character::register(registry);
}

/// A registry with the built-in nodes and the whole library.
pub fn registry() -> Registry {
    let mut registry = Registry::new();
    register_all(&mut registry);
    registry
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_node_is_documented() {
        let registry = super::registry();
        for def in registry.iter() {
            assert!(def.doc.len() > 10, "`{}` needs a doc line", def.name);
            assert!(!def.category.is_empty(), "`{}` needs a category", def.name);
            for param in &def.params {
                assert!(!param.doc.is_empty(), "`{}.{}` needs a doc line", def.name, param.name);
            }
        }
        // The catalogue is what editors and `wurld nodes --json` read.
        assert!(registry.catalog_json().contains("\"copy_to_points\""));
    }
}
