import { test } from 'node:test'
import assert from 'node:assert/strict'
import { Vector3 } from 'three'
import { filmTerrain, terrainLevels } from '../src/engine/terrain-lod.js'
import { tuftCentre } from '../src/engine/grass.js'
import { indexSurvey } from '../src/engine/geo.js'
import { plan } from '../worlds/teven/recipe.js'
import teven from '../public/worlds/teven/geo.json' with { type: 'json' }

const pose = (x, y, z) => ({ eye: new Vector3(x, y, z), fov: 42 })

test('one terrain mesh covers a whole move, even between widely spaced camera samples', () => {
  const path = [pose(-192, 19, 21), pose(224, 19, 21), pose(280, 32, -41), pose(20, 220, -220)]
  const ground = () => 18
  const span = 9600
  const tiles = filmTerrain(path, ground, span)
  assert.deepEqual(tiles, filmTerrain(path.toReversed(), ground, span))
  assert.equal(filmTerrain([], ground, span), null)
  for (let x = -192; x < 224; x += 11) {
    const hit = tiles.find((t) => x >= t.x && x < t.x + t.size && 21 >= t.z && 21 < t.z + t.size)
    assert.equal(hit?.depth, terrainLevels)
  }
  const air = filmTerrain(path.slice(2), ground, span)
  assert(Math.max(...air.map((t) => t.depth)) < terrainLevels)
})

test('film terrain covers the map exactly once and stitches every change of resolution', () => {
  const path = [pose(-350, 9, 310), pose(140, 0.4, -210), pose(180, 41, -170), pose(380, 7, 220)]
  const tiles = filmTerrain(path, () => 0, 9600)
  const size = 1 << terrainLevels
  const cells = new Uint8Array(size ** 2)
  let count = 0
  for (const { i, j, depth } of tiles) {
    const n = size >> depth
    for (let y = j * n; y < (j + 1) * n; y++) cells.fill(depth + 1, y * size + i * n, y * size + (i + 1) * n)
    count += n * n
  }
  assert.equal(count, cells.length)
  assert(!cells.includes(0))
  for (const { i, j, depth, edges } of tiles) {
    const n = size >> depth
    const x = i * n
    const z = j * n
    const check = (u, v, flag) => {
      const next = u < 0 || v < 0 || u >= size || v >= size ? depth : cells[v * size + u] - 1
      assert(Math.abs(next - depth) <= 1)
      assert.equal(Boolean(edges & flag), next < depth)
    }
    for (let k = 0; k < n; k++) {
      check(x - 1, z + k, 1)
      check(x + n, z + k, 2)
      check(x + k, z - 1, 4)
      check(x + k, z + n, 8)
    }
  }
})

test('a short dolly keeps its blades while a long route follows the camera', () => {
  const track = [pose(-28.38, 7.97, -122.37), pose(-27.62, 8.07, -121.63)]
  const centre = tuftCentre(track)
  assert(centre.distanceTo(new Vector3(-28, 8.02, -122)) < 1e-8)
  assert.deepEqual(centre, tuftCentre(track.toReversed()))
  assert.equal(tuftCentre([...track, pose(-24, 8.07, -121)]), null)
  assert.equal(tuftCentre([]), null)
})

test('the ninth run-up meets the low shelf without cutting into the green or sand', () => {
  const course = plan(indexSurvey(teven))
  const green = course.greens.find((g) => g.hole === 9)
  const [x, z] = green.at
  const [dx, dz] = green.dir
  // Samples along the front apron before the extended fairway pass.
  const original = [11.87, 12.15, 12.41, 12.73, 13.83, 15.03, 15.36]
  const graded = original.map((h, i) => {
    const u = -24 + i * 2
    return course.grade(x + dx * u, z + dz * u, h)
  })
  for (let i = 1; i < graded.length; i++) {
    const slope = (graded[i] - graded[i - 1]) / 2
    assert(slope > 0 && slope < 0.32)
  }
  assert.equal(graded.at(-1), original.at(-1))
  for (const polygon of [green, ...course.bunkers]) {
    for (const [u, v] of polygon.l) {
      if (Math.hypot(u - x, v - z) > 30) continue
      assert.equal(course.grade(u, v, 15), 15)
    }
  }
})
