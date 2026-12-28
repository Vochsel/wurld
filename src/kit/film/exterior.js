// Additional exterior construction for the film. Measurements are in metres
// relative to the building origin, except for the cabana details in poolBar.
import { dice, groundOf, inside, inset } from '../geo.js'

const TAU = Math.PI * 2
const bronze = '#725037|brass',
  steel = '#b8c3c5|steel',
  warm = '#ffd48c|glow'
export const at = (u, v, r) => (a, b) => [u + Math.cos(r) * a - Math.sin(r) * b, v + Math.sin(r) * a + Math.cos(r) * b]

export function planter(k, x, y, h, rad, kind = 'bird', clay = '#b5a996|concrete') {
  k.cyl(x, y, h, rad * 0.61, rad * 1.41, clay, { r2: rad, n: 24 })
  k.cyl(x, y, h + rad * 1.4, rad * 0.94, 0.012, '#523c2a', { n: 24 })
  k.plant(kind, x, y, h + rad * 1.42, rad * (kind === 'bird' ? 1.69 : 1.88))
}

function plantRoom(k, part, id) {
  const dry = id === 'a28e3a49'
  if (!dry && id !== '574f3d08' && id !== '5fa9d5e8') return
  const random = dice(5327),
    safe = inset(part.ring, 3.5)
  const xs = safe.map((p) => p[0]),
    ys = safe.map((p) => p[1])
  const x0 = Math.min(...xs),
    x1 = Math.max(...xs),
    y0 = Math.min(...ys),
    y1 = Math.max(...ys)
  const roof = part.h,
    count = dry ? 24 : 5,
    placed = []
  for (let i = 0; i < 280 && placed.length < count; i++) {
    const x = x0 + random() * (x1 - x0),
      y = y0 + random() * (y1 - y0)
    const r = dry ? 0 : -0.031,
      p = at(x, y, r)
    if (
      ![-1, 1].every((a) => [-1, 1].every((b) => inside(...p(3.2 * a, 1.82 * b), safe))) ||
      placed.some(([a, b]) => Math.hypot(x - a, y - b) < 8.8)
    )
      continue
    if (dry && ((Math.abs(x + 2) < 19 && Math.abs(y + 67) < 7) || (x > 18 && x < 54 && Math.abs(y + 45) < 7))) continue
    placed.push([x, y])
    if (dry && placed.length % 4 === 2) {
      k.box(x, y, roof, 7.09, 4.18, 0.48, '#886749|concrete', { r })
      k.box(x, y, roof + 0.48, 6.68, 3.71, 0.39, '#6a7a7f|glaze', { r })
      for (let j = -3; j <= 3; j++) k.box(...p(j * 0.94, 0), roof + 0.85, 0.082, 3.87, 0.14, steel, { r })
      continue
    }
    k.box(x, y, roof, 6, 3.4, 0.14, '#675c50', { r })
    k.box(x, y, roof + 0.14, 5.56, 2.98, 1.07, dry ? '#b9a18b' : '#a2a4a4', { r, rib: 0.088 })
    for (const q of [-1.36, 1.36]) {
      k.cyl(...p(q, 0), roof + 1.21, 1.14, 0.18, '#686763|steel', { n: 20 })
      k.cyl(...p(q, 0), roof + 1.393, 1.05, 0.011, '#292d2e', { n: 20 })
      for (let n = 0; n < 7; n++) k.box(...p(q, 0), roof + 1.423, 2.12, 0.031, 0.039, steel, { r: (n * Math.PI) / 7, bare: true })
    }
    if (i % 3 === 1) k.box(...p(0, 1.55), roof + 0.08, 7.4, 0.23, 0.32, '#d1bda3|steel', { r })
  }
}

