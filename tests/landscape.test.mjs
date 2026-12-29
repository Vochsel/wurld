import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync, existsSync, readdirSync } from 'node:fs'
import { PerspectiveCamera, Vector3 } from 'three'
import { infinityRadius } from '../src/engine/lens.js'
import { reader, field, indexSurvey, inside, resample } from '../src/engine/geo.js'
import { landscape, proceduralSurvey } from '../src/engine/survey.js'
import { rail } from '../src/engine/track.js'
import { sunAt } from '../src/engine/sun.js'
import { clockLabel, daylightBounds } from '../src/viewer/daylight.js'
import { stones } from '../src/engine/masonry.js'
import { pace } from '../src/engine/build.js'
import { KINDS, grow } from '../src/engine/plants/grow.js'
import { recipes, sites } from '../src/worlds.js'
import { plan, views } from '../worlds/teven/recipe.js'
import { survey, plan as valley } from '../worlds/fernwater/recipe.js'
import { ballFlight, IMPACT, strokePose, swing } from '../src/engine/swing.js'

const read = (path) => JSON.parse(readFileSync(path, 'utf8'))
const epsilon = (a, b, e = 1e-6) =>
  assert.ok(Number.isFinite(a) && Math.abs(a - b) < e, `${a} differs from ${b}`)
const teven = read('public/worlds/teven/geo.json')
const numbers = readFileSync('public/worlds/teven/geo.bin')
const course = plan(indexSurvey(teven))

test('baked grid and feature coordinates agree with the Teven recipe', () => {
  const bytes = { uint8: 1, int16: 2, float32: 4 }
  let last = 0
  for (const [name, part] of Object.entries(teven.parts)) {
    const [rows, columns] = part.shape
    assert.equal(columns, name === 'trees' ? 4 : rows)
    assert.equal(part.at, last)
    last += Math.ceil((rows * columns * bytes[part.type]) / 4) * 4
  }
  assert.equal(last, numbers.length)
  assert.equal(teven.lat, sites.teven.lat)
  assert.equal(teven.lng, sites.teven.lng)
  assert.equal(course.holes.filter((h) => h.n <= 9).length, 9)
  for (const green of course.greens.filter((g) => g.hole)) {
    const h = course.holes[green.hole - 1]
    assert(inside(green.l, ...h.pin))
    epsilon(Math.hypot(...h.dir), 1)
  }
  assert(course.creeks.some((c) => c.main))
  assert(course.trees.every((t) => KINDS.includes(t.k)))
})

test('ground interpolation uses cell centres, clamps edges and agrees with batched resampling', () => {
  const r = reader({
    data: Int16Array.from([10, 20, 30, 40, 50, 60, 70, 80, 90]),
    shape: [3, 3],
    span: 6,
    scale: 0.1,
  })
  epsilon(r.linear(-2, -2), 1)
  epsilon(r.linear(1, -1), 4)
  epsilon(r.linear(90, -23), 3)
  for (const [span, n] of [
    [3, 10],
    [9, 23],
  ]) {
    const a = r.raster(span, n)
    for (let j = 0; j < n; j++)
      for (let i = 0; i < n; i++) {
        epsilon(a[j * n + i], r.cubic(((i + 0.5) / n - 0.5) * span, ((j + 0.5) / n - 0.5) * span), 2e-6)
      }
  }
})

test('distance fields agree with a concave polygon and interpolate heights along paths', () => {
  const polygon = [
    [-4, -4],
    [4, -4],
    [4, 4],
    [0, 4],
    [0, 0],
    [-4, 0],
  ]
  const d = field(10, 10, 3).areas([polygon])
  for (let j = 0; j < 10; j++)
    for (let i = 0; i < 10; i++) {
      assert.equal(d[j * 10 + i] < 0, inside(polygon, i - 4.5, j - 4.5))
    }
  const l = field(11, 11, 4).lines([
    {
      l: [
        [-4, 1],
        [4, 1],
      ],
      v: [8, 16],
      w: 1,
    },
  ])
  epsilon(l.d[6 * 11 + 5], -1)
  epsilon(l.v[6 * 11 + 5], 12)
  epsilon(l.d[8 * 11 + 5], 1)
  assert.deepEqual(
    resample(
      [
        [0, 0],
        [0, 0],
        [0, 3],
      ],
      2,
    ),
    [
      [0, 0],
      [0, 2],
      [0, 3],
    ],
  )
  assert.deepEqual(
    resample(
      [
        [0, 0],
        [0, 2],
        [0, 4],
      ],
      2,
    ),
    [
      [0, 0],
      [0, 2],
      [0, 4],
    ],
  )
  assert.deepEqual(resample([], 2), [])
  assert.throws(
    () =>
      resample(
        [
          [0, 0],
          [1, 2],
        ],
        0,
      ),
    RangeError,
  )
  assert.throws(
    () =>
      pace(
        [
          [0, 0],
          [1, 2],
        ],
        -1,
      ),
    RangeError,
  )
  assert.deepEqual(
    pace(
      [
        [0, 1],
        [0, 1],
        [0, 3],
      ],
      2,
    ),
    [
      { x: 0, z: 1, dx: 0, dz: 1 },
      { x: 0, z: 3, dx: 0, dz: 1 },
    ],
  )
})

