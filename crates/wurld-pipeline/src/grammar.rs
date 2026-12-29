//! Shot grammar: a story written as intentions, turned into camera moves.
//!
//! A production's story is a *treatment*: a WURLD story whose shots may name
//! a `template` instead of a camera. A template places the camera from the
//! subject and the framing with `wurld_anim::framing`, through the story's
//! `frame` move, so the camera follows whatever the subject does.
//!
//! | Template | What it shoots |
//! | --- | --- |
//! | `establishing` | The place: a `route` or `view` of the scene, or a slow push from extreme wide on a subject |
//! | `reveal` | Starts close on the subject and pulls back and round to show where it is |
//! | `follow` | Stays with a moving subject: `from` is `behind`, `side` or `front` |
//! | `dialogue_ots` | Over the shoulder of `over`, looking at `subject` |
//! | `insert` | A short close detail |
//! | `montage` | `count` short shots of the subject at different sizes and angles, all from one side |
//!
//! Angles are relative to the subject's `heading` (given under `subjects`):
//! 0 is in front of the subject, 90 beside it, 180 behind, on the `side` of
//! the action line the story keeps to (`right` or `left`). A shot may give an
//! absolute compass `bearing` instead.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use wurld_anim::Story;
use wurld_anim::framing::ShotSize;
use wurld_anim::story::{Beat, Shot};
use wurld_core::math::sin;

pub const TEMPLATES: [&str; 6] = ["establishing", "reveal", "follow", "dialogue_ots", "insert", "montage"];

/// The story file of a production.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Treatment {
    pub wurld: u32,
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// Accepted so a plain story file is a treatment; the production's format decides both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<[u32; 2]>,
    /// What is known about each subject: which way it faces or travels.
    #[serde(default)]
    pub subjects: BTreeMap<String, SubjectHint>,
    /// Which side of the action line the camera keeps to, unless a shot says otherwise.
    #[serde(default)]
    pub side: Side,
    pub beats: Vec<TreatmentBeat>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubjectHint {
    /// Compass bearing the subject faces or moves along, in degrees. This is the action line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<f32>,
    /// Metres per second along the heading. 0 for a subject that stays put.
    #[serde(default)]
    pub speed: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// The camera stays to the subject's right: clockwise of its heading.
    #[default]
    Right,
    Left,
}

impl Side {
    fn sign(self) -> f32 {
        match self {
            Side::Right => 1.0,
            Side::Left => -1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreatmentBeat {
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// Story shots, each optionally with `template` and its arguments.
    pub shots: Vec<Value>,
}

/// The arguments a templated shot may give, beside the fields of a story shot.
#[derive(Clone, Debug, Default, Deserialize)]
struct Args {
    template: Option<String>,
    subject: Option<Value>,
    over: Option<Value>,
    /// Degrees round from the front of the subject, on the story's side.
    angle: Option<f32>,
    to_angle: Option<f32>,
    /// Absolute compass bearing from subject to camera; replaces `angle`.
    bearing: Option<f32>,
    side: Option<Side>,
    size: Option<ShotSize>,
    to_size: Option<ShotSize>,
    elevation: Option<f32>,
    fov: Option<f32>,
    /// `follow`: `behind`, `side` or `front`. `establishing` with a route: start fraction.
    from: Option<Value>,
    to: Option<f64>,
    route: Option<String>,
    view: Option<String>,
    /// `montage`: number of shots.
    count: Option<u32>,
    /// `montage`: local hour of each shot.
    hours: Option<Vec<f64>>,
    #[serde(flatten)]
    shot: Map<String, Value>,
}

/// What the pipeline remembers about a shot beyond the story: how it was
/// asked for. Continuity checks and QC use it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShotNote {
    pub template: String,
    /// The group name of the subject, when the shot has one.
    pub subject: String,
    /// The subject's heading and speed, when the story gave them.
    pub heading: Option<f32>,
    pub speed: f32,
    pub beat: String,
}

/// A story ready to shoot, with a note per shot id.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub story: Story,
    pub notes: BTreeMap<String, ShotNote>,
}

fn size_name(size: ShotSize) -> Value {
    serde_json::to_value(size).expect("a shot size serialises")
}

struct Expander<'a> {
    treatment: &'a Treatment,
    /// Place and place-time at the end of the previous shot, for `"time": "continue"`.
    previous: Option<(String, f64)>,
    first: bool,
}

