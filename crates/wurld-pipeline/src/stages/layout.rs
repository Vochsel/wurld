//! Layout: the film roughed out before anything costs much. An animatic at a
//! few frames a second, a storyboard sheet with three panels a shot, and what
//! the rough frames measure: how bright each shot is and which way its
//! subject crosses the screen.

use super::{frame_span, starts};
use crate::grammar::ShotNote;
use crate::media;
use crate::qc::{Finding, Fix, Severity, picture_stats};
use crate::run::{Ctx, FilmRequest, Outcome, Stage};
use crate::scene::Places;
use crate::sheet::{Tile, sheet};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use wurld_anim::framing::project;
use wurld_anim::story::{CameraMove, Shot, Subject, Transition};
use wurld_core::StableHasher;

/// What layout measured in one shot.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShotLayout {
    pub id: String,
    /// Mean luma of the rough frames, 0 to 1.
    pub luma: f32,
    /// Where the subject is in the picture a third of the way in: x and y from -1 to 1.
    pub subject_at: Option<[f32; 2]>,
    /// How fast the subject crosses the picture, in frame widths a second:
    /// positive is towards screen right.
    pub screen_speed: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub fps: f64,
    pub size: [u32; 2],
    pub shots: Vec<ShotLayout>,
    pub findings: Vec<Finding>,
}

/// Where takes are kept: one cache for every quality of a production.
pub fn take_cache(ctx: &Ctx) -> PathBuf {
    ctx.out.parent().unwrap_or(&ctx.out).join("cache")
}

