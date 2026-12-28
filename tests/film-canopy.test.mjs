import assert from 'node:assert/strict'
import { test } from 'node:test'
import { Group, PerspectiveCamera, Sphere, Vector3 } from 'three'
import { cameraSegments } from '../src/engine/film-path.js'
import { rocks } from '../src/engine/build.js'
import { canopyForTake, crownEnvelope } from '../src/engine/plants/culling.js'
import { closeLeaves } from '../src/engine/plants/foliage.js'
import { grow, HABIT } from '../src/engine/plants/grow.js'
import { horizon } from '../src/engine/plants/horizon.js'
import { tussocks } from '../src/engine/plants/tussocks.js'
import { waterplants } from '../src/engine/plants/waterplants.js'
import { shoreline } from '../src/engine/water/shore.js'

const pose = (x, y, z, fov = 45) => ({ eye: new Vector3(x, y, z), aim: new Vector3(0, 0.6, 0), fov })

test('a film rail includes the space between camera samples and tolerates a stationary pan', () => {
  const points = [pose(-2, 3, -1), pose(2, 3, -1, 16), pose(2, 3, -1)]
  const [flight, hold] = cameraSegments(points)
  assert.equal(flight.distanceSq(0, 3, -1), 0)
  assert.equal(flight.distanceSq(0, 2, 1), 5)
  assert.equal(flight.distanceSq(12, 3, -1), 100)
  assert.equal(hold.distanceSq(0, 3, -1), 4)
  assert.equal(hold.lens, flight.lens)
  assert(hold.lens > 7)
  assert.equal(cameraSegments(points.slice(0, 1))[0].distanceSq(-2, 3, -1), 0)
})

test('a crown keeps the finest mesh needed anywhere on either traverse of the take', () => {
  const kind = { r: 11, tall: 16, sphere: new Sphere(new Vector3(0, 8, 0), 11) }
  const stand = [10, 127, 590].map((z) => [0, 0, z, 16, 1, 1, 0.4, 0])
  const rail = [pose(-120, 5, 0), pose(120, 5, 0)]
  const settings = { near: 56, mid: 157, pixels: 224, height: 1440 }
  const nearby = (x, z, d) => stand.filter((t) => Math.hypot(x - t[0], z - t[2]) <= d)
  const choose = (poses) => canopyForTake(poses, nearby, [kind], settings)
  const take = choose(rail)
  assert.equal(take.get(stand[0]).full, true)
  assert.equal(take.get(stand[1]).full, false)
  assert(!take.has(stand[2]))
  assert.deepEqual(take, choose(rail.toReversed()))
  assert.equal(choose(rail.slice(0, 1)).get(stand[0]).full, false)
  assert.equal(choose([pose(0, 5, 0, 15)]).get(stand[1]).full, true)
})

test('a far crown is only removed if terrain hides it throughout the entire take', () => {
  const image = { width: 1, data: new Uint8Array(8).fill(255) }
  const skyline = horizon({
    uniforms: { uCanopy: { value: { image } } },
    horizonHeight: (x) => (x > 112 && x < 168 ? 62 : 0),
  })
  const kinds = [{ r: 13, mid: 11, tall: 20 }]
  const trees = [500, -500, 62].map((x) => [x, 0, 0, 20, 0, 1, 0.5, 0])
  const rail = [pose(0, 7, 0), pose(260, 7, 0)]
  function hidden(poses) {
    const mask = Uint8Array.of(0, 0, 1)
    skyline.prune(poses, trees, kinds, mask)
    return [...mask]
  }
  assert.deepEqual(hidden(rail.slice(0, 1)), [1, 0, 1])
  assert.deepEqual(hidden(rail), [0, 0, 1])
  assert.deepEqual(hidden(rail.toReversed()), [0, 0, 1])
  skyline.uniforms.uHorizon.value.dispose()
})

