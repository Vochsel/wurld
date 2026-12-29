//! Sound: a plan of ambience and effects read from the scenes, then mixed.
//!
//! Wind follows the weather. A stream is heard when the scene has water, the
//! louder the nearer the camera is. Rain plays in rain. A footstep lands at
//! every footfall the animation stage found, louder near the camera and
//! panned to where the walker is on screen. `overrides/sound.json` changes
//! levels per shot and adds cues by hand:
//!
//! ```json
//! { "shots": { "walk": { "wind": 0.5, "footsteps": 1.5 } },
//!   "cues": [ { "shot": "walk", "at": 2.0, "kind": "impact", "gain": 1 } ] }
//! ```

use super::animation::Animation;
use super::fx::Fx;
use super::starts;
use crate::media;
use crate::run::{Ctx, Outcome, Stage};
use crate::sound::{Bed, Cue, CueKind, Layer, Plan, RATE, mix, normalise};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wurld_core::StableHasher;

/// What the stage reports beside the sound itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoundReport {
    pub seconds: f64,
    pub rate: u32,
    /// Loudness asked for and reached, in LUFS, and the peak in dB full scale.
    pub target_lufs: f32,
    pub lufs: f64,
    pub peak_db: f64,
    pub beds: usize,
    pub cues: usize,
}

fn override_path(ctx: &Ctx) -> std::path::PathBuf {
    super::story::override_file(ctx, "sound")
}

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    hasher
        .u64(ctx.file_hash(&ctx.dir(Stage::Story).join("story.json")))
        .u64(ctx.file_hash(&ctx.dir(Stage::Animation).join("animation.json")))
        .u64(ctx.file_hash(&ctx.dir(Stage::Fx).join("fx.json")))
        .u64(ctx.file_hash(&override_path(ctx)))
        .u64(ctx.file_hash(&ctx.dir(Stage::Performance).join("performance.json")))
        .u64(ctx.file_hash(&ctx.dir(Stage::Performance).join("dialogue.wav")))
        .str(&serde_json::to_string(&(&ctx.production.sound, &ctx.production.titles)).unwrap_or_default())
        .f64(ctx.fps());
    Ok(())
}

/// How hard the wind blows in each kind of weather, 0 to 1.
fn wind_for(weather: &str) -> f32 {
    match weather {
        "mist" | "night" => 0.3,
        "golden_hour" => 0.4,
        "overcast" | "coastal" => 0.7,
        "rain" => 0.8,
        _ => 0.5,
    }
}

