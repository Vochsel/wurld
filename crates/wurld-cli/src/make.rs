//! `wurld make`, `status` and `review`: productions run by `wurld_pipeline`.
//!
//! The pipeline does not render; it asks a backend. This is the backend: the
//! film and thumbnail functions of this crate.

use crate::device::Device;
use crate::film::{FilmOptions, Look, film};
use crate::thumbs::{ThumbOptions, thumbs};
use std::path::Path;
use wurld_pipeline::run::{Backend, FilmRequest, FilmResult};

/// Renders for the pipeline with this crate's film and thumbnail code, on the CPU.
pub struct CliBackend;

impl Backend for CliBackend {
    fn film(&self, request: &FilmRequest, progress: &(dyn Fn(&str) + Sync)) -> Result<FilmResult, String> {
        DeviceBackend(Device::Cpu).film(request, progress)
    }

    fn thumbnail(&self, library: &Path, asset: &str, size: u32, samples: u32, folder: &Path) -> Result<(), String> {
        DeviceBackend(Device::Cpu).thumbnail(library, asset, size, samples, folder)
    }
}

/// [`CliBackend`] with the films' takes path traced on a device (`wurld make --device`).
/// Thumbnails stay on the CPU: they are small, and shared between machines.
pub struct DeviceBackend(pub Device);

impl Backend for DeviceBackend {
    fn film(&self, request: &FilmRequest, progress: &(dyn Fn(&str) + Sync)) -> Result<FilmResult, String> {
        let look: Option<Look> = match &request.look {
            Some(path) => {
                let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
                Some(serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?)
            }
            None => None,
        };
        let options = FilmOptions {
            output: request.output.clone(),
            cache: Some(request.cache.clone()),
            frames_dir: request.frames_dir.clone(),
            size: Some(request.size),
            samples: request.samples,
            draft: request.draft,
            shot: request.shot.clone(),
            jobs: request.jobs.max(1),
            look,
            device: self.0,
            ..Default::default()
        };
        let report = film(&request.story, &request.library, &options, progress)?;
        Ok(FilmResult {
            frames: report.frames,
            rendered: report.rendered,
            reused: report.reused,
            seconds: report.seconds,
        })
    }

    fn thumbnail(&self, library: &Path, asset: &str, size: u32, samples: u32, folder: &Path) -> Result<(), String> {
        let options = ThumbOptions {
            size,
            samples,
            output: Some(folder.to_path_buf()),
            filter: Some(asset.to_owned()),
            ..Default::default()
        };
        let report = thumbs(library, &options, &|_| {})?;
        match report.failed.iter().find(|(id, _)| id == asset) {
            Some((_, reason)) => Err(reason.clone()),
            None if folder.join(format!("{asset}.png")).is_file() => Ok(()),
            None => Err("no thumbnail was written".into()),
        }
    }
}

/// A production named on the command line: a folder, its `production.json`,
/// or the id of a production in the library.
pub fn find_production(name: &Path, library: &Path) -> std::path::PathBuf {
    if name.exists() {
        name.to_path_buf()
    } else {
        library.join("productions").join(name)
    }
}