impl Expander<'_> {
    fn hint(&self, subject: &Option<Value>) -> (String, SubjectHint) {
        match subject {
            Some(Value::String(name)) => (
                name.clone(),
                self.treatment.subjects.get(name).copied().unwrap_or_default(),
            ),
            _ => (String::new(), SubjectHint::default()),
        }
    }

    /// One shot of the treatment as story shots (a montage is several).
    fn expand(&mut self, raw: &Value, beat: &str) -> Result<Vec<(Shot, ShotNote)>, String> {
        let args: Args = serde_json::from_value(raw.clone()).map_err(|e| format!("a shot is malformed: {e}"))?;
        let id = args
            .shot
            .get("id")
            .and_then(Value::as_str)
            .ok_or("every shot needs an `id`")?
            .to_owned();
        let fail = |message: String| format!("shot `{id}`: {message}");
        let (subject_name, hint) = self.hint(&args.subject);
        let side = args.side.unwrap_or(self.treatment.side).sign();
        let heading = hint.heading.unwrap_or(0.0);
        let bearing = |angle: f32| args.bearing.unwrap_or(heading + side * angle);
        let subject = || {
            args.subject
                .clone()
                .ok_or_else(|| fail("this template needs a `subject`".into()))
        };
        let mut note = ShotNote {
            template: args.template.clone().unwrap_or_default(),
            subject: subject_name,
            heading: hint.heading,
            speed: hint.speed,
            beat: beat.to_owned(),
        };
        let mut shot = args.shot.clone();
        let frame = |fields: Value| -> Value {
            let mut camera = json!({ "move": "frame" });
            let object = camera.as_object_mut().expect("an object");
            for (key, value) in fields.as_object().expect("an object") {
                if !value.is_null() {
                    object.insert(key.clone(), value.clone());
                }
            }
            if let Some(fov) = args.fov {
                object.insert("fov".into(), json!(fov));
            }
            camera
        };
        let mut default_duration = 4.0;
        let mut montage = None;
        let camera = match args.template.as_deref() {
            None => {
                if !shot.contains_key("camera") {
                    return Err(fail(format!(
                        "give a `camera`, or a `template`: {}",
                        TEMPLATES.join(", ")
                    )));
                }
                // A plain shot may still name its subject, for the checks.
                if note.subject.is_empty()
                    && let Some(Value::String(name)) = shot.get("camera").and_then(|c| c.get("subject"))
                {
                    note.subject = name.clone();
                    let hint = self.treatment.subjects.get(name).copied().unwrap_or_default();
                    (note.heading, note.speed) = (hint.heading, hint.speed);
                }
                None
            }
            Some("establishing") => {
                default_duration = 5.0;
                if self.first && !shot.contains_key("transition") {
                    shot.insert("transition".into(), json!({ "kind": "fade", "seconds": 1.0 }));
                }
                Some(if let Some(route) = &args.route {
                    let from = args.from.as_ref().and_then(Value::as_f64).unwrap_or(0.0);
                    json!({ "move": "route", "route": route, "from": from, "to": args.to.unwrap_or(1.0) })
                } else if let Some(view) = &args.view {
                    json!({ "move": "view", "view": view })
                } else {
                    let angle = args.angle.unwrap_or(60.0);
                    frame(json!({
                        "subject": subject().map_err(|_| fail("an establishing shot needs a `route`, a `view` or a `subject`".into()))?,
                        "size": size_name(args.size.unwrap_or(ShotSize::ExtremeWide)),
                        "to_size": size_name(args.to_size.unwrap_or(ShotSize::Wide)),
                        "bearing": bearing(angle),
                        "to_bearing": bearing(args.to_angle.unwrap_or(angle + 20.0)),
                        "elevation": args.elevation.unwrap_or(14.0),
                    }))
                })
            }
            Some("reveal") => {
                default_duration = 6.0;
                let angle = args.angle.unwrap_or(150.0);
                Some(frame(json!({
                    "subject": subject()?,
                    "size": size_name(args.size.unwrap_or(ShotSize::Medium)),
                    "to_size": size_name(args.to_size.unwrap_or(ShotSize::ExtremeWide)),
                    "bearing": bearing(angle),
                    "to_bearing": bearing(args.to_angle.unwrap_or(angle - 45.0)),
                    "elevation": args.elevation.unwrap_or(10.0),
                })))
            }
            Some("follow") => {
                default_duration = 5.0;
                let from = args.from.as_ref().and_then(Value::as_str).unwrap_or("behind");
                let angle = args.angle.unwrap_or(match from {
                    "behind" => 160.0,
                    "side" => 90.0,
                    "front" => 25.0,
                    other => return Err(fail(format!("`from` is behind, side or front, not `{other}`"))),
                });
                let bearing = bearing(angle);
                // Lead room: a subject crossing the frame sits on the third it is leaving.
                let across = sin((bearing - heading).to_radians());
                let thirds = if hint.speed > 0.0 { -0.6 * across } else { 0.0 };
                Some(frame(json!({
                    "subject": subject()?,
                    "size": size_name(args.size.unwrap_or(ShotSize::Full)),
                    "to_size": args.to_size.map(size_name),
                    "bearing": bearing,
                    "to_bearing": args.to_angle.map(|a| args.bearing.unwrap_or(heading + side * a)),
                    "elevation": args.elevation.unwrap_or(8.0),
                    "thirds": (thirds * 100.0).round() / 100.0,
                    "ease": "linear",
                })))
            }
            Some("dialogue_ots") => {
                default_duration = 3.0;
                let over = args
                    .over
                    .clone()
                    .ok_or_else(|| fail("`dialogue_ots` needs `over`: whose shoulder to look past".into()))?;
                Some(frame(json!({ "subject": subject()?, "over": over, "side": side })))
            }
            Some("insert") => {
                default_duration = 1.5;
                Some(frame(json!({
                    "subject": subject()?,
                    "size": size_name(args.size.unwrap_or(ShotSize::CloseUp)),
                    "bearing": bearing(args.angle.unwrap_or(45.0)),
                    "elevation": args.elevation.unwrap_or(0.0),
                })))
            }
            Some("montage") => {
                let count = args.count.unwrap_or(4).clamp(2, 24) as usize;
                default_duration = count as f64 * 1.5;
                let sizes = [ShotSize::Wide, ShotSize::Medium, ShotSize::Full, ShotSize::CloseUp];
                let angles = [35.0, 110.0, 70.0, 150.0];
                let subject = subject()?;
                montage = Some(
                    (0..count)
                        .map(|i| {
                            frame(json!({
                                "subject": subject,
                                "size": size_name(args.size.unwrap_or(sizes[i % 4])),
                                "bearing": bearing(args.angle.unwrap_or(0.0) + angles[i % 4]),
                                "elevation": args.elevation.unwrap_or(if i % 2 == 0 { 6.0 } else { 12.0 }),
                            }))
                        })
                        .collect::<Vec<_>>(),
                );
                None
            }
            Some(other) => {
                return Err(fail(format!(
                    "there is no template `{other}`; there are: {}",
                    TEMPLATES.join(", ")
                )));
            }
        };
        if let Some(camera) = camera {
            shot.insert("camera".into(), camera);
        }
        if !shot.contains_key("duration") {
            shot.insert("duration".into(), json!(default_duration));
        }
        // The action carries on across a cut in the same place unless a shot sets its time.
        let place = shot.get("place").and_then(Value::as_str).unwrap_or_default().to_owned();
        let continues = match shot.get("time") {
            Some(Value::String(word)) if word == "continue" => true,
            Some(Value::String(word)) => {
                return Err(fail(format!("`time` is seconds or \"continue\", not \"{word}\"")));
            }
            Some(_) => false,
            None => args.template.is_some(),
        };
        if continues {
            let time = match &self.previous {
                Some((before, end)) if *before == place => *end,
                _ => 0.0,
            };
            shot.insert("time".into(), json!(time));
        }
        let parse = |fields: Map<String, Value>| -> Result<Shot, String> {
            serde_json::from_value(Value::Object(fields)).map_err(|e| fail(e.to_string()))
        };
        let mut out = Vec::new();
        match montage {
            None => out.push((parse(shot)?, note)),
            Some(cameras) => {
                let whole = shot.get("duration").and_then(Value::as_f64).unwrap_or(default_duration);
                let each = whole / cameras.len() as f64;
                let start = shot.get("time").and_then(Value::as_f64).unwrap_or(0.0);
                let speed = shot.get("speed").and_then(Value::as_f64).unwrap_or(1.0);
                for (i, camera) in cameras.into_iter().enumerate() {
                    let mut part = shot.clone();
                    part.insert("id".into(), json!(format!("{id}-{}", i + 1)));
                    part.insert("camera".into(), camera);
                    part.insert("duration".into(), json!(each));
                    part.insert("time".into(), json!(start + i as f64 * each * speed));
                    if let Some(hours) = &args.hours
                        && !hours.is_empty()
                    {
                        part.insert("hour".into(), json!(hours[i % hours.len()]));
                    }
                    if i > 0 {
                        part.remove("captions");
                        part.remove("transition");
                    }
                    out.push((parse(part)?, note.clone()));
                }
            }
        }
        let last = &out.last().expect("at least one shot").0;
        self.previous = Some((last.place.clone(), last.time + last.duration * last.speed));
        self.first = false;
        Ok(out)
    }
}

