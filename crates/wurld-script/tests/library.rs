//! Every graph in the library, written as a script and evaluated again, is the
//! same graph; and every script in the library is what its compiled `.json` says.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use wurld_graph::Graph;
use wurld_script::{compile_file, compile_source, graph_hash, to_js};

fn library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn files(extension: &str) -> Vec<PathBuf> {
    let mut all = Vec::new();
    walk(&library(), &mut all);
    all.retain(|p| p.extension().is_some_and(|e| e == extension));
    all
}

#[test]
fn every_library_graph_round_trips_through_a_script() {
    let registry = wurld_nodes::registry();
    let mut graphs = 0;
    for path in files("json") {
        let text = std::fs::read_to_string(&path).unwrap();
        if !text.contains("\"wurld\"") || !text.contains("\"nodes\"") {
            continue;
        }
        let Ok(graph) = Graph::from_json(&text) else { continue };
        let script = to_js(&graph, &registry);
        let name = path.file_name().unwrap().to_string_lossy().replace(".json", ".js");
        let back = compile_source(&name, &script, Rc::new(|_: &str| Err("no imports".to_owned())))
            .unwrap_or_else(|e| panic!("{}: {e}\n{script}", path.display()));
        if back.graph != graph {
            let (a, b) = (graph.to_json(), back.graph.to_json());
            let line = a.lines().zip(b.lines()).find(|(a, b)| a != b);
            panic!("{}: the script makes a different graph: {line:?}", path.display());
        }
        assert_eq!(graph_hash(&back.graph), graph_hash(&graph));
        assert_eq!(back.lines.len(), graph.nodes.len(), "every node has a line");
        graphs += 1;
    }
    assert!(graphs > 50, "only {graphs} graphs found");
}

#[test]
fn every_library_script_matches_its_compiled_graph() {
    let scripts = files("js");
    assert!(scripts.len() >= 3, "the library's example scripts are missing");
    for path in scripts {
        let compiled = compile_file(&path).unwrap_or_else(|e| panic!("{e}"));
        let json = path.with_extension("json");
        let text = std::fs::read_to_string(&json).unwrap_or_default();
        assert!(
            text == compiled.graph.to_json(),
            "{} is not what {} makes; run `wurld build`",
            json.display(),
            path.display()
        );
    }
}

/// `tests/hashes.json` pins the graph hash of every script here and in the
/// library. `web/test/parity.mjs` evaluates the same scripts in Node and the
/// studio's smoke test in a browser; both must get these hashes.
/// After a deliberate change: WURLD_BLESS=1 cargo test -p wurld-script --test library
#[test]
fn script_hashes_are_pinned_for_the_browser() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut hashes = std::collections::BTreeMap::new();
    for path in files("js") {
        let name = format!("library/{}", path.strip_prefix(library()).unwrap().to_string_lossy());
        hashes.insert(
            name,
            graph_hash(&compile_file(&path).unwrap_or_else(|e| panic!("{e}")).graph),
        );
    }
    let maths = here.join("tests/parity/maths.js");
    let compiled = compile_file(&maths).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(compiled.files.len(), 2, "maths.js imports a module");
    hashes.insert("tests/parity/maths.js".to_owned(), graph_hash(&compiled.graph));
    let text = serde_json::to_string_pretty(&hashes).unwrap() + "\n";
    let pinned = here.join("tests/hashes.json");
    if std::env::var_os("WURLD_BLESS").is_some() {
        std::fs::write(&pinned, &text).unwrap();
    }
    assert!(
        std::fs::read_to_string(&pinned).unwrap_or_default() == text,
        "tests/hashes.json is out of date:\n{text}"
    );
}
