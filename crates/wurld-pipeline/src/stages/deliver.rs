//! Deliver: what leaves the building. The film with its sound, a poster, a
//! contact sheet, the places as GLB if asked, and a report of the run.

use super::edit::Edl;
use super::sound::SoundReport;
use crate::media;
use crate::run::{Ctx, Manifest, Outcome, Stage};
use crate::scene::Places;
use crate::sheet::{Tile, sheet, timecode};
use serde_json::{Value, json};
use wurld_core::{StableHasher, Vec3};
use wurld_render::text::{Font, Title};

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    super::edit::key(ctx, hasher)?;
    super::sound::key(ctx, hasher)?;
    hasher
        .str(&serde_json::to_string(&ctx.production.deliverables).unwrap_or_default())
        .str(&ctx.production.brief);
    for place in &ctx.production.deliverables.glb {
        hasher.u64(ctx.place_digest(place));
    }
    Ok(())
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let folder = ctx.dir(Stage::Deliver);
    let want = &ctx.production.deliverables;
    let story = super::render::story(ctx)?;
    let edl: Edl = crate::read_json(&ctx.dir(Stage::Edit).join("edl.json"))?;
    let sound: SoundReport = crate::read_json(&ctx.dir(Stage::Sound).join("sound.json"))?;
    let frames = media::frame_files(&ctx.dir(Stage::Comp).join("frames"))?;
    let mut outputs = Vec::new();
    let mut files = Vec::new();
    let mut add = |name: &str, outputs: &mut Vec<String>| {
        let bytes = std::fs::metadata(folder.join(name)).map_or(0, |m| m.len());
        files.push(json!({ "file": format!("deliver/{name}"), "bytes": bytes }));
        outputs.push(format!("deliver/{name}"));
    };
    if want.film {
        media::mux(
            &ctx.dir(Stage::Edit).join("picture.mp4"),
            &ctx.dir(Stage::Sound).join("mix.wav"),
            &folder.join("film.mp4"),
        )?;
        add("film.mp4", &mut outputs);
    }
    let shots: Vec<_> = edl.segments.iter().filter(|s| s.kind == "shot").collect();
    let comp_frame = |film_frame: u64| -> Result<wurld_core::Image, String> {
        let index = (film_frame.saturating_sub(edl.lead) as usize).min(frames.len().saturating_sub(1));
        media::read_png(&frames[index])
    };
    if let Some(poster) = &want.poster {
        // The middle of the named shot, or of the longest.
        let segment = shots
            .iter()
            .find(|s| s.name == *poster)
            .or_else(|| shots.iter().max_by_key(|s| s.to - s.from))
            .ok_or("there are no shots to make a poster from")?;
        let mut image = comp_frame((segment.from + segment.to) / 2)?;
        let title = if ctx.production.title.is_empty() {
            &story.title
        } else {
            &ctx.production.title
        };
        Title {
            text: title.clone(),
            size: 0.11,
            y: 0.8,
            shadow: 0.8,
            color: Vec3::splat(0.96),
            ..Default::default()
        }
        .draw(&mut image, Font::builtin(), 1.0);
        media::write_png(&folder.join("poster.png"), &image)?;
        add("poster.png", &mut outputs);
    }
    if want.contact_sheet {
        // Three frames a shot: a quarter, a half and three quarters of the way through.
        let mut tiles = Vec::new();
        for segment in &shots {
            for quarter in 1..=3 {
                let frame = segment.from + (segment.to - segment.from) * quarter / 4;
                tiles.push(Tile::new(
                    comp_frame(frame)?,
                    if quarter == 1 {
                        segment.name.clone()
                    } else {
                        String::new()
                    },
                    format!("frame {frame}  {}", timecode(frame as f64 / edl.fps)),
                ));
            }
        }
        let heading = format!(
            "{}  |  {}  |  {}x{} at {} fps, {:.1} s",
            ctx.production.id,
            ctx.quality.name.name(),
            edl.size[0],
            edl.size[1],
            edl.fps,
            edl.seconds
        );
        media::write_png(&folder.join("contact.png"), &sheet(&heading, &tiles, 6, 240))?;
        add("contact.png", &mut outputs);
    }
    if !want.glb.is_empty() {
        let mut places = Places::new(&ctx.library);
        for place in &want.glb {
            // As the first shot in the place sees it, at its first moment.
            let shot = story
                .shots()
                .find(|s| s.place == *place)
                .ok_or_else(|| format!("deliverables.glb asks for `{place}`, but no shot is set there"))?;
            let scene = places.scene(shot, 0.0, story.fps)?;
            let bytes = wurld_io::export_glb(&scene).map_err(|e| format!("{place}: {e}"))?;
            let name = format!("{place}.glb");
            crate::write_file(&folder.join(&name), &bytes)?;
            add(&name, &mut outputs);
        }
    }
    if want.report {
        let manifest: Manifest = crate::read_json(&ctx.out.join("manifest.json")).unwrap_or_default();
        let continuity: Value = crate::read_json(&ctx.dir(Stage::Story).join("continuity.json")).unwrap_or(Value::Null);
        let stages: Vec<Value> = Stage::ALL
            .iter()
            .filter_map(|stage| {
                let record = manifest.stages.get(stage.name())?;
                Some(json!({ "stage": stage.name(), "seconds": record.seconds, "note": record.note }))
            })
            .collect();
        let report = json!({
            "production": ctx.production.id,
            "title": ctx.production.title,
            "brief": ctx.production.brief,
            "quality": ctx.quality.name.name(),
            "size": edl.size,
            "fps": edl.fps,
            "frames": edl.frames,
            "seconds": edl.seconds,
            "samples": ctx.quality.samples,
            "shots": shots.iter().map(|s| json!({ "id": s.name, "from": s.from, "to": s.to })).collect::<Vec<_>>(),
            "pacing": continuity["pacing"],
            "sound": sound,
            "stages": stages,
            "files": files,
        });
        crate::write_json(&folder.join("report.json"), &report)?;
        let mut text = format!(
            "# {}\n\n{}\n\n- Quality: {} ({}x{} at {} fps, {} samples)\n- Length: {:.1} s, {} frames, {} shots\n- Sound: {:.1} LUFS (target {:.0}), peak {:.1} dB, {} cue(s)\n\n## Stages\n\n| Stage | Time | Result |\n| --- | --- | --- |\n",
            if ctx.production.title.is_empty() {
                &ctx.production.id
            } else {
                &ctx.production.title
            },
            ctx.production.brief,
            ctx.quality.name.name(),
            edl.size[0],
            edl.size[1],
            edl.fps,
            ctx.quality.samples,
            edl.seconds,
            edl.frames,
            shots.len(),
            sound.lufs,
            sound.target_lufs,
            sound.peak_db,
            sound.cues
        );
        for stage in &stages {
            text += &format!(
                "| {} | {} | {} |\n",
                stage["stage"].as_str().unwrap_or_default(),
                crate::cost::human(stage["seconds"].as_f64().unwrap_or(0.0)),
                stage["note"].as_str().unwrap_or_default()
            );
        }
        text += "\n## Files\n\n";
        for file in report["files"].as_array().into_iter().flatten() {
            text += &format!(
                "- `{}` ({} kB)\n",
                file["file"].as_str().unwrap_or_default(),
                file["bytes"].as_u64().unwrap_or(0) / 1000
            );
        }
        text += "\nThe stage times are of the run that last made each stage. Automated review is in `qc/qc.json`; read it with `wurld review`.\n";
        crate::write_file(&folder.join("report.md"), text.as_bytes())?;
        outputs.push("deliver/report.json".to_owned());
        outputs.push("deliver/report.md".to_owned());
    }
    Ok(Outcome {
        note: format!(
            "{} file(s): {}",
            outputs.len(),
            outputs
                .iter()
                .map(|o| o.trim_start_matches("deliver/"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        outputs,
        units: edl.frames as f64,
    })
}