/// Replaces each shot's `route_file` (a route written by
/// `tools/camera/solve_to_route.py`, named relative to `folder`) with a `keys`
/// camera move, stretched to the shot's `duration`. A shot without a duration
/// takes the route's own length.
pub fn inline_route_files(text: &str, folder: &std::path::Path) -> Result<String, String> {
    let mut treatment: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let beats = treatment.get_mut("beats").and_then(Value::as_array_mut);
    for shot in beats
        .into_iter()
        .flatten()
        .filter_map(|beat| beat.get_mut("shots").and_then(Value::as_array_mut))
        .flatten()
        .filter_map(Value::as_object_mut)
    {
        let Some(file) = shot.remove("route_file") else {
            continue;
        };
        let id = shot.get("id").and_then(Value::as_str).unwrap_or("?").to_owned();
        let fail = |message: String| format!("shot `{id}`: {message}");
        if shot.contains_key("template") || shot.contains_key("camera") {
            return Err(fail("`route_file` is the camera; drop `template` and `camera`".into()));
        }
        let path = folder.join(file.as_str().ok_or_else(|| fail("`route_file` is a path".into()))?);
        let route: Value = crate::read_json(&path).map_err(fail)?;
        let mut keys = route
            .get("keys")
            .and_then(Value::as_array)
            .filter(|keys| keys.len() >= 2)
            .cloned()
            .ok_or_else(|| fail(format!("{} has no `keys` (two or more)", path.display())))?;
        let time = |key: &Value| key.get("time").and_then(Value::as_f64).unwrap_or(0.0);
        let (start, end) = (time(&keys[0]), time(&keys[keys.len() - 1]));
        if end <= start {
            return Err(fail(format!("{}: key times do not increase", path.display())));
        }
        let duration = match shot.get("duration").and_then(Value::as_f64) {
            Some(duration) => duration,
            None => {
                shot.insert("duration".into(), json!(end - start));
                end - start
            }
        };
        for key in &mut keys {
            let t = (time(key) - start) / (end - start) * duration;
            key["time"] = json!((t * 1000.0).round() / 1000.0);
        }
        shot.insert("camera".into(), json!({ "move": "keys", "keys": keys }));
    }
    Ok(treatment.to_string())
}

