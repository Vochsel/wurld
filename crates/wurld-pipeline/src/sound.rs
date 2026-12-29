//! Procedural sound: ambience and effects made from numbers, not recordings.
//!
//! Everything is a function of the plan and a seed, so the same film always
//! gets the same sound and nothing has a licence to track. A [`Plan`] says
//! which ambience plays when (beds) and what happens when (cues); the sound
//! stage writes it from the scenes, and [`mix`] turns it into samples.

use serde::{Deserialize, Serialize};
use wurld_core::Rng;
use wurld_core::hash::{hash_coords, unit_f32};
use wurld_core::math::{exp, sin};

pub const RATE: u32 = 48_000;
const TAU: f32 = std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    Wind,
    Water,
    Rain,
}

impl Layer {
    pub const ALL: [Layer; 3] = [Layer::Wind, Layer::Water, Layer::Rain];

    pub fn name(self) -> &'static str {
        match self {
            Layer::Wind => "wind",
            Layer::Water => "water",
            Layer::Rain => "rain",
        }
    }
}

/// An ambience playing over a span of the film.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bed {
    pub layer: Layer,
    /// Seconds of film.
    pub from: f64,
    pub to: f64,
    /// 1 is the layer's normal level.
    pub gain: f32,
    /// Why it is there: the shot, and what in the scene asked for it.
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CueKind {
    Footstep,
    Impact,
    Splash,
}

/// One sound at one moment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub kind: CueKind,
    /// Seconds of film.
    pub at: f64,
    #[serde(default = "one")]
    pub gain: f32,
    /// -1 is left, 1 is right.
    #[serde(default)]
    pub pan: f32,
    #[serde(default)]
    pub reason: String,
}

fn one() -> f32 {
    1.0
}

/// A small tune: a plucked melody over a soft bass, made from a seed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Music {
    /// Beats a minute.
    pub tempo: f32,
    /// The key note as a MIDI number: 60 is middle C. The scale is major.
    pub key: f32,
    /// Level beside the ambience: 1 is as loud as a fresh wind.
    pub level: f32,
    /// Share of the half-beats that carry a melody note, 0 to 1.
    pub busy: f32,
    /// Changes the tune and nothing else.
    pub seed: u32,
}

impl Default for Music {
    fn default() -> Self {
        Self {
            tempo: 92.0,
            key: 62.0,
            level: 0.6,
            busy: 0.55,
            seed: 1,
        }
    }
}

/// The sound of a film, before it is sound.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub seconds: f64,
    pub beds: Vec<Bed>,
    pub cues: Vec<Cue>,
    /// Seconds the whole mix takes to rise at the start and fall at the end.
    pub fade_in: f64,
    pub fade_out: f64,
    /// A tune under everything, and the spans of film in which someone
    /// speaks: music and ambience step back there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<Music>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub speech: Vec<[f64; 2]>,
}

/// Smooth random movement: a value in 0..1 that wanders `rate` times a second.
fn wander(seed: u32, t: f32, rate: f32) -> f32 {
    let x = t * rate;
    let cell = x.floor();
    let f = x - cell;
    let (a, b) = (
        unit_f32(hash_coords(seed, cell as i32, 0, 0)),
        unit_f32(hash_coords(seed, cell as i32 + 1, 0, 0)),
    );
    a + (b - a) * f * f * (3.0 - 2.0 * f)
}

fn white(rng: &mut Rng) -> f32 {
    rng.f32() * 2.0 - 1.0
}

/// The smoothing factor of a one-pole low-pass at a corner frequency.
fn pole(hz: f32) -> f32 {
    1.0 - exp(-TAU * hz / RATE as f32)
}

