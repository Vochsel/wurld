import assert from 'node:assert/strict'
import test from 'node:test'
import * as THREE from 'three'
import { G, join } from '../src/engine/shared.js'
import { picture } from '../src/engine/post.js'
import { balls } from '../src/engine/players/clubs.js'
import { golfCaps } from '../src/engine/caps.js'

test('only opaque moving surfaces mark the main colour buffer', () => {
  const scene = new THREE.Scene()
  golfCaps(scene, 1)
  function marked(material) {
    const shader = { ...THREE.ShaderLib.standard, uniforms: {} }
    material.onBeforeCompile(shader)
    assert.equal(shader.uniforms.uActorPass, G.uActorPass)
    return shader.fragmentShader.includes('gl_FragColor.a+=uActorPass')
  }
  assert(marked(scene.children[0].material))
  assert(marked(balls()))
  assert(!marked(join(new THREE.MeshStandardMaterial())))
  const glass = balls()
  glass.transparent = true
  assert(!marked(glass))
})

test('temporal tags stay out of reflections and frozen cuts restart the same sample sequence', () => {
  const scene = new THREE.Scene(),
    water = new THREE.Group(),
    cam = new THREE.PerspectiveCamera()
  const sun = {
    lights: Array.from({ length: 3 }, () => ({ shadow: { map: {}, matrix: new THREE.Matrix4() } })),
  }
  const frames = []
  let reflections = 0
  water.add(new THREE.Group())
  water.userData.prepare = () => {
    assert.equal(G.uActorPass.value, 0)
    reflections++
  }
  const rd = {
    setRenderTarget() {},
    clear() {},
    shadowMap: {},
    render(object) {
      assert.equal(G.uActorPass.value, Number(object === scene))
      const u = object.material?.uniforms
      if (u?.uKeep)
        frames.push([G.uFrame.value, ...u.uJitter.value.toArray(), u.uFrozen.value, u.uKeep.value])
    },
  }
  const post = picture(rd, { uniforms: {} }, { sun })
  const draw = (frozen) => post.draw(scene, water, cam, { frozen, still: true, target: {} })
  function cut() {
    post.forget()
    for (let i = 0; i < 4; i++) draw(true)
    return frames.splice(-4)
  }
  const first = cut()
  assert.deepEqual(
    first.map((f) => f.slice(-2)),
    [
      [1, 0],
      [1, 0.5],
      [1, 1 - 1 / 3],
      [1, 0.75],
    ],
  )
  draw(false)
  assert.equal(frames[0].at(-2), 0)
  assert.deepEqual(cut(), first)
  assert.equal(reflections, 9)
  rd.render = () => {
    throw new Error('interrupted draw')
  }
  assert.throws(() => draw(false), /interrupted draw/)
  assert.equal(G.uActorPass.value, 0)
})