/// The subject of a shot: what its camera frames, or what its note names.
pub fn subject_of(shot: &Shot, note: Option<&ShotNote>) -> Option<Subject> {
    match &shot.camera {
        CameraMove::Frame { subject, .. } => Some(subject.clone()),
        _ => note
            .filter(|n| !n.subject.is_empty())
            .map(|n| Subject::Group(n.subject.clone())),
    }
}

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    let story = ctx.story()?;
    hasher.str(&story.to_json());
    hasher.u64(ctx.file_hash(&ctx.dir(Stage::Story).join("notes.json")));
    let (w, h) = ctx.quality.layout_size(&ctx.production.format);
    hasher
        .u64(w as u64)
        .u64(h as u64)
        .f64(ctx.quality.layout_fps)
        .u64(ctx.quality.layout_samples as u64);
    let mut places: Vec<&str> = story.shots().map(|s| s.place.as_str()).collect();
    places.sort();
    places.dedup();
    for place in places {
        hasher.u64(ctx.place_digest(place));
    }
    Ok(())
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let folder = ctx.dir(Stage::Layout);
    let size = ctx.quality.layout_size(&ctx.production.format);
    let fps = ctx.quality.layout_fps;
    let story = ctx.story_at(fps, size)?;
    let notes = ctx.notes()?;
    let story_path = folder.join("animatic.story.json");
    crate::write_file(&story_path, story.to_json().as_bytes())?;
    let frames_dir = folder.join("frames");
    if frames_dir.exists() {
        std::fs::remove_dir_all(&frames_dir).map_err(|e| format!("cannot clear {}: {e}", frames_dir.display()))?;
    }
    let result = ctx.backend.film(
        &FilmRequest {
            story: story_path,
            library: ctx.library.clone(),
            cache: take_cache(ctx),
            output: Some(folder.join("animatic.mp4")),
            frames_dir: Some(frames_dir.clone()),
            size,
            samples: ctx.quality.layout_samples,
            draft: true,
            shot: None,
            look: None,
            jobs: ctx.jobs,
        },
        &|line| ctx.say(Stage::Layout, line),
    )?;
    let frames = media::frame_files(&frames_dir)?;

    // The storyboard: the first, middle and last rough frame of every shot.
    let mut tiles = Vec::new();
    let mut layout = Layout {
        fps,
        size: [size.0, size.1],
        ..Default::default()
    };
    let mut places = Places::new(&ctx.library);
    let aspect = size.0 as f32 / size.1 as f32;
    for (i, (shot, start)) in story.shots().zip(starts(&story)).enumerate() {
        let (first, end) = frame_span(start, shot.duration, fps);
        let last = end
            .saturating_sub(1)
            .max(first)
            .min(frames.len().saturating_sub(1) as u64);
        let first = first.min(last);
        // A panel inside a fade or dissolve shows the transition, not the shot.
        let lead = match shot.transition {
            Transition::Fade { seconds } => (seconds * fps).ceil() as u64,
            Transition::Cut => 0,
        };
        let first = (first + lead).min(last);
        let picks = [first, (first + last) / 2, last];
        let note = notes.get(&shot.id);
        let template = note.map_or("", |n| n.template.as_str());
        let mut luma = 0.0;
        for (panel, &frame) in picks.iter().enumerate() {
            let image = media::read_png(&frames[frame as usize])?;
            luma += picture_stats(&image).mean / 3.0;
            let label = match panel {
                0 => format!("{}  {}", i + 1, shot.id),
                1 => format!(
                    "{} in {}",
                    if template.is_empty() { "shot" } else { template },
                    shot.place
                ),
                _ => format!("{:.1} s from {}", shot.duration, crate::sheet::timecode(start)),
            };
            let detail = match panel {
                0 => super::story::describe_camera(&shot.camera),
                1 => shot
                    .captions
                    .first()
                    .map_or(String::new(), |c| format!("\"{}\"", c.text)),
                _ => String::new(),
            };
            tiles.push(Tile::new(image, label, detail));
        }
        let mut measured = ShotLayout {
            id: shot.id.clone(),
            luma,
            ..Default::default()
        };
        // Which way the subject crosses the screen: measured, so it holds for any camera move.
        if let Some(subject) = subject_of(shot, note) {
            let (a, b) = (shot.duration * 0.3, (shot.duration * 0.3 + 0.5).min(shot.duration));
            let mut at = |local: f64| -> Result<Option<(f32, f32)>, String> {
                let scene = places.scene(shot, local, story.fps)?;
                let Ok(bounds) = subject.bounds(&scene) else {
                    return Ok(None);
                };
                let camera = shot.camera_for(&scene, local, aspect)?;
                Ok(project(&camera, aspect, bounds.centre()))
            };
            if let (Some(before), Some(after)) = (at(a)?, at(b)?)
                && b > a
            {
                measured.subject_at = Some([before.0, before.1]);
                measured.screen_speed = Some(((after.0 - before.0) as f64 * 0.5 / (b - a)) as f32);
            }
        }
        layout.shots.push(measured);
    }
    // Screen direction: a subject that crosses the screen one way in a shot
    // and the other way in the next seems to have turned back.
    let shots: Vec<&Shot> = story.shots().collect();
    for i in 1..shots.len() {
        let (a, b) = (&layout.shots[i - 1], &layout.shots[i]);
        let same = shots[i - 1].place == shots[i].place
            && subject_of(shots[i - 1], notes.get(&shots[i - 1].id)) == subject_of(shots[i], notes.get(&shots[i].id));
        if let (true, Some(before), Some(after)) = (same, a.screen_speed, b.screen_speed)
            && before.abs() > 0.02
            && after.abs() > 0.02
            && before.signum() != after.signum()
        {
            let way = |speed: f32| if speed > 0.0 { "right" } else { "left" };
            layout.findings.push(Finding {
                check: "screen_direction".into(),
                severity: Severity::Warning,
                shot: b.id.clone(),
                value: Some(after as f64),
                message: format!(
                    "the subject moves screen-{} in `{}` and screen-{} in `{}`",
                    way(before),
                    a.id,
                    way(after),
                    b.id
                ),
                fix: Some(Fix {
                    department: "camera".into(),
                    suggestion: format!(
                        "shoot `{}` from the other side of the subject's path, or cut to a shot along the path between the two",
                        b.id
                    ),
                    patch: None,
                }),
                ..Default::default()
            });
        }
    }
    let title = format!(
        "{}  |  storyboard  |  {} shots, {:.1} s",
        if story.title.is_empty() {
            &story.id
        } else {
            &story.title
        },
        shots.len(),
        story.duration()
    );
    media::write_png(&folder.join("storyboard.png"), &sheet(&title, &tiles, 3, 320))?;
    crate::write_json(&folder.join("layout.json"), &layout)?;
    Ok(Outcome {
        outputs: ["storyboard.png", "animatic.mp4", "layout.json", "frames"]
            .map(|f| format!("layout/{f}"))
            .to_vec(),
        note: format!(
            "{} rough frames at {}x{} ({} rendered, {} reused), {} finding(s)",
            result.frames,
            size.0,
            size.1,
            result.rendered,
            result.reused,
            layout.findings.len()
        ),
        // A run that reused its takes says nothing about what rendering costs.
        units: if result.reused == 0 { result.frames as f64 } else { 0.0 },
    })
}
