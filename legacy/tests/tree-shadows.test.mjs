import test from 'node:test'
import assert from 'node:assert/strict'
import * as THREE from 'three'
import { sunlight } from '../src/engine/light.js'
import { G } from '../src/engine/shared.js'
import { woodlight } from '../src/engine/plants/woodlight.js'

test('a rising film camera retains the same light-space samples in both moving cascades', () => {
  const scene = new THREE.Scene()
  const sun = sunlight(scene, { film: true })
  const leaf = new THREE.Vector3(8.176, 14.264, 136.713)
  G.uSun.value.set(0.914, 0.269, 0.304).normalize()
  const first = []
  for (let i = 0; i <= 64; i++) {
    const eye = new THREE.Vector3(-57 + 0.25 * i, 23 + 0.7 * i, 141)
    const look = new THREE.Vector3(52, 12, 138).sub(eye).normalize()
    sun.update(eye, look, () => 9, Math.min(3, eye.y / 22), true)
    scene.updateMatrixWorld()
    for (const [index, light] of sun.lights.entries()) {
      const { shadow } = light
      shadow.updateMatrices(light)
      const uv = leaf.clone().applyMatrix4(shadow.matrix)
      const sample = new THREE.Vector2(uv.x, uv.y).multiply(shadow.mapSize).add(G.uShadowOffset.value)
      first[index] ??= sample
      assert(first[index].distanceTo(sample) < 1e-6, 'leaf coverage moved with camera')
    }
  }
})

test('the static cascade hands off before an off-map crown casts onto the ground', () => {
  const sun = sunlight(new THREE.Scene())
  let previous = 0
  for (const altitude of [0.085, 0.269, 0.487, 0.979]) {
    const horizontal = Math.sqrt(1 - altitude * altitude)
    G.uSun.value.set(horizontal, altitude, 0)
    sun.update(new THREE.Vector3(), new THREE.Vector3(0, 0, -1), () => 0)
    const { x: inner, y: outer } = G.uWideBlend.value
    assert(inner > 260 && outer - inner > 60)
    assert(outer >= previous && outer < sun.lights[2].shadow.camera.right)
    assert(outer < sun.casterRadius)
    if (altitude >= 0.269) assert(outer + (30 * horizontal) / altitude <= sun.casterRadius + 1e-6)
    previous = outer
  }
})

test('moving shadows follow the course from above without freezing in the static map', () => {
  const scene = new THREE.Scene()
  const sun = sunlight(scene, { film: true })
  const tree = new THREE.Mesh()
  const bird = new THREE.SkinnedMesh()
  bird.material.defines = { MOVING: '' }
  const sign = new THREE.Mesh()
  bird.castShadow = tree.castShadow = true
  scene.add(tree, bird, sign)
  const [, middle, wide] = sun.lights
  const shadow = middle.shadow
  const original = shadow.camera
  const flags = () => [tree.castShadow, bird.castShadow, sign.castShadow]
  assert.equal(shadow.getViewportCount(), 3)
  assert.equal(shadow.mapSize.y, 2 * shadow.mapSize.x)
  for (const vertical of [0.128, 0.373, 0.838, 1]) {
    G.uSun.value.set(Math.sqrt(1 - vertical * vertical), vertical, 0)
    sun.update(new THREE.Vector3(), new THREE.Vector3(0, 0, -1), () => 0)
    scene.updateMatrixWorld()
    const position = new THREE.Vector3(-107, 39, 193)
    shadow.updateMatrices(middle, 0)
    assert.deepEqual(flags(), [false, true, false])
    const actor = position.clone().applyMatrix4(shadow.matrix)
    shadow.updateMatrices(middle, 1)
    const second = position.clone().applyMatrix4(shadow.matrix)
    assert.deepEqual(flags(), [false, true, false])
    assert(Math.abs(Math.abs(second.x - actor.x) * shadow.mapSize.x - 0.5) < 1e-6)
    shadow.updateMatrices(middle, 2)
    assert.equal(shadow.camera, original)
    assert.deepEqual(flags(), [true, true, false])
    wide.shadow.updateMatrices(wide, 0)
    assert.deepEqual(flags(), [true, false, false])
    const world = position.clone().applyMatrix4(wide.shadow.matrix)
    const v = G.uMovingSpace.value
    world.x = world.x * v.x + v.z
    world.y = world.y * v.y + v.w
    assert(actor.distanceTo(world) < 1e-6)
    sun.restoreCasters()
    assert.deepEqual(flags(), [true, true, false])
    // Recovery when rendering stops during the first viewport.
    shadow.updateMatrices(middle, 0)
    sun.restoreCasters()
    assert.equal(shadow.camera, original)
    assert.deepEqual(flags(), [true, true, false])
  }
})

test('the valley shadow projection fits diagonal corners and distant hilltops at low sun', () => {
  const geometry = new THREE.InstancedBufferGeometry()
  const points = []
  for (const x of [-2500, 2500]) for (const z of [-2500, 2500]) points.push(x, z > 0 ? 10 : 185, z, 26)
  geometry.setAttribute('iAt', new THREE.InstancedBufferAttribute(new Float32Array(points), 4))
  const how = new THREE.InstancedBufferAttribute(new Float32Array(16), 4)
  for (let i = 0; i < how.count; i++) how.setY(i, 1.5)
  geometry.setAttribute('iHow', how)
  const atlas = { uSize: { value: [new THREE.Vector3(14, 13, 26)] } }
  let target = null,
    material
  const renderer = {
    shadowMap: { autoUpdate: true },
    getRenderTarget: () => target,
    setRenderTarget(value) {
      target = value
    },
    clear() {},
    render(scene, camera) {
      assert.equal(renderer.shadowMap.autoUpdate, false)
      const aspect = (camera.right - camera.left) / (camera.top - camera.bottom)
      if (G.uSun.value.y < 0.1) assert(aspect > 5)
      material = scene.children[0].material
    },
  }
  const map = woodlight(renderer, geometry, atlas, '')
  for (const y of [0.085, 0.269, 0.97]) {
    G.uSun.value.set(1, y, 1).normalize()
    map.refresh()
    assert.equal(target, null)
    assert.equal(renderer.shadowMap.autoUpdate, true)
    for (let i = 0; i < points.length; i += 4) {
      const mid = new THREE.Vector3().fromArray(points, i)
      mid.y += 13
      for (const r of [-21, 21]) {
        const p = mid.clone().addScalar(r).applyMatrix4(G.uForestMatrix.value)
        assert(Math.max(Math.abs(p.x), Math.abs(p.y), Math.abs(p.z)) < 0.998)
      }
    }
  }
  map.buffer.dispose()
  material.dispose()
  geometry.dispose()
})
