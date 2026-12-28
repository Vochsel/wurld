import test from 'node:test'
import assert from 'node:assert/strict'
import * as THREE from 'three'
import { channelField, streamFunction } from '../src/engine/water/flow.js'
import { reflectView, visibleReach } from '../src/engine/water/reflection.js'
import { surfaceGeometry } from '../src/engine/water/surface.js'
import { bedPass, includeInBed } from '../src/engine/water/bed.js'
import { wavePatch } from '../src/engine/water/waves.js'
import { shoreline } from '../src/engine/water/shore.js'
import { splash } from '../src/engine/water/splash.js'
import { rocks } from '../src/engine/build.js'

const straight = {
  l: [
    [0, 0],
    [19, 0],
  ],
  w: 1.15,
  v: [0.25, 0.231],
}
const ground = {
  height: (x, z) => 0.6 - (1 - Math.min(1, z * z * 0.36)) - 0.001 * x,
  waterRocks: [[9, 0.23, 0.56, 0.5, 0.22]],
}
const at = (f, x, z) => {
  const i = (Math.round(x / f.ds) * f.width + Math.round((z + f.half) / f.dx)) * 4
  return f.data.slice(i, i + 4)
}

test('channel flow divides at a rock, rejoins downstream and reverses with grade', () => {
  const f = channelField(straight, ground)
  assert(f.data.every(Number.isFinite))
  assert(at(f, 4, 0)[0] > 0.1)
  assert.deepEqual([...at(f, 9, 0.23)], [0, 0, 0, 0])
  assert(at(f, 8.5, -0.12)[1] < -0.055)
  assert(at(f, 8.5, 0.58)[1] > 0.055)
  assert(at(f, 9.6, -0.12)[1] > 0.03)
  assert(at(f, 9.6, 0.58)[1] < -0.03)
  assert(at(f, 9, -0.5)[0] > at(f, 4, -0.5)[0])
  assert(at(f, 9.7, 0.23)[3] > at(f, 7, 0.23)[3])
  const up = channelField({ ...straight, v: [0.231, 0.25] }, ground)
  assert(at(up, 4, 0)[0] < -0.1)
  const still = channelField({ ...straight, discharge: 0 }, ground)
  assert.equal(Math.abs(at(still, 4, 0)[0]), 0)
})

test('a boulder leaves a sheltered wake and faster flanks in either survey order', () => {
  const flow = channelField(straight, ground)
  const empty = channelField(straight, { ...ground, waterRocks: [] })
  const reverse = channelField(
    { ...straight, l: [...straight.l].reverse(), v: [...straight.v].reverse() },
    ground,
  )
  assert(at(flow, 9.7, 0.23)[0] < 0.25 * at(empty, 9.7, 0.23)[0])
  assert(at(flow, 9.7, -0.34)[0] > 1.45 * at(empty, 9.7, -0.34)[0])
  assert(at(flow, 9.7, 0.87)[0] > 1.18 * at(empty, 9.7, 0.87)[0])
  assert(Math.abs(at(flow, 12, 0.23)[0] - at(empty, 12, 0.23)[0]) < 0.02)
  for (const [x, z] of [
    [9.7, 0.23],
    [9.7, -0.34],
    [9.7, 0.87],
    [12, 0.23],
  ]) {
    const a = at(flow, x, z),
      b = at(reverse, 19 - x, -z)
    assert(a.every((value, i) => Math.abs(value - b[i]) < 0.017))
  }
})
test('wet sections preserve their total stream function between the banks', () => {
  const w = 64,
    n = 100,
    depth = Float32Array.from({ length: w * n }, (_, i) => Math.max(0, 0.8 - Math.abs((i % w) - 32) * 0.038))
  const psi = streamFunction(depth, w, n, 0.09, 0.15)
  for (let j = 0; j < n; j++) {
    const row = psi.subarray(j * w, j * w + w)
    assert.equal(row[0], 0)
    assert.equal(row[w - 1], 1)
    assert(row.every((v) => v >= 0 && v <= 1))
    assert(Math.abs(row[32] - 0.5) < 0.04)
  }
})
test('water geometry has finite current coordinates, bounds, and a still fallback', () => {
  const g = surfaceGeometry({ ...ground, creeks: [straight], ponds: [] }, 128)
  for (const part of g.parts) {
    const uv = part.getAttribute('uv')
    assert(uv.array.every((v) => v > 0 && v < 1))
    assert(part.boundingSphere.radius > 0)
    assert(part.index.array.every((i) => i < uv.count))
  }
  const empty = surfaceGeometry({ ...ground, creeks: [], ponds: [] }, 512)
  assert.equal(empty.parts.length, 0)
  assert(g.current.image.height <= 128)
})
test('reflected view preserves screen rays and clips submerged geometry on a slope', () => {
  const cam = new THREE.PerspectiveCamera(55, 1.6, 0.1, 2000)
  cam.position.set(0, 3, 10)
  cam.lookAt(0, 1, 0)
  cam.updateMatrixWorld()
  const mirror = new THREE.PerspectiveCamera()
  const reach = visibleReach(cam, [{ x: 0, y: 1, z: 0, tx: 0, tz: 1, width: 2, slope: -0.021 }])
  assert(reach)
  const { at, normal } = reach
  assert(reflectView(cam, mirror, normal, at))
  const plane = new THREE.Plane().setFromNormalAndCoplanarPoint(normal, at)
  assert(Math.abs(plane.distanceToPoint(cam.position) + plane.distanceToPoint(mirror.position)) < 1e-6)
  assert(at.clone().addScaledVector(normal, 1).project(mirror).z > -1)
  assert(at.clone().addScaledVector(normal, -1).project(mirror).z < -1)
  assert.equal(visibleReach(cam, []), null)
})

