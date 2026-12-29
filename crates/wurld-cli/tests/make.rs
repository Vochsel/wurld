//! The tiny production, end to end, through every stage of the pipeline with
//! the real renderer. It needs `ffmpeg` and `ffprobe`; without them it passes
//! without running.

use std::path::{Path, PathBuf};
use std::process::Command;
use wurld_cli::make::CliBackend;
use wurld_pipeline::review::{apply_fixes, review};
use wurld_pipeline::run::{MakeOptions, Ran, Stage};
use wurld_pipeline::{QualityName, make, status};

fn library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library")
}

fn has(tool: &str) -> bool {
    Command::new(tool)
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn options(out: &Path) -> MakeOptions {
    MakeOptions {
        out: Some(out.to_path_buf()),
        library: Some(library()),
        ..Default::default()
    }
}

/// A copy of the tiny production that a test may change.
fn copy_production(to: &Path) {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().flatten() {
            let target = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    copy(&library().join("productions/tiny"), to);
}

fn ran(report: &wurld_pipeline::MakeReport, stage: Stage) -> &Ran {
    &report
        .stages
        .iter()
        .find(|s| s.stage == stage)
        .expect("every stage is reported")
        .ran
}

#[test]
fn the_tiny_production_is_made_reviewed_and_cached() {
    if !has("ffmpeg") || !has("ffprobe") {
        eprintln!("skipped: ffmpeg and ffprobe are needed");
        return;
    }
    let root = std::env::temp_dir().join(format!("wurld-make-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (production, out) = (root.join("tiny"), root.join("out"));
    copy_production(&production);
    let quiet = |_: &str| {};

    // A dry run makes nothing.
    let plan = make(
        &production,
        &MakeOptions {
            dry_run: true,
            ..options(&out)
        },
        &CliBackend,
        &quiet,
    )
    .unwrap();
    assert!(plan.stages.iter().all(|s| matches!(s.ran, Ran::Planned(_))));
    assert!(!out.join("draft/deliver").exists());

    // The whole film.
    let first = make(&production, &options(&out), &CliBackend, &quiet).unwrap();
    assert_eq!(first.failed(), None, "{}", first.table());
    let run = out.join("draft");
    for file in [
        "story/story.json",
        "story/shots.md",
        "layout/storyboard.png",
        "layout/animatic.mp4",
        "assets/assets.json",
        "animation/animation.json",
        "fx/fx.json",
        "lighting/look.json",
        "edit/edl.json",
        "sound/mix.wav",
        "deliver/film.mp4",
        "deliver/poster.png",
        "deliver/contact.png",
        "deliver/tiny-walk.glb",
        "deliver/report.json",
        "qc/qc.json",
        "qc/review.png",
        "manifest.json",
    ] {
        assert!(run.join(file).is_file(), "{file} was not made");
    }

    // The film has picture and sound of the same length, as the story says: 3.5 s and a 0.5 s card.
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,duration",
            "-of",
            "csv=p=0",
        ])
        .arg(run.join("deliver/film.mp4"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&probe.stdout).to_string();
    let lengths: Vec<f64> = text
        .lines()
        .filter_map(|line| line.rsplit(',').find_map(|field| field.trim().parse().ok()))
        .collect();
    assert!(text.contains("video") && text.contains("audio"), "{text}");
    assert_eq!(lengths.len(), 2, "{text}");
    assert!(lengths.iter().all(|l| (l - 4.0).abs() < 0.1), "{text}");

    // The review is clean, and says where to look.
    let seen = review(&production, QualityName::Draft, Some(&library()), Some(&out)).unwrap();
    assert!(seen.complete);
    assert_eq!(seen.summary.errors, 0, "{}", seen.text());
    assert!(seen.look_at.iter().any(|p| p.ends_with("qc/review.png")));

    // Nothing changed, so nothing runs.
    let second = make(&production, &options(&out), &CliBackend, &quiet).unwrap();
    assert!(second.stages.iter().all(|s| s.ran == Ran::Cached), "{}", second.table());

    // A caption is laid on in comp: no take is rendered again, the film is cut again.
    let story = production.join("story.json");
    let text = std::fs::read_to_string(&story).unwrap();
    std::fs::write(&story, text.replace("Walking east", "Heading east")).unwrap();
    let third = make(&production, &options(&out), &CliBackend, &quiet).unwrap();
    assert_eq!(third.failed(), None, "{}", third.table());
    assert_eq!(*ran(&third, Stage::Render), Ran::Cached, "{}", third.table());
    assert_eq!(*ran(&third, Stage::Animation), Ran::Cached);
    assert_eq!(*ran(&third, Stage::Comp), Ran::Done);
    assert_eq!(*ran(&third, Stage::Deliver), Ran::Done);

    // A camera under the ground is found by QC, with a fix that an agent can apply.
    std::fs::create_dir_all(production.join("overrides")).unwrap();
    std::fs::write(
        production.join("overrides/camera.json"),
        r#"{ "shots": { "beside": { "camera": { "elevation": -25 } } } }"#,
    )
    .unwrap();
    let fourth = make(&production, &options(&out), &CliBackend, &quiet).unwrap();
    assert_eq!(fourth.failed(), None, "{}", fourth.table());
    let seen = review(&production, QualityName::Draft, Some(&library()), Some(&out)).unwrap();
    let below: Vec<_> = seen
        .findings
        .iter()
        .filter(|f| f.shot == "beside" && f.check.starts_with("camera_"))
        .collect();
    assert!(!below.is_empty(), "{}", seen.text());
    assert!(below[0].frames.is_some());
    let applied = apply_fixes(&production, &seen.findings).unwrap();
    assert!(!applied.is_empty(), "{}", seen.text());
    let fifth = make(&production, &options(&out), &CliBackend, &quiet).unwrap();
    assert_eq!(fifth.failed(), None, "{}", fifth.table());
    let seen = review(&production, QualityName::Draft, Some(&library()), Some(&out)).unwrap();
    assert!(
        !seen.findings.iter().any(|f| f.check.starts_with("camera_")),
        "{}",
        seen.text()
    );

    // Status agrees that the run is whole.
    let now = status(&production, QualityName::Draft, Some(&library()), Some(&out)).unwrap();
    assert!(
        now.stages.iter().all(|s| s.state == "done"),
        "{:?}",
        now.stages.iter().map(|s| &s.state).collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&root);
}
