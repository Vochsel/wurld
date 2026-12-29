//! QC: the film looked at by a program. Pictures are measured (black, blown,
//! noisy, flickering), scenes are probed (camera under the ground or inside
//! something, subject out of frame or hidden, feet off the ground or
//! sliding), and lengths and loudness are checked against what was asked.
//! `qc.json` also carries what the story, layout and assets stages found, so
//! it is the one file to read.

use super::animation::Animation;
use super::edit::Edl;
use super::layout::subject_of;
use super::sound::SoundReport;
use super::starts;
use crate::grammar::ShotNote;
use crate::media;
use crate::qc::{Finding, Fix, PictureLimits, Severity, flicker, picture_stats, ranges};
use crate::run::{Ctx, Outcome, Stage};
use crate::scene::{Places, clearance_below, ground_around, place_time, probe};
use crate::sheet::{Tile, sheet, timecode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use wurld_anim::Story;
use wurld_anim::framing::project;
use wurld_anim::story::{CameraMove, Shot, Subject, Transition};
use wurld_core::{Aabb, Camera, Scene, StableHasher, Vec3};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
    pub notes: usize,
    /// Frames measured and scene moments probed.
    pub frames: usize,
    pub probes: usize,
}

/// `qc/qc.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QcReport {
    pub production: String,
    pub quality: String,
    pub summary: Summary,
    pub findings: Vec<Finding>,
}

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    super::deliver::key(ctx, hasher)?;
    for (stage, file) in [
        (Stage::Performance, "performance.json"),
        (Stage::Story, "continuity.json"),
        (Stage::Story, "notes.json"),
        (Stage::Layout, "layout.json"),
        (Stage::Assets, "assets.json"),
        (Stage::Animation, "animation.json"),
        (Stage::Sound, "sound.json"),
    ] {
        hasher.u64(ctx.file_hash(&ctx.dir(stage).join(file)));
    }
    hasher.u64(ctx.quality.qc_probes as u64);
    Ok(())
}

fn fix(department: &str, suggestion: impl Into<String>, patch: Option<Value>) -> Option<Fix> {
    Some(Fix {
        department: department.to_owned(),
        suggestion: suggestion.into(),
        patch,
    })
}

/// Findings other stages left in their own files.
fn upstream(ctx: &Ctx) -> Vec<Finding> {
    let mut out = Vec::new();
    for (stage, file) in [
        (Stage::Performance, "performance.json"),
        (Stage::Story, "continuity.json"),
        (Stage::Layout, "layout.json"),
        (Stage::Assets, "assets.json"),
    ] {
        let Ok(value) = crate::read_json::<Value>(&ctx.dir(stage).join(file)) else {
            continue;
        };
        let found: Vec<Finding> = serde_json::from_value(value["findings"].clone()).unwrap_or_default();
        out.extend(found.into_iter().map(|mut f| {
            f.stage = stage.name().to_owned();
            f
        }));
    }
    out
}