function balcony(k, part, id) {
  if (!part.look.balcony) return
  const [base, out] = part.look.balcony,
    [bay, step] = part.look.cell
  const dark = id === 'a28e3a49' ? '#694535' : '#47392e'
  const rail = dark + '|steel',
    baluster = id === 'a28e3a49' ? '#886450' : '#d0c4b1'
  part.ring.forEach(([x, y], i) => {
    const [b, c] = part.ring[(i + 1) % part.ring.length],
      r = Math.atan2(c - y, b - x)
    const len = Math.hypot(b - x, c - y),
      p = at(x, y, r)
    if (len < 5) return
    for (let h = part.y0 + step; h < part.h - 1; h += step) {
      const block = (u, v, z, w, d, t, col) => k.box(...p(u, -v), h + z, w, d, t, col, { r, bare: true })
      block(len / 2, out - 0.046, 0.977, len - 0.55, 0.143, 0.08, rail)
      block(len / 2, out + 0.007, 0.153, len - 0.6, 0.054, 0.064, baluster)
      block(len / 2, out - 0.021, -0.09, len - 0.57, 0.12, 0.076, dark)
      const n = Math.floor(len / bay),
        spacing = (len - 0.6) / n
      for (let j = 0; j < n; j++) {
        const mid = 0.3 + (j + 0.5) * spacing
        block(mid - spacing * 0.5, out, 0.068, 0.185, 0.196, 1.005, base)
        for (const off of [-0.405, 0.405]) block(mid + spacing * off, out + 0.01, 0.23, 0.066, 0.056, 0.674, baluster)
        if ((i + j * 7 + Math.floor(h)) % 7 === 0) {
          block(mid, out + 0.087, 0.689, 1.58, 0.28, 0.27, dark + '|wood')
          for (let n = 0; n < 3; n++) k.plant('fern', ...p(mid + (n - 1) * 0.51, -out - 0.08), h + 0.94, 0.355)
        }
      }
    }
  })
}

