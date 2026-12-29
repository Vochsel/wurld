//! Animation: where each subject is through its shots. The stage cooks the
//! shot at a steady rate and records the subject's box, speed and heading,
//! where it is in the picture, when its feet land (for sound) and whether
//! planted feet slide (for QC).

use super::layout::subject_of;
use crate::run::{Ctx, Outcome, Stage};
use crate::scene::{Places, subject_points};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wurld_anim::framing::project;
use wurld_core::math::atan2;
use wurld_core::{StableHasher, Vec3};

/// The subject at one moment of a shot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    /// Seconds into the shot.
    pub t: f64,
    pub centre: Vec3,
    /// Lowest and highest point, in metres.
    pub bottom: f32,
    pub top: f32,
    /// Where it is in the picture, x and y from -1 to 1; `None` behind the camera.
    pub screen: Option<[f32; 2]>,
    /// Metres from the camera.
    pub distance: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub subject: String,
    pub samples: Vec<Sample>,
    /// Mean speed over the ground in metres per second, and the compass bearing travelled.
    pub speed: f32,
    pub heading: Option<f32>,
    /// Seconds into the shot at which a foot lands.
    pub footfalls: Vec<f64>,
    /// How fast the points on the ground move over it, in metres per second,
    /// at a few moments: (seconds into the shot, speed). Planted feet should not move.
    pub slide: Vec<(f64, f32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Animation {
    /// Samples a second.
    pub rate: f64,
    /// Shot id to the track of its subject. Shots without a subject are absent.
    pub shots: BTreeMap<String, Track>,
}

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    let story = ctx.story()?;
    for shot in story.shots() {
        // Captions and transitions do not move anything.
        let mut bare = shot.clone();
        bare.captions.clear();
        bare.transition = Default::default();
        hasher
            .str(&serde_json::to_string(&bare).unwrap_or_default())
            .u64(ctx.place_digest(&shot.place));
    }
    hasher.u64(ctx.file_hash(&ctx.dir(Stage::Story).join("notes.json")));
    hasher.u64(ctx.quality.qc_probes as u64);
    Ok(())
}

/// Moments at which a height that bobs twice a stride is lowest: each is a
/// foot taking the weight. `tops` are heights at `rate` samples a second.
pub fn footfalls(tops: &[f32], rate: f64) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for i in 1..tops.len().saturating_sub(1) {
        let (before, here, after) = (tops[i - 1], tops[i], tops[i + 1]);
        if here < before && here <= after {
            // A parabola through the three samples places the dip between them.
            let bend = before - 2.0 * here + after;
            let offset = if bend > 1e-9 {
                0.5 * (before - after) / bend
            } else {
                0.0
            };
            let t = (i as f64 + offset.clamp(-0.5, 0.5) as f64) / rate;
            // Feet do not land faster than five times a second; a closer dip is noise.
            if out.last().is_none_or(|last| t - last > 0.2) {
                out.push(t);
            }
        }
    }
    out
}

