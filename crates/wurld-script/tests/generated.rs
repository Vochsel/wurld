//! The generated files are current: `wurld.js`, `wurld.d.ts` and `nodes.rs`
//! say what the node registry says. After changing a node or `runtime.js`:
//!
//!   wurld script-api          (or WURLD_BLESS=1 cargo test -p wurld-script --test generated)

use std::path::Path;

#[test]
fn generated_files_are_current() {
    let registry = wurld_nodes::registry();
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut stale = Vec::new();
    for (file, text) in wurld_script::api::files(&registry) {
        let path = crate_dir.join(file);
        if std::fs::read_to_string(&path).unwrap_or_default() != text {
            if std::env::var_os("WURLD_BLESS").is_some() {
                std::fs::write(&path, text).unwrap();
            } else {
                stale.push(file);
            }
        }
    }
    assert!(stale.is_empty(), "out of date: {stale:?}; run `wurld script-api`");
}