/// Adds a short sound into the mix at a sample, panned.
fn place(out: &mut [[f32; 2]], at: usize, sound: &[f32], gain: f32, pan: f32) {
    let pan = pan.clamp(-1.0, 1.0);
    let (left, right) = (gain * (1.0 - pan).min(1.0), gain * (1.0 + pan).min(1.0));
    for (i, &s) in sound.iter().enumerate() {
        let Some(frame) = out.get_mut(at + i) else { break };
        frame[0] += s * left;
        frame[1] += s * right;
    }
}

/// Wind: noise through a filter that opens and closes with the gusts, and a
/// hiss of leaves that comes up with them. The two channels are separate winds.
fn wind(samples: usize, seed: u32) -> Vec<[f32; 2]> {
    let mut out = vec![[0.0f32; 2]; samples];
    for channel in 0..2 {
        let mut rng = Rng::new(seed as u64 * 2 + channel as u64 + 11);
        let (mut low1, mut low2, mut hiss) = (0.0f32, 0.0f32, 0.0f32);
        let mut a = pole(300.0);
        let mut gust = 0.5;
        for (i, frame) in out.iter_mut().enumerate() {
            // Gusts change slowly, so they are worked out every 64 samples.
            if i % 64 == 0 {
                let t = i as f32 / RATE as f32;
                // Both channels share the slow gusts and differ in the flutter.
                gust = 0.6 * wander(seed, t, 0.13) + 0.4 * wander(seed + 7 + channel as u32, t, 0.55);
                a = pole(140.0 + 520.0 * gust * gust);
            }
            let n = white(&mut rng);
            low1 += (n - low1) * a;
            low2 += (low1 - low2) * a;
            hiss += (n - hiss) * 0.35;
            let leaves = (n - hiss) * 0.012 * gust * gust;
            frame[channel] = low2 * (0.25 + 0.75 * gust) * 3.2 + leaves;
        }
    }
    out
}

/// A stream: a band of noise that ripples, with bubbles popping in it.
fn water(samples: usize, seed: u32) -> Vec<[f32; 2]> {
    let mut out = vec![[0.0f32; 2]; samples];
    let (a_low, a_high) = (pole(450.0), pole(2800.0));
    for channel in 0..2 {
        let mut rng = Rng::new(seed as u64 * 2 + channel as u64 + 101);
        let (mut low, mut high) = (0.0f32, 0.0f32);
        let mut ripple = 1.0;
        for (i, frame) in out.iter_mut().enumerate() {
            if i % 32 == 0 {
                let t = i as f32 / RATE as f32;
                ripple =
                    0.55 + 0.45 * wander(seed + 31 + channel as u32, t, 6.5) * (0.6 + 0.4 * wander(seed + 37, t, 0.4));
            }
            let n = white(&mut rng);
            low += (n - low) * a_low;
            high += (n - high) * a_high;
            frame[channel] = (high - low) * ripple * 0.5;
        }
    }
    // Bubbles: short rising tones, about thirty a second.
    let mut rng = Rng::new(seed as u64 + 1009);
    let mut at = 0usize;
    let mut bubble = Vec::new();
    while at < samples {
        at += (rng.range(0.2, 1.8) * RATE as f32 / 30.0) as usize + 1;
        let pitch = 500.0 * exp(rng.range(0.0, 1.5));
        let length = (rng.range(0.012, 0.045) * RATE as f32) as usize;
        let decay = 5.0 / length as f32;
        bubble.clear();
        let mut phase = 0.0f32;
        for i in 0..length {
            let rise = 1.0 + 0.35 * i as f32 / length as f32;
            phase += TAU * pitch * rise / RATE as f32;
            let attack = (i as f32 / 40.0).min(1.0);
            bubble.push(sin(phase) * exp(-(i as f32) * decay) * attack);
        }
        place(&mut out, at, &bubble, rng.range(0.02, 0.09), rng.range(-0.8, 0.8));
    }
    out
}

