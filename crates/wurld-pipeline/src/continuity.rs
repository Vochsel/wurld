//! Continuity and pacing: what an editor checks before anything is shot.
//!
//! These read the story alone, so they cost nothing. The layout stage adds
//! the measured version of screen direction, from where subjects actually
//! land in the picture.

use crate::grammar::ShotNote;
use crate::production::Format;
use crate::qc::{Finding, Fix, Severity};
use serde_json::json;
use std::collections::BTreeMap;
use wurld_anim::Story;
use wurld_anim::framing::ShotSize;
use wurld_anim::story::{CameraMove, Shot, Subject, Transition};
use wurld_core::math::sin;

/// Where a framed shot stands at its start and end.
struct Stance<'a> {
    subject: &'a str,
    bearing: (f32, f32),
    size: (ShotSize, ShotSize),
    over: bool,
}

fn stance(shot: &Shot) -> Option<Stance<'_>> {
    match &shot.camera {
        CameraMove::Frame {
            subject: Subject::Group(name),
            size,
            to_size,
            bearing,
            to_bearing,
            over,
            ..
        } => Some(Stance {
            subject: name,
            bearing: (*bearing, to_bearing.unwrap_or(*bearing)),
            size: (*size, to_size.unwrap_or(*size)),
            over: over.is_some(),
        }),
        _ => None,
    }
}

fn size_step(size: ShotSize) -> i32 {
    match size {
        ShotSize::ExtremeWide => 0,
        ShotSize::Wide => 1,
        ShotSize::Full => 2,
        ShotSize::Medium => 3,
        ShotSize::CloseUp => 4,
        ShotSize::ExtremeCloseUp => 5,
    }
}

/// Degrees between two bearings, 0 to 180.
fn apart(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// Which side of a subject's action line a camera at `bearing` stands:
/// positive is the subject's right. Near zero is on the line itself.
fn side_of_line(bearing: f32, heading: f32) -> f32 {
    sin((bearing - heading).to_radians())
}

fn finding(check: &str, severity: Severity, shot: &Shot, message: String, fix: Fix) -> Finding {
    Finding {
        check: check.to_owned(),
        severity,
        shot: shot.id.clone(),
        message,
        fix: Some(fix),
        ..Default::default()
    }
}

/// Checks the 180° rule, jump cuts and pacing of a story.
pub fn check(story: &Story, notes: &BTreeMap<String, ShotNote>, format: &Format) -> Vec<Finding> {
    let mut findings = Vec::new();
    let shots: Vec<&Shot> = story.shots().collect();
    for pair in shots.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (Some(from), Some(to)) = (stance(a), stance(b)) else {
            continue;
        };
        if a.place != b.place || from.subject != to.subject || from.over || to.over {
            continue;
        }
        let heading = notes.get(&b.id).and_then(|n| n.heading);
        // The 180° rule: both cameras on one side of the line the subject moves or looks along.
        if let Some(heading) = heading {
            let (before, after) = (
                side_of_line(from.bearing.1, heading),
                side_of_line(to.bearing.0, heading),
            );
            // Within 10° of the line a shot is neutral and may lead to either side.
            if before.abs() > 0.17 && after.abs() > 0.17 && before.signum() != after.signum() {
                let mirrored = (2.0 * heading - to.bearing.0).rem_euclid(360.0);
                findings.push(finding(
                    "line_cross",
                    Severity::Warning,
                    b,
                    format!(
                        "the cut from `{}` crosses the line of action of `{}`: it will seem to turn round and go the other way",
                        a.id, to.subject
                    ),
                    Fix {
                        department: "camera".into(),
                        suggestion: format!(
                            "shoot `{}` from bearing {mirrored:.0} (the same side as `{}`), or put a shot from straight ahead or behind between them",
                            b.id, a.id
                        ),
                        patch: Some(json!({ "shots": { b.id.clone(): { "camera": { "bearing": mirrored } } } })),
                    },
                ));
            }
        }
        // A jump cut: nearly the same picture twice (the 30° rule).
        let hard_cut = matches!(b.transition, Transition::Cut);
        let turned = apart(from.bearing.1, to.bearing.0);
        let stepped = (size_step(from.size.1) - size_step(to.size.0)).abs();
        if hard_cut && turned < 30.0 && stepped < 2 {
            let wider = if size_step(to.size.0) >= 2 {
                ShotSize::Wide
            } else {
                ShotSize::Medium
            };
            findings.push(finding(
                "jump_cut",
                Severity::Warning,
                b,
                format!(
                    "the cut from `{}` is a jump cut: the camera turns only {turned:.0}° and the shot size changes by {stepped} step(s)",
                    a.id
                ),
                Fix {
                    department: "camera".into(),
                    suggestion: "move the camera at least 30° round the subject, or change the shot size by two steps".into(),
                    patch: Some(json!({ "shots": { b.id.clone(): { "camera": { "size": wider, "to_size": null } } } })),
                },
            ));
        }
    }
    pacing(story, &shots, format, &mut findings);
    findings
}

