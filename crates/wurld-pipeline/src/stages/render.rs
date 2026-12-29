//! Render: every take of every shot, path traced into the take cache. The
//! film library decides take by take what is already there, so a stopped
//! render carries on where it was. Each shot also has a key of its own:
//! shots that did not change are not even looked at.

use super::layout::take_cache;
use crate::run::{Ctx, FilmRequest, Outcome, Stage};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use wurld_anim::Story;
use wurld_core::StableHasher;

/// What is kept about a rendered shot, in `render/shots/<id>.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShotRecord {
    pub key: String,
    pub place: String,
    pub frames: u64,
    pub rendered: usize,
    pub reused: usize,
    pub seconds: f64,
}

/// The story at this run's frame rate and size.
pub fn story(ctx: &Ctx) -> Result<Story, String> {
    ctx.story_at(ctx.fps(), ctx.size())
}

/// A hash of everything that decides the pictures of one shot.
pub fn shot_key(ctx: &Ctx, story: &Story, index: usize) -> u64 {
    let shots: Vec<_> = story.shots().collect();
    let mut hasher = StableHasher::new();
    let mut add = |index: usize| {
        // Captions are laid on in comp; they do not change a take.
        let mut bare = shots[index].clone();
        bare.captions.clear();
        hasher
            .str(&serde_json::to_string(&bare).unwrap_or_default())
            .u64(ctx.place_digest(&bare.place));
    };
    add(index);
    // A shot that fades in is dissolved from the one before, which runs on under it.
    if index > 0 && !matches!(shots[index].transition, wurld_anim::story::Transition::Cut) {
        add(index - 1);
    }
    let (w, h) = (story.resolution[0], story.resolution[1]);
    hasher
        .f64(story.fps)
        .u64(w as u64)
        .u64(h as u64)
        .u64(ctx.quality.samples as u64)
        .u64(ctx.quality.draft as u64);
    hasher.finish()
}

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    let story = story(ctx)?;
    for (index, shot) in story.shots().enumerate() {
        if ctx.shot.as_ref().is_none_or(|only| *only == shot.id) {
            hasher.u64(shot_key(ctx, &story, index));
        }
    }
    Ok(())
}

fn record_path(ctx: &Ctx, id: &str) -> PathBuf {
    ctx.dir(Stage::Render).join("shots").join(format!("{id}.json"))
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let folder = ctx.dir(Stage::Render);
    let story = story(ctx)?;
    let story_path = folder.join("story.json");
    crate::write_file(&story_path, story.to_json().as_bytes())?;
    if let Some(only) = &ctx.shot
        && !story.shots().any(|s| s.id == *only)
    {
        let known: Vec<&str> = story.shots().map(|s| s.id.as_str()).collect();
        return Err(format!("the story has no shot `{only}`; it has: {}", known.join(", ")));
    }
    let (mut frames, mut rendered, mut kept) = (0, 0, 0);
    let quality = ctx.quality.name.name();
    for (index, shot) in story.shots().enumerate() {
        if ctx.shot.as_ref().is_some_and(|only| *only != shot.id) {
            continue;
        }
        let key = format!("{:016x}", shot_key(ctx, &story, index));
        let path = record_path(ctx, &shot.id);
        if let Ok(record) = crate::read_json::<ShotRecord>(&path)
            && record.key == key
        {
            ctx.say(Stage::Render, &format!("shot {}: unchanged", shot.id));
            frames += record.frames;
            kept += 1;
            continue;
        }
        let result = ctx.backend.film(
            &FilmRequest {
                story: story_path.clone(),
                library: ctx.library.clone(),
                cache: take_cache(ctx),
                output: None,
                frames_dir: None,
                size: (story.resolution[0], story.resolution[1]),
                samples: ctx.quality.samples,
                draft: ctx.quality.draft,
                shot: Some(shot.id.clone()),
                look: None,
                jobs: ctx.jobs,
            },
            &|line| ctx.say(Stage::Render, line),
        )?;
        // Only takes that were really rendered teach what a frame costs.
        if result.rendered > 0 && result.reused == 0 {
            ctx.record_cost(
                &format!("render/{quality}/{}", shot.place),
                result.seconds,
                result.rendered as f64,
            );
        }
        crate::write_json(
            &path,
            &ShotRecord {
                key,
                place: shot.place.clone(),
                frames: result.frames,
                rendered: result.rendered,
                reused: result.reused,
                seconds: result.seconds,
            },
        )?;
        frames += result.frames;
        rendered += result.rendered;
        ctx.say(
            Stage::Render,
            &format!(
                "shot {}: {} frames, {} takes rendered, {} reused, {:.0} s",
                shot.id, result.frames, result.rendered, result.reused, result.seconds
            ),
        );
    }
    Ok(Outcome {
        outputs: vec!["render/story.json".to_owned(), "render/shots".to_owned()],
        note: format!(
            "{frames} frames at {}x{}, {} samples: {rendered} takes rendered, {kept} shot(s) unchanged",
            story.resolution[0], story.resolution[1], ctx.quality.samples
        ),
        // The stage's own cost is not learnt per frame: see the per-place costs.
        units: 0.0,
    })
}
