// A single stereo field through the cuts. Use the lossless sound bank, with
// the club, ball and cup cued by the same clock as the camera and golfer.
import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { drive, fps, putt, roll, shots, totalFrames } from './teven-edit.mjs'

const bank = fileURLToPath(new URL('../../legacy/sound/', import.meta.url))
const config = name => JSON.parse(readFileSync(bank + name + '.json'))
const repairs = config('repairs'), sweep = config('drive')
const hz = 48000
const seconds = totalFrames / fps
const frames = Math.round(seconds * hz)
const cut = Object.fromEntries(shots.map(s => [s.id, s.offset / fps]))
const contact = (id, hit) => cut[id] + hit - shots.find(s => s.id === id).start
const amplitude = db => Math.pow(10, db / 20)
const ease = v => v <= 0 ? 0 : v >= 1 ? 1 : v * v * (3 - 2 * v)

function ffmpeg(options, input) {
  const r = spawnSync('ffmpeg', ['-v', 'error', '-nostdin', '-threads', '1', ...options],
    { input, maxBuffer: 48 * 1024 * 1024 })
  if (r.error || r.status !== 0) throw r.error || Error(r.stderr.toString())
  return r.stdout
}

function sound(name, low, high) {
  const raw = ffmpeg(['-i', bank + name + '.flac', '-af', 'highpass=f=' + low + ',lowpass=f=' + high,
    '-f', 'f32le', '-ar', String(hz), '-ac', '2', 'pipe:1'])
  const field = new Float32Array(raw.buffer, raw.byteOffset, raw.byteLength / 4)
  // Remove isolated clicks at known source times using the previous second.
  for (const t of repairs[name] || []) {
    for (let i = 0; i < .08 * hz; i++) {
      const at = (Math.round((t - .04) * hz) + i) * 2
      if (at + 1 >= field.length) break
      const w = .5 - .5 * Math.cos(2 * Math.PI * i / (.08 * hz))
      for (const c of [at, at + 1]) field[c] += w * (field[c - 2 * hz] - field[c])
    }
  }
  return field
}

// Blend ambience on both sides of the new image cut. Each sound still
// meets the same frame of action, even many cuts into the shorter film.
function splice(field, intervals) {
  const step = hz / fps
  const size = intervals.reduce((n, r) => n + r.end - r.start, 0) * step
  const output = new Float32Array(size * 2)
  const edge = step * 5
  let start = 0
  for (const r of intervals) {
    const n = (r.end - r.start) * step
    for (let j = -edge; j < n + edge; j++) {
      const dest = start + j
      const source = r.start * step + j
      if (dest < 0 || dest >= size || source < 0 || source >= frames) continue
      const phase = Math.min(1, (Math.min(j, n - j) + edge) / (edge * 2))
      const gain = Math.sin(phase * Math.PI * .5) * ease(dest / edge)
      output[dest * 2] += field[source * 2] * gain
      output[dest * 2 + 1] += field[source * 2 + 1] * gain
    }
    start += n
  }
  return output
}

