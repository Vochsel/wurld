// Entrance, parking and landscaping. The axis runs from the mapped road
// junction to the first turn. In this frame +u is left on arrival, +v inward.
import * as THREE from 'three'
import { plantedRow } from '../../src/engine/plants/rows.js'
import { facing } from '../../src/engine/masonry.js'
import { dice, lerp } from '../../src/engine/shared.js'
import { crest } from './crest.js'
import { builder, rocks } from '../../src/engine/build.js'

const angle = -Math.atan2(12.47, 8.96)
const c = Math.cos(angle),
  s = Math.sin(angle)
const toSite = (u, v) => [46.29 + c * u + s * v, 7.45 - s * u + c * v]
const coords = (x, z) => [(x - 46.29) * c - (z - 7.45) * s, (x - 46.29) * s + (z - 7.45) * c]
const area = (points) => points.map(([u, v]) => toSite(u, v))

export function access(geo) {
  const trail = (id) => geo.find((f) => f.id === id)[0].l
  const main = trail(469866627)
  const loop = trail(1137374302)
  // Exclude the cart-only section beyond the turn behind the clubhouse.
  const drive = main.slice(0, main.findIndex(([x]) => x < -104) + 1)
  const forecourt = {
    l: area([
      [-1.9, 11.4],
      [-5, 14],
      [-19.5, 14],
      [-19.5, 33.1],
      [-1.9, 34.9],
    ]),
    at: toSite(-10, 24),
    park: true,
    ease: 2.3,
    surface(x, z) {
      const [u, v] = coords(x, z)
      return 6.44 + 0.022 * (v - 15) - 0.015 * u
    },
  }
  // The upper parking strip slopes with the drive. Place individual cars on
  // the same surface as the pavement instead of levelling the whole hillside.
  const bays = {
    l: [
      [-21, 20.86],
      [5, 19.26],
      [7, 25.7],
      [-21, 29.8],
    ],
    at: [-10, 24],
    park: true,
    ease: 2.3,
    surface(x, z) {
      return 7.75 - 0.07 * x + 0.007 * Math.min(0, x + 8) ** 2 + 0.018 * (z - 23)
    },
  }
  return {
    roads: [
      { l: drive, w: 2.39 },
      { l: loop, w: 2.18 },
    ],
    pads: [forecourt, bays],
    beds: [
      [
        [2.28, 4.65],
        [4.13, 5.5],
        [12.2, 5.82],
        [14, 7.1],
        [11, 10.68],
        [3.1, 9.1],
      ],
      [
        [-2.28, 4.8],
        [-8.2, 5.5],
        [-19.3, 5.8],
        [-19.3, 11.7],
        [-4.8, 10.6],
        [-2.55, 8.25],
      ],
      [
        [-20, 6.7],
        [-116, 7.2],
        [-119, 10.2],
        [-21, 11.2],
      ],
      [
        [50, 7.06],
        [64, 7.66],
        [72, 10.18],
        [55, 12],
      ],
      [
        [-21, 10],
        [-113, 11],
        [-115, 48],
        [-104, 69],
        [-67, 67],
        [-24, 38],
      ],
    ].map((l) => ({ l: area(l), garden: true })),
  }
}

const palette = ['#aaa08f', '#a29f98', '#aea9a3', '#ac875e', '#87847c', '#bbb8b5', '#968d85']
function drain(B, y) {
  // A strip of rounded gravel between the first row of cars and the
  // drive. Fit the bed to the slope in short lengths, just above the seal.
  const r = dice(4428)
  const rock = new THREE.IcosahedronGeometry(1, 0)
  for (let i = 0; i < 28; i++) {
    const v = 8.563 + i * 0.749,
      v2 = v + 0.751
    const run = (u, h, w, tint) =>
      B.beam('bitumen', tint, [u, y(u, v) + h, v], [u, y(u, v2) + h, v2], w, 0.062)
    run(-2.579, -0.013, 0.435, '#645142')
    run(-2.343, -0.006, 0.034, '#453e36')
    run(-2.811, -0.006, 0.034, '#453e36')
    for (let row = 0; row < 5; row++)
      for (let j = 0; j < 8; j++) {
        const u = -2.768 + row * 0.092 + 0.033 * r(),
          z = v + (r() * 0.68 + j) * 0.093
        const size = 0.041 + r() * 0.028
        const g = rock
          .clone()
          .scale(size, 0.74 * size, 0.89 * size)
          .rotateY(6.28 * r())
        const c = new THREE.Color(palette[Math.floor(r() * palette.length)]).multiplyScalar(0.41 + 0.67 * r())
        B.put('block', g.translate(u, y(u, z) + 0.018, z), c)
      }
  }
}