test('a film shoot replaces its own leaf print and restores that print in a reflection', () => {
  const group = new Group()
  const twigs = closeLeaves(group, { range: 5.5, budget: 64 })
  const full = grow('shrub')
  const kind = { full, tall: HABIT.shrub.tall, ...crownEnvelope(full, full) }
  const stand = [-0.9, 0.9].map((x) => [x, 0, 0, kind.tall, 0, 1, 0.3, 0])
  const poses = [pose(-1, 1, 1.4), pose(1, 1, 1.4)]
  const prepare = (rail) => {
    const lock = canopyForTake(rail, () => stand, [kind], { near: 56, mid: 157, pixels: 224, height: 1440 })
    twigs.prepareFilm(rail, lock, [kind], 16 / 9)
    return lock
  }
  const locked = prepare(poses)
  const pixels = twigs.settings.uLeafMask.value.image.data
  const n = full.userData.sprigs.length
  assert(twigs.drawn > 20 && twigs.drawn <= 64)
  assert.equal(pixels.filter(Boolean).length, twigs.drawn)
  for (const { shoots } of locked.values()) {
    assert(shoots > 0)
    assert(pixels.slice(shoots - 1, shoots - 1 + n).some(Boolean))
  }
  assert.notEqual(locked.get(stand[0]).shoots, locked.get(stand[1]).shoots)
  twigs.reflect(true)
  assert.equal(twigs.settings.uLeafRange.value, 0)
  assert(group.children.every((m) => !m.visible))
  twigs.reflect(false)
  assert.equal(
    group.children.reduce((sum, m) => sum + m.count, 0),
    twigs.drawn,
  )
  prepare([pose(200, 10, 300)])
  assert.equal(twigs.drawn, 0)
  assert.equal(twigs.settings.uLeafMask.value, null)
  full.dispose()
  group.children[0].material.dispose()
  for (const b of group.children) b.geometry.dispose()
})

test('rushes, water plants and stone keep the same model from a valley view into a close pass', () => {
  const clear = () => 2
  const ground = { height: () => -0.15, dist: { path: clear, road: clear, fairway: clear, green: clear } }
  const stone = rocks([[0, 0, 0, 0.8]])
  const rush = tussocks([[0, 0, 0, 0.59, 1, 0, '#ddedcc']])
  const bank = { userData: { batches: [] } }
  const sedge = waterplants(ground, bank, [], 23, [[0, 0, 0, 0.31]])
  const rail = [pose(0, 0.9, 360), pose(0, 0.9, 2)]
  const camera = new PerspectiveCamera(45, 16 / 9, 0.1, 500)
  function pick(group, { eye, aim }) {
    camera.position.copy(eye)
    camera.lookAt(aim)
    camera.updateMatrixWorld()
    group.userData.update(camera)
    return group.children.find((m) => m.visible)
  }
  for (const group of [stone, rush, sedge]) {
    const close = pick(group, rail[1])
    assert(close)
    assert.notEqual(pick(group, rail[0]), close)
    group.userData.prepareFilm(rail)
    for (const frame of rail) assert.equal(pick(group, frame), close)
    group.userData.prepareFilm([])
    assert.notEqual(pick(group, rail[0]), close)
  }
})

test('a filmed gravel shelf does not change its scatter as the camera crosses a tile boundary', () => {
  const stones = rocks(Array.from({ length: 25 }, (_, i) => [i - 12, 0.03, 0, 0.4, 0]))
  const { group, update } = shoreline({ height: () => 0 }, stones, 977)
  const rail = [pose(-8, 1, 0), pose(8, 1, 0)]
  group.userData.prepareFilm(rail)
  const camera = new PerspectiveCamera()
  const snapshot = ({ eye }) => {
    camera.position.copy(eye)
    update(camera)
    return group.children.map((m) => m.instanceMatrix.array.slice(0, m.count * 16))
  }
  const a = snapshot(rail[0])
  assert(a[0].length > 100)
  assert.deepEqual(snapshot(rail[1]), a)
  group.userData.prepareFilm([])
  assert.notDeepEqual(snapshot(rail[1]), a)
})