test('surface tracers move past a rock without entering its dry core', async () => {
  const { tracePath, driftPaths } = await import('../src/engine/water/drift.js')
  const f = channelField(straight, ground)
  const path = tracePath(f, 6.9, 0, 78)
  assert(path.length > 30)
  assert(path.at(-1)[0] > 18)
  assert(path[0][1] > path.at(-1)[1])
  assert(path.every(([x, , z]) => Math.hypot(x - 9, z - 0.23) > 0.49))
  assert(path.some(([x, , z]) => Math.abs(x - 9) < 0.29 && z < -0.4))
  assert(driftPaths([f], 3).length > 0)
  assert.deepEqual(driftPaths([f], 3), driftPaths([f], 3))
  const flat = channelField({ ...straight, discharge: 0 }, ground)
  assert.deepEqual(driftPaths([flat], 3), [])
})

test('the underwater camera retains hidden terrain after shadow rendering and excludes the canopy', () => {
  const scene = new THREE.Scene()
  const mesh = new THREE.Mesh(),
    rock = new THREE.Mesh(),
    tree = new THREE.Mesh()
  mesh.visible = false
  const sun = new THREE.DirectionalLight()
  scene.add(mesh, rock, tree, sun)
  includeInBed(rock)
  const tile = { value: new THREE.Texture() }
  const ground = { mesh, uniforms: { uPlay: tile, uMid: tile, uFar: tile, uFarSpan: { value: 3000 } } }
  const cam = new THREE.PerspectiveCamera(45, 1.6, 0.1, 2000)
  cam.position.set(0.15, 1, 3)
  cam.lookAt(0, 0, 0)
  cam.updateMatrixWorld()
  const forward = cam.getWorldDirection(new THREE.Vector3())
  const reach = visibleReach(cam, [{ x: 0, y: 0, z: 0, tx: 0, tz: 1, width: 2, slope: -0.006 }])
  const uniforms = {}
  const bed = bedPass(ground, uniforms, 'auto')
  const rd = {
    setRenderTarget(t) {
      assert.equal(t, bed.target)
    },
    clear() {},
    render(world, below) {
      assert.equal(world, scene)
      assert(mesh.visible)
      assert(mesh.layers.test(below.layers) && sun.layers.test(below.layers))
      assert(rock.layers.test(below.layers) && !tree.layers.test(below.layers))
      const dir = below.getWorldDirection(new THREE.Vector3())
      assert(dir.y < -0.6 && dir.z < -0.4)
    },
  }
  bed.render(rd, scene, cam, reach, forward)
  assert.equal(mesh.visible, false)
  assert.equal(bed.draws, 1)
  assert.equal(uniforms.uBedMix.value, 1)
  assert(uniforms.uBedProjection.value.elements.every(Number.isFinite))
  bed.render(rd, scene, cam, reach, forward)
  assert.equal(bed.draws, 1)
  bed.render(rd, scene, cam, null, forward)
  assert.equal(uniforms.uBedMix.value, 0)
  assert(mesh.layers.test(cam.layers) && rock.layers.test(cam.layers))
  bed.target.dispose()
})

