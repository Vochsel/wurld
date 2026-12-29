//! Talking: turns timed speech sounds into the shapes of a mouth.
//!
//! Each sound has a shape. Neighbouring shapes run into each other, as they
//! do in a mouth: a vowel gives way to the consonants beside it, lips start to
//! round before the sound that needs it, and an `m` always closes them.

use crate::face::Expression;
use serde::{Deserialize, Serialize};
use wurld_core::math::{exp, smoothstep};

/// A spoken line.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Speech {
    /// When the line starts, in seconds.
    pub at: f32,
    /// The sounds, each with the time it ends, counted from the start of the
    /// line: `pau 0.21, hh 0.27, ax 0.33, l 0.42, ow 0.71`. The names are the
    /// American English ones that Festival, Flite and the CMU dictionary use.
    pub sounds: String,
    /// How widely the mouth moves. 1 is ordinary; whispering is less, shouting more.
    pub energy: Option<f32>,
}

/// Channels a mouth shape sets.
const PARTS: [&str; 10] = [
    "jawOpen",
    "mouthFunnel",
    "mouthPucker",
    "mouthStretch",
    "mouthUpperUp",
    "mouthLowerDown",
    "mouthPress",
    "mouthRollLower",
    "tongueOut",
    "mouthShrugLower",
];

/// The shape of a sound, and how firmly it holds against its neighbours.
#[rustfmt::skip]
fn shape(sound: &str) -> Option<([f32; PARTS.len()], f32)> {
    //                jaw   fun   puck  str   up    low   press roll  tong  shrug
    let s = match sound {
        "pau" | "sil" | "h#" | "brth" => ([0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00], 0.5),
        "aa" | "ao" =>  ([0.46, 0.22, 0.00, 0.00, 0.15, 0.25, 0.00, 0.00, 0.00, 0.00], 1.0),
        "ah" | "ax" | "axr" =>
                        ([0.28, 0.08, 0.00, 0.00, 0.15, 0.20, 0.00, 0.00, 0.00, 0.00], 0.7),
        "ae" =>         ([0.42, 0.00, 0.00, 0.35, 0.30, 0.30, 0.00, 0.00, 0.00, 0.00], 1.0),
        "eh" =>         ([0.33, 0.00, 0.00, 0.28, 0.25, 0.25, 0.00, 0.00, 0.00, 0.00], 0.9),
        "ih" =>         ([0.21, 0.00, 0.00, 0.28, 0.22, 0.25, 0.00, 0.00, 0.00, 0.00], 0.8),
        "iy" =>         ([0.15, 0.00, 0.00, 0.55, 0.30, 0.30, 0.00, 0.00, 0.00, 0.00], 1.0),
        "ey" =>         ([0.27, 0.00, 0.00, 0.42, 0.28, 0.28, 0.00, 0.00, 0.00, 0.00], 1.0),
        "ay" =>         ([0.40, 0.00, 0.00, 0.30, 0.25, 0.25, 0.00, 0.00, 0.00, 0.00], 1.0),
        "aw" =>         ([0.42, 0.35, 0.10, 0.00, 0.10, 0.15, 0.00, 0.00, 0.00, 0.00], 1.0),
        "ow" =>         ([0.28, 0.50, 0.40, 0.00, 0.00, 0.05, 0.00, 0.00, 0.00, 0.00], 1.1),
        "oy" =>         ([0.30, 0.50, 0.25, 0.00, 0.00, 0.05, 0.00, 0.00, 0.00, 0.00], 1.1),
        "uw" =>         ([0.14, 0.30, 0.85, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00], 1.3),
        "uh" =>         ([0.18, 0.35, 0.40, 0.00, 0.00, 0.05, 0.00, 0.00, 0.00, 0.00], 1.0),
        "er" =>         ([0.18, 0.35, 0.30, 0.00, 0.05, 0.10, 0.00, 0.00, 0.00, 0.00], 0.9),
        "w" =>          ([0.08, 0.15, 0.95, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.00], 1.8),
        "r" =>          ([0.13, 0.40, 0.45, 0.00, 0.00, 0.05, 0.00, 0.00, 0.00, 0.00], 0.9),
        // The lips meet. Nothing beside these may hold them open.
        "m" | "b" | "p" | "em" =>
                        ([0.00, 0.00, 0.00, 0.00, 0.00, 0.00, 0.45, 0.10, 0.00, 0.00], 7.0),
        // The lower lip tucks under the upper teeth.
        "f" | "v" =>    ([0.07, 0.00, 0.00, 0.10, 0.45, 0.00, 0.00, 0.85, 0.00, 0.35], 4.5),
        "th" | "dh" =>  ([0.15, 0.00, 0.00, 0.12, 0.25, 0.25, 0.00, 0.00, 0.80, 0.00], 1.3),
        "l" | "el" =>   ([0.20, 0.00, 0.00, 0.12, 0.22, 0.20, 0.00, 0.00, 0.55, 0.00], 0.9),
        "t" | "d" | "n" | "en" | "dx" | "nx" =>
                        ([0.11, 0.00, 0.00, 0.15, 0.20, 0.25, 0.00, 0.00, 0.30, 0.00], 0.6),
        "s" | "z" =>    ([0.05, 0.00, 0.00, 0.32, 0.28, 0.35, 0.00, 0.00, 0.00, 0.00], 1.2),
        "sh" | "zh" | "ch" | "jh" =>
                        ([0.07, 0.75, 0.30, 0.00, 0.10, 0.15, 0.00, 0.00, 0.00, 0.00], 1.5),
        "k" | "g" | "ng" | "hh" | "hv" | "y" =>
                        ([0.16, 0.00, 0.00, 0.12, 0.15, 0.18, 0.00, 0.00, 0.00, 0.00], 0.35),
        _ => return None,
    };
    Some(s)
}

