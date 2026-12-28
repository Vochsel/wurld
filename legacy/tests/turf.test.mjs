import test from 'node:test'
import assert from 'node:assert/strict'
import * as THREE from 'three'
import { clippingField, impressions, mowingContours, sward } from '../src/engine/sward.js'
import { landscape } from '../src/engine/survey.js'
import { cupGeometry } from '../src/engine/build.js'
import { aggregateField } from '../src/engine/tiles.js'
import { groundFlora } from '../src/engine/plants/floor.js'
import survey from '../public/worlds/teven/geo.json' with { type: 'json' }

const area = (ring) =>
  Math.abs(
    ring.reduce((sum, [x, z], i) => {
      const [a, b] = ring[(i + 1) % ring.length]
      return sum + x * b - z * a
    }, 0),
  ) * 0.5
const total = (rings) => rings.reduce((n, ring) => n + area(ring), 0)

test('the mower crosses shared plot edges and preserves disconnected corners', () => {
  const plots = [
    [
      [0, 0],
      [1, 0],
      [1, 1],
      [1, 2],
      [0, 2],
      [0, 0],
    ],
    [
      [1, 0],
      [1, 1],
      [1, 2],
      [2, 2],
      [2, 0],
    ],
    [
      [2, 2],
      [3, 2],
      [3, 3],
      [2, 3],
    ],
  ]
  const original = structuredClone(plots)
  const fields = mowingContours(plots)
  assert.deepEqual(plots, original)
  assert.equal(fields.length, 2)
  assert.equal(total(fields), 5)
  const ambiguous = [...plots, plots[0]]
  assert.deepEqual(mowingContours(ambiguous), ambiguous)
  assert(fields.every((ring) => ring.every(([x, z]) => x !== 1 || z !== 1)))
  const actual = survey.features.filter((f) => f.t.golf === 'fairway').map((f) => f.l)
  const joined = mowingContours(actual)
  assert(joined.length < actual.length)
  assert(Math.abs(total(actual) - total(joined)) < 1e-6)
  const boundary = joined.flatMap((ring) =>
    ring.map((p, k) => [p, ring[(k + 1) % ring.length]].sort().join('|')),
  )
  assert.equal(new Set(boundary).size, boundary.length)
  assert(!boundary.includes('45.27,106.58|57.63,75.88'))
})

test('the signed mowing boundary excludes escaped stems from short turf', () => {
  const cam = { position: new THREE.Vector3(0, 0.26, 0) }
  const data = new Uint8Array(8).fill(255)
  const dist = new Proxy({}, { get: () => () => 4 })
  const ground = {
    height: () => 0,
    dist,
    mown: (x) => x,
    plan: landscape({ lawn: () => 1 }),
    uniforms: { uCanopy: { value: { image: { width: 1, data } } } },
  }
  const { group, update } = groundFlora(ground, 'smooth', 311)
  update(cam, 0.26)
  let stems = 0
  for (const mesh of group.children) {
    if (!Object.hasOwn(mesh.material.defines, 'W_LEAF')) continue
    const pos = mesh.geometry.attributes.position
    assert(pos.array.every(Number.isFinite))
    assert(mesh.geometry.index.array.every((i) => i < pos.count))
    const m = new THREE.Matrix4()
    for (let i = 0; i < mesh.count; i++) {
      mesh.getMatrixAt(i, m)
      assert(m.elements[12] > 0.16)
      assert(m.elements[13] < 0)
      stems++
    }
  }
  assert(stems > 32)
})

test('crushed stone retains brightness and relief without a tile seam', () => {
  const n = 256
  const a = aggregateField(n, 19)
  assert.deepEqual(a, aggregateField(n, 19))
  assert.notDeepEqual(a.subarray(0, 90), aggregateField(n, 23).subarray(0, 90))
  let m = 0,
    seam = 0,
    interior = 0
  const h = (i, j) => a[(j * n + i) * 4 + 3]
  for (let j = 0; j < n; j++) {
    seam += Math.abs(h(0, j) - h(n - 1, j)) + Math.abs(h(j, 0) - h(j, n - 1))
    for (let i = 0; i < n; i++) {
      m += h(i, j)
      if (i) interior += Math.abs(h(i, j) - h(i - 1, j))
    }
  }
  assert(m / (n * n) > 98 && m / (n * n) < 145)
  assert(interior / (n * (n - 1)) > 23)
  assert(seam / (2 * n) < (1.3 * interior) / (n * (n - 1)))
})

test('clippings have deterministic relief and seamless edges at a distance', () => {
  const n = 256,
    seed = 91
  const data = clippingField(n, seed)
  assert.equal(data.length, n * n * 4)
  assert.deepEqual(data, clippingField(n, seed))
  assert.notDeepEqual(data.subarray(0, 240), clippingField(n, seed + 1).subarray(0, 240))
  let seam = 0,
    interior = 0,
    red = 0,
    green = 0,
    blue = 0
  const h = (x, z) => data[(z * n + x) * 4 + 3]
  for (let j = 0; j < n; j++) {
    seam += Math.abs(h(0, j) - h(n - 1, j)) + Math.abs(h(j, 0) - h(j, n - 1))
    for (let i = 0; i < n; i++) {
      if (i) interior += Math.abs(h(i, j) - h(i - 1, j))
      const k = 4 * (j * n + i)
      red += data[k]
      green += data[k + 1]
      blue += data[k + 2]
    }
  }
  assert(green > red && red > blue)
  assert(interior / (n * (n - 1)) > 17)
  assert(seam / (n * 2) < (interior / (n * (n - 1))) * 1.33)
})