/// Rain: a steady hiss with single drops ticking in front of it.
fn rain(samples: usize, seed: u32) -> Vec<[f32; 2]> {
    let mut out = vec![[0.0f32; 2]; samples];
    let (a_body, a_air) = (pole(1100.0), pole(7000.0));
    for channel in 0..2 {
        let mut rng = Rng::new(seed as u64 * 2 + channel as u64 + 211);
        let (mut body, mut air) = (0.0f32, 0.0f32);
        for (i, frame) in out.iter_mut().enumerate() {
            let n = white(&mut rng);
            body += (n - body) * a_body;
            air += (n - air) * a_air;
            let swell = 0.8 + 0.2 * wander(seed + 53, i as f32 / RATE as f32, 0.3);
            frame[channel] = (air - body) * 0.22 * swell;
        }
    }
    let mut rng = Rng::new(seed as u64 + 2003);
    let mut at = 0usize;
    let mut drop = Vec::new();
    while at < samples {
        at += (rng.range(0.1, 1.9) * RATE as f32 / 140.0) as usize + 1;
        let length = (rng.range(0.001, 0.004) * RATE as f32) as usize;
        drop.clear();
        let mut smooth = 0.0f32;
        for i in 0..length {
            smooth += (white(&mut rng) - smooth) * 0.6;
            drop.push(smooth * exp(-(i as f32) * 6.0 / length as f32));
        }
        place(&mut out, at, &drop, rng.range(0.03, 0.16), rng.range(-1.0, 1.0));
    }
    out
}

/// One footstep on soft ground: the weight landing, then the grit under the sole.
fn footstep(rng: &mut Rng) -> Vec<f32> {
    let length = (0.16 * RATE as f32) as usize;
    let thump = rng.range(62.0, 96.0);
    let (a_low, a_high) = (pole(rng.range(700.0, 1100.0)), pole(rng.range(2600.0, 3800.0)));
    let scuff_at = rng.range(0.045, 0.07);
    let (mut low, mut high, mut phase) = (0.0f32, 0.0f32, 0.0f32);
    (0..length)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            phase += TAU * thump * (1.0 - 1.5 * t) / RATE as f32;
            let body = sin(phase) * exp(-t / 0.03) * (t / 0.002).min(1.0);
            let n = white(rng);
            low += (n - low) * a_low;
            high += (n - high) * a_high;
            let heel = exp(-t / 0.018) * (t / 0.001).min(1.0);
            let sole = if t > scuff_at {
                exp(-(t - scuff_at) / 0.03) * 0.5
            } else {
                0.0
            };
            body * 0.9 + (high - low) * (heel + sole) * 1.6
        })
        .collect()
}

/// Something heavy landing: a falling tone under a burst of noise.
fn impact(rng: &mut Rng) -> Vec<f32> {
    let length = (0.6 * RATE as f32) as usize;
    let a = pole(900.0);
    let (mut low, mut phase) = (0.0f32, 0.0f32);
    (0..length)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            phase += TAU * (45.0 + 95.0 * exp(-t / 0.05)) / RATE as f32;
            low += (white(rng) - low) * a;
            sin(phase) * exp(-t / 0.12) + low * exp(-t / 0.045) * 1.4
        })
        .collect()
}

/// Something dropping into water: a hiss that dies away over a hollow plop.
fn splash(rng: &mut Rng) -> Vec<f32> {
    let length = (0.7 * RATE as f32) as usize;
    let a = pole(1500.0);
    let (mut low, mut phase) = (0.0f32, 0.0f32);
    (0..length)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let n = white(rng);
            low += (n - low) * a;
            phase += TAU * (260.0 + 500.0 * t) / RATE as f32;
            (n - low) * exp(-t / 0.16) * (t / 0.004).min(1.0) * 0.5 + sin(phase) * exp(-t / 0.05) * 0.6
        })
        .collect()
}