/// The picture checks: every finished frame is measured.
fn pictures(ctx: &Ctx, story: &Story, edl: &Edl, findings: &mut Vec<Finding>) -> Result<usize, String> {
    let frames = media::frame_files(&ctx.dir(Stage::Comp).join("frames"))?;
    let limits = PictureLimits::for_samples(ctx.quality.samples);
    let fps = story.fps;
    let fade_out = (ctx.production.titles.fade_out * fps).round() as usize;
    let quality = ctx.quality.name.name();
    let mut stats = Vec::with_capacity(frames.len());
    for path in &frames {
        stats.push(picture_stats(&media::read_png(path)?));
    }
    for (shot, start) in story.shots().zip(starts(story)) {
        let (from, to) = super::frame_span(start, shot.duration, fps);
        let to = (to as usize).min(stats.len());
        let from = (from as usize).min(to);
        // Frames inside a fade are meant to be dark or mixed; they are not judged.
        let fade_in = match shot.transition {
            Transition::Fade { seconds } => (seconds * fps).ceil() as usize,
            Transition::Cut => 0,
        };
        let steady_from = (from + fade_in).min(to);
        let steady_to = if to == stats.len() {
            to.saturating_sub(fade_out).max(steady_from)
        } else {
            to
        };
        let film = |frame: usize| frame as u64 + edl.lead;
        let listed = |test: &dyn Fn(usize) -> bool| -> Vec<u64> {
            (steady_from..steady_to).filter(|&i| test(i)).map(film).collect()
        };
        let mut report = |check: &str,
                          severity: Severity,
                          picked: Vec<u64>,
                          value: f32,
                          limit: f32,
                          message: &str,
                          fix: Option<Fix>| {
            for range in ranges(&picked) {
                findings.push(Finding {
                    check: check.to_owned(),
                    stage: "qc".into(),
                    severity,
                    shot: shot.id.clone(),
                    frames: Some(range),
                    value: Some((value as f64 * 1000.0).round() / 1000.0),
                    threshold: Some(limit as f64),
                    message: message.to_owned(),
                    fix: fix.clone(),
                    ..Default::default()
                });
            }
        };
        let worst = |picked: &[u64], of: &dyn Fn(usize) -> f32, most: bool| -> f32 {
            let values = picked.iter().map(|&f| of((f - edl.lead) as usize));
            if most {
                values.fold(0.0, f32::max)
            } else {
                values.fold(1.0, f32::min)
            }
        };
        let black = listed(&|i| stats[i].mean < limits.black_mean);
        if !black.is_empty() {
            let value = worst(&black, &|i| stats[i].mean, false);
            report(
                "black_frame",
                Severity::Error,
                black,
                value,
                limits.black_mean,
                "the picture is black",
                fix(
                    "lighting",
                    "the sun may be down (`hour`), or the camera inside something; if it is only dark, add exposure",
                    Some(json!({ "shots": { shot.id.clone(): { "exposure": 1.0 } } })),
                ),
            );
        }
        let blown = listed(&|i| stats[i].blown > limits.blown_share);
        if !blown.is_empty() {
            let value = worst(&blown, &|i| stats[i].blown, true);
            report(
                "blown_frame",
                Severity::Warning,
                blown,
                value,
                limits.blown_share,
                "much of the picture is burnt out to white",
                fix(
                    "lighting",
                    "take exposure down, or choose an hour with a lower sun",
                    Some(json!({ "shots": { shot.id.clone(): { "exposure": -0.7 } } })),
                ),
            );
        }
        let noisy = listed(&|i| stats[i].noise > limits.noise);
        if !noisy.is_empty() {
            let value = worst(&noisy, &|i| stats[i].noise, true);
            report(
                "noisy_frame",
                if ctx.quality.draft {
                    Severity::Note
                } else {
                    Severity::Warning
                },
                noisy,
                value,
                limits.noise,
                "the picture is noisy",
                fix(
                    "production",
                    format!("render with more samples: quality.{quality}.samples in production.json"),
                    Some(json!({ "quality": { quality: { "samples": ctx.quality.samples * 2 } } })),
                ),
            );
        }
        if steady_to > steady_from + 2 {
            let means: Vec<f32> = stats[steady_from..steady_to].iter().map(|s| s.mean).collect();
            let pops = flicker(&means, limits.flicker);
            if !pops.is_empty() {
                let picked: Vec<u64> = pops.iter().map(|(i, _)| film(steady_from + i)).collect();
                let value = pops.iter().map(|(_, pop)| pop.abs()).fold(0.0, f32::max);
                report(
                    "flicker",
                    Severity::Warning,
                    picked,
                    value,
                    limits.flicker,
                    "the brightness jumps for a frame",
                    fix(
                        "production",
                        format!("more samples steady the picture: quality.{quality}.samples in production.json"),
                        Some(json!({ "quality": { quality: { "samples": ctx.quality.samples * 2 } } })),
                    ),
                );
            }
        }
    }
    Ok(frames.len())
}

/// Points spread over the side of a subject that faces the camera.
fn subject_marks(bounds: &Aabb, camera: &Camera) -> Vec<Vec3> {
    let centre = bounds.centre();
    let size = bounds.size();
    let toward = ((camera.position - centre) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z);
    let across = toward.cross(Vec3::Y);
    let half = size.x.max(size.z) * 0.5;
    let mut marks = Vec::new();
    for u in [-0.3, 0.0, 0.3] {
        for v in [0.2, 0.5, 0.8] {
            marks.push(Vec3::new(centre.x, bounds.min.y + v * size.y, centre.z) + across * u * half);
        }
    }
    marks
}