test('generated landscapes repeat by seed and can run with no features or trees', () => {
  const a = survey({ seed: 0 }),
    b = survey({ seed: 0 }),
    c = survey({ seed: 4242 })
  for (const k of ['near', 'far', 'canopy', 'trees', 'cover'])
    assert.deepEqual(a.parts[k].data, b.parts[k].data)
  assert.notDeepEqual(a.parts.trees.data.slice(0, 4), c.parts.trees.data.slice(0, 4))
  assert.notDeepEqual(valley(b).creeks[0].l[0], valley(c).creeks[0].l[0])
  const plain = proceduralSurvey({ id: 'empty', spacing: 40 })
  assert.equal(plain.parts.trees.data.length, 0)
  assert.equal(plain.features.length, 0)
  assert.deepEqual(landscape().holes, [])
  assert.throws(() => proceduralSurvey({ id: 'bad', spacing: 0 }))
})

test('course daylight covers the summer sun from east to west in local time', () => {
  const { lat, lng } = teven
  const [a, noon, b] = daylightBounds(course.start, lat, lng)
  assert(a < 360 && noon > 720 && noon < 810 && b > 19 * 60)
  const sun = (h) => sunAt(Date.parse(course.start.day + 'T00:00:00Z') + (h - 11) * 36e5, lat, lng)
  assert(sun(7).x > 0.8 && sun(19).x < -0.8)
  assert(sun(noon / 60).y > 0.97)
  assert.equal(clockLabel(0), '12:00 am')
  assert.equal(clockLabel(720), '12:00 pm')
  assert.equal(clockLabel(438), '7:18 am')
})

test('all nine guides have an aim, a complete registration and a continuous flight', () => {
  const report = read('worlds/teven/registration.json')
  const raw = read('worlds/teven/flights.json')
  assert.equal(
    Object.values(report).reduce((n, v) => n + v.frames, 0),
    731,
  )
  const W = { floor: () => 4, plan: course, trees: { list: [] }, settings: { people: true } }
  const { places, stops } = views(W)
  assert.equal(new Set(places.map((p) => p.key)).size, places.length)
  assert.equal(stops.length, 9)
  assert.equal(
    stops.reduce((total, s) => total + s.metres, 0),
    1705,
  )
  assert.equal(
    stops.reduce((total, s) => total + s.hole.par, 0),
    31,
  )
  for (const { key, route, hole } of stops) {
    assert.equal(raw[key].length, 17)
    assert(report[key].errorPx < 1 && report[key].medianVerticalM < 1.5)
    let prev
    for (let i = 0; i <= 200; i++) {
      const { eye, aim, fov } = route.frame(i / 200)
      assert(Number.isFinite(eye.distanceTo(aim)) && eye.distanceTo(aim) > 1)
      assert(eye.y >= 8.6 && fov > 32)
      if (prev) assert((eye.distanceTo(prev) * 200) / route.duration < 14)
      prev = eye
    }
    const a = route.frame(1).aim
    epsilon(a.x, hole.pin[0])
    epsilon(a.z, hole.pin[1])
  }
})

test('a 50 mm lens resolves the focal plane and scales the defocus disc with aperture', () => {
  const camera = new PerspectiveCamera(42, 16 / 9)
  camera.setFocalLength(50)
  camera.focus = 5
  const radius = infinityRadius(camera, 1080, 2)
  epsilon(radius, (0.5 * 50 * 50 * 1080) / (2 * (5000 - 50) * camera.getFilmHeight()))
  epsilon(infinityRadius(camera, 1080, 4), radius * 0.5)
  epsilon(infinityRadius(camera, 720, 2), (radius * 2) / 3)
  assert.equal(infinityRadius(camera, 1080, 0), 0)
  camera.focus = 0
  assert.equal(infinityRadius(camera, 1080, 2), 0)
})

