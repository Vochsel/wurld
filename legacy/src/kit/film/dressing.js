// Set dressing shared by the tour and the live map, in room metres.
import { at, planter } from './exterior.js'
import { PICS, read } from '../surface.js'
import { dice } from '../geo.js'
import { model } from '../props.js'
import { pantry } from './pantry.js'

const PI = Math.PI
const brass = '#b3814f|brass',
  nickel = '#c0c2bb|steel'
const light = '#ffe4af|glow'
const walnut = '#63432f|wood',
  oak = '#aa7846|wood'

function label(k, text, x, v, y, w, h, rot = 0, ink = '#fdf0d2', bright = 0, font = '600 72px Avenir Next, sans-serif') {
  k.sign(text, x, v, y, w, h, 1, { ink, rot, font })
  k.signs.at(-1).bright = bright
}

// One continuous folded section, from the underside over the rolled lip
// to the liner. The paper forms the inner floor, so no steel face competes
// with it for depth. Corner arcs also avoid the overlap of four box rims.
function bakingPan(k, x, v, shelf) {
  const metal = '#928b81|steel'
  const bag = k.cut
  bag.next()
  function outline(inset, rise, r) {
    const points = []
    const halfW = 0.13 - inset,
      halfD = 0.247 - inset
    for (let i = 0; i < 4; i++) {
      const cx = x + (i === 0 || i === 3 ? 1 : -1) * (halfW - r)
      const cv = v + (i < 2 ? 1 : -1) * (halfD - r)
      for (let j = 0; j <= 5; j++) {
        const a = ((i + j / 5) * PI) / 2
        points.push([cx + r * Math.cos(a), cv + r * Math.sin(a), shelf + rise])
      }
    }
    return points
  }
  const floor = 0.007
  let ring = outline(0.009, 0.0008, 0.008)
  const next = (i) => (i + 1) % ring.length
  for (let i = 0; i < ring.length; i++) bag.tri([x, v, ring[i][2]], ring[next(i)], ring[i], metal)
  for (const [inset, rise, radius, colour] of [
    [0.006, 0.002, 0.01, metal],
    [0.0026, 0.013, 0.013, metal],
    [0.0005, 0.014, 0.015, nickel],
    [0, 0.0157, 0.015, nickel],
    [0.0013, 0.017, 0.014, nickel],
    [0.0038, 0.0168, 0.012, nickel],
    [0.0046, 0.015, 0.011, metal],
    [0.0075, 0.008, 0.009, metal],
    [0.009, floor, 0.008, metal],
  ]) {
    const row = outline(inset, rise, radius)
    for (let i = 0; i < ring.length; i++) bag.quad(ring[i], ring[next(i)], row[next(i)], row[i], colour)
    ring = row
  }
  const paper = shelf + floor
  for (let i = 0; i < ring.length; i++) bag.tri([x, v, paper], ring[i], ring[next(i)], '#e3cda8|cloth')
  k.body(x, v, 0, 0.26, 0.494, shelf, paper)
  return paper
}

export function cafe(k, shelves, pastries) {
  const sea = '#426d64|wood',
    milk = '#f5f1e7|wood'
  const dragon = k.plants.find((p) => p.k === 'dragon')
  Object.assign(dragon, { u: 0.27, v: -13.85, r: 1.47 })
  k.outside(() => {
    streetFront(k)
    // Soil and a rolled ceramic lip inside the two large street pots.
    for (const [u, v] of [
      [6.1, -16.2],
      [7.05, -16.5],
    ]) {
      k.cyl(u, v, 0.661, 0.39, 0.011, '#4a3729|concrete', { n: 36 })
      k.cyl(u, v, 0.624, 0.421, 0.034, '#f5f1e7|glaze', { r2: 0.427, n: 36 })
    }
    // Sill, verandah, rainwater pipes and woodwork around the shopfront.
    k.box(2.75, -12.245, 1.143, 1.98, 0.36, 0.082, milk)
    k.box(2.75, -12.245, 2.479, 2.11, 0.31, 0.071, milk)
    for (const x of [1.753, 3.735]) k.box(x, -12.152, 1.15, 0.11, 0.134, 1.32, milk)
    for (const x of [0.37, 5.2]) {
      k.cyl(x, -12.184, 0.102, 0.046, 2.81, milk)
      for (const z of [0.57, 1.84, 2.73]) k.cyl(x, -12.184, z, 0.051, 0.036, '#c1c7bf|steel')
    }
    // The verandah's roof comes off with the rest of the café's when its walls are cut.
    k.to = k.cut
    k.box(7.442, -13.916, 2.587, 4.63, 0.139, 0.244, milk)
    k.box(7.442, -14.005, 2.586, 4.667, 0.044, 0.052, sea)
    k.box(7.39, -13.975, 2.819, 4.76, 0.122, 0.078, '#b0b9ae|steel')
    for (const x of [5.4, 9.35]) {
      k.pole(x, -13.65, 2.11, x + Math.sign(7 - x) * 0.56, -13.65, 2.687, 0.048, milk)
      k.box(x, -13.65, 0.32, 0.174, 0.174, 0.145, sea)
      k.box(x, -13.65, 2.54, 0.2, 0.2, 0.091, milk)
    }
    for (let i = 0; i < 9; i++) k.box(5.46 + i * 0.47, -11.83, 2.632, 0.05, 3.52, 0.085, '#e5dfd1|wood')
    for (const x of [6.1, 7.8]) k.hang('dome', x, -11.52, 2.29, 0.142, '#346056|glaze', 0.4)
    k.to = k.out
    for (const [x, v, s] of [
      [2.31, -14.75, 0.34],
      [1.77, -14.29, 0.237],
      [9.85, -15.52, 0.33],
    ]) {
      planter(k, x, v, 0.04, s, 'fern', '#c07950|concrete')
    }
    // Shop specials on an A-frame, with a short chain at each side.
    const x = 7.91,
      v = -16.27,
      angle = 0.25,
      p = at(x, v, angle)
    k.box(x, v, 0.201, 0.563, 0.049, 0.81, oak, { r: angle })
    k.box(...p(0, -0.031), 0.25, 0.493, 0.018, 0.7, '#233431|chalk', { r: angle })
    for (const side of [-1, 1])
      for (const z of [-0.063, 0.37]) k.pole(...p(side * 0.251, z), 0.062, ...p(side * 0.251, 0), 1.014, 0.026, oak)
    for (const [name, y, h] of [
      ['COFFEE', 0.754, 0.104],
      ['&', 0.647, 0.063],
      ['BREAKFAST', 0.5, 0.097],
      ['ALL DAY', 0.352, 0.069],
    ])
      label(k, name, ...p(0, -0.045), y, 0.411, h, angle)
    const bush = dice(721)
    for (let i = 0; i < 44; i++) {
      const u = -7.6 + bush() * 9,
        v = -14.92 + bush() * 0.95
      k.plant(i % 3 ? 'fern' : 'agave', u, v, 0.046, 0.2 + 0.44 * bush())
    }
    // Terminate the nosing at the first deck board. Overlapping even a
    // narrow strip here makes the tread flicker on the way down.
    for (const [u, v, w, y] of [
      [6.45, -15.228, 7.73, 0.3],
      [5.2, -15.778, 3.61, 0.18],
    ]) {
      k.box(u, v, y - 0.089, w, 0.056, 0.089, '#b88759|wood')
      for (let j = 0; j < w - 0.05; j += 0.49) k.cyl(u - w * 0.5 + j + 0.05, v, y, 0.005, 0.002, nickel, { n: 7 })
    }
  })
  // The rails follow the actual glass. Keep all exposed edges clear of
  // the neighbouring shelf, including at the corners of the cabinet.
  for (const x of [5.8, 6.97]) {
    for (const v of [-8.738, -8.143]) k.box(x, v, 1.288, 0.026, 0.027, 0.491, nickel)
    for (const h of [1.312, shelves[1] - 0.026, 1.753]) k.box(x, -8.435, h, 0.022, 0.621, 0.011, nickel)
  }
  for (const y of [1.29, shelves[1] - 0.014, 1.781]) k.box(6.39, -8.752, y, 1.211, 0.021, 0.013, nickel)
  const centre = (column) => 5.987 + column * 0.266
  const papers = shelves.map((height) =>
    ['CROISSANTS', 'MUFFINS', 'DOUGHNUTS', 'BERRY CAKE'].map((name, column) => {
      const x = centre(column)
      if (height === shelves[0]) {
        k.box(x, -8.762, 1.295, 0.143, 0.014, 0.051, '#46433b|chalk')
        label(k, name, x, -8.773, 1.304, 0.127, 0.03, 0, '#fff5de', 0.28)
      }
      return bakingPan(k, x, -8.461, height)
    }),
  )
  for (const x of [6.289, 6.429, 6.565]) {
    k.prop('cup_stack', x, -8.266, 1.787, 0, { s: 0.81, a: x < 6.4 ? '#dc8b91' : '#dcccb3', solid: false })
    k.prop('paper_cup', x, -8.419, 1.786, 0, { a: x > 6.5 ? '#568477' : '#f1e6cf', solid: false })
  }
  // A few loose pastries and a plated breakfast break up the repeated rows.
  const random = dice(57)
  for (const { item, tier, column, index } of pastries) {
    if (tier === 0 && column === 3) item.name = 'cake'
    const loaf = item.name === 'loaf'
    const scale = (loaf ? 0.43 : 0.85) * (0.98 + random() * 0.083)
    item.s = [scale, scale * (1.03 + random() * 0.115), scale]
    item.u = centre(column) + (index < 2 ? -0.058 : 0.058) + (random() - 0.5) * 0.004
    item.v = -8.461 + (index % 2 ? 0.107 : -0.107) + (random() - 0.5) * 0.035
    item.r = (item.name === 'croissant' ? PI * 0.5 : 0) + (random() - 0.5) * (loaf ? 0.18 : 0.38)
    // Buns and loaves have different origins. Use their actual baked
    // underside to seat them, and keep the contact shadow on the liner.
    const parts = Object.values(model(item.name, pantry.recipes[item.name]))
    const bottom = Math.min(
      ...parts.map((g) => {
        if (!g.boundingBox) g.computeBoundingBox()
        return g.boundingBox.min.y
      }),
    )
    item.supportY = papers[tier][column]
    item.y = item.supportY - bottom * item.s[1]
  }
  k.props = k.props.filter((q) => q.name !== 'basket' || q.v === -7.5)
  k.prop('cake_stand', 6.015, -6.95, 1.285)
  for (const dx of [-0.052, 0.052]) k.prop('muffin', 6.015 + dx, -6.95, 1.42, dx * 5, { solid: false })
  k.prop('cake', 7.08, -8.4, 1.38, 0.3, { s: 0.82, solid: false })
  k.prop('loaf', 6, -6.422, 1.302, 0.42)
  k.box(6, -6.422, 1.285, 0.44, 0.295, 0.017, oak, { r: 0.13 })
  for (const [name, x, z, scale] of [
    ['plate', 1.45, -10.91, 1],
    ['eggs', 1.45, -10.91, 1],
    ['flat_white', 1.65, -11.23, 1.2],
    ['menu', 4.18, -11.093, 0.86],
  ]) {
    k.prop(name, x, z, name === 'eggs' ? 1.073 : 1.06, 0.213, { s: scale, solid: false })
  }
  k.box(3.17, -4.217, 2.36, 2.84, 0.41, 0.052, oak)
  for (let i = 0; i < 8; i++) {
    const x = 2.1 + i * 0.226
    k.prop(i % 3 === 0 ? 'tub_jar' : 'tin', x, -4.229, 2.412, 0.2, { s: 1.33, a: ['#bd8a48', '#708c69', '#e6c59c'][i % 3] })
  }
  for (const x of [1.99, 4.404]) planter(k, x, -4.244, 2.412, 0.098, 'fern', '#ecddbc|concrete')
  k.box(7.058, -4.083, 2.35, 1.85, 0.045, 0.36, sea)
  label(k, 'T O P   S H O P', 7.058, -4.116, 2.381, 1.68, 0.276, 0, '#ffefce', 0.37)
  // Cove at the back of the room, trim round the window and wall shelf.
  k.box(3.271, -4.108, 2.861, 5.56, 0.136, 0.101, milk)
  k.box(3.266, -4.153, 2.962, 5.38, 0.021, 0.014, light)
  k.box(0.551, -8.14, 2.783, 0.156, 7.36, 0.079, milk)
  k.box(2.755, -11.85, 1.148, 2.05, 0.258, 0.079, milk)
  for (const u of [2.01, 3.49]) k.prop('posy', u, -11.804, 1.23, 0.31, { s: 1.57, a: '#fff1cb' })
  for (const u of [1.2, 3.4, 4.83]) k.box(u, -7.081, 2.919, 0.097, 5.86, 0.104, '#eae3d2|wood')
}

