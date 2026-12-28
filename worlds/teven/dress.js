// What people have put on the land at Teven: clubhouse, car park, fences, bridge, stones, planting, flags, and whoever is out playing.
import * as THREE from 'three'
import { powerSpan } from '../../src/engine/overhead.js'
import { banks } from '../../src/engine/plants/banks.js'
import { clubhouse, patrons } from './club.js'
import { houses } from './cottages.js'
import { deckHeight, site } from './terrace.js'
import { arrival } from './arrival.js'
import { woodland } from './woodland.js'
import { walks } from './walks.js'
import { waterbirds } from './birds.js'
import { tees } from './tees.js'
import { pitchDistance } from './film.js'
import { crossing, bridgeBanks } from './crossing.js'
import { builder, fence, flags, lamps, pace } from '../../src/engine/build.js'
import { inside } from '../../src/engine/geo.js'
import { G, adopt, dice, soft } from '../../src/engine/shared.js'
import { vehicles } from '../../src/kit/film/vehicles.js'
import { cars, KIND } from '../../src/kit/life/cars.js'

export async function dress(W, say) {
  const { scene, ground, plan, trees } = W,
    { dist, height } = ground,
    r = dice(21),
    B = builder()
  await say('Building the clubhouse')
  const plantings = clubhouse(B, W)
  houses(B, height)

  // Eltham Road, fenced both sides through the course, open at the drive and the crossing
  const road = plan.roads.find((q) => q.main).l.filter(([x, z]) => x > -190 && x < 290 && Math.abs(z) < 330),
    gaps = [
      [46.29, 7.45, 7.34],
      [105, 92, 5],
      [118, 88, 5],
      [-163, -207, 13],
    ]
  const skip = (x, z) =>
    gaps.some(([a, b, d]) => Math.hypot(x - a, z - b) < d) || dist.water(x, z) < 0.6 || dist.road(x, z) < 1
  for (const s of [-6.2, 6.2]) fence(B, ground, road, s, { skip })
  tees(B, ground, plan.holes)
  const deckY = crossing(B, ground)
  const ledges = bridgeBanks(B, ground, plantings)
  W.floor = (x, z) => Math.max(height(x, z), deckY(x, z), deckHeight(x, z))
  const bays = arrival(B, W, plantings)
  // Fit to both focal lengths from nine. Continue the same catenary
  // towards the verge beyond the terrace sight line. Neither camera
  // locates the supports precisely.
  scene.add(powerSpan(B, ground, { from: [6.45, 20.3716, 13.6282], to: [97.29, 17.54, 159], sag: 2.754876 }))
  scene.add(B.done())
  scene.add(
    flags(
      plan.holes.slice(0, 9).map((h) => [h.pin[0], height(...h.pin), h.pin[1]]),
      undefined,
      ground,
    ),
  )

  firstPath(W, plantings)
  woodland(W)
  waterbirds(W)
  const bankside = banks(ground, { plantings, ...ledges })
  scene.add(bankside)
  W.tick.push(() => bankside.userData.update(W.cam))

  await say('Planting the beds')
  for (const b of plan.beds) {
    if (b.garden) continue
    const random = dice(Math.floor(b.at[0] * 311 + b.at[1] * 1231))
    // Open-grown seedlings, narrow upright shrubs and a few spreading
    // lower branches. Scale the crowns independently of the stems.
    if (b.stems) {
      for (const [x, z, h, kind = 'shrub', width = 0.73] of b.stems) {
        trees.add(kind, x, z, h, width * (0.9 + 0.2 * random()), random())
      }
      continue
    }
    // The long borders are much less formal. Keep the planting under
    // the sheltered second fairway sparse and leave the road verge low.
    const xs = b.l.map((p) => p[0]),
      zs = b.l.map((p) => p[1])
    const x0 = Math.min(...xs),
      x1 = Math.max(...xs),
      z0 = Math.min(...zs),
      z1 = Math.max(...zs)
    const { gap = 2.68, sheltered } = b
    const put = []
    for (let i = 0, n = (x1 - x0) * (z1 - z0) * 0.4; i < n; i++) {
      const x = x0 + random() * (x1 - x0),
        z = z0 + random() * (z1 - z0)
      if (
        !inside(b.l, x, z) ||
        dist.bed(x, z) > -Math.min(2.9, gap * 0.38) ||
        dist.road(x, z) < 2 ||
        dist.tee(x, z) < 1.4 ||
        dist.green(x, z) < 2 ||
        put.some((p) => (p[0] - x) ** 2 + (p[1] - z) ** 2 < gap * gap)
      )
        continue
      put.push([x, z])
      const upright = sheltered && random() < 0.65
      const kind = upright ? 'rain' : random() < 0.72 ? 'shrub' : 'bush'
      const h = upright ? 2.5 + random() * 1.95 : 0.65 + random() * (sheltered ? 1.68 : 0.98)
      trees.add(kind, x, z, h, (upright ? 0.48 : 0.74) + random() * 0.29, random())
    }
  }
  if (W.settings.people) {
    await say('Finding some golfers')
    const { golfers } = await import('../../src/engine/golf.js')
    // Putt from the same shelf as the cup. The ninth has three distinct tiers.
    W.crowd = golfers(W, [
      {
        do: 'swing',
        hole: 1,
        take: 'drive',
        n: 3,
        watch: [site(-20.54, -6.77), site(-19.34, -7.2)],
        carts: [site(-22.26, -8.32), site(-20.9, -8.52), site(-19.64, -8.5)],
      },
      { do: 'walk', hole: 2, n: 2, circuit: walks[2] },
      { do: 'putt', hole: 3, bearing: 3.884, n: 3 },
      { do: 'swing', hole: 4, n: 2, take: 'full' },
      { do: 'walk', hole: 4, n: 3, circuit: walks[4] },
      { do: 'putt', hole: 5, bearing: 5.491, n: 2 },
      { do: 'walk', hole: 6, n: 4, circuit: walks[6] },
      { do: 'swing', hole: 7, n: 3 },
      { do: 'putt', hole: 7, bearing: 2.19, n: 2 },
      {
        do: 'swing',
        hole: 9,
        n: 2,
        ballOffset: 0.416,
        watch: [[74.06, 99.18]],
        carts: [
          [70.75, 98.9, -0.57],
          [72.88, 98.1],
        ],
        leader: { id: 6, top: '#212224', trousers: 1.38, cap: '#ad9e87' },
      },
      {
        do: 'putt',
        hole: 9,
        take: 'putt',
        bearing: 1.539,
        n: 3,
        // Leave all three bags on the narrow area of dry turf alongside
        // the ninth, between the fringe and the stairs back up to the bar.
        carts: [
          [-56.24, 71.06, -1.51],
          [-56.69, 69.73, -1.19],
          [-56.04, 68.39, -1.37],
        ],
      },
      { do: 'stand', n: 5, spots: patrons() },
      { do: 'chip', hole: 8, n: 1, distance: pitchDistance, take: 'pitch' },
      {
        do: 'swing',
        hole: 2,
        n: 1,
        ballOffset: -0.34,
        carts: [[-122.52, 177.4, -0.6]],
        leader: { id: 1, top: '#d9ddde', trousers: 0.84, cap: '#c2d4e4' },
      },
    ])
  }
  W.tick.push(() => lamps(0.55 * soft(0.1, -0.06, G.uSun.value.y)))
  parked(W, r, bays)
}