fn pacing(story: &Story, shots: &[&Shot], format: &Format, findings: &mut Vec<Finding>) {
    let edit = |shot: &Shot, patch: serde_json::Value, suggestion: String| Fix {
        department: "edit".into(),
        suggestion,
        patch: Some(json!({ "shots": { shot.id.clone(): patch } })),
    };
    for shot in shots {
        if shot.duration < 0.75 {
            findings.push(finding(
                "pacing",
                Severity::Warning,
                shot,
                format!("{:.2} s is too short to read", shot.duration),
                edit(
                    shot,
                    json!({ "duration": 1.0 }),
                    "hold the shot for at least a second".into(),
                ),
            ));
        } else if shot.duration > 12.0 {
            findings.push(finding(
                "pacing",
                Severity::Note,
                shot,
                format!(
                    "{:.0} s is a long hold; make sure something changes in it",
                    shot.duration
                ),
                edit(
                    shot,
                    json!({ "duration": 8.0 }),
                    "shorten it, or cut away and back".into(),
                ),
            ));
        }
        if let Transition::Fade { seconds } = shot.transition
            && seconds > shot.duration * 0.5
        {
            findings.push(finding(
                "pacing",
                Severity::Warning,
                shot,
                format!("the {seconds:.1} s fade takes more than half of the shot"),
                edit(
                    shot,
                    json!({ "transition": { "kind": "fade", "seconds": (shot.duration * 0.25 * 100.0).round() / 100.0 } }),
                    "shorten the fade".into(),
                ),
            ));
        }
        for caption in &shot.captions {
            // About 15 characters a second, plus time to find the text.
            let needed = 0.6 + caption.text.chars().count() as f64 / 15.0;
            if caption.duration < needed {
                findings.push(finding(
                    "caption_time",
                    Severity::Warning,
                    shot,
                    format!(
                        "\"{}\" shows for {:.1} s; it takes about {needed:.1} s to read",
                        caption.text, caption.duration
                    ),
                    Fix {
                        department: "edit".into(),
                        suggestion: "show the caption longer, lengthen the shot, or shorten the text".into(),
                        patch: None,
                    },
                ));
            }
        }
    }
    if shots.len() >= 4 && shots.iter().all(|s| (s.duration - shots[0].duration).abs() < 0.05) {
        findings.push(Finding {
            check: "pacing".into(),
            severity: Severity::Note,
            message: format!(
                "every shot is {:.1} s: the cutting is metronomic; vary the lengths",
                shots[0].duration
            ),
            ..Default::default()
        });
    }
    if let Some([low, high]) = format.duration {
        let length = story.duration();
        if length < low - 1e-6 || length > high + 1e-6 {
            findings.push(Finding {
                check: "duration".into(),
                severity: Severity::Error,
                message: format!("the story runs {length:.1} s; the format asks for {low:.0} to {high:.0} s"),
                value: Some(length),
                threshold: Some(if length < low { low } else { high }),
                fix: Some(Fix {
                    department: "edit".into(),
                    suggestion: "change shot durations in the story or in overrides/edit.json".into(),
                    patch: None,
                }),
                ..Default::default()
            });
        }
    }
}