// These choices affect the layout, so they have to precede the furniture
// pass and the construction of the routes between the tables.
export function design(r, m) {
  const id = m.id.slice(0, 8)
  if (r.type === 'pool' && id === '574f3d08') {
    // Leave a clear route between the pool and the hotel doors.
    r.tables = r.tables.map(([x, v]) => (x === 16 && v === 14 ? [8.38, 20.32] : [x, v]))
  }
  // The carved reception posts replace the outer two concrete columns.
  if (r.type === 'lobby' && id === 'c507028f') r.timberPosts = true
  if (r.type === 'pool' && id === 'c507028f') {
    r.lines = [
      [-13.4, 25, 8, 0],
      [13.1, 14.7, 4, -1.53],
      [8, -12.4, 4, 1.57],
    ]
    r.towel = '#547c82'
  }
  if (r.type === 'marble') r.pendant = 2.29
  if (r.type === 'lobby' && r.hang === 'globe') {
    r.pendant = 2.455
    r.radius = 0.172
  }
  if (r.type !== 'restaurant') return
  if (id === '7cced6bf')
    Object.assign(r, {
      tableSpacing: [3.64, 4.46],
      windowInset: 0.084,
      seat: '#dfcdb0|cloth',
      seat2: '#637c77|velvet',
      bench: '#537572|velvet',
      napkin: '#465e60|cloth',
      legs: '#b89554|brass',
    })
  if (id === '5fa9d5e8')
    Object.assign(r, {
      tableSpacing: [3.23, 3.91],
      seat2: '#80442f|leather',
      napkin: '#ded3c3|cloth',
    })
  if (id === 'a28e3a49')
    Object.assign(r, {
      tableSpacing: [3.04, 3.72],
      seat2: '#b87554|leather',
      napkin: '#544942|cloth',
    })
}

export function furnish(k, r, m) {
  const id = m.id.slice(0, 8)
  if (r.type === 'pool') poolBar(k, r, id)
  if (r.type === 'marble') marble(k, r)
  if (r.type === 'restaurant' && id === '5fa9d5e8') glass(k, r)
  if (r.type === 'restaurant' && id === '7cced6bf') dining(k, r)
  if (r.type === 'restaurant' && id === 'a28e3a49') flyingV(k, r)
  if (r.type === 'lobby' && ['574f3d08', '7cced6bf', 'c507028f'].includes(id)) reception(k, r, id)
}

function resort(k, r, desert, tropical) {
  const stripe = desert ? '#ad6140|cloth' : tropical ? '#fbebd6|cloth' : '#496c84|cloth'
  for (const [x, v, n, t] of r.lines || []) {
    const p = at(x, v, t)
    for (let i = 0; i < n; i++) {
      const u = i * 1.25
      if (i % 3 !== 1) {
        // Rolled towel with a woven band along the end.
        k.pole(...p(u - 0.246, -0.52), 0.427, ...p(u + 0.246, -0.52), 0.427, 0.065, '#f7efdc|cloth')
        for (const j of [-0.195, 0.195]) {
          k.pole(...p(u + j - 0.018, -0.52), 0.427, ...p(u + j + 0.018, -0.52), 0.427, 0.066, stripe)
        }
      } else {
        k.prop('block', ...p(u, -0.51), 0.366, t, { s: [0.566, 0.019, 0.215], a: stripe, solid: false })
        for (const h of [-0.072, 0.072]) k.box(...p(u, -0.51 + h), 0.385, 0.55, 0.013, 0.003, '#f5ead2|cloth', { r: t })
      }
      if (i % 4 === 1) parasol(k, ...p(u + 0.62, 0.5), 1.35, stripe)
    }
  }
  for (const [u, v] of r.tables || []) parasol(k, u, v, 1.4, stripe)
  for (const [u, v, t] of r.cabanas || []) {
    const p = at(u, v, t)
    k.box(...p(0, -1.54), 2.404, 3.54, 0.114, 0.152, '#f8efdc|cloth', { r: t })
    for (const y of [2.41, 2.447]) k.box(...p(0, -1.602), y, 3.57, 0.014, 0.014, stripe, { r: t })
    for (const a of [-1, 1]) {
      for (const v of [-1.32, 1.32]) k.box(...p(1.554 * a, v), 0.12, 0.156, 0.171, 0.183, brass, { r: t })
      k.box(...p(1.42 * a, -1.3), 1.041, 0.32, 0.165, 0.14, stripe, { r: t })
      k.box(...p(1.563 * a, 0), 2.355, 0.079, 2.82, 0.144, '#d6ba8d|wood', { r: t })
      planter(k, ...p(1.74 * a, -1.73), 0.013, 0.247, 'bird', '#d1bf9a|concrete')
    }
    for (let i = 0; i < 15; i++) k.box(...p(0, -1.25 + 0.18 * i), 2.443, 3.26, 0.067, 0.093, '#ddc6a0|wood', { r: t })
    k.hang('wicker', ...p(0, 0.12), 1.974, 0.17, '#d9af79|cane', 0.48)
  }
}