function parked(W, r, bays) {
  const at = adopt(W.scene),
    night = { value: 0 },
    fleet = cars(at, (x) => x, night, 24, { ...vehicles, dynamic: true, cabin: true, driverSide: -1 }),
    kinds = Object.keys(KIND),
    paint = ['#e9e9e6', '#c4c7c9', '#23262b', '#7d8387', '#5d1518', '#1d2c48', '#e9e9e6', '#3b4a3e'],
    T = W.ground,
    tilt = (x, z, a) =>
      Math.atan2(
        T.height(x - Math.sin(a) * 1.4, z - Math.cos(a) * 1.4) -
          T.height(x + Math.sin(a) * 1.4, z + Math.cos(a) * 1.4),
        2.8,
      )
  const list = bays
      .filter((_, i) => i !== 6 && i !== 7 && i !== 8 && r() < 0.57)
      .map(([x, z, yaw]) => ({ x, z, a: yaw + (r() - 0.5) * 0.078 + (r() < 0.36 ? Math.PI : 0) })),
    one = () => ({
      kind: kinds[Math.floor(r() * kinds.length)],
      paint: new THREE.Color(paint[Math.floor(r() * paint.length)]),
    })
  const distanceToCar = new THREE.Vector3()
  const draw = (c, x, z, a, on, roll = 0) => {
    const y = T.height(x, z)
    const distance = W.cam.position.distanceTo(distanceToCar.set(x, y, z))
    if (distance > 700) return
    const pixels =
      (KIND[c.kind].L * W.rd.domElement.height * 0.5 * W.cam.projectionMatrix.elements[5]) /
      Math.max(1, distance)
    fleet.draw(c, x, y, z, a, {
      on,
      roll,
      pixels,
      pitch: tilt(x, z, a),
      bank: -tilt(x, z, a + Math.PI * 0.5),
    })
  }
  for (const c of list) Object.assign(c, one())
  // two cars out on Eltham Road
  const way = pace(W.ground.roads.find((q) => q.main).l, 2),
    run = [
      { s: 40, v: 15, ...one() },
      { s: way.length * 0.6, v: -14, ...one() },
    ]
  for (const m of at.children) m.castShadow = true
  W.tick.push(() => {
    night.value = soft(0.06, -0.06, G.uSun.value.y)
    fleet.begin()
    for (const c of list) draw(c, c.x, c.z, c.a, 0)
    for (const c of run) {
      const length = way.length - 1
      const step = (((c.s + c.v * W.time * 0.5) % length) + length) % length
      const i = Math.floor(step),
        p = way[i],
        q = way[i + 1],
        k = step - i
      const sign = Math.sign(c.v)
      const x = p.x + (q.x - p.x) * k + p.dz * 1.5 * sign
      const z = p.z + (q.z - p.z) * k - p.dx * 1.5 * sign
      const angle = Math.atan2(p.dx * sign, p.dz * sign)
      draw(c, x, z, angle, 1, (Math.abs(c.v) * W.time) / 0.34)
    }
    fleet.end()
  })
}

