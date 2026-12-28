// Hole 2. The flight locates the bridge within a few metres. Snap it to
// the surveyed channel and turn the deck perpendicular to the bank.
import * as THREE from 'three'
import { facing, weathering, coping } from '../../src/engine/masonry.js'
import { fallenLeaf } from '../../src/engine/plants/floor.js'
import { dice, lerp, soft, vnoise } from '../../src/engine/shared.js'

const L = 4.32,
  half = 1.267
function crossingSite(x, z, a) {
  const dx = Math.cos(a),
    dz = -Math.sin(a)
  const point = (u, v = 0) => [x + u * dx - v * dz, z + u * dz + v * dx]
  return { x, z, a, dx, dz, point }
}
// Hole 2 triangulates near [-9.7,138.6]. Use the local stream tangent.
// Triangulating the third-hole bridge gives [65,145]. The nearest bank
// centre is about four metres away. Use the channel tangent at that point.
const sites = [
  crossingSite(-9.87, 139.1, Math.atan2(0.93, 0.367)),
  crossingSite(68.06, 142.35, Math.PI * 0.25),
]
// Widen the ends towards the fairway. The upstream apron at the second
// green is shorter with a square end, the other three are rounded.
export const approaches = sites.flatMap(({ point }, i) =>
  [-1, 1].map((s) => {
    const square = i === 0 && s === 1
    const outline = square
      ? [
          [3.64, -1.35],
          [5.9, -1.43],
          [6.4, -1.26],
          [6.5, 1.24],
          [5.95, 1.39],
          [3.64, 1.35],
        ]
      : [
          [3.64, -1.33],
          [5.34, -1.42],
          [6.41, -1.78],
          [6.97, -1.72],
          [7.41, -1.13],
          [7.66, -0.2],
          [7.59, 0.91],
          [7.06, 1.68],
          [6.61, 1.84],
          [5.28, 1.43],
          [3.64, 1.33],
        ]
    return {
      l: [point(3.55 * s), point((square ? 5.29 : 5.87) * s)],
      w: 1.06,
      lift: 0.01,
      footprint: outline.map(([u, v]) => point(u * s, v * s)),
    }
  }),
)

