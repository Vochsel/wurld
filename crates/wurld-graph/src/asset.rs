//! Finding the graph behind `asset:<id>`.

use crate::error::GraphError;
use crate::graph::Graph;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Looks up asset graphs by id. Implementations cache: `resolve` is called
/// for every instance on every cook.
pub trait AssetResolver: Send + Sync {
    fn resolve(&self, id: &str) -> Result<Arc<Graph>, GraphError>;

    /// The ids of every asset available, sorted.
    fn list(&self) -> Vec<String>;
}

/// Assets held in memory: the resolver for wasm and for tests.
#[derive(Clone, Debug, Default)]
pub struct MemoryResolver {
    assets: BTreeMap<String, Arc<Graph>>,
}

impl MemoryResolver {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an asset under its `meta.id`.
    pub fn insert(&mut self, graph: Graph) {
        self.assets.insert(graph.meta.id.clone(), Arc::new(graph));
    }

    /// Parses and adds an asset file. Returns its id.
    pub fn insert_json(&mut self, text: &str) -> Result<String, GraphError> {
        let graph = Graph::from_json(text)?;
        let id = graph.meta.id.clone();
        self.insert(graph);
        Ok(id)
    }
}

impl AssetResolver for MemoryResolver {
    fn resolve(&self, id: &str) -> Result<Arc<Graph>, GraphError> {
        self.assets.get(id).cloned().ok_or_else(|| GraphError::Asset {
            id: id.to_owned(),
            message: "no such asset".into(),
        })
    }

    fn list(&self) -> Vec<String> {
        self.assets.keys().cloned().collect()
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod fs {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    /// Assets in a library folder: `asset:<id>` is the file `<library>/assets/<id>.json`.
    #[derive(Debug)]
    pub struct FsResolver {
        assets: PathBuf,
        cache: Mutex<BTreeMap<String, Arc<Graph>>>,
    }

    impl FsResolver {
        /// `library` is the folder that holds `assets/` and `places/`.
        pub fn new(library: impl AsRef<Path>) -> Self {
            Self {
                assets: library.as_ref().join("assets"),
                cache: Mutex::default(),
            }
        }

        /// The nearest `library` folder beside or above `start`.
        pub fn find_library(start: &Path) -> Option<PathBuf> {
            let start = start.canonicalize().ok()?;
            start
                .ancestors()
                .map(|dir| dir.join("library"))
                .find(|dir| dir.join("assets").is_dir())
        }
    }

    impl AssetResolver for FsResolver {
        fn resolve(&self, id: &str) -> Result<Arc<Graph>, GraphError> {
            let error = |message: String| GraphError::Asset {
                id: id.to_owned(),
                message,
            };
            let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(graph) = cache.get(id) {
                return Ok(graph.clone());
            }
            if id.is_empty() || id.split('/').any(|part| part.is_empty() || part.starts_with('.')) || id.contains('\\')
            {
                return Err(error("ids look like `category/name`".into()));
            }
            let path = self.assets.join(format!("{id}.json"));
            let text =
                std::fs::read_to_string(&path).map_err(|e| error(format!("cannot read {}: {e}", path.display())))?;
            let graph = Graph::from_json(&text).map_err(|e| error(format!("{}: {e}", path.display())))?;
            if graph.meta.id != id {
                return Err(error(format!("{} declares the id `{}`", path.display(), graph.meta.id)));
            }
            let graph = Arc::new(graph);
            cache.insert(id.to_owned(), graph.clone());
            Ok(graph)
        }

        fn list(&self) -> Vec<String> {
            fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) {
                let Ok(entries) = std::fs::read_dir(dir) else { return };
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let path = entry.path();
                    if path.is_dir() {
                        walk(&path, &format!("{prefix}{name}/"), out);
                    } else if let Some(stem) = name.strip_suffix(".json") {
                        out.push(format!("{prefix}{stem}"));
                    }
                }
            }
            let mut ids = Vec::new();
            walk(&self.assets, "", &mut ids);
            ids.sort();
            ids
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use fs::FsResolver;
