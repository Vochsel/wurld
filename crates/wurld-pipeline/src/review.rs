//! Review: the findings of a run, for a person or an agent to act on, and
//! the mechanical fixes applied on request.

use crate::grammar::merge_patch;
use crate::production::QualityName;
use crate::qc::{Finding, Severity};
use crate::run::{Stage, Status, status};
use crate::stages::qc::{QcReport, Summary};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Review {
    pub production: String,
    pub quality: QualityName,
    /// The run folder.
    pub out: PathBuf,
    /// True when QC has run on the film as it now stands. Otherwise the
    /// findings are only those of the stages that have run.
    pub complete: bool,
    pub summary: Summary,
    pub findings: Vec<Finding>,
    /// Pictures worth looking at: the review sheet, the storyboard, the contact sheet.
    pub look_at: Vec<PathBuf>,
}

/// Reads the findings of a production's run. Makes nothing.
pub fn review(path: &Path, quality: QualityName, library: Option<&Path>, out: Option<&Path>) -> Result<Review, String> {
    let status: Status = status(path, quality, library, out)?;
    let run = status.out.clone();
    let done = |stage: Stage| status.stages.iter().any(|s| s.stage == stage && s.state == "done");
    let complete = done(Stage::Qc);
    let mut findings: Vec<Finding> = Vec::new();
    let mut summary = Summary::default();
    if let Ok(report) = crate::read_json::<QcReport>(&run.join("qc/qc.json"))
        && complete
    {
        findings = report.findings;
        summary = report.summary;
    } else {
        for (stage, file) in [
            (Stage::Performance, "performance.json"),
            (Stage::Story, "continuity.json"),
            (Stage::Layout, "layout.json"),
            (Stage::Assets, "assets.json"),
        ] {
            let Ok(value) = crate::read_json::<Value>(&run.join(stage.name()).join(file)) else {
                continue;
            };
            let found: Vec<Finding> = serde_json::from_value(value["findings"].clone()).unwrap_or_default();
            findings.extend(found.into_iter().map(|mut f| {
                f.stage = stage.name().to_owned();
                f
            }));
        }
        // A stage that failed is itself a finding.
        for stage in status.stages.iter().filter(|s| s.state == "failed") {
            findings.push(Finding {
                check: "stage_failed".into(),
                stage: stage.stage.name().into(),
                severity: Severity::Error,
                message: stage.note.clone(),
                ..Default::default()
            });
        }
        findings.sort_by_key(|f| std::cmp::Reverse(f.severity));
    }
    let count = |severity: Severity| findings.iter().filter(|f| f.severity == severity).count();
    (summary.errors, summary.warnings, summary.notes) =
        (count(Severity::Error), count(Severity::Warning), count(Severity::Note));
    let look_at = [
        "qc/review.png",
        "layout/storyboard.png",
        "deliver/contact.png",
        "deliver/poster.png",
    ]
    .into_iter()
    .map(|file| run.join(file))
    .filter(|path| path.is_file())
    .collect();
    Ok(Review {
        production: status.production,
        quality,
        out: run,
        complete,
        summary,
        findings,
        look_at,
    })
}

impl Review {
    /// The review as text: worst first, each with where and what to do.
    pub fn text(&self) -> String {
        let mut out = format!(
            "{} at {}: {} error(s), {} warning(s), {} note(s){}\n",
            self.production,
            self.quality.name(),
            self.summary.errors,
            self.summary.warnings,
            self.summary.notes,
            if self.complete {
                format!(
                    ", from {} frames and {} scene probes",
                    self.summary.frames, self.summary.probes
                )
            } else {
                " so far; QC has not run on the film as it stands (run `wurld make`)".to_owned()
            }
        );
        for finding in &self.findings {
            let mut place = String::new();
            if !finding.shot.is_empty() {
                place += &format!(" shot {}", finding.shot);
            }
            if let Some([first, last]) = finding.frames {
                place += &if first == last {
                    format!(" frame {first}")
                } else {
                    format!(" frames {first}-{last}")
                };
            }
            if let Some(time) = finding.time {
                place += &format!(" at {time:.2} s");
            }
            out += &format!(
                "\n{:<7} {}{place}\n        {}\n",
                finding.severity.name(),
                finding.check,
                finding.message
            );
            if let (Some(value), Some(limit)) = (finding.value, finding.threshold) {
                out += &format!("        measured {value}, limit {limit}\n");
            }
            if let Some(fix) = &finding.fix {
                out += &format!("        fix ({}): {}\n", fix.file(), fix.suggestion);
                if let Some(patch) = &fix.patch {
                    out += &format!("        patch: {patch}\n");
                }
            }
        }
        if !self.look_at.is_empty() {
            out += "\nlook at:\n";
            for path in &self.look_at {
                out += &format!("  {}\n", path.display());
            }
        }
        out
    }
}