// Keep both traffic lanes clear of the porte cochère. The columns sit
// on the paving either side of the map's curved approach road.
function entrance(k, m) {
  // Bridge rails follow the terrain and both bends of the mapped drive
  // where it crosses the water feature in front of the hotel.
  const ground = groundOf(m)
  for (const [v, slope] of [
    [-76.2, 0.0053],
    [-96.21, -0.015],
  ]) {
    for (const side of [-1, 1]) {
      const foot = (x) => [x, v + (x - 88) * slope + side * 2.475]
      const pt = (x, h) => [...foot(x), ground(...foot(x)) - m.ground + h]
      for (let j = 0; j <= 12; j++) {
        const a = 77.8 + j * 1.78,
          b = a + 1.78
        k.box(...pt(a, -0.25), 0.26, 0.26, 1.067, '#a27954|concrete')
        if (j === 12) break
        for (const z of [0.358, 0.544, 0.79]) k.pole(...pt(a, z), ...pt(b, z), z > 0.6 ? 0.07 : 0.04, bronze)
        k.pole(...pt(a, 0.068), ...pt(b, 0.068), 0.15, '#cca67c|concrete')
      }
    }
  }
  const p = (x, y, z, w, d, h, c) => k.box(x, y, z, w, d, h, c, { bare: true })
  const cedar = '#68442f|wood',
    stone = '#b18464|concrete'
  for (const row of [-106.6, -92.4])
    for (const x of [2, 13, 24]) {
      p(x, row, 0, 1.74, 1.75, 0.26, '#825e46|concrete')
      p(x, row, 0.26, 1.59, 1.54, 1.41, '#946849|brick')
      p(x, row, 1.67, 1.71, 1.66, 0.17, stone)
      p(x, row, 1.84, 1.15, 1.14, 2.4, cedar)
      p(x, row, 3.96, 1.66, 1.72, 0.47, '#855939|wood')
      p(x, row, 4.23, 4.27, 1.763, 0.21, cedar)
      for (const side of [-1, 1]) k.pole(x, row, 3.18, x + side * 1.87, row, 4.36, 0.143, cedar)
      if (row < -100) {
        p(x, row - 0.593, 2.56, 0.267, 0.136, 0.91, bronze)
        p(x, row - 0.685, 2.62, 0.185, 0.088, 0.75, warm)
      }
    }
  p(13, -97.32, 4.39, 26.4, 22, 1.18, stone)
  for (let i = 0; i < 22; i++) p(-0.13 + i * 1.25, -97.63, 4.19, 0.24, 22.48, 0.31, cedar)
  for (const z of [4.36, 5.55]) p(13, -108.38, z, 26.52, 0.24, 0.136, cedar)
  // Low parapet with a stone cap around the flat roof.
  for (const y of [-108.25, -86.54]) p(13, y, 5.57, 26.45, 0.35, 0.44, stone)
  for (const x of [-0.06, 26.06]) p(x, -97.34, 5.57, 0.35, 21.53, 0.44, stone)
  for (let i = 0; i < 8; i++) p(1.41 + i * 3.28, -97.37, 5.57, 0.044, 21.33, 0.018, '#8b684c')
  p(13, -108.39, 4.514, 19.08, 0.094, 0.963, '#523928|wood')
  k.sign('LOEWS   VENTANA   CANYON', 13, -108.477, 4.52, 17.8, 0.95, 1, { ink: '#fff0d7', font: '600 80px Avenir Next, sans-serif' })
  k.signs.at(-1).bright = 0.41
  p(14, -88.89, 0, 23, 1.6, 4.17, '#392e2b')
  for (let i = 0; i < 12; i++) {
    const x = 3.66 + i * 1.87
    p(x, -89.72, 0.175, 1.76, 0.06, 3.71, '#435257|glaze')
    p(x, -89.76, 3.14, 1.83, 0.05, 0.063, bronze)
  }
  for (const x of [-3, 0, 28, 31]) planter(k, x, -92, 0.03, 0.73, 'agave', '#b47751|concrete')
  for (const x of [2, 13, 24]) {
    k.cyl(x, -106.6, -0.01, 1.53, 0.146, '#bf977b|concrete', { n: 24 })
    for (let i = 0; i < 8; i++)
      k.plant('agave', x + Math.cos((i * TAU) / 8) * 1.168, -106.6 + Math.sin((i * TAU) / 8) * 1.168, 0.124, 0.338)
  }
  // Glazed clerestory over the lobby with a screened plant enclosure.
  for (const x of [6, -11]) {
    p(x, -67, 15, 12.77, 7.86, 0.86, stone)
    p(x, -67, 15.85, 12.24, 7.22, 1.34, '#586671|glaze')
    for (let i = -4; i <= 4; i++) p(x + i * 1.45, -67, 15.86, 0.104, 7.4, 1.36, cedar)
    p(x, -67, 17.2, 13.31, 8.1, 0.287, '#79553f|wood')
  }
  for (const x of [29, 43]) {
    p(x, -49.03, 15, 8.8, 0.18, 2.66, stone)
    p(x, -42.1, 15, 8.8, 0.18, 2.66, stone)
    for (let i = 0; i < 9; i++) p(x - 4 + i, -45.6, 17.59, 0.38, 7.6, 0.129, cedar)
  }
}

