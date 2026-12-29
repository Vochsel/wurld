//! Performance: the cast's acting and voices, from `cast.json`.
//!
//! A production with characters keeps one file beside its story:
//!
//! ```json
//! { "place": "oak-hollow",
//!   "characters": {
//!     "pip": { "param": "pip_performance", "at": [-2.4, 1.0], "facing": 90,
//!              "voice": { "flite": "slt", "pitch": 260, "stretch": 1.04 },
//!              "performance": { "seed": 4 } } },
//!   "shots": { "hello": { "pip": {
//!     "walks": [{ "start": 0, "end": 2.5, "from": [-6, 1], "to": [-2.4, 1] }],
//!     "keys": [{ "at": 3, "ease": 0.4, "body": "right wave", "face": { "mouthSmile": 0.8 } }] } } },
//!   "lines": [{ "shot": "hello", "at": 3.1, "who": "pip", "text": "Hello!" }] }
//! ```
//!
//! Acting is written shot by shot, in seconds into the shot, with walks in
//! the place's own metres (x east, z south). The stage lays every shot's
//! acting on the place's clock, so a pose held at a cut is still held after
//! it, speaks each line with Flite, and hands the story stage one performance
//! per character to set as a place parameter. It also writes the voices as
//! one track for the sound stage, and where the feet land in each walk.
//!
//! Without `flite` and `sox` the lines are timed by their length and stay
//! silent, and the run says so.

use super::starts;
use crate::media;
use crate::qc::{Finding, Fix, Severity};
use crate::run::{Ctx, Outcome, Stage};
use crate::sound::RATE;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use wurld_anim::Story;
use wurld_core::StableHasher;
use wurld_core::math::{cos, sin};

/// `cast.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cast {
    /// The place whose shots take the performances. Empty: every shot.
    pub place: String,
    pub characters: BTreeMap<String, Role>,
    /// Acting by shot id, then by character: `keys`, `walks` and `blinks`,
    /// timed in seconds into the shot.
    pub shots: BTreeMap<String, BTreeMap<String, Acting>>,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Role {
    /// The place parameter that takes this character's performance.
    pub param: String,
    /// Where the place stands the character, x and z in metres, and the
    /// compass bearing it faces there. Walks are written in the place's
    /// metres and turned into the character's own with these.
    pub at: [f64; 2],
    pub facing: f64,
    pub voice: Voice,
    /// Metres between one footfall and the next.
    pub step: f64,
    /// Where the voice sits between the speakers, -1 left to 1 right.
    pub pan: f32,
    /// Fields of the performance that hold for the whole film: `seed`,
    /// `blink_every`, `breaths`, `life`.
    pub performance: Map<String, Value>,
}

impl Default for Role {
    fn default() -> Self {
        Self {
            param: String::new(),
            at: [0.0, 0.0],
            facing: 180.0,
            voice: Voice::default(),
            step: 0.24,
            pan: 0.0,
            performance: Map::new(),
        }
    }
}

/// How Flite and SoX make a character's voice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Voice {
    /// A Flite voice: `slt`, `rms`, `kal`, `awb`.
    pub flite: String,
    /// Hundredths of a semitone up or down; the timing is left alone.
    pub pitch: f64,
    /// Above 1 speaks slower.
    pub stretch: f64,
    /// Decibels louder or quieter than the others.
    pub gain: f64,
    /// How far the mouth opens for this voice; 1 is usual.
    pub energy: Option<f64>,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            flite: "slt".into(),
            pitch: 0.0,
            stretch: 1.0,
            gain: 0.0,
            energy: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Acting {
    pub keys: Vec<Map<String, Value>>,
    pub walks: Vec<WalkSpec>,
    pub blinks: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WalkSpec {
    pub start: f64,
    pub end: f64,
    pub from: [f64; 2],
    pub to: [f64; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub shot: String,
    /// Seconds into the shot.
    pub at: f64,
    pub who: String,
    pub text: String,
}

/// A line as it was spoken.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spoken {
    pub who: String,
    pub text: String,
    pub shot: String,
    /// Seconds into the shot, and seconds of film from the first shot.
    pub at: f64,
    pub start: f64,
    pub end: f64,
    /// False when there was no voice to speak it with.
    pub voiced: bool,
    pub pan: f32,
    /// The voice alone, relative to the stage's folder.
    pub file: String,
}

/// A foot landing in a walk.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Footfall {
    pub who: String,
    pub shot: String,
    /// Seconds of film from the first shot.
    pub at: f64,
    /// Where it lands, in the place's metres.
    pub position: [f64; 2],
}

