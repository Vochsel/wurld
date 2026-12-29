//! Lighting: what light each shot stands in, and a look that evens exposure
//! between shots. The look is the production's grade plus, per shot, a
//! correction measured from the layout frames and anything asked for in
//! `overrides/lighting.json` under `exposure`.

use super::layout::Layout;
use crate::production::Look;
use crate::run::{Ctx, Outcome, Stage};
use crate::scene::Places;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use wurld_core::StableHasher;
use wurld_render::comp::Grade;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShotLight {
    pub hour: Option<f64>,
    pub weather: String,
    /// The sun at the middle of the shot.
    pub sun_elevation: f32,
    pub sun_azimuth: f32,
    pub sun_intensity: f32,
    /// Stops the place itself asks for.
    pub scene_exposure: f32,
    /// Mean luma of the layout frames, 0 to 1.
    pub luma: f32,
    /// Stops added to bring the shot towards the others, and stops asked for by hand.
    pub balance: f32,
    pub asked: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lighting {
    /// The brightness the shots are balanced towards: the median of their lumas.
    pub target_luma: f32,
    pub shots: BTreeMap<String, ShotLight>,
}

/// The look file as `wurld film --look` reads it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FilmLook {
    pub grade: Grade,
    pub shots: BTreeMap<String, Grade>,
}

fn override_path(ctx: &Ctx) -> std::path::PathBuf {
    super::story::override_file(ctx, "lighting")
}

/// The LUT files a look names, relative to the production folder.
fn luts(look: &Look) -> Vec<String> {
    let mut names: Vec<String> = std::iter::once(&look.grade)
        .chain(look.shots.values())
        .filter_map(|grade| grade.lut.clone())
        .collect();
    names.sort();
    names.dedup();
    names
}

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    for name in luts(&ctx.production.look) {
        hasher.u64(ctx.file_hash(&ctx.folder.join(name)));
    }
    hasher
        .u64(ctx.file_hash(&ctx.dir(Stage::Layout).join("layout.json")))
        .u64(ctx.file_hash(&ctx.dir(Stage::Story).join("story.json")))
        .u64(ctx.file_hash(&override_path(ctx)))
        .str(&serde_json::to_string(&ctx.production.look).unwrap_or_default());
    Ok(())
}

/// Stops that would bring a picture of mean luma `luma` to `target`, damped
/// and limited: a rough frame is a hint, not a light meter.
pub fn balance(luma: f32, target: f32) -> f32 {
    if luma <= 1e-4 || target <= 1e-4 {
        return 0.0;
    }
    let stops = (0.6 * libm::log2f(target / luma)).clamp(-0.7, 0.7);
    if stops.abs() < 0.1 {
        0.0
    } else {
        (stops * 100.0).round() / 100.0
    }
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let story = ctx.story()?;
    let layout: Layout = crate::read_json(&ctx.dir(Stage::Layout).join("layout.json"))?;
    let asked: Value = if override_path(ctx).is_file() {
        crate::read_json(&override_path(ctx))?
    } else {
        Value::Null
    };
    let asked_for = |id: &str| -> f32 {
        let of = |v: &Value| v.get("exposure").and_then(Value::as_f64).unwrap_or(0.0) as f32;
        of(&asked["all"]) + of(&asked["shots"][id])
    };
    let mut lumas: Vec<f32> = layout.shots.iter().map(|s| s.luma).collect();
    lumas.sort_by(f32::total_cmp);
    let target = lumas.get(lumas.len() / 2).copied().unwrap_or(0.0);
    let look: &Look = &ctx.production.look;
    let mut film = FilmLook {
        grade: look.grade.clone(),
        shots: look.shots.clone(),
    };
    let mut lighting = Lighting {
        target_luma: target,
        ..Default::default()
    };
    let mut places = Places::new(&ctx.library);
    let mut balanced = 0;
    for shot in story.shots() {
        let scene = places.scene(shot, shot.duration * 0.5, story.fps)?;
        let sun = &scene.environment.sun;
        let luma = layout.shots.iter().find(|s| s.id == shot.id).map_or(0.0, |s| s.luma);
        let mut light = ShotLight {
            hour: shot.hour,
            weather: shot.weather.clone().unwrap_or_default(),
            sun_elevation: sun.elevation,
            sun_azimuth: sun.azimuth,
            sun_intensity: sun.intensity,
            scene_exposure: scene.environment.exposure,
            luma,
            balance: 0.0,
            asked: asked_for(&shot.id),
        };
        if look.auto_exposure {
            light.balance = balance(luma, target);
        }
        let stops = light.balance + light.asked;
        if stops != 0.0 {
            balanced += 1;
            let mut grade = look.shots.get(&shot.id).unwrap_or(&look.grade).clone();
            grade.exposure += stops;
            film.shots.insert(shot.id.clone(), grade);
        }
        lighting.shots.insert(shot.id.clone(), light);
    }
    let folder = ctx.dir(Stage::Lighting);
    // The film library looks for a grade's LUT beside the look file.
    for name in luts(look) {
        let from = ctx.folder.join(&name);
        let bytes = std::fs::read(&from).map_err(|e| format!("cannot read the LUT {}: {e}", from.display()))?;
        crate::write_file(&folder.join(&name), &bytes)?;
    }
    crate::write_json(&folder.join("look.json"), &film)?;
    crate::write_json(&folder.join("lighting.json"), &lighting)?;
    Ok(Outcome {
        outputs: vec!["lighting/look.json".to_owned(), "lighting/lighting.json".to_owned()],
        note: format!(
            "{} shot(s) read, {balanced} given an exposure correction towards luma {target:.2}",
            lighting.shots.len()
        ),
        units: story.shots().count() as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balance_is_damped_limited_and_ignores_small_differences() {
        assert_eq!(balance(0.3, 0.31), 0.0);
        // Half as bright is one stop under; the correction is 0.6 of it.
        assert_eq!(balance(0.15, 0.3), 0.6);
        assert_eq!(balance(0.6, 0.3), -0.6);
        assert_eq!(balance(0.01, 0.3), 0.7);
        assert_eq!(balance(0.0, 0.3), 0.0);
    }
}
