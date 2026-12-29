//! Thumbnails: every asset of a library shown in the studio, plus a contact sheet.

use crate::film::content_hash;
use crate::shoot::{StillOptions, shoot_scene};
use crate::{cook_scene, evaluator};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use wurld_core::{Image, StableHasher};
use wurld_graph::{AssetResolver, CookContext, FsResolver};
use wurld_render::comp;
use wurld_render::text::{Align, Font, Title};

/// Bump when thumbnails should all be made again.
const THUMB_VERSION: u64 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct ThumbOptions {
    /// Edge of the square thumbnails in pixels.
    pub size: u32,
    pub samples: u32,
    /// Where to write. The default is `thumbs` in the library.
    pub output: Option<PathBuf>,
    /// Only assets whose id contains this.
    pub filter: Option<String>,
    /// Render even when nothing changed.
    pub force: bool,
    /// Thumbnails per row of the contact sheet.
    pub columns: u32,
}

impl Default for ThumbOptions {
    fn default() -> Self {
        Self {
            size: 256,
            samples: 48,
            output: None,
            filter: None,
            force: false,
            columns: 6,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThumbReport {
    /// Asset ids rendered now.
    pub rendered: Vec<String>,
    /// Asset ids whose thumbnail was up to date.
    pub kept: Vec<String>,
    /// Asset ids that failed, with the reason.
    pub failed: Vec<(String, String)>,
    pub folder: PathBuf,
    pub sheet: Option<PathBuf>,
}

/// What `index.json` in the thumbnail folder records per asset.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Entry {
    file: String,
    name: String,
    /// Hash of what the picture was made from, as hex.
    hash: String,
}

/// Renders a thumbnail of every asset in `library` that is new or changed,
/// writes `index.json` and the contact sheet `contact.png`.
pub fn thumbs(library: &Path, options: &ThumbOptions, progress: &dyn Fn(&str)) -> Result<ThumbReport, String> {
    let folder = options.output.clone().unwrap_or_else(|| library.join("thumbs"));
    std::fs::create_dir_all(&folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    let index_path = folder.join("index.json");
    let mut index: BTreeMap<String, Entry> = std::fs::read_to_string(&index_path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let resolver = FsResolver::new(library);
    let mut evaluator = evaluator(library);
    let mut report = ThumbReport {
        folder: folder.clone(),
        ..Default::default()
    };
    let still = StillOptions {
        width: options.size,
        height: options.size,
        samples: options.samples,
        ..Default::default()
    };
    let ids: Vec<String> = resolver
        .list()
        .into_iter()
        .filter(|id| options.filter.as_ref().is_none_or(|f| id.contains(f.as_str())))
        .collect();
    for id in &ids {
        let result = (|| -> Result<bool, String> {
            let graph = resolver.resolve(id).map_err(|e| e.to_string())?;
            let scene = cook_scene(&Arc::clone(&graph), &mut evaluator, &CookContext::default())?;
            let mut hasher = StableHasher::new();
            hasher
                .u64(THUMB_VERSION)
                .u64(content_hash(&scene))
                .u64(options.size as u64)
                .u64(options.samples as u64);
            let hash = format!("{:016x}", hasher.finish());
            let file = format!("{id}.png");
            let path = folder.join(&file);
            if !options.force && path.is_file() && index.get(id).is_some_and(|e| e.hash == hash) {
                return Ok(false);
            }
            let shot = shoot_scene(&scene, &still, 0.0, None)?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
            }
            let bytes = wurld_io::encode_png(&shot.picture).map_err(|e| e.to_string())?;
            std::fs::write(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            index.insert(
                id.clone(),
                Entry {
                    file,
                    name: graph.meta.name.clone(),
                    hash,
                },
            );
            Ok(true)
        })();
        match result {
            Ok(true) => {
                progress(&format!("rendered {id}"));
                report.rendered.push(id.clone());
            }
            Ok(false) => report.kept.push(id.clone()),
            Err(error) => {
                progress(&format!("FAILED   {id}: {error}"));
                report.failed.push((id.clone(), error));
            }
        }
    }
    // Forget assets that no longer exist (only when the whole library was visited).
    if options.filter.is_none() {
        let known: std::collections::BTreeSet<String> = resolver.list().into_iter().collect();
        index.retain(|id, _| known.contains(id));
    }
    let text = serde_json::to_string_pretty(&index).map_err(|e| e.to_string())? + "\n";
    std::fs::write(&index_path, text).map_err(|e| format!("cannot write {}: {e}", index_path.display()))?;

    // The contact sheet shows everything in the index, whether rendered now or before.
    let mut tiles = Vec::new();
    for (id, entry) in &index {
        if let Ok(bytes) = std::fs::read(folder.join(&entry.file))
            && let Ok(png) = wurld_io::decode_png(&bytes)
        {
            tiles.push((id.clone(), png.to_image()));
        }
    }
    if !tiles.is_empty() {
        let sheet = contact_sheet(&tiles, options.columns.max(1), options.size.clamp(96, 256));
        let path = folder.join("contact.png");
        let bytes = wurld_io::encode_png(&sheet).map_err(|e| e.to_string())?;
        std::fs::write(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        report.sheet = Some(path);
    }
    Ok(report)
}

/// Lays labelled pictures out in a grid. `tile` is the edge of each picture in the sheet.
pub fn contact_sheet(tiles: &[(String, Image)], columns: u32, tile: u32) -> Image {
    let gap = (tile / 16).max(4);
    let label = (tile / 7).max(14);
    let rows = (tiles.len() as u32).div_ceil(columns);
    let (cell_w, cell_h) = (tile + gap, tile + label + gap);
    let mut sheet = Image::new(columns * cell_w + gap, rows * cell_h + gap);
    sheet.pixels.fill([0.012, 0.012, 0.014, 1.0]);
    let font = Font::builtin();
    let (sheet_w, sheet_h) = (sheet.width as f32, sheet.height as f32);
    for (i, (id, picture)) in tiles.iter().enumerate() {
        let (column, row) = (i as u32 % columns, i as u32 / columns);
        let (x, y) = (gap + column * cell_w, gap + row * cell_h);
        let small = if (picture.width, picture.height) == (tile, tile) {
            picture.clone()
        } else {
            comp::resize(picture, tile, tile)
        };
        comp::paste(&mut sheet, &small, x, y);
        let title = Title {
            text: id.clone(),
            size: label as f32 * 0.62 / sheet_h,
            x: (x as f32 + 2.0) / sheet_w,
            y: (y + tile) as f32 / sheet_h + label as f32 * 0.5 / sheet_h,
            align: Align::Left,
            color: wurld_core::Vec3::splat(0.62),
            max_width: tile as f32 / sheet_w,
            ..Default::default()
        };
        title.draw(&mut sheet, font, 1.0);
    }
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_sheets_grid_and_label() {
        let red = Image {
            width: 64,
            height: 64,
            pixels: vec![[1.0, 0.0, 0.0, 1.0]; 64 * 64],
        };
        let tiles: Vec<(String, Image)> = (0..5).map(|i| (format!("rock/stone-{i}"), red.clone())).collect();
        let sheet = contact_sheet(&tiles, 3, 96);
        assert_eq!(sheet.width, 3 * 102 + 6);
        assert_eq!(sheet.height, 2 * (96 + 14 + 6) + 6);
        assert_eq!(sheet.get(20, 20)[0], 1.0, "pictures are scaled into their cells");
        assert!(sheet.get(3 * 102, 150)[0] < 0.1, "the sixth cell is empty");
        // The label under the first tile has light pixels.
        let lit = (0..96).any(|x| (102..116).any(|y| sheet.get(6 + x, y)[1] > 0.3));
        assert!(lit);
    }
}
