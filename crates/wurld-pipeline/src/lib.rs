//! Productions: films made by a pipeline of stages.
//!
//! A production is a folder holding `production.json` (the brief, the look,
//! the format and what to deliver), a story and optional overrides per
//! department. [`make`] runs the stages as a dependency graph. Each stage has
//! a key hashed from everything that decides its result; a stage whose key is
//! unchanged is not run again, so a run that is stopped or a production that
//! is edited only redoes what is new. Every stage writes files a person or an
//! agent can open. See `docs/ARCHITECTURE.md`, "Pipeline".
//!
//! This crate does not render films itself. The host gives it a [`Backend`]
//! (the `wurld` command passes the film and thumbnail functions of
//! `wurld_cli`), which keeps the dependency pointing one way.

pub mod continuity;
pub mod cost;
pub mod grammar;
pub mod media;
pub mod production;
pub mod qc;
pub mod review;
pub mod run;
pub mod scene;
pub mod sheet;
pub mod sound;
pub mod stages;

pub use production::{Production, Quality, QualityName};
pub use qc::{Finding, Severity};
pub use run::{Backend, FilmRequest, FilmResult, MakeOptions, MakeReport, Stage, make, status};

use std::path::Path;

/// Reads a JSON file into a type, naming the file in any error.
pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes a value as pretty JSON, beside first and then renamed, so a run
/// that is interrupted never leaves half a file.
pub fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())? + "\n";
    write_file(path, text.as_bytes())
}

/// Writes bytes atomically, creating the folder.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    }
    let partial = path.with_extension(format!(
        "{}.partial",
        path.extension().and_then(|e| e.to_str()).unwrap_or("tmp")
    ));
    std::fs::write(&partial, bytes).map_err(|e| format!("cannot write {}: {e}", partial.display()))?;
    std::fs::rename(&partial, path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}