/// Renders a plan to stereo samples at [`RATE`]. Levels are relative; use
/// [`normalise`] to bring the result to a loudness.
/// One note: a struck bar that rings, with a soft second voice an octave up.
fn note(out: &mut [[f32; 2]], at: f64, midi: f32, seconds: f32, gain: f32, pan: f32, soft: bool) {
    let hz = 440.0 * wurld_core::math::pow(2.0, (midi - 69.0) / 12.0);
    let length = (seconds * RATE as f32) as usize;
    let sound: Vec<f32> = (0..length)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let attack = (t / if soft { 0.12 } else { 0.004 }).min(1.0);
            let release = ((seconds - t) / 0.05).clamp(0.0, 1.0);
            let ring = exp(-t / (seconds * if soft { 0.9 } else { 0.32 }));
            let phase = TAU * hz * t;
            let tone = if soft {
                sin(phase) + 0.25 * sin(2.0 * phase)
            } else {
                sin(phase) + 0.35 * sin(2.0 * phase) * exp(-t / 0.2) + 0.2 * sin(4.0 * phase) * exp(-t / 0.05)
            };
            tone * attack * release * ring
        })
        .collect();
    place(out, (at.max(0.0) * RATE as f64) as usize, &sound, gain, pan);
}

/// A tune for `seconds`: four chords a phrase (I, vi, IV, V), a bass note
/// on each bar and a wandering pentatonic melody, ending on the key note.
pub fn music(seconds: f64, spec: &Music) -> Vec<[f32; 2]> {
    let mut out = vec![[0.0f32; 2]; (seconds.max(0.0) * RATE as f64).round() as usize];
    let beat = 60.0 / spec.tempo.clamp(30.0, 240.0) as f64;
    let bars = ((seconds - 1.5) / (beat * 4.0)).floor().max(1.0) as usize;
    const ROOTS: [f32; 4] = [0.0, 9.0, 5.0, 7.0];
    const SCALE: [f32; 5] = [0.0, 2.0, 4.0, 7.0, 9.0];
    let mut rng = Rng::new(spec.seed as u64 * 31 + 5);
    let mut degree = 2i32;
    for bar in 0..bars {
        let start = bar as f64 * beat * 4.0;
        let last = bar == bars - 1;
        let root = if last { 0.0 } else { ROOTS[bar % 4] };
        let low = spec.key - 24.0 + if root > 6.0 { root - 12.0 } else { root };
        note(&mut out, start, low, (beat * 3.6) as f32, 0.5, 0.0, true);
        note(
            &mut out,
            start + beat * 2.0,
            low + 7.0,
            (beat * 1.8) as f32,
            0.22,
            0.1,
            true,
        );
        if last {
            // Home: the key note, then its third above, and let them ring.
            note(&mut out, start, spec.key, 1.6, 0.5, -0.15, false);
            note(&mut out, start + beat, spec.key + 4.0, 1.4, 0.4, 0.15, false);
            note(&mut out, start + beat * 2.0, spec.key + 12.0, 2.2, 0.45, 0.0, false);
            break;
        }
        for half in 0..8 {
            // The strong beats nearly always sound; the off-beats by chance.
            let chance = if half % 4 == 0 {
                0.95
            } else if half % 2 == 0 {
                0.75
            } else {
                spec.busy * 0.6
            };
            let step = rng.range(0.0, 1.0);
            if rng.range(0.0, 1.0) > chance * (0.5 + spec.busy) {
                continue;
            }
            degree = (degree
                + if step < 0.4 {
                    1
                } else if step < 0.8 {
                    -1
                } else if step < 0.9 {
                    2
                } else {
                    -2
                })
            .clamp(0, 9);
            let pitch = spec.key + SCALE[degree as usize % 5] + 12.0 * (degree / 5) as f32;
            let gain = if half % 4 == 0 { 0.42 } else { 0.3 };
            note(
                &mut out,
                start + half as f64 * beat * 0.5,
                pitch,
                (beat * 1.4) as f32,
                gain,
                rng.range(-0.35, 0.35),
                false,
            );
        }
    }
    out
}