export function crossing(B, ground) {
  const decks = sites.map((site) => arch(B, ground, site))
  decks.push(boardwalk(B, ground, crossingSite(-184.93, 161.55, Math.atan2(0.96, -0.28))))
  return (x, z) => Math.max(...decks.map((fn) => fn(x, z)))
}
function arch(B, ground, { x, z, a, dx, dz, point }) {
  const lo = ground.height(...point(-L)),
    hi = ground.height(...point(L))
  const bed = Math.min(lo, hi) - 2
  const surface = (u) =>
    lerp(lo, hi, 0.5 + u / (2 * L)) + 0.003 + 0.807 * Math.max(0, 1 - (u / L) ** 2) ** 1.23
  const inner = (u) => surface(u) - 0.31 - 0.118 * (u / 3.07) ** 2
  const spanStone = 3.61
  const cap = (u) => surface(u) + 0.251 - 0.055 * (u / spanStone) ** 4
  const stone = weathering(B, inner, cap)
  const r = dice(Math.round(x * 1011 + 8959))
  B.at(x, 0, z, a, () => {
    // Cross sections in the vertical plane, extruded across the short span.
    const section = (mat, col, offset, depth, points, bevel = 0) => {
      const outline = new THREE.Shape(points.map(([x, y]) => new THREE.Vector2(x, y)))
      const g = new THREE.ExtrudeGeometry(outline, {
        depth,
        bevelEnabled: bevel > 0,
        bevelSegments: 1,
        bevelSize: bevel,
        bevelThickness: bevel,
      }).translate(0, 0, offset - depth * 0.5)
      const batch = mat === 'block' || mat === 'wornRoad' ? stone : B
      batch.put(mat, g, col)
    }
    const span = (u, v) => [u, surface(u) + v]
    const top = Array.from({ length: 41 }, (_, j) => -L + (j * L) / 20)
    const vault = Array.from({ length: 35 }, (_, j) => 3.19 - (j * 6.38) / 34)
    section('bitumen', '#463932', 0, 2 * half, [
      ...top.map((u) => span(u, -0.056)),
      [L, bed],
      [3.19, bed],
      ...vault.map((u) => [u, inner(u)]),
      [-3.19, bed],
      [-L, bed],
    ])
    section('wornRoad', '#504f4f', 0, 2 * half - 0.03, [
      ...top.map((u) => span(u, 0)),
      ...top
        .slice()
        .reverse()
        .map((u) => span(u, -0.059)),
    ])
    // Stones pass below the arch in courses normal to its curve. Their
    // soffits catch the weak light reflected up from the water.
    for (let i = 0; i < 25; i++) {
      const a = (i / 25 - 0.5) * 6.38 - 0.0009,
        b = a + 6.38 / 25 + 0.0018
      const thickness = 0.012 + 0.012 * r()
      const tint = new THREE.Color('#7b7061').multiplyScalar(0.77 + 0.46 * r())
      section(
        'block',
        tint,
        0,
        2 * half + 0.031,
        [
          [a, inner(a) + 0.06],
          [b, inner(b) + 0.06],
          [b, inner(b) - thickness],
          [a, inner(a) - thickness],
        ],
        0.002,
      )
    }
    // Litter collects at the foot of the parapets. Fold each leaf onto
    // the local deck grade so neither end falls through the pavement.
    const debris = dice(Math.round(x * 4024 + 15331))
    for (let i = 0; i < 57; i++) {
      const length = 0.035 + 0.096 * debris()
      const X = (debris() - 0.5) * 6.92
      const Z = (debris() < 0.5 ? 1 : -1) * (1.065 - 0.96 * debris() ** 7)
      const leaf = fallenLeaf(true)
        .scale(length, length, length * (0.71 + 1.13 * debris()))
        .rotateY(debris() * 6.28)
        .translate(X, 0, Z)
      const pos = leaf.attributes.position
      for (let j = 0; j < pos.count; j++) pos.setY(j, surface(pos.getX(j)) + pos.getY(j) + 0.0012)
      leaf.computeVertexNormals()
      B.put(
        'plain',
        leaf,
        new THREE.Color('#74512d')
          .lerp(new THREE.Color('#b69243'), debris() ** 2)
          .multiplyScalar(0.48 + 0.65 * debris()),
      )
    }
    for (const sign of [-1, 1]) {
      // Low kerbs over the middle of the span stop short of the aprons.
      const arch = top.map((u) => (u * spanStone) / L)
      section('block', '#696255', sign * (half - 0.051), 0.172, [
        ...arch.map((u) => [u, cap(u) - 0.051]),
        ...arch
          .slice()
          .reverse()
          .map((u) => [u, inner(u) + 0.019]),
      ])
      const palette = [
        '#8e857d',
        '#767373',
        '#645c51',
        '#8a7764',
        '#585454',
        '#8b8379',
        '#625f59',
        '#787773',
        '#928877',
        '#70635f',
        '#6f726f',
      ]
      facing(stone, {
        width: 2 * spanStone,
        height: 0.563,
        profile: (u, t) => lerp(inner(u) - 0.019, cap(u) - 0.041, t),
        depth: 0.096,
        offset: sign * (half + 0.045),
        seed: Math.round(x * 7 + 411 * sign + 935),
        palette,
        size: 0.183,
        arch: true,
      })
      facing(stone, {
        width: 2 * spanStone,
        height: 0.211,
        profile: (u, t) => lerp(surface(u) - 0.008, cap(u) - 0.045, t),
        depth: 0.046,
        offset: sign * (half - 0.114),
        inward: true,
        seed: Math.round(x * 455 + sign * 35111 + 96546),
        palette,
        size: 0.172,
      })
      // Coping is visible from the fairway and in the overhead view.
      for (let p = -spanStone; p < spanStone - 0.013;) {
        let end = Math.min(p + 0.213 + r() * 0.153, spanStone)
        if (spanStone - end < 0.115) end = spanStone
        const level = 0.021 * r() - 0.009
        const fill = new THREE.Color(palette[Math.floor(r() * palette.length)]).multiplyScalar(
          1.04 + 0.21 * r(),
        )
        coping(
          stone,
          (u) => cap(u) + level,
          p + 0.002,
          end - 0.002,
          sign * (half - 0.008 + 0.011 * r()),
          0.31 + 0.019 * r(),
          fill,
          r() * 848,
        )
        p = end
      }
    }
  })
  // The observer can cross the deck. The water and bank still use the lower terrain.
  return (X, Z) => {
    const u = (X - x) * dx + (Z - z) * dz,
      v = -(X - x) * dz + (Z - z) * dx
    return Math.abs(u) <= L && Math.abs(v) <= half ? surface(u) : -Infinity
  }
}