/// How fast the lowest points of a figure move over the ground between two
/// moments `dt` apart. Only points that stay down count, so a foot that is
/// lifting is left out.
pub fn slide_speed(before: &[Vec3], after: &[Vec3], dt: f32) -> Option<f32> {
    if before.len() != after.len() || before.is_empty() || dt <= 0.0 {
        return None;
    }
    let floor = |points: &[Vec3]| points.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let (low_before, low_after) = (floor(before), floor(after));
    let mut moved = Vec::new();
    for (a, b) in before.iter().zip(after) {
        if a.y < low_before + 0.02 && b.y < low_after + 0.03 {
            moved.push(Vec3::new(b.x - a.x, 0.0, b.z - a.z).length());
        }
    }
    if moved.len() < 3 {
        return None;
    }
    moved.sort_by(f32::total_cmp);
    Some(moved[moved.len() / 2] / dt)
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let story = ctx.story()?;
    let notes = ctx.notes()?;
    let (w, h) = ctx.size();
    let aspect = w as f32 / h as f32;
    // Often enough to catch every step of a walk, whatever the film's frame rate.
    let rate = story.fps.max(24.0);
    let mut animation = Animation {
        rate,
        ..Default::default()
    };
    let mut places = Places::new(&ctx.library);
    let mut cooks = 0;
    for shot in story.shots() {
        if ctx.shot.as_ref().is_some_and(|only| *only != shot.id) {
            continue;
        }
        let Some(subject) = subject_of(shot, notes.get(&shot.id)) else {
            continue;
        };
        let name = match &subject {
            wurld_anim::story::Subject::Group(name) => name.clone(),
            wurld_anim::story::Subject::Bounds { .. } => String::new(),
        };
        let mut track = Track {
            subject: name.clone(),
            ..Default::default()
        };
        let count = (shot.duration * rate).floor() as usize + 1;
        for i in 0..count {
            let t = (i as f64 / rate).min(shot.duration);
            let scene = places.scene(shot, t, story.fps)?;
            cooks += 1;
            let bounds = subject.bounds(&scene).map_err(|e| format!("shot `{}`: {e}", shot.id))?;
            let camera = shot.camera_for(&scene, t, aspect)?;
            track.samples.push(Sample {
                t,
                centre: bounds.centre(),
                bottom: bounds.min.y,
                top: bounds.max.y,
                screen: project(&camera, aspect, bounds.centre()).map(|(x, y)| [x, y]),
                distance: camera.position.distance(bounds.centre()),
            });
        }
        let (first, last) = (track.samples[0], track.samples[track.samples.len() - 1]);
        let travelled = (last.centre - first.centre) * Vec3::new(1.0, 0.0, 1.0);
        let place_seconds = (last.t - first.t) * shot.speed;
        if place_seconds > 0.0 {
            track.speed = travelled.length() / place_seconds as f32;
        }
        if travelled.length() > 0.2 {
            // Compass bearing: 0 is north (-Z), 90 east (+X).
            track.heading = Some(atan2(travelled.x, -travelled.z).to_degrees().rem_euclid(360.0));
        }
        if track.speed > 0.3 && shot.speed > 0.0 {
            let tops: Vec<f32> = track.samples.iter().map(|s| s.top).collect();
            track.footfalls = footfalls(&tops, rate);
        }
        // Foot slide, at a few moments spread through the shot.
        if !name.is_empty() && track.speed > 0.3 {
            let probes = ctx.quality.qc_probes.max(1);
            for k in 0..probes {
                let t = shot.duration * (k as f64 + 0.5) / probes as f64;
                let dt = 1.0 / rate;
                let before = subject_points(&*places.scene(shot, t, story.fps)?, &name, 60_000);
                let after = subject_points(&*places.scene(shot, t + dt, story.fps)?, &name, 60_000);
                cooks += 2;
                if let Some(speed) = slide_speed(&before, &after, (dt * shot.speed) as f32) {
                    track.slide.push((t, speed));
                }
            }
        }
        animation.shots.insert(shot.id.clone(), track);
    }
    crate::write_json(&ctx.dir(Stage::Animation).join("animation.json"), &animation)?;
    let steps: usize = animation.shots.values().map(|t| t.footfalls.len()).sum();
    Ok(Outcome {
        outputs: vec!["animation/animation.json".to_owned()],
        note: format!(
            "{} shot(s) with a subject tracked at {rate:.0} Hz ({cooks} cooks), {steps} footfall(s)",
            animation.shots.len()
        ),
        units: story.shots().count() as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::math::cos;

    #[test]
    fn footfalls_are_the_dips_of_a_bobbing_head() {
        // A head that bobs 1.9 times a second for 4 seconds, sampled at 24 Hz.
        let rate = 24.0;
        let tops: Vec<f32> = (0..96)
            .map(|i| 1.7 + 0.02 * cos(std::f32::consts::TAU * 1.9 * i as f32 / rate as f32))
            .collect();
        let steps = footfalls(&tops, rate);
        assert!((7..=8).contains(&steps.len()), "{steps:?}");
        // The first dip is half a cycle in, and the dips are a cycle apart.
        assert!((steps[0] - 0.5 / 1.9).abs() < 0.02, "{steps:?}");
        assert!(steps.windows(2).all(|w| ((w[1] - w[0]) - 1.0 / 1.9).abs() < 0.03));
        assert!(footfalls(&[1.7; 30], rate).is_empty());
    }

    #[test]
    fn sliding_is_the_movement_of_points_that_stay_down() {
        let foot = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.1, 0.0, 0.0),
            Vec3::new(0.2, 0.01, 0.0),
        ];
        let body = Vec3::new(0.1, 1.0, 0.0);
        let before: Vec<Vec3> = foot.iter().copied().chain([body]).collect();
        // The body moves on; the planted foot stays: no slide.
        let planted: Vec<Vec3> = foot.iter().copied().chain([body + Vec3::X * 0.05]).collect();
        assert_eq!(slide_speed(&before, &planted, 1.0 / 24.0), Some(0.0));
        // The foot moves 1 cm in a frame: 0.24 m/s.
        let skating: Vec<Vec3> = before.iter().map(|p| *p + Vec3::X * 0.01).collect();
        let speed = slide_speed(&before, &skating, 1.0 / 24.0).unwrap();
        assert!((speed - 0.24).abs() < 1e-3);
        assert_eq!(slide_speed(&before, &before[..2], 0.04), None);
    }
}
