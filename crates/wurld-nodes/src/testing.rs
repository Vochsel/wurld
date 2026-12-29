//! Helpers for testing nodes. Cook a small graph and look at the result:
//!
//! ```
//! let geo = wurld_nodes::testing::cook_geometry(r#"{ "out": { "type": "box" } }"#);
//! assert_eq!(geo.num_points(), 8);
//! ```

use std::sync::Arc;
use wurld_core::Geometry;
use wurld_graph::{CookContext, Evaluator, Graph, GraphError, MemoryResolver, Value};

/// Cooks the node `out` of a graph given as the JSON of its `nodes` object,
/// at the given frame, with every produced geometry validated.
pub fn try_cook_at(nodes: &str, frame: f64) -> Result<Value, GraphError> {
    let graph = Graph::from_json(&format!(r#"{{ "wurld": 1, "nodes": {nodes}, "output": "out" }}"#))?;
    let mut evaluator = Evaluator::new(Arc::new(crate::registry()), Arc::new(MemoryResolver::new()));
    evaluator.validate = true;
    Ok(evaluator.cook(&Arc::new(graph), &CookContext::at_frame(frame))?.value)
}

/// Like [`try_cook_at`] at frame 0. Panics with the error if the cook fails.
pub fn cook(nodes: &str) -> Value {
    try_cook_at(nodes, 0.0).unwrap_or_else(|e| panic!("{e}"))
}

/// Like [`cook`], for a graph whose output is geometry.
pub fn cook_geometry(nodes: &str) -> Arc<Geometry> {
    match cook(nodes) {
        Value::Geometry(geometry) => geometry,
        other => panic!("expected geometry, got {}", other.summary()),
    }
}

/// The message of the error a graph fails with.
pub fn cook_error(nodes: &str) -> String {
    match try_cook_at(nodes, 0.0) {
        Err(error) => error.to_string(),
        Ok(value) => panic!("expected an error, got {}", value.summary()),
    }
}