function parasol(k, u, v, R, col) {
  const edge = (i, r, h) => [u + r * Math.cos((i * PI) / 8), v + r * Math.sin((i * PI) / 8), h]
  k.cyl(u, v, 2.669, 0.035, 0.069, brass)
  for (let i = 0; i < 16; i++) {
    if (!(i % 2)) k.pole(...edge(i, R * 0.6, 2.416), ...edge(i, R, 2.072), 0.012, oak)
    k.to.quad(edge(i, R + 0.003, 1.94), edge(i + 1, R + 0.003, 1.94), edge(i + 1, R + 0.003, 1.966), edge(i, R + 0.003, 1.966), col)
  }
}

function poolBar(k, r, id) {
  const desert = id === 'a28e3a49',
    tropical = id === 'c507028f'
  resort(k, r, desert, tropical)
  if (!r.hut) return
  const [x, v, t] = r.hut,
    p = at(x, v, t)
  const box = (u, z, h, w, d, b, c, opts = {}) => k.box(...p(u, z), h, w, d, b, c, { r: t, ...opts })
  const pole = (ax, az, ah, bx, bz, bh, r, col) => k.pole(...p(ax, az), ah, ...p(bx, bz), bh, r, col)
  const trim = desert ? '#573327|wood' : '#3f2f23|wood'
  const timber = desert ? '#a45731|wood' : '#925d3e|wood'
  const top = desert ? '#5e4c46|marble' : '#c0a371|wood'
  // Courses of overlapping terracotta or timber shingles following all four hips.
  const palette = desert
    ? ['#9b5235', '#ad5e40', '#bb7353', '#9f5d45', '#97442e']
    : ['#594e42', '#55483d', '#4e443d', '#655344', '#615248']
  const random = dice(487)
  for (let side = 0; side < 4; side++) {
    const point = (d, l, dy) => {
      const a = side % 2 ? (side === 1 ? 1 : -1) * (3.8 - d) : l
      const b = side % 2 ? l : (side === 2 ? 1 : -1) * (2.4 - d)
      return [...p(a, b), 2.5 + d * 0.625 + dy]
    }
    const count = desert ? 11 : 17
    for (let j = 0; j < count; j++) {
      const gap = 2.4 / count,
        a = gap * j,
        b = gap * (j + 1)
      const length = (side % 2 ? 2.4 : 3.8) - a
      const n = Math.ceil((length * 2) / (desert ? 0.181 : 0.246))
      const edge = (d, i) => Math.max(-length + d - a, Math.min(length - d + a, length * ((2 * i) / n - 1)))
      for (let i = 0; i < n; i++) {
        const R = random(),
          lift = 0.045 + 0.012 * R
        const u0 = edge(a, i) + 0.003,
          u1 = edge(a, i + 1) - 0.003
        const d0 = edge(b, i),
          d1 = edge(b, i + 1)
        const col = palette[Math.floor(R * palette.length)] + '|concrete'
        const l = point(a, u0, lift),
          h = point(a, u1, lift)
        k.to.quad(l, h, point(b, d1, 0.018), point(b, d0, 0.018), col)
        k.to.quad(l, h, point(a, u1, 0.012), point(a, u0, 0.012), trim)
      }
    }
  }
  for (const a of [-1, 1]) {
    for (const b of [-1, 1]) {
      pole(a * 3.8, b * 2.4, 2.57, a * 1.4, 0, 4.068, 0.057, desert ? '#c17652|concrete' : timber)
      box(2.9 * a, 1.5 * b, 0.1, 0.216, 0.216, 0.31, trim)
      box(2.9 * a, 1.5 * b, 2.245, 0.198, 0.198, 0.161, trim)
      pole(2.9 * a, 1.5 * b, 1.91, 2.31 * a, 1.5 * b, 2.42, 0.054, timber)
    }
    box(0, 2.334 * a, 2.375, 7.66, 0.139, 0.16, trim)
    box(0, 2.413 * a, 2.45, 7.64, 0.022, 0.038, timber)
    box(3.731 * a, 0, 2.375, 0.139, 4.703, 0.16, trim)
    box(2.75 * a, -0.88, 0.127, 0.165, 0.936, 1.008, timber)
    planter(k, ...p(3.48 * a, -1.94), 0.006, 0.296, desert ? 'agave' : 'bird', desert ? '#b75c3c|concrete' : '#8a7960|concrete')
  }
  pole(-1.47, 0, 4.053, 1.47, 0, 4.053, 0.067, desert ? '#c17652|concrete' : timber)
  box(0, 0, 2.437, 7.416, 4.568, 0.054, timber, { deck: 0.137 })
  for (let i = 0; i < 15; i++) box(-3.5 + i * 0.5, 0, 2.365, 0.076, 4.69, 0.083, trim)
  box(0, -2.38, 2.283, 3.128, 0.162, 0.401, trim)
  for (const y of [2.29, 2.635]) box(0, -2.465, y, 3.14, 0.027, 0.019, brass)
  label(k, desert ? 'BILL’S GRILL' : 'L A G O O N   B A R', ...p(0, -2.473), 2.302, 2.886, 0.322, t, '#ffe6b6', 0.83)
  // A lit bottle shelf and counter with a narrow metal drip tray.
  for (const y of [1.117, 1.567, 2.024]) {
    box(0, 0.91, y, 5.34, 0.3, 0.044, trim)
    box(0, 0.752, y + 0.027, 5.34, 0.024, 0.018, brass)
    box(0, 0.788, y - 0.023, 5.21, 0.035, 0.02, light)
  }
  for (const a of [-2.644, -1.53, -0.535, 0.466, 1.47, 2.644]) box(a, 0.871, 1.117, 0.023, 0.22, 0.94, brass)
  box(0, -1.305, 0.14, 5.388, 0.071, 0.863, desert ? '#287674|tile' : '#88523c|wood', { rib: desert ? undefined : 0.051 })
  for (const h of [0.113, 0.952]) box(0, -1.344, h, 5.367, 0.069, 0.082, trim)
  box(0, -1.332, 1.044, 5.649, 0.031, 0.034, light)
  box(0, -1.421, 1.106, 5.701, 0.019, 0.036, top)
  pole(-2.68, -1.499, 0.291, 2.68, -1.499, 0.291, 0.023, brass)
  for (let i = 0; i < 6; i++) pole(-2.53 + i * 1.01, -1.52, 0.291, -2.53 + i * 1.01, -1.259, 0.291, 0.017, brass)
  for (let i = 0; i < 17; i++) box(0.212 + i * 0.036, -1.049, 1.151, 0.02, 0.141, 0.009, nickel)
  for (const u of [-1.85, 1.84]) {
    k.prop('menu', ...p(u, -1.157), 1.151, t + u * 0.084, { solid: false })
    k.prop('posy', ...p(u, -0.929), 1.15, t, { s: 1.26, a: desert ? '#da6543' : '#f7e6cb' })
  }
  for (const [name, a, b] of [
    ['spritz', -1.469, -1.061],
    ['juice', 1.536, -0.98],
    ['tumbler', -0.152, -1.219],
    ['martini', -1.147, -1.22],
  ]) {
    k.cyl(...p(a, b), 1.15, 0.088, 0.005, '#bb9d76|cane')
    k.prop(name, ...p(a, b), 1.156, t, { s: 1.18, solid: false })
  }
  k.prop('bowl', ...p(-0.7, -0.848), 1.151, t, { s: 1.19 })
  k.prop('fruit', ...p(-0.7, -0.848), 1.214, t, { s: 1.4 })
  // The seats slide with the guests. Tint the actual upholstered top.
  for (const q of k.seats) {
    if (q.chair?.name !== 'stool_ring') continue
    q.chair.A = read(desert ? '#b85c3c|leather' : '#456962|leather')
    q.chair.B = read('#9d7342|wood')
  }
}