pub fn mix(plan: &Plan, seed: u32) -> Vec<[f32; 2]> {
    let samples = (plan.seconds.max(0.0) * RATE as f64).round() as usize;
    let mut out = vec![[0.0f32; 2]; samples];
    for layer in Layer::ALL {
        let beds: Vec<&Bed> = plan.beds.iter().filter(|b| b.layer == layer && b.gain > 0.0).collect();
        if beds.is_empty() {
            continue;
        }
        // The level a bed asks for at each sample, then smoothed so that
        // ambience crosses a cut over a quarter of a second, not in a click.
        let mut level = vec![0.0f32; samples];
        for bed in beds {
            let (from, to) = (
                ((bed.from * RATE as f64) as usize).min(samples),
                ((bed.to * RATE as f64) as usize).min(samples),
            );
            for v in &mut level[from..to] {
                *v = v.max(bed.gain);
            }
        }
        let a = pole(1.3);
        let mut smooth = level.first().copied().unwrap_or(0.0);
        for v in &mut level {
            smooth += (*v - smooth) * a;
            *v = smooth;
        }
        let mut backward = level.last().copied().unwrap_or(0.0);
        for v in level.iter_mut().rev() {
            backward += (*v - backward) * a;
            *v = backward;
        }
        let source = match layer {
            Layer::Wind => wind(samples, seed),
            Layer::Water => water(samples, seed),
            Layer::Rain => rain(samples, seed),
        };
        for ((frame, source), level) in out.iter_mut().zip(&source).zip(&level) {
            frame[0] += source[0] * level;
            frame[1] += source[1] * level;
        }
    }
    for (index, cue) in plan.cues.iter().enumerate() {
        if cue.at < 0.0 || cue.gain <= 0.0 {
            continue;
        }
        // Each cue has its own randomness, so adding one does not change the others.
        let mut rng = Rng::new(seed as u64 * 7919 + (cue.at * 1000.0).round() as u64 + index as u64 * 104_729);
        let (sound, level) = match cue.kind {
            CueKind::Footstep => (footstep(&mut rng), 0.3),
            CueKind::Impact => (impact(&mut rng), 0.6),
            CueKind::Splash => (splash(&mut rng), 0.45),
        };
        place(
            &mut out,
            (cue.at * RATE as f64) as usize,
            &sound,
            cue.gain * level,
            cue.pan,
        );
    }
    if let Some(spec) = &plan.music {
        for (frame, tune) in out.iter_mut().zip(music(plan.seconds, spec)) {
            frame[0] += tune[0] * spec.level * 0.5;
            frame[1] += tune[1] * spec.level * 0.5;
        }
    }
    if !plan.speech.is_empty() {
        // Everything else steps back to under half while someone speaks.
        let mut level = vec![1.0f32; samples];
        for [from, to] in &plan.speech {
            let span = |t: f64| ((t.max(0.0) * RATE as f64) as usize).min(samples);
            level[span(from - 0.15)..span(to + 0.25)].fill(0.42);
        }
        let a = pole(4.0);
        let mut smooth = 1.0f32;
        for (frame, level) in out.iter_mut().zip(&level) {
            smooth += (level - smooth) * a;
            *frame = frame.map(|v| v * smooth);
        }
    }
    let ramp = |seconds: f64| ((seconds * RATE as f64) as usize).min(samples / 2);
    let (rise, fall) = (ramp(plan.fade_in), ramp(plan.fade_out));
    for (i, sample) in out.iter_mut().take(rise).enumerate() {
        let g = i as f32 / rise as f32;
        *sample = sample.map(|v| v * g);
    }
    for i in 0..fall {
        let g = i as f32 / fall as f32;
        out[samples - 1 - i] = out[samples - 1 - i].map(|v| v * g);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loudness {
    /// Integrated loudness in LUFS (ITU-R BS.1770, gated). -70 or below is silence.
    pub lufs: f64,
    /// The largest sample, in dB below full scale.
    pub peak_db: f64,
}

/// One biquad section, direct form 1.
fn biquad(input: &[f64], b: [f64; 3], a: [f64; 2]) -> Vec<f64> {
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    input
        .iter()
        .map(|&x| {
            let y = b[0] * x + b[1] * x1 + b[2] * x2 - a[0] * y1 - a[1] * y2;
            (x2, x1, y2, y1) = (x1, x, y1, y);
            y
        })
        .collect()
}

/// Measures loudness the way broadcasters do: K-weighted, in 400 ms blocks,
/// leaving out silence and anything 10 LU below the rest.
pub fn loudness(samples: &[[f32; 2]]) -> Loudness {
    let peak = samples.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs())) as f64;
    let peak_db = if peak > 0.0 { 20.0 * libm::log10(peak) } else { -120.0 };
    let block = (RATE as usize * 2) / 5;
    let step = block / 4;
    if samples.len() < block {
        return Loudness { lufs: -70.0, peak_db };
    }
    // The K-weighting of BS.1770 at 48 kHz: a high shelf, then a high-pass.
    let weighted: Vec<Vec<f64>> = (0..2)
        .map(|channel| {
            let input: Vec<f64> = samples.iter().map(|s| s[channel] as f64).collect();
            let shelf = biquad(
                &input,
                [1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85],
                [-1.690_659_293_182_41, 0.732_480_774_215_85],
            );
            biquad(&shelf, [1.0, -2.0, 1.0], [-1.990_047_454_833_98, 0.990_072_250_366_21])
        })
        .collect();
    let mut powers = Vec::new();
    let mut start = 0;
    while start + block <= samples.len() {
        let power: f64 = weighted
            .iter()
            .map(|channel| channel[start..start + block].iter().map(|v| v * v).sum::<f64>() / block as f64)
            .sum();
        powers.push(power);
        start += step;
    }
    let lufs = |power: f64| -0.691 + 10.0 * libm::log10(power.max(1e-12));
    let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len().max(1) as f64;
    let heard: Vec<f64> = powers.iter().copied().filter(|&p| lufs(p) > -70.0).collect();
    if heard.is_empty() {
        return Loudness { lufs: -70.0, peak_db };
    }
    let gate = lufs(mean(&heard)) - 10.0;
    let kept: Vec<f64> = heard.iter().copied().filter(|&p| lufs(p) > gate).collect();
    Loudness {
        lufs: lufs(mean(&kept)),
        peak_db,
    }
}

