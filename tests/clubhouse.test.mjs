import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import * as THREE from 'three'
import { unpackSurvey } from '../src/engine/geo.js'
import { gradeTerrain } from '../src/engine/ground.js'
import { plan } from '../worlds/teven/recipe.js'
import { floorShadow } from '../worlds/teven/floor-shadow.js'
import { grade, HOUSE, landing, landingEdge, landingMargin, site } from '../worlds/teven/terrace.js'

const pose = new THREE.Matrix4().makeRotationY(HOUSE.a).setPosition(HOUSE.x, HOUSE.y, HOUSE.z)
const inverse = pose.clone().invert()

function project(...points) {
  const parts = new THREE.Group()
  const geometry = new THREE.BufferGeometry().setFromPoints(points.map((p) => new THREE.Vector3(...p)))
  parts.add(new THREE.Mesh(geometry.applyMatrix4(pose)))
  return floorShadow(parts, inverse).image
}

test('floor contact follows the rotated furniture and softens with height', () => {
  const foot = [-5.73, 0.14, 7.38]
  const seat = [2.13, 0.78, 6.85]
  const map = project(foot, seat)
  const sample = ([x, , z], dx = 0) => {
    const u = Math.floor(((x + dx + 14) / 28) * map.width)
    const v = Math.floor((z / 10) * map.height)
    return map.data[v * map.width + u]
  }
  assert(sample(foot) > sample(seat))
  assert(sample(foot) > sample(foot, 0.07))
  assert.equal(sample(foot, 0.2), 0)
  assert(sample(seat, 0.2) > 0)
  assert.equal(sample(seat, 0.6), 0)
  assert.deepEqual(map.data, project(foot, foot, seat).data)
})

test('ceiling, plants outside the windows and buried geometry leave the floor clear', () => {
  const map = project([4, 3.26, 5], [-1.4, 0.14, 9.85], [0, -0.1, 5])
  assert(map.data.every((x) => x === 0))
})

test('the first tee supports every barrel and falls inside the stepped retaining wall', () => {
  const survey = unpackSurvey(
    JSON.parse(readFileSync('public/worlds/teven/geo.json')),
    Uint8Array.from(readFileSync('public/worlds/teven/geo.bin')).buffer,
  )
  const { height } = gradeTerrain(survey, plan(survey)).surface
  for (const [u, v] of landing.barrels) {
    // Sample the interpolated course surface right around the base.
    // A centre-only check misses the downhill side of a barrel.
    const base = height(...site(u, v))
    assert.ok(Math.abs(base - landing.height) < 0.001)
    for (let i = 0; i < 96; i++) {
      const a = (i * Math.PI) / 48
      const radius = landing.barrelHeight * 0.31
      const [x, z] = site(u + radius * Math.sin(a), v + radius * Math.cos(a))
      assert.ok(Math.abs(height(x, z) - base) < 0.001)
    }
  }
  const path = landingEdge()
  for (let i = 1; i < path.length; i++) {
    const [u, v] = path[i - 1],
      [x, z] = path[i]
    for (let k = 0; k <= 10; k++) {
      const margin = landingMargin(u + ((x - u) * k) / 10, v + ((z - v) * k) / 10)
      assert(Math.abs(margin) < 1e-6)
    }
  }
  assert(grade(...site(landing.end + 0.52, -4), 26) < landing.height - 3)
  assert(grade(...site(landing.end - 0.52, -4), 22) === landing.height)
})