// Orthogonal joinery in a wall's own plane. Positive offset faces into the room.
function wall(k, x, v, r = 0) {
  const turn = at(x, v, r),
    p = (u, off) => turn(u, -off)
  const block = (u, h, w, b, d, off, c, options = {}) => k.box(...p(u, off), h, w, d, b, c, { r, ...options })
  const picture = (art, u, h, w, d, off, frame = brass) => k.art(PICS[art], ...p(u, off), h, w, d, r, { frame, view: false })
  const frame = (u, h, w, b, off, t, col) => {
    for (const side of [-1, 1]) block(u + side * (w - t) * 0.5, h, t, b, t, off, col)
    for (const y of [h, h + b - t]) block(u, y, w - 2 * t, t, t, off, col)
  }
  const lantern = (u, h, length = 0.57, off = 0.18, finish = brass) => {
    block(u, h + 0.037, 0.118, length - 0.07, 0.049, off, finish)
    block(u, h + 0.109, 0.04, 0.038, 0.194, off + 0.068, finish)
    const pt = p(u, off + 0.163)
    k.cyl(...pt, h, 0.052, length, light)
    for (const y of [h - 0.016, h + length - 0.044]) k.cyl(...pt, y, 0.061, 0.061, finish)
  }
  const sign = (s, u, h, w, d, off, ink, bright, font) => label(k, s, ...p(u, off), h, w, d, r, ink, bright, font)
  return { p, block, picture, frame, lantern, sign }
}

const gilt = '#d3a257|brass',
  dark = '#39251d|wood'

function panelledWall(k, x, v, r, span, art) {
  const { p, block, frame, picture, lantern } = wall(k, x, v, r)
  const step = span / art.length,
    marble = '#5b3426|marble'
  block(0, 0.031, span, 2.92, 0.072, 0.131, '#44251c|wood')
  for (const [h, hg, c] of [
    [0.032, 0.119, dark],
    [0.764, 0.066, walnut],
    [0.831, 0.019, gilt],
    [2.754, 0.131, walnut],
    [2.887, 0.072, brass],
  ])
    block(0, h, span, hg, 0.167, 0.216, c)
  for (let i = 0; i <= art.length; i++) {
    const u = -0.5 * span + i * step
    block(u, 0.114, 0.194, 2.693, 0.093, 0.208, marble)
    for (const off of [-0.081, 0.081]) block(u + off, 0.153, 0.01, 2.552, 0.02, 0.262, brass)
    if (i > 0 && i < art.length && r !== PI) lantern(u, 1.44, 0.532, 0.249)
    if (i === art.length) break
    const a = u + step * 0.5
    for (const side of [-1, 1]) frame(a + side * step * 0.222, 0.162, step * 0.423, 0.554, 0.201, 0.035, '#76402f|wood')
    frame(a, 0.934, step - 0.391, 1.733, 0.192, 0.041, walnut)
    frame(a, 1.01, step - 0.52, 1.577, 0.197, 0.012, gilt)
    block(a, 1.026, step - 0.584, 1.51, 0.017, 0.182, '#692e21|velvet')
    const width = step * 0.49,
      y = 1.097,
      height = 1.284
    picture(art[i], a, y, width, height, 0.229, '#c69757|brass')
    frame(a, y - 0.043, width + 0.086, height + 0.086, 0.252, 0.036, '#8b5923|brass')
    k.pole(...p(a - width * 0.28, 0.435), 2.551, ...p(a + width * 0.28, 0.435), 2.551, 0.025, gilt)
    for (const e of [-1, 1]) k.pole(...p(a + width * 0.19 * e, 0.212), 2.556, ...p(a + width * 0.19 * e, 0.435), 2.556, 0.011, brass)
    block(a, 2.522, width * 0.522, 0.012, 0.028, 0.431, light)
    // Recessed, stepped timber arch with separate gilded mouldings.
    if (r === PI) {
      const path = (angle, off, y) => [...p(a + (step * 0.5 - 0.143) * Math.cos(angle), off), 2.156 + 0.585 * Math.sin(angle) + y]
      for (let n = 0; n < 24; n++) {
        const t0 = (n * PI) / 24,
          t1 = ((n + 1) * PI) / 24
        k.to.quad(path(t0, 0.585, 0), path(t0, 0.585, 0.158), path(t1, 0.585, 0.158), path(t1, 0.585, 0), walnut)
        k.to.quad(path(t0, 0.585, 0), path(t0, 0.327, 0), path(t1, 0.327, 0), path(t1, 0.585, 0), dark)
        for (const h of [0, 0.114]) k.pole(...path(t0, 0.609, h), ...path(t1, 0.609, h), 0.017, gilt)
      }
      block(a, 2.624, 0.157, 0.244, 0.122, 0.559, gilt)
    }
  }
}

function marble(k, r) {
  const a = r.w * 0.5,
    b = r.d * 0.5
  panelledWall(k, 0, -b, PI, r.w - 1.6, ['bloom', 'dunes', 'field', 'sea', 'desert'])
  for (const s of [-1, 1]) panelledWall(k, s * a, 0, -PI * 0.5 * s, r.d - 0.52, ['desert', 'surf', 'bloom'])
  // Shallow coffered ceiling with beads at the intersections.
  for (let j = 0; j < 5; j++) {
    const v = (j - 2) * 2.265
    k.box(0, v, 2.806, r.w - 0.4, 0.175, 0.163, dark)
    k.box(0, v, 2.782, r.w - 0.47, 0.113, 0.029, brass)
    for (let i = 0; i < 19; i++) k.box(-a + 0.55 + i * 1.1, v, 2.759, 0.164, 0.231, 0.036, gilt)
  }
  k.box(0, 5.349, 2.581, 15.64, 0.655, 0.231, walnut)
  k.box(0, 5.01, 2.59, 15.48, 0.053, 0.034, gilt)
  for (const s of [-1, 1]) {
    for (const x of [7.48, 9.21]) {
      k.box(x * s, 5.19, 0.042, 0.236, 0.496, 2.883, walnut, { rib: 0.047 })
      for (const y of [0.16, 0.953, 2.46, 2.673]) k.box(x * s, 5.19, y, 0.304, 0.596, 0.06, brass)
    }
    planter(k, 8.422 * s, 4.942, 0.036, 0.328, 'bird', '#af7e43|brass')
  }
  const w = wall(k, 0, b)
  w.block(0, 2.359, 3.483, 0.433, 0.102, 0.805, dark)
  w.frame(0, 2.359, 3.483, 0.433, 0.859, 0.024, brass)
  w.sign('M A R B L E   B A R', 0, 2.425, 3.15, 0.291, 0.875, '#efd491', 0.71, '600 86px Georgia, serif')
  for (let i = 0; i < 10; i++) {
    const x = (i - 4.5) * 1.473
    w.frame(x, 0.204, 1.37, 0.71, 2.619, 0.028, brass)
    if (i % 2 === 0) k.prop('candle', x, 3.304, 1.095, 0, { s: 1.45, solid: false })
  }
  w.block(0, 1.021, 14.977, 0.031, 0.074, 2.654, gilt)
  w.block(0, 0.974, 14.955, 0.013, 0.038, 2.65, '#ffc780|glow')
  for (const [name, x, v] of [
    ['spritz', 4.78, 3.25],
    ['martini', 3.33, 3.29],
    ['tumbler', 3.61, 3.28],
    ['red', -4.8, 3.37],
    ['beer', -0.877, 3.42],
  ]) {
    k.cyl(x, v, 1.095, 0.072, 0.004, '#7d5037|leather')
    k.prop(name, x, v, 1.1, 0, { solid: false, s: 1.12 })
  }
}

function placeSettings(k, warm) {
  for (const [i, t] of k.tops.entries()) {
    if (t.bare || t.y < 0.72 || t.y > 0.91) continue
    const x = t.u + ((i % 2) * 2 - 1) * Math.min(0.21, t.R ? 0.5 * t.R : t.w * 0.29),
      v = t.v + 0.091
    k.prop(i % 3 ? 'tumbler' : 'water', x, v, t.y, 0.52, { solid: false })
    if (warm && i % 3 === 0) k.prop('candle', 2 * t.u - x, t.v - 0.093, t.y, 0, { s: 1.12, solid: false })
  }
}