function rooftop(k) {
  const r = (26 * Math.PI) / 180,
    p = at(-4.9, -1.2, r),
    y = 118.1
  const box = (x, z, h, w, d, t, c, o = {}) => k.box(...p(x, z), y + h, w, d, t, c, { r, ...o })
  const path = (a, R, b) => [...p(-13.5 + Math.cos(a) * R, b), y + 9 + Math.sin(a) * R]
  const copper = '#cd8d53|brass'
  // Vault soffit, barrel, back, and the two narrow reveal lights.
  for (let i = 0; i < 54; i++) {
    const a = (i * Math.PI) / 54,
      b = ((i + 1) * Math.PI) / 54
    for (const R of [2.988, 4.113]) {
      k.to.quad(path(a, R, -3.011), path(b, R, -3.011), path(b, R, -0.59), path(a, R, -0.59), copper)
    }
    for (const z of [-3.019, -0.583]) {
      k.to.quad(path(a, 2.98, z), path(a, 4.115, z), path(b, 4.115, z), path(b, 2.98, z), copper)
      for (const R of [3.038, 3.974])
        k.to.quad(path(a, R, z - 0.026), path(a, R + 0.095, z - 0.026), path(b, R + 0.095, z - 0.026), path(b, R, z - 0.026), warm)
    }
  }
  for (const side of [-1, 1]) {
    for (const o of [3.085, 4.022]) box(-13.5 + side * o, -3.052, 0.15, 0.092, 0.07, 8.86, warm)
    for (let i = 0; i < 10; i++) box(-13.5 + side * 3.55, -3.031, 0.71 + i * 0.83, 1.01, 0.045, 0.024, bronze)
    box(-13.5 + side * 2.982, -1.8, 0, 0.075, 2.39, 8.98, copper)
    box(-13.5 + side * 2.928, -2.65, 0, 0.04, 0.07, 8.98, warm)
    box(-13.5 + side * 4.11, -1.8, 0, 0.036, 2.416, 9.018, copper)
    for (let i = 0; i < 13; i++) {
      const z = -2.916 + i * 0.186
      box(-13.5 + side * 4.16, z, 0.28, 0.124, 0.046, 8.72, bronze)
      if (!(i % 6)) box(-13.5 + side * 4.203, z - 0.036, 0.24, 0.066, 0.035, 8.75, warm)
      for (let j = 0; j < 36; j++) {
        const a = (j * Math.PI) / 36,
          b = ((j + 1) * Math.PI) / 36
        if (side > 0 !== j < 18) continue
        // Carry the upright ribs continuously around the barrel. Leave
        // clearance between the arch's coarser mesh and the raised fillet.
        const ridge = (R, lo, hi, c) => k.to.quad(path(a, R, lo), path(b, R, lo), path(b, R, hi), path(a, R, hi), c)
        ridge(4.212, z - 0.022, z + 0.022, bronze)
        for (const s of [-1, 1]) {
          const d = z + s * 0.022
          k.to.quad(path(a, 4.102, d), path(b, 4.102, d), path(b, 4.212, d), path(a, 4.212, d), bronze)
        }
        if (!(i % 6)) ridge(4.217, z - 0.054, z - 0.019, warm)
      }
    }
    box(-13.5 + side * 3.55, -1.8, 0, 1.46, 2.76, 0.36, bronze)
  }
  // Timber walk, bronze-finished lanterns and uplights on the perimeter.
  for (let i = 0; i < 7; i++) {
    const x = -16.42 + i * 5.55
    box(x, 8.136, 1.235, 0.424, 0.46, 0.22, bronze)
    box(x, 8.136, 1.46, 0.279, 0.32, 0.429, warm)
    box(x, 8.136, 1.887, 0.447, 0.447, 0.078, bronze)
  }
  for (let i = 0; i < 6; i++) {
    const x = -17.21 + i * 0.55
    box(x, -6.84, 0.116, 0.455, 0.525, 0.135, bronze)
    box(x, -6.84, 0.251, 0.323, 0.387, 0.262, warm)
  }
  box(-1, 0, 0.001, 35.5, 16.32, 0.095, '#a37d58|wood', { deck: 0.165 })
  const glow = '#62dbdc|glow'
  for (const z of [-7.58, -3.24]) {
    box(4, z, 0.51, 24.74, 0.375, 0.051, '#b89669|slab')
    box(4, z, 0.563, 24.5, 0.043, 0.018, glow)
  }
  for (let i = 0; i < 9; i++) {
    const x = -7.51 + i * 2.876
    box(x, -3.535, 0.231, 0.26, 0.025, 0.167, glow)
    box(x, -7.26, 0.231, 0.26, 0.025, 0.167, glow)
  }
  for (const x of [-8.21, 16.21]) box(x, -5.4, 0.51, 0.42, 4.08, 0.061, '#c2a078|slab')
  for (let i = 0; i < 8; i++) {
    const x = -6 + i * 2.4
    k.prop('pad', ...p(x, -1.34), y + 0.41, r, { s: [0.75, 0.105, 1.76], a: '#e6dcc6' })
    k.prop('pad', ...p(x, -0.61), y + 0.515, r, { s: [0.64, 0.195, 0.32], a: '#ecf3ee' })
    k.prop('block', ...p(x, -1.88), y + 0.517, r, { s: [0.744, 0.044, 0.42], a: '#4b8182|cloth' })
    if (i % 2 === 0) planter(k, ...p(x - 1.03, -1.24), y + 0.105, 0.346, 'bird', '#585146|concrete')
  }
  // A slatted screen, with light spilling between the fins.
  box(9, 1.368, 0.41, 14.86, 0.075, 2.75, '#c88a55|glow')
  for (let i = 0; i <= 38; i++) box(1.62 + i * 0.388, 1.16, 0.095, 0.173, 0.55, 3.23, '#492d1e|wood')
  box(8.97, 1.16, 3.31, 15.32, 0.82, 0.19, bronze)
  box(9, 1.13, 3.51, 15.56, 0.086, 0.048, warm)
  const deckRim = '#e1ab5c|glow'
  box(0, -8.764, 1.429, 37.2, 0.16, 0.066, bronze)
  box(0, -8.841, 1.387, 37.2, 0.051, 0.065, deckRim)
  box(0, -8.925, -0.19, 37.96, 0.17, 0.102, deckRim)
  for (const x of [-18.32, 18.31]) box(x, 0, 1.44, 0.07, 17.46, 0.058, deckRim)
  const sign = k.signs.find((s) => s.text === 'INNSiDE')
  if (sign) {
    box(7.5, -9.078, -7.83, 13.1, 0.526, 3.27, '#302a2d|steel')
    for (const z of [-7.86, -4.63]) box(7.5, -9.365, z, 13.17, 0.12, 0.082, copper)
    const [u, v] = p(7.5, -9.387)
    Object.assign(sign, { u, v, y: 110.86, w: 11.8, h: 2.34, ink: '#fff3d7', bright: 1.38 })
  }
}

