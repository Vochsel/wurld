use thiserror::Error;

/// Everything that can go wrong loading, checking or cooking a graph. Node
/// names are paths: `forest/trunk` is the node `trunk` inside the asset node `forest`.
#[derive(Clone, Debug, PartialEq, Error)]
pub enum GraphError {
    #[error("{0}")]
    File(String),
    #[error("node `{node}`: {message}")]
    Node { node: String, message: String },
    #[error("node `{node}`, parameter `{param}`: {message}")]
    Param {
        node: String,
        param: String,
        message: String,
    },
    #[error("node `{node}`, input `{input}`: {message}")]
    Input {
        node: String,
        input: String,
        message: String,
    },
    #[error("cycle: {0}")]
    Cycle(String),
    #[error("asset `{id}`: {message}")]
    Asset { id: String, message: String },
    #[error("node `{node}` failed to cook: {message}")]
    Cook { node: String, message: String },
}