// Glass Brasserie. A deep pelmet, fluted pilasters, long walnut ribbons and
// a separate sommelier's station in front of the existing cellar.
function glass(k, r) {
  const h = r.H || 3,
    a = r.w / 2,
    b = r.d / 2
  const wood = '#4e3023|wood',
    silk = '#bead91|cloth',
    iron = '#322c26|steel'
  placeSettings(k, true)
  for (let i = 0; i < 13; i++) {
    const x = (i - 6) * 2.145
    k.box(x, 0, h - 0.229, 0.115, r.d - 0.322, 0.24, wood)
    for (const side of [-1, 1]) k.box(x + side * 0.076, 0, h - 0.176, 0.024, r.d - 0.434, 0.021, brass)
    if (i % 2 === 0) k.prop('curtain', x, -b + 0.23, 0.046, 0, { s: [0.523, h - 0.245, 0.229], a: silk, solid: false })
  }
  for (let i = 0; i < 5; i++) {
    const v = (i - 2) * 3.59
    k.box(0, v, h - 0.34, r.w - 0.32, 0.15, 0.189, wood)
    k.box(0, v - 0.091, h - 0.31, r.w - 0.332, 0.028, 0.036, light)
  }
  for (const s of [-1, 1]) {
    const wallSide = wall(k, s * a, 0, -s * PI * 0.5)
    wallSide.block(0, 0.059, r.d - 0.44, h - 0.174, 0.031, 0.159, '#5c4535|wood', { rib: 0.133 })
    for (let i = 0; i < 6; i++) {
      const u = (i - 2.5) * 2.654
      wallSide.frame(u, 0.194, 2.495, h - 0.772, 0.194, 0.053, brass)
      wallSide.block(u, 0.259, 2.341, h - 0.908, 0.025, 0.188, i % 2 ? silk : '#635448|velvet')
      if (i % 2) wallSide.lantern(u, 1.73, 0.914, 0.219)
      else wallSide.picture(['flow', 'surf', 'contour'][(i / 2) | 0], u, 1.067, 1.75, 1.867, 0.242, iron)
    }
    k.box(0, (b - 0.342) * s, h - 0.413, r.w - 0.44, 0.48, 0.381, wood)
    k.box(0, (b - 0.574) * s, h - 0.437, r.w - 0.477, 0.052, 0.046, brass)
  }
  // The existing low pendants were hung for a three metre room. Drop rods
  // continue to this room's taller ceiling.
  for (const p of k.props.filter((p) => ['drum', 'cone', 'chandelier'].includes(p.name))) {
    k.pole(p.u, p.v, 2.5, p.u, p.v, h, 0.012, iron)
    k.cyl(p.u, p.v, h - 0.061, 0.107, 0.06, brass)
    if (p.name === 'drum') k.cyl(p.u, p.v, p.y - 0.013, p.s[0] * 0.986, 0.013, brass)
  }
  const back = wall(k, 0, b)
  back.block(0, 2.941, r.w - 0.72, h - 3.11, 0.282, 0.224, wood, { rib: 0.087 })
  back.block(0, 2.898, r.w - 0.694, 0.104, 0.578, 0.316, brass)
  back.block(0, 2.869, r.w - 0.73, 0.035, 0.049, 0.556, light)
  back.sign('g l a s s', 0, 3.049, 3.77, 0.761, 0.415, '#f7e6be', 0.7, '500 80px Georgia, serif')
  for (const side of [-1, 1]) {
    const x = 10.831 * side
    back.block(x, 2.51, 5.487, 0.346, 0.914, 0.593, wood)
    back.sign(side > 0 ? 'W I N E   C E L L A R' : 'B R A S S E R I E', x, 2.549, 3.714, 0.258, 1.063, '#ffd690', 0.73)
    for (const z of [0.049, 2.47]) back.block(x, z, 5.493, 0.056, 0.85, 0.651, brass)
  }
  const station = wall(k, 10.833, 6.83)
  station.block(0, 0.033, 3.429, 0.948, 0.553, 0, wood, { rib: 0.039 })
  station.block(0, 0.989, 3.587, 0.063, 0.701, 0, '#4c3b33|marble')
  for (const z of [0.077, 0.932]) station.block(0, z, 3.46, 0.039, 0.591, 0, brass)
  station.block(0, 0.965, 3.449, 0.015, 0.027, 0.311, light)
  const top = 1.052
  for (const [u, v] of [
    [-1.012, 0.09],
    [-0.87, 0.111],
    [-0.966, -0.081],
    [0.29, -0.105],
    [0.43, -0.09],
    [0.886, 0.089],
  ]) {
    k.prop('wine_bottle', ...station.p(u, v), top, 0.14 * Math.sin(u * 26), { s: 1.097 })
  }
  for (const x of [0.24, 0.75]) k.prop('glasses', ...station.p(x, 0.188), top)
  k.prop('napkin', ...station.p(-0.665, 0.211), top, 0.11)
  k.prop('white', ...station.p(-0.202, 0.199), top, 0, { s: 0.991 })
  k.prop('bucket', ...station.p(-0.36, -0.06), top, 0.6, { s: 1.21 })
  k.prop('red', ...station.p(-0.339, 0.181), top, 0, { s: 1.14 })
  k.prop('menu', ...station.p(-1.446, 0.1), top, 0.452)
  k.prop('orchid', ...station.p(1.423, -0.063), top, 0, { s: 1.22 })
  for (const x of [9.733, 11.852]) {
    k.hang('cone', x, 6.8, 1.89, 0.173, brass, h - 1.89)
  }
}

// A pleated silk lantern. The shade is translucent at the seam, with dark
// cane bindings and a separate bulb held inside.
function lantern(k, u, v, base, R, h, ceiling, col) {
  const n = 32,
    top = base + h
  const pt = (i, z, r) => [u + Math.cos((i * 2 * PI) / n) * r, v + Math.sin((i * 2 * PI) / n) * r, z]
  for (let i = 0; i < n; i++) {
    const c = i % 2 ? col : '#eac692|cane'
    k.to.quad(pt(i, base, R * 0.81), pt(i + 1, base, R * 0.81), pt(i + 1, base + h * 0.54, R), pt(i, base + h * 0.54, R), c)
    k.to.quad(pt(i, base + h * 0.54, R), pt(i + 1, base + h * 0.54, R), pt(i + 1, top, 0.56 * R), pt(i, top, 0.56 * R), c)
  }
  for (const [y, f] of [
    [base, 0.82],
    [base + h * 0.54, 1.01],
    [top, 0.57],
  ])
    k.cyl(u, v, y, R * f, 0.012, walnut, { n })
  k.cyl(u, v, top, 0.009, Math.max(0.012, ceiling - top), brass)
  k.cyl(u, v, base - 0.008, R * 0.687, 0.015, light, { n })
}

function lobbyWall(k, r, side, palm, bangkok) {
  const a = r.w / 2,
    h = r.H || 3,
    d = r.d
  const { p, block, picture, frame, lantern } = wall(k, side * a, 0, -side * PI * 0.5)
  const tone = palm ? '#754b30|wood' : bangkok ? '#3d5558|marble' : '#d5bc91|wood'
  const ground = palm ? '#c6a174|cane' : bangkok ? '#306569|velvet' : '#f0e6ce|slab'
  const fixture = palm ? walnut : gilt
  for (const [y, b, c] of [
    [0.042, 0.135, tone],
    [h - 0.245, 0.117, tone],
    [h - 0.122, 0.049, light],
  ])
    block(0, y, d - 0.354, b, 0.227, 0.174, c)
  block(0, 0.18, d - 0.33, h - 0.451, 0.052, 0.179, ground, palm ? { rib: 0.084 } : {})
  // Inset art bays with lit sconces, alternating with full-height battens.
  for (let j = -2; j <= 2; j++) {
    const step = (d - 0.66) / 5,
      u = j * step,
      b = h - 0.709
    if (j % 2 === 0) {
      frame(u, 0.294, step - 0.217, b, 0.227, 0.039, fixture)
      frame(u, 0.38, step - 0.385, b - 0.172, 0.232, 0.017, fixture)
      const art = (palm ? ['palm', 'dunes', 'bloom'] : bangkok ? ['city', 'contour', 'shapes'] : ['sea', 'palm', 'surf'])[(j + 2) / 2]
      picture(art, u, h * 0.222, Math.min(1.87, step * 0.68), h * 0.532, 0.262, fixture)
    } else {
      for (let i = -8; i <= 8; i++) {
        const u0 = u + i * 0.149
        block(u0, 0.215, 0.057, h - 0.564, 0.092, 0.249, tone)
        if (Math.abs(i) === 6) block(u0, 0.215, 0.016, h - 0.566, 0.009, 0.298, light)
      }
      lantern(u, 1.09, 0.928, 0.331, fixture)
      const q = p(u, 0.732)
      if (j * side > 0) planter(k, ...q, 0.04, 0.395, palm ? 'bangalow' : 'bird', bangkok ? '#315054|glaze' : '#c49b64|concrete')
    }
  }
}