function gate(B, ground, plants, trees) {
  const { height } = ground
  const y = (u, v) => height(...toSite(u, v))
  const r = dice(3382),
    stones = []
  // Insert a shallow cobbled threshold at the foot of the drive.
  B.at(46.29, 0, 7.45, angle, () => {
    drain(B, y)
    for (let j = 0; j < 14; j++)
      for (let i = 0; i < 36; i++) {
        const u = (i - 17.5) * 0.13 + ((j % 2) - 0.5) * 0.065,
          v = 5.91 + j * 0.121
        const top = y(u, v) + 0.015 + 0.006 * r()
        B.box(
          'bitumen',
          new THREE.Color('#686863').multiplyScalar(0.74 + 0.55 * r()),
          u - 0.062,
          top - 0.052,
          v - 0.057,
          u + 0.062,
          top,
          v + 0.057,
        )
      }
    for (const v of [5.796, 7.563])
      B.beam(
        'plain',
        '#958d82',
        [-2.364, y(-2.364, v) + 0.012, v],
        [2.364, y(2.364, v) + 0.012, v],
        0.046,
        0.019,
      )
    for (const dir of [-1, 1]) {
      const u = dir * 3.92,
        v = 7.97,
        bottom = y(u, v) - 0.35,
        top = bottom + 1.95
      const face = (x, z, w, a, high, seed) => {
        B.at(x, 0, z, a, () => {
          B.box('bitumen', '#59564d', -w / 2, bottom, -0.124, w / 2, high - 0.008, 0.124)
          for (const d of [-1, 1])
            facing(B, {
              width: w,
              height: high - bottom,
              profile: (p, t) => lerp(bottom, high, t),
              depth: 0.085,
              offset: 0.132 * d,
              seed,
              palette,
              size: 0.245,
            })
          for (const edge of [-1, 1])
            B.box(
              'block',
              '#999481',
              (edge * w) / 2 - 0.011,
              bottom,
              -0.16,
              (edge * w) / 2 + 0.011,
              high,
              0.16,
            )
          B.box('block', '#a19787', -w / 2 - 0.009, high - 0.025, -0.168, w / 2 + 0.009, high + 0.019, 0.168)
        })
      }
      face(u, v, 3, 0, top, 549 + dir)
      face(dir * 2.565, 8.89, 1.53, Math.PI * 0.5, top - 0.18, 1036 + dir)
      B.at(u, top - 0.716, v - 0.232, Math.PI, () => crest(B, 0.408))
      // Raised kerb and bollards stop short of the turning bay.
      for (let i = 0; i < (dir === 1 ? 23 : 1); i++) {
        const u = dir * 2.396,
          v = 8 + i * 0.663
        B.beam(
          'bitumen',
          '#97938b',
          [u, y(u, v) + 0.047, v],
          [u, y(u, v + 0.664) + 0.047, v + 0.664],
          0.158,
          0.132,
        )
      }
      for (const v of dir === 1 ? [10.6, 14.2, 17.8, 21.5] : []) {
        B.tube('metal', '#383532', 2.637, y(2.637, v), v, 0.042, 0.56)
        B.tube('luminaire', '#d7c6a1', 2.637, y(2.637, v) + 0.536, v, 0.039, 0.037)
        B.tube('metal', '#33322e', 2.637, y(2.637, v) + 0.573, v, 0.046, 0.024)
      }
    }
  })
  for (const [u, v, h] of [
    [8.13, 8.19, 5.85],
    [-10.4, 8.4, 5.28],
    [58, 9.4, 8.21],
    [61.8, 10.3, 7.61],
  ]) {
    const [x, z] = toSite(u, v)
    trees.add('date', x, z, h, 0.95, r())
  }
  for (const dir of [-1, 1]) {
    const green = new THREE.Color('#d7ea9a').multiplyScalar(2.37)
    const lime = new THREE.Color('#efffc2').multiplyScalar(2.51)
    for (let j = 0; j < 10; j++)
      for (let i = 0; i < (dir > 0 ? 16 : 26); i++) {
        const u = dir * (2.861 + i * 0.597 + (j % 2) * 0.289 + 0.196 * r()),
          v = 4.861 + j * 0.569 + 0.192 * r()
        const [x, z] = toSite(u, v)
        if (
          ground.dist.bed(x, z) > -0.09 ||
          ground.dist.road(x, z) < 0.12 ||
          (Math.abs(u) < 5.42 && v > 7.45 && v < 8.54)
        )
          continue
        plants.push([
          x,
          height(x, z),
          z,
          0.186 + r() * 0.149,
          0.85 + 0.34 * r(),
          r() * 6.28,
          r() < 0.63 ? green : lime,
        ])
      }
    for (const [a, b, h] of [
      [6.41, 5.947, 0.431],
      [11.14, 7.16, 0.28],
      [10.43, 9.11, 0.22],
    ]) {
      const [x, z] = toSite(a * dir, b)
      stones.push([x, height(x, z) + 0.064, z, h, -100, angle])
    }
  }
  return rocks(stones, '#957456')
}