impl Treatment {
    pub fn from_json(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    /// Expands every template. The story takes `fps` and `resolution` from the production.
    pub fn resolve(&self, fps: f64, resolution: [u32; 2]) -> Result<Resolved, String> {
        let mut expander = Expander {
            treatment: self,
            previous: None,
            first: true,
        };
        let mut notes = BTreeMap::new();
        let mut beats = Vec::new();
        for beat in &self.beats {
            let mut shots = Vec::new();
            for raw in &beat.shots {
                for (shot, note) in expander.expand(raw, &beat.id)? {
                    notes.insert(shot.id.clone(), note);
                    shots.push(shot);
                }
            }
            beats.push(Beat {
                id: beat.id.clone(),
                title: beat.title.clone(),
                shots,
            });
        }
        let story = Story {
            wurld: self.wurld,
            id: self.id.clone(),
            title: self.title.clone(),
            fps,
            resolution,
            beats,
        };
        // Parsing again runs the story's own checks: unique ids, durations, captions.
        let story = Story::from_json(&story.to_json())?;
        Ok(Resolved { story, notes })
    }
}

/// Applies an override file of one department to a story: a JSON merge patch
/// per shot id under `shots`, and one for every shot under `all`. Only the
/// fields the department owns may be set.
pub fn apply_overrides(story: &mut Story, department: &str, overrides: &Value) -> Result<(), String> {
    let allowed: &[&str] = match department {
        "camera" => &["camera", "handheld"],
        "lighting" => &["hour", "weather", "params"],
        "animation" => &["time", "speed", "params", "seed"],
        "fx" => &["params", "weather", "seed"],
        "edit" => &["duration", "transition", "captions"],
        other => return Err(format!("there is no department `{other}`")),
    };
    let fail = |message: String| format!("overrides/{department}.json: {message}");
    let object = overrides.as_object().ok_or_else(|| fail("expected an object".into()))?;
    let empty = Map::new();
    let section = |name: &str| -> Result<&Map<String, Value>, String> {
        match object.get(name) {
            None => Ok(&empty),
            Some(Value::Object(map)) => Ok(map),
            Some(_) => Err(fail(format!("`{name}` must be an object"))),
        }
    };
    let (all, shots) = (section("all")?, section("shots")?);
    let known: Vec<String> = story.shots().map(|s| s.id.clone()).collect();
    if let Some(unknown) = shots.keys().find(|id| !known.contains(id)) {
        return Err(fail(format!(
            "the story has no shot `{unknown}`; it has: {}",
            known.join(", ")
        )));
    }
    for beat in &mut story.beats {
        for shot in &mut beat.shots {
            let mut value = serde_json::to_value(&*shot).map_err(|e| e.to_string())?;
            for patch in [Some(all), shots.get(&shot.id).and_then(Value::as_object)]
                .into_iter()
                .flatten()
            {
                if let Some(key) = patch.keys().find(|key| !allowed.contains(&key.as_str())) {
                    return Err(fail(format!(
                        "shot `{}`: this department may set {}, not `{key}`",
                        shot.id,
                        allowed.join(", ")
                    )));
                }
                merge_patch(&mut value, &Value::Object(patch.clone()));
            }
            *shot = serde_json::from_value(value).map_err(|e| fail(format!("shot `{}`: {e}", shot.id)))?;
        }
    }
    *story = Story::from_json(&story.to_json()).map_err(fail)?;
    Ok(())
}

/// JSON merge patch (RFC 7386): objects merge, `null` removes, anything else replaces.
pub fn merge_patch(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(target), Value::Object(patch)) => {
            for (key, value) in patch {
                if value.is_null() {
                    target.remove(key);
                } else {
                    merge_patch(target.entry(key.clone()).or_insert(Value::Null), value);
                }
            }
        }
        (target, patch) => *target = patch.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_anim::story::{CameraMove, Subject, Transition};