function reception(k, r, id) {
  const palm = id === 'c507028f',
    bangkok = id === '7cced6bf'
  const florida = !bangkok && !palm
  const h = r.H || 3,
    a = r.w * 0.5,
    b = r.d * 0.5
  const trim = palm ? '#784b2b|wood' : bangkok ? '#9d733c|brass' : '#bfa370|brass'
  const timber = palm ? '#79492e|wood' : bangkok ? '#0e353b|wood' : '#cfb893|wood'
  const stone = palm ? '#ae976e|slab' : bangkok ? '#234045|marble' : '#ebe0c8|marble'
  const back = wall(k, 0, b)
  // Cove and canopy over the reception desks.
  back.block(0, h - 0.176, r.w - 0.47, 0.159, 1.148, 0.697, timber)
  back.block(0, h - 0.201, r.w - 0.65, 0.044, 0.032, 1.266, light)
  back.block(0, h - 0.31, 9.849, 0.235, 1.636, 2.114, stone)
  back.block(0, h - 0.318, 9.874, 0.061, 0.055, 2.934, trim)
  back.block(0, h - 0.322, 9.788, 0.019, 0.034, 2.966, light)
  for (let i = 0; i < 3; i++) {
    const u = (i - 1) * 2.9
    for (const y of [0.101, 0.932]) back.block(u, y, 2.286, 0.042, 0.122, 2.615, trim)
    back.block(u, 1.024, 2.421, 0.046, 0.011, 2.705, trim)
    k.prop('till', u - 0.769, b - 2.418, 1.075, 0, { s: 0.52, solid: false })
    k.prop('menu', u + 0.51, b - 2.38, 1.076, 0.164, { solid: false, s: 0.79 })
    for (const u0 of [u - 0.816, u + 0.816]) {
      k.cyl(u0, b - 2.33, h - 0.324, 0.089, 0.023, brass)
      k.cyl(u0, b - 2.33, h - 0.329, 0.067, 0.021, light)
    }
  }
  for (const side of [-1, 1]) {
    lobbyWall(k, r, side, palm, bangkok)
    for (const u of [2.61, 4.31, a - 1.33]) back.lantern(side * u, 1.41, 0.861, 0.265, trim)
    const end = side * (a - 2.136)
    back.block(end, 0.036, 2.192, 0.458, 0.969, 1.32, stone)
    back.block(end, 0.47, 2.231, 0.053, 1.053, 1.32, trim)
    back.block(end, 0.518, 2.147, 0.022, 0.94, 1.32, '#402e22|concrete')
    for (let i = 0; i < 8; i++)
      k.plant(
        i === 3 ? 'bird' : 'fern',
        ...back.p(end + (i - 3.5) * 0.236, 1.32 + 0.13 * Math.sin(i * 3.6)),
        0.536,
        i === 3 ? 0.761 : 0.433,
      )
    planter(k, side * 4.971, b - 2.58, 0.047, 0.387, palm ? 'bangalow' : 'bird', stone)
    for (const z of [-1, 1]) {
      const u = side * (a * 0.49 + z * 2.41)
      k.box(u, -b * 0.25, 0.053, 0.036, 3.46, 0.006, trim)
    }
  }
  // Individual stone insets on a curved timber screen, with the emblem lit
  // from behind. Cover the standard lobby print in this camera version.
  const ground = palm ? '#47301f|wood' : bangkok ? '#18434b|marble' : '#f5ead5|marble'
  back.block(0, 0.076, 4.674, 2.813, 0.071, 0.383, ground)
  back.frame(0, 0.12, 4.565, 2.723, 0.429, 0.028, trim)
  if (palm) {
    back.sign('P U L L M A N', 0, 2.005, 3.351, 0.471, 0.45, '#ffebc9', 0.717)
    back.sign('S E A   T E M P L E', 0, 1.697, 2.247, 0.201, 0.45, '#e5c49e', 0.89)
    for (let i = 0; i < 24; i++) {
      const u = -a + 0.563 + (i * (r.w - 1.13)) / 23
      k.box(u, 0, h - 0.109, 0.062, r.d - 0.375, 0.113, timber)
    }
    for (const off of [-1, 1]) {
      const u = off * (a - 0.695)
      k.box(u, 0.936, 0.032, 0.843, 0.869, h - 0.172, timber, { rib: 0.122 })
    }
    for (const v of [-b + 0.474, -b * 0.25 + 3, b - 3.32]) {
      k.box(0, v, h - 0.213, r.w - 0.327, 0.223, 0.179, trim)
      k.box(0, v - 0.131, h - 0.212, r.w - 0.379, 0.023, 0.028, '#fec782|glow')
    }
    const y = -b * 0.25 + 3
    for (const u of [-a + 0.7, 0, a - 0.7]) {
      k.box(u, y, 0.033, 0.773, 0.773, 0.907, '#886348|slab')
      k.box(u, y, 0.923, 0.809, 0.809, 0.067, trim)
      k.box(u, y, h - 0.432, 0.861, 0.861, 0.227, timber)
      for (let i = 0; i < 6; i++) {
        const x = u - 0.31 + i * 0.124
        k.box(x, y - 0.384, 0.979, 0.05, 0.077, h - 1.377, oak)
      }
      k.box(u, y - 0.422, 1.362, 0.134, 0.036, 0.686, brass)
      k.box(u, y - 0.447, 1.405, 0.092, 0.02, 0.598, light)
    }
    for (const u of [-7.381, -3.18, 3.18, 7.381]) lantern(k, u, 2.4, 2.234, 0.261, 0.453, h, '#c28951|cane')
    for (const u of [-7.31, 7.31]) planter(k, u, 0.643, 0.042, 0.392, 'bird', '#916141|concrete')
  } else if (bangkok) {
    // A sculpted fan of burnished fins, above fluted jade.
    for (let i = 0; i < 41; i++) {
      const t = (i * PI) / 40,
        d = 0.662 + 0.128 * Math.sin(t * 7) ** 2
      k.pole(
        ...back.p(0.45 * Math.cos(t), 0.475),
        1.984 + 0.225 * Math.sin(t),
        ...back.p(2.41 * d * Math.cos(t), 0.475),
        1.984 + d * Math.sin(t),
        0.017,
        gilt,
      )
    }
    back.sign('I N N S i D E', 0, 1.581, 3.214, 0.365, 0.479, '#ffe9bf', 0.862)
    for (const v of [-b + 0.671, -b + 3.433, 0.359, b - 3.395]) {
      k.box(0, v, h - 0.104, r.w - 0.55, 0.338, 0.112, timber)
      for (const s of [-1, 1]) k.box(0, v + 0.14 * s, h - 0.131, r.w - 0.52, 0.027, 0.02, light)
    }
    for (let i = -4; i <= 4; i++) {
      const u = i * 2.744
      k.box(u, 0, h - 0.171, 0.057, r.d - 0.417, 0.074, trim)
      if (i % 2 !== 0)
        for (let j = 0; j < 3; j++) {
          const x = u + 0.44 * Math.cos(j * 2.143),
            v = 1.719 + 0.44 * Math.sin(j * 2.143)
          k.hang('globe', x, v, 2.107 + 0.202 * j, 0.146 - 0.019 * j, brass, h - 2.107 - 0.202 * j)
        }
    }
    for (const u of [-6.417, 6.358]) planter(k, u, 2.938, 0.053, 0.416, 'bird', '#224144|glaze')
  } else {
    back.sign('H I L T O N', 0, 1.942, 3.328, 0.582, 0.451, '#264662', 0.154, '600 88px Georgia, serif')
    back.sign('W E S T   P A L M   B E A C H', 0, 1.693, 3.176, 0.176, 0.451, '#765233', 0.217)
    for (const s of [-1, 1]) {
      for (let j = 0; j < 3; j++) {
        const u = s * (a - 2.464 + j * 0.494)
        k.box(u, 0, h - 0.117, 0.199, r.d - 0.681, 0.124, '#e9dfce|wood')
        k.box(u, 0, h - 0.126, 0.037, r.d - 0.665, 0.027, trim)
      }
      for (const v of [-5.632, 2.619]) planter(k, s * 7.959, v, 0.033, 0.394, 'bangalow', '#cbaf78|brass')
    }
    // A cloud of brushed-gold and pearl glass discs over the central table.
    const total = 53,
      random = dice(1137)
    k.cyl(0, 2.55, h - 0.058, 1.325, 0.048, trim, { n: 48 })
    for (let j = 0; j < total; j++) {
      const r = Math.sqrt((j + 0.5) / total),
        a = j * 2.39996
      const u = r * Math.cos(a) * 1.18,
        v = 2.55 + r * Math.sin(a) * 1.18
      const base = 2.127 + 0.613 * r + 0.168 * random()
      k.cyl(u, v, base, 0.004, h - base, brass, { n: 6 })
      k.cyl(u, v, base, 0.076, 0.054, j % 3 ? light : brass)
      k.cyl(u, v, base + 0.054, 0.064, 0.022, brass)
    }
    for (const v of [-6.654, -4.731, 0.852, 3.983]) {
      k.box(0, v, h - 0.142, r.w - 0.421, 0.153, 0.164, '#f5ede0|wood')
      k.box(0, v, h - 0.151, r.w - 0.446, 0.104, 0.026, trim)
    }
    for (const v of [-5.323, 0.546, 3.775]) {
      k.box(0, v, 0.031, r.w - 0.654, 0.064, 0.003, '#a79163|brass')
      k.box(0, v + 0.088, 0.031, r.w - 0.654, 0.022, 0.003, '#a79163|brass')
    }
  }
}