/// Applies the patches of findings to the production's files: each is merged
/// into `overrides/<department>.json` or `production.json`. Exposure patches
/// add to what is there, so applying twice moves twice. Returns what was done.
pub fn apply_fixes(folder: &Path, findings: &[Finding]) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    let mut applied: Vec<(String, Value)> = Vec::new();
    for finding in findings {
        let Some(fix) = &finding.fix else { continue };
        let Some(patch) = &fix.patch else { continue };
        if fix.department == "story" {
            continue;
        }
        // Several findings often carry the same patch; once is enough.
        if applied.iter().any(|(file, p)| *file == fix.file() && p == patch) {
            continue;
        }
        let path = folder.join(fix.file());
        let mut target: Value = if path.is_file() {
            crate::read_json(&path)?
        } else {
            json!({})
        };
        let mut patch = patch.clone();
        // Exposure is relative: add to an exposure already asked for.
        if let Some(shots) = patch.get_mut("shots").and_then(Value::as_object_mut) {
            for (id, shot) in shots.iter_mut() {
                if let Some(stops) = shot.get("exposure").and_then(Value::as_f64) {
                    let before = target["shots"][id]["exposure"].as_f64().unwrap_or(0.0);
                    shot["exposure"] = json!(((before + stops) * 100.0).round() / 100.0);
                }
            }
        }
        merge_patch(&mut target, &patch);
        crate::write_json(&path, &target)?;
        applied.push((fix.file(), fix.patch.clone().expect("checked above")));
        done.push(format!(
            "{} ({}): {patch} into {}",
            finding.check,
            finding.shot,
            fix.file()
        ));
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qc::Fix;

    #[test]
    fn fixes_are_merged_into_department_files_once() {
        let folder = std::env::temp_dir().join(format!("wurld-pipeline-fix-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("overrides")).unwrap();
        std::fs::write(
            folder.join("overrides/lighting.json"),
            r#"{ "shots": { "a": { "exposure": 0.3, "hour": 9 } } }"#,
        )
        .unwrap();
        let finding = |check: &str, department: &str, patch: Value| Finding {
            check: check.into(),
            shot: "a".into(),
            fix: Some(Fix {
                department: department.into(),
                suggestion: String::new(),
                patch: Some(patch),
            }),
            ..Default::default()
        };
        let dark = json!({ "shots": { "a": { "exposure": 1.0 } } });
        let findings = [
            finding("black_frame", "lighting", dark.clone()),
            finding("black_frame", "lighting", dark),
            finding(
                "line_cross",
                "camera",
                json!({ "shots": { "a": { "camera": { "bearing": 180.0 } } } }),
            ),
            finding("pacing", "story", json!({})),
        ];
        let done = apply_fixes(&folder, &findings).unwrap();
        assert_eq!(done.len(), 2);
        let lighting: Value = crate::read_json(&folder.join("overrides/lighting.json")).unwrap();
        assert_eq!(lighting["shots"]["a"], json!({ "exposure": 1.3, "hour": 9 }));
        let camera: Value = crate::read_json(&folder.join("overrides/camera.json")).unwrap();
        assert_eq!(camera["shots"]["a"]["camera"]["bearing"], 180.0);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