function ladder(k, x, y, r) {
  const p = at(x, y, r)
  for (const dx of [-0.32, 0.32]) {
    k.cyl(...p(dx, 0.36), 0.101, 0.071, 0.049, steel)
    k.pole(...p(dx, 0.36), 0.133, ...p(dx, 0.36), 0.59, 0.024, steel)
    for (let i = 0; i < 16; i++) {
      const q = (t) => [...p(dx, 0.04 + 0.32 * Math.cos(t)), 0.59 + 0.32 * Math.sin(t)]
      k.pole(...q((i * Math.PI) / 16), ...q(((i + 1) * Math.PI) / 16), 0.024, steel)
    }
    k.pole(...p(dx, -0.28), 0.59, ...p(dx, -0.28), 0.084, 0.024, steel)
  }
  k.box(...p(0, -0.28), 0.145, 0.645, 0.12, 0.037, steel, { r })
}

function terrace(k, id, plants, pools) {
  const palm = id === 'c507028f',
    desert = id === 'a28e3a49',
    florida = id === '574f3d08'
  if (!palm && !desert && !florida) return
  const deck = palm ? '#d1bb96|paver' : desert ? '#d1ac84|paver' : '#dedacb|paver'
  k.outside(() => {
    if (palm) {
      k.slab(
        [
          [8.2, 16.3],
          [13.1, 13.2],
          [33.2, 12.3],
          [32, -3.2],
          [45.82, -3.7],
          [43.83, 26.2],
          [41.34, 39.1],
          [39.86, 44.36],
          [9.3, 44.36],
          [7.6, 40.2],
        ],
        -0.19,
        0.035,
        deck
      )
      k.box(26.6, 17.87, 0.035, 8.61, 5.07, 0.02, '#946a49|wood', { deck: 0.148 })
      ladder(k, 25, 40.36, 0.03)
      ladder(k, 10.66, 26.53, 1.411)
      for (const [x, y] of [
        [15.4, 20.1],
        [22.54, 14.84],
        [31.42, 16.19],
        [31.61, 19.57],
        [11.8, 18.15],
      ])
        planter(k, x, y, 0.035, 0.381)
    }
    if (desert) {
      k.slab(
        [
          [40.2, -14.9],
          [45, -17.7],
          [70, -17.76],
          [73, -12],
          [73.5, 16.5],
          [67, 18.25],
          [43, 17.13],
          [40, 11],
        ],
        -0.23,
        0.04,
        deck
      )
      ladder(k, 52.6, 4.4, 0)
      ladder(k, 67.2, 4.68, -Math.PI / 2)
      for (const [x, y] of [
        [56.8, -15],
        [65.19, -15],
        [72.48, -6.4],
        [43, 1.81],
        [44, -3.58],
        [71.69, 13.32],
      ])
        planter(k, x, y, 0.04, 0.56, 'agave', '#ad6549|concrete')
    }
    if (florida) {
      // Allow space for the root ball between pairs of cabanas and the coping.
      for (const p of plants) {
        if (p[0] !== 'date') continue
        if (p[1] === -23 && p[2] === -45) p.splice(1, 2, -26, -46.7)
        if (p[1] === 3 && p[2] === -31) p.splice(1, 2, 1.95, -25.89)
        if (p[1] === 10 && p[2] === -39) p.splice(1, 2, 8.92, -37.75)
        if (p[1] === 12 && p[2] === -52) p.splice(1, 2, 8.96, -54.25)
      }
      ladder(k, -7.73, -35.96, 0.777)
      for (const [kind, x, y] of plants)
        if (kind === 'date' && !pools.some((R) => inside(x, y, inset(R, -1.06)))) {
          k.cyl(x, y, 0.049, 0.77, 0.099, '#b0a487|concrete', { n: 28 })
          k.cyl(x, y, 0.15, 0.67, 0.012, '#584731', { n: 28 })
          for (let i = 0; i < 7; i++)
            k.plant('fern', x + 0.474 * Math.cos((TAU * i) / 7), y + 0.474 * Math.sin((TAU * i) / 7), 0.154, 0.284)
        }
      for (const [x, y] of [
        [1, -27],
        [8, -33],
        [9.5, -38],
        [10, -50.61],
        [-24.75, -36],
        [-5, -62],
      ])
        planter(k, x, y, 0.05, 0.52, 'bird')
    }
    for (const ring of pools) {
      const edge = inset(ring, -0.68)
      for (let i = 0; i < ring.length; i++) {
        const a = ring[i],
          b = ring[(i + 1) % ring.length],
          e = edge[i],
          f = edge[(i + 1) % ring.length]
        const length = Math.hypot(b[0] - a[0], b[1] - a[1])
        const count = Math.max(1, Math.round(length / 0.66))
        const along = (p, q, t) => [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, 0.108]
        for (let j = 0; j < count; j++) {
          const start = (j + 0.012) / count,
            end = (j + 0.988) / count
          const c = ['#ece1cb', '#eee3d3', '#f6ead4', '#e1d6c4'][(j + i * 3) % 4]
          k.to.quad(along(e, f, start), along(e, f, end), along(a, b, end), along(a, b, start), c + '|concrete')
        }
      }
    }
  })
}

