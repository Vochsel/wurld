//! Assets: every place a shot uses is planned (which finds anything missing
//! or miswired without cooking), and every asset in those places is listed
//! with its licence and a thumbnail.

use crate::media;
use crate::qc::{Finding, Fix, Severity};
use crate::run::{Ctx, Outcome, Stage};
use crate::scene::Places;
use crate::sheet::{Tile, sheet};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use wurld_core::{Image, StableHasher};
use wurld_graph::{AssetResolver, FsResolver, Graph};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AssetEntry {
    pub id: String,
    pub name: String,
    pub licence: String,
    /// The thumbnail, relative to the run folder; empty if there is none.
    pub thumb: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AssetReport {
    /// Place id to the asset ids it uses, directly or inside other assets.
    pub places: BTreeMap<String, Vec<String>>,
    pub assets: Vec<AssetEntry>,
    pub findings: Vec<Finding>,
}

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    let story = ctx.story()?;
    for shot in story.shots() {
        // Parameters can change what a place asks for, so the cook settings count.
        hasher
            .str(&shot.place)
            .str(&serde_json::to_string(&shot.cook_context(0.0, 24.0).overrides).unwrap_or_default())
            .u64(ctx.place_digest(&shot.place));
    }
    hasher
        .u64(ctx.quality.thumb_size as u64)
        .u64(ctx.quality.thumb_samples as u64);
    Ok(())
}

/// The assets a graph uses, and those they use, by id. Missing ones are returned as errors.
fn used(graph: &Graph, resolver: &FsResolver, found: &mut BTreeSet<String>, missing: &mut BTreeMap<String, String>) {
    for node in graph.nodes.values() {
        let Some(id) = node.ty.strip_prefix("asset:") else {
            continue;
        };
        if !found.insert(id.to_owned()) {
            continue;
        }
        match resolver.resolve(id) {
            Ok(asset) => used(&asset, resolver, found, missing),
            Err(error) => {
                missing.insert(id.to_owned(), error.to_string());
            }
        }
    }
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let folder = ctx.dir(Stage::Assets);
    let story = ctx.story()?;
    let resolver = FsResolver::new(&ctx.library);
    let mut places = Places::new(&ctx.library);
    let mut report = AssetReport::default();
    let mut all = BTreeSet::new();
    let error = |check: &str, shot: &str, message: String, suggestion: &str| Finding {
        check: check.to_owned(),
        severity: Severity::Error,
        shot: shot.to_owned(),
        message,
        fix: Some(Fix {
            department: "story".into(),
            suggestion: suggestion.to_owned(),
            patch: None,
        }),
        ..Default::default()
    };
    for shot in story.shots() {
        if !report.places.contains_key(&shot.place) {
            let mut found = BTreeSet::new();
            let mut missing = BTreeMap::new();
            match places.graph(&shot.place) {
                Ok(graph) => used(&graph, &resolver, &mut found, &mut missing),
                Err(message) => {
                    report.findings.push(error(
                        "missing_place",
                        &shot.id,
                        message,
                        "use a place that exists under library/places, or add it under the production's places/",
                    ));
                }
            }
            for (id, message) in missing {
                report.findings.push(error(
                    "missing_asset",
                    &shot.id,
                    format!("the place `{}` uses the asset `{id}`: {message}", shot.place),
                    "author the asset (see the wurld-asset skill) or change the place",
                ));
            }
            all.extend(found.iter().cloned());
            report.places.insert(shot.place.clone(), found.into_iter().collect());
        }
        // Planning with the shot's own parameters finds bad wires, types and expressions.
        if report.places[&shot.place].is_empty() && report.findings.iter().any(|f| f.check == "missing_place") {
            continue;
        }
        if let Err(message) = places.check(shot, story.fps) {
            report.findings.push(error(
                "place_error",
                &shot.id,
                message,
                "fix the place graph, or the shot's `params`, `hour` or `weather`",
            ));
        }
    }
    // Thumbnails: the library's own where it has one, rendered here otherwise.
    let mut tiles = Vec::new();
    let mut rendered = 0;
    for id in &all {
        let Ok(asset) = resolver.resolve(id) else { continue };
        let mut entry = AssetEntry {
            id: id.clone(),
            name: asset.meta.name.clone(),
            licence: asset.meta.licence.clone(),
            thumb: String::new(),
        };
        if entry.licence.is_empty() {
            report.findings.push(Finding {
                check: "licence".into(),
                severity: Severity::Warning,
                message: format!("the asset `{id}` states no licence"),
                ..Default::default()
            });
        }
        let stock = ctx.library.join("thumbs").join(format!("{id}.png"));
        let own = folder.join("thumbs").join(format!("{id}.png"));
        let picture: Option<Image> = if stock.is_file() {
            media::read_png(&stock).ok().inspect(|image| {
                let _ = media::write_png(&own, image);
            })
        } else {
            let made = ctx.backend.thumbnail(
                &ctx.library,
                id,
                ctx.quality.thumb_size,
                ctx.quality.thumb_samples,
                &folder.join("thumbs"),
            );
            match made {
                Ok(()) => {
                    rendered += 1;
                    media::read_png(&own).ok()
                }
                Err(message) => {
                    report.findings.push(Finding {
                        check: "thumbnail".into(),
                        severity: Severity::Warning,
                        message: format!("no thumbnail of `{id}`: {message}"),
                        ..Default::default()
                    });
                    None
                }
            }
        };
        if let Some(image) = picture {
            entry.thumb = format!("assets/thumbs/{id}.png");
            tiles.push(Tile::new(image, id.clone(), entry.licence.clone()));
        }
        report.assets.push(entry);
    }
    let mut outputs = vec!["assets/assets.json".to_owned()];
    if !tiles.is_empty() {
        let heading = format!("{}  |  assets in {} place(s)", ctx.production.id, report.places.len());
        media::write_png(&folder.join("assets.png"), &sheet(&heading, &tiles, 6, 128))?;
        outputs.push("assets/assets.png".to_owned());
    }
    crate::write_json(&folder.join("assets.json"), &report)?;
    let errors: Vec<&Finding> = report
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .collect();
    if let Some(first) = errors.first() {
        return Err(format!(
            "{} problem(s), listed in assets/assets.json; the first: {}",
            errors.len(),
            first.message
        ));
    }
    Ok(Outcome {
        outputs,
        note: format!(
            "{} place(s) planned, {} asset(s), {} thumbnail(s) rendered",
            report.places.len(),
            report.assets.len(),
            rendered
        ),
        units: story.shots().count() as f64,
    })
}