test('wave clock is stable across frozen frames, fractional time and integer grid shifts', () => {
  const scene = new THREE.Scene()
  const uniforms = { tCurrent: { value: new THREE.Texture() } }
  const solver = wavePatch(uniforms, 'high')
  const passes = []
  const rd = {
    setRenderTarget() {},
    clear() {},
    render(mesh) {
      if (mesh === scene) return
      const { uOffset, uStep, uSplash, uResolution } = mesh.material.uniforms
      passes.push([uOffset.value.x * uResolution.value, uStep.value, uSplash.value.z])
    },
  }
  solver.update(rd, scene, 0, 0, 9, true)
  const start = solver.steps
  assert(start > 0)
  assert(passes.every(([, dt]) => (Math.sqrt(0.84 * 9.81) * dt) / solver.spacing < Math.SQRT1_2))
  solver.disturb(0, 0, 0.45)
  solver.update(rd, scene, 0, 0, 9, true)
  solver.update(rd, scene, 0, 0, 9 + 1 / 128, true)
  assert.equal(solver.steps, start)
  assert.equal(uniforms.uWaveLead.value, 1 / 128)
  solver.update(rd, scene, solver.spacing * 32, 0, 9 + 1 / 32, true)
  assert.equal(solver.steps, start + 2)
  assert.deepEqual(passes.slice(-2), [
    [32, 1 / 64, 0.45],
    [0, 1 / 64, 0],
  ])
  assert.equal(uniforms.uWaveLead.value, 0)
  assert.equal(uniforms.tWaves.value, solver.states[solver.steps % 2].texture)
  solver.update(rd, scene, 0, 0, 10, false)
  assert(!solver.active)
  for (const t of [solver.bed, ...solver.states]) t.dispose()
})

test('shoreline detail is anchored, finite and reproducible after walking out of range', () => {
  const bank = rocks(
    Array.from({ length: 80 }, (_, i) => [i * 0.25 - 10, 0.048, 0.24 * (i % 2), 0.221, 0, 0]),
  )
  const cam = new THREE.PerspectiveCamera()
  const near = shoreline({ height: () => -0.094 }, bank, 1841)
  const frame = (x) => {
    cam.position.set(x, 1, 2)
    near.update(cam)
    return near.group.children.map((m) => m.instanceMatrix.array.slice(0, 16 * m.count))
  }
  const first = frame(0)
  assert(first.every((a) => a.length && a.every(Number.isFinite)))
  for (const a of first) for (let i = 13; i < a.length; i += 16) assert(a[i] > -0.095 && a[i] < 0.218)
  for (const { geometry } of near.group.children) {
    assert.equal(geometry.attributes.position.count, geometry.attributes.normal.count)
    assert(geometry.attributes.normal.array.every(Number.isFinite))
  }
  assert(frame(55).every((a) => !a.length))
  assert.deepEqual(frame(0), first)
})

test('a tap launches bounded spray on surface hits and settles back to still water', () => {
  const surface = new THREE.Mesh(new THREE.PlaneGeometry(4, 4).rotateX(-Math.PI / 2))
  surface.position.y = 1.33
  surface.updateMatrixWorld()
  const uniforms = {}
  const effect = splash(uniforms, [surface])
  effect.launch(5, 5, 0.6, 4)
  effect.update(4.125)
  assert.equal(uniforms.uImpactCount.value, 0)
  assert(!effect.mesh.visible)
  effect.launch(0.8, -0.51, 0.6, 5)
  effect.update(5.104)
  assert(effect.mesh.visible && uniforms.uImpactCount.value === 1)
  const first = effect.mesh.instanceMatrix.array.slice(0, 16 * effect.mesh.count)
  assert(first.every(Number.isFinite))
  for (let i = 13; i < first.length; i += 16) assert(first[i] > 1.33 && first[i] < 1.433)
  effect.update(5.104)
  assert.deepEqual(effect.mesh.instanceMatrix.array.slice(0, first.length), first)
  effect.update(5.47)
  assert(!effect.mesh.visible && uniforms.uImpactCount.value === 1)
  effect.update(7)
  assert.equal(uniforms.uImpactCount.value, 0)
})

test('bank shear turns floating leaves in opposite directions on either side of the channel', async () => {
  const { tracePath } = await import('../src/engine/water/drift.js')
  const f = channelField(straight, { ...ground, waterRocks: [] })
  const turn = (z) => tracePath(f, 2, z, 12).at(-1)[3]
  assert(turn(-0.86) > turn(-0.42) && turn(-0.42) > 0)
  assert(turn(0.86) < turn(0.42) && turn(0.42) < 0)
  assert(Math.abs(turn(-0.86) + turn(0.86)) < 0.001)
})
