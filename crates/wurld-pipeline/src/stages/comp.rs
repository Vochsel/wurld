//! Comp: takes become finished frames. Each is graded with its shot's look,
//! dissolved across transitions and captioned, by the film library, which
//! finds every take in the cache the render stage filled.

use super::layout::take_cache;
use crate::media;
use crate::run::{Ctx, FilmRequest, Outcome, Stage};
use wurld_core::StableHasher;

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    super::render::key(ctx, hasher)?;
    hasher
        // Captions and transitions are laid on here, so the whole story counts.
        .u64(ctx.file_hash(&ctx.dir(Stage::Story).join("story.json")))
        .u64(ctx.file_hash(&ctx.dir(Stage::Lighting).join("look.json")))
        .str(ctx.shot.as_deref().unwrap_or(""));
    Ok(())
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let folder = ctx.dir(Stage::Comp);
    let story = super::render::story(ctx)?;
    let story_path = folder.join("story.json");
    crate::write_file(&story_path, story.to_json().as_bytes())?;
    // One shot alone is kept apart from the frames of the whole film.
    let (frames_dir, output, outputs) = match &ctx.shot {
        Some(id) => (
            folder.join("shots").join(id).join("frames"),
            Some(folder.join("shots").join(format!("{id}.mp4"))),
            vec![format!("comp/shots/{id}.mp4"), format!("comp/shots/{id}/frames")],
        ),
        None => (folder.join("frames"), None, vec!["comp/frames".to_owned()]),
    };
    if frames_dir.exists() {
        std::fs::remove_dir_all(&frames_dir).map_err(|e| format!("cannot clear {}: {e}", frames_dir.display()))?;
    }
    let result = ctx.backend.film(
        &FilmRequest {
            story: story_path,
            library: ctx.library.clone(),
            cache: take_cache(ctx),
            output,
            frames_dir: Some(frames_dir.clone()),
            size: (story.resolution[0], story.resolution[1]),
            samples: ctx.quality.samples,
            draft: ctx.quality.draft,
            shot: ctx.shot.clone(),
            look: Some(ctx.dir(Stage::Lighting).join("look.json")),
            jobs: ctx.jobs,
        },
        &|line| {
            // Reused takes are the expected case here; only say what is news.
            if !line.ends_with("reused") {
                ctx.say(Stage::Comp, line);
            }
        },
    )?;
    let written = media::frame_files(&frames_dir)?.len();
    Ok(Outcome {
        outputs,
        note: format!(
            "{written} frames graded{}",
            if result.rendered > 0 {
                format!(" ({} takes were missing and rendered here)", result.rendered)
            } else {
                String::new()
            }
        ),
        units: written as f64,
    })
}
