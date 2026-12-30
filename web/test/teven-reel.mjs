// The edit can be checked without WebGPU, an encoder or media on disk.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { inflateSync } from 'node:zlib'
import { makeExposure, unpack } from '../scripts/teven-exposure.mjs'
import { drive, filmPath, animateGolfBalls, fps, frameSamples, preRoll, putt, roll, sample, shortCut, shots, shutter, totalFrames } from '../scripts/teven-edit.mjs'

// Distinguish R from B, keep alpha and skip row padding on a 32px multiple.
for (const width of [32, 64]) {
  const image = { width, height: 2, data: new Uint8ClampedArray(width * 8) }
  const src = new Uint8Array(512).fill(71)
  src.set([41, 23, 7, 255], 0)
  src.set([14, 35, 82, 222], 256 + width * 4 - 4)
  unpack(src, 256, image, 'bgra8unorm')
  assert.deepEqual([...image.data.slice(0, 4)], [7, 23, 41, 255])
  assert.deepEqual([...image.data.slice(-4)], [82, 35, 14, 222])
  unpack(src, 256, image, 'rgba8unorm')
  assert.deepEqual([...image.data.slice(-4)], [14, 35, 82, 222])
}

// Half a frame of white contributes half of the emitted light. Reversing
// sample order, changing the exposure count or fading cannot leak history.
const integrate = makeExposure(1)
const pixel = v => new Uint8ClampedArray([v, 128, 255 - v, 255])
for (const v of [0, 255]) {
  assert.equal(integrate(pixel(v), 0, 2), undefined)
  assert.deepEqual([...integrate(pixel(255 - v), 1, 2)], [188, 128, 188, 255])
}
assert.deepEqual([...integrate(pixel(255), 0, 1, .5)], [128, 64, 0, 255])
for (let v = 0; v <= 255; v++) {
  for (let i = 0; i < 6; i++) integrate(pixel(v), i, 7)
  assert.deepEqual(integrate(pixel(v), 6, 7), pixel(v))
}

const read = file => readFileSync(new URL('../../library/places/teven/' + file, import.meta.url))
const { nodes } = JSON.parse(read('place.json'))
const flight = nodes.ball_drive.params
const raw = read('survey/terrain.bin')
const grid = inflateSync(raw.subarray(12))
const side = raw.readUInt32LE(4)
assert.equal(raw.subarray(0, 4).toString(), 'WGD1')
assert.equal(side, raw.readFloatLE(8))
// WGD1 stores a float height field followed by one byte per cell per mask.
function ground(x, z, layer = -1) {
  const u = x + (side - 1) / 2, v = z + (side - 1) / 2
  const col = Math.floor(u), row = Math.floor(v), a = u - col, b = v - row
  const h = (i, j) => {
    const k = (row + j) * side + col + i
    return layer < 0 ? grid.readFloatLE(4 * k) : grid[(4 + layer) * side * side + k] / 255
  }
  return (1 - b) * ((1 - a) * h(0, 0) + a * h(1, 0)) + b * ((1 - a) * h(0, 1) + a * h(1, 1))
}