const sections = [
  { n: 6, centre: (i) => toSite(-16.68, 15.49 + 2.76 * i), yaw: angle + Math.PI * 0.5 },
  { n: 5, centre: (i) => toSite(-5.31, 16.61 + 2.76 * i), yaw: angle - Math.PI * 0.5 },
  { n: 9, centre: (i) => [3.45 - 2.68 * i, 22.49 + 0.211 * i], yaw: 0.078, stop: 2.183 },
]
export function parking(B, ground) {
  const bays = []
  for (const { n, centre, yaw, stop = -2.124 } of sections) {
    for (let i = 0; i <= n; i++) {
      const [x, z] = centre(i - 0.5)
      const pt = (d) => {
        const X = x + Math.sin(yaw) * d,
          Z = z + Math.cos(yaw) * d
        return [X, ground.height(X, Z) + 0.012, Z]
      }
      for (let j = 0; j < 4; j++)
        B.beam('plain', '#b3b2aa', pt(-2.43 + j * 1.215), pt(-1.215 + j * 1.215), 0.084, 0.012)
      if (i < n) {
        const [u, v] = centre(i)
        bays.push([u, v, yaw])
        // Short chamfered wheel stops follow the slope across each bay.
        const dx = Math.cos(yaw),
          dz = -Math.sin(yaw)
        const X = u - stop * dz,
          Z = v + stop * dx
        const end = (sign, h) => {
          const a = X + sign * 0.896 * dx,
            b = Z + sign * 0.896 * dz
          return [a, ground.height(a, b) + h, b]
        }
        B.beam('block', '#b3b2a9', end(-1, 0.024), end(1, 0.024), 0.184, 0.104)
        B.beam('block', '#bcb9ad', end(-1, 0.095), end(1, 0.095), 0.136, 0.046)
      }
    }
  }
  return bays
}

export function arrival(B, W, plants) {
  boundary(B, W)
  // Keep the individually faced walls and gravel out of the course-wide
  // batches so they can be culled together when the entrance is out of view.
  const masonry = builder()
  const stone = gate(masonry, W.ground, plants, W.trees)
  W.scene.add(stone, masonry.done())
  W.tick.push(() => stone.userData.update(W.cam))
  return parking(B, W.ground)
}

// Extents estimated from the aerial overview. Individual plant species,
// spacing and the mix of dark cloth and uncovered rows are illustrative.
function boundary(B, W) {
  const { ground, trees } = W,
    { height } = ground
  const r = dice(81347)
  function row(points, w, h, col, clipped = false) {
    B.put(
      'hedge',
      plantedRow(ground, area(points), {
        width: w,
        height: h,
        clipped,
        seed: Math.round(2137 * r()),
        spacing: clipped ? 0.236 : 0.65,
      }),
      col,
    )
  }
  row(
    [
      [-21, 8.55],
      [-49, 8.62],
      [-82, 9.23],
      [-116, 10],
    ],
    2.82,
    3.41,
    '#526727',
    true,
  )
  row(
    [
      [-21, 8.81],
      [-21.34, 21],
      [-21.73, 34],
    ],
    2.09,
    2.52,
    '#485926',
    true,
  )
  row(
    [
      [-24, 35],
      [-26, 48],
      [-52, 68],
      [-80, 83],
    ],
    2.25,
    3.2,
    '#374622',
    true,
  )
  row(
    [
      [-113, 13],
      [-115, 32],
      [-110, 49],
      [-95, 67],
    ],
    1.88,
    1.59,
    '#31451c',
    true,
  )
  for (let i = 0; i < 16; i++) {
    const v = 14.32 + i * 3.15
    const start = -24 - 0.18 * v - Math.max(0, v - 31) * 1.24
    const end = -109 + 0.29 * Math.max(0, v - 39)
    const kind = i < 4 ? (i % 2) + 1 : i < 9 ? 2 : i % 4
    const color = ['#4b5924', '#645b2a', '#332f2c', '#38501f'][kind]
    const h = kind === 2 ? 0.53 : 0.94 + r() * 0.26
    const gap = lerp(start, end, 0.43)
    for (const [a, b] of [
      [start, gap + 1.64],
      [gap - 1.64, end],
    ]) {
      row(
        [
          [a, v],
          [(a + b) * 0.5, v + 0.16],
          [b, v],
        ],
        kind === 2 ? 2.91 : 2.19,
        h,
        color,
      )
      if (kind !== 2) continue
      const n = Math.ceil(Math.abs(a - b) / 5.3)
      for (let j = 0; j <= n; j++) {
        const u = lerp(a, b, j / n)
        for (const k of [-1, 1]) {
          const [x, z] = toSite(u, v + k * 1.34)
          B.tube('wood', '#615043', x, height(x, z) - 0.11, z, 0.045, 1.23)
        }
      }
    }
  }
  // A mature gum beside the approach bunker and a stand along the fence.
  for (const [u, v, h] of [
    [-83.3, -8.94, 22.8],
    [-88, -9.2, 15.6],
    [-121, 12, 17.1],
  ]) {
    const [x, z] = toSite(u, v)
    if (ground.dist.bunker(x, z) > 2 && ground.dist.road(x, z) > 1) trees.add('gum', x, z, h, 1.43, r())
  }
  for (const [x, z, h] of [
    [-124, -42, 13],
    [-130, -48, 16],
    [-124, -50, 15],
    [-95, -72, 11],
    [-112, -58, 16],
  ]) {
    if (ground.dist.road(x, z) > 1) trees.add('camphor', x, z, h, 1.15, r())
  }
}