/// The plan for a film: beds and cues in film time.
pub fn plan(ctx: &Ctx) -> Result<Plan, String> {
    let story = super::render::story(ctx)?;
    let animation: Animation = crate::read_json(&ctx.dir(Stage::Animation).join("animation.json"))?;
    let fx: Fx = crate::read_json(&ctx.dir(Stage::Fx).join("fx.json"))?;
    let overrides: Value = if override_path(ctx).is_file() {
        crate::read_json(&override_path(ctx))?
    } else {
        Value::Null
    };
    let fps = story.fps;
    let titles = &ctx.production.titles;
    let card = |text: &str| {
        if text.is_empty() {
            0.0
        } else {
            (titles.seconds * fps).round() / fps
        }
    };
    let (lead, tail) = (card(&titles.opening), card(&titles.closing));
    let picture = story.frames() as f64 / fps;
    let seconds = lead + picture + tail;
    let level = |shot: &str, name: &str| -> f32 {
        let own = overrides["shots"][shot][name].as_f64().unwrap_or(1.0) as f32;
        own * ctx.production.sound.levels.get(name).copied().unwrap_or(1.0)
    };
    let mut plan = Plan {
        seconds,
        fade_in: if lead > 0.0 { lead } else { 0.6 },
        fade_out: (tail + titles.fade_out).max(0.5),
        ..Default::default()
    };
    let shots: Vec<_> = story.shots().collect();
    let begins = starts(&story);
    for (i, (shot, start)) in shots.iter().zip(&begins).enumerate() {
        // The first ambience runs under the opening card, the last under the closing one.
        let from = if i == 0 { 0.0 } else { lead + start };
        let to = if i == shots.len() - 1 {
            seconds
        } else {
            lead + start + shot.duration
        };
        let noted = fx.shots.get(&shot.id);
        let weather = noted.map_or("", |f| f.weather.as_str());
        let mut bed = |layer: Layer, gain: f32, reason: String| {
            let gain = gain * level(&shot.id, layer.name());
            if gain > 0.0 {
                plan.beds.push(Bed {
                    layer,
                    from,
                    to,
                    gain: (gain * 100.0).round() / 100.0,
                    reason: format!("{}: {reason}", shot.id),
                });
            }
        };
        bed(Layer::Wind, wind_for(weather), format!("weather `{weather}`"));
        if let Some(distance) = noted.and_then(|f| f.water_distance) {
            let near = distance.iter().sum::<f32>() / 3.0;
            if near.is_finite() {
                bed(
                    Layer::Water,
                    (10.0 / (near + 6.0)).clamp(0.05, 1.0),
                    format!("water {near:.0} m from the camera"),
                );
            }
        }
        if weather == "rain" {
            bed(Layer::Rain, 1.0, "rain".into());
        }
        if let Some(track) = animation.shots.get(&shot.id) {
            let steps = level(&shot.id, "footsteps");
            for &t in &track.footfalls {
                // The sample nearest the footfall says how far and where on screen it is.
                let Some(sample) = track
                    .samples
                    .iter()
                    .min_by(|a, b| (a.t - t).abs().total_cmp(&(b.t - t).abs()))
                else {
                    continue;
                };
                plan.cues.push(Cue {
                    kind: CueKind::Footstep,
                    at: lead + start + t,
                    gain: ((5.0 / sample.distance.max(1.0)).clamp(0.1, 1.2) * steps * 100.0).round() / 100.0,
                    pan: ((sample.screen.map_or(0.0, |s| s[0]) * 0.7).clamp(-1.0, 1.0) * 100.0).round() / 100.0,
                    reason: format!("{}: `{}` foot down", shot.id, track.subject),
                });
            }
        }
    }
    // Cues written by hand.
    for (index, cue) in overrides["cues"].as_array().into_iter().flatten().enumerate() {
        let fail = |message: String| format!("overrides/sound.json: cue {index}: {message}");
        let id = cue["shot"].as_str().ok_or_else(|| fail("needs a `shot`".into()))?;
        let position = shots
            .iter()
            .position(|s| s.id == id)
            .ok_or_else(|| fail(format!("the story has no shot `{id}`")))?;
        let kind: CueKind = serde_json::from_value(cue["kind"].clone())
            .map_err(|_| fail("`kind` is footstep, impact or splash".into()))?;
        let at = cue["at"]
            .as_f64()
            .ok_or_else(|| fail("needs `at`, seconds into the shot".into()))?;
        let scale = match kind {
            CueKind::Footstep => level(id, "footsteps"),
            _ => level(id, "impacts"),
        };
        plan.cues.push(Cue {
            kind,
            at: lead + begins[position] + at,
            gain: cue["gain"].as_f64().unwrap_or(1.0) as f32 * scale,
            pan: cue["pan"].as_f64().unwrap_or(0.0) as f32,
            reason: format!("{id}: overrides/sound.json"),
        });
    }
    // The cast: a footstep wherever a walk puts a foot down, and room for the voices.
    let cast = super::performance::Performances::load(ctx).unwrap_or_default();
    for foot in &cast.footfalls {
        // A subject that the animation stage heard walking in this shot already has its steps.
        if animation
            .shots
            .get(&foot.shot)
            .is_some_and(|track| track.subject == foot.who && !track.footfalls.is_empty())
        {
            continue;
        }
        plan.cues.push(Cue {
            kind: CueKind::Footstep,
            at: lead + foot.at,
            gain: (0.7 * level(&foot.shot, "footsteps") * 100.0).round() / 100.0,
            pan: ((foot.position[0] * 0.08).clamp(-0.6, 0.6) * 100.0).round() as f32 / 100.0,
            reason: format!("{}: `{}` walks", foot.shot, foot.who),
        });
    }
    plan.speech = cast
        .lines
        .iter()
        .filter(|l| l.voiced)
        .map(|l| [lead + l.start, lead + l.end])
        .collect();
    plan.music = ctx.production.sound.music.clone().map(|mut music| {
        music.level *= ctx.production.sound.levels.get("music").copied().unwrap_or(1.0);
        music
    });
    plan.cues.sort_by(|a, b| a.at.total_cmp(&b.at));
    Ok(plan)
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let folder = ctx.dir(Stage::Sound);
    let plan = plan(ctx)?;
    let spec = &ctx.production.sound;
    let mut samples = mix(&plan, spec.seed);
    // The voices go on top, at a level the ambience is then balanced under.
    let voices = ctx.dir(Stage::Performance).join("dialogue.wav");
    let mut spoken = 0;
    if !plan.speech.is_empty() && voices.is_file() {
        let (_, track) = media::read_wav(&voices)?;
        let lead = plan.speech[0][0]
            - super::performance::Performances::load(ctx)?
                .lines
                .iter()
                .find(|l| l.voiced)
                .map_or(0.0, |l| l.start);
        let from = (lead.max(0.0) * RATE as f64).round() as usize;
        let gain = 1.6 * spec.levels.get("voices").copied().unwrap_or(1.0);
        for (i, voice) in track.iter().enumerate() {
            let Some(frame) = samples.get_mut(from + i) else { break };
            frame[0] += voice[0] * gain;
            frame[1] += voice[1] * gain;
        }
        spoken = plan.speech.len();
    }
    let reached = normalise(&mut samples, spec.loudness);
    media::write_wav(&folder.join("mix.wav"), RATE, &samples)?;
    crate::write_json(&folder.join("plan.json"), &plan)?;
    let report = SoundReport {
        seconds: plan.seconds,
        rate: RATE,
        target_lufs: spec.loudness,
        lufs: (reached.lufs * 100.0).round() / 100.0,
        peak_db: (reached.peak_db * 100.0).round() / 100.0,
        beds: plan.beds.len(),
        cues: plan.cues.len(),
    };
    crate::write_json(&folder.join("sound.json"), &report)?;
    Ok(Outcome {
        outputs: ["mix.wav", "plan.json", "sound.json"]
            .map(|f| format!("sound/{f}"))
            .to_vec(),
        note: format!(
            "{:.1} s, {} bed(s), {} cue(s), {spoken} line(s){}, {:.1} LUFS, peak {:.1} dB",
            plan.seconds,
            report.beds,
            report.cues,
            if plan.music.is_some() { ", music" } else { "" },
            report.lufs,
            report.peak_db
        ),
        units: plan.seconds,
    })
}
