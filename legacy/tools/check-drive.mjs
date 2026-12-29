// Predict the ball's position from the same survey and lens, then check
// that the encoded frames actually show the ball at those pixels.
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { PerspectiveCamera, Vector3 } from 'three'
import { unpackSurvey } from '../src/engine/geo.js'
import { gradeTerrain } from '../src/engine/ground.js'
import { radius } from '../src/engine/ball.js'
import { planFilm } from '../src/engine/film.js'
import { pitchDistance } from '../worlds/teven/film.js'
import { views } from '../worlds/teven/views.js'
import { exposure, tour } from './tour.mjs'
import { plan } from '../worlds/teven/recipe.js'

// Grade the survey once if both flights are being checked.
let world
function teven() {
  if (world) return world
  const source = (ext) => readFileSync(new URL('../public/worlds/teven/geo.' + ext, import.meta.url))
  const survey = unpackSurvey(JSON.parse(source('json')), Uint8Array.from(source('bin')).buffer)
  const course = plan(survey)
  world = {
    id: 'teven',
    plan: course,
    floor: gradeTerrain(survey, course).surface.height,
    settings: { people: true, film: true },
    trees: { list: [] },
    crowd: { pitchDistance: (hole) => (hole === 8 ? pitchDistance : null) },
  }
  return world
}

function track({ edit, fps, video: { width, height } }, pitch) {
  const keys = pitch ? ['eighth', 'chip'] : ['drive', 'first']
  const index = edit.findIndex(
    (s, i) => s.key === keys[0] && edit[i + 1]?.key === keys[1] && edit[i + 1].turf,
  )
  if (index < 0) throw new Error('Expected the Teven sequence ' + keys.join(' '))
  const pair = edit.slice(index, index + 2)
  const strike = pair[pitch ? 1 : 0]
  if (!Number.isFinite(strike.impact) || strike.impact < 0 || strike.impact * fps >= strike.frames)
    throw new Error('Missing or invalid impact time for ' + strike.key)
  const impact = strike.start + strike.impact * fps
  const W = teven()
  // The outgoing lens continues through the dissolve. Include that
  // duration when fitting the path, but stop testing at the cut.
  const shots = {}
  for (const s of pair) {
    shots[s.key] = { ...tour[s.key], clock: s.clock, seconds: (s.frames + s.blendOut) / fps }
  }
  const takes = planFilm(W, views(W), shots, keys, fps, new URLSearchParams())
  if (!takes[1].turf?.every((t, i) => Math.abs(pair[1].turf[i] - t) < 1e-5))
    throw new Error('Ball flight has changed since this movie was rendered')
  const camera = new PerspectiveCamera(42, width / height, 0.01, 2000)
  const points = []
  for (const [index, shot] of pair.entries()) {
    const take = takes[index]
    for (let i = 0; i < shot.frames; i++) {
      const frame = shot.start + i
      // The first tee is in view throughout the swing. The eighth
      // approach only gives us a clear view of the ball after launch.
      if (pitch && frame <= impact) continue
      const { steps, shutter } = exposure(shot, i)
      const t = (i + (shutter * (steps - 1)) / (2 * steps)) / fps
      const { eye, aim, fov, ball } = take.frame(t / take.seconds, t)
      camera.position.copy(eye)
      camera.fov = fov
      camera.updateProjectionMatrix()
      camera.lookAt(aim)
      camera.updateMatrixWorld()
      const p = new Vector3(ball.x, ball.y, ball.z).applyMatrix4(camera.matrixWorldInverse)
      const r = (radius * height * camera.projectionMatrix.elements[5]) / (-2 * p.z)
      p.applyMatrix4(camera.projectionMatrix)
      const x = ((p.x + 1) * width) / 2,
        y = ((1 - p.y) * height) / 2
      if (!(r > 0 && Math.min(x, y, width - x, height - y) > 2 * r))
        throw new Error('Ball outside frame ' + frame)
      points.push({ x, y, r, frame })
    }
  }
  return { points, impact }
}