// The cut above the first path is steep. Leave a low continuous strip of
// sedges at the toe of the slope and denser trees further back on the bank.
function firstPath(W, plants) {
  const { trees, ground } = W,
    { height, dist } = ground,
    r = dice(10724)
  const clear = (x, z, span) =>
    dist.green(x, z) > span &&
    dist.tee(x, z) > span &&
    dist.fairway(x, z) > span &&
    dist.road(x, z) > span &&
    dist.path(x, z) > 0.37 &&
    dist.water(x, z) > 0.42 &&
    !(Math.abs(x + 135) < 10 && Math.abs(z - 43) < 20)
  for (const { x, z, dx, dz } of pace(ground.paths[0].l, 0.51)) {
    if (z < 84 || x < -184) continue
    for (const side of [-1, 1]) {
      if (side > 0 && z < 134 && x < -119) continue
      const step = (1.71 + 0.43 * r() + r() ** 2 * 1.65) * side
      const a = x - dz * step,
        b = z + dx * step
      if (clear(a, b, 0.38))
        plants.push([
          a,
          height(a, b),
          b,
          0.29 + r() * 0.65,
          0.9 + 1.1 * r(),
          r() * 6.28,
          r() > 0.23 ? '#feefc2' : '#eac596',
        ])
    }
    if (r() > 0.44) continue
    const gap = 3.7 + r() ** 2 * 6.23
    const X = x + dz * gap,
      Z = z - dx * gap
    if (!clear(X, Z, 1.04)) continue
    const h = 0.7 + r() ** 1.75 * 3.46
    trees.add(h > 2 ? 'bush' : 'shrub', X, Z, h, 1.04 + r() * 0.74, r())
    if (r() < 0.25 && x < -107) {
      const a = X + dz * 6,
        b = Z - dx * 6
      if (clear(a, b, 2.6)) trees.add(r() > 0.3 ? 'rain' : 'camphor', a, b, 8.9 + r() * 8, 1.09, r())
    }
  }
  for (const [x, z, h] of [
    [-132, 132, 4.2],
    [-127, 130, 4.6],
    [-124, 137, 3.5],
    [-118, 126, 3.8],
    [-116, 118, 4.4],
    [-137, 161, 4.1],
    [-95, 105, 5.4],
    [-136, 86, 6.1],
  ]) {
    if (clear(x, z, 0.4)) trees.add('bush', x, z, h, 0.89, r())
  }
  for (let i = 0; i < 190; i++) {
    const u = -31 - r() * 23,
      v = -12 + (u + 31) * 0.43 + 7.6 * r()
    const [x, z] = site(u, v)
    if (!clear(x, z, 0.42)) continue
    plants.push([x, height(x, z), z, 0.34 + r() * 0.44, 0.86 + 0.36 * r(), r() * 6.28, '#ffffe2'])
    if (r() < 0.14) trees.add('shrub', x, z, 0.48 + 0.87 * r(), 1.31, r())
  }
}
