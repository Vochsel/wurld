//! WURLD graphs written as code.
//!
//! The graph file (JSON) stays what the engine cooks, caches and ships. This
//! crate is how people and agents write one:
//!
//! - [`Script`]: a typed, chainable builder in Rust (`script.grid().columns(8)`),
//!   with a method for every node type and parameter (generated: [`nodes`]).
//! - [`compile_file`] and [`compile_source`]: a `.js` file evaluated against
//!   `wurld.js` by an embedded engine (feature `js`). The browser evaluates the
//!   same file with the same `wurld.js` and gets the same graph.
//! - [`to_js`]: any graph written back as a readable script.
//! - [`api`]: `wurld.js`, `wurld.d.ts` and `nodes.rs`, generated from the registry.
//!
//! See "Scripts" in `docs/ARCHITECTURE.md`.

pub mod api;
mod builder;
#[cfg(feature = "js")]
mod js;
#[rustfmt::skip]
pub mod nodes;
mod to_js;

pub use builder::{Arg, Expr, Flag, NodeRef, Num, ParamRef, Script, Text, Vec3Arg, Wires, expr};
#[cfg(feature = "js")]
pub use js::{Reader, compile_source};
pub use nodes::Chain;
pub use to_js::to_js;

use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use wurld_graph::{Graph, GraphError};

/// The script library, as checked in: the runtime and the node catalogue.
pub fn wurld_js() -> &'static str {
    include_str!("../js/wurld.js")
}

/// Its TypeScript declarations.
pub fn wurld_dts() -> &'static str {
    include_str!("../js/wurld.d.ts")
}

/// What every host runs before a script, to take away what a script must not reach.
pub const HARDEN_JS: &str = include_str!("../js/harden.js");

/// A mistake in a script, with where it is.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ScriptError {
    /// The script file, as a path under the root it was read from. Empty if unknown.
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub line: u32,
    #[serde(default)]
    pub column: u32,
    pub message: String,
}

impl ScriptError {
    pub fn plain(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            ..Self::default()
        }
    }

    /// Reads `file:line:column: message`.
    pub fn parse(text: &str) -> Option<Self> {
        let (position, message) = text.split_once(": ")?;
        let mut parts = position.rsplitn(3, ':');
        let column = parts.next()?.parse().ok()?;
        let line = parts.next()?.parse().ok()?;
        Some(Self {
            file: parts.next()?.to_owned(),
            line,
            column,
            message: message.to_owned(),
        })
    }
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.file.is_empty(), self.line) {
            (true, _) => write!(f, "{}", self.message),
            (false, 0) => write!(f, "{}: {}", self.file, self.message),
            (false, line) => write!(f, "{}:{line}:{}: {}", self.file, self.column, self.message),
        }
    }
}

impl std::error::Error for ScriptError {}

/// Where in a script a node was made.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Line {
    pub file: String,
    pub line: u32,
    #[serde(default)]
    pub column: u32,
}

/// A script's result: the graph, and for each node the line that made it.
#[derive(Clone, Debug, PartialEq)]
pub struct Compiled {
    pub graph: Graph,
    pub lines: BTreeMap<String, Line>,
    /// The scripts read: the entry first, then what it imported.
    pub files: Vec<String>,
}

impl Compiled {
    /// Reads what `wurld.js` hands back: `{ "graph": ..., "lines": ... }`.
    pub fn from_json(text: &str) -> Result<Self, ScriptError> {
        #[derive(Deserialize)]
        struct Output {
            graph: serde_json::Value,
            #[serde(default)]
            lines: BTreeMap<String, Line>,
        }
        let output: Output = serde_json::from_str(text).map_err(|e| ScriptError::plain(e.to_string()))?;
        let mut compiled = Compiled {
            graph: Graph::new(""),
            lines: output.lines,
            files: Vec::new(),
        };
        let graph: Graph = serde_json::from_value(output.graph)
            .map_err(|e| ScriptError::plain(format!("the script made a graph that cannot be read: {e}")))?;
        graph.check().map_err(|e| compiled.locate(&e))?;
        compiled.graph = graph;
        Ok(compiled)
    }

    /// The line that made the node a graph error is in or under, if the script made it.
    pub fn line_of(&self, error: &GraphError) -> Option<&Line> {
        let node = match error {
            GraphError::Node { node, .. }
            | GraphError::Param { node, .. }
            | GraphError::Input { node, .. }
            | GraphError::Cook { node, .. } => node,
            _ => return None,
        };
        let top = node.split(['/', ' ']).next().unwrap_or(node);
        self.lines.get(top)
    }

