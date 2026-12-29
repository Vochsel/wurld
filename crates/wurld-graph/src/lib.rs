//! Typed node graphs for WURLD.
//!
//! A [`Graph`] is a JSON file of nodes and wires. Each node has a type from
//! the [`Registry`] (or `asset:<id>`, another graph used as a node), inputs
//! wired to other nodes, and parameters that are literals or expressions. The
//! [`Evaluator`] cooks a graph into a [`Value`], reusing every result whose
//! inputs have not changed. See `docs/ARCHITECTURE.md` for the contract.

mod asset;
mod error;
mod eval;
pub mod expr;
mod graph;
mod node;
mod param;
mod value;
mod wrangle;

pub use asset::{AssetResolver, MemoryResolver, stamp_of};
#[cfg(not(target_arch = "wasm32"))]
pub use asset::{FsResolver, ScriptLoader, read_graph_file, set_script_loader};
pub use error::GraphError;
pub use eval::{CookContext, CookStats, Cooked, Evaluator, NodeStat, set_clock};
pub use expr::{Expr, ExprError, ExprValue, Program};
pub use graph::{FORMAT_VERSION, Graph, GraphInput, GraphKind, Meta, Node, PlaceInfo, Preview, Wire};
pub use node::{Cook, CookError, CookResult, InputDef, InputKind, NodeDef, Registry, Stamps};
pub use param::{PValue, ParamDef, ParamSpec, ParamType, Params};
pub use value::{FromValue, Value, ValueType};