export function exterior(k, m, parts, plants, pools) {
  const id = m.id.slice(0, 8)
  for (const p of parts) balcony(k, p, id)
  plantRoom(k, parts.at(-1), id)
  if (id === '574f3d08') courtyard(k, parts[0])
  if (id === '7cced6bf') rooftop(k)
  if (id === 'a28e3a49') entrance(k, m)
  if (id === '5fa9d5e8') {
    const sign = k.signs.find((s) => s.text === 'HILTON')
    const r = -0.035,
      p = at(-64.5, -3.6, r)
    if (sign) {
      const [u, v] = p(-1.39, 0)
      Object.assign(sign, { u, v, rot: r - Math.PI / 2, ink: '#eaf4ff', bright: 1.83 })
    }
    // Recess the name in a dark metal fascia and cap the lift cores.
    k.box(...p(-1.21, 0), 122.94, 0.25, 15.81, 5.78, '#20344a|steel', { r })
    for (const z of [122.94, 128.64]) k.box(...p(-1.39, 0), z, 0.169, 15.92, 0.105, '#708dab|glow', { r })
    for (const [x, y, dir] of [
      [-64.5, -3.6, -1],
      [-0.4, -6.6, 1],
    ]) {
      const q = at(x, y, r)
      for (const s of [-1, 1]) {
        k.box(...q(dir * 1.1, s * 8.39), 22, 0.474, 0.773, 112.1, '#49555c|steel', { r })
        k.box(...q(dir * 1.35, s * 8.39), 22, 0.097, 0.21, 111.92, '#728bb1|glow', { r })
        k.box(...q(dir * 1.14, s * 8.785), 22, 0.132, 0.16, 111.66, '#abb6bf|glow', { r })
      }
      k.box(...q(0, 0), 134, 2.81, 17.89, 0.237, '#b5c3d2|glow', { r })
      for (let i = 0; i < 7; i++) k.box(...q(dir * 1.14, (i - 3) * 2.244), 129.63, 0.133, 1.85, 2.65, '#555c63|steel', { r, rib: 0.152 })
    }
    for (const side of [-1, 1]) {
      const q = at(-32.5, -5, -0.0445)
      k.box(...q(0, side * 8.53), 133.28, 63.95, 0.49, 0.217, '#d9bb8a|glow', { r: -0.0445 })
      for (const x of [-16, 0, 16]) k.box(...q(x, side * 10.77), 22.46, 0.128, 0.15, 110.72, '#6d777e|steel', { r: -0.0445 })
    }
  }
  terrace(k, id, plants, pools)
}