struct Probe<'a> {
    shot: &'a Shot,
    note: Option<&'a ShotNote>,
    local: f64,
    aspect: f32,
}

impl Probe<'_> {
    fn finding(
        &self,
        check: &str,
        severity: Severity,
        value: f32,
        limit: f32,
        message: String,
        fix: Option<Fix>,
    ) -> Finding {
        Finding {
            check: check.to_owned(),
            stage: "qc".into(),
            severity,
            shot: self.shot.id.clone(),
            time: Some((self.local * 100.0).round() / 100.0),
            value: Some((value as f64 * 1000.0).round() / 1000.0),
            threshold: Some(limit as f64),
            message,
            fix,
            ..Default::default()
        }
    }

    /// A patch that lifts a framed camera by some degrees, and to at least that
    /// many above level, if the shot is framed.
    fn lift(&self, degrees: f32) -> Option<Value> {
        match &self.shot.camera {
            CameraMove::Frame { elevation, .. } => Some(json!({
                "shots": { self.shot.id.clone(): { "camera": { "elevation": (elevation + degrees).max(degrees) } } }
            })),
            _ => None,
        }
    }

    fn scene(&self, scene: &Scene, findings: &mut Vec<Finding>) -> Result<(), String> {
        let shot = self.shot;
        let time = place_time(shot, self.local);
        let camera = shot.camera_for(scene, self.local, self.aspect)?;
        // The camera and the ground.
        match clearance_below(scene, camera.position, time) {
            None => findings.push(self.finding(
                "camera_below_ground",
                Severity::Error,
                0.0,
                0.0,
                "nothing lies below the camera: it is under the ground, or beyond the edge of the place".into(),
                fix(
                    "camera",
                    "raise the camera, or move it back over the place",
                    self.lift(10.0),
                ),
            )),
            Some(height) if height < 0.2 => findings.push(self.finding(
                "camera_on_ground",
                Severity::Warning,
                height,
                0.2,
                format!("the camera is {:.2} m above the ground and may dip under it", height),
                fix("camera", "raise the camera a little", self.lift(6.0)),
            )),
            Some(_) => {}
        }
        // What the camera sees, as distances.
        let (w, h) = (96u32, ((96.0 / self.aspect).round() as u32).max(8));
        let view = probe(scene, &camera, w, h, time);
        let close = view.depth.iter().filter(|d| **d < 0.3).count() as f32 / view.depth.len().max(1) as f32;
        if close > 0.5 {
            findings.push(self.finding(
                "camera_inside_geometry",
                Severity::Error,
                close,
                0.5,
                format!(
                    "{:.0}% of the picture is nearer than 0.3 m: the camera is inside or against something",
                    close * 100.0
                ),
                fix(
                    "camera",
                    "move the camera clear: change its bearing, distance or height",
                    None,
                ),
            ));
        }
        let Some(subject) = subject_of(shot, self.note) else {
            return Ok(());
        };
        let Ok(bounds) = subject.bounds(scene) else {
            let Subject::Group(name) = &subject else { return Ok(()) };
            findings.push(self.finding(
                "subject_missing",
                Severity::Error,
                0.0,
                0.0,
                format!("the scene holds nothing in the group `{name}`"),
                fix(
                    "story",
                    "name a subject the place makes (see its `subject` nodes)",
                    None,
                ),
            ));
            return Ok(());
        };
        // Is the subject in the picture?
        let corners: Vec<Option<(f32, f32)>> = (0..8)
            .map(|i| {
                let pick = |bit: usize, low: f32, high: f32| if i >> bit & 1 == 0 { low } else { high };
                let corner = Vec3::new(
                    pick(0, bounds.min.x, bounds.max.x),
                    pick(1, bounds.min.y, bounds.max.y),
                    pick(2, bounds.min.z, bounds.max.z),
                );
                project(&camera, self.aspect, corner)
            })
            .collect();
        let inside = |p: &(f32, f32)| p.0.abs() <= 1.0 && p.1.abs() <= 1.0;
        let seen = corners.iter().flatten().filter(|p| inside(p)).count();
        let centre = project(&camera, self.aspect, bounds.centre());
        if seen == 0 && !centre.as_ref().is_some_and(inside) {
            findings.push(self.finding(
                "subject_out_of_frame",
                Severity::Error,
                0.0,
                0.0,
                "the subject is not in the picture".into(),
                fix(
                    "camera",
                    "frame the subject: a `frame` move follows it, a `view` or `route` does not",
                    None,
                ),
            ));
            return Ok(());
        }
        // Is something in front of it?
        let marks = subject_marks(&bounds, &camera);
        let slack = (bounds.size().x.max(bounds.size().z) * 0.5).max(0.35);
        let (mut placed, mut hidden) = (0, 0);
        for mark in marks {
            let Some((x, y)) = project(&camera, self.aspect, mark).filter(inside) else {
                continue;
            };
            let px = (((x + 1.0) * 0.5 * w as f32) as u32).min(w - 1);
            let py = (((1.0 - y) * 0.5 * h as f32) as u32).min(h - 1);
            placed += 1;
            if view.depth[(py * w + px) as usize] < camera.position.distance(mark) - slack {
                hidden += 1;
            }
        }
        if placed >= 4 && hidden as f32 > placed as f32 * 0.6 {
            findings.push(self.finding(
                "subject_occluded",
                Severity::Warning,
                hidden as f32 / placed as f32,
                0.6,
                format!("{hidden} of {placed} points on the subject are hidden behind something"),
                fix(
                    "camera",
                    "move round the subject or raise the camera until it is clear",
                    self.lift(8.0),
                ),
            ));
        }
        // Feet and ground, for figures.
        let height = bounds.size().y;
        if matches!(subject, Subject::Group(_))
            && (0.5..3.0).contains(&height)
            && let Some(ground) = ground_around(scene, bounds.min, bounds.max, time)
        {
            let gap = bounds.min.y - ground;
            if gap > 0.08 {
                findings.push(self.finding(
                        "feet_floating",
                        Severity::Warning,
                        gap,
                        0.08,
                        format!("the subject's lowest point is {:.2} m above the ground", gap),
                        fix(
                            "animation",
                            "give the character the ground (the `ground` input of `character_on_path`) and turn `foot_ik` on",
                            None,
                        ),
                    ));
            } else if gap < -0.12 {
                findings.push(self.finding(
                    "feet_sunk",
                    Severity::Warning,
                    gap,
                    -0.12,
                    format!("the subject stands {:.2} m into the ground", -gap),
                    fix(
                        "animation",
                        "give the character the ground (the `ground` input of `character_on_path`)",
                        None,
                    ),
                ));
            }
        }
        Ok(())
    }
}

