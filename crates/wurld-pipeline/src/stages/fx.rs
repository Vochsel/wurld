//! Effects: what moves by simulation or weather in each shot. The stage finds
//! the simulation nodes a place uses, runs each shot's simulations from start
//! to end once (so a simulation that fails, fails here and not half way
//! through a render), and notes the weather and how near the camera is to
//! water, which the sound stage turns into ambience.

use crate::run::{Ctx, Outcome, Stage};
use crate::scene::Places;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;
use wurld_core::{Geometry, Scene, StableHasher, Vec3};
use wurld_graph::{AssetResolver, FsResolver, Graph, ParamSpec};

/// Node types that step a simulation from the frame before.
const SIMULATIONS: [&str; 8] = [
    "particles",
    "smoke",
    "debris",
    "flock",
    "cloth",
    "rope",
    "trails",
    "streaks",
];
/// Node types that make weather or water effects as closed forms of time.
const EFFECTS: [&str; 6] = ["rain", "snow", "dust", "ripples", "splash", "projectile"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShotFx {
    /// The weather the shot asks for, or the place's default.
    pub weather: String,
    /// Simulation and effect nodes in the place, as `node (type)`.
    pub simulations: Vec<String>,
    pub effects: Vec<String>,
    /// Loose points (particles, drops) in the scene at the start, middle and end of the shot.
    pub particles: [usize; 3],
    pub volumes: usize,
    /// Water surfaces in the scene, and metres from the camera to the nearest at start, middle and end.
    pub water: Vec<String>,
    pub water_distance: Option<[f32; 3]>,
    /// The camera's height in metres at start, middle and end.
    pub camera_height: [f32; 3],
    pub cook_seconds: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fx {
    pub shots: BTreeMap<String, ShotFx>,
}

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    let story = ctx.story()?;
    for shot in story.shots() {
        let mut bare = shot.clone();
        bare.captions.clear();
        bare.transition = Default::default();
        hasher
            .str(&serde_json::to_string(&bare).unwrap_or_default())
            .u64(ctx.place_digest(&shot.place));
    }
    Ok(())
}

fn find(graph: &Graph, resolver: &FsResolver, prefix: &str, seen: &mut BTreeSet<String>, out: &mut [Vec<String>; 2]) {
    for (name, node) in &graph.nodes {
        let label = format!("{prefix}{name} ({})", node.ty);
        if SIMULATIONS.contains(&node.ty.as_str()) {
            out[0].push(label);
        } else if EFFECTS.contains(&node.ty.as_str()) {
            out[1].push(label);
        } else if let Some(id) = node.ty.strip_prefix("asset:")
            && seen.insert(id.to_owned())
            && let Ok(asset) = resolver.resolve(id)
        {
            find(&asset, resolver, &format!("{prefix}{name}/"), seen, out);
        }
    }
}

/// Points that belong to no primitive, in a geometry and under its instances.
fn loose_points(geometry: &Geometry, depth: usize) -> usize {
    let own = if geometry.num_prims() == 0 {
        geometry.num_points()
    } else {
        0
    };
    if depth > 4 {
        return own;
    }
    let instances = &geometry.instances;
    let mut per_prototype = vec![0usize; instances.prototypes().len()];
    for &id in instances.prototype_ids() {
        per_prototype[id as usize] += 1;
    }
    own + instances
        .prototypes()
        .iter()
        .zip(per_prototype)
        .map(|(prototype, placed)| {
            if placed > 0 {
                loose_points(prototype, depth + 1) * placed
            } else {
                0
            }
        })
        .sum::<usize>()
}

fn water_distance(scene: &Scene, eye: Vec3) -> Option<f32> {
    scene
        .water
        .iter()
        .filter_map(|water| {
            // The nearest corner of the surface is too coarse for a winding
            // river, so every point of it is tried, thinned if there are many.
            let points = water.surface.positions();
            let stride = (points.len() / 4000).max(1);
            points
                .iter()
                .step_by(stride)
                .map(|p| p.distance(eye))
                .min_by(f32::total_cmp)
        })
        .min_by(f32::total_cmp)
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let story = ctx.story()?;
    let resolver = FsResolver::new(&ctx.library);
    let mut places = Places::new(&ctx.library);
    let mut fx = Fx::default();
    let (w, h) = ctx.size();
    let aspect = w as f32 / h as f32;
    let mut simulated = 0;
    for shot in story.shots() {
        if ctx.shot.as_ref().is_some_and(|only| *only != shot.id) {
            continue;
        }
        let graph = places.graph(&shot.place)?;
        let mut found = [Vec::new(), Vec::new()];
        find(&graph, &resolver, "", &mut BTreeSet::new(), &mut found);
        let weather = shot.weather.clone().unwrap_or_else(|| {
            graph
                .params
                .iter()
                .find(|p| p.name == "weather")
                .and_then(|p| match &p.default {
                    ParamSpec::Str(name) => Some(name.clone()),
                    _ => None,
                })
                .unwrap_or_default()
        });
        let [simulations, effects] = found;
        let mut entry = ShotFx {
            weather,
            simulations,
            effects,
            ..Default::default()
        };
        let begun = Instant::now();
        // A simulation is stepped through the whole shot; anything else is
        // looked at three times.
        let frames = (shot.duration * story.fps).round() as usize;
        let steps: Vec<f64> = if entry.simulations.is_empty() {
            vec![0.0, shot.duration * 0.5, shot.duration]
        } else {
            simulated += 1;
            (0..=frames).map(|i| i as f64 / story.fps).collect()
        };
        let mut water_distances = [f32::INFINITY; 3];
        for (i, &t) in steps.iter().enumerate() {
            let scene = places.scene(shot, t, story.fps)?;
            let slot = if i == 0 {
                Some(0)
            } else if i == steps.len() / 2 {
                Some(1)
            } else if i == steps.len() - 1 {
                Some(2)
            } else {
                None
            };
            if let Some(slot) = slot {
                let camera = shot.camera_for(&scene, t, aspect)?;
                entry.particles[slot] = loose_points(&scene.root, 0);
                entry.camera_height[slot] = camera.position.y;
                entry.volumes = scene.volumes.len();
                entry.water = scene.water.iter().map(|w| w.name.clone()).collect();
                if let Some(distance) = water_distance(&scene, camera.position) {
                    water_distances[slot] = distance;
                }
            }
        }
        if !entry.water.is_empty() {
            entry.water_distance = Some(water_distances);
        }
        entry.cook_seconds = begun.elapsed().as_secs_f64();
        fx.shots.insert(shot.id.clone(), entry);
    }
    crate::write_json(&ctx.dir(Stage::Fx).join("fx.json"), &fx)?;
    let wet = fx.shots.values().filter(|s| !s.water.is_empty()).count();
    Ok(Outcome {
        outputs: vec!["fx/fx.json".to_owned()],
        note: format!(
            "{simulated} shot(s) with simulations stepped through, {wet} with water, weather noted for {}",
            fx.shots.len()
        ),
        units: story.shots().count() as f64,
    })
}