// West Palm Beach. The long glazed ballroom frontage faces the pool deck.
// Follow the footprint through its changes in direction, with deep slatted
// awnings, pilasters, brass reveals and blue-grey stone planter beds.
function courtyard(k, part) {
  const navy = '#263c4d|steel',
    plaster = '#e8e1d3|concrete',
    sand = '#dac9ab|concrete',
    brass = '#b3925c|brass'
  const white = '#e2e3dd|steel'
  for (const [[x, y], [u, v], centre] of [
    [
      [-24.3, -3.4],
      [-3.2, -3.8],
    ],
    [
      [-3.2, -3.8],
      [8.2, -14.8],
    ],
    [[3.4, -19.1], [16.3, -32.3], true],
    [
      [23.5, -33],
      [23.3, -61.2],
    ],
  ]) {
    const r = Math.atan2(v - y, u - x),
      len = Math.hypot(u - x, v - y),
      p = at(x, y, r)
    const box = (d, f, z, w, b, h, c, o = {}) => k.box(...p(d, -f), z, w, b, h, c, { r, bare: true, ...o })
    const n = Math.round(len / 3.66),
      span = (len - 0.63) / n
    // Raised window heads and horizontal reveal shadows.
    for (let i = 1; i <= 9; i++) {
      const h = 6 + 3.5 * i
      box(len * 0.5, 0.071, h - 0.165, len - 0.09, 0.16, 0.237, plaster)
      box(len * 0.5, 0.137, h - 0.209, len - 0.13, 0.087, 0.055, sand)
    }
    for (const [z, depth, h, c] of [
      [0.051, 0.45, 0.312, sand],
      [4.997, 0.259, 0.175, navy],
      [5.497, 0.724, 0.221, plaster],
      [5.751, 0.47, 0.21, sand],
      [5.961, 0.821, 0.16, plaster],
    ])
      box(len * 0.5, depth * 0.41, z, len - 0.06, depth, h, c)
    for (let i = 0; i <= n; i++) {
      const d = 0.315 + i * span
      box(d, 0.17, 0.032, 0.39, 0.549, 5.46, plaster)
      box(d, 0.192, 0.049, 0.533, 0.645, 0.432, sand)
      box(d, 0.458, 1.409, 0.147, 0.086, 1.115, navy)
      box(d, 0.507, 1.461, 0.103, 0.04, 1.002, warm)
      for (const z of [3.043, 4.901]) box(d, 0.222, z, 0.469, 0.59, 0.113, sand)
      if (i === n) continue
      box(d + 0.5 * span, 0.071, 3.01, span, 0.144, 0.148, navy)
      box(d + 0.5 * span, 0.113, 3.163, span, 0.091, 0.034, brass)
    }
    if (centre) {
      box(len * 0.5, 1.404, 3.477, 12.042, 2.92, 0.244, navy)
      box(len * 0.5, 1.409, 3.673, 12.146, 2.993, 0.128, brass)
      box(len * 0.5, 2.81, 3.724, 12.058, 0.129, 0.751, navy, { rib: 0.054 })
      box(len * 0.5, 2.891, 4.432, 12.144, 0.047, 0.067, brass)
      k.sign('H I L T O N', ...p(len * 0.5, -2.913), 3.771, 3.581, 0.655, 1, {
        rot: r,
        ink: '#f3e2b7',
        font: '600 78px Georgia, serif',
      })
      k.signs.at(-1).bright = 0.31
      for (let j = -9; j <= 9; j++) box(len * 0.5 + j * 0.617, 1.45, 3.364, 0.126, 2.683, 0.133, '#85583d|wood')
      for (const side of [-1, 1]) {
        const d = len * 0.5 + side * 5.337
        box(d, 2.447, 0.05, 0.296, 0.291, 3.47, navy)
        for (const h of [0.12, 3.19]) box(d, 2.447, h, 0.352, 0.352, 0.159, brass)
        for (const h of [0.58, 1.58, 2.58]) box(d, 2.447, h, 0.304, 0.304, 0.036, brass)
        box(len * 0.5 + side * 1.269, 0.442, 0.04, 2.49, 0.074, 3.001, '#243646|bottle')
        for (const e of [-0.077, -1.273, -2.49]) box(len * 0.5 + side * e, 0.491, 0.04, 0.057, 0.056, 3.004, brass)
        box(len * 0.5 + side * 0.193, 0.547, 0.836, 0.038, 0.059, 0.897, brass)
        planter(k, ...p(d - side * 0.614, -2.71), 0.047, 0.452, 'bird', sand)
      }
    } else {
      for (let i = 0; i <= n; i++) box(0.315 + i * span, 0.593, 3.21, 0.112, 1.71, 0.201, navy)
      for (let j = 0; j < 8; j++) box(len * 0.5, 0.26 + j * 0.16, 3.411, len - 0.36, 0.111, 0.086, white)
      box(len * 0.5, 1.446, 3.301, len - 0.331, 0.093, 0.236, navy)
    }
    for (let i = 0; i < n; i++) {
      if (centre && i > 0 && i < n - 1) continue
      const d = 0.315 + (i + 0.5) * span
      box(d, 0.726, 0.054, span - 0.258, 0.879, 0.452, '#656c66|concrete')
      box(d, 0.716, 0.491, span - 0.176, 0.953, 0.089, plaster)
      box(d, 0.723, 0.582, span - 0.288, 0.829, 0.021, '#644f38')
      for (let j = 0; j < 7; j++)
        k.plant(
          j % 4 === 1 ? 'bird' : 'fern',
          ...p(d + ((j - 3) * (span - 0.566)) / 7, -0.72 - 0.146 * Math.sin(5 * j)),
          0.6,
          j % 4 === 1 ? 0.692 : 0.501
        )
    }
  }
  // Servicing lines over the roof are routed along the legs of the building.
  for (const [[x, y], [a, b]] of [
    [
      [-14, 8],
      [1, 7],
    ],
    [
      [10, 4],
      [31, -20],
    ],
    [
      [33, -25],
      [33, -51],
    ],
  ]) {
    for (const s of [-1, 1]) k.pole(x + s * 0.32, y, part.h + 0.169, a + s * 0.32, b, part.h + 0.169, 0.096, steel)
  }
}
