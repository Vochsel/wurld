import test from 'node:test'
import assert from 'node:assert/strict'
import { Frustum, Group, Matrix4, PerspectiveCamera, Sphere, Vector3 } from 'three'
import { grow, HABIT, KINDS } from '../src/engine/plants/grow.js'
import { populate } from '../src/engine/plants/forest.js'
import {
  crownBounds,
  crownEnvelope,
  shadowInView,
  crownBudget,
  crownRange,
} from '../src/engine/plants/culling.js'
import { twigGeometry, templates } from '../src/engine/plants/twig.js'
import { skylight } from '../src/engine/plants/skylight.js'
import { closeLeaves } from '../src/engine/plants/foliage.js'

test('a saturated road distance keeps tall crowns away from roads and on wooded hills', () => {
  const clear = () => 4
  const geo = {
    parts: {
      near: { span: 1600 },
      trees: { scale: 1, data: [145, -200, 23, 7, 150, -203, 21, 7, 160, -219, 19, 6, 170, -220, 18, 8] },
    },
  }
  const ground = {
    dist: {
      fairway: clear,
      green: clear,
      tee: clear,
      bunker: clear,
      path: clear,
      bed: clear,
      water: (x) => (x === 160 ? 0 : 4),
      road: (x) => (x === 150 ? 3.88 : 4),
    },
  }
  const plan = { kinds: () => 'rain', lawn: (x) => (x === 170 ? 1 : 0) }
  const kept = []
  const f = {
    add: (kind, x) => {
      if (kind === 'rain') kept.push(x)
    },
  }
  assert.equal(populate(f, geo, ground, plan, { reach: 0 }), 1)
  assert.deepEqual(kept, [145])
})

test('diffuse sky transmission responds to the foliage above each shoot', () => {
  const sample = (x, y, z) => ({
    centre: new Vector3(x, y, z),
    code: 1,
    axes: [new Vector3(1, 0, 0), new Vector3(0, 1, 0)],
  })
  const roof = [sample(0, 0, 0)]
  for (let i = -12; i <= 12; i++) for (let j = -12; j <= 12; j++) roof.push(sample(i * 0.2, 0.54, j * 0.2))
  assert.equal(skylight([roof[0]])[0], 1)
  const open = skylight(roof)
  assert(open[0] < 0.42)
  assert(open.every((x) => x >= 0 && x <= 1))
  assert.deepEqual(open, skylight(roof))
})

test('all three branch representations fit the silhouette and culling bounds', () => {
  const p = new Vector3(),
    out = new Sphere()
  for (const k of KINDS)
    for (const seed of [1, 2]) {
      const full = grow(k, seed)
      const light = grow(k, seed, 1, full.userData.skylight)
      const kind = { ...crownEnvelope(full, light), tall: HABIT[k].tall }
      const h = 1.57 * kind.tall,
        a = 0.83 * seed,
        w = seed === 1 ? 0.71 : 1.54
      const tree = [21, 11, -91, h, a, w]
      const m = new Matrix4().makeRotationY(a).scale(new Vector3(w, 1, w).multiplyScalar(h / kind.tall))
      m.setPosition(...tree.slice(0, 3))
      crownBounds(out, tree, kind)
      for (const g of [full, light]) {
        const { position, aux } = g.attributes
        for (let i = 0; i < position.count; i++) {
          p.fromBufferAttribute(position, i)
          if (g === full) assert(p.x * p.x + (p.y - kind.mid) ** 2 + p.z * p.z < kind.r ** 2, k)
          assert(out.containsPoint(p.applyMatrix4(m)), k)
          assert(aux.getY(i) > 0 && aux.getY(i) < 1.001, k)
        }
        g.dispose()
      }
    }
})

test('trees beyond the edge of the frame can still cast visible shadows', () => {
  const camera = new PerspectiveCamera(60, 1, 0.1, 100)
  const frustum = new Frustum().setFromProjectionMatrix(camera.projectionMatrix)
  const tree = new Sphere(new Vector3(17, 1, -10), 2)
  const sun = new Vector3(1, 0.23, 0).normalize()
  assert(!frustum.intersectsSphere(tree))
  assert(shadowInView(frustum, tree, sun, 27))
  assert(!shadowInView(frustum, tree, sun, 4))
  assert(!shadowInView(frustum, tree, sun.clone().negate(), 30))
  assert(!shadowInView(frustum, tree, new Vector3(0, 1, 0), 35))
})