/// Brings a mix to a loudness in LUFS and keeps its peaks under -1 dB full
/// scale, bending the tallest rather than turning everything down. Returns
/// the loudness reached.
pub fn normalise(samples: &mut [[f32; 2]], target: f32) -> Loudness {
    let measured = loudness(samples);
    if measured.lufs <= -69.0 {
        return measured;
    }
    let mut reached = measured;
    // Limiting takes a little loudness away, so correct once more.
    for _ in 0..2 {
        let gain = wurld_core::math::pow(10.0, (target - reached.lufs as f32) / 20.0);
        let (knee, ceiling) = (0.6f32, 0.89f32);
        for v in samples.iter_mut().flatten() {
            let x = *v * gain;
            let size = x.abs();
            *v = if size <= knee {
                x
            } else {
                let over = (size - knee) / (ceiling - knee);
                x.signum() * (knee + (ceiling - knee) * libm::tanhf(over))
            };
        }
        reached = loudness(samples);
    }
    reached
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> Plan {
        Plan {
            seconds: 4.0,
            beds: vec![
                Bed {
                    layer: Layer::Wind,
                    from: 0.0,
                    to: 4.0,
                    gain: 1.0,
                    reason: String::new(),
                },
                Bed {
                    layer: Layer::Water,
                    from: 2.0,
                    to: 4.0,
                    gain: 1.0,
                    reason: String::new(),
                },
            ],
            cues: vec![Cue {
                kind: CueKind::Footstep,
                at: 1.0,
                gain: 1.0,
                pan: -0.5,
                reason: String::new(),
            }],
            fade_in: 0.2,
            fade_out: 0.2,
            ..Default::default()
        }
    }

    fn rms(samples: &[[f32; 2]]) -> f32 {
        (samples.iter().flatten().map(|v| v * v).sum::<f32>() / (samples.len() * 2).max(1) as f32).sqrt()
    }

    #[test]
    fn the_same_plan_is_the_same_sound() {
        let (a, b) = (mix(&plan(), 3), mix(&plan(), 3));
        assert_eq!(a.len(), 4 * RATE as usize);
        assert!(a == b, "the mix must be deterministic");
        assert!(mix(&plan(), 4) != a, "another seed is another sound");
        assert_eq!(a[0], [0.0, 0.0], "the mix fades in from silence");
        assert!(a.iter().flatten().all(|v| v.is_finite()));
    }

    #[test]
    fn cues_and_beds_land_where_the_plan_puts_them() {
        let silent = Plan {
            beds: Vec::new(),
            ..plan()
        };
        let out = mix(&silent, 1);
        let at = RATE as usize;
        assert!(rms(&out[..at - 10]) == 0.0);
        let step = &out[at..at + 4800];
        assert!(rms(step) > 0.01);
        // Panned left: more in the left channel.
        let side = |c: usize| step.iter().map(|s| s[c].abs()).sum::<f32>();
        assert!(side(0) > side(1) * 1.5);
        // The stream comes in half way through.
        let wet = mix(
            &Plan {
                beds: plan().beds[1..].to_vec(),
                cues: Vec::new(),
                ..plan()
            },
            1,
        );
        assert!(rms(&wet[..RATE as usize]) < 0.002 && rms(&wet[3 * RATE as usize..7 * RATE as usize / 2]) > 0.01);
    }

    #[test]
    fn loudness_follows_bs1770() {
        // By the standard, a 997 Hz sine at -20 dB full scale in both channels reads -20 LUFS.
        let tone: Vec<[f32; 2]> = (0..RATE * 3)
            .map(|i| {
                let v = 0.1 * sin(TAU * 997.0 * i as f32 / RATE as f32);
                [v, v]
            })
            .collect();
        let measured = loudness(&tone);
        assert!((measured.lufs - -20.0).abs() < 0.3, "{measured:?}");
        assert!((measured.peak_db - -20.0).abs() < 0.1);
        assert_eq!(loudness(&vec![[0.0, 0.0]; RATE as usize]).lufs, -70.0);
    }

    #[test]
    fn mixes_are_brought_to_the_target() {
        let mut out = mix(&plan(), 2);
        let reached = normalise(&mut out, -18.0);
        assert!((reached.lufs - -18.0).abs() < 0.7, "{reached:?}");
        assert!(reached.peak_db <= -1.0);
    }

    #[test]
    fn music_is_the_same_every_time_and_speech_makes_room() {
        let spec = Music::default();
        let tune = music(8.0, &spec);
        assert_eq!(tune, music(8.0, &spec));
        assert!(tune.iter().flatten().any(|v| v.abs() > 0.05));
        let other = music(
            8.0,
            &Music {
                seed: 2,
                ..spec.clone()
            },
        );
        assert_ne!(tune, other);
        // The same plan is quieter where someone speaks.
        let mut quiet = plan();
        quiet.music = Some(spec);
        let loud = mix(&quiet, 1);
        quiet.speech = vec![[1.5, 2.5]];
        let ducked = mix(&quiet, 1);
        let power = |s: &[[f32; 2]]| {
            s[RATE as usize * 2 - 4800..RATE as usize * 2]
                .iter()
                .map(|v| v[0] * v[0])
                .sum::<f32>()
        };
        assert!(power(&ducked) < power(&loud) * 0.4);
    }
}