export function mix(path, intervals) {
  const stereo = new Float32Array(frames * 2)
  const hit = contact('drive', drive)
  const tap = contact('putt', putt)
  const cup = tap + roll
  function lay(src, into, from, duration, gain, attack, release, pan = 0, bound = 0) {
    const at = Math.round(hz * into), first = Math.round(hz * from)
    const count = Math.round(hz * duration)
    const keys = typeof gain === 'number' ? [[0, gain]] : gain
    const curve = keys.map(([t, db]) => [t, amplitude(db)])
    const l = Math.sqrt(1 - pan), r = Math.sqrt(1 + pan)
    let k = 0
    if (first < 0 || (first + count) * 2 > src.length) throw Error('Sound cue outside recording at ' + into)
    for (let i = 0; i < count; i++) {
      const t = i / hz
      if (at + i < 0 || at + i >= frames) continue
      while (k + 1 < curve.length && t > curve[k + 1][0]) k++
      const a = curve[k], b = curve[k + 1]
      const g = b ? a[1] + (b[1] - a[1]) * ease((t - a[0]) / (b[0] - a[0])) : a[1]
      const vol = g * ease(t / attack) * ease((duration - t) / release)
      const p = (first + i) * 2, dest = (at + i) * 2
      const gain = bound ? vol / (1 + Math.max(Math.abs(src[p]), Math.abs(src[p + 1])) / bound) : vol
      stereo[dest] += src[p] * gain * l
      stereo[dest + 1] += src[p + 1] * gain * r
    }
  }

  // One long bird take keeps the same valley audible even in the quiet
  // before each stroke. Leaf and water perspectives lead the picture cuts.
  lay(sound('clearing', 555, 11700), 0, 10.8, seconds,
    [[0, 33], [5, 40], [8, 36], [12, 33], [17, 41], [23, 36], [31, 40], [39, 36], [45, 40], [49, 35], [55, 40]], 1.5, 1.55)
  const birds = sound('morning', 145, 13000)
  lay(birds, 1.1, .5, 27, [[0, 26], [5, 35], [7.3, 30], [11, 33], [17, 27], [22, 33]], 3.1, 3, -.07)
  lay(birds, cut.six, 11.7, 25.1, [[0, 28], [4, 33], [8, 31], [12, 32], [14.7, 25], [19, 35]], 3.8, 1.72, .18)
  const air = sound('air', 82, 4550)
  lay(air, 0, 13.6, 22, [[0, 39], [3.5, 36], [6.5, 29], [hit, 23], [hit + .75, 38], [12, 31], [18, 25]], .68, 4)
  lay(air, cut.bridge - 2, 17, 20.8, [[0, 23], [6, 33], [9, 26], [13, 31], [17, 34], [20, 26]], 2.6, 2)
  lay(air, cut.eight - 1.3, 15, seconds - cut.eight + 1.3,
    [[0, 30], [4.5, 28], [8, 35], [10.8, 22], [13.5, 23], [17, 30], [20, 34]], 2, 1.74)
  const grove = sound('grove', 108, 7700)
  lay(grove, 0, 1.2, 29.2, [[0, 26], [5, 30], [8, 24], [14, 28], [19, 24], [26, 27]], 1, 2.4, .11)
  lay(grove, 26, 4.1, 31.3, [[0, 26], [4, 30], [10, 26], [15, 28], [19, 28], [21, 23], [25, 25], [28, 30]], 2.1, 1.55, -.08)
  const creek = sound('creek', 66, 12200)
  lay(creek, cut.creek - 3.1, 2.8, 12.7, [[0, 11], [3.2, 23], [5.5, 25], [7, 20], [10, 13]], 2.7, 3, .06)
  lay(creek, cut.bags - 1.4, 15.52, 6.7, 17, 2, 2.7, .26)
  lay(creek, cut.terrace, .6, 7.2, 14, 2.8, 1.81, .05)
  lay(sound('sward', 100, 10100), cut.wildflowers - .4, .05, 3.6, 25, .46, .8, -.14, .009)
  const leaves = sound('fronds', 130, 9000)
  lay(leaves, cut.bags - .3, 0, 3.63, 13, .62, .84, -.28, .023)
  lay(leaves, cut.drive - .96, 1.65, 2.1, 14, .48, .53, .32, .023)

  // The swish runs into the sharp transient. Two early reflections come
  // back from opposite sides of the tee, well below the dry club sound.
  const golf = sound('golf', 52, 15600)
  lay(golf, hit - sweep.lead, sweep.swish, sweep.duration, sweep.swishDb, sweep.attack, sweep.release, -.14)
  lay(golf, hit - .155, sweep.contact - .155, 1.65, -1, .02, .35)
  lay(golf, hit - .054, sweep.contact - .15, .71, -20, .09, .39, -.72)
  lay(golf, hit - .019, sweep.contact - .15, .77, -24, .09, .42, .65)
  lay(golf, tap - .365, 9.4, 1.13, 8.2, .05, .28, -.15)
  lay(golf, cup - .325, 11.3, 1.67, 7.2, .035, .46, .11)
  const bytes = Buffer.from((intervals ? splice(stereo, intervals) : stereo).buffer)
  ffmpeg(['-f', 'f32le', '-ar', '48000', '-ac', '2', '-i', '-',
    '-af', 'volume=3dB,alimiter=limit=0.714:attack=5:release=105:level=0:latency=1',
    '-sample_fmt', 's16', '-c:a', 'flac', '-y', path], bytes)
  console.log('Stereo', bytes.length / (hz * 8), 'seconds')
}