test('detailed leaves bend around attached petioles with unit surface normals', () => {
  for (const code of templates) {
    const g = twigGeometry(code, true)
    const { position, tissue, normal, anchor } = g.attributes
    const p = new Vector3(),
      q = new Vector3()
    let tips = 0
    for (let i = 0; i < position.count; i++) {
      p.fromBufferAttribute(position, i)
      q.fromBufferAttribute(anchor, i)
      if (tissue.getY(i) === 0) assert(p.equals(q))
      if (tissue.getY(i) === 1) {
        assert(p.distanceToSquared(q) > 0.00001)
        tips++
      }
      assert(Math.abs(p.fromBufferAttribute(normal, i).lengthSq() - 1) < 0.00001)
    }
    assert(tips > 20)
    g.dispose()
  }
})

test('both palm meshes keep the same fronds when moving through the canopy', () => {
  for (const name of ['date', 'fan', 'bangalow']) {
    const phases = (lod) => {
      const geometry = grow(name, 2, lod)
      const { aux } = geometry.attributes
      const leaves = new Set()
      for (let i = 0; i < aux.count; i++) if (aux.getZ(i) > 0.5) leaves.add(aux.getW(i))
      geometry.dispose()
      return leaves
    }
    const full = phases(0)
    assert.equal(full.size, HABIT[name].fronds)
    assert.deepEqual(phases(1), full)
  }
})

test('reflections use complete leaf prints and restore near shoots for the viewer', () => {
  const group = new Group(),
    cam = new PerspectiveCamera(68, 1, 0.05, 300)
  const twigs = closeLeaves(group, { range: 6, budget: 50 })
  const frustum = new Frustum().setFromProjectionMatrix(cam.projectionMatrix)
  const full = grow('shrub', 1, 0)
  const kind = { full, tall: HABIT.shrub.tall, ...crownEnvelope(full, full) }
  twigs.begin(cam, frustum, 1)
  twigs.consider([0, -1, -2, kind.tall, 0, 1, 0.32], kind)
  twigs.finish()
  const previous = group.children.filter((o) => o.visible)
  const range = twigs.settings.uLeafRange.value
  assert(previous.length && range > 0)
  twigs.reflect(true)
  assert.equal(twigs.settings.uLeafRange.value, 0)
  assert(!group.children.some((o) => o.visible))
  twigs.reflect(false)
  assert.equal(twigs.settings.uLeafRange.value, range)
  assert.deepEqual(
    group.children.filter((o) => o.visible),
    previous,
  )
  full.dispose()
  for (const child of group.children) child.geometry.dispose()
  previous[0].material.dispose()
})

test('zoom keeps large foreground crowns in mesh until the tree image can carry them', () => {
  const fig = { r: 21.5, tall: 19 }
  const angle = (11 * Math.PI) / 180
  const focal = 540 / Math.tan(angle * 0.5)
  const mid = 132 * 2.4
  const tele = crownBudget(192, focal, mid)
  const wide = crownBudget(192, 1120, 132)
  assert(crownRange(29, 1.05, fig, tele, mid) > 450 / 0.88)
  assert(crownRange(29, 1.05, fig, tele, mid) < 700)
  assert(crownRange(29, 1.05, fig, wide, 132) < 300)
  assert(crownRange(12, 0.88, fig, wide, 132) < crownRange(12, 1.75, fig, wide, 132))
  for (const pixels of [128, 192, 224])
    for (const f of [230, 460, 930, 1840, 10800]) {
      const zoom = Math.min(2.4, (0.409 * f) / 540)
      const m = pixels === 128 ? 88 : pixels === 224 ? 157 : 132
      const budget = crownBudget(pixels, f, zoom * m)
      for (const h of [2, 8, 13, 19, 30, 40]) {
        const d = crownRange(h, 1, fig, budget, zoom * m)
        assert(d >= zoom * m * Math.min(1, Math.max(0.38, 0.105 * h)))
        assert(d <= budget.limit)
      }
    }
})