    /// A check or cook error with the script line of its node in front:
    /// `place.js:14:19: node `spots`, parameter `count`: ...`.
    pub fn locate(&self, error: &GraphError) -> ScriptError {
        let line = self.line_of(error).cloned().unwrap_or_default();
        ScriptError {
            file: line.file,
            line: line.line,
            column: line.column,
            message: error.to_string(),
        }
    }
}

/// A fingerprint of a graph: of its file as canonical JSON, so the same graph has
/// the same hash however it was written, natively and in the browser.
pub fn graph_hash(graph: &Graph) -> String {
    // A script cannot write -0 (JSON has it, JavaScript's JSON does not), so it counts as 0.
    fn settle(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Number(n) if n.as_f64() == Some(0.0) => *value = 0.into(),
            serde_json::Value::Array(items) => items.iter_mut().for_each(settle),
            serde_json::Value::Object(map) => map.values_mut().for_each(settle),
            _ => {}
        }
    }
    let mut value = serde_json::to_value(graph).unwrap_or_default();
    settle(&mut value);
    let mut hasher = wurld_core::hash::StableHasher::new();
    hasher.bytes(value.to_string().as_bytes());
    format!("{:016x}", hasher.finish())
}

/// Evaluates a script file. It may import `"wurld"` and scripts under `root`
/// (the nearest `library` folder above it, else its own folder).
#[cfg(all(feature = "js", not(target_arch = "wasm32")))]
pub fn compile_file(path: &std::path::Path) -> Result<Compiled, ScriptError> {
    let cannot = |e: std::io::Error| ScriptError::plain(format!("cannot read {}: {e}", path.display()));
    let full = path.canonicalize().map_err(cannot)?;
    let folder = full.parent().unwrap_or(&full).to_path_buf();
    let root = full
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|n| n == "library") && dir.join("assets").is_dir())
        .map_or(folder, std::path::Path::to_path_buf);
    let name = full
        .strip_prefix(&root)
        .unwrap_or(&full)
        .to_string_lossy()
        .replace('\\', "/");
    let source = std::fs::read_to_string(&full).map_err(cannot)?;
    let read_root = root.clone();
    let read: Reader = std::rc::Rc::new(move |name: &str| {
        let file = read_root.join(name);
        std::fs::read_to_string(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))
    });
    // Errors name files as the user gave them: the entry by its own path.
    let shown = |file: &str| {
        if file == name || file.is_empty() {
            path.display().to_string()
        } else {
            root.join(file).display().to_string()
        }
    };
    let mut compiled = compile_source(&name, &source, read).map_err(|mut e| {
        e.file = shown(&e.file);
        e
    })?;
    for line in compiled.lines.values_mut() {
        line.file = shown(&line.file);
    }
    compiled.files = compiled
        .files
        .iter()
        .map(|f| root.join(f).display().to_string())
        .collect();
    Ok(compiled)
}

/// Lets everything that reads graph files read scripts too: a `.js` file, or
/// a `.json` path with a `.js` beside it, is evaluated. Call once at start.
#[cfg(all(feature = "js", not(target_arch = "wasm32")))]
pub fn install() {
    wurld_graph::set_script_loader(|path| {
        compile_file(path)
            .map(|compiled| compiled.graph)
            .map_err(|e| GraphError::File(e.to_string()))
    });
}

/// The functions of `Math` that scripts get from WURLD instead of their engine,
/// so a number a script computes has the same bits everywhere.
pub const MATH: [&str; 22] = [
    "sin", "cos", "tan", "asin", "acos", "atan", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh", "exp", "expm1",
    "log", "log2", "log10", "log1p", "cbrt", "atan2", "pow", "hypot",
];

/// `MATH[op]` of `a` (and `b`, for the last three).
pub fn math(op: usize, a: f64, b: f64) -> f64 {
    match MATH.get(op).copied().unwrap_or_default() {
        "sin" => libm::sin(a),
        "cos" => libm::cos(a),
        "tan" => libm::tan(a),
        "asin" => libm::asin(a),
        "acos" => libm::acos(a),
        "atan" => libm::atan(a),
        "sinh" => libm::sinh(a),
        "cosh" => libm::cosh(a),
        "tanh" => libm::tanh(a),
        "asinh" => libm::asinh(a),
        "acosh" => libm::acosh(a),
        "atanh" => libm::atanh(a),
        "exp" => libm::exp(a),
        "expm1" => libm::expm1(a),
        "log" => libm::log(a),
        "log2" => libm::log2(a),
        "log10" => libm::log10(a),
        "log1p" => libm::log1p(a),
        "cbrt" => libm::cbrt(a),
        "atan2" => libm::atan2(a, b),
        "pow" => libm::pow(a, b),
        "hypot" => libm::hypot(a, b),
        _ => f64::NAN,
    }
}
