import test from 'node:test'
import assert from 'node:assert/strict'
import * as THREE from 'three'
import { grainField, divotField, sward } from '../src/engine/sward.js'
import { tuftPatch } from '../src/engine/grass.js'
import { sprig, templates, twigGeometry } from '../src/engine/plants/twig.js'
import { cellUV } from '../src/engine/plants/leaves.js'
import { grow } from '../src/engine/plants/grow.js'
import { coverMap } from '../src/engine/plants/shade.js'
import { horizon } from '../src/engine/plants/horizon.js'
import { landscape } from '../src/engine/survey.js'

test('all blade strips join within a single shoot and span the full height', () => {
  for (const params of [
    [3, 4, true],
    [2, 3],
    [1, 2],
    [1, 1],
  ]) {
    const m = tuftPatch(...params),
      p = m.attributes.position
    assert.equal(m.index.count % 3, 0)
    const plants = new Map()
    for (let i = 0; i < m.index.count; i += 3) {
      const a = m.index.getX(i),
        b = m.index.getX(i + 1),
        c = m.index.getX(i + 2)
      const key = p.getZ(a)
      assert(key === p.getZ(b) && key === p.getZ(c))
      assert(a !== b && b !== c && a !== c)
      const area =
        (p.getX(b) - p.getX(a)) * (p.getY(c) - p.getY(a)) - (p.getY(b) - p.getY(a)) * (p.getX(c) - p.getX(a))
      assert(area > 0)
      plants.set(key, (plants.get(key) || 0) + area)
    }
    assert.equal(plants.size, 12 * 12 * params[1])
    for (const twiceArea of plants.values()) assert(Math.abs(twiceArea - (params[0] > 1 ? 4 : 2)) < 1e-5)
    m.dispose()
  }
})

test('turf fields are seeded, continuous across tile seams and scars stay sparse', () => {
  const n = 256
  const field = grainField(n, 3),
    damage = divotField(n, 3)
  assert.deepEqual(field, grainField(n, 3))
  assert.deepEqual(damage, divotField(n, 3))
  assert.notDeepEqual(field.subarray(0, 300), grainField(n, 4).subarray(0, 300))
  let seam = 0,
    interior = 0,
    scarred = 0
  for (let i = 0; i < n; i++) {
    const row = i * n * 4
    seam +=
      Math.abs(field[row] - field[row + 4 * (n - 1)]) +
      Math.abs(field[i * 4] - field[(n - 1) * 4 * n + i * 4])
    for (let j = 1; j < n; j++) {
      interior += Math.abs(field[row + 4 * j] - field[row + 4 * j - 4])
      if (damage[row + 4 * j] > 64) scarred++
    }
  }
  assert(seam / (n * 2) < (1.66 * interior) / (n * (n - 1)))
  assert(scarred > n * n * 0.005 && scarred < n * n * 0.075)
  const map = sward(landscape(), 24, 64)
  assert.equal(map.image.depth, 3)
  assert.deepEqual([...map.image.data.slice(0, 4)], [255, 128, 0, 255])
  assert.equal(map.wrapS, THREE.RepeatWrapping)
  map.dispose()
})

test('each detailed twig has a corresponding atlas cell and finite folded surfaces', () => {
  for (const code of templates) {
    const twig = sprig(code),
      geometry = twigGeometry(code)
    assert(twig.stems.length > 4 && twig.leaves.length > 20)
    assert.equal(geometry.index.count % 3, 0)
    for (const a of Object.values(geometry.attributes)) {
      assert.equal(a.count, geometry.attributes.position.count)
      assert(a.array.every(Number.isFinite))
    }
    assert(geometry.index.array.every((i) => i < geometry.attributes.position.count))
    assert(geometry.attributes.tissue.array.some((x) => x < 0))
    geometry.dispose()
  }
  const tree = grow('gum', 1, 0)
  const { pivot, uv } = tree.attributes
  assert(tree.userData.sprigs.length > 30)
  for (const { at, centre, axes, root, code } of tree.userData.sprigs) {
    assert(templates.includes(code))
    assert(centre.distanceTo(root.clone().addScaledVector(axes[1], 0.49)) < 1e-6)
    assert(new THREE.Matrix4().makeBasis(...axes).determinant() > 0)
    const [u, v] = cellUV(code, 0, 0)
    assert(Math.abs(u - uv.getX(at)) < 1e-6 && Math.abs(v - uv.getY(at)) < 1e-6)
    for (let i = at; i < at + 4; i++) {
      assert.equal(pivot.getW(i), 1)
      assert(Math.abs(centre.z - pivot.getZ(i)) < 1e-5)
    }
  }
  tree.dispose()
})

