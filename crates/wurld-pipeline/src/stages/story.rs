//! Story: the treatment and the departments' overrides become one story file.

use crate::continuity;
use crate::grammar::{Resolved, Treatment, apply_overrides, inline_route_files};
use crate::qc::Finding;
use crate::run::{Ctx, Outcome, Stage, tree_digest};
use serde_json::{Value, json};
use std::path::PathBuf;
use wurld_anim::story::CameraMove;
use wurld_core::StableHasher;

/// The departments whose override files change the story itself.
const DEPARTMENTS: [&str; 5] = ["camera", "lighting", "animation", "fx", "edit"];

pub fn override_file(ctx: &Ctx, department: &str) -> PathBuf {
    ctx.folder.join("overrides").join(format!("{department}.json"))
}

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    hasher.u64(ctx.file_hash(&ctx.folder.join(&ctx.production.story)));
    for department in DEPARTMENTS {
        hasher.u64(ctx.file_hash(&override_file(ctx, department)));
    }
    // Routes a shot may name with `route_file`.
    hasher.u64(tree_digest(&ctx.folder.join("cameras")));
    let format = &ctx.production.format;
    hasher
        .f64(format.fps)
        .u64(format.resolution[0] as u64)
        .u64(format.resolution[1] as u64);
    let [low, high] = format.duration.unwrap_or([0.0, 0.0]);
    hasher.f64(low).f64(high);
    Ok(())
}

/// Reads the treatment, expands its templates, applies overrides and checks
/// continuity. Writes nothing.
pub fn resolve(ctx: &Ctx) -> Result<(Resolved, Vec<Finding>), String> {
    let path = ctx.folder.join(&ctx.production.story);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let text = inline_route_files(&text, &ctx.folder).map_err(|e| format!("{}: {e}", path.display()))?;
    let treatment = Treatment::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let format = &ctx.production.format;
    let mut resolved = treatment
        .resolve(format.fps, format.resolution)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    for department in DEPARTMENTS {
        let file = override_file(ctx, department);
        if !file.is_file() {
            continue;
        }
        let mut overrides: Value = crate::read_json(&file)?;
        if department == "lighting" {
            // `exposure` is a grade, not a story field; the lighting stage reads it.
            for section in ["all", "shots"] {
                let Some(map) = overrides.get_mut(section).and_then(Value::as_object_mut) else {
                    continue;
                };
                map.remove("exposure");
                for shot in map.values_mut().filter_map(Value::as_object_mut) {
                    shot.remove("exposure");
                }
            }
        }
        apply_overrides(&mut resolved.story, department, &overrides)?;
    }
    let findings = continuity::check(&resolved.story, &resolved.notes, format);
    Ok((resolved, findings))
}

/// What a camera move does, in a few words, for shot lists and storyboards.
pub fn describe_camera(camera: &CameraMove) -> String {
    fn name<T: serde::Serialize>(value: &T) -> String {
        serde_json::to_value(value)
            .ok()
            .and_then(|v| v.as_str().map(|s| s.replace('_', " ")))
            .unwrap_or_default()
    }
    match camera {
        CameraMove::View { view } => format!("view {view}"),
        CameraMove::Route { route, from, to, .. } => format!("route {route} {:.0}-{:.0}%", from * 100.0, to * 100.0),
        CameraMove::Orbit { from, to, .. } => format!("orbit {from:.0}-{to:.0} deg"),
        CameraMove::Keys { keys } => format!("{} keys", keys.len()),
        CameraMove::Frame {
            size,
            to_size,
            bearing,
            to_bearing,
            over,
            ..
        } => {
            let mut text = name(size);
            if let Some(to) = to_size.filter(|to| to != size) {
                text += &format!(" to {}", name(&to));
            }
            if over.is_some() {
                text += " over shoulder";
            } else {
                text += &format!(", from {bearing:.0}");
                if let Some(to) = to_bearing.filter(|to| (to - bearing).abs() > 0.5) {
                    text += &format!(" to {to:.0}");
                }
                text += " deg";
            }
            text
        }
    }
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let (mut resolved, findings) = resolve(ctx)?;
    // The cast's performances are place parameters of every shot in their place.
    let cast = super::performance::Performances::load(ctx)?;
    let mut acted = 0;
    for shot in resolved.story.beats.iter_mut().flat_map(|b| b.shots.iter_mut()) {
        if cast.params.is_empty() || !(cast.place.is_empty() || cast.place == shot.place) {
            continue;
        }
        acted += 1;
        for (param, performance) in &cast.params {
            shot.params
                .insert(param.clone(), wurld_graph::ParamSpec::Str(performance.clone()));
        }
    }
    let folder = ctx.dir(Stage::Story);
    crate::write_file(&folder.join("story.json"), resolved.story.to_json().as_bytes())?;
    crate::write_json(&folder.join("notes.json"), &resolved.notes)?;
    crate::write_json(
        &folder.join("continuity.json"),
        &json!({ "pacing": continuity::pacing_summary(&resolved.story), "findings": findings }),
    )?;
    // The shot list as a table, for people.
    let mut list = format!(
        "# {}\n\n{}\n\n| # | Shot | Beat | Template | Place | Start | Length | Camera |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n",
        if resolved.story.title.is_empty() {
            &resolved.story.id
        } else {
            &resolved.story.title
        },
        ctx.production.brief
    );
    let mut start = 0.0;
    for (i, shot) in resolved.story.shots().enumerate() {
        let note = resolved.notes.get(&shot.id).cloned().unwrap_or_default();
        list += &format!(
            "| {} | {} | {} | {} | {} | {:.1} s | {:.1} s | {} |\n",
            i + 1,
            shot.id,
            note.beat,
            if note.template.is_empty() { "-" } else { &note.template },
            shot.place,
            start,
            shot.duration,
            describe_camera(&shot.camera)
        );
        start += shot.duration;
    }
    crate::write_file(&folder.join("shots.md"), list.as_bytes())?;
    let shots = resolved.story.shots().count();
    Ok(Outcome {
        outputs: ["story.json", "notes.json", "continuity.json", "shots.md"]
            .map(|f| format!("story/{f}"))
            .to_vec(),
        note: format!(
            "{shots} shots, {:.1} s, {} continuity finding(s){}",
            resolved.story.duration(),
            findings.len(),
            if acted > 0 {
                format!(", {acted} with the cast's performances")
            } else {
                String::new()
            }
        ),
        units: shots as f64,
    })
}
