#!/usr/bin/env node
// Gives a story its voices.
//
//   node scripts/speak.mjs library/places/character-studio/not-much.story.json
//
// Reads <story>.lines.json, speaks each line with Flite, writes the timed
// sounds into the `performance` of the shot that says it, and mixes the lines
// into <story>.wav. Then: wurld film <story> --sound <story>.wav -o film.mp4
//
// Needs `flite` and `sox` (apt install flite sox). Both run offline, and
// Flite's voices are free to use, also commercially.
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const path = process.argv[2];
if (!path?.endsWith(".story.json")) {
  console.error("usage: node scripts/speak.mjs <name>.story.json");
  process.exit(2);
}
const base = path.replace(/\.story\.json$/, "");
const story = JSON.parse(readFileSync(path, "utf8"));
const { voices, lines } = JSON.parse(readFileSync(`${base}.lines.json`, "utf8"));
const shots = story.beats.flatMap((b) => b.shots);
const work = mkdtempSync(join(tmpdir(), "speak-"));
const run = (tool, args) => execFileSync(tool, args.map(String), { encoding: "utf8" });

// Shots follow each other by cuts, so a shot starts where the ones before it end.
let clock = 0;
const starts = new Map(shots.map((s) => [s.id, (clock += s.duration) - s.duration]));
const spoken = new Map();
const tracks = [];
for (const [i, line] of lines.entries()) {
  if (!starts.has(line.shot)) throw new Error(`no shot is called ${line.shot}`);
  const voice = { flite: "slt", stretch: 1, pitch: 0, gain: 0, ...voices[line.who] };
  const [raw, wav] = [join(work, `${i}.raw.wav`), join(work, `${i}.wav`)];
  const out = run("flite", ["-voice", voice.flite, "--setf", `duration_stretch=${voice.stretch}`, "-psdur", "-t", line.text, "-o", raw]);
  // `pau:0.217 hh:0.262 …`: each sound with the time it ends.
  const sounds = out.trim().split(/\s+/).map((s) => s.split(":"));
  // Pitch is in hundredths of a semitone and leaves the timing alone.
  run("sox", [raw, "-r", 48000, "-c", 1, wav, "pitch", voice.pitch, "highpass", 70, "treble", 3, 5000, "gain", "-n", -3 + voice.gain,
    "pad", (starts.get(line.shot) + line.at).toFixed(4), 0]);
  tracks.push(wav);
  const speech = { at: line.at, sounds: sounds.map(([name, end]) => `${name} ${(+end).toFixed(3)}`).join(", ") };
  if (voice.energy) speech.energy = voice.energy;
  spoken.set(line.shot, [...(spoken.get(line.shot) ?? []), speech]);
  const ends = line.at + +sounds.at(-1)[1];
  const { duration } = shots.find((s) => s.id === line.shot);
  console.log(`${line.shot}  ${line.who}: "${line.text}"  ${line.at.toFixed(2)}–${ends.toFixed(2)} of ${duration} s`);
  if (ends > duration) console.warn("  runs past the end of the shot");
}
for (const shot of shots) {
  const performance = JSON.parse(shot.params.performance || "{}");
  if (!spoken.has(shot.id) && !performance.speech) continue;
  performance.speech = spoken.get(shot.id);
  shot.params.performance = JSON.stringify(performance);
}
writeFileSync(path, `${JSON.stringify(story, null, 2)}\n`);
// A small room round the voices, and silence to the end of the film.
const mix = tracks.length > 1 ? ["-m", ...tracks.flatMap((t) => ["-v", 1, t])] : tracks;
run("sox", [...mix, "-c", 2, `${base}.wav`, "reverb", 12, 40, 25, "pad", 0, clock, "trim", 0, clock, "gain", "-n", -4]);
rmSync(work, { recursive: true });
console.log(`wrote ${base}.wav (${clock} s)`);
