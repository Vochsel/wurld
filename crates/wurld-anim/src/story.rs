//! Stories: films as data. A story is beats of shots; each shot names a
//! place, a camera move, the time of day and weather, captions and parameter
//! overrides. See `docs/ARCHITECTURE.md`, "Stories", for a full example.

use crate::framing::{Framing, ShotSize, frame, over_shoulder, subject_bounds};
use crate::rail::sample_route;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wurld_core::math::{cos, sin};
use wurld_core::{Aabb, Camera, Route, RouteKey, Scene, Vec3};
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
    /// Adds the small drift and shake of a camera held in the hand to
    /// whatever move the shot makes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handheld: Option<Handheld>,
}

/// The unsteadiness of a hand-held camera.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handheld {
    /// How far the camera wanders, in metres. 0.03 is a steady operator; 0.15 is running.
    #[serde(default = "default_shake")]
    pub amount: f32,
    /// How quickly it wanders, in wobbles per second.
    #[serde(default = "default_shake_frequency")]
    pub frequency: f32,
    #[serde(default)]
    pub seed: u32,
}

fn default_shake() -> f32 {
    0.03
}

fn default_shake_frequency() -> f32 {
    1.2
}

impl Handheld {
    /// Moves a camera as the hand would at `time` seconds. The aim wanders
    /// more than the position, as a held camera pivots about the grip.
    pub fn apply(&self, camera: &mut Camera, time: f32) {
        let distance = camera.position.distance(camera.target).max(0.1);
        camera.position += crate::keys::wobble(time, self.frequency, self.seed) * self.amount;
        let aim = crate::keys::wobble(time + 31.7, self.frequency * 1.3, self.seed ^ 0x5bd1_e995);
        camera.target += aim * self.amount * (0.6 + distance * 0.25);
    }
}

/// What a framed shot looks at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Subject {
    /// The points, primitives and instances of the scene that are in this
    /// group. The node `subject` makes one. An empty name is the whole scene.
    Group(String),
    /// A box given in the story itself.
    Bounds { min: Vec3, max: Vec3 },
}

impl Subject {
    /// The box around the subject in a cooked scene.
    pub fn bounds(&self, scene: &Scene) -> Result<Aabb, String> {
        match self {
            Subject::Bounds { min, max } => Ok(Aabb::new(*min, *max)),
            Subject::Group(name) => subject_bounds(scene, name)
                .ok_or_else(|| format!("the scene has nothing in the group `{name}` to frame")),
        }
    }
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
    /// Frame a subject by the name of the shot size: the camera is placed
    /// from the subject's bounds as they are at each frame, so it follows a
    /// subject that moves. Give `to_size` or `to_bearing` to push in or
    /// arc round over the shot, and `over` for an over-the-shoulder shot.
    Frame {
        subject: Subject,
        #[serde(default)]
        size: ShotSize,
        /// The size at the end of the shot, for a push in or a pull back.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_size: Option<ShotSize>,
        /// Compass bearing from the subject to the camera, in degrees.
        #[serde(default = "default_bearing")]
        bearing: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_bearing: Option<f32>,
        /// Degrees the camera looks down from (or, negative, up from).
        #[serde(default = "default_elevation")]
        elevation: f32,
        /// Rule of thirds: -1 puts the subject on the left third line, 1 on the right.
        #[serde(default)]
        thirds: f32,
        /// 1 puts the subject on the upper third line, -1 on the lower.
        #[serde(default)]
        thirds_vertical: f32,
        /// Shoot over the shoulder of this second subject, towards the first.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        over: Option<Subject>,
        /// Which shoulder for `over`: 1 is the right, -1 the left.
        #[serde(default = "one_f32")]
        side: f32,
        #[serde(default = "default_frame_fov")]
        fov: f32,
        #[serde(default)]
        ease: Ease,
    },
}

fn default_fov() -> f32 {
    45.0
}

fn default_frame_fov() -> f32 {
    35.0
}

fn default_bearing() -> f32 {
    180.0
}

fn default_elevation() -> f32 {
    5.0
}

