//! Findings, and the checks that read pictures.
//!
//! A [`Finding`] is one thing wrong, written for a program first: which
//! check, which shot and frames, the number measured and the limit, and a
//! [`Fix`] naming the department file to change and, where one is known, the
//! patch to put in it. An agent loops: make, review, apply fixes, make.

use serde::{Deserialize, Serialize};
use wurld_core::Image;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Worth knowing; nothing has to change.
    #[default]
    Note,
    /// Probably a mistake; look at it.
    Warning,
    /// The film should not go out like this.
    Error,
}

impl Severity {
    pub fn name(self) -> &'static str {
        match self {
            Severity::Note => "note",
            Severity::Warning => "warning",
            Severity::Error => "error",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Finding {
    /// The name of the check, such as `black_frame` or `line_cross`.
    pub check: String,
    /// The stage that found it: `story`, `layout`, `assets` or `qc`.
    pub stage: String,
    pub severity: Severity,
    /// The shot id, or empty when the finding is about the whole film.
    pub shot: String,
    /// First and last frame of the finished film, counting from 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames: Option<[u64; 2]>,
    /// Seconds into the shot, for checks made on the scene.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<f64>,
    /// What was measured, and the limit it broke.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<Fix>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fix {
    /// Whose file to change: `overrides/<department>.json`, or `story` or
    /// `production` for the story file and `production.json`.
    pub department: String,
    pub suggestion: String,
    /// A JSON merge patch for that file, when the fix is mechanical.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch: Option<serde_json::Value>,
}

impl Fix {
    /// The file the fix belongs in, relative to the production.
    pub fn file(&self) -> String {
        match self.department.as_str() {
            "story" => "story.json".to_owned(),
            "cast" => "cast.json".to_owned(),
            "production" => "production.json".to_owned(),
            department => format!("overrides/{department}.json"),
        }
    }
}

/// What a picture measures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PictureStats {
    /// Mean luma, 0 to 1, display-referred.
    pub mean: f32,
    /// Share of pixels darker than 0.02 and brighter than 0.98.
    pub black: f32,
    pub blown: f32,
    /// Standard deviation of the noise, estimated in the smooth half of the picture.
    pub noise: f32,
}

/// Rec. 709 luma of every pixel.
pub fn luma(image: &Image) -> Vec<f32> {
    image
        .pixels
        .iter()
        .map(|p| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2])
        .collect()
}

/// Measures a display-referred picture.
pub fn picture_stats(image: &Image) -> PictureStats {
    let luma = luma(image);
    let count = luma.len().max(1) as f32;
    let (w, h) = (image.width as usize, image.height as usize);
    let mut stats = PictureStats {
        mean: luma.iter().sum::<f32>() / count,
        black: luma.iter().filter(|&&v| v < 0.02).count() as f32 / count,
        blown: luma.iter().filter(|&&v| v > 0.98).count() as f32 / count,
        noise: 0.0,
    };
    if w < 5 || h < 5 {
        return stats;
    }
    // Immerkaer's estimator: a mask that is blind to flat and to evenly
    // sloping picture, so what it sees is noise and fine texture. Texture is
    // kept out by measuring only where the picture is smooth: the half of
    // the pixels with the least slope.
    let at = |x: usize, y: usize| luma[y * w + x];
    let mut cells = Vec::with_capacity((w - 2) * (h - 2));
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let response = at(x - 1, y - 1) - 2.0 * at(x, y - 1) + at(x + 1, y - 1) - 2.0 * at(x - 1, y)
                + 4.0 * at(x, y)
                - 2.0 * at(x + 1, y)
                + at(x - 1, y + 1)
                - 2.0 * at(x, y + 1)
                + at(x + 1, y + 1);
            let slope = (at(x + 1, y) - at(x - 1, y)).abs() + (at(x, y + 1) - at(x, y - 1)).abs();
            cells.push((slope, response.abs()));
        }
    }
    cells.sort_by(|a, b| a.0.total_cmp(&b.0));
    let smooth = &cells[..cells.len() / 2];
    // E|response| = 6 sigma sqrt(2 / pi) for Gaussian noise.
    stats.noise = smooth.iter().map(|c| c.1).sum::<f32>() / smooth.len().max(1) as f32 * 0.208_888;
    stats
}