/// A line of numbers about the cutting, for reports.
pub fn pacing_summary(story: &Story) -> serde_json::Value {
    let mut lengths: Vec<f64> = story.shots().map(|s| s.duration).collect();
    lengths.sort_by(f64::total_cmp);
    let count = lengths.len().max(1) as f64;
    json!({
        "shots": lengths.len(),
        "seconds": story.duration(),
        "average_shot": story.duration() / count,
        "shortest": lengths.first().copied().unwrap_or(0.0),
        "longest": lengths.last().copied().unwrap_or(0.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grammar::Treatment;

    fn checks(shots: &str, duration: Option<[f64; 2]>) -> Vec<Finding> {
        let text = format!(
            r#"{{ "wurld": 1, "id": "t", "subjects": {{ "walker": {{ "heading": 90, "speed": 1.3 }} }},
                 "beats": [ {{ "id": "b", "shots": [ {shots} ] }} ] }}"#
        );
        let resolved = Treatment::from_json(&text).unwrap().resolve(24.0, [64, 36]).unwrap();
        let format = Format {
            duration,
            ..Default::default()
        };
        check(&resolved.story, &resolved.notes, &format)
    }

    const A: &str = r#"{ "id": "a", "template": "follow", "place": "p", "subject": "walker", "from": "side" }"#;

    #[test]
    fn crossing_the_line_is_found_and_the_fix_mirrors_the_camera() {
        let crossed = format!(
            r#"{A}, {{ "id": "b", "template": "follow", "place": "p", "subject": "walker", "from": "side", "side": "left", "size": "medium" }}"#
        );
        let found = checks(&crossed, None);
        let cross = found.iter().find(|f| f.check == "line_cross").expect("a line cross");
        assert_eq!(cross.shot, "b");
        // Camera b stood north of an eastbound walker (bearing 0); mirrored, it is south (180).
        let patch = cross.fix.as_ref().unwrap().patch.as_ref().unwrap();
        assert_eq!(patch["shots"]["b"]["camera"]["bearing"], 180.0);
        // From behind is on the line: neutral, so no crossing either way.
        let neutral = format!(
            r#"{A}, {{ "id": "n", "template": "follow", "place": "p", "subject": "walker", "angle": 180, "size": "wide" }},
               {{ "id": "b", "template": "follow", "place": "p", "subject": "walker", "from": "side", "side": "left", "size": "medium" }}"#
        );
        assert!(checks(&neutral, None).iter().all(|f| f.check != "line_cross"));
    }

    #[test]
    fn jump_cuts_and_pacing_are_found() {
        let jump = format!(
            r#"{A}, {{ "id": "b", "template": "follow", "place": "p", "subject": "walker", "from": "side", "angle": 100, "duration": 0.5 }}"#
        );
        let found = checks(&jump, Some([20.0, 30.0]));
        let names: Vec<&str> = found.iter().map(|f| f.check.as_str()).collect();
        assert_eq!(names, ["jump_cut", "pacing", "duration"]);
        assert_eq!(found[2].severity, Severity::Error);
        // Two sizes apart is a proper cut.
        let fine = format!(
            r#"{A}, {{ "id": "b", "template": "follow", "place": "p", "subject": "walker", "from": "side", "size": "close_up" }}"#
        );
        assert!(checks(&fine, None).is_empty());
    }

    #[test]
    fn captions_need_time_to_be_read() {
        let hurried = r#"{ "id": "a", "place": "p", "duration": 3, "camera": { "move": "view", "view": "main" },
            "captions": [ { "at": 0, "duration": 0.8, "text": "A long line of words that nobody could read" } ] }"#;
        assert_eq!(checks(hurried, None)[0].check, "caption_time");
    }
}