/// `performance/performance.json`: what the stage hands on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Performances {
    pub place: String,
    /// Place parameter to the performance's JSON.
    pub params: BTreeMap<String, String>,
    pub lines: Vec<Spoken>,
    pub footfalls: Vec<Footfall>,
    /// True when Flite and SoX spoke the lines.
    pub voiced: bool,
    pub findings: Vec<Finding>,
}

impl Performances {
    pub fn load(ctx: &Ctx) -> Result<Self, String> {
        crate::read_json(&ctx.dir(Stage::Performance).join("performance.json"))
    }
}

pub fn cast_file(ctx: &Ctx) -> PathBuf {
    ctx.folder.join(&ctx.production.cast)
}

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    // The shots' lengths and clocks decide where the acting falls.
    super::story::key(ctx, hasher)?;
    hasher.u64(ctx.file_hash(&cast_file(ctx)));
    hasher.u64(tools() as u64);
    Ok(())
}

/// True when both `flite` and `sox` answer.
pub fn tools() -> bool {
    // Flite's `--version` answers and fails; that either starts is enough.
    let runs = |tool: &str| Command::new(tool).arg("--version").output().is_ok();
    runs("flite") && runs("sox")
}

/// A point of the place in a character's own metres: x to its left... the
/// character faces +Z, and the place turned it to face `facing`.
fn local(role: &Role, point: [f64; 2]) -> [f64; 2] {
    let turn = (180.0 - role.facing).to_radians() as f32;
    let (s, c) = (sin(turn) as f64, cos(turn) as f64);
    let (dx, dz) = (point[0] - role.at[0], point[1] - role.at[1]);
    let round = |v: f64| (v * 1e4).round() / 1e4;
    [round(dx * c - dz * s), round(dx * s + dz * c)]
}

/// The share of a walk done at the share `u` of its time: an even pace but
/// for a short start and stop. The same curve as `wurld_character::perform`.
fn walked(u: f64, seconds: f64) -> f64 {
    let soft = (0.45 / seconds.max(0.1)).min(0.4);
    let u = u.clamp(0.0, 1.0);
    let whole = 1.0 - soft;
    let done = if u < soft {
        u * u / (2.0 * soft)
    } else if u < 1.0 - soft {
        u - soft * 0.5
    } else {
        whole - (1.0 - u) * (1.0 - u) / (2.0 * soft)
    };
    done / whole
}

/// When the feet land in a walk, as seconds from its start, and how far along.
fn steps(walk: &WalkSpec, step: f64) -> Vec<(f64, f64)> {
    let (dx, dz) = (walk.to[0] - walk.from[0], walk.to[1] - walk.from[1]);
    let length = (dx * dx + dz * dz).sqrt();
    let seconds = walk.end - walk.start;
    if step <= 0.01 || seconds <= 0.0 || length < step * 0.5 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut next = step * 0.5;
    const PARTS: usize = 400;
    for i in 1..=PARTS {
        let u = i as f64 / PARTS as f64;
        while walked(u, seconds) * length >= next && next <= length {
            out.push((u * seconds, next / length));
            next += step;
        }
    }
    out
}

/// Flite's `-psdur` output, `pau:0.217 hh:0.262 …`, as the performance wants
/// it: `pau 0.217, hh 0.262`. Returns it with the time the last sound ends.
fn sounds(text: &str) -> Option<(String, f64)> {
    let mut parts = Vec::new();
    let mut end = 0.0;
    for word in text.split_whitespace() {
        let (name, at) = word.split_once(':')?;
        end = at.parse::<f64>().ok()?;
        parts.push(format!("{name} {end:.3}"));
    }
    (!parts.is_empty()).then(|| (parts.join(", "), end))
}

