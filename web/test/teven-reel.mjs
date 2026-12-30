// The edit can be checked without WebGPU, an encoder or media on disk.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { inflateSync } from 'node:zlib'
import { drive, finishPutt, fps, putt, roll, sample, shortCut, shots, shutter, totalFrames } from '../scripts/teven-edit.mjs'

const read = file => readFileSync(new URL('../../library/places/teven/' + file, import.meta.url))
const { nodes } = JSON.parse(read('place.json'))
const flight = nodes.ball_drive.params
const raw = read('survey/terrain.bin')
const grid = inflateSync(raw.subarray(12))
const side = raw.readUInt32LE(4)
assert.equal(raw.subarray(0, 4).toString(), 'WGD1')
assert.equal(side, raw.readFloatLE(8))
function ground(x, z) {
  const u = x + (side - 1) / 2, v = z + (side - 1) / 2
  const col = Math.floor(u), row = Math.floor(v), a = u - col, b = v - row
  const h = (i, j) => grid.readFloatLE(4 * ((row + j) * side + col + i))
  return (1 - b) * ((1 - a) * h(0, 0) + a * h(1, 0)) + b * ((1 - a) * h(0, 1) + a * h(1, 1))
}

const seen = new Set()
let frames = 0
for (const shot of shots) {
  assert.match(shot.id, /^[a-z0-9-]+$/)
  assert(!seen.has(shot.id))
  seen.add(shot.id)
  assert.equal(shot.offset, frames)
  assert(Number.isInteger(shot.frames) && shot.frames > 0)
  for (let i = 0; i < shot.frames; i++) {
    const { count, width } = shutter(shot, i, 2)
    assert(count >= 2 && width > 0 && width <= 1)
    for (const bound of [-.5, .5]) {
      const pose = sample(shot, i + width * bound, flight)
      const { position, target, fov, focus } = pose.camera
      assert([...position, ...target, fov, focus, pose.actor, pose.time].every(Number.isFinite))
      const [x, y, z] = position
      assert(y > ground(x, z) + .12, shot.id + ' intersects the survey at ' + i)
      assert(Math.hypot(...position.map((v, j) => v - target[j])) > .1)
      assert(pose.actor >= 0)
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
finishPutt(nodes)
assert.equal(nodes.reel_lie.inputs.points, 'ball_roll')
assert.equal(nodes.ball_green.inputs.points, 'ball_wait')
assert.deepEqual(nodes.ball_feet.inputs.in, ['ball_tee', 'ball_green', 'reel_drop'])
console.log(shots.length, 'shots,', totalFrames, 'frames and', kept, 'in the short, clear of the ground with continuous play through both strikes')