// The first green is reached across a short timber span where the cart
// path crosses the narrow side channel. Keep the lower creek underneath.
function boardwalk(B, ground, { x, z, a, dx, dz, point }) {
  const r = dice(681),
    half = 3.15
  const left = ground.height(...point(-half)),
    right = ground.height(...point(half))
  const floor = (u) => lerp(left, right, (u + half) / (2 * half)) + 0.022 + 0.105 * (1 - (u / half) ** 2)
  B.at(x, 0, z, a, () => {
    for (const side of [-1, 1]) {
      const z = side * 0.93
      for (const s of [-1, 1]) {
        const u = s * 2.51
        B.box('wood', '#53432e', u - 0.105, floor(u) - 1.19, z - 0.11, u + 0.105, floor(u) - 0.065, z + 0.11)
        B.beam('wood', '#61513c', [0, floor(0) - 0.16, z], [s * half, floor(s * half) - 0.16, z], 0.15, 0.22)
        B.beam(
          'wood',
          '#9b896b',
          [0, floor(0) + 0.06, z * 1.18],
          [s * half, floor(s * half) + 0.06, z * 1.18],
          0.085,
          0.1,
        )
      }
    }
    for (let i = -20; i < 20; i++) {
      const a = (i * half) / 20,
        b = ((i + 1) * half) / 20,
        u = (a + b) / 2
      B.beam(
        'decking',
        new THREE.Color('#947656').multiplyScalar(0.76 + r() * 0.45),
        [a + 0.004, floor(a) - 0.036, 0],
        [b - 0.004, floor(b) - 0.036, 0],
        2.23,
        0.075,
      )
      for (const v of [-0.93, 0.93]) B.tube('metal', '#443a31', u, floor(u), v, 0.009, 0.005, undefined, 6)
    }
  })
  return (X, Z) => {
    const u = (X - x) * dx + (Z - z) * dz,
      v = -(X - x) * dz + (Z - z) * dx
    return Math.abs(u) <= half && Math.abs(v) <= 1.12 ? floor(u) : -Infinity
  }
}

