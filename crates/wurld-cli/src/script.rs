//! Graphs written as scripts: loading them with the script line of each node
//! at hand, compiling them to the `.json` beside them, and the reverse.
//!
//! A script (`place.js`) is the source; the graph file beside it
//! (`place.json`) is its compiled form, which is what the library index, the
//! browser and the pipeline's caches read. Every command of `wurld` that is
//! given either file evaluates the script, so a stale compiled file is never
//! cooked here; `wurld build` rewrites the compiled files, and `wurld make`
//! does that first for the scripts it will read.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use wurld_graph::{Graph, GraphError};
use wurld_script::Compiled;

/// A graph file that was opened, and the script it came from if it was written as one.
pub struct Opened {
    pub graph: Arc<Graph>,
    pub script: Option<Compiled>,
}

impl Opened {
    /// An error of checking or cooking, with the script line of its node in
    /// front when there is one: ``place.js:14:19: node `spots`, parameter `count`: ...``.
    pub fn explain(&self, error: &GraphError) -> String {
        match &self.script {
            Some(script) if script.line_of(error).is_some() => script.locate(error).to_string(),
            _ => error.to_string(),
        }
    }
}

/// The script behind a graph path: the path itself if it is `.js`, or a `.js` beside a `.json`.
pub fn script_for(file: &Path) -> Option<PathBuf> {
    if file.extension().is_some_and(|e| e == "js") {
        return Some(file.to_path_buf());
    }
    let beside = file.with_extension("js");
    (file.extension().is_some_and(|e| e == "json") && beside.is_file()).then_some(beside)
}

/// Reads a graph from a `.json` file or a script.
pub fn open_file(file: &Path) -> Result<Opened, String> {
    if let Some(script) = script_for(file) {
        let compiled = wurld_script::compile_file(&script).map_err(|e| e.to_string())?;
        return Ok(Opened {
            graph: Arc::new(compiled.graph.clone()),
            script: Some(compiled),
        });
    }
    let text = std::fs::read_to_string(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let graph = Graph::from_json(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(Opened {
        graph: Arc::new(graph),
        script: None,
    })
}

/// Every `.js` file under the given files and folders, sorted. Folders named
/// `node_modules` and hidden ones are skipped.
pub fn find_scripts(paths: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(path: &Path, out: &mut Vec<PathBuf>) {
        if path.is_dir() {
            let Ok(entries) = std::fs::read_dir(path) else { return };
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if !name.starts_with('.') && name != "node_modules" {
                    walk(&entry.path(), out);
                }
            }
        } else if path.extension().is_some_and(|e| e == "js") {
            out.push(path.to_path_buf());
        }
    }
    let mut scripts = Vec::new();
    for path in paths {
        walk(path, &mut scripts);
    }
    scripts.sort();
    scripts.dedup();
    scripts
}

/// What [`build`] did with one script.
#[derive(Clone, Debug, PartialEq)]
pub enum Built {
    /// The compiled file was already what the script makes.
    Current,
    /// The compiled file was written (or, when only checking, would be).
    Written,
    /// A module other scripts import: it exports no graph of its own.
    Module,
    Failed(String),
}

/// Compiles scripts to the `.json` beside them. With `check`, writes nothing
/// and reports what is out of date.
pub fn build(scripts: &[PathBuf], check: bool) -> Vec<(PathBuf, Built)> {
    scripts
        .iter()
        .map(|script| {
            let built = match wurld_script::compile_file(script) {
                Ok(compiled) => {
                    let json = script.with_extension("json");
                    let text = compiled.graph.to_json();
                    if std::fs::read_to_string(&json).is_ok_and(|old| old == text) {
                        Built::Current
                    } else if check {
                        Built::Written
                    } else {
                        match std::fs::write(&json, text) {
                            Ok(()) => Built::Written,
                            Err(e) => Built::Failed(format!("cannot write {}: {e}", json.display())),
                        }
                    }
                }
                Err(e) if e.message.contains("must `export default`") => Built::Module,
                Err(e) => Built::Failed(e.to_string()),
            };
            (script.clone(), built)
        })
        .collect()
}
