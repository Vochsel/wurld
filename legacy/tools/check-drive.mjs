// Predict the ball's position from the same survey and lens, then check
// that the encoded frames actually have a bright ball at those pixels.
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { PerspectiveCamera, Vector3 } from 'three'
import { unpackSurvey } from '../src/engine/geo.js'
import { gradeTerrain } from '../src/engine/ground.js'
import { radius } from '../src/engine/ball.js'
import { direct } from '../worlds/teven/film.js'
import { plan } from '../worlds/teven/recipe.js'

function track({ edit, fps, video: { width, height } }) {
  const index = edit.findIndex(
    (s, i) => s.key === 'drive' && edit[i + 1]?.key === 'first' && edit[i + 1].turf,
  )
  if (index < 0) throw new Error('Expected the Teven drive and its continuous ball flight')
  const pair = edit.slice(index, index + 2).map((s) => ({ ...s, seconds: s.frames / fps }))
  const [drive] = pair
  const source = (ext) => readFileSync(new URL('../public/worlds/teven/geo.' + ext, import.meta.url))
  const survey = unpackSurvey(JSON.parse(source('json')), Uint8Array.from(source('bin')).buffer)
  const course = plan(survey)
  direct({ plan: course, floor: gradeTerrain(survey, course).surface.height, settings: {}, crowd: {} }, pair)
  const camera = new PerspectiveCamera(42, width / height, 0.01, 2000)
  const points = []
  for (const take of pair) {
    for (let i = 0; i < take.frames; i++) {
      // Aim near the middle of the exposure. The driver uses a shorter
      // shutter than the flight. Ignore the frame containing contact.
      const frame = take.start + i
      if (frame <= drive.start + drive.impact * fps) continue
      const t = (i + (take === drive ? 0.14 : 0.21)) / fps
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
  return points
}

// A moving crop lets FFmpeg decode the entire shot once, without saving
// thousands of full-sized images. Even offsets preserve YUV alignment.
function crops(file, points, size, { fps }) {
  const dir = mkdtempSync(join(tmpdir(), 'wurld-drive-'))
  try {
    const commands = points.map(({ x, y }, i) => {
      const left = 2 * Math.round((x - size / 2) / 2),
        top = 2 * Math.round((y - size / 2) / 2)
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
        String((points[0].frame - 0.05) / fps),
        '-i',
        resolve(file),
        '-vf',
        'sendcmd=f=path.txt,crop@ball=' + size + ':' + size + ':0:0,format=gray',
        '-an',
        '-frames:v',
        String(points.length),
        '-fps_mode',
        'passthrough',
        '-f',
        'rawvideo',
        '-',
      ],
      { cwd: dir, maxBuffer: points.length * size * size + 4096 },
    )
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
}

// Compare the inner disc to the surrounding annulus. Leave a margin for
// antialiasing, motion blur and the shadow on the underside of the ball.
export function contrast(pixels, size, { cx, cy, r }) {
  let inside = 0,
    outside = 0,
    n = 0,
    m = 0
  for (let i = 0; i < pixels.length; i++) {
    const x = (i % size) + 0.5 - cx,
      y = Math.floor(i / size) + 0.5 - cy
    const d2 = (x * x + y * y) / (r * r)
    if (d2 < 0.7 ** 2) {
      inside += pixels[i]
      n++
    }
    if (d2 > 1.37 ** 2 && d2 < 2.02 ** 2) {
      outside += pixels[i]
      m++
    }
  }
  if (!n || !m) throw new Error('Too few pixels to resolve the ball. Check at full resolution.')
  return inside / n - outside / m
}

export function checkDrive(file, movie) {
  const points = track(movie)
  const radii = points.map((p) => p.r)
  const size = 2 * Math.ceil(2.2 * Math.max(...radii) + 2),
    area = size * size
  const pixels = crops(file, points, size, movie)
  if (pixels.length !== points.length * area) throw new Error('Could not decode the entire first drive')
  const levels = points.map((p, i) => contrast(pixels.subarray(i * area, (i + 1) * area), size, p))
  const worst = Math.min(...levels)
  const where = points[levels.indexOf(worst)].frame / movie.fps
  console.log(
    'First drive,',
    points.length,
    'frames after impact, minimum projected diameter',
    (2 * Math.min(...radii)).toFixed(1),
    'px, lowest ball contrast',
    worst.toFixed(1) + '/255 at',
    where.toFixed(3) + ' s',
  )
  if (worst < 18) throw new Error('Inspect the ball at ' + where.toFixed(3) + ' s')
}