const seen = new Set()
let frames = 0
for (const shot of shots) {
  assert.match(shot.id, /^[a-z0-9-]+$/)
  assert(shot.title && !/[\\;#=\r\n]/.test(shot.title))
  assert(!seen.has(shot.id))
  seen.add(shot.id)
  const warm = preRoll(shot, flight)
  assert.equal(warm.length, 6)
  for (const [i, pose] of warm.entries()) {
    const [x, y, z] = pose.camera.position
    assert(y > ground(x, z) + .12 && pose.actor >= 0)
    if (i) assert(pose.time > warm[i - 1].time && pose.actor > warm[i - 1].actor)
  }
  assert(warm.at(-1).time < sample(shot, -.25, flight).time)
  const path = filmPath(shot, flight)
  assert.deepEqual(path[0], sample(shot, -2.25, flight).camera)
  assert.deepEqual(path.at(-1), sample(shot, shot.frames, flight).camera)
  assert.equal(shot.offset, frames)
  assert(Number.isInteger(shot.frames) && shot.frames > 0)
  for (let i = 0; i < shot.frames; i++) {
    const { count, width } = shutter(shot, i, 2)
    assert(Number.isInteger(count) && count >= 3 && width > 0 && width <= 1)
    assert.equal(shutter(shot, i, 32).count, 32)
    const times = frameSamples(shot, i, flight, 2).map(pose => pose.time)
    assert.equal(times.length, count)
    assert(times.every((v, j) => !j || times[j - 1] < v))
    assert(Math.abs((times[0] + times.at(-1)) * .5 - sample(shot, i, flight).time) < 1e-8)
    for (const bound of [-.5, .5]) {
      const pose = sample(shot, i + width * bound, flight)
      const { position, target, fov, focus } = pose.camera
      assert([...position, ...target, fov, focus, pose.actor, pose.time].every(Number.isFinite))
      const [x, y, z] = position
      assert(y > ground(x, z) + .12, shot.id + ' intersects the survey at ' + i)
      assert(Math.hypot(...position.map((v, j) => v - target[j])) > .1)
      assert(pose.actor >= 0)
      if (shot.id === 'nine') {
        // Keep the camera on the green side of the surveyed power span
        // with at least 5 m between the path and its centreline.
        const spanX = 97.29 - 6.45, spanZ = 159 - 13.6282
        const clearance = ((z - 13.6282) * spanX - (x - 6.45) * spanZ) / Math.hypot(spanX, spanZ)
        assert(clearance > 5)
      }
    }
    frames++
  }
}
assert.equal(totalFrames, frames)
const shot = name => shots.find(s => s.id === name)
const short = shortCut()
let kept = 0, end = -1
for (const r of short) {
  assert(Number.isInteger(r.start) && Number.isInteger(r.end))
  assert(r.start >= 0 && r.end <= frames && r.start > end && r.end > r.start)
  kept += r.end - r.start
  end = r.end
}
assert.equal(kept, 30 * fps)
assert.equal(short[0].start, shot('drive').offset + 6)
assert.equal(end, frames)
for (const [before, impact, after] of [['drive', drive, 'one'], ['putt', putt, 'pin']]) {
  const a = shot(before), b = shot(after)
  const frame = Math.round((impact - a.start) * fps)
  assert(frame > 0 && frame < a.frames)
  assert(Math.abs(sample(a, frame, flight).actor - impact) <= .5 / fps)
  assert.equal(a.offset + a.frames, b.offset)
  // Keep both sides of the action in one interval so ambience splices
  // cannot cross the stroke, the launch or the drop into the cup.
  const finish = before === 'putt' ? Math.ceil(roll * fps) : fps
  assert(short.some(r => r.start < a.offset + frame - 5 && r.end > a.offset + frame + finish + 5))
  assert(Math.abs(sample(a, a.frames, flight).actor - sample(b, 0, flight).actor) < 1e-7)
}
assert(shot('pin').start + shot('pin').frames / fps > putt + roll)
assert(shutter(shot('drive'), (drive - shot('drive').start) * fps, 2).count > 8)
assert(shutter(shot('seven'), 20, 2).count >= 10)
assert(shutter(shot('one'), 0, 2).count > shutter(shot('one'), 80, 2).count)
assert(shutter(shot('wildflowers'), 0, 2).count < shutter(shot('wildflowers'), 78, 2).count)
const asset = readFileSync(new URL('../../library/assets/golf/flag.json', import.meta.url), 'utf8')
const { nodes: flag } = JSON.parse(asset)
const opening = nodes.cup_mouth.params.radius
const ball = nodes.ball.params.radius
assert.equal(flag.cup0.params.inner_radius, opening)
assert.equal(nodes.flag_breeze.params.scale, undefined)
assert(flag.ferrule0.params.to[1] < 0)
animateGolfBalls(nodes)
assert.equal(nodes.reel_lie.inputs.points, 'ball_roll')
assert.equal(nodes.ball_green.inputs.points, 'ball_wait')
assert.deepEqual(nodes.ball_feet.inputs.in.map(key => nodes[key].inputs.in), ['ball_green', 'reel_drop', 'ball_tee'])
assert.deepEqual(nodes.balls.inputs.geometry, ['ball_paint', 'reel_roll', 'reel_flight'])
if (process.argv.includes('--wasm')) {
  // Cook the actual expression on a flat reference plane. Run at 240 Hz
  // to catch a contact that falls between two encoded pictures.
  const { default: init, Session } = await import('../src/engine/pkg/wurld.js')
  await init({ module_or_path: readFileSync(new URL('../src/engine/pkg/wurld_bg.wasm', import.meta.url)) })
  const engine = new Session()
  engine.addAsset(asset)
  const { ball_at, ball_roll, reel_drop, cup_mouth, cup_shade, flag_in_cup, flag_breeze } = nodes
  engine.setGraph(JSON.stringify({ wurld: 1, output: 'reel_drop', nodes: {
    ball_at, ball_roll, reel_drop: { ...reel_drop, inputs: { in: 'ball_roll' } },
    cup_mouth, cup_shade, flag: nodes.flag, flag_in_cup, flag_breeze,
    ball: nodes.ball, ball_pits: nodes.ball_pits, ball_normals: nodes.ball_normals, ball_paint: nodes.ball_paint,
    reel_roll: nodes.reel_roll, reel_flight: nodes.reel_flight,
  } }))
  const cook = (name, time) => {
    const result = JSON.parse(engine.cookOpen(time * 240, 240, 0, name))
    assert(result.ok, JSON.stringify(result.error))
    return engine.exportObj()
  }
  assert(cook('flag_breeze', 0).includes('\nf '))
  for (const name of ['reel_roll', 'reel_flight']) {
    const points = cook(name, 2).split('\n').filter(s => s.startsWith('v '))
    const radii = points.map(row => Math.hypot(...row.split(' ').slice(1, 4).map(Number)))
    assert(Math.max(...radii) <= ball + 1e-5)
    const depth = ball - Math.min(...radii)
    assert(depth > .00017 && depth < .00021)
  }
  const [px, pz] = nodes.pins.params.points.split(',').at(-1).trim().split(' ').map(Number)
  let last = Infinity, depth = 0
  for (let i = 0; i <= roll * 240; i++) {
    const obj = cook('reel_drop', putt + i / 240)
    const [x, y, z] = obj.split('\n').find(s => s.startsWith('v ')).split(' ').slice(1).map(Number)
    const radius = Math.hypot(x - px, z - pz)
    assert(radius <= last + 1e-5 && -y >= depth - 1e-5)
    assert(radius - ball > Math.max(flag.stick0.params.radius, flag.ferrule0.params.radius))
    if (y < 0) {
      const height = Math.max(0, ball + y)
      assert(radius + Math.sqrt(ball * ball - height * height) < opening + 1e-5)
    }
    last = radius
    depth = -y
  }
  assert(Math.abs(depth - .118) < 1e-5)

  // Sample the actual roots. A transferred mask can cross a narrow path
  // even when the source vertices all sit in the rough.
  const margin = {}
  function include(key) {
    if (margin[key]) return
    const node = margin[key] = nodes[key]
    for (const input of Object.values(node.inputs || {}).flat()) include(input)
  }
  include('cover_blooms')
  engine.addData('places/teven/survey/terrain.bin', raw)
  engine.setGraph(JSON.stringify({ wurld: 1, nodes: margin, output: 'cover_blooms' }))
  const roots = cook('bloom_points', 0).split('\n').filter(v => v.startsWith('v '))
  const [cx, , cz] = sample(shot('wildflowers'), 0, flight).camera.position
  let near = 0
  for (const point of roots) {
    const [x, , z] = point.split(' ').slice(1).map(Number)
    if (Math.hypot(x - cx, z - cz) < 4) near++
    // Skip the semi-rough. Test the fairway and every mask from road to bed.
    for (const i of [0, 2, 3, 4, 5, 6, 7, 8, 9, 10]) assert(ground(x, z, i) < .5, point)
  }
  assert(near > 5)
  engine.free()
}

console.log(shots.length, 'shots,', totalFrames, 'frames and', kept, 'in the short, clear of the ground with continuous play through both strikes')