fn one_f32() -> f32 {
    1.0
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

    /// The camera at `local` seconds into the shot, in the place's cooked
    /// scene, for a 16:9 picture.
    pub fn camera(&self, scene: &Scene, local: f64) -> Result<Camera, String> {
        self.camera_for(scene, local, 16.0 / 9.0)
    }

    /// Like [`Shot::camera`], for a picture `aspect` times as wide as it is
    /// high. Only framed shots depend on it.
    pub fn camera_for(&self, scene: &Scene, local: f64, aspect: f32) -> Result<Camera, String> {
        let mut camera = self.camera_move(scene, local, aspect)?;
        if let Some(handheld) = &self.handheld {
            // The hand moves in film time, also when the place is frozen.
            handheld.apply(&mut camera, local as f32);
        }
        Ok(camera)
    }

    fn camera_move(&self, scene: &Scene, local: f64, aspect: f32) -> Result<Camera, String> {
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
            CameraMove::Frame {
                subject,
                size,
                to_size,
                bearing,
                to_bearing,
                elevation,
                thirds,
                thirds_vertical,
                over,
                side,
                fov,
                ease,
            } => {
                let error = |e: String| format!("shot `{}`: {e}", self.id);
                let bounds = subject.bounds(scene).map_err(error)?;
                let t = ease.apply(progress) as f32;
                let mut camera = if let Some(over) = over {
                    over_shoulder(&bounds, &over.bounds(scene).map_err(error)?, *side, *fov)
                } else {
                    let framing = |size: ShotSize| Framing {
                        size,
                        bearing: bearing + (to_bearing.unwrap_or(*bearing) - bearing) * t,
                        elevation: *elevation,
                        thirds: *thirds,
                        thirds_vertical: *thirds_vertical,
                        fov: *fov,
                        aspect,
                    };
                    let from = frame(&bounds, &framing(*size));
                    match to_size {
                        Some(to) if to != size => {
                            let to = frame(&bounds, &framing(*to));
                            Camera {
                                position: from.position.lerp(to.position, t),
                                target: from.target.lerp(to.target, t),
                                focus: from.focus + (to.focus - from.focus) * t,
                                ..from
                            }
                        }
                        _ => from,
                    }
                };
                camera.name = self.id.clone();
                Ok(camera)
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
    fn framed_shots_follow_their_subject() {
        let text = r#"{ "wurld": 1, "id": "s", "beats": [{ "id": "b", "shots": [
          { "id": "push", "place": "p", "duration": 4,
            "camera": { "move": "frame", "subject": "hero", "size": "wide", "to_size": "close_up",
                        "bearing": 90, "thirds": -1, "ease": "linear" } },
          { "id": "box", "place": "p", "duration": 2, "handheld": { "amount": 0.05 },
            "camera": { "move": "frame", "subject": { "min": [0, 0, 0], "max": [1, 2, 1] }, "size": "medium" } },
          { "id": "ots", "place": "p", "duration": 2,
            "camera": { "move": "frame", "subject": "hero", "over": { "min": [3, 0, 8], "max": [3.5, 1.8, 8.4] } } }
        ] }] }"#;
        let story = Story::from_json(text).unwrap();
        assert_eq!(Story::from_json(&story.to_json()).unwrap(), story);
        let shots: Vec<&Shot> = story.shots().collect();
        let mut hero = wurld_core::Geometry::from_points(vec![Vec3::new(2.7, 0.0, 3.8), Vec3::new(3.3, 1.8, 4.2)]);
        crate::framing::mark_subject(&mut hero, "hero");
        let scene = Scene::new(std::sync::Arc::new(hero)).unwrap();
        let (start, end) = (
            shots[0].camera(&scene, 0.0).unwrap(),
            shots[0].camera(&scene, 4.0).unwrap(),
        );
        let distance = |c: &Camera| c.position.distance(Vec3::new(3.0, 1.0, 4.0));
        assert!(
            start.position.x > 6.0,
            "bearing 90 is east of the subject: {}",
            start.position
        );
        assert!(distance(&end) < distance(&start) * 0.35, "the shot pushes in");
        assert!(distance(&shots[0].camera(&scene, 2.0).unwrap()) < distance(&start));
        assert_eq!(end.name, "push");
        // The camera follows the subject wherever the scene has put it.
        let mut moved = wurld_core::Geometry::from_points(vec![Vec3::new(52.7, 0.0, 3.8), Vec3::new(53.3, 1.8, 4.2)]);
        crate::framing::mark_subject(&mut moved, "hero");
        let elsewhere = Scene::new(std::sync::Arc::new(moved)).unwrap();
        let shifted = shots[0].camera(&elsewhere, 0.0).unwrap();
        assert!((shifted.position - start.position - Vec3::X * 50.0).length() < 1e-3);
        // A hand-held shot wanders, smoothly and repeatably.
        let held = |local: f64| shots[1].camera(&scene, local).unwrap().position;
        assert!(held(0.5) != held(1.0) && held(0.5).distance(held(0.52)) < 0.01);
        assert_eq!(held(0.5), held(0.5));
        let over = shots[2].camera(&scene, 1.0).unwrap();
        assert!(over.position.z > 8.4, "behind the listener: {}", over.position);
        let missing = Story::from_json(&text.replace("\"hero\", \"size\"", "\"nobody\", \"size\"")).unwrap();
        assert_eq!(
            missing.shots().next().unwrap().camera(&scene, 0.0).unwrap_err(),
            "shot `push`: the scene has nothing in the group `nobody` to frame"
        );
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