test('canopy occlusion retains level ground, distant terrain and translation thresholds', () => {
  const cover = coverMap([[1, 0, 1, 16, 0, 1]], 128)
  const root = (64 * 128 + 64) * 4
  assert(cover.image.data[root] < 255 && cover.image.data[root + 3] < 255)
  const grid = horizon({
    uniforms: { uCanopy: { value: cover } },
    horizonHeight: (x) => (x > 330 && x < 440 ? 65 : 0),
  })
  const camera = { position: new THREE.Vector3(0, 4, 0) }
  grid.update(camera)
  const map = grid.uniforms.uHorizon.value,
    { width, data } = map.image
  const version = map.version
  assert(data.every(Number.isFinite))
  assert(data[50 * width + width / 2] > 0.1)
  assert(data[50 * width] < 0)
  assert(data[12 * width + width / 2] < 0)
  camera.position.x += 0.21
  grid.update(camera)
  assert.equal(map.version, version)
  camera.position.x += 12
  grid.update(camera)
  assert(map.version > version)
  cover.dispose()
  map.dispose()
})

test('distant grass retains coverage and colour through the mip chain', async () => {
  const { fanPrints } = await import('../src/engine/plants/fans.js')
  const t = fanPrints(7, 96)
  const { data, width } = t.image
  assert.equal(width, 384)
  let cover = 0
  for (let i = 0; i < data.length; i += 4) {
    assert(Math.max(data[i], data[i + 1], data[i + 2]) <= data[i + 3] + 1)
    cover += data[i + 3] / 255
  }
  assert(cover > 0.19 * width ** 2 && cover < 0.8 * width ** 2)
  t.dispose()
})

test('ground debris regenerates in place and avoids putting surfaces', async () => {
  const { groundFlora } = await import('../src/engine/plants/floor.js')
  const cover = coverMap([[3, 0, 2, 16, 0, 1]], 256)
  const cam = { position: new THREE.Vector3(1, 0.75, 1) }
  const ground = {
    height: () => 0,
    dist: new Proxy({ green: (x) => (x > 2 ? -3 : 4) }, { get: (a, k) => a[k] || (() => 4) }),
    uniforms: { uCanopy: { value: cover } },
    plan: landscape(),
  }
  const layer = groundFlora(ground, 'smooth', 7)
  const samples = () => {
    layer.update(cam, cam.position.y)
    return layer.group.children.flatMap((b) => {
      const items = []
      const temp = new THREE.Matrix4()
      for (let i = 0; i < b.count; i++) {
        b.getMatrixAt(i, temp)
        assert(temp.elements.every(Number.isFinite))
        assert(temp.elements[12] < 2.001)
        items.push(temp.elements.slice())
      }
      return items
    })
  }
  const first = samples()
  assert(first.length > 25)
  cam.position.x = 48
  assert.deepEqual(samples(), [])
  cam.position.x = 1
  assert.deepEqual(first, samples())
  cover.dispose()
})

test('root shadows follow the ridges of a rotated trunk and remain pinned as the patch scrolls', async () => {
  const { rootField } = await import('../src/engine/plants/contact.js')
  const field = rootField(432, 24)
  const tree = grow('poinciana', 2, 0)
  const kinds = [{ full: tree, tall: 8.9 }]
  const trees = () => [[3, 0, -2, 8.9, Math.PI / 2, 1.31, 0.45, 0]]
  field.update({ x: 0, z: 0 }, trees, kinds)
  const tex = field.texture
  const read = (x, z) => {
    const i = Math.round((x - field.origin.x) * 18 + 215.5),
      j = Math.round((z - field.origin.y) * 18 + 215.5)
    return tex.image.data[j * 432 + i]
  }
  const samples = () => tree.userData.slice(0.05).map((p) => read(3 + p.z * 1.31, -2 - p.x * 1.31))
  const a = samples()
  assert(a.every((v) => v > 190))
  assert.equal(read(5.9, 1.2), 0)
  const version = tex.version
  field.update({ x: 0.8, z: 0.8 }, trees, kinds)
  assert.equal(tex.version, version)
  field.update({ x: 6, z: 0 }, trees, kinds)
  assert(tex.version > version)
  assert.deepEqual(samples(), a)
  tree.dispose()
  tex.dispose()
})
