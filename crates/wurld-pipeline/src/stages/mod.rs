//! The stages. Each has a `key` (a hash of everything that decides its
//! result), a `run` that writes its folder, and an estimate of its cost.

pub mod animation;
pub mod assets;
pub mod comp;
pub mod deliver;
pub mod edit;
pub mod fx;
pub mod layout;
pub mod lighting;
pub mod performance;
pub mod qc;
pub mod render;
pub mod sound;
pub mod story;

use crate::cost::Estimate;
use crate::run::{Ctx, Outcome, Stage};
use wurld_anim::Story;
use wurld_core::StableHasher;

/// The key of a stage. It may read what the stages it needs have written.
pub fn key(stage: Stage, ctx: &Ctx) -> Result<u64, String> {
    let mut hasher = StableHasher::new();
    hasher.str(stage.name());
    match stage {
        Stage::Performance => performance::key(ctx, &mut hasher),
        Stage::Story => story::key(ctx, &mut hasher).map(|()| {
            hasher.u64(ctx.file_hash(&ctx.dir(Stage::Performance).join("performance.json")));
        }),
        Stage::Layout => layout::key(ctx, &mut hasher),
        Stage::Assets => assets::key(ctx, &mut hasher),
        Stage::Animation => animation::key(ctx, &mut hasher),
        Stage::Fx => fx::key(ctx, &mut hasher),
        Stage::Lighting => lighting::key(ctx, &mut hasher),
        Stage::Render => render::key(ctx, &mut hasher),
        Stage::Comp => comp::key(ctx, &mut hasher),
        Stage::Edit => edit::key(ctx, &mut hasher),
        Stage::Sound => sound::key(ctx, &mut hasher),
        Stage::Deliver => deliver::key(ctx, &mut hasher),
        Stage::Qc => qc::key(ctx, &mut hasher),
    }?;
    Ok(hasher.finish())
}

pub fn run(stage: Stage, ctx: &Ctx) -> Result<Outcome, String> {
    match stage {
        Stage::Performance => performance::run(ctx),
        Stage::Story => story::run(ctx),
        Stage::Layout => layout::run(ctx),
        Stage::Assets => assets::run(ctx),
        Stage::Animation => animation::run(ctx),
        Stage::Fx => fx::run(ctx),
        Stage::Lighting => lighting::run(ctx),
        Stage::Render => render::run(ctx),
        Stage::Comp => comp::run(ctx),
        Stage::Edit => edit::run(ctx),
        Stage::Sound => sound::run(ctx),
        Stage::Deliver => deliver::run(ctx),
        Stage::Qc => qc::run(ctx),
    }
}

/// The story as far as it is known: what the story stage wrote, or, before
/// it has run, the story resolved in memory.
fn planned_story(ctx: &Ctx) -> Option<Story> {
    ctx.story().ok().or_else(|| story::resolve(ctx).ok().map(|r| r.0.story))
}

/// Roughly how long a stage would take, from what earlier runs cost.
pub fn estimate(stage: Stage, ctx: &Ctx) -> Estimate {
    let costs = ctx.costs.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let quality = ctx.quality.name.name();
    let Some(story) = planned_story(ctx) else {
        return costs.estimate(&format!("{}/{quality}", stage.name()), "-", 1.0, 5.0);
    };
    let shots = story.shots().count() as f64;
    let seconds = story.duration();
    let frames = (seconds * ctx.fps()).round();
    let name = format!("{}/{quality}", stage.name());
    // (units of work, seconds per unit when nothing has been measured)
    let (units, guess) = match stage {
        Stage::Performance => (shots, 0.3),
        Stage::Story => (shots, 0.01),
        Stage::Layout => ((seconds * ctx.quality.layout_fps).round(), 2.0),
        Stage::Assets => (shots, 1.0),
        Stage::Animation => (shots, 2.0),
        Stage::Fx => (shots, 3.0),
        Stage::Lighting => (shots, 2.0),
        Stage::Render => {
            // Rendering is costed per place: a forest and a bare flat differ a hundredfold.
            let (w, h) = ctx.size();
            let guess = 1.0 + (w * h) as f64 * ctx.quality.samples as f64 / 60_000.0;
            let mut total = Estimate {
                seconds: 0.0,
                measured: true,
            };
            for shot in story
                .shots()
                .filter(|s| ctx.shot.as_ref().is_none_or(|only| *only == s.id))
            {
                let part = costs.estimate(
                    &format!("render/{quality}/{}", shot.place),
                    &format!("render/{quality}/"),
                    (shot.duration * ctx.fps()).round(),
                    guess,
                );
                total.seconds += part.seconds;
                total.measured &= part.measured;
            }
            return total;
        }
        Stage::Comp => (frames, 0.05),
        Stage::Edit => (frames, 0.03),
        Stage::Sound => (seconds, 0.3),
        Stage::Deliver => (frames, 0.02),
        Stage::Qc => (shots, 6.0),
    };
    costs.estimate(&name, "-", units, guess)
}

/// Where each shot starts in the story, in seconds.
pub fn starts(story: &Story) -> Vec<f64> {
    let mut start = 0.0;
    story
        .shots()
        .map(|shot| {
            let at = start;
            start += shot.duration;
            at
        })
        .collect()
}

/// The frames of a shot at a frame rate: first, and one past the last.
pub fn frame_span(start: f64, duration: f64, fps: f64) -> (u64, u64) {
    ((start * fps).round() as u64, ((start + duration) * fps).round() as u64)
}