test('a cut hole has a sloping turf edge, recessed liner and level base', () => {
  const h = (x, z) => 7 + 0.047 * x + 0.018 * z
  const mesh = cupGeometry(0, 7, 0, h)
  const { position, normal, color } = mesh.attributes
  for (const a of [position, normal, color]) assert(a.array.every(Number.isFinite))
  assert(mesh.index.array.every((i) => i < position.count))
  const extent = Math.max(...Array.from({ length: position.count }, (_, i) => position.getY(i)))
  const base = Math.min(...Array.from({ length: position.count }, (_, i) => position.getY(i)))
  assert(extent > 0.002 && base < -0.1016)
  let wall = 0,
    lining = 0
  for (let i = 0; i < position.count; i++) {
    const x = position.getX(i),
      z = position.getZ(i),
      y = position.getY(i)
    if (Math.abs(y + 0.029) < 0.00001 && color.getX(i) > 0.45) lining++
    if (Math.abs(y + 0.02) < 0.002 && Math.abs(Math.hypot(x, z) - 0.054) < 0.0005) wall++
  }
  assert(wall > 32 && lining > 64)
  mesh.dispose()
})

test('stream moisture and sprinkler coverage stay fixed when footprints move and reset', () => {
  const n = 128
  const course = landscape({
    holes: [{ tee: [-132, 48], pin: [132, 48] }],
    creeks: [
      {
        l: [
          [-132, 0],
          [132, 0],
        ],
      },
    ],
  })
  const texture = sward(course, 317, n, true)
  const contacts = texture.image.data.subarray(12 * n * n)
  const read = (map, channel) => map.image.data.subarray(12 * n * n).filter((_, i) => i % 4 === channel)
  const stream = read(texture, 2)
  const irrigation = read(texture, 3)
  const at = (x, z) => Math.floor(n * (0.5 + z / 768)) * n + Math.floor(n * (0.5 + x / 768))
  assert(stream[at(0, 0)] > 249)
  assert(stream[at(0, 48)] > 70 && stream[at(0, 48)] < 180)
  assert.equal(stream[at(0, 96)], 0)
  assert(irrigation.some((v) => v > 140))
  assert.equal(irrigation[at(0, -32)], 0)
  // A second tee playing into the same green uses the existing sprinkler line.
  course.holes.push({ tee: [-72, 36], pin: [132, 49] })
  const repeat = sward(course, 317, n, true)
  const variant = sward(course, 18, n, true)
  assert.deepEqual(read(repeat, 3), irrigation)
  assert.notDeepEqual(read(variant, 3), irrigation)
  assert.deepEqual(read(variant, 2), stream)
  const track = impressions(texture)
  for (const x of [0, 0.5, 38]) {
    track.press(x, 0, 0.15, 0.32, 0.43, 0.9)
    track.update({ x, z: 0 }, x / 30)
    assert(contacts.some((v, i) => i % 4 < 2 && v > 164))
    assert.deepEqual(read(texture, 2), stream)
    assert.deepEqual(read(texture, 3), irrigation)
  }
  for (const map of [texture, repeat, variant]) map.dispose()
})

test('grass recovers in simulation time, survives a frozen frame and resets on a camera cut', () => {
  const n = 128,
    span = 4
  const map = sward(landscape(), 7, n, true)
  const field = impressions(map, span)
  const untouched = map.image.data.slice(0, 12 * n * n)
  const eye = { x: 0, z: 0 }
  const sample = (x = 0, z = 0) => {
    if (!field.origin.z) return [0, 0]
    const i = Math.floor((0.5 + (x - field.origin.x) / span) * n)
    const j = Math.floor((0.5 + (z - field.origin.y) / span) * n)
    const k = 12 * n * n + 4 * (j * n + i)
    return [map.image.data[k] - 128, map.image.data[k + 1] - 128]
  }
  const sole = () => field.press(0, 0, 0.127, 0.29, 0, 0.86)
  field.update(eye, 0)
  assert.deepEqual(sample(), [0, 0])
  sole()
  field.update(eye, 0.033)
  const first = sample()
  const version = map.version
  assert(first[1] > 90 && first[0] === 0)
  assert(sample(0, 0.111)[1] > sample(0.111, 0)[1])
  assert.equal(map.layerUpdates.size, 0)
  map.onUpdate()
  for (let i = 0; i < 7; i++) {
    sole()
    field.update(eye, 0.033)
  }
  assert.deepEqual(sample(), first)
  assert.equal(map.version, version)
  field.update(eye, 0.157)
  assert.deepEqual([...map.layerUpdates], [3])
  const less = sample()[1]
  assert(less < first[1] && less > 0)
  field.update({ x: 0.61, z: 0 }, 0.233)
  assert(sample()[1] > 0 && sample()[1] < less)
  field.update(eye, 0.002)
  assert.deepEqual(sample(), [0, 0])
  field.press(0, 0, 0.07, 0.13, Math.PI * 0.5, 0.74)
  field.update(eye, 0.011)
  assert(sample()[0] > 76)
  field.update({ x: 51, z: 0 }, 0.031)
  field.update(eye, 0.056)
  assert.deepEqual(sample(), [0, 0])
  assert.deepEqual(map.image.data.subarray(0, 12 * n * n), untouched)
  map.dispose()
})