/// Lengths: the story, the frames, the picture, the sound and the film must agree.
fn lengths(ctx: &Ctx, story: &Story, edl: &Edl, sound: &SoundReport, frames: usize, findings: &mut Vec<Finding>) {
    let mismatch = |findings: &mut Vec<Finding>, what: &str, got: f64, want: f64, slack: f64| {
        if (got - want).abs() > slack {
            findings.push(Finding {
                check: "duration_mismatch".into(),
                stage: "qc".into(),
                severity: Severity::Error,
                value: Some(got),
                threshold: Some(want),
                message: format!("{what} is {got:.2} s long, but should be {want:.2} s"),
                fix: fix(
                    "edit",
                    "run `wurld make` again; if it stays, a stage is reading stale files: add --force",
                    None,
                ),
                ..Default::default()
            });
        }
    };
    let frame = 1.0 / edl.fps;
    mismatch(
        findings,
        "the graded frames",
        frames as f64 * frame,
        story.frames() as f64 * frame,
        frame * 0.5,
    );
    mismatch(findings, "the sound", sound.seconds, edl.seconds, frame);
    if ctx.production.deliverables.film {
        match media::streams(&ctx.dir(Stage::Deliver).join("film.mp4")) {
            Ok(streams) => {
                for kind in ["video", "audio"] {
                    match streams.iter().find(|s| s.0 == kind) {
                        // AAC pads its ends by a few hundredths of a second.
                        Some((_, seconds)) => mismatch(
                            findings,
                            &format!("the film's {kind}"),
                            *seconds,
                            edl.seconds,
                            frame + 0.06,
                        ),
                        None => findings.push(Finding {
                            check: "missing_stream".into(),
                            stage: "qc".into(),
                            severity: Severity::Error,
                            message: format!("film.mp4 has no {kind}"),
                            ..Default::default()
                        }),
                    }
                }
            }
            Err(message) => findings.push(Finding {
                check: "unreadable_film".into(),
                stage: "qc".into(),
                severity: Severity::Error,
                message,
                ..Default::default()
            }),
        }
    }
    if let Some([low, high]) = ctx.production.format.duration
        && (edl.seconds < low || edl.seconds > high)
        && story.duration() >= low
        && story.duration() <= high
    {
        findings.push(Finding {
            check: "duration".into(),
            stage: "qc".into(),
            severity: Severity::Error,
            value: Some(edl.seconds),
            threshold: Some(if edl.seconds < low { low } else { high }),
            message: format!(
                "with its title cards the film runs {:.1} s; the format asks for {low:.0} to {high:.0} s",
                edl.seconds
            ),
            fix: fix("production", "shorten `titles.seconds`, or the shots", None),
            ..Default::default()
        });
    }
    // Loudness.
    let off = sound.lufs - sound.target_lufs as f64;
    if sound.lufs <= -60.0 {
        findings.push(Finding {
            check: "silent".into(),
            stage: "qc".into(),
            severity: Severity::Error,
            value: Some(sound.lufs),
            message: "the mix is silent".into(),
            fix: fix(
                "sound",
                "check `sound.levels` in production.json and overrides/sound.json",
                None,
            ),
            ..Default::default()
        });
    } else if off.abs() > 1.5 {
        findings.push(Finding {
            check: "loudness".into(),
            stage: "qc".into(),
            severity: Severity::Warning,
            value: Some(sound.lufs),
            threshold: Some(sound.target_lufs as f64),
            message: format!(
                "the mix is {:.1} LUFS, {:.1} LU {} the target",
                sound.lufs,
                off.abs(),
                if off > 0.0 { "over" } else { "under" }
            ),
            fix: fix(
                "sound",
                "a mix of sparse loud sounds cannot reach a high target without clipping: lower `sound.loudness`, or raise the beds",
                None,
            ),
            ..Default::default()
        });
    }
    if sound.peak_db > -0.9 {
        findings.push(Finding {
            check: "peak".into(),
            stage: "qc".into(),
            severity: Severity::Warning,
            value: Some(sound.peak_db),
            threshold: Some(-1.0),
            message: format!("the mix peaks at {:.1} dB full scale", sound.peak_db),
            fix: fix("production", "lower `sound.loudness`", None),
            ..Default::default()
        });
    }
}

