import assert from 'node:assert/strict'
import { test } from 'node:test'
import * as THREE from 'three'
import { fracture } from '../src/engine/stone.js'
import { tussocks } from '../src/engine/plants/tussocks.js'
import { waterplants } from '../src/engine/plants/waterplants.js'
import { bridgeBanks } from '../worlds/teven/crossing.js'

const V = (...v) => new THREE.Vector3(...v)

test('cut stones are closed and outward-facing at all three levels', () => {
  for (let seed = 4; seed < 8; seed++)
    for (const level of [0, 2, 8]) {
      const {
        attributes: { position: p, normal },
      } = fracture(seed, true, level)
      const edges = new Map()
      for (let i = 0; i < p.count; i += 3) {
        const [a, b, c] = [0, 1, 2].map((k) => V().fromBufferAttribute(p, i + k))
        const n = V().crossVectors(b.clone().sub(a), c.clone().sub(a))
        assert.ok(a.dot(n) > 0)
        assert.ok(Math.abs(V().fromBufferAttribute(normal, i).length() - 1) < 1e-6)
        // Shoreline scatter indexes triangles directly, so the faces are
        // non-indexed. Adjacent vertices must still coincide exactly.
        for (const [x, y] of [
          [a, b],
          [b, c],
          [c, a],
        ]) {
          const key = [x.toArray().join(), y.toArray().join()].sort().join('/')
          edges.set(key, 1 + (edges.get(key) || 0))
        }
      }
      for (const count of edges.values()) assert.equal(count, 2)
    }
})

function frame(group, z) {
  const camera = new THREE.PerspectiveCamera(48, 16 / 9, 0.04, 500)
  camera.position.set(0, 1, z)
  camera.lookAt(0, 0.3, 0)
  camera.updateMatrixWorld()
  group.userData.update(camera)
  return group.children.filter((m) => m.visible)
}

test('a change of rush detail preserves the leaf paths, placement and habit', () => {
  const group = tussocks([
    [-0.28, 0, 0, 0.55, 1.1, 0.2, '#fffedc'],
    [0.26, 0, 0, 0.49, 0.92, 1, '#d9d29e'],
  ])
  const [near] = frame(group, 2)
  assert.equal(near.count, 2)
  assert.ok(near.customDepthMaterial)
  const habits = near.geometry.attributes.habit.array.slice()
  assert.notDeepEqual(habits.slice(0, 4), habits.slice(4, 8))
  const [middle] = frame(group, 18)
  assert.notEqual(middle, near)
  assert.deepEqual(middle.instanceMatrix.array, near.instanceMatrix.array)
  assert.deepEqual(middle.geometry.attributes.habit.array, habits)
  let firstTip, fullSize
  for (const mesh of group.children) {
    const { position, normal, color } = mesh.geometry.attributes
    for (const attr of [position, normal, color]) assert.ok(attr.array.every(Number.isFinite))
    assert.ok(mesh.geometry.index.array.every((i) => i < position.count))
    mesh.geometry.computeBoundingBox()
    const size = mesh.geometry.boundingBox.getSize(V())
    if (mesh === near) fullSize = size
    else {
      assert.ok(size.x > 0.78 * fullSize.x)
      assert.ok(size.y > 0.85 * fullSize.y)
      assert.ok(size.z > 0.78 * fullSize.z)
    }
    // First blade tip averages the two vertices on either side.
    const a = mesh.geometry.attributes.blade
    let i = 0
    while (i < a.count && a.getY(i) !== 1) i++
    const tip = V()
      .fromBufferAttribute(position, i)
      .lerp(V().fromBufferAttribute(position, i + 1), 0.5)
    if (mesh === near) firstTip = tip
    else assert.ok(firstTip.distanceTo(tip) < 1e-6)
  }
  assert.equal(frame(group, 250).length, 0)
  assert.deepEqual(frame(group, 2)[0].geometry.attributes.habit.array, habits)
})

test('the marsh roots on the bottom while leaving paths, deep water and dry banks clear', () => {
  const clear = () => 2
  const ground = {
    height: (x) => (x < 0.1 ? -0.156 : x < 0.4 ? -0.64 : 0.43),
    dist: { path: (x) => (x < -0.3 ? 0 : 2), road: clear, fairway: clear, green: clear },
  }
  const bank = { userData: { batches: [] } }
  const margins = [-0.41, 0, 0.26, 0.66].map((x) => [x, 0, 0, 0.28])
  const patch = waterplants(ground, bank, [], 66, margins)
  const [near] = frame(patch, 2)
  assert.equal(near.count, 1)
  const m = new THREE.Matrix4()
  near.getMatrixAt(0, m)
  assert.equal(m.elements[12], 0)
  assert.ok(Math.abs(m.elements[13] + 0.156) < 1e-6)
  assert.ok(m.elements[5] > 0.28 + 0.156)
  const values = near.instanceMatrix.array.slice()
  assert.equal(frame(patch, 130).length, 0)
  assert.deepEqual(frame(patch, 2)[0].instanceMatrix.array, values)
})

test('the third bridge shelves stop before the marker pair and taper into reeds', () => {
  const x = 68.06,
    z = 142.35,
    level = 5.26
  const l = Array.from({ length: 17 }, (_, i) => [x + 4 * (i - 8), z])
  const ground = {
    creeks: [{ l, w: 1.27, v: l.map(() => level) }],
    height: (_, Z) => level + 0.55 * (Math.abs(Z - z) - 1.35),
  }
  const geometry = [],
    posts = [],
    plants = []
  const B = { put: (_, g) => geometry.push(g), tube: (_m, _c, X, Y, Z) => posts.push([X, Y, Z]) }
  const { stones, margins } = bridgeBanks(B, ground, plants)
  assert.equal(geometry.length, 4)
  for (const g of geometry) assert.ok(g.attributes.position.array.every(Number.isFinite))
  const slabs = stones.filter((row) => row[6])
  assert.ok(slabs.length > 8)
  for (const [X, , Z, , , , opt] of slabs) {
    assert.ok(Math.abs(X - x) > 1)
    assert.ok(Math.abs(Z - z) > 1.1)
    if (X > x) assert.ok(X - x + opt.size[0] < 6)
  }
  assert.ok(margins.length > 50)
  for (const [X, y, Z, h] of margins) {
    assert.ok(X - x > 4 && h > 0 && Math.abs(Z - z) > 0.71)
    assert.ok(Math.abs(y - level) < 1e-6)
  }
  assert.ok(posts.some(([X]) => X - x > 9 && X - x < 10))
  assert.ok(plants.length > 10)
})
