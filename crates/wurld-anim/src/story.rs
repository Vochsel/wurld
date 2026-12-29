//! Stories: films as data. A story is beats of shots; each shot names a
//! place, a camera move, the time of day and weather, captions and parameter
//! overrides. See `docs/ARCHITECTURE.md`, "Stories", for a full example.

use crate::rail::sample_route;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wurld_core::math::{cos, sin};
use wurld_core::{Camera, Route, RouteKey, Scene, Vec3};
use wurld_graph::{CookContext, FORMAT_VERSION, ParamSpec};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Story {
    /// File format version, shared with graph files.
    pub wurld: u32,
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default = "default_fps")]
    pub fps: f64,
    /// Width and height in pixels.
    #[serde(default = "default_resolution")]
    pub resolution: [u32; 2],
    pub beats: Vec<Beat>,
}

fn default_fps() -> f64 {
    24.0
}

fn default_resolution() -> [u32; 2] {
    [1920, 1080]
}

fn one() -> f64 {
    1.0
}

/// A section of the story: a chapter of the film.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Beat {
    pub id: String,
    #[serde(default)]
    pub title: String,
    pub shots: Vec<Shot>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub id: String,
    /// The id of a place in the library: `library/places/<id>/place.json`.
    pub place: String,
    /// Length of the shot in seconds.
    pub duration: f64,
    pub camera: CameraMove,
    /// The place's time, in seconds, when the shot starts. Simulations and
    /// animation in the place run from their own frame 0.
    #[serde(default)]
    pub time: f64,
    /// Seconds of place time per second of film: 0 freezes, 0.5 is slow motion.
    #[serde(default = "one")]
    pub speed: f64,
    /// Local hour of day, 0 to 24. Sets the place parameter `hour`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour: Option<f64>,
    /// Sets the place parameter `weather`, such as `clear` or `rain`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weather: Option<String>,
    /// The world seed. The default is the place's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u32>,
    /// Other place parameters to set, by name. Values may be `=expressions`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, ParamSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub captions: Vec<Caption>,
    /// How this shot begins.
    #[serde(default)]
    pub transition: Transition,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Caption {
    /// Seconds into the shot.
    pub at: f64,
    pub duration: f64,
    pub text: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Transition {
    #[default]
    Cut,
    /// Cross-fade from the previous shot (or from black) over `seconds`.
    Fade { seconds: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ease {
    Linear,
    /// Start and stop gently.
    #[default]
    InOut,
}

impl Ease {
    pub fn apply(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Ease::Linear => t,
            Ease::InOut => t * t * (3.0 - 2.0 * t),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "move", rename_all = "snake_case", deny_unknown_fields)]
pub enum CameraMove {
    /// Hold a named camera of the place's scene.
    View { view: String },
    /// Travel a named route of the scene, from fraction `from` to `to` of its
    /// length, over the duration of the shot.
    Route {
        route: String,
        #[serde(default)]
        from: f64,
        #[serde(default = "one")]
        to: f64,
        #[serde(default)]
        ease: Ease,
    },
    /// Circle a point: `distance` metres away and `height` above it, from
    /// compass bearing `from` to `to` in degrees.
    Orbit {
        target: Vec3,
        distance: f32,
        height: f32,
        from: f32,
        to: f32,
        #[serde(default = "default_fov")]
        fov: f32,
        #[serde(default)]
        ease: Ease,
    },
    /// A route written in the shot itself. Key times are seconds into the shot.
    Keys { keys: Vec<RouteKey> },
}

fn default_fov() -> f32 {
    45.0
}

/// Where a moment of the film falls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShotAt<'a> {
    pub beat: &'a Beat,
    pub shot: &'a Shot,
    /// Seconds from the start of the film to the start of the shot.
    pub start: f64,
    /// Seconds into the shot.
    pub local: f64,
}

impl Story {
    /// Parses and checks a story file.
    pub fn from_json(text: &str) -> Result<Self, String> {
        let story: Story = serde_json::from_str(text).map_err(|e| e.to_string())?;
        story.check()?;
        Ok(story)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a story always serialises") + "\n"
    }

    fn check(&self) -> Result<(), String> {
        if self.wurld != FORMAT_VERSION {
            return Err(format!(
                "this is format version {}, but this build reads version {FORMAT_VERSION}",
                self.wurld
            ));
        }
        if self.fps.is_nan() || self.fps <= 0.0 {
            return Err("fps must be positive".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        for shot in self.shots() {
            if !seen.insert(&shot.id) {
                return Err(format!("the shot id `{}` is used twice", shot.id));
            }
            if shot.duration.is_nan() || shot.duration <= 0.0 {
                return Err(format!("shot `{}`: duration must be positive", shot.id));
            }
            if let Some(caption) = shot
                .captions
                .iter()
                .find(|c| c.at < 0.0 || c.at + c.duration > shot.duration)
            {
                return Err(format!(
                    "shot `{}`: the caption \"{}\" runs outside the shot",
                    shot.id, caption.text
                ));
            }
        }
        Ok(())
    }

    /// Every shot in order.
    pub fn shots(&self) -> impl Iterator<Item = &Shot> {
        self.beats.iter().flat_map(|beat| &beat.shots)
    }

    /// Length of the film in seconds.
    pub fn duration(&self) -> f64 {
        self.shots().map(|shot| shot.duration).sum()
    }

    /// Number of frames in the film.
    pub fn frames(&self) -> u64 {
        (self.duration() * self.fps).round() as u64
    }

    /// The shot showing at `time` seconds into the film. The end of the film
    /// belongs to the last shot.
    pub fn at(&self, time: f64) -> Option<ShotAt<'_>> {
        let mut start = 0.0;
        let mut found = None;
        for beat in &self.beats {
            for shot in &beat.shots {
                if time < start {
                    return found;
                }
                found = Some(ShotAt {
                    beat,
                    shot,
                    start,
                    local: (time - start).min(shot.duration),
                });
                start += shot.duration;
            }
        }
        found.filter(|_| time >= 0.0 && time <= start)
    }
}

impl Shot {
    /// The cook settings for the place at `local` seconds into the shot.
    pub fn cook_context(&self, local: f64, fps: f64) -> CookContext {
        let mut overrides = self.params.clone();
        if let Some(hour) = self.hour {
            overrides.insert("hour".to_owned(), ParamSpec::Num(hour));
        }
        if let Some(weather) = &self.weather {
            overrides.insert("weather".to_owned(), ParamSpec::Str(weather.clone()));
        }
        CookContext {
            frame: (self.time + local * self.speed) * fps,
            fps,
            seed: self.seed.unwrap_or(0),
            overrides,
        }
    }

    /// The camera at `local` seconds into the shot, in the place's cooked scene.
    pub fn camera(&self, scene: &Scene, local: f64) -> Result<Camera, String> {
        let progress = (local / self.duration).clamp(0.0, 1.0);
        match &self.camera {
            CameraMove::View { view } => scene.camera(view).cloned().ok_or_else(|| {
                let known: Vec<&str> = scene.cameras.iter().map(|c| c.name.as_str()).collect();
                format!(
                    "shot `{}`: the scene has no camera `{view}`; it has: {}",
                    self.id,
                    known.join(", ")
                )
            }),
            CameraMove::Route { route, from, to, ease } => {
                let found = scene.route(route).ok_or_else(|| {
                    let known: Vec<&str> = scene.routes.iter().map(|r| r.name.as_str()).collect();
                    format!(
                        "shot `{}`: the scene has no route `{route}`; it has: {}",
                        self.id,
                        known.join(", ")
                    )
                })?;
                let fraction = from + (to - from) * ease.apply(progress);
                let first = found.keys.first().map_or(0.0, |k| k.time);
                sample_route(found, first + (found.duration() - first) * fraction as f32)
                    .ok_or_else(|| format!("shot `{}`: the route `{route}` has no keys", self.id))
            }
            CameraMove::Orbit {
                target,
                distance,
                height,
                from,
                to,
                fov,
                ease,
            } => {
                let bearing = (from + (to - from) * ease.apply(progress) as f32).to_radians();
                // Bearing 0 is north (-Z), 90 is east (+X).
                let position = *target + Vec3::new(sin(bearing) * distance, *height, -cos(bearing) * distance);
                Ok(Camera {
                    name: self.id.clone(),
                    position,
                    target: *target,
                    fov: *fov,
                    ..Default::default()
                })
            }
            CameraMove::Keys { keys } => {
                let route = Route {
                    name: self.id.clone(),
                    keys: keys.clone(),
                    looped: false,
                };
                sample_route(&route, local as f32).ok_or_else(|| format!("shot `{}`: the camera has no keys", self.id))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STORY: &str = r#"{
  "wurld": 1,
  "id": "pebble-flat/morning",
  "title": "Morning on the flat",
  "beats": [
    { "id": "arrive", "title": "Arrival", "shots": [
      { "id": "wide", "place": "pebble-flat", "duration": 6, "hour": 6.5, "weather": "clear",
        "camera": { "move": "orbit", "target": [0, 0.5, 0], "distance": 20, "height": 6, "from": 0, "to": 90, "ease": "linear" },
        "captions": [{ "at": 1, "duration": 3, "text": "Pebble Flat" }] },
      { "id": "low", "place": "pebble-flat", "duration": 4, "time": 6, "speed": 0.5,
        "camera": { "move": "view", "view": "main" }, "params": { "stones": 900 },
        "transition": { "kind": "fade", "seconds": 0.5 } }
    ] },
    { "id": "leave", "shots": [
      { "id": "rise", "place": "pebble-flat", "duration": 5,
        "camera": { "move": "keys", "keys": [
          { "time": 0, "position": [0, 2, 10], "target": [0, 0, 0] },
          { "time": 5, "position": [0, 30, 10], "target": [0, 0, 0], "fov": 30 } ] } }
    ] }
  ]
}"#;

    #[test]
    fn timeline_finds_shots() {
        let story = Story::from_json(STORY).unwrap();
        assert_eq!(
            (story.fps, story.resolution, story.duration(), story.frames()),
            (24.0, [1920, 1080], 15.0, 360)
        );
        let at = |time: f64| {
            story
                .at(time)
                .map(|s| (s.beat.id.as_str(), s.shot.id.as_str(), s.local))
        };
        assert_eq!(at(0.0), Some(("arrive", "wide", 0.0)));
        assert_eq!(at(7.5), Some(("arrive", "low", 1.5)));
        assert_eq!(at(10.0), Some(("leave", "rise", 0.0)));
        assert_eq!(at(15.0), Some(("leave", "rise", 5.0)));
        assert_eq!(at(15.1), None);
        assert_eq!(at(-1.0), None);
        assert_eq!(Story::from_json(&story.to_json()).unwrap(), story);
    }

    #[test]
    fn shots_set_time_and_parameters() {
        let story = Story::from_json(STORY).unwrap();
        let shots: Vec<&Shot> = story.shots().collect();
        let wide = shots[0].cook_context(2.0, story.fps);
        assert_eq!(wide.frame, 48.0);
        assert_eq!(wide.overrides["hour"], ParamSpec::Num(6.5));
        assert_eq!(wide.overrides["weather"], ParamSpec::Str("clear".into()));
        // Half speed from 6 seconds in: 2 seconds of film is 1 second of place time.
        let low = shots[1].cook_context(2.0, story.fps);
        assert_eq!((low.frame, &low.overrides["stones"]), (168.0, &ParamSpec::Num(900.0)));
        assert_eq!(shots[1].transition, Transition::Fade { seconds: 0.5 });
    }

    #[test]
    fn cameras_move() {
        let story = Story::from_json(STORY).unwrap();
        let shots: Vec<&Shot> = story.shots().collect();
        let mut scene = Scene::default();
        let orbit = |local: f64| shots[0].camera(&scene, local).unwrap().position;
        assert!(
            (orbit(0.0) - Vec3::new(0.0, 6.5, -20.0)).length() < 1e-4,
            "starts north of the target"
        );
        assert!(
            (orbit(6.0) - Vec3::new(20.0, 6.5, 0.0)).length() < 1e-4,
            "ends east of it"
        );
        assert_eq!(
            shots[1].camera(&scene, 0.0).unwrap_err(),
            "shot `low`: the scene has no camera `main`; it has: "
        );
        scene.cameras.push(Camera::default());
        assert_eq!(shots[1].camera(&scene, 0.0).unwrap().name, "main");
        let rise = shots[2].camera(&scene, 5.0).unwrap();
        assert_eq!((rise.position.y, rise.fov), (30.0, 30.0));
    }

    #[test]
    fn mistakes_are_reported() {
        let error = |from: &str, to: &str| Story::from_json(&STORY.replace(from, to)).unwrap_err();
        assert_eq!(
            error("\"id\": \"low\"", "\"id\": \"wide\""),
            "the shot id `wide` is used twice"
        );
        assert_eq!(
            error("\"duration\": 4", "\"duration\": 0"),
            "shot `low`: duration must be positive"
        );
        assert_eq!(
            error("\"at\": 1", "\"at\": 5"),
            "shot `wide`: the caption \"Pebble Flat\" runs outside the shot"
        );
        assert!(error("\"move\": \"view\"", "\"move\": \"dolly\"").contains("unknown variant `dolly`"));
        assert!(error("\"speed\": 0.5", "\"sped\": 0.5").contains("unknown field `sped`"));
    }
}