// Two stepped banks at the bridge. Follow the actual curved waterway: its
// tangent turns by nearly 40 degrees downstream of the third tee. The upper
// stones support the lawn, the lower ones form small pockets for rushes.
export function bridgeBanks(B, ground, plantings) {
  const stones = [],
    work = [],
    margins = []
  for (const site of sites) {
    const creek = ground.creeks.find((c) => !c.main && c.w > 1)
    const line = creek.l
    let k = 0,
      error = Infinity
    const distance = (x, z) => Math.hypot(x - site.x, z - site.z)
    line.forEach(([x, z], i) => {
      const d = distance(x, z)
      if (d < error) {
        error = d
        k = i
      }
    })
    if (error > 4.1) continue
    const along = line.map(([x, z], i) => ({ x, z, level: creek.v[i], s: 0 }))
    const tx = (line[k + 1][0] - line[k - 1][0]) / 8
    const tz = (line[k + 1][1] - line[k - 1][1]) / 8
    along[k].s = (line[k][0] - site.x) * tx + (line[k][1] - site.z) * tz
    for (let i = k + 1; i < line.length; i++)
      along[i].s = along[i - 1].s + Math.hypot(line[i][0] - line[i - 1][0], line[i][1] - line[i - 1][1])
    for (let i = k - 1; i >= 0; i--)
      along[i].s = along[i + 1].s - Math.hypot(line[i][0] - line[i + 1][0], line[i][1] - line[i + 1][1])
    const curve = new THREE.CatmullRomCurve3(along.map(({ x, level, z }) => new THREE.Vector3(x, level, z)))
    function point(s, off) {
      const i = Math.max(
        1,
        along.findIndex((p) => p.s > s),
      )
      const t = (i - 1 + (s - along[i - 1].s) / (along[i].s - along[i - 1].s)) / (along.length - 1)
      const d = curve.getTangent(t),
        p = curve.getPoint(t)
      return { x: p.x - d.z * off, z: p.z + d.x * off, y: p.y, a: Math.atan2(-d.z, d.x) }
    }
    // Yellow penalty-area stakes from frames 55–81 of the third flight.
    // Follow the banks here because the mapped channel and reconstructed
    // centreline differ slightly around this bend.
    if (site === sites[1])
      for (const [station, side, h] of [
        [9.52, -3.17, 0.502],
        [9.64, 3.14, 0.473],
        [17.72, -3.28, 0.536],
      ]) {
        const { x, z } = point(station, side)
        const y = ground.height(x, z)
        B.tube('plain', '#967423', x, y - 0.097, z, 0.022, 0.143)
        B.tube('plain', '#dfb32d', x, y + 0.046, z, 0.021, h - 0.046, 0.019)
        B.tube('plain', '#e8cc59', x, y + h, z, 0.019, 0.005, 0.016)
      }
    for (const side of [-1, 1])
      for (const sign of [-1, 1]) {
        // The long revetment is on the approach side. In frames 60–71 of
        // hole 3, the top course on the bend ends about four metres from
        // the deck centre. Low reeds fill the shallows beyond the last slab.
        const bend = site === sites[1] && sign === 1
        const r = dice(9652 + sites.indexOf(site) * 37 + side * 3 + sign)
        const top = bend ? (side < 0 ? 3.79 : 4.49) : site === sites[1] ? 6.37 : 4.11
        const end = top + (bend ? 1.16 : 0.93)
        const edge = (t) => 1.37 + 0.105 * Math.sin(t * 1.85 + side * 4.4) + 0.061 * Math.cos(t * 3.65 + sign)
        const back = (t) => 2.63 + 0.27 * Math.cos(t * 1.27) + 0.11 * Math.sin(t * 2.17 + side)
        // Dark planting soil between the seats of the boulders.
        function shelf(t, u) {
          const lo = edge(t),
            hi = back(t)
          const q = point(t * sign, lerp(lo, hi, u) * side)
          const upper = point(t * sign, hi * side)
          const cap = Math.max(ground.height(upper.x, upper.z), upper.y + 0.485)
          const rim = q.y + 0.321 + 0.054 * Math.sin(t * 1.69 + side)
          const y = lerp(rim, cap - 0.11, u) + 0.054 * Math.sin(u * Math.PI)
          const natural = ground.height(q.x, q.z)
          const blend = Math.max(soft(0.69, 0.99, u), soft(top, end, t))
          return { ...q, soil: lerp(Math.max(y, natural + 0.018), natural - 0.029, blend) }
        }
        const P = [],
          I = [],
          C = []
        for (let j = 0; j <= 59; j++)
          for (let i = 0; i <= 7; i++) {
            const p = shelf(lerp(1.49, end, j / 59), i / 7)
            const id = P.length / 3
            P.push(p.x, p.soil + 0.023 * (r() - 0.5), p.z)
            const shade = 0.389 + 0.616 * vnoise(p.x * 3.32, p.z * 3.32)
            const edges = soft(0.55, 0.97, i / 7)
            const moss = soft(0.29, 0.74, vnoise(p.x * 1.64, p.z * 1.64)) * (0.51 + 0.49 * edges)
            C.push((0.78 - 0.43 * moss) * shade, (0.81 + 0.15 * moss) * shade, (0.72 - 0.37 * moss) * shade)
            if (j && i) {
              if (sign * side > 0) I.push(id - 9, id - 8, id, id - 9, id, id - 1)
              else I.push(id - 9, id, id - 8, id - 9, id - 1, id)
            }
          }
        const g = new THREE.BufferGeometry()
        g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3))
        g.setAttribute('color', new THREE.Float32BufferAttribute(C, 3))
        g.setIndex(I)
        g.computeVertexNormals()
        B.put('barkchips', g, '#4a3528')
        for (const layer of [0, 1]) {
          const limit = layer ? top : end
          for (let t = 1.22; t < limit;) {
            let span = Math.min(limit - t, layer ? 1.18 + r() * 0.87 : 0.58 + r() * 0.93)
            if (limit - (t + span) < 0.51) span = limit - t
            const m = t + 0.5 * span
            const p = shelf(m, layer)
            const h = layer ? 0.28 + 0.128 * r() : 0.26 + 0.152 * r()
            const tint = new THREE.Color('#6e5947')
              .lerp(new THREE.Color('#403d39'), r() * 0.88)
              .multiplyScalar(0.77 + r() * 0.72)
            const y = layer ? p.soil + 0.06 - h * 0.82 : p.soil + 0.068 - h * 0.76 + 0.047 * r()
            stones.push([
              p.x,
              y,
              p.z,
              h,
              p.y,
              p.a,
              {
                size: [span * (0.492 + 0.056 * r()), h, 0.193 + r() * 0.196],
                pitch: (r() - 0.5) * 0.271 + side * 0.043,
                bank: (r() - 0.5) * 0.125,
                tint,
              },
            ])
            t += span
          }
        }
        for (let t = 1.64; t < end - 0.2; t += 0.33 + r() * 0.495) {
          const u = 0.34 + r() * 0.39
          const p = shelf(t, u)
          const h = 0.32 + 0.268 * r()
          plantings.push([
            p.x,
            p.soil,
            p.z,
            h,
            0.87 + 0.48 * r(),
            r() * 6.28,
            r() > 0.33 ? '#dbedb7' : '#ceddb5',
          ])
          if (r() < 0.64) {
            const q = shelf(t + 0.166, 0.26 + r() * 0.42)
            plantings.push([q.x, q.soil, q.z, h * 0.76, 1.18, r() * 6.28, '#c7dfb9'])
          }
        }
        // Rushes on the final stone lead into the naturally vegetated toe.
        const toe = point(sign * (end - 0.39), 0.862 * side)
        const anchor = ground.height(toe.x, toe.z)
        const growth = 0.41 + 0.126 * r()
        const root = Math.max(anchor, toe.y - 0.067)
        const stoneHeight = root - anchor + 0.052
        if (stoneHeight > 0.14) stones.push([toe.x, anchor + 0.035, toe.z, stoneHeight, toe.y, toe.a])
        plantings.push([toe.x, root, toe.z, growth, 0.88, r() * 6.28, '#d5e9b1'])
        const reach = bend ? 17.9 : end
        for (let t = 0.41; t < reach; t += 0.056 + 0.168 * r()) {
          const offset = 0.75 + r() * 0.47,
            p = point(sign * t, side * offset)
          const base = ground.height(p.x, p.z)
          const k = (0.074 + 0.207 * r() ** 1.84) * (t > end ? 0.71 : 1)
          if (t > 0.59 && base + k > p.y - 0.51) stones.push([p.x, base + 0.042, p.z, k, p.y, p.a])
          if (r() < 0.062 && t > 1.5 && t < end) {
            plantings.push([p.x, p.y - 0.083, p.z, 0.36 + 0.35 * r(), 0.89, r() * 6.28, '#cfdb9f'])
          }
        }
        for (let t = 1.11; t < reach; t += 0.6) work.push(point(t * sign, side * 1.38))
        if (bend) {
          for (let t = end - 0.57; t < reach; t += 0.077 + 0.093 * r()) {
            const thick = vnoise(0.56 * t, side * 6.249)
            if (thick < 0.23 || r() < 0.06) continue
            // Follow the actual wet contour, including the small grade
            // changes in front of the green. Keep the channel centre open.
            let a = 0.62,
              b = 2.74
            for (let j = 0; j < 7; j++) {
              const mid = (a + b) * 0.5,
                q = point(t, side * mid)
              if (ground.height(q.x, q.z) > q.y) b = mid
              else a = mid
            }
            for (let i = 0, n = 2 + Math.floor(5.83 * thick); i < n; i++) {
              const off = Math.max(0.775, b + 0.31 * r() - 1.22 * r() * thick)
              const p = point(t + (r() - 0.5) * 0.31, side * off)
              margins.push([p.x, p.y, p.z, 0.206 + r() * 0.217 * (0.72 + thick)])
            }
            if (r() < 0.124) {
              const q = point(t, side * (b + 0.18))
              const h = ground.height(q.x, q.z)
              plantings.push([q.x, h, q.z, 0.216 + 0.24 * r(), 1.13, r() * 6.28, '#d1e7a7'])
            }
          }
        }
      }
  }
  return {
    stones,
    margins,
    managed: (x, z) => work.some((q) => Math.abs(x - q.x) < 1.42 && (q.x - x) ** 2 + (q.z - z) ** 2 < 1.86),
  }
}