/// A sheet of the frames findings point at, to look at.
fn review_sheet(ctx: &Ctx, story: &Story, edl: &Edl, findings: &[Finding]) -> Result<(), String> {
    let frames = media::frame_files(&ctx.dir(Stage::Comp).join("frames"))?;
    let begins: BTreeMap<&str, f64> = story.shots().map(|s| s.id.as_str()).zip(starts(story)).collect();
    let mut tiles = Vec::new();
    for finding in findings {
        if tiles.len() >= 24 {
            break;
        }
        // The frame a finding is about: its first frame, or its moment in its shot.
        let frame = match (finding.frames, finding.time, begins.get(finding.shot.as_str())) {
            (Some([first, _]), _, _) => first,
            (None, time, Some(start)) => edl.lead + ((start + time.unwrap_or(0.0)) * edl.fps).round() as u64,
            _ => continue,
        };
        let index = (frame.saturating_sub(edl.lead) as usize).min(frames.len().saturating_sub(1));
        let mut tile = Tile::new(
            media::read_png(&frames[index])?,
            format!("{}  {}", finding.check, finding.shot),
            format!(
                "frame {frame} {}: {}",
                timecode(frame as f64 / edl.fps),
                finding.message
            ),
        );
        tile.mark = Some(match finding.severity {
            Severity::Error => Vec3::new(0.9, 0.1, 0.1),
            Severity::Warning => Vec3::new(0.9, 0.6, 0.1),
            Severity::Note => Vec3::new(0.3, 0.5, 0.9),
        });
        tiles.push(tile);
    }
    let clean = tiles.is_empty();
    if clean {
        // Nothing to point at: show the middle of every shot.
        for segment in edl.segments.iter().filter(|s| s.kind == "shot") {
            let frame = (segment.from + segment.to) / 2;
            let index = ((frame - edl.lead) as usize).min(frames.len().saturating_sub(1));
            tiles.push(Tile::new(
                media::read_png(&frames[index])?,
                segment.name.clone(),
                format!("frame {frame}: nothing found"),
            ));
        }
    }
    let heading = format!(
        "{}  |  review at {}  |  {}",
        ctx.production.id,
        ctx.quality.name.name(),
        if clean {
            "nothing found".to_owned()
        } else {
            format!("{} finding(s) with a frame", tiles.len())
        }
    );
    media::write_png(&ctx.dir(Stage::Qc).join("review.png"), &sheet(&heading, &tiles, 4, 320))
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let story = super::render::story(ctx)?;
    let notes = ctx.notes()?;
    let edl: Edl = crate::read_json(&ctx.dir(Stage::Edit).join("edl.json"))?;
    let sound: SoundReport = crate::read_json(&ctx.dir(Stage::Sound).join("sound.json"))?;
    let animation: Animation = crate::read_json(&ctx.dir(Stage::Animation).join("animation.json"))?;
    let mut findings = upstream(ctx);
    let frames = pictures(ctx, &story, &edl, &mut findings)?;
    // Scene checks, at a few moments of every shot.
    let (w, h) = ctx.size();
    let mut places = Places::new(&ctx.library);
    let mut probes = 0;
    let count = ctx.quality.qc_probes.max(1);
    for shot in story.shots() {
        for k in 0..count {
            let local = shot.duration * (k as f64 + 0.5) / count as f64;
            let scene = places.scene(shot, local, story.fps)?;
            Probe {
                shot,
                note: notes.get(&shot.id),
                local,
                aspect: w as f32 / h as f32,
            }
            .scene(&scene, &mut findings)?;
            probes += 1;
        }
        if let Some(track) = animation.shots.get(&shot.id)
            && let Some((at, speed)) = track.slide.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1))
            && speed > 0.25
        {
            findings.push(Finding {
                check: "feet_sliding".into(),
                stage: "qc".into(),
                severity: Severity::Warning,
                shot: shot.id.clone(),
                time: Some((at * 100.0).round() / 100.0),
                value: Some((speed as f64 * 1000.0).round() / 1000.0),
                threshold: Some(0.25),
                message: format!("feet on the ground slide at {speed:.2} m/s"),
                fix: fix(
                    "animation",
                    "let the path set the pace (`speed` 0 on `character_on_path` uses the clip's own), or add `clip_foot_plant`",
                    None,
                ),
                ..Default::default()
            });
        }
    }
    lengths(ctx, &story, &edl, &sound, frames, &mut findings);
    // The same thing found at several moments of a shot is said once, at the first.
    let mut seen = std::collections::BTreeSet::new();
    findings.retain(|f| f.frames.is_some() || seen.insert((f.check.clone(), f.shot.clone())));
    // A finding at a moment of a shot is at a frame of the film.
    for finding in &mut findings {
        if finding.frames.is_none()
            && let Some(time) = finding.time
            && let Some(segment) = edl.segments.iter().find(|s| s.kind == "shot" && s.name == finding.shot)
        {
            let frame = (segment.from + (time * edl.fps).floor() as u64).min(segment.to.saturating_sub(1));
            finding.frames = Some([frame, frame]);
        }
    }
    findings.sort_by_key(|f| std::cmp::Reverse(f.severity));
    let count_of = |severity: Severity| findings.iter().filter(|f| f.severity == severity).count();
    let report = QcReport {
        production: ctx.production.id.clone(),
        quality: ctx.quality.name.name().to_owned(),
        summary: Summary {
            errors: count_of(Severity::Error),
            warnings: count_of(Severity::Warning),
            notes: count_of(Severity::Note),
            frames,
            probes,
        },
        findings,
    };
    crate::write_json(&ctx.dir(Stage::Qc).join("qc.json"), &report)?;
    review_sheet(ctx, &story, &edl, &report.findings)?;
    Ok(Outcome {
        outputs: vec!["qc/qc.json".to_owned(), "qc/review.png".to_owned()],
        note: format!(
            "{} error(s), {} warning(s), {} note(s) from {frames} frames and {probes} scene probes",
            report.summary.errors, report.summary.warnings, report.summary.notes
        ),
        units: story.shots().count() as f64,
    })
}