fn run_tool(tool: &str, args: &[String]) -> Result<String, String> {
    let out = Command::new(tool)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run {tool}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{tool} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Speaks a line into `file` (48 kHz mono) and returns its sounds and length.
fn speak(voice: &Voice, text: &str, file: &Path) -> Result<(String, f64), String> {
    let raw = file.with_extension("raw.wav");
    let path = |p: &Path| p.to_string_lossy().into_owned();
    let said = run_tool(
        "flite",
        &[
            "-voice".into(),
            voice.flite.clone(),
            "--setf".into(),
            format!("duration_stretch={}", voice.stretch),
            "-psdur".into(),
            "-t".into(),
            text.to_owned(),
            "-o".into(),
            path(&raw),
        ],
    )?;
    let timed = sounds(&said).ok_or_else(|| format!("flite gave no sounds for \"{text}\""))?;
    let mut args: Vec<String> = vec![path(&raw), "-r".into(), RATE.to_string(), "-c".into(), "1".into()];
    args.extend([path(file), "pitch".into(), voice.pitch.to_string()]);
    args.extend(["highpass", "70", "treble", "3", "5000", "gain", "-n"].map(String::from));
    args.push((-3.0 + voice.gain).to_string());
    run_tool("sox", &args)?;
    let _ = std::fs::remove_file(&raw);
    Ok(timed)
}

fn finding(check: &str, severity: Severity, shot: &str, message: String, suggestion: &str) -> Finding {
    Finding {
        check: check.to_owned(),
        stage: "performance".to_owned(),
        severity,
        shot: shot.to_owned(),
        message,
        fix: Some(Fix {
            department: "cast".to_owned(),
            suggestion: suggestion.to_owned(),
            patch: None,
        }),
        ..Default::default()
    }
}

/// Lays the cast's acting on the place's clock. `say` speaks a line and
/// returns its sounds and length, or `None` to leave it silent.
pub fn perform(
    cast: &Cast,
    story: &Story,
    mut say: impl FnMut(usize, &Role, &Line) -> Result<Option<(String, f64, String)>, String>,
) -> Result<Performances, String> {
    let shots: Vec<_> = story.shots().collect();
    let begins = starts(story);
    let find = |id: &str| -> Result<usize, String> {
        shots.iter().position(|s| s.id == id).ok_or_else(|| {
            let known: Vec<&str> = shots.iter().map(|s| s.id.as_str()).collect();
            format!("cast: the story has no shot `{id}`; it has: {}", known.join(", "))
        })
    };
    let role = |who: &str| -> Result<&Role, String> {
        cast.characters.get(who).ok_or_else(|| {
            let known: Vec<&str> = cast.characters.keys().map(String::as_str).collect();
            format!("cast: there is no character `{who}`; there are: {}", known.join(", "))
        })
    };
    let mut out = Performances {
        place: cast.place.clone(),
        ..Default::default()
    };
    // The place's clock in each acted shot must run on from the one before,
    // or two shots' keys would land on the same moments.
    let mut acted: Vec<usize> = Vec::new();
    for id in cast.shots.keys().chain(cast.lines.iter().map(|l| &l.shot)) {
        let index = find(id)?;
        if !acted.contains(&index) {
            acted.push(index);
        }
    }
    acted.sort_unstable();
    for pair in acted.windows(2) {
        let (a, b) = (shots[pair[0]], shots[pair[1]]);
        if b.time + 1e-6 < a.time + a.duration * a.speed {
            return Err(format!(
                "cast: shot `{}` starts the place's clock at {:.2} s, before shot `{}` ends at {:.2} s, so their acting would overlap; give the shots `\"time\": \"continue\"` (templates do it themselves)",
                b.id,
                b.time,
                a.id,
                a.time + a.duration * a.speed
            ));
        }
    }
    /// A character's keys, walks, blinks and speech.
    type Track = (Vec<Value>, Vec<Value>, Vec<f64>, Vec<Value>);
    let mut tracks: BTreeMap<&str, Track> = BTreeMap::new();
    for name in cast.characters.keys() {
        tracks.insert(name, Default::default());
    }
    for (id, parts) in &cast.shots {
        let index = find(id)?;
        let shot = shots[index];
        let clock = |t: f64| ((shot.time + t * shot.speed) * 1e4).round() / 1e4;
        for (who, acting) in parts {
            let role = role(who)?;
            let track = tracks.get_mut(who.as_str()).expect("every character has a track");
            for key in &acting.keys {
                let mut key = key.clone();
                let at = key.get("at").and_then(Value::as_f64).unwrap_or(0.0);
                if at > shot.duration + 1e-6 {
                    out.findings.push(finding(
                        "key_after_shot",
                        Severity::Warning,
                        id,
                        format!(
                            "`{who}` has a key at {at:.2} s, but the shot is {:.2} s long; it plays in the next shot",
                            shot.duration
                        ),
                        "move the key into the shot it belongs to, or lengthen the shot",
                    ));
                }
                key.insert("at".into(), json!(clock(at)));
                track.0.push(Value::Object(key));
            }
            for walk in &acting.walks {
                if walk.end <= walk.start {
                    return Err(format!("cast: shot `{id}`: a walk of `{who}` ends before it starts"));
                }
                track.1.push(json!({
                    "start": clock(walk.start), "end": clock(walk.end),
                    "from": local(role, walk.from), "to": local(role, walk.to),
                }));
                for (t, along) in steps(walk, role.step) {
                    let at = walk.start + t;
                    if at <= shot.duration {
                        out.footfalls.push(Footfall {
                            who: who.clone(),
                            shot: id.clone(),
                            at: ((begins[index] + at) * 1e3).round() / 1e3,
                            position: [
                                walk.from[0] + (walk.to[0] - walk.from[0]) * along,
                                walk.from[1] + (walk.to[1] - walk.from[1]) * along,
                            ],
                        });
                    }
                }
            }
            track.2.extend(acting.blinks.iter().map(|&b| clock(b)));
        }
    }
    let mut last_end: BTreeMap<&str, (f64, &str)> = BTreeMap::new();
    for (number, line) in cast.lines.iter().enumerate() {
        let index = find(&line.shot)?;
        let shot = shots[index];
        let role = role(&line.who)?;
        let spoken = say(number, role, line)?;
        let voiced = spoken.is_some();
        // A silent line still takes its time: about fifteen sounds a second.
        let (sounds, length, file) =
            spoken.unwrap_or_else(|| (String::new(), 0.3 + line.text.len() as f64 * 0.065, String::new()));
        let start = begins[index] + line.at;
        if line.at + length > shot.duration + 0.05 {
            out.findings.push(finding(
                "line_overrun",
                Severity::Warning,
                &line.shot,
                format!(
                    "{} says \"{}\" from {:.2} to {:.2} s, but the shot is {:.2} s long: the line is cut by the next shot",
                    line.who,
                    line.text,
                    line.at,
                    line.at + length,
                    shot.duration
                ),
                "start the line earlier, shorten it, or lengthen the shot in story.json",
            ));
        }
        if let Some((end, other)) = last_end.get(line.who.as_str())
            && start < *end
        {
            out.findings.push(finding(
                "line_overlap",
                Severity::Warning,
                &line.shot,
                format!(
                    "{} starts \"{}\" {:.2} s before finishing \"{other}\"",
                    line.who,
                    line.text,
                    end - start
                ),
                "move the line's `at` later",
            ));
        }
        last_end.insert(&line.who, (start + length, &line.text));
        if voiced {
            let mut speech =
                json!({ "at": ((shot.time + line.at * shot.speed) * 1e4).round() / 1e4, "sounds": sounds });
            if let Some(energy) = role.voice.energy {
                speech["energy"] = json!(energy);
            }
            tracks
                .get_mut(line.who.as_str())
                .expect("every character has a track")
                .3
                .push(speech);
        }
        out.lines.push(Spoken {
            who: line.who.clone(),
            text: line.text.clone(),
            shot: line.shot.clone(),
            at: line.at,
            start: (start * 1e3).round() / 1e3,
            end: ((start + length) * 1e3).round() / 1e3,
            voiced,
            pan: role.pan,
            file,
        });
    }
    for (name, (mut keys, mut walks, mut blinks, speech)) in tracks {
        let role = &cast.characters[name];
        if role.param.is_empty() {
            return Err(format!(
                "cast: `{name}` needs a `param`: the place parameter that takes the performance"
            ));
        }
        let at = |v: &Value, field: &str| v.get(field).and_then(Value::as_f64).unwrap_or(0.0);
        keys.sort_by(|a, b| at(a, "at").total_cmp(&at(b, "at")));
        walks.sort_by(|a, b| at(a, "start").total_cmp(&at(b, "start")));
        blinks.sort_by(f64::total_cmp);
        let mut performance = role.performance.clone();
        performance.insert("keys".into(), Value::Array(keys));
        performance.insert("walks".into(), Value::Array(walks));
        if !blinks.is_empty() {
            performance.insert("blinks".into(), json!(blinks));
        }
        if !speech.is_empty() {
            performance.insert("speech".into(), Value::Array(speech));
        }
        let text = Value::Object(performance).to_string();
        wurld_character::Performance::from_json(&text)
            .map(|_| ())
            .map_err(|e| format!("cast: `{name}`: {e}"))?;
        out.params.insert(role.param.clone(), text);
    }
    out.footfalls.sort_by(|a, b| a.at.total_cmp(&b.at));
    Ok(out)
}

/// The voices of a film on one track, from the first shot. Each line's file
/// is read from `folder`.
pub fn dialogue(lines: &[Spoken], folder: &Path, seconds: f64) -> Result<Vec<[f32; 2]>, String> {
    let mut out = vec![[0.0f32; 2]; (seconds.max(0.0) * RATE as f64).round() as usize];
    for line in lines.iter().filter(|l| l.voiced && !l.file.is_empty()) {
        let (rate, voice) = media::read_wav(&folder.join(&line.file))?;
        if rate != RATE {
            return Err(format!("{}: {rate} Hz, not {RATE}", line.file));
        }
        let from = (line.start * RATE as f64).round() as usize;
        let pan = line.pan.clamp(-1.0, 1.0);
        let (left, right) = ((1.0 - pan).min(1.0), (1.0 + pan).min(1.0));
        for (i, sample) in voice.iter().enumerate() {
            let Some(frame) = out.get_mut(from + i) else { break };
            let mono = (sample[0] + sample[1]) * 0.5;
            frame[0] += mono * left;
            frame[1] += mono * right;
        }
    }
    Ok(out)
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let folder = ctx.dir(Stage::Performance);
    let file = cast_file(ctx);
    let output = |names: &[&str]| names.iter().map(|f| format!("performance/{f}")).collect::<Vec<_>>();
    if !file.is_file() {
        crate::write_json(&folder.join("performance.json"), &Performances::default())?;
        return Ok(Outcome {
            outputs: output(&["performance.json"]),
            note: format!("no {}: nobody acts or speaks", ctx.production.cast),
            units: 0.0,
        });
    }
    let cast: Cast = crate::read_json(&file)?;
    let story = super::story::resolve(ctx)?.0.story;
    let voiced = tools();
    let voices = folder.join("voices");
    if voiced {
        std::fs::create_dir_all(&voices).map_err(|e| format!("cannot create {}: {e}", voices.display()))?;
    }
    let mut performances = perform(&cast, &story, |number, role, line| {
        if !voiced {
            return Ok(None);
        }
        let name = format!("voices/{:02}-{}.wav", number + 1, line.who);
        let (sounds, length) = speak(&role.voice, &line.text, &folder.join(&name))?;
        Ok(Some((sounds, length, name)))
    })?;
    performances.voiced = voiced;
    if !voiced && !cast.lines.is_empty() {
        performances.findings.push(finding(
            "voice_missing",
            Severity::Warning,
            "",
            format!(
                "{} line(s) are silent and no mouth moves: `flite` and `sox` are not both installed",
                cast.lines.len()
            ),
            "install them (apt install flite sox) and run again",
        ));
    }
    let track = dialogue(&performances.lines, &folder, story.duration())?;
    media::write_wav(&folder.join("dialogue.wav"), RATE, &track)?;
    crate::write_json(&folder.join("performance.json"), &performances)?;
    // The script as a table, for people.
    let mut text = format!(
        "# {}: who says what\n\n| Shot | At | Film | Who | Line | Length |\n| --- | --- | --- | --- | --- | --- |\n",
        ctx.production.id
    );
    for line in &performances.lines {
        text += &format!(
            "| {} | {:.2} s | {:.2} s | {} | {} | {:.2} s{} |\n",
            line.shot,
            line.at,
            line.start,
            line.who,
            line.text,
            line.end - line.start,
            if line.voiced { "" } else { " (silent)" }
        );
    }
    text += "\n| Character | Parameter | Keys | Walks | Footfalls |\n| --- | --- | --- | --- | --- |\n";
    for (name, role) in &cast.characters {
        let acting: Vec<&Acting> = cast.shots.values().filter_map(|s| s.get(name)).collect();
        text += &format!(
            "| {name} | {} | {} | {} | {} |\n",
            role.param,
            acting.iter().map(|a| a.keys.len()).sum::<usize>(),
            acting.iter().map(|a| a.walks.len()).sum::<usize>(),
            performances.footfalls.iter().filter(|f| f.who == *name).count()
        );
    }
    crate::write_file(&folder.join("performance.md"), text.as_bytes())?;
    Ok(Outcome {
        outputs: output(&["performance.json", "performance.md", "dialogue.wav"]),
        note: format!(
            "{} character(s), {} line(s){}, {} footfall(s), {} finding(s)",
            cast.characters.len(),
            performances.lines.len(),
            if voiced { "" } else { " (silent: no flite)" },
            performances.footfalls.len(),
            performances.findings.len()
        ),
        units: cast.lines.len().max(1) as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn story() -> Story {
        Story::from_json(
            r#"{ "wurld": 1, "id": "t", "title": "T", "fps": 24, "resolution": [320, 180], "beats": [{ "id": "b", "title": "B", "shots": [
                { "id": "one", "place": "p", "duration": 3, "camera": { "move": "view", "view": "main" } },
                { "id": "two", "place": "p", "duration": 2, "time": 3, "camera": { "move": "view", "view": "main" } } ] }] }"#,
        )
        .unwrap()
    }

    fn cast(json: &str) -> Cast {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn acting_is_laid_on_the_place_clock_and_walks_are_turned_to_the_character() {
        let cast = cast(
            r#"{ "characters": { "pip": { "param": "pip_performance", "at": [-2, 1], "facing": 90, "step": 0.5, "performance": { "seed": 4 } } },
                 "shots": { "one": { "pip": { "walks": [{ "start": 0, "end": 2, "from": [-5, 1], "to": [-2, 1] }],
                                               "keys": [{ "at": 2.5, "body": "right wave" }] } },
                            "two": { "pip": { "keys": [{ "at": 0.5, "ease": 0.2, "face": { "mouthSmile": 1 } }], "blinks": [1] } } },
                 "lines": [{ "shot": "two", "at": 0.25, "who": "pip", "text": "Hello" }] }"#,
        );
        let said = perform(&cast, &story(), |_, _, _| {
            Ok(Some((
                "pau 0.1, hh 0.2, ow 0.5".into(),
                0.5,
                "voices/01-pip.wav".into(),
            )))
        })
        .unwrap();
        let performance: Value = serde_json::from_str(&said.params["pip_performance"]).unwrap();
        // Facing east, three metres west of the mark is three metres behind.
        assert_eq!(performance["walks"][0]["from"], json!([0.0, -3.0]));
        assert_eq!(performance["walks"][0]["to"], json!([0.0, 0.0]));
        assert_eq!(performance["keys"][1]["at"], json!(3.5));
        assert_eq!(performance["blinks"], json!([4.0]));
        assert_eq!(performance["speech"][0]["at"], json!(3.25));
        assert_eq!(performance["seed"], json!(4));
        assert_eq!((said.lines[0].start, said.lines[0].end), (3.25, 3.75));
        // Three metres at half a metre a step: six footfalls, all in the first shot.
        assert_eq!(said.footfalls.len(), 6);
        assert!(said.footfalls.windows(2).all(|w| w[0].at < w[1].at && w[1].at <= 2.0));
        assert!(said.findings.is_empty());
    }

    #[test]
    fn lines_that_run_over_and_clocks_that_restart_are_reported() {
        let late = cast(
            r#"{ "characters": { "pip": { "param": "p" } }, "lines": [{ "shot": "two", "at": 1.8, "who": "pip", "text": "Hello there" }] }"#,
        );
        let said = perform(&late, &story(), |_, _, _| Ok(None)).unwrap();
        assert_eq!(said.findings[0].check, "line_overrun");
        assert!(!said.lines[0].voiced && said.params["p"].contains("\"keys\":[]"));

        let mut restarted = story();
        restarted.beats[0].shots[1].time = 0.0;
        let both = cast(
            r#"{ "characters": { "pip": { "param": "p" } }, "shots": { "one": { "pip": {} }, "two": { "pip": {} } } }"#,
        );
        let error = perform(&both, &restarted, |_, _, _| Ok(None)).unwrap_err();
        assert!(error.contains("\"time\": \"continue\""), "{error}");
        assert!(
            perform(
                &cast(r#"{ "characters": {}, "shots": { "three": {} } }"#),
                &story(),
                |_, _, _| Ok(None)
            )
            .unwrap_err()
            .contains("no shot `three`")
        );
    }

    #[test]
    fn a_walk_starts_and_stops_softly_and_steps_follow_it() {
        assert_eq!((walked(0.0, 3.0), walked(1.0, 3.0)), (0.0, 1.0));
        assert!(walked(0.05, 3.0) < 0.05 && walked(0.5, 3.0) > 0.49);
        let walk = WalkSpec {
            start: 1.0,
            end: 4.0,
            from: [0.0, 0.0],
            to: [3.0, 0.0],
        };
        let feet = steps(&walk, 0.3);
        assert_eq!(feet.len(), 10);
        assert!(feet[0].0 > 0.2 && feet[9].0 < 3.0);
        assert_eq!(
            sounds("pau:0.217 hh:0.262"),
            Some(("pau 0.217, hh 0.262".to_owned(), 0.262))
        );
    }
}