// Bangkok. Brass screens, rippled white stone and ribbed arches over the
// central aisle echo the illuminated vault on the roof.
function dining(k, r) {
  const h = r.H || 3,
    b = r.d * 0.5,
    a = r.w * 0.5
  const ivory = '#e5dbc9|slab',
    wheat = '#aba090|velvet'
  placeSettings(k, false)
  windowTable(k)
  // Curved pools of foliage and short brass partitions pace the long room.
  for (const x of [-11.25, -3.75, 3.75, 11.25]) {
    for (const v of [-3.75, 0.85]) {
      if (v > 0 && x > 0) continue
      k.box(x, v, 0.032, 0.434, 1.46, 0.588, '#385856|marble', { rib: 0.053 })
      for (const h of [0.056, 0.553, 0.619]) k.box(x, v, h, 0.448, 1.469, 0.024, brass)
      k.box(x, v, 0.645, 0.397, 1.445, 0.018, '#493622|concrete')
      for (let i = 0; i < 6; i++)
        k.plant(i === 3 ? 'bird' : 'fern', x + 0.062 * Math.sin(i * 3.8), v + (i - 2.5) * 0.247, 0.662, i === 3 ? 0.586 : 0.338)
      for (const side of [-1, 1]) k.pole(x, v + side * 0.661, 0.614, x, v + side * 0.661, 1.254, 0.015, brass)
      k.pole(x, v - 0.658, 1.254, x, v + 0.658, 1.254, 0.014, brass)
    }
  }
  for (const side of [-1, 1]) {
    const w = wall(k, side * a, 0, -side * PI * 0.5)
    w.block(0, 0.047, r.d - 0.347, h - 0.132, 0.085, 0.185, ivory, { rib: 0.067 })
    for (let j = -2; j <= 2; j++) {
      const u = j * 2.746
      w.frame(u, 0.212, 2.457, h - 0.437, 0.25, 0.037, brass)
      w.block(u, 0.321, 2.254, h - 0.641, 0.014, 0.244, wheat)
      if (j % 2) w.lantern(u, 1.17, 0.697, 0.287)
      else w.picture(j === 0 ? 'city' : 'palm', u, 0.633, 1.725, 1.696, 0.305)
    }
  }
  const back = wall(k, 0, b)
  for (const side of [-1, 1]) {
    back.block(11.67 * side, 0.084, 5.919, h - 0.13, 0.126, 0.196, '#30494b|marble')
    for (let j = 0; j < 38; j++) back.block(side * (8.85 + j * 0.149), 0.119, 0.026, h - 0.331, 0.171, 0.312, j % 4 ? brass : light)
    for (let i = 0; i < 3; i++) {
      const u = side * (9.342 + i * 1.88)
      planter(k, u, b - 1.166, 0.031, 0.341, 'bird', '#ceb582|brass')
    }
  }
  for (let i = -7; i <= 7; i++) {
    const x = i * 2.019
    k.box(x, 0, h - 0.087, 0.085, r.d - 0.444, 0.086, brass)
    // Stepped cove beside the windows, for depth between the vertical reveals.
    k.box(x, -b + 0.15, 0.872, 0.064, 0.218, h - 1.121, brass)
    k.box(x, -b + 0.265, 0.972, 0.021, 0.028, h - 1.34, '#ffe0af|glow')
  }
  for (const v of [-5.329, 0.212, 3.77, 5.633]) {
    k.box(0, v, h - 0.163, r.w - 0.41, 0.233, 0.113, ivory)
    k.box(0, v - 0.117, h - 0.166, r.w - 0.422, 0.035, 0.037, brass)
    k.box(0, v - 0.09, h - 0.172, r.w - 0.471, 0.029, 0.027, light)
  }
  for (let i = 0; i < 6; i++) {
    const x = -12.315 + 4.918 * i
    // Gilded curved ribs, one over each side of the banquette.
    for (const side of [-1, 1])
      for (let j = 0; j < 14; j++) {
        const p = (t) => [x, side * (b - 0.231 - 0.79 * (1 - Math.cos(t))), h - 1.094 + 0.982 * Math.sin(t)]
        k.pole(...p((j * PI) / 28), ...p(((j + 1) * PI) / 28), 0.027, brass)
      }
  }
  back.block(0, 1.003, 16.453, 0.056, 0.061, 3.044, brass)
  back.block(0, 1.055, 16.432, 0.023, 0.035, 3.044, light)
  k.box(0, -b + 0.899, 1.022, r.w - 1.275, 0.041, 0.041, brass)
  for (let i = 0; i < 6; i++) {
    const x = -11.28 + i * 4.521
    k.prop('pad', x, -b + 0.494, 0.447, PI, {
      s: [0.375, 0.373, 0.159],
      a: i % 2 ? '#927445|velvet' : '#d3bc8a|cloth',
      tilt: -0.27,
      solid: false,
    })
  }
}

