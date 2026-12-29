//! Edit: the cut. Title cards go round the graded frames, the end fades to
//! black, and the picture is encoded without sound. `edl.json` says which
//! frame of the film is which frame of which shot.

use super::{frame_span, starts};
use crate::media::{self, Encoder};
use crate::run::{Ctx, Outcome, Stage};
use crate::sheet::card;
use serde::{Deserialize, Serialize};
use wurld_core::{Image, StableHasher, Vec3};
use wurld_render::comp;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    /// `card` or `shot`.
    pub kind: String,
    /// The shot id, or the words of the card.
    pub name: String,
    /// First frame in the film, and one past the last.
    pub from: u64,
    pub to: u64,
}

/// The edit decision list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Edl {
    pub fps: f64,
    pub size: [u32; 2],
    pub frames: u64,
    pub seconds: f64,
    /// Frames of the opening card: film frame `n` is comp frame `n - lead`.
    pub lead: u64,
    pub segments: Vec<Segment>,
}

impl Edl {
    /// The shot on screen at a frame of the film, if it is not a card.
    pub fn shot_at(&self, frame: u64) -> Option<&Segment> {
        self.segments
            .iter()
            .find(|s| s.kind == "shot" && frame >= s.from && frame < s.to)
    }
}

pub fn key(ctx: &Ctx, hasher: &mut StableHasher) -> Result<(), String> {
    super::comp::key(ctx, hasher)?;
    hasher
        .str(&serde_json::to_string(&ctx.production.titles).unwrap_or_default())
        .str(&ctx.production.title)
        .f64(ctx.quality.play_rate(&ctx.production.format));
    Ok(())
}

/// A card that comes up from black and goes back to it.
fn card_frame(card: &Image, index: u64, count: u64, fps: f64) -> Image {
    let ramp = (0.4 * fps).max(1.0);
    let level = ((index as f64 + 1.0) / ramp)
        .min((count - index) as f64 / ramp)
        .clamp(0.0, 1.0);
    let mut frame = card.clone();
    comp::fade(&mut frame, Vec3::ZERO, 1.0 - level as f32);
    frame
}

pub fn run(ctx: &Ctx) -> Result<Outcome, String> {
    let folder = ctx.dir(Stage::Edit);
    let story = super::render::story(ctx)?;
    let fps = story.fps;
    let (w, h) = (story.resolution[0], story.resolution[1]);
    let frames = media::frame_files(&ctx.dir(Stage::Comp).join("frames"))?;
    if frames.len() as u64 != story.frames() {
        return Err(format!(
            "comp made {} frames but the story has {}; run the comp stage again",
            frames.len(),
            story.frames()
        ));
    }
    let titles = &ctx.production.titles;
    let card_frames = |text: &str| {
        if text.is_empty() {
            0
        } else {
            (titles.seconds * fps).round() as u64
        }
    };
    let (lead, tail) = (card_frames(&titles.opening), card_frames(&titles.closing));
    let mut edl = Edl {
        fps,
        size: [w, h],
        lead,
        ..Default::default()
    };
    let mut encoder = Encoder::start_played(
        &folder.join("picture.mp4"),
        w,
        h,
        fps,
        ctx.quality.play_rate(&ctx.production.format),
    )?;
    if lead > 0 {
        let image = card(w, h, &titles.opening, &ctx.production.brief);
        for i in 0..lead {
            encoder.frame(&card_frame(&image, i, lead, fps))?;
        }
        edl.segments.push(Segment {
            kind: "card".into(),
            name: titles.opening.clone(),
            from: 0,
            to: lead,
        });
    }
    for (shot, start) in story.shots().zip(starts(&story)) {
        let (from, to) = frame_span(start, shot.duration, fps);
        edl.segments.push(Segment {
            kind: "shot".into(),
            name: shot.id.clone(),
            from: lead + from,
            to: lead + to,
        });
    }
    let fade = (titles.fade_out * fps).round() as usize;
    for (i, path) in frames.iter().enumerate() {
        let mut image = media::read_png(path)?;
        let left = frames.len() - i;
        if left <= fade {
            comp::fade(&mut image, Vec3::ZERO, 1.0 - (left as f32 - 1.0) / fade as f32);
        }
        encoder.frame(&image)?;
    }
    if tail > 0 {
        let from = lead + frames.len() as u64;
        let image = card(w, h, &titles.closing, "");
        for i in 0..tail {
            encoder.frame(&card_frame(&image, i, tail, fps))?;
        }
        edl.segments.push(Segment {
            kind: "card".into(),
            name: titles.closing.clone(),
            from,
            to: from + tail,
        });
    }
    encoder.finish()?;
    edl.frames = lead + frames.len() as u64 + tail;
    edl.seconds = edl.frames as f64 / fps;
    crate::write_json(&folder.join("edl.json"), &edl)?;
    Ok(Outcome {
        outputs: vec!["edit/picture.mp4".to_owned(), "edit/edl.json".to_owned()],
        note: format!(
            "{} frames, {:.1} s at {fps} fps: {} shot(s), {} card(s)",
            edl.frames,
            edl.seconds,
            edl.segments.iter().filter(|s| s.kind == "shot").count(),
            edl.segments.iter().filter(|s| s.kind == "card").count()
        ),
        units: edl.frames as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_rise_and_fall_and_frames_find_their_shot() {
        let white = Image {
            width: 4,
            height: 4,
            pixels: vec![[1.0, 1.0, 1.0, 1.0]; 16],
        };
        let level = |i| card_frame(&white, i, 24, 12.0).get(0, 0)[0];
        assert!(level(0) < 0.3 && level(23) < 0.3);
        assert_eq!(level(12), 1.0);
        let edl = Edl {
            lead: 24,
            segments: vec![
                Segment {
                    kind: "card".into(),
                    name: "Title".into(),
                    from: 0,
                    to: 24,
                },
                Segment {
                    kind: "shot".into(),
                    name: "a".into(),
                    from: 24,
                    to: 60,
                },
                Segment {
                    kind: "shot".into(),
                    name: "b".into(),
                    from: 60,
                    to: 84,
                },
            ],
            ..Default::default()
        };
        assert_eq!(edl.shot_at(10), None);
        assert_eq!(edl.shot_at(60).unwrap().name, "b");
        assert_eq!(edl.shot_at(84), None);
    }
}