// A moving crop lets FFmpeg decode the entire shot once, without saving
// thousands of full-sized images. Even offsets preserve YUV alignment.
function crops(file, points, size, { fps, video }, rgb) {
  const dir = mkdtempSync(join(tmpdir(), 'wurld-drive-'))
  try {
    const commands = points.map(({ x, y }, i) => {
      const offset = (centre, limit) =>
        Math.max(0, Math.min(limit - size, 2 * Math.round((centre - size / 2) / 2)))
      const left = offset(x, video.width),
        top = offset(y, video.height)
      points[i].cx = x - left
      points[i].cy = y - top
      return Math.max(0, (i - 0.2) / fps).toFixed(7) + ' crop@ball x ' + left + ', crop@ball y ' + top + ';'
    })
    writeFileSync(join(dir, 'path.txt'), commands.join('\n'))
    return execFileSync(
      'ffmpeg',
      [
        '-nostdin',
        '-v',
        'error',
        '-xerror',
        '-ss',
        String(Math.max(0, (points[0].frame - 0.05) / fps)),
        '-i',
        resolve(file),
        '-vf',
        'sendcmd=f=path.txt,crop@ball=' + size + ':' + size + ':0:0,format=' + (rgb ? 'rgb24' : 'gray'),
        '-an',
        '-frames:v',
        String(points.length),
        '-fps_mode',
        'passthrough',
        '-f',
        'rawvideo',
        '-',
      ],
      { cwd: dir, maxBuffer: points.length * size * size * (rgb ? 3 : 1) + 4096 },
    )
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

// Compare the inner disc to the surrounding annulus. Leave a margin for
// antialiasing, motion blur and the shadow on the underside of the ball.
export function contrast(pixels, size, { cx, cy, r }) {
  const channels = pixels.length / (size * size)
  if (channels !== 1 && channels !== 3) throw new Error('Expected a grey or RGB crop')
  const inside = Array(channels).fill(0),
    outside = Array(channels).fill(0)
  let n = 0,
    m = 0
  for (let i = 0; i < size * size; i++) {
    const x = (i % size) + 0.5 - cx,
      y = Math.floor(i / size) + 0.5 - cy
    const d2 = (x * x + y * y) / (r * r)
    if (d2 < 0.7 ** 2) {
      for (let c = 0; c < channels; c++) inside[c] += pixels[i * channels + c]
      n++
    }
    if (d2 > 1.37 ** 2 && d2 < 2.02 ** 2) {
      for (let c = 0; c < channels; c++) outside[c] += pixels[i * channels + c]
      m++
    }
  }
  if (!n || !m) throw new Error('Too few pixels to resolve the ball. Check at full resolution.')
  // The drive stays in front of dark foliage or grass. On the eighth
  // the ball can be darker than the sky or match the green's luminance.
  // Use the largest absolute channel difference for this shot.
  const delta = inside.map((sum, i) => sum / n - outside[i] / m)
  return channels === 1 ? delta[0] : Math.max(...delta.map(Math.abs))
}

// The stock mix places the loudest part of the strike at contact.
// Measure the decoded stereo samples, including any AAC encoder delay.
const hz = 48000
const halfWindow = hz / 10
export function strikeOffset(pcm, fps) {
  if (pcm.length !== 2 * halfWindow * 4) throw new Error('Incomplete impact audio')
  let peak = 0,
    sample = 0
  for (let i = 0; i < pcm.length; i += 2) {
    const level = Math.abs(pcm.readInt16LE(i))
    if (level > peak) {
      peak = level
      sample = Math.floor(i / 4)
    }
  }
  const dt = (sample - halfWindow) / hz
  if (!peak) throw new Error('Silent impact audio')
  if (Math.abs(dt) * fps > 0.5)
    throw new Error('Impact sound misses contact by ' + (dt * 1000).toFixed(2) + ' ms')
  return dt
}

function checkSound(file, time, fps, label) {
  const centre = Math.round(time * hz)
  const pcm = execFileSync('ffmpeg', [
    '-nostdin',
    '-v',
    'error',
    '-xerror',
    '-i',
    file,
    '-map',
    '0:a:0',
    '-af',
    'atrim=start_sample=' + (centre - halfWindow) + ':end_sample=' + (centre + halfWindow),
    '-f',
    's16le',
    '-',
  ])
  const offset = strikeOffset(pcm, fps)
  console.log(label + ' sound peak relative to impact', (offset * 1000).toFixed(2) + ' ms')
}

function checkFlight(file, movie, pitch) {
  const label = pitch ? 'Eighth pitch' : 'First drive'
  const { points, impact } = track(movie, pitch)
  const flight = points.findIndex((p) => p.frame > impact)
  if (flight < 0) throw new Error(label + ' ends before the ball takes flight')
  if (movie.audio) checkSound(file, impact / movie.fps, movie.fps, label)
  const radii = points.map((p) => p.r)
  const size = 2 * Math.ceil(2.2 * Math.max(...radii) + 2),
    area = size * size * (pitch ? 3 : 1)
  const pixels = crops(file, points, size, movie, pitch)
  if (pixels.length !== points.length * area) throw new Error('Incomplete sequence for ' + label)
  const levels = points.map((p, i) => contrast(pixels.subarray(i * area, (i + 1) * area), size, p))
  // Decode the contact exposure to keep the crop clock continuous.
  // It can show both the stationary ball and the beginning of flight.
  const report = (from, to, phase) => {
    if (from >= to) return
    const worst = Math.min(...levels.slice(from, to))
    const where = points[levels.indexOf(worst, from)].frame / movie.fps
    console.log(
      label + ',',
      to - from,
      phase + ', minimum projected diameter',
      (2 * Math.min(...radii.slice(from, to))).toFixed(1),
      'px, lowest ball contrast',
      worst.toFixed(1) + '/255 at',
      where.toFixed(3) + ' s',
    )
    if (worst < 18) throw new Error('Inspect the ball at ' + where.toFixed(3) + ' s')
  }
  if (!pitch) report(0, flight - 1, 'frames on the tee')
  report(flight, points.length, 'frames after impact')
}

export function checkDrive(file, movie) {
  checkFlight(file, movie, false)
}

export function checkPitch(file, movie) {
  checkFlight(file, movie, true)
}