    const TREATMENT: &str = r#"{
      "wurld": 1, "id": "t/walk", "title": "Walk",
      "subjects": { "walker": { "heading": 90, "speed": 1.35 } },
      "beats": [ { "id": "one", "shots": [
        { "id": "open", "template": "establishing", "place": "p", "route": "flight", "to": 0.5 },
        { "id": "side", "template": "follow", "place": "p", "subject": "walker", "from": "side", "duration": 4 },
        { "id": "cut", "template": "montage", "place": "p", "subject": "walker", "count": 3, "duration": 3 },
        { "id": "look", "template": "insert", "place": "p", "subject": "walker", "time": 1 },
        { "id": "plain", "place": "q", "duration": 2, "camera": { "move": "view", "view": "main" } }
      ] } ] }"#;

    #[test]
    fn templates_become_camera_moves() {
        let resolved = Treatment::from_json(TREATMENT)
            .unwrap()
            .resolve(24.0, [640, 360])
            .unwrap();
        let shots: Vec<&Shot> = resolved.story.shots().collect();
        let ids: Vec<&str> = shots.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["open", "side", "cut-1", "cut-2", "cut-3", "look", "plain"]);
        assert_eq!((resolved.story.fps, resolved.story.resolution), (24.0, [640, 360]));
        // The first establishing shot fades up and rides the route half way.
        assert_eq!(shots[0].transition, Transition::Fade { seconds: 1.0 });
        assert!(matches!(&shots[0].camera, CameraMove::Route { route, to, .. } if route == "flight" && *to == 0.5));
        // Beside a walker heading east, on its right: the camera is south of it,
        // and the walker, crossing the frame, is given room ahead.
        let CameraMove::Frame {
            subject,
            bearing,
            thirds,
            ..
        } = &shots[1].camera
        else {
            panic!("expected a framed shot")
        };
        assert_eq!((subject, *bearing), (&Subject::Group("walker".into()), 180.0));
        assert!(*thirds < -0.5);
        // The action carries on across cuts in one place; a set time is kept.
        assert_eq!(
            (shots[1].time, shots[2].time, shots[3].time, shots[4].time),
            (5.0, 9.0, 10.0, 11.0)
        );
        assert_eq!((shots[5].time, shots[6].time), (1.0, 0.0));
        assert_eq!(shots[2].duration, 1.0);
        let note = &resolved.notes["cut-2"];
        assert_eq!(
            (note.template.as_str(), note.subject.as_str(), note.heading),
            ("montage", "walker", Some(90.0))
        );
    }

    #[test]
    fn mistakes_name_the_shot() {
        let bad = |shot: &str| {
            let text = format!(r#"{{ "wurld": 1, "id": "t", "beats": [ {{ "id": "b", "shots": [ {shot} ] }} ] }}"#);
            Treatment::from_json(&text)
                .unwrap()
                .resolve(24.0, [64, 36])
                .unwrap_err()
        };
        assert!(bad(r#"{ "id": "a", "template": "zoom", "place": "p" }"#).contains("no template `zoom`"));
        assert!(bad(r#"{ "id": "a", "template": "reveal", "place": "p" }"#).contains("needs a `subject`"));
        assert!(bad(r#"{ "id": "a", "place": "p", "duration": 1 }"#).contains("give a `camera`"));
        assert!(
            bad(r#"{ "id": "a", "template": "insert", "place": "p", "subject": "s", "colour": 1 }"#).contains("colour")
        );
    }

    #[test]
    fn overrides_patch_only_what_a_department_owns() {
        let mut story = Treatment::from_json(TREATMENT)
            .unwrap()
            .resolve(24.0, [64, 36])
            .unwrap()
            .story;
        let lighting = json!({ "all": { "weather": "mist" }, "shots": { "side": { "hour": 17.5 } } });
        apply_overrides(&mut story, "lighting", &lighting).unwrap();
        let side = story.shots().find(|s| s.id == "side").unwrap();
        assert_eq!((side.hour, side.weather.as_deref()), (Some(17.5), Some("mist")));
        let camera = json!({ "shots": { "side": { "camera": { "elevation": 20 } } } });
        apply_overrides(&mut story, "camera", &camera).unwrap();
        let side = story.shots().find(|s| s.id == "side").unwrap();
        assert!(
            matches!(&side.camera, CameraMove::Frame { elevation, bearing, .. } if *elevation == 20.0 && *bearing == 180.0)
        );
        let wrong = json!({ "shots": { "side": { "duration": 9 } } });
        assert!(
            apply_overrides(&mut story, "camera", &wrong)
                .unwrap_err()
                .contains("may set")
        );
        let missing = json!({ "shots": { "nope": {} } });
        assert!(
            apply_overrides(&mut story, "edit", &missing)
                .unwrap_err()
                .contains("no shot `nope`")
        );
    }
    #[test]
    fn a_route_file_becomes_keys_stretched_to_the_shot() {
        let folder = std::env::temp_dir().join(format!("wurld-pipeline-route-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("cameras")).unwrap();
        std::fs::write(
            folder.join("cameras/fly.route.json"),
            r#"{ "name": "fly", "keys": [
                { "time": 2, "position": [0, 5, 0], "target": [0, 0, -10], "fov": 40 },
                { "time": 4, "position": [10, 5, 0], "target": [10, 0, -10], "fov": 40 },
                { "time": 10, "position": [40, 5, 0], "target": [40, 0, -10], "fov": 40 } ] }"#,
        )
        .unwrap();
        let text = r#"{ "wurld": 1, "id": "t", "beats": [{ "id": "b", "shots": [
            { "id": "fly", "place": "p", "duration": 4, "route_file": "cameras/fly.route.json" },
            { "id": "own", "place": "p", "route_file": "cameras/fly.route.json" } ] }] }"#;
        let inlined = inline_route_files(text, &folder).unwrap();
        let story = Treatment::from_json(&inlined)
            .unwrap()
            .resolve(24.0, [320, 180])
            .unwrap()
            .story;
        let shots: Vec<_> = story.shots().collect();
        let CameraMove::Keys { keys } = &shots[0].camera else {
            panic!("expected keys");
        };
        assert_eq!(keys.iter().map(|k| k.time).collect::<Vec<_>>(), [0.0, 1.0, 4.0]);
        assert_eq!(keys[2].position.x, 40.0);
        // Without a duration the shot is as long as the route.
        assert_eq!(shots[1].duration, 8.0);

        let both = text.replace(r#""duration": 4"#, r#""template": "insert""#);
        assert!(inline_route_files(&both, &folder).unwrap_err().contains("shot `fly`"));
        let missing = text.replace("fly.route.json", "none.json");
        assert!(inline_route_files(&missing, &folder).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
