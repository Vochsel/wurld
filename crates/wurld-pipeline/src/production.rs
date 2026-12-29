//! The production file and the quality presets.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use wurld_render::comp::Grade;

/// `production.json`: what to make, how it should look and what to hand over.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Production {
    /// File format version, shared with graph files.
    pub wurld: u32,
    /// The folder name.
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// What the film is for, in a sentence or two. Kept with the report.
    #[serde(default)]
    pub brief: String,
    /// The story file, relative to the production. Shots may use the shot
    /// grammar of [`crate::grammar`].
    #[serde(default = "default_story")]
    pub story: String,
    /// The cast file, relative to the production: who acts and speaks, shot
    /// by shot. See [`crate::stages::performance`]. It need not exist.
    #[serde(default = "default_cast")]
    pub cast: String,
    #[serde(default)]
    pub look: Look,
    #[serde(default)]
    pub format: Format,
    #[serde(default)]
    pub deliverables: Deliverables,
    #[serde(default)]
    pub titles: Titles,
    #[serde(default)]
    pub sound: SoundSpec,
    /// Changes to the quality presets, by name (`draft`, `preview`, `final`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub quality: BTreeMap<String, QualityPatch>,
}

fn default_cast() -> String {
    "cast.json".to_owned()
}

fn default_story() -> String {
    "story.json".to_owned()
}

/// The grade of the film. The same shape as `wurld film --look`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Look {
    pub grade: Grade,
    /// Grades for single shots, by shot id. A shot's grade replaces `grade`.
    pub shots: BTreeMap<String, Grade>,
    /// Let the lighting stage even out exposure between shots, from the
    /// brightness of the layout frames.
    pub auto_exposure: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            grade: Grade::film(),
            shots: BTreeMap::new(),
            auto_exposure: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Format {
    /// Width and height of the finished film at `final` quality.
    pub resolution: [u32; 2],
    pub fps: f64,
    /// Shortest and longest acceptable length in seconds. QC reports a film outside it.
    pub duration: Option<[f64; 2]>,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            resolution: [1920, 1080],
            fps: 24.0,
            duration: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Deliverables {
    /// The film as `film.mp4`, with sound.
    pub film: bool,
    /// A still with the title, from this shot (the longest shot when empty).
    pub poster: Option<String>,
    pub contact_sheet: bool,
    /// Places to export as GLB, by id.
    pub glb: Vec<String>,
    pub report: bool,
}

impl Default for Deliverables {
    fn default() -> Self {
        Self {
            film: true,
            poster: Some(String::new()),
            contact_sheet: true,
            glb: Vec::new(),
            report: true,
        }
    }
}

/// Title cards the edit adds around the shots.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Titles {
    /// Text of the opening card. Empty for none.
    pub opening: String,
    /// Text of the closing card. Empty for none.
    pub closing: String,
    /// Seconds each card holds.
    pub seconds: f64,
    /// Seconds the last picture takes to fade to black.
    pub fade_out: f64,
}

impl Default for Titles {
    fn default() -> Self {
        Self {
            opening: String::new(),
            closing: String::new(),
            seconds: 2.0,
            fade_out: 0.75,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SoundSpec {
    /// Integrated loudness of the mix in LUFS. -23 is broadcast, -16 is online.
    pub loudness: f32,
    /// Changes every random choice in the sound.
    pub seed: u32,
    /// Gains of the ambience layers `wind`, `water`, `rain`, and of
    /// `footsteps` and `impacts`. 1 is the default level; 0 silences a layer.
    pub levels: BTreeMap<String, f32>,
    /// A tune made from the seed, under the whole film. `None` for no music.
    pub music: Option<crate::sound::Music>,
}

impl Default for SoundSpec {
    fn default() -> Self {
        Self {
            loudness: -18.0,
            seed: 1,
            levels: BTreeMap::new(),
            music: None,
        }
    }
}

/// How much to spend on a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityName {
    Draft,
    Preview,
    Final,
}

impl QualityName {
    pub fn name(self) -> &'static str {
        match self {
            QualityName::Draft => "draft",
            QualityName::Preview => "preview",
            QualityName::Final => "final",
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        match text {
            "draft" => Ok(QualityName::Draft),
            "preview" => Ok(QualityName::Preview),
            "final" => Ok(QualityName::Final),
            other => Err(format!("`{other}` is not a quality; use draft, preview or final")),
        }
    }
}

/// The settings of one quality level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quality {
    pub name: QualityName,
    /// Picture size as a fraction of the format's resolution.
    pub scale: f64,
    /// Frames per second. 0 uses the format's.
    pub fps: f64,
    /// Paths per pixel.
    pub samples: u32,
    /// The frame rate the film file plays at. 0 is `fps`. Above `fps`, each
    /// picture is held: `fps` 12 with `play_fps` 24 is animation on twos,
    /// which halves the rendering.
    #[serde(default)]
    pub play_fps: f64,
    /// The renderer's draft mode: short paths, no motion blur.
    pub draft: bool,
    /// Size of the layout pictures as a fraction of the format's resolution,
    /// their frames per second and their samples.
    pub layout_scale: f64,
    pub layout_fps: f64,
    pub layout_samples: u32,
    /// Thumbnail edge in pixels and samples for assets with no thumbnail in the library.
    pub thumb_size: u32,
    pub thumb_samples: u32,
    /// Scene checks per shot in QC.
    pub qc_probes: u32,
}

/// The fields of [`Quality`] a production may change.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct QualityPatch {
    pub scale: Option<f64>,
    pub fps: Option<f64>,
    pub samples: Option<u32>,
    pub play_fps: Option<f64>,
    pub draft: Option<bool>,
    pub layout_scale: Option<f64>,
    pub layout_fps: Option<f64>,
    pub layout_samples: Option<u32>,
    pub thumb_size: Option<u32>,
    pub thumb_samples: Option<u32>,
    pub qc_probes: Option<u32>,
}

