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

    /// The bytes of a data file a node asks for with [`crate::Cook::data`]:
    /// a survey, an image, a table. `path` is relative to the library folder
    /// and uses `/`, such as `places/teven/survey/geo.bin`. Data files are
    /// treated as immutable: a node's hash covers the path, not the bytes, so
    /// clear the evaluator's cache after replacing a file under the same name.
    /// The default implementation has no data.
    fn data(&self, path: &str) -> Result<Arc<[u8]>, GraphError> {
        Err(GraphError::Asset {
            id: path.to_owned(),
            message: "this resolver holds no data files".into(),
        })
    }
}

/// True if a data path is relative, uses `/` and stays inside the library.
#[cfg(any(test, not(target_arch = "wasm32")))]
fn data_path_is_safe(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains(':')
        && path.split('/').all(|part| !part.is_empty() && !part.starts_with('.'))
}

/// Assets held in memory: the resolver for wasm and for tests.
#[derive(Clone, Debug, Default)]
pub struct MemoryResolver {
    assets: BTreeMap<String, Arc<Graph>>,
    data: BTreeMap<String, Arc<[u8]>>,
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

    /// Adds a data file under its library path, such as
    /// `places/teven/survey/geo.bin`. In wasm the host fetches the bytes and
    /// hands them over before cooking.
    pub fn insert_data(&mut self, path: &str, bytes: impl Into<Arc<[u8]>>) {
        self.data.insert(path.to_owned(), bytes.into());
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

    fn data(&self, path: &str) -> Result<Arc<[u8]>, GraphError> {
        self.data.get(path).cloned().ok_or_else(|| GraphError::Asset {
            id: path.to_owned(),
            message: "no such data file; add it with `insert_data`".into(),
        })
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
        library: PathBuf,
        assets: PathBuf,
        cache: Mutex<BTreeMap<String, Arc<Graph>>>,
        data: Mutex<BTreeMap<String, Arc<[u8]>>>,
    }

    impl FsResolver {
        /// `library` is the folder that holds `assets/` and `places/`.
        pub fn new(library: impl AsRef<Path>) -> Self {
            Self {
                library: library.as_ref().to_owned(),
                assets: library.as_ref().join("assets"),
                cache: Mutex::default(),
                data: Mutex::default(),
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

        fn data(&self, path: &str) -> Result<Arc<[u8]>, GraphError> {
            let error = |message: String| GraphError::Asset {
                id: path.to_owned(),
                message,
            };
            let mut cache = self.data.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(bytes) = cache.get(path) {
                return Ok(bytes.clone());
            }
            if !data_path_is_safe(path) {
                return Err(error(
                    "data paths are relative to the library, like `places/teven/survey/geo.bin`".into(),
                ));
            }
            let file = self.library.join(path);
            let bytes: Arc<[u8]> = std::fs::read(&file)
                .map_err(|e| error(format!("cannot read {}: {e}", file.display())))?
                .into();
            cache.insert(path.to_owned(), bytes.clone());
            Ok(bytes)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use fs::FsResolver;

#[cfg(test)]
mod data_tests {
    use super::*;

    #[test]
    fn memory_resolver_serves_data_files() {
        let mut resolver = MemoryResolver::new();
        resolver.insert_data("places/x/table.bin", vec![1u8, 2, 3]);
        assert_eq!(&*resolver.data("places/x/table.bin").unwrap(), &[1, 2, 3]);
        let error = resolver.data("places/x/missing.bin").unwrap_err().to_string();
        assert!(error.contains("places/x/missing.bin"), "{error}");
    }

    #[test]
    fn data_paths_stay_inside_the_library() {
        for good in ["a.bin", "places/teven/survey/geo.json"] {
            assert!(data_path_is_safe(good), "{good}");
        }
        for bad in ["", "/etc/passwd", "../x", "a/../b", "a//b", "a\\b", "c:/x", ".hidden"] {
            assert!(!data_path_is_safe(bad), "{bad}");
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn fs_resolver_reads_data_beside_assets() {
        let library = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
        let resolver = FsResolver::new(library);
        let bytes = resolver.data("places/pebble-flat/place.json").unwrap();
        assert!(bytes.starts_with(b"{"));
        assert!(resolver.data("../Cargo.toml").is_err());
        assert!(resolver.data("places/none.bin").is_err());
    }
}
