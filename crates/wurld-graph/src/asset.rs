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

    /// A fingerprint of a data file's bytes, or 0 if it cannot be read. The
    /// planner mixes it into the hash of a node that declares the file with
    /// [`crate::NodeDef::reads_data`], so replacing the file recooks the node
    /// and everything downstream. The default hashes the bytes on every call;
    /// resolvers that can tell cheaply whether a file changed should remember
    /// the answer.
    fn data_stamp(&self, path: &str) -> u64 {
        self.data(path).map_or(0, |bytes| stamp_of(&bytes))
    }
}

/// The fingerprint [`AssetResolver::data_stamp`] gives for these bytes.
pub fn stamp_of(bytes: &[u8]) -> u64 {
    let mut hasher = wurld_core::hash::StableHasher::new();
    hasher.u64(bytes.len() as u64).bytes(bytes);
    hasher.finish()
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
    stamps: BTreeMap<String, u64>,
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
        let bytes = bytes.into();
        self.stamps.insert(path.to_owned(), stamp_of(&bytes));
        self.data.insert(path.to_owned(), bytes);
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

    fn data_stamp(&self, path: &str) -> u64 {
        self.stamps.get(path).copied().unwrap_or(0)
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod fs {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    /// Turns a script file into the graph it makes.
    pub type ScriptLoader = fn(&Path) -> Result<Graph, GraphError>;

    static SCRIPT_LOADER: std::sync::OnceLock<ScriptLoader> = std::sync::OnceLock::new();

    /// Teaches [`read_graph_file`] and [`FsResolver`] to read graphs written as
    /// scripts (`.js`). The engine that runs them lives in `wurld-script`, which
    /// depends on this crate; a program that has it calls
    /// `wurld_script::install()` once at start. Later calls change nothing.
    pub fn set_script_loader(loader: ScriptLoader) {
        let _ = SCRIPT_LOADER.set(loader);
    }

    /// Reads a graph from a `.json` file or, with a script loader installed, a
    /// `.js` file. A script beside a `.json` path (`place.js` beside
    /// `place.json`) is the source the JSON was compiled from, and is read
    /// instead, so a stale compiled file is never cooked.
    pub fn read_graph_file(path: &Path) -> Result<Graph, GraphError> {
        let is_script = path.extension().is_some_and(|e| e == "js");
        let script = if is_script {
            path.to_path_buf()
        } else {
            path.with_extension("js")
        };
        match SCRIPT_LOADER.get() {
            Some(loader) if is_script || script.is_file() => loader(&script),
            None if is_script => Err(GraphError::File(format!(
                "{}: this program cannot run scripts; compile it with `wurld build`",
                path.display()
            ))),
            _ => {
                let text = std::fs::read_to_string(path)
                    .map_err(|e| GraphError::File(format!("cannot read {}: {e}", path.display())))?;
                Graph::from_json(&text).map_err(|e| GraphError::File(format!("{}: {e}", path.display())))
            }
        }
    }

    /// A data file's length, modification time and content hash.
    type Stamp = (u64, Option<std::time::SystemTime>, u64);

    /// Assets in a library folder: `asset:<id>` is the file `<library>/assets/<id>.json`.
    #[derive(Debug)]
    pub struct FsResolver {
        library: PathBuf,
        assets: PathBuf,
        cache: Mutex<BTreeMap<String, Arc<Graph>>>,
        data: Mutex<BTreeMap<String, Arc<[u8]>>>,
        /// Per data file: its length and modification time when last hashed, and the hash.
        stamps: Mutex<BTreeMap<String, Stamp>>,
    }

    impl FsResolver {
        /// `library` is the folder that holds `assets/` and `places/`.
        pub fn new(library: impl AsRef<Path>) -> Self {
            Self {
                library: library.as_ref().to_owned(),
                assets: library.as_ref().join("assets"),
                cache: Mutex::default(),
                data: Mutex::default(),
                stamps: Mutex::default(),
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
            // `<id>.js` beside or instead of `<id>.json` is the asset's source and wins.
            let path = self.assets.join(format!("{id}.json"));
            let graph = read_graph_file(&path).map_err(|e| error(e.to_string()))?;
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
                    } else if let Some(stem) = name.strip_suffix(".json").or_else(|| name.strip_suffix(".js")) {
                        out.push(format!("{prefix}{stem}"));
                    }
                }
            }
            let mut ids = Vec::new();
            walk(&self.assets, "", &mut ids);
            ids.sort();
            ids.dedup();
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

        fn data_stamp(&self, path: &str) -> u64 {
            if !data_path_is_safe(path) {
                return 0;
            }
            // The file's length and modification time say whether it changed
            // since it was last hashed; only then is it read again.
            let Ok(meta) = std::fs::metadata(self.library.join(path)) else {
                return 0;
            };
            let seen = (meta.len(), meta.modified().ok());
            {
                let stamps = self.stamps.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(&(len, modified, stamp)) = stamps.get(path)
                    && (len, modified) == seen
                {
                    return stamp;
                }
            }
            self.data.lock().unwrap_or_else(|e| e.into_inner()).remove(path);
            let stamp = self.data(path).map_or(0, |bytes| stamp_of(&bytes));
            self.stamps
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(path.to_owned(), (seen.0, seen.1, stamp));
            stamp
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use fs::{FsResolver, ScriptLoader, read_graph_file, set_script_loader};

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
    fn data_stamps_follow_the_bytes() {
        let mut resolver = MemoryResolver::new();
        assert_eq!(
            resolver.data_stamp("places/x/table.bin"),
            0,
            "a missing file stamps as 0"
        );
        resolver.insert_data("places/x/table.bin", vec![1u8, 2, 3]);
        let first = resolver.data_stamp("places/x/table.bin");
        assert_eq!(first, stamp_of(&[1, 2, 3]));
        resolver.insert_data("places/x/table.bin", vec![1u8, 2, 4]);
        assert_ne!(resolver.data_stamp("places/x/table.bin"), first);

        let folder = std::env::temp_dir().join(format!("wurld-stamp-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("data")).unwrap();
        std::fs::write(folder.join("data/a.bin"), [1u8, 2, 3]).unwrap();
        let files = FsResolver::new(&folder);
        let before = files.data_stamp("data/a.bin");
        assert_eq!(before, first);
        // A different length is always noticed, whatever the clock's resolution.
        std::fs::write(folder.join("data/a.bin"), [1u8, 2, 3, 4]).unwrap();
        assert_ne!(files.data_stamp("data/a.bin"), before);
        assert_eq!(
            &*files.data("data/a.bin").unwrap(),
            &[1, 2, 3, 4],
            "and the new bytes are served"
        );
        assert_eq!(files.data_stamp("../etc/passwd"), 0);
        std::fs::remove_dir_all(&folder).unwrap();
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