fn is_vowel(sound: &str) -> bool {
    sound.starts_with(['a', 'e', 'i', 'o', 'u']) && !matches!(sound, "el" | "em" | "en")
}

/// One sound of a line.
#[derive(Clone, Copy, Debug)]
struct Sound {
    start: f32,
    end: f32,
    parts: [f32; PARTS.len()],
    firm: f32,
    vowel: bool,
    pause: bool,
}

/// A line that is ready to say.
#[derive(Clone, Debug, Default)]
pub struct Line {
    sounds: Vec<Sound>,
    /// When the beats of the line fall, and how strong they are.
    beats: Vec<(f32, f32)>,
}

/// What talking does at one moment.
#[derive(Clone, Copy, Debug, Default)]
pub struct Talk {
    parts: [f32; PARTS.len()],
    /// How much the mouth belongs to the voice, 0 to 1.
    pub voiced: f32,
    /// How firmly the sound closes the lips, 0 to 1.
    pub shut: f32,
    /// The beat of the line: nods the head and lifts the brows.
    pub beat: f32,
}

impl Speech {
    /// Reads the sounds, and says which one it does not know.
    pub fn line(&self) -> Result<Line, String> {
        let energy = self.energy.unwrap_or(1.0);
        let mut line = Line::default();
        let mut last = 0.0f32;
        for part in self.sounds.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (name, end) = part
                .split_once([' ', ':'])
                .ok_or(format!("speech: `{part}`: write a sound and when it ends"))?;
            let end: f32 = end
                .trim()
                .parse()
                .map_err(|_| format!("speech: `{part}`: the time is not a number"))?;
            if end < last {
                return Err(format!("speech: `{part}` ends before the sound in front of it"));
            }
            let (mut parts, firm) = shape(name).ok_or(format!("speech: `{name}` is not a sound"))?;
            // Loudness opens the mouth; it does not make lips press harder.
            for i in [0, 3, 4, 5] {
                parts[i] *= energy;
            }
            line.sounds.push(Sound {
                start: self.at + last,
                end: self.at + end,
                parts,
                firm,
                vowel: is_vowel(name),
                pause: matches!(name, "pau" | "sil" | "h#" | "brth"),
            });
            last = end;
        }
        // Long vowels carry the beat, never two at once.
        for s in line.sounds.iter().filter(|s| s.vowel && s.end - s.start > 0.09) {
            let (at, strong) = ((s.start + s.end) * 0.5, ((s.end - s.start) / 0.20).min(1.0) * energy);
            match line.beats.last_mut() {
                Some(b) if at - b.0 < 0.38 => {
                    if strong > b.1 {
                        *b = (at, strong);
                    }
                }
                _ => line.beats.push((at, strong)),
            }
        }
        Ok(line)
    }
}