/// Limits for the picture checks. Draft pictures are allowed more noise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureLimits {
    pub black_mean: f32,
    pub blown_share: f32,
    pub noise: f32,
    /// How far one frame's brightness may stand from the mean of its neighbours.
    pub flicker: f32,
}

impl PictureLimits {
    pub fn for_samples(samples: u32) -> Self {
        Self {
            black_mean: 0.02,
            blown_share: 0.3,
            noise: if samples >= 48 {
                0.02
            } else if samples >= 12 {
                0.035
            } else {
                0.06
            },
            flicker: if samples >= 12 { 0.02 } else { 0.035 },
        }
    }
}

/// Joins frames next to each other into ranges: `[3, 4, 5, 9]` is `[3, 5]` and `[9, 9]`.
pub fn ranges(frames: &[u64]) -> Vec<[u64; 2]> {
    let mut out: Vec<[u64; 2]> = Vec::new();
    for &frame in frames {
        match out.last_mut() {
            Some(last) if frame <= last[1] + 1 => last[1] = frame,
            _ => out.push([frame, frame]),
        }
    }
    out
}

/// Frames whose brightness jumps away from both neighbours: flicker. `means`
/// is the mean luma of consecutive frames of one shot.
pub fn flicker(means: &[f32], limit: f32) -> Vec<(usize, f32)> {
    let mut out = Vec::new();
    for i in 1..means.len().saturating_sub(1) {
        let (before, after) = (means[i - 1], means[i + 1]);
        let pop = means[i] - (before + after) * 0.5;
        // A steady ramp (a fade, a sunrise) is not flicker: the frame must
        // stand out from both sides the same way.
        if pop.abs() > limit && (means[i] - before) * (means[i] - after) > 0.0 {
            out.push((i, pop));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::hash::rand01;

    fn flat(value: f32, noise: f32) -> Image {
        let mut image = Image::new(64, 48);
        for (i, p) in image.pixels.iter_mut().enumerate() {
            // The sum of four uniforms is close enough to Gaussian.
            let n: f32 = (0..4).map(|k| rand01(k, i as u32) - 0.5).sum::<f32>() * 1.732;
            let v = value + n * noise;
            *p = [v, v, v, 1.0];
        }
        image
    }

    #[test]
    fn pictures_are_measured() {
        let black = picture_stats(&flat(0.0, 0.0));
        assert!(black.mean < 0.01 && black.black > 0.99 && black.noise < 1e-4);
        let white = picture_stats(&flat(1.0, 0.0));
        assert!(white.blown > 0.99);
        let grey = picture_stats(&flat(0.5, 0.05));
        assert!((grey.mean - 0.5).abs() < 0.01 && grey.blown < 0.01);
        assert!((grey.noise - 0.05).abs() < 0.015, "noise {}", grey.noise);
        // A smooth ramp is not noise.
        let mut ramp = Image::new(64, 48);
        for y in 0..48 {
            for x in 0..64 {
                let v = x as f32 / 64.0;
                ramp.set(x, y, [v, v, v, 1.0]);
            }
        }
        assert!(picture_stats(&ramp).noise < 1e-3);
    }

    #[test]
    fn flicker_is_a_pop_not_a_ramp() {
        let steady = [0.3, 0.31, 0.3, 0.3, 0.38, 0.3, 0.3];
        assert_eq!(flicker(&steady, 0.035).iter().map(|f| f.0).collect::<Vec<_>>(), [4]);
        let ramp: Vec<f32> = (0..10).map(|i| i as f32 * 0.08).collect();
        assert!(flicker(&ramp, 0.035).is_empty());
        assert_eq!(ranges(&[3, 4, 5, 9]), [[3, 5], [9, 9]]);
    }

    #[test]
    fn fixes_name_their_file() {
        let fix = |department: &str| Fix {
            department: department.into(),
            ..Default::default()
        };
        assert_eq!(fix("lighting").file(), "overrides/lighting.json");
        assert_eq!(fix("story").file(), "story.json");
    }
}
