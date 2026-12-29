import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { Vector3 } from 'three'
import { chaikin, indexSurvey, inside, reader, resample } from '../src/engine/geo.js'
import { HABIT, KINDS } from '../src/engine/plants/grow.js'
import { fairwayWalk } from '../src/engine/players/company.js'
import { sunAt } from '../src/engine/sun.js'
import { plan, views } from '../worlds/teven/recipe.js'
import { walks } from '../worlds/teven/walks.js'
import { woodland } from '../worlds/teven/woodland.js'

const geo = indexSurvey(JSON.parse(readFileSync('public/worlds/teven/geo.json')))
const course = plan(geo)
const bytes = readFileSync('public/worlds/teven/geo.bin')
for (const name of ['near', 'trees']) {
  const grid = geo.parts[name]
  grid.data = new Int16Array(bytes.buffer, bytes.byteOffset + grid.at, grid.shape[0] * grid.shape[1])
}
const raw = reader(geo.parts.near).cubic
const height = (x, z) => course.grade(x, z, raw(x, z))

// Mask the entire site against automatic infill to isolate the landmarks.
// These specimens bypass the normal checks made when scattering trees.
const keys = ['green', 'fairway', 'bunker', 'tee', 'road', 'path', 'bed', 'water']
const dist = Object.fromEntries(keys.map((k) => [k, () => -1]))
const list = []
const add = (k, x, z, h, w = 1) => list.push([x, height(x, z), z, h, 0, w, k])
for (const { k, x, z, h, w } of course.trees) add(k, x, z, h, w)
woodland({ geo, trees: { list, add }, ground: { height, dist }, plan: course })
const islands = course.beds.filter((b) => b.stems)
// Use the widest crown that dress() can generate at each stem for
// the route, ground and bridge sunlight checks below.
for (const { stems } of islands) {
  for (const [x, z, h, kind = 'shrub', width = 0.73] of stems) add(kind, x, z, h, 1.1 * width)
}

test('the shared planting strip stays between the fourth and seventh fairways', () => {
  const shared = islands.filter((b) => b.at[0] > 50)
  assert(shared.length >= 3)
  for (const { l } of shared) {
    for (const [x, z] of l) {
      assert(!course.fairways.some((f) => inside(f.l, x, z)), `mulch in fairway at ${x}, ${z}`)
    }
  }
})

test('young stems leave a clear margin of mulch and space for the walking groups', () => {
  for (const { l, stems } of islands) {
    const edge = resample([...l, l[0]], 0.15)
    for (const [x, z] of stems) {
      assert(inside(l, x, z) && edge.every(([a, b]) => Math.hypot(x - a, z - b) > 1.1), `stem at ${x}, ${z}`)
    }
  }
  const plants = islands.flatMap((b) => b.stems)
  for (const [hole, n] of [
    [4, 3],
    [6, 4],
  ]) {
    const h = course.holes[hole - 1]
    // Sample both outer lanes around the full circuit, including the
    // tight turn beside the planting on four.
    for (const i of [0, n - 1]) {
      const path = fairwayWalk({
        h,
        n,
        i,
        dir: h.dir,
        side: [-h.dir[1], h.dir[0]],
        circuit: walks[hole],
        across: (i ? 1 : -1) * (1.2 * (n - 1) + 0.5),
        look: { size: 1 },
        start: 0,
        off: i,
        step: 1,
      })
      for (let t = 0; t < 400; t += 0.25) {
        const { x, z } = path(t)
        for (const [a, b, height, kind = 'shrub', width = 0.73] of plants) {
          const radius = height * width * HABIT[kind].wide * 0.75
          assert(Math.hypot(x - a, z - b) > radius + 1.5, `walk on ${hole} enters crown at ${a}, ${b}`)
        }
      }
    }
  }
})

test('landmark trunks clear the greens, tees, buildings, paths and water', () => {
  const lines = ['roads', 'paths', 'creeks'].flatMap((name) =>
    course[name].map(({ l, w }) => ({
      points: resample(chaikin(l, name === 'creeks' ? 1 : 2, false), 0.5),
      w,
      name,
    })),
  )
  for (const [x, y, z, h, , w, k] of list) {
    const tree = `${k} at ${x}, ${z}`
    assert(KINDS.includes(k) && h > 0 && w > 0 && Number.isFinite(y), tree)
    for (const area of ['tees', 'greens', 'bunkers', 'pads']) {
      assert(!course[area].some((a) => inside(a.l, x, z)), `${tree} in ${area}`)
    }
    for (const { points, w, name } of lines) {
      assert(!points.some(([a, b]) => (x - a) ** 2 + (z - b) ** 2 < (w + 0.15) ** 2), `${tree} in ${name}`)
    }
  }
})

test('the black and white flights clear landmark crowns on the surveyed terrain', () => {
  const { tees } = views({ plan: course, trees: { list }, floor: height, settings: {} })
  for (const [name, round] of Object.entries(tees)) {
    for (const { key, route } of round.stops) {
      for (let i = 0; i <= 240; i++) {
        const { eye } = route.frame(i / 240)
        for (const [x, y, z, h, , w, k] of list) {
          if (eye.y > y + h + 1.5) continue
          const radius = h * w * 0.54 + 1.5 // same crown allowance as rail()
          if ((eye.x - x) ** 2 + (eye.z - z) ** 2 < radius * radius)
            assert.fail(`${name} ${key} enters ${k} at ${x}, ${z} on frame ${i}`)
        }
      }
    }
  }
})

test('the tall trees beyond three leave a path for morning light onto the stone bridge', () => {
  // At the opening hour a 30 m tree can shade more than 90 m of turf.
  // Check the central section of each crown with an ellipsoid in its
  // natural proportions. Fine branches can still cast moving shadows.
  const sun = sunAt(Date.parse('2026-12-28T07:18:00+11:00'), geo.lat, geo.lng)
  const bridge = new Vector3(68.06, height(68.06, 142.35) + 1.36, 142.35)
  for (const [x, y, z, h, , w, k] of list) {
    const r = 0.45 * h * w * (HABIT[k].wide ?? 0.6)
    const radii = new Vector3(r, 0.38 * h, r)
    const centre = new Vector3(x, y + 0.64 * h, z).sub(bridge).divide(radii)
    const ray = sun.clone().divide(radii).normalize()
    const closest = centre.addScaledVector(ray, -Math.max(0, centre.dot(ray)))
    assert(closest.lengthSq() > 1, `${k} at ${x}, ${z} shades the bridge`)
  }
})