impl Line {
    /// The pauses in the line, which are good places to blink.
    pub fn pauses(&self) -> impl Iterator<Item = f32> + '_ {
        let long = |s: &&Sound| s.pause && s.end - s.start > 0.15;
        self.sounds.iter().skip(1).filter(long).map(|s| s.start + 0.03)
    }

    /// The mouth at a time, in seconds of the performance.
    pub fn at(&self, t: f32) -> Talk {
        let (Some(first), Some(last)) = (self.sounds.first(), self.sounds.last()) else {
            return Talk::default();
        };
        if t < first.start - 0.2 || t > last.end + 0.3 {
            return Talk::default();
        }
        // The mouth gets there a little before the sound does.
        let t = t + 0.035;
        let (mut sum, mut total) = ([0.0f32; PARTS.len()], 1e-5);
        let (mut shut, mut open) = (0.0f32, 1e-5f32);
        let mut quiet = 0.0;
        for s in &self.sounds {
            let long = s.end - s.start;
            // Full strength in the middle of the sound, fading into its neighbours.
            let off = ((t - (s.start + s.end) * 0.5).abs() - long * 0.30).max(0.0);
            let w = s.firm * exp(-off / 0.030);
            for (a, b) in sum.iter_mut().zip(s.parts) {
                *a += b * w;
            }
            total += w;
            if s.pause {
                quiet += w;
            }
            if s.firm > 5.0 {
                shut += w;
            } else {
                open += w;
            }
        }
        let beat = self.beats.iter().map(|&(at, strong)| {
            let u = (t - at) / 0.17;
            strong * exp(-u * u)
        });
        Talk {
            parts: sum.map(|v| v / total),
            voiced: smoothstep(1.0, 0.55, quiet / total),
            shut: smoothstep(0.45, 0.80, shut / (shut + open)),
            beat: beat.fold(0.0, f32::max),
        }
    }
}

impl Talk {
    /// Lays the voice over an expression. A smile stays, but gives the lips room to move.
    pub fn apply(&self, e: &mut Expression) {
        let mine = self.voiced;
        for name in ["mouthSmile", "mouthFrown"] {
            for side in ["Left", "Right"] {
                let name = format!("{name}{side}");
                e.set(&name, e.get(&name) * (1.0 - 0.35 * mine));
            }
        }
        for (name, value) in PARTS.into_iter().zip(self.parts) {
            let both = matches!(name, "mouthStretch" | "mouthUpperUp" | "mouthLowerDown" | "mouthPress");
            let now = e.get(&if both { format!("{name}Left") } else { name.into() });
            // What the face was doing with the mouth fades while the voice has it.
            let mut v = now * (1.0 - 0.8 * mine) + value;
            if matches!(name, "jawOpen" | "mouthUpperUp" | "mouthLowerDown" | "mouthFunnel") {
                v *= 1.0 - self.shut;
            }
            e.set(name, v.clamp(0.0, 1.0));
        }
        for side in ["Left", "Right"] {
            let brow = format!("browOuterUp{side}");
            e.set(&brow, (e.get(&brow) + 0.16 * self.beat).min(1.0));
        }
        e.set("browInnerUp", (e.get("browInnerUp") + 0.14 * self.beat).min(1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouth(line: &Line, t: f32) -> Expression {
        let mut e = Expression::default().with("mouthSmile", 0.5);
        line.at(t).apply(&mut e);
        e
    }

    #[test]
    fn lips_meet_on_m_and_open_on_a_vowel() {
        let speech = Speech {
            at: 1.0,
            sounds: "pau 0.2, m 0.28, aa 0.45, m 0.53, uw 0.7, pau 0.9".into(),
            energy: None,
        };
        let line = speech.line().unwrap();
        let jaw = |t: f32| mouth(&line, t).get("jawOpen");
        assert!(jaw(1.0 + 0.24 - 0.035) < 0.04, "{}", jaw(1.205));
        assert!(jaw(1.0 + 0.49 - 0.035) < 0.04);
        assert!(jaw(1.0 + 0.365 - 0.035) > 0.28, "{}", jaw(1.33));
        assert!(mouth(&line, 1.6).get("mouthPucker") > 0.5);
        // Silent before and after, with the smile as it was.
        for t in [0.0, 2.5] {
            assert_eq!(mouth(&line, t), Expression::default().with("mouthSmile", 0.5));
        }
    }

    #[test]
    fn a_mouth_never_jumps() {
        let speech = Speech {
            sounds: "pau 0.2, hh 0.26, ax 0.31, l 0.38, ow 0.55, b 0.6, iy 0.7, f 0.8, sh 0.9, pau 1.1".into(),
            ..Default::default()
        };
        let line = speech.line().unwrap();
        for i in 0..1400 {
            let t = i as f32 * 0.001 - 0.1;
            let (a, b) = (line.at(t), line.at(t + 0.001));
            for (x, y) in a.parts.iter().zip(b.parts) {
                assert!((x - y).abs() < 0.06, "at {t}: {x} to {y}");
            }
        }
    }

    #[test]
    fn unknown_sounds_and_bad_times_are_refused() {
        for bad in ["zz 0.1", "aa", "aa x", "aa 0.5, m 0.3"] {
            let speech = Speech {
                sounds: bad.into(),
                ..Default::default()
            };
            assert!(speech.line().is_err(), "{bad}");
        }
    }
}