test('camera rail climbs over a crown without dropping the target', () => {
  const W = { floor: () => 0, trees: { list: [[0, 0, 0, 20, 0, 1]] } }
  const route = rail(
    W,
    [
      [-85, 6, 0],
      [0, 6, 0],
      [85, 6, 0],
    ],
    new Vector3(108, 0, 0),
  )
  assert(route.frame(0.5).eye.y > 22)
  assert(route.frame(0.1).eye.y < route.frame(0.4).eye.y)
})

test('every generated plant has finite vertices and complete normals at both detail levels', () => {
  for (const k of KINDS)
    for (const detail of [0, 1]) {
      const g = grow(k, 1, detail)
      g.computeBoundingBox()
      assert(g.boundingBox.max.y > g.boundingBox.min.y)
      for (const a of Object.values(g.attributes)) {
        assert.equal(a.count, g.attributes.position.count, k)
        assert(a.array.every(Number.isFinite), k)
      }
      assert(g.attributes.normal.count > 0)
      g.dispose()
    }
})

test('stone faces cover the full profile without missing slivers', () => {
  const polys = stones(8.64, 0.57, { size: 0.291, seed: 515 })
  const area = polys.reduce(
    (s, p) =>
      s +
      Math.abs(
        p.reduce((a, [x, y], i) => {
          const [u, v] = p[(i + 1) % p.length]
          return a + x * v - y * u
        }, 0),
      ) /
        2,
    0,
  )
  epsilon(area, 8.64 * 0.57)
})

test('both hands stay attached and the club head meets the ball at impact', () => {
  const X = new Float32Array(90)
  X.set([0.18, 1.34, 0.25], 45)
  X.set([-0.18, 1.34, 0.25], 75)
  for (const putt of [false, true]) {
    const offset = putt ? 0.64 : 0.95
    for (const y of [-0.065, 0.0214, 0.13]) {
      const pose = strokePose(IMPACT, putt, offset, y)
      const called = []
      pose.grasp({
        X,
        arm: [0.31, 0.28],
        hand: (bone, x, y, z) => {
          called.push(bone)
          assert(Number.isFinite(x + y + z))
        },
      })
      assert.deepEqual(called, [15, 25])
      const { hands, dir, length } = pose.club
      const end = hands.clone().addScaledVector(dir, length)
      epsilon(end.distanceTo(new Vector3(0, y, offset)), 0)
    }
    for (let t = 0; t < 10.5; t += 0.025) epsilon(swing(t, putt).dir.length(), 1)
  }
})

test('ball flight, both bounces and roll keep advancing to the landing point', () => {
  for (const distance of [89, 153, 210]) {
    let last = 0
    for (let i = 0; i < 1000; i++) {
      const { run, up } = ballFlight(i * 0.01, distance)
      assert(up >= 0 && run >= last && run <= distance + 1e-6)
      last = run
    }
    epsilon(last, distance)
    epsilon(ballFlight(10, distance).up, 0)
  }
})

test('the registry and local globe and actor assets form a standalone tree', async () => {
  for (const [id, site] of Object.entries(sites)) {
    assert.equal(id, site.id)
    const recipe = await recipes[id]()
    assert.equal(typeof recipe.views, 'function')
    if (site.kind === 'venue') assert(existsSync('public/worlds/' + id + '/geo.json'))
    else assert(recipe.survey || existsSync('public/worlds/' + id + '/geo.bin'))
    if (site.earth)
      for (const k of ['area', 'detail', 'terrain', 'region', 'district']) {
        assert(existsSync('public/earth/' + id.slice(0, 8) + '-' + k + '.webp'))
      }
  }
  for (const k of ['clouds', 'day', 'relief']) assert(existsSync('public/earth/' + k + '.webp'))
  const people = readdirSync('public/people')
  for (const img of people.filter((k) => k.endsWith('.webp'))) {
    const name = img.replace('_Linen', '').replace('.webp', '.bin')
    assert(people.includes(name), img)
  }
})

test('seasonal sun positions use local site time, including daylight saving', async () => {
  const { siteDay } = await import('../src/engine/conditions.js')
  const teven = { day: '2026-12-28', offset: 11, zone: 'Australia/Sydney' }
  const summer = siteDay(teven, '2026-12-21'),
    winter = siteDay(teven, '2026-06-21')
  assert.equal(winter.offset, 10)
  assert.equal(summer.offset, 11)
  assert.deepEqual(siteDay(teven, '2026-02-29'), teven)
  assert.equal(siteDay({ offset: 5.75 }, '2026-06-21').offset, 5.75)
  assert.equal(siteDay({ zone: 'UTC' }, '2026-06-21').offset, 0)
  const hours = (date) => {
    const [rise, , set] = daylightBounds(date, -28.80635, 153.4839)
    return (set - rise) / 60
  }
  assert(hours(summer) > hours(winter) + 2)
})