impl Quality {
    pub fn preset(name: QualityName) -> Self {
        match name {
            QualityName::Draft => Self {
                name,
                scale: 1.0 / 6.0,
                fps: 12.0,
                samples: 4,
                play_fps: 0.0,
                draft: true,
                layout_scale: 1.0 / 12.0,
                layout_fps: 2.0,
                layout_samples: 2,
                thumb_size: 96,
                thumb_samples: 8,
                qc_probes: 2,
            },
            QualityName::Preview => Self {
                name,
                scale: 0.5,
                fps: 0.0,
                samples: 16,
                play_fps: 0.0,
                draft: false,
                layout_scale: 1.0 / 8.0,
                layout_fps: 4.0,
                layout_samples: 4,
                thumb_size: 160,
                thumb_samples: 24,
                qc_probes: 3,
            },
            QualityName::Final => Self {
                name,
                scale: 1.0,
                fps: 0.0,
                samples: 64,
                play_fps: 0.0,
                draft: false,
                layout_scale: 1.0 / 6.0,
                layout_fps: 6.0,
                layout_samples: 8,
                thumb_size: 256,
                thumb_samples: 48,
                qc_probes: 3,
            },
        }
    }

    fn patched(mut self, patch: &QualityPatch) -> Self {
        macro_rules! take {
            ($($field:ident),*) => { $( if let Some(value) = patch.$field { self.$field = value; } )* };
        }
        take!(
            scale,
            fps,
            samples,
            play_fps,
            draft,
            layout_scale,
            layout_fps,
            layout_samples,
            thumb_size,
            thumb_samples,
            qc_probes
        );
        self
    }

    /// The picture size for a format: even, and never below 16 pixels.
    pub fn size(&self, format: &Format) -> (u32, u32) {
        scaled(format.resolution, self.scale)
    }

    pub fn layout_size(&self, format: &Format) -> (u32, u32) {
        scaled(format.resolution, self.layout_scale)
    }

    pub fn frame_rate(&self, format: &Format) -> f64 {
        if self.fps > 0.0 { self.fps } else { format.fps }
    }

    /// The rate the film file plays at: `play_fps`, or the rate it was rendered at.
    pub fn play_rate(&self, format: &Format) -> f64 {
        if self.play_fps > 0.0 {
            self.play_fps
        } else {
            self.frame_rate(format)
        }
    }
}

fn scaled(resolution: [u32; 2], scale: f64) -> (u32, u32) {
    let even = |v: u32| (((v as f64 * scale).round() as u32).max(16) / 2) * 2;
    (even(resolution[0]), even(resolution[1]))
}

impl Production {
    /// Reads `production.json` from a production folder, or the file itself.
    pub fn load(path: &Path) -> Result<(Self, PathBuf), String> {
        let file = if path.is_dir() {
            path.join("production.json")
        } else {
            path.to_path_buf()
        };
        let production: Production = crate::read_json(&file)?;
        let folder = file
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_path_buf();
        production.check().map_err(|e| format!("{}: {e}", file.display()))?;
        Ok((production, folder))
    }

    fn check(&self) -> Result<(), String> {
        if self.wurld != wurld_graph::FORMAT_VERSION {
            return Err(format!(
                "this is format version {}, but this build reads version {}",
                self.wurld,
                wurld_graph::FORMAT_VERSION
            ));
        }
        if self.id.is_empty() || self.id.contains(['/', '\\', ' ']) {
            return Err("`id` must be the folder name, without spaces or slashes".into());
        }
        if self.format.fps.is_nan() || self.format.fps <= 0.0 {
            return Err("format.fps must be positive".into());
        }
        if let Some([low, high]) = self.format.duration
            && (low > high || low < 0.0)
        {
            return Err("format.duration must be [shortest, longest] in seconds".into());
        }
        for name in self.quality.keys() {
            QualityName::parse(name)?;
        }
        Ok(())
    }

    /// The settings of a quality level for this production.
    pub fn quality(&self, name: QualityName) -> Quality {
        let preset = Quality::preset(name);
        match self.quality.get(name.name()) {
            Some(patch) => preset.patched(patch),
            None => preset,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_file_is_a_whole_production() {
        let production: Production = serde_json::from_str(r#"{ "wurld": 1, "id": "tiny" }"#).unwrap();
        production.check().unwrap();
        assert_eq!(production.story, "story.json");
        assert!(production.deliverables.film && production.look.auto_exposure);
        let draft = production.quality(QualityName::Draft);
        assert_eq!(draft.size(&production.format), (320, 180));
        assert_eq!(draft.frame_rate(&production.format), 12.0);
        assert_eq!(
            production.quality(QualityName::Final).frame_rate(&production.format),
            24.0
        );
    }

    #[test]
    fn presets_can_be_patched_and_typos_are_errors() {
        let production: Production = serde_json::from_str(
            r#"{ "wurld": 1, "id": "t", "quality": { "draft": { "samples": 2, "scale": 0.05 } } }"#,
        )
        .unwrap();
        let draft = production.quality(QualityName::Draft);
        assert_eq!((draft.samples, draft.size(&production.format)), (2, (96, 54)));
        assert!(serde_json::from_str::<Production>(r#"{ "wurld": 1, "id": "t", "looks": {} }"#).is_err());
        let bad: Production = serde_json::from_str(r#"{ "wurld": 1, "id": "t", "quality": { "fast": {} } }"#).unwrap();
        assert!(bad.check().unwrap_err().contains("fast"));
    }
}