function flyingV(k, r) {
  const a = r.w * 0.5,
    b = r.d * 0.5,
    h = r.H || 3
  const adobe = '#b26842|concrete',
    clay = '#803b27|concrete',
    brown = '#62412a|wood',
    turquoise = '#23635c|glaze'
  placeSettings(k, true)
  for (const s of [-1, 1]) {
    const w = wall(k, s * a, 0, -s * PI * 0.5)
    w.block(0, 0.078, r.d - 0.184, h - 0.236, 0.084, 0.194, '#a96642|concrete')
    for (const y of [0.12, 0.859, 2.67]) w.block(0, y, r.d - 0.285, 0.093, 0.086, 0.279, brown)
    for (let j = -2; j <= 2; j++) {
      const u = 2.63 * j
      w.block(u, 0.241, 2.513, 0.581, 0.031, 0.248, '#603825|wood', { rib: 0.061 })
      for (const z of [-1, 1]) w.block(u + z * 1.267, 0.129, 0.069, 2.527, 0.15, 0.237, brown)
      if (j % 2 === 0) {
        w.frame(u, 1.003, 2.227, 1.593, 0.278, 0.039, brown)
        w.picture(j === 0 ? 'desert' : j < 0 ? 'dunes' : 'field', u, 1.058, 2.061, 1.457, 0.279, '#d7bd8f|wood')
      } else {
        w.lantern(u, 1.364, 0.642, 0.294, brown)
        for (const z of [-1, 1]) {
          const base = u + z * 0.652
          for (let j = 0; j < 3; j++) {
            const pt = (i) => [...w.p(base + 0.08 * Math.cos((i * PI) / 2), 0.281), 1.419 + j * 0.291 + 0.158 * Math.sin((i * PI) / 2)]
            k.to.quad(pt(0), pt(1), pt(2), pt(3), j === 1 ? turquoise : '#d39d69|concrete')
          }
        }
      }
    }
  }
  const bWall = wall(k, 0, b)
  bWall.block(0, 2.408, 11.739, 0.444, 0.543, 0.539, brown)
  bWall.block(0, 2.382, 11.721, 0.043, 0.034, 0.815, '#ffcb86|glow')
  bWall.sign('F L Y I N G    V', 0, 2.458, 3.862, 0.337, 0.832, '#f6c58b', 0.821, '600 72px Georgia, serif')
  for (let i = 0; i < 13; i++) {
    const u = (i - 6) * 0.854
    bWall.block(u, 0.156, 0.767, 0.741, 0.027, 2.619, i % 2 ? adobe : clay)
    for (const side of [-1, 1]) {
      k.pole(...bWall.p(u + side * 0.291, 2.654), 0.511, ...bWall.p(u, 2.654), 0.846, 0.011, brass)
      k.pole(...bWall.p(u + side * 0.291, 2.654), 0.511, ...bWall.p(u, 2.654), 0.215, 0.011, brass)
    }
    const pt = (i) => [...bWall.p(u + 0.123 * Math.cos((i * PI) / 2), 2.647), 0.519 + 0.148 * Math.sin((i * PI) / 2)]
    k.to.quad(pt(0), pt(1), pt(2), pt(3), turquoise)
  }
  bWall.block(0, 0.992, 11.45, 0.02, 0.057, 2.682, light)
  for (const y of [0.958, 1.025]) bWall.block(0, y, 11.563, 0.033, 0.142, 2.601, brass)
  // Clay pots and succulents on dark timber sideboards.
  for (const s of [-1, 1]) {
    for (let i = 0; i < 3; i++) {
      const x = s * (6.349 + i * 1.057),
        v = b - 1.01
      k.box(x, v, 0.033, 1.009, 0.717, 0.774, '#583222|wood', { rib: 0.084 })
      k.box(x, v, 0.808, 1.047, 0.799, 0.054, '#714539|marble')
      k.cyl(x, v, 0.862, 0.182, 0.237, i === 1 ? adobe : turquoise, { r2: 0.249 })
      k.cyl(x, v, 1.099, 0.253, 0.151, i === 1 ? adobe : turquoise, { r2: 0.126 })
      k.cyl(x, v, 1.249, 0.127, 0.076, clay)
      k.plant('agave', x, v, 1.318, 0.451)
    }
    if (s === 1) for (const v of [-b + 0.48, 0.548, b - 1.283]) k.box(0, v, h - 0.228, r.w - 0.55, 0.16, 0.191, brown)
  }
  for (const [name, x, v] of [
    ['martini', -2.042, 4.517],
    ['spritz', -3.831, 4.57],
    ['menu', -0.4, 4.525],
    ['beer', 3.587, 4.431],
    ['candle', 1.717, 4.572],
  ]) {
    k.prop(name, x, v, 1.096, 0.2, { s: 1.29, solid: false })
  }
}

// A table for two kept out of the seating simulation. The kitchen otherwise
// sends independent meals to the same place settings during this shot.
function windowTable(k) {
  const table = k.tops.find((t) => Math.abs(t.u - 6.3) < 0.05 && Math.abs(t.v + 6) < 0.05)
  if (!table) return
  const { u, v, y } = table
  const near = (p, d) => Math.abs(p.u - u) < 0.391 && Math.abs(p.v - v) < d
  k.props = k.props.filter((p) => !(near(p, 0.4) && Math.abs(p.y - y) < 0.01))
  k.seats = k.seats.filter((p) => !near(p, 0.77))
  const serve = (name, x, z, h = 0, r = 0, s = 1, a, b) => k.prop(name, u + x, v + z, y + h, r, { s, a, b, solid: false })
  k.box(u, v, y, 0.753, 0.138, 0.002, '#204641|cloth')
  for (const side of [-1, 1]) {
    k.box(u, v + side * 0.057, y + 0.002, 0.752, 0.002, 0.0012, brass)
    const z = side * 0.195
    serve('setting', 0, z, 0, side < 0 ? 0 : PI, 1, '#364c4b|cloth')
    serve('plate', 0, z, 0, 0, 1.08)
    serve(side > 0 ? 'pasta' : 'fish', 0, z, 0.012, 0.42, 1.06)
    serve(side > 0 ? 'red' : 'white', 0.236 * side, -0.007 * side, 0.002, 0, 1.12)
    serve('tumbler', 0.313 * side, -0.088 * side)
  }
  serve('candle', 0.091, 0, 0.002, 0, 1.11)
  serve('posy', -0.109, 0, 0.002, 0.46, 1.15, '#f6e6be', '#303d3b')
}

// Weather and use are most visible as the camera comes down over the café.
function streetFront(k) {
  const random = dice(874)
  // Remnant lengths of grass at the edge of the verge and the two paths.
  const turf = (u, v) => {
    for (let i = 0; i < 6; i++) {
      const x = u + 0.064 * random(),
        y = v + 0.056 * random(),
        d = 0.007 + random() * 0.008,
        a = random() * 0.033
      const green = ['#718443', '#9c9f53', '#536830', '#717f41', '#aba662'][i % 5]
      k.to.tri([x - d, y, 0.037], [x + d, y + a, 0.037], [x - 0.011 + random() * 0.075, y + 0.044, 0.045 + 0.039 * random()], green)
    }
  }
  for (let j = 0; j < 1500; j++) {
    const x = -9 + random() * 16.99
    const y = -20.78 + random() * 4.58
    if ((x < 0 && y < -22.5 - x * 0.276) || (x > 7.39 && y > -19)) continue
    turf(x, y)
  }
  for (let j = 0; j < 510; j++) turf(11.62 + random() * 4.63, -20.41 + random() * 5.7)
  // Timber bollards at the corner. Keep the front path to the sign open.
  for (const [x, v] of [
    [-5, -20.6],
    [-2.76, -21.13],
    [-0.52, -21.61],
    [12.86, -21.63],
    [15.35, -20.79],
    [17.11, -19.14],
  ]) {
    k.cyl(x, v, 0.02, 0.105, 0.65, oak)
    k.cyl(x, v, 0.54, 0.108, 0.05, '#ecead5')
    k.cyl(x, v, 0.67, 0.103, 0.021, '#9a815b|wood')
    for (let j = 0; j < 19; j++) turf(x + random() * 0.35 - 0.21, v + random() * 0.35 - 0.205)
  }
  for (let i = 0; i < 6; i++) k.box(10.666, -13.8 + i * 2.41, 0.09, 2.285, 0.016, 0.005, '#ad9c84')
  // Solar panel rails should follow each pitch, including the front gable.
  for (const [x, y, z, x1, z1, pitch, w, n] of [
    [3.3, -11.9, 4.22, 5.2, 3.23, 1.1, 1, 3],
    [6.2, -4.6, 4.17, 8.2, 3.44, 1.15, 1.05, 4],
  ]) {
    for (let i = 0; i < n; i++) {
      const v = y + i * pitch
      for (const a of [v, v + w]) k.pole(x, a, z, x1, a, z1, 0.017, nickel)
      for (const [u, h] of [
        [x, z],
        [x1, z1],
      ])
        k.pole(u, v, h, u, v + w, h, 0.018, nickel)
    }
  }
  // Fan caps and slats on the ridge ventilators, gutter and fascia. They go when the roof does.
  const street = k.to
  k.to = k.cut
  for (const [x, y, z] of [
    [8.66, -1.4, 3.96],
    [1.9, -7.1, 4.75],
  ]) {
    for (let i = 0; i < 4; i++) k.cyl(x, y, z - 0.28 + i * 0.064, 0.253, 0.029, nickel, { n: 24 })
    k.cyl(x, y, z, 0.253, 0.114, nickel, { r2: 0.141, n: 24 })
  }
  const trim = '#c8cebf|steel'
  k.box(9.405, -4.45, 2.8, 0.158, 11.7, 0.157, trim)
  k.box(7.4, -14.009, 2.85, 4.75, 0.105, 0.093, trim)
  k.pole(2.8, -12.43, 4.422, 2.8, -7.57, 4.422, 0.067, trim)
  for (const x of [3.18, 3.6, 4.02]) k.box(x, -4.92, 5.77, 0.022, 1.16, 0.04, nickel)
  for (let j = 0; j < 9; j++) k.box(3.6, -5.481, 5.12 + j * 0.077, 1.164, 0.068, 0.036, '#7e8079|steel')
  k.to = street
}
