import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import * as THREE from 'three'
import { unpackSurvey } from '../src/engine/geo.js'
import { gradeTerrain } from '../src/engine/ground.js'
import { planFilm } from '../src/engine/film.js'
import { IMPACT, radius } from '../src/engine/ball.js'
import { tour } from '../tools/tour.mjs'
import { plan } from '../worlds/teven/recipe.js'
import { views } from '../worlds/teven/views.js'
import { floorShadow } from '../worlds/teven/floor-shadow.js'
import {
  deckHeight,
  grade,
  HOUSE,
  landing,
  landingEdge,
  landingMargin,
  site,
} from '../worlds/teven/terrace.js'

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

let world
function teeAndClubhouse() {
  if (world) return world
  const survey = unpackSurvey(
    JSON.parse(readFileSync('public/worlds/teven/geo.json')),
    Uint8Array.from(readFileSync('public/worlds/teven/geo.bin')).buffer,
  )
  const course = plan(survey)
  const { height } = gradeTerrain(survey, course).surface
  world = {
    id: 'teven',
    plan: course,
    settings: { people: true },
    trees: { list: [] },
    crowd: {},
    floor: (x, z) => Math.max(height(x, z), deckHeight(x, z)),
    weather: 'coastal',
  }
  return world
}

test('the first tee supports every barrel and falls inside the stepped retaining wall', () => {
  const { floor: height } = teeAndClubhouse()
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

test('the lens and the sight line to the ball clear the barrels and the rail before impact', () => {
  const W = teeAndClubhouse()
  const [approach, drive] = planFilm(
    W,
    views(W),
    tour,
    ['descent', 'drive', 'first', 'creek'],
    30,
    new URLSearchParams(),
  )
  const path = landingEdge()
  const base = landing.height - HOUSE.y
  const obstacles = path.slice(1).map(([u, v], i) => {
    const [x, z] = path[i]
    return new THREE.Box3()
      .setFromPoints([
        new THREE.Vector3(x, base, z),
        new THREE.Vector3(u, base + landing.coping + landing.rail, v),
      ])
      .expandByScalar(0.027)
  })
  for (const [x, z] of landing.barrels) {
    const r = landing.barrelHeight * 0.31
    obstacles.push(
      new THREE.Box3(
        new THREE.Vector3(x - r, base, z - r),
        new THREE.Vector3(x + r, base + landing.barrelHeight, z + r),
      ),
    )
  }
  const contact = IMPACT - drive.clock
  const b = drive.frame(contact / drive.seconds, contact).ball
  const target = new THREE.Vector3(b.x, b.y, b.z).applyMatrix4(inverse)
  for (let i = 0; i <= 420; i++) {
    const dt = contact - i / 120
    const eye = (
      dt < 0
        ? approach.frame(1 + dt / approach.seconds, approach.seconds + dt)
        : drive.frame(dt / drive.seconds, dt)
    ).eye
      .clone()
      .applyMatrix4(inverse)
    const ray = new THREE.Ray(eye, target.clone().sub(eye).normalize())
    for (const box of obstacles) {
      assert(box.distanceToPoint(eye) > 0.28, 'camera too close at ' + dt)
      const hit = ray.intersectBox(box.clone().expandByScalar(radius), new THREE.Vector3())
      assert(!hit || eye.distanceTo(hit) > eye.distanceTo(target), 'sight line blocked at ' + dt)
    }
  }
})

test('the dusk shot frames the shop and terrace and rises continuously into the final aerial', () => {
  const W = teeAndClubhouse()
  const facade = []
  for (const sign of [-1, 1]) {
    for (const [u, y, v] of [
      [13.94, 3.83, 10.41],
      [13, -1.29, 11.5],
    ]) {
      facade.push(new THREE.Vector3(sign * u, y, v).applyMatrix4(pose))
    }
  }
  const camera = new THREE.PerspectiveCamera(42, 16 / 9, 0.01, 2000)
  for (const rate of [12, 24, 30, 60]) {
    const [house, last] = planFilm(W, views(W), tour, ['house', 'last'], rate, new URLSearchParams())
    assert.equal(house.blendOut, 0)
    assert.equal(last.blendIn, 0)
    assert.equal(last.continuous, true)
    assert.equal(last.simTime, house.simTime + house.seconds)
    assert.deepEqual(house.frame(1), last.frame(0))
    let previous, velocity, look
    for (const shot of [house, last]) {
      for (let i = 0; i < shot.frames; i++) {
        const { eye, aim, fov } = shot.frame(i / shot.frames)
        const direction = aim.clone().sub(eye).normalize()
        if (previous) {
          const v = eye.clone().sub(previous).multiplyScalar(rate)
          if (velocity) assert(v.distanceTo(velocity) * rate < 8, 'sudden acceleration')
          assert(v.length() < 35 && v.length() > 1, 'camera speed')
          assert(direction.angleTo(look) * rate < 0.18, 'abrupt pan')
          velocity = v
        }
        previous = eye
        look = direction
        if (shot === house) {
          camera.position.copy(eye)
          camera.fov = fov
          camera.updateProjectionMatrix()
          camera.lookAt(aim)
          camera.updateMatrixWorld()
          for (const p of facade) {
            const { x, y, z } = p.clone().project(camera)
            assert(Math.max(Math.abs(x), Math.abs(y)) < 1 && z < 1, 'cropped clubhouse')
          }
        }
      }
    }
    assert(previous.y > 80)
  }
})
