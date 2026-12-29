import test from 'node:test'
import assert from 'node:assert/strict'
import { PerspectiveCamera, Vector3 } from 'three'
import { soundField, sheltered, streamSound, locate, listenAlong } from '../src/engine/listener.js'
import { weatherAt } from '../src/engine/conditions.js'
import { driveSwish, loop } from '../src/viewer/listen.js'
import drive from '../sound/drive.json' with { type: 'json' }
import { landscape } from '../src/engine/survey.js'
import { footstepPhase, leftMidstance } from '../src/kit/life/stride.js'

const camera = (x, y, z) => ({ position: { x, y, z }, matrixWorld: { elements: [1, 0, 0] } })

test('the driver swish peaks just before the crack at both browser sample rates', () => {
  assert(drive.swish + drive.duration < drive.contact - drive.lead)
  for (const hz of [44100, 48000]) {
    const channels = [1, -1].map((sign) => {
      const samples = new Float32Array(hz * 3)
      samples[Math.round(1.61 * hz)] = 0.1 * sign
      samples[Math.round(drive.contact * hz)] = 0.7 * sign
      return samples
    })
    driveSwish({ sampleRate: hz, numberOfChannels: 2, getChannelData: (i) => channels[i] })
    for (const [i, channel] of channels.entries()) {
      const strike = Math.round(drive.contact * hz)
      const peak = channel.findIndex((x) => Math.abs(x) > 0.2)
      assert(Math.abs((strike - peak) / hz - 0.051) < 2 / hz)
      assert.equal(Math.sign(channel[peak]), i ? -1 : 1)
      assert.equal(channel[strike], Math.fround(i ? -0.7 : 0.7))
    }
  }
})

const creek = {
  l: [
    [-4, -4],
    [-4, 0],
    [-4, 4],
  ],
  w: 2,
  v: [1, 0.95, 0.93],
}

test('a custom film replays both sides of an unsheltered creek and a passing shower', () => {
  const cam = new PerspectiveCamera()
  cam.position.set(4, 1.2, -8)
  const W = { cam, plan: landscape(), ground: { height: () => 0, creeks: [creek] } }
  assert.deepEqual(W.plan.roofs, [])
  const shot = {
    seconds: 42,
    weather: 'passing',
    hour: 10,
    clock: 0,
    frame: (t) => ({ eye: new Vector3(t * 16 - 12, 1.7, 1), aim: new Vector3(t * 16 - 12, 1.6, -2) }),
  }
  const path = listenAlong(W, shot, 42)
  assert.equal(path.length, 211)
  assert(path[0].pan > 0 && path.at(-1).pan < 0)
  assert(!path[0].rain && path.at(-1).rain > 0.8)
  assert(path[105].creek > path[0].creek && path[105].creek > path.at(-1).creek)
  assert.deepEqual(path, listenAlong(W, shot, 42))
  assert.deepEqual(cam.position.toArray(), [4, 1.2, -8])
})

test('the offline listener places each heel strike between samples and on its side of the path', () => {
  const W = {
    cam: new PerspectiveCamera(),
    plan: landscape(),
    ground: { height: () => 0, creeks: [] },
    crowd: {
      walkAt(time, hole) {
        assert.equal(hole, 6)
        return [false, true].map((female, i) => {
          const steps = 2 * (time - 3) - (i ? 0.25 : 0.4)
          const radians = (steps + 2 * (leftMidstance(female) - 0.224)) * Math.PI
          return { x: i ? 2 : -2, z: -5, phase: footstepPhase(radians, female) }
        })
      },
    },
  }
  const shot = {
    key: 'walk',
    seconds: 1,
    simTime: 3,
    hour: 9,
    weather: 'clear',
    frame: () => ({ eye: new Vector3(0, 1, 0), aim: new Vector3(0, 1, -1) }),
  }
  const field = listenAlong(W, shot, shot.seconds)
  const events = field.flatMap((q) => q.steps)
  assert.equal(events.length, 4)
  for (const id of [0, 1]) {
    const steps = events.filter((event) => event.id === id)
    assert.deepEqual(
      steps.map((e) => e.t),
      id ? [0.125, 0.625] : [0.2, 0.7],
    )
    assert.deepEqual(
      steps.map((e) => e.step),
      [0, 1],
    )
    assert(steps.every((e) => (id ? e.pan > 0 : e.pan < 0) && Math.abs(e.range - Math.sqrt(30)) < 0.001))
  }
})

test('stream, club and footsteps pan with the listener and recede with height', () => {
  const cam = camera(0, 1.6, 0)
  const west = streamSound(cam, [creek])
  assert(west.pan < -0.44 && west.level > 0.75)
  assert(locate(cam, 6, 1, 0).pan > 0.8)
  cam.matrixWorld.elements[0] = -1
  assert.equal(streamSound(cam, [creek]).pan, -west.pan)
  assert(locate(cam, 6, 1, 0).pan < -0.8)
  cam.position.y = 54
  assert.equal(streamSound(cam, [creek]).level, 0)
  assert.deepEqual(streamSound(cam, []), { level: 0, pan: 0 })
})

test('the sound field follows the shower, roof, daytime and orbit transitions', () => {
  const W = {
    cam: camera(0, 1.64, 1),
    conditions: weatherAt('passing', 0),
    hour: 7.25,
    plan: { roofs: [] },
    ground: { height: () => 0, creeks: [creek] },
  }
  const dawn = soundField(W)
  assert(dawn.beds.morning > 0.9 && !dawn.beds.rain)
  W.cam.position.y = 310
  const clouds = soundField(W)
  assert.equal(clouds.beds.morning, 0)
  assert(clouds.beds.air > dawn.beds.air)
  W.cam.position.y = 1.64
  W.conditions = weatherAt('passing', 43)
  const downpour = soundField(W)
  assert(downpour.beds.rain > 0.8 && downpour.beds.morning < dawn.beds.morning * 0.5)
  W.plan.roofs = [{ x: 0, z: 0, y: 4.5, a: Math.PI / 2, bounds: [-3, -0.7, 3, 0.7] }]
  assert(sheltered(W.cam.position, W.plan.roofs))
  assert(!sheltered({ x: 2, y: 3, z: 0 }, W.plan.roofs))
  assert(!sheltered({ x: 0, y: 6, z: 0 }, W.plan.roofs))
  assert(soundField(W).cutoff < 3000)
  W.conditions = weatherAt('clear', 120)
  W.hour = 18
  assert(soundField(W).beds.evening > 0.8)
  assert.equal(soundField(W, 1).level, 0)
  for (const v of Object.values(soundField(W).beds)) assert(Number.isFinite(v) && v >= 0)
})

test('each stereo loop joins adjacent samples at its seam', () => {
  const createBuffer = (channels, n, sampleRate) => {
    const data = Array.from({ length: channels }, () => new Float32Array(n))
    return { sampleRate, numberOfChannels: channels, length: n, getChannelData: (i) => data[i] }
  }
  const raw = createBuffer(2, 240, 20)
  for (const sign of [1, -1]) {
    const x = raw.getChannelData(sign > 0 ? 0 : 1)
    for (let j = 0; j < x.length; j++) x[j] = sign * j
  }
  const track = loop({ createBuffer }, raw, 1, 11, 2)
  assert.equal(track.length, 160)
  for (const i of [0, 1]) {
    const x = track.getChannelData(i)
    assert.equal(Math.abs(x[0] - x.at(-1)), 1)
  }
})
