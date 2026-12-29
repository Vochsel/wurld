//! The graph file: nodes, wires and parameters as stable, hand-writable JSON.

use crate::error::GraphError;
use crate::param::{ParamDef, ParamSpec};
use crate::value::ValueType;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wurld_core::{Aabb, Camera};

/// The file format version this build reads and writes.
pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphKind {
    /// A plain graph.
    #[default]
    Graph,
    /// A reusable node, instanced elsewhere as `asset:<id>`.
    Asset,
    /// A world: its output is a scene.
    Place,
}

/// The header that makes a graph findable in the library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Meta {
    /// `<category>/<name>` for assets, the folder name for places.
    pub id: String,
    pub name: String,
    pub category: String,
    pub tags: Vec<String>,
    /// An SPDX identifier, such as `CC0-1.0`.
    pub licence: String,
    pub author: String,
    /// Where the design came from: a reference, survey or URL.
    pub source: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<Preview>,
    /// Approximate size with default parameters, for layout without cooking.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Aabb>,
}

/// How to frame the asset for a thumbnail.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Preview {
    pub camera: Camera,
}

/// An input of an asset, read inside it by an `input` node of the same name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphInput {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: ValueType,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub doc: String,
}

/// What a place adds to a graph. Paths are relative to the place file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlaceInfo {
    /// A legacy survey (`geo.json` beside `geo.bin`), if the place is measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survey: Option<String>,
    /// Story files that are shot in this place.
    pub stories: Vec<String>,
}

/// One or several source nodes for an input.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Wire {
    One(String),
    Many(Vec<String>),
}

impl Wire {
    pub fn sources(&self) -> &[String] {
        match self {
            Wire::One(source) => std::slice::from_ref(source),
            Wire::Many(sources) => sources,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    /// A registered node type, or `asset:<id>`.
    #[serde(rename = "type")]
    pub ty: String,
    /// Input name to the node (or nodes) it reads.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, Wire>,
    /// Only parameters that differ from the defaults need to be listed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, ParamSpec>,
    /// A note for people reading the file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Position in a node editor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<[f32; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    /// File format version: [`FORMAT_VERSION`].
    pub wurld: u32,
    #[serde(default)]
    pub kind: GraphKind,
    #[serde(default)]
    pub meta: Meta,
    /// Promoted parameters. Nodes read them with `ch("../name")`; a graph that
    /// instances this one as an asset sets them like any node's parameters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<ParamDef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<GraphInput>,
    /// Nodes by name. Names are unique and sorted in the file.
    pub nodes: BTreeMap<String, Node>,
    /// The node whose value is the result of the graph.
    pub output: String,
    /// The node an editor is showing, if it is not the output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<PlaceInfo>,
}

impl Graph {
    /// An empty graph whose output is yet to be added.
    pub fn new(output: &str) -> Self {
        Self {
            wurld: FORMAT_VERSION,
            kind: GraphKind::Graph,
            meta: Meta::default(),
            params: Vec::new(),
            inputs: Vec::new(),
            nodes: BTreeMap::new(),
            output: output.to_owned(),
            display: None,
            place: None,
        }
    }

    /// Parses and checks a graph file.
    pub fn from_json(text: &str) -> Result<Self, GraphError> {
        let graph: Graph = serde_json::from_str(text).map_err(|e| GraphError::File(e.to_string()))?;
        graph.check()?;
        Ok(graph)
    }

    /// The file text: two-space indented JSON with sorted nodes, so files diff well.
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).expect("a graph always serialises");
        text.push('\n');
        text
    }

    /// Checks what can be checked without a node registry: the version, that
    /// the output exists, wires lead to nodes, and names are well formed.
    pub fn check(&self) -> Result<(), GraphError> {
        if self.wurld != FORMAT_VERSION {
            return Err(GraphError::File(format!(
                "this is format version {}, but this build reads version {FORMAT_VERSION}",
                self.wurld
            )));
        }
        if !self.nodes.contains_key(&self.output) {
            return Err(GraphError::File(format!(
                "the output node `{}` does not exist",
                self.output
            )));
        }
        if let Some(display) = &self.display
            && !self.nodes.contains_key(display)
        {
            return Err(GraphError::File(format!("the display node `{display}` does not exist")));
        }
        for (name, node) in &self.nodes {
            if name.is_empty() || name.contains(['/', '.']) {
                return Err(GraphError::Node {
                    node: name.clone(),
                    message: "node names must not be empty or contain `/` or `.`".into(),
                });
            }
            for (input, wire) in &node.inputs {
                if let Some(missing) = wire.sources().iter().find(|s| !self.nodes.contains_key(*s)) {
                    return Err(GraphError::Input {
                        node: name.clone(),
                        input: input.clone(),
                        message: format!("there is no node `{missing}`"),
                    });
                }
            }
        }
        for (i, param) in self.params.iter().enumerate() {
            if self.params[..i].iter().any(|p| p.name == param.name) {
                return Err(GraphError::File(format!(
                    "the parameter `{}` is declared twice",
                    param.name
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"{
  "wurld": 1,
  "kind": "asset",
  "meta": { "id": "prop/crate", "name": "Crate", "category": "prop", "tags": ["wood"], "licence": "CC0-1.0" },
  "params": [{ "name": "size", "type": "float", "default": 1, "min": 0.2, "max": 3 }],
  "nodes": {
    "body": { "type": "box", "params": { "size": ["=ch('../size')", 1, 1] }, "ui": [0, 0] },
    "out": { "type": "null", "inputs": { "in": "body" } }
  },
  "output": "out"
}"#;

    #[test]
    fn files_round_trip() {
        let graph = Graph::from_json(FILE).unwrap();
        assert_eq!(graph.kind, GraphKind::Asset);
        assert_eq!(graph.meta.tags, ["wood"]);
        assert_eq!(graph.nodes["out"].inputs["in"].sources(), ["body"]);
        let text = graph.to_json();
        assert_eq!(Graph::from_json(&text).unwrap(), graph);
        assert_eq!(Graph::from_json(&text).unwrap().to_json(), text, "writing is stable");
    }

    #[test]
    fn mistakes_are_reported() {
        let error = |from: &str, to: &str| Graph::from_json(&FILE.replace(from, to)).unwrap_err().to_string();
        assert_eq!(
            error("\"wurld\": 1", "\"wurld\": 9"),
            "this is format version 9, but this build reads version 1"
        );
        assert_eq!(
            error("\"output\": \"out\"", "\"output\": \"end\""),
            "the output node `end` does not exist"
        );
        assert_eq!(
            error("\"in\": \"body\"", "\"in\": \"bdy\""),
            "node `out`, input `in`: there is no node `bdy`"
        );
        assert!(error("\"params\": { \"size\"", "\"parms\": { \"size\"").contains("unknown field `parms`"));
        assert!(error("\"ui\": [0, 0]", "\"ui\": 3").contains("line 7"));
    }
}
