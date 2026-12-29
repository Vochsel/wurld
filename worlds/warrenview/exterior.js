// The Warren View Hotel, on the corner of Enmore and Stanmore Roads in Sydney: the outside. Its two rooms are in rooms.js.
// Everything is drawn in the frame of its Enmore Road front, in metres: s runs along the street towards the corner, q goes in from the wall, and heights are above the corner's floor.
// The outline is OpenStreetMap's, squared up. The street front was measured from one photo (December 2026) whose camera was worked out from that outline;
// the Stanmore Road side comes from a 2017 photo, and the roof, the lounge behind and the garden's plan from an aerial. Heights are good to about 15 cm. The street really does fall two metres past the building.
// The paintings on the garden wall are our own, in the spirit of the real ones.
import { inset } from '../../src/kit/geo.js'
import { band, bars, doors, fixed, hips, level, outline, piece, reveal, run, sash, sheet, surround, tiled, wall } from '../../src/kit/joinery.js'
import { stoves } from '../../src/kit/rooms.js'
import { TIPS, wound } from '../../src/kit/world/oldtree.js'

const RAD = Math.PI / 180, PI = Math.PI, range = (n) => Array.from({ length: Math.max(0, n) }, (_, i) => i)
export const TURN = 65.18, AT = [-4.5, -17.3], C = Math.cos(TURN * RAD), S = Math.sin(TURN * RAD)
export const place = ([s, q]) => [AT[0] + s * C - q * S, AT[1] + s * S + q * C], frame = (x, y) => [(x - AT[0]) * C + (y - AT[1]) * S, -(x - AT[0]) * S + (y - AT[1]) * C]

// ---- measured
// the two-storey part, and the single storey behind it
export const UP = [[0, 0], [19.06, 0], [20.65, 1.52], [20.65, 12.57], [12.83, 12.57], [12.83, 10.05], [-0.5, 10.05], [-0.5, 6.43], [-3.35, 6.43], [-3.35, 0.93], [0, 0.93]]
const REAR = [[20.5, 12.57], [20.4, 22.1], [8.1, 20.8], [8, 15], [1.8, 15.3], [1.7, 10.05], [12.83, 10.05], [12.83, 12.57]]
export const FLOOR = 4, TOP = 7, T = 0.14  // the upper floor, the underside of the eaves, how thick the drawn outer skin is
// how high the footpath is, going along Enmore Road
const FALL = [[-60, -4.4], [-45, -3.7], [-30, -2.95], [-15.5, -2.12], [-11.8, -1.8], [-8.7, -1.6], [-4.8, -1.28], [0, -0.92], [5.8, -0.66], [12, -0.36], [18.5, -0.02], [21, 0], [27, 0.28], [33, 0.6], [45, 1.05], [60, 1.4]]
export const street = (s) => { if (s <= FALL[0][0]) return FALL[0][1]; for (let i = 1; i < FALL.length; i++) if (s <= FALL[i][0]) { const [a, b] = FALL[i - 1], [c, d] = FALL[i]; return b + ((s - a) / (c - a)) * (d - b) } return FALL.at(-1)[1] }
export const lie = (x, y) => { const [s, q] = frame(x, y); return street(s) - Math.min(1.4, Math.max(0, q - 2) * 0.05) - Math.min(14, Math.max(0, -q)) * 0.045 }  // the street falls away from the front wall as well

// openings: from, to, sill, head, and where an arch springs from
const win = (a, b, sill, head, o) => ({ a, b, sill, head, ...o }), barred = (a, b, sill, spring, head) => win(a, b, sill, head, { spring, kind: 'barred' })
const UPSTAIRS = [...[[0.85, 1.72], [2.37, 3.26], [4.55, 5.43]].map(([a, b]) => win(a, b, 4.35, 6.32, { cols: 2 })), ...[[7.12, 8.03], [9.03, 9.92], [12.79, 13.67], [15.26, 16.13], [17.61, 18.48]].map(([a, b]) => win(a, b, 4.62, 6.6, { cols: 3, rows: 2 }))]
const STREET = [barred(0.83, 1.69, 0.77, 2.27, 2.68), barred(2.35, 3.21, 0.77, 2.27, 2.68), win(4.16, 5.76, -0.95, 2.27, { spring: 2.13, kind: 'porch', floor: -0.08 }), barred(7.07, 7.93, 0.99, 2.62, 2.99), win(8.95, 9.94, 0.05, 2.88, { kind: 'door', leaves: 1, col: '#202326|wood', mark: 'W' }), win(12.54, 13.69, 0.05, 2.88, { kind: 'way' }), win(14.98, 16.12, 0.05, 2.88, { kind: 'door', leaves: 2, col: '#202326|wood' }), win(17.05, 18.6, 1.4, 2.92, { kind: 'fixed', cols: 2 })]
// every outer wall of the two-storey part in turn, with its openings (metres along that wall)
export const WALLS = UP.map((p, i) => run(p, UP[(i + 1) % UP.length]))
export const OPEN = [
  [...UPSTAIRS, ...STREET], [],
  [win(0.92, 1.95, 4.62, 6.55, { cols: 3, rows: 2 }), ...[[3.42, 4.3], [5.68, 6.56], [9.1, 9.98]].map(([a, b]) => win(a, b, 4.62, 6.55, { cols: 3, rows: 2 })), win(0.64, 1.99, 0.05, 2.88, { kind: 'door', leaves: 2 }), win(4.55, 5.4, 0.05, 2.88, { kind: 'door', leaves: 1 }), win(5.85, 6.7, 0.05, 2.88, { kind: 'door', leaves: 1 }), win(8.2, 9.52, 0.05, 2.88, { kind: 'door', leaves: 2 })],
  [], [], [win(0.53, 1.38, 4.62, 6.5, { cols: 2 }), win(4.18, 5.08, 4.62, 6.5, { cols: 3, rows: 2 }), win(8.03, 8.93, 4.35, 6.32, { cols: 2 }), win(10.73, 11.63, 4.35, 6.32, { cols: 2 }), win(8.5, 9.8, 0.05, 2.35, { kind: 'door', leaves: 2, col: '#2a2e31|wood' })],
  [win(1.3, 2.2, 4.35, 6.32, { cols: 2 })], [], [win(2.29, 5.29, 4.95, 6.35, { kind: 'wide' })],
  [win(1.4, 2.25, 4.3, 6.26, { cols: 2 }), barred(1.38, 2.18, 0.95, 2.33, 2.65)], [],
]
export const upper = (h) => h.sill > 3.5

const GREEN = '#7a8d59', DEEP = '#54663a', DARK = '#1f2326', IRON = '#1b1d1f|steel', TILE = '#7a5a46|walltile', EDGE = '#8d6a52|walltile', JET = '#15171b|walltile', BAND = '#14161a|glaze', RED = '#5b2a1b|wood', TERRA = '#94614a|rooftile', WHITE = '#eceae2'

// ---- the building
export function shell(k) {
  k.sliced = true  // its pipes, rods and aerial are cut through with the walls
  const low = (i) => OPEN[i].filter((h) => !upper(h)), base = -2.6
  WALLS.forEach((W, i) => wall(k, W, { y0: base, y1: TOP, t: T, col: GREEN, holes: OPEN[i], inner: '#cfc8b8' }))
  // the tiled dado round the public bar, and the plain plinth south of it
  for (const [i, x0] of [[0, 5.82], [1, 0], [2, 0]]) { const o = { x0 }; for (const [y0, y1, out, col] of [[base, 0.24, 0.05, JET], [0.24, 0.342, 0.045, EDGE], [0.342, 0.356, 0.0485, BAND], [0.356, 1.324, 0.045, TILE], [1.324, 1.338, 0.0485, BAND], [1.338, 1.44, 0.045, EDGE], [1.44, 1.6, 0.05, JET], [1.6, 1.735, 0.066, BAND], [1.722, 1.75, 0.084, BAND]]) band(k, WALLS[i], y0, y1, out, col, low(i), o) }
  piece(k, WALLS[0], 5.835, base, 0.05, 1.752 - base, 0.038, 0.1, BAND)  // and its dark edge
  band(k, WALLS[0], base, -0.19, 0.045, DEEP, low(0), { x1: 5.8 }); for (const i of [8, 9, 10]) band(k, WALLS[i], base, -0.19, 0.045, DEEP, [])
  WALLS.forEach((W, i) => { band(k, W, TOP - 0.2, TOP, 0.05, GREEN, OPEN[i].filter((h) => h.head > TOP - 0.2)); for (const h of OPEN[i]) fill(k, W, h) })
  // on the tiles between the doors: a poster, a white board and a small notice, where the photo has them
  for (const [s, y, w, h, draw, edge] of [[11.38, 0.47, 0.84, 1.17, session, '#17191b|wood'], [14.4, 0.5, 0.8, 1.09, specials, '#b9bdbb|steel'], [10.22, 1.14, 0.27, 0.3, notice, '#cfcabb']]) { piece(k, WALLS[0], s, y, w, h, 0.06, 0.03, edge); k.sign('', ...WALLS[0].at(s, 0.08), y + 0.025, w - 0.05, h - 0.05, 0, { rot: WALLS[0].r, draw, px: 640 }) }
  // hood vents painted over long ago, and stub pipes under the eaves
  // fresh paint rolled over scribbles, from the photo: under both windows, up between them and across to the door
  { const P = [[0.46, -0.13], [2.62, -0.13], [2.64, 0.4], [3.98, 0.44], [3.98, 1.02], [3.27, 1], [3.27, 0.7], [2.3, 0.7], [2.29, 1.62], [1.76, 1.58], [1.75, 0.7], [0.46, 0.68]], R = P.flatMap(([x, y], i) => { const [a, b] = P[(i + 1) % P.length], n = Math.max(1, Math.round(Math.hypot(a - x, b - y) / 0.09)); return range(n).map((j) => { const e = (i * 13 + j * 29) % 17; return [x + ((a - x) * j) / n + (e / 17 - 0.5) * 0.026, y + ((b - y) * j) / n + (((e * 7) % 17) / 17 - 0.5) * 0.026] }) }); sheet(k.to, WALLS[0], R, [], 0.004, '#677a48') }
  for (const [s, y] of [[1.3, 3.08], [2.85, 3.08], [6.05, 3.2], [2.05, 6.62], [3.95, 6.62], [6.35, 6.62], [8.55, 6.72], [11.3, 6.72], [14.5, 6.72], [16.9, 6.72]]) { piece(k, WALLS[0], s, y, 0.2, 0.1, 0.05, 0.12, GREEN); piece(k, WALLS[0], s, y + 0.1, 0.24, 0.025, 0.07, 0.17, GREEN) }
  roof(k); pipes(k); awning(k); lounge(k)
}

// dark timber down both sides of an opening and over it, out as far as the tiles
const cased = (k, W, h, col, y0) => { const top = h.head - 0.015; for (const x of [h.a - 0.02, h.b + 0.02]) piece(k, W, x, y0, 0.07, top - y0, -0.0025, 0.155, col); piece(k, W, (h.a + h.b) / 2, top, h.b - h.a + 0.11, 0.07, -0.0025, 0.155, col) }
// what fills each opening
function fill(k, W, h) {
  const mid = (h.a + h.b) / 2, dado = W === WALLS[0] && h.a > 5.82
  if (h.kind === 'barred') { sash(k, W, h, { cols: 2, frame: DARK, sill: dado ? TILE : GREEN }); bars(k, W, h, { col: IRON }); if (dado) for (const x of [h.a + 0.006, h.b - 0.006]) { piece(k, W, x, h.sill, 0.012, 1.44 - h.sill, -0.017, 0.124, '#6b4f3e'); piece(k, W, x, 1.44, 0.012, 0.3, -0.0095, 0.139, '#14161a') } }  // the tiles turn in at its sides
  else if (h.kind === 'fixed') { cased(k, W, h, '#1c1f22|wood', 0.32); fixed(k, W, h, { cols: h.cols, transom: h.sill + 1.05, frame: DARK }); for (const i of range(9)) piece(k, W, mid, 0.34 + i * 0.115, h.b - h.a - 0.02, 0.085, 0.07, 0.03, '#191b1d|wood'); k.sign('WARREN VIEW HOTEL', ...W.at(mid, -0.105), h.sill + 0.52, 1.1, 0.13, 0, { ink: '#f2f0e8', font: '600 80px Avenir Next, Arial, sans-serif', rot: W.r }) }
  else if (h.kind === 'wide') { fixed(k, W, h, { cols: 4, transom: 5.98, frame: DARK }); piece(k, W, mid, h.sill - 0.09, h.b - h.a + 0.2, 0.09, 0.03, 0.2, GREEN); piece(k, W, mid, h.head + 0.02, h.b - h.a + 0.1, 0.36, 0.02, 0.05, '#7f8a78') }
  else if (h.kind === 'door') { cased(k, W, h, h.col || '#43201a|wood', h.sill - 0.08); doors(k, W, h, { leaves: h.leaves, col: h.col || RED, kick: h.col ? undefined : '#9a9c98|steel' }); if (h.mark) k.sign(h.mark, ...W.at(mid, -0.095), 1.35, 0.42, 0.4, 0, { ink: '#eef0ea', font: '500 90px Georgia, serif', rot: W.r }) }
  else if (h.kind === 'way') { cased(k, W, h, '#202326|wood', h.sill - 0.08); surround(k.to, W, h, 0.07, -0.05, -0.2, '#202326|wood'); piece(k, W, mid, 2.25, h.b - h.a - 0.1, 0.07, -0.12, 0.1, '#202326|wood'); sheet(k.glass, W, [[h.a + 0.07, 2.32], [h.b - 0.07, 2.32], [h.b - 0.07, h.head - 0.07], [h.a + 0.07, h.head - 0.07]], [], -0.12, '#a9c6cc') }  // the way in: its doors swing, and are drawn with the bar
  else if (h.kind === 'porch') porch(k, W, h)
  else sash(k, W, h, { cols: h.cols, rows: h.rows || 1, frame: DARK, sill: GREEN })
  // steps from the footpath where it's lower than the floor
  if (h.kind === 'door' || h.kind === 'way') { const s = W.at(mid, 0)[0], q = W.at(mid, 0)[1], g = q < 3 ? street(s) - 0.05 : -0.12, n = Math.round((h.sill - g) / 0.17); for (const i of range(n - 1)) { const o = 0.3 * (n - 1 - i); piece(k, W, mid, g - 0.4, h.b - h.a + 0.1, 0.4 + ((h.sill - g) * (i + 1)) / n, o / 2 - 0.006, o + 0.012, '#6b675f|concrete') } piece(k, W, mid, h.sill - 0.084, h.b - h.a, 0.09, -T / 2 - 0.024, T + 0.072, '#4b4843|concrete') }
}

// the old hotel entrance: a deep recess under a flat arch, its steps going up inside it to a half-glazed door
function porch(k, W, h) {
  const deep = 1.15, up = h.floor, g = street(h.a) - 0.05, mid = (h.a + h.b) / 2, w = h.b - h.a, back = run(W.at(h.a, -deep), W.at(h.b, -deep)), n = 4, STEP = '#66774a|concrete'
  for (const x of [h.a - 0.04, h.b + 0.04]) piece(k, W, x, g - 0.3, 0.08, h.head - g + 0.38, -T - (deep - T) / 2, deep - T, GREEN); piece(k, W, mid, h.head, w + 0.16, 0.08, -T - (deep - T) / 2, deep - T, GREEN)
  for (const i of range(n)) { const top = g + ((up - g) * (i + 1)) / n, o = -0.02 - i * 0.29; piece(k, W, mid, g - 0.5, w - 0.01, top - g + 0.47, (o - deep) / 2, o + deep, STEP); piece(k, W, mid, top - 0.034, w - 0.02, 0.034, (o + 0.03 - deep) / 2, o + 0.01 + deep, '#8d977a|concrete') }  // their edges worn pale
  const door = win(0.42, w - 0.03, up + 0.01, h.head - 0.1); wall(k, back, { y0: up, y1: h.head, t: 0.1, col: GREEN, holes: [door], ends: false }); doors(k, back, door, { leaves: 1, col: '#17191b|wood', set: 0.02, head: 2.05, glass: 1.02, blind: '#8d9592|glaze' })
  // the light over it, with its sensor, and an air brick low in the wall beside it
  piece(k, W, h.a - 0.13, 2.02, 0.1, 0.17, 0.03, 0.06, '#d9d6cc'); k.cyl(...W.at(h.a - 0.13, 0.085), 2.1, 0.04, 0.05, '#c9b8a0'); piece(k, W, 3.27, -0.38, 0.23, 0.13, 0.047, 0.012, '#23271f'); for (const j of range(5)) piece(k, W, 3.27, -0.366 + j * 0.026, 0.21, 0.006, 0.055, 0.008, '#5f6f45')
  // a boxed-in duct under the first floor
  piece(k, W, 7.18, 3.02, 2.42, 0.1, 0.06, 0.12, GREEN); piece(k, W, 5.98, 2.88, 0.3, 0.27, 0.07, 0.14, GREEN)
}

function roof(k) {
  const eave = inset(UP, -0.5), out = inset(UP, -0.6), y = TOP + 0.13, M = [out[0], out[1], out[2], [21.25, 10.65], [-0.6, 10.65]]
  level(k.to, eave, [UP], TOP, '#4b5640', true); level(k.to, out, [], y - 0.03, '#3a2a22', true)
  eave.forEach((p, i) => { const W = run(p, eave[(i + 1) % eave.length]); piece(k, W, W.L / 2, TOP - 0.03, W.L + 0.02, 0.15, -0.015, 0.03, '#2a2d2c'); piece(k, W, W.L / 2, TOP + 0.02, W.L + 0.24, 0.125, 0.06, 0.13, IRON); piece(k, W, W.L / 2, TOP + 0.135, W.L + 0.26, 0.02, 0.125, 0.02, '#2b2e30|steel') })
  tiled(k, hips([M, [[12.2, -0.6], out[1], out[2], [21.25, 12.62], [12.2, 12.62]], [[-3.95, 0.33], [3.3, 0.33], [3.3, 7.03], [-3.95, 7.03]]], 0.523, y), TERRA, '#a85a3d|concrete')
  chimney(k, 18.86, 9.71, 0.78, 1.2, 11); chimney(k, 7.16, 7.39, 0.78, 1.75, 11.05); chimney(k, -1.3, 5.9, 0.78, 1.15, 10)
  k.cyl(5.9, 3.1, 8.9, 0.14, 0.42, '#aeb3b2|steel'); k.cyl(5.9, 3.1, 9.3, 0.24, 0.05, '#9da2a1|steel'); k.cyl(5.9, 3.1, 9.36, 0.2, 0.14, '#aeb3b2|steel', { r2: 0.06 })
  k.pole(18.86, 9.71, 11, 18.86, 9.71, 12.6, 0.016, '#9aa0a0|steel'); for (const i of range(6)) k.pole(18.4, 9.35 + i * 0.16, 12.5, 19.3, 9.35 + i * 0.16, 12.5, 0.006, '#9aa0a0|steel'); k.pole(18.86, 9.3, 12.5, 18.86, 10.25, 12.5, 0.01, '#9aa0a0|steel')
  // the party wall that stands up between the tiles and the lounge's flat roof
  k.box(16.7, 12.78, 3, 8.6, 0.4, 4.55, '#8a9d5c'); k.box(16.7, 12.78, 7.55, 8.7, 0.5, 0.07, '#9aa77a|concrete')
}
// a rendered stack with moulded courses and a rounded hood, open at its ends
function chimney(k, s, q, w, d, top) {
  const G = '#8a9c5e'; k.box(s, q, 7.04, w, d, top - 7.99, G); for (const [y, o, t] of [[top - 1.42, 0.1, 0.09], [top - 1.33, 0.18, 0.12], [top - 0.95, 0.08, 0.08]]) k.box(s, q, y, w + o, d + o, t, G)
  const b = d * 0.86, r = b / 2, W = run([s - w / 2 + 0.04, q + r], [s - w / 2 + 0.04, q - r]), F = run([s + w / 2 - 0.04, q - r], [s + w / 2 - 0.04, q + r]), o = { a: 0, b, sill: top - 0.88, head: top, spring: top - 0.5 }, hole = { a: b * 0.24, b: b * 0.76, sill: top - 0.72, head: top - 0.2, spring: top - 0.46 }
  for (const R of [W, F]) sheet(k.to, R, outline(o), [outline(hole)], 0, G)
  reveal(k.to, F, [...outline(o)].reverse(), 0, -(w - 0.08), G); reveal(k.to, F, outline(hole), 0, -(w - 0.08), '#23251d')
}

function pipes(k) {
  const P = (s, q, y0, y1, c = '#75903f', R = 0.045) => { k.pole(s, q, y0, s, q, y1, R, c); for (let y = Math.max(y0, -1) + 0.6; y < y1; y += 1.8) k.box(s, q + 0.03, y, 0.14, 0.07, 0.03, c) }
  P(6.47, -0.07, street(6.4), TOP); P(-0.12, 0.84, -1, TOP - 0.1); P(-3.2, 0.84, -1.2, TOP - 0.05); k.pole(-0.12, 0.84, TOP - 0.1, -0.12, 0.45, TOP + 0.05, 0.045, '#75903f'); k.pole(-3.2, 0.84, TOP - 0.1, -3.2, 0.42, TOP + 0.05, 0.05, '#75903f'); for (const i of range(3)) P(-2.7 + i * 0.13, 0.86, -1.2, 3.1, '#7f9a49', 0.022)
  P(20.72, 12.2, 0, TOP, '#7d964c')
  // two old vent pipes that step out round the gutter and stand up past it, painted with the wall
  for (const [s, R] of [[-0.34, 0.05], [-3, 0.055]]) { const q = 0.28; P(s, 0.83, 3.4, TOP - 0.42, '#75903f', R); k.pole(s, 0.83, TOP - 0.42, s, q, TOP - 0.12, R, '#75903f'); k.pole(s, q, TOP - 0.12, s, q, TOP + 0.86, R, '#75903f'); k.pole(s, q, TOP + 0.86, s, q, TOP + 0.93, R + 0.025, '#6a8339') }
  // two air-conditioning units in the notch, on brackets
  const cab = (s, y, w, h, col) => { k.box(s, 0.62, y, w, 0.34, h, col); k.box(s, 0.62, y + h, w + 0.03, 0.37, 0.025, '#8b9290|steel'); for (const e of [-1, 1]) k.box(s + e * w * 0.36, 0.66, y - 0.05, 0.04, 0.5, 0.05, IRON) }
  cab(-0.72, 2.32, 0.95, 0.38, '#8d9791|steel'); for (const i of range(7)) k.box(-0.72, 0.445, 2.36 + i * 0.045, 0.86, 0.012, 0.018, '#5f6866|steel')
  cab(-0.62, 1.32, 0.8, 0.56, '#d9d8d0'); for (const i of range(6)) { const a = (i * PI) / 6; k.box(-0.74, 0.44, 1.6 - 0.006, 0.44, 0.01, 0.012, '#3c4042|steel', { r: 0 }); k.pole(-0.74 - Math.cos(a) * 0.21, 0.438, 1.6 - Math.sin(a) * 0.21, -0.74 + Math.cos(a) * 0.21, 0.438, 1.6 + Math.sin(a) * 0.21, 0.004, '#3c4042|steel') }
  // coach lamps between the doors
  for (const [i, x, y] of [[0, 8.5, 2.05], [0, 10.35, 2.05], [2, 2.6, 2.05], [2, 7.45, 2.05]]) { const W = WALLS[i]; piece(k, W, x, y, 0.11, 0.24, 0.14, 0.11, '#ffe6bf', { bag: k.glow }); for (const [h, w] of [[0.24, 0.17], [-0.03, 0.15]]) piece(k, W, x, y + h, w, 0.03, 0.14, w, IRON); piece(k, W, x, y + 0.1, 0.03, 0.04, 0.04, 0.09, IRON) }
  // a dish by the corner
  { const W = WALLS[2], p = W.at(0.35, 0.42), q = W.at(0.37, 0.445); k.pole(...p, 5.02, ...q, 5.045, 0.34, '#c9cac5|steel'); k.pole(...W.at(0.35, 0), 4.85, ...p, 5, 0.02, '#a4a8a6|steel'); k.pole(...p, 4.8, ...W.at(0.39, 0.74), 5.2, 0.008, '#a4a8a6|steel'); k.box(...W.at(0.39, 0.74), 5.17, 0.06, 0.1, 0.07, '#d8d9d4') }
}

// The awning runs from the arched window, round the corner and past the end of the building on Stanmore Road, hung on rods from the wall above.
const LIP = [[8.4, -2.3], [20.27, -2.3], [23.45, 0.74], [23.45, 13.9]], WALL = [[8.4, 0], [19.06, 0], [20.65, 1.52], [20.65, 13.9]]
export const awningEdge = LIP
function awning(k) {
  const lo = 3.53, hi = 4.29; level(k.to, [...LIP, ...[...WALL].reverse()], [], lo + 0.1, '#3a3e3f', true); level(k.to, [...LIP, ...[...WALL].reverse()], [], hi - 0.14, '#6f7473|concrete')
  for (let i = 0; i < 3; i++) {
    const W = run(LIP[i], LIP[i + 1]); piece(k, W, W.L / 2, lo, W.L + 0.06, hi - lo, -0.03, 0.06, '#15181a|steel'); piece(k, W, W.L / 2, hi, W.L + 0.12, 0.04, -0.02, 0.12, '#a9aeac|steel'); piece(k, W, W.L / 2, lo - 0.03, W.L + 0.08, 0.04, -0.03, 0.1, '#0f1112|steel')
    const D = i === 1 ? 2.5 : i ? 2.8 : 2.3, n = Math.round(W.L / 1.15); for (const j of range(n + 1)) { const x = (W.L * j) / n; if (i !== 1) piece(k, W, x, lo + 0.02, 0.05, 0.09, -D / 2, D - 0.1, '#2c3031|steel') } for (const j of range(Math.floor(W.L / 2.6))) k.prop('spot', ...W.at(1.3 + j * 2.6, -0.7), lo + 0.06, W.r + (j % 2 ? 0.5 : -0.4), { solid: false })
  }
  for (const [p, q] of [[LIP[0], WALL[0]], [LIP[3], WALL[3]]]) { const W = run(p, q); piece(k, W, W.L / 2, lo, W.L, hi - lo, 0, 0.06, '#15181a|steel') }
  // a curved iron bracket under the south end, against the wall
  { let p = null; for (const i of range(11)) { const a = (i / 10) * (PI / 2), q = [8.45, -0.08 - (1 - Math.cos(a)) * 1.1, lo - 1.05 + Math.sin(a) * 1.05]; if (p) k.pole(...p, ...q, 0.022, IRON); p = q } k.pole(8.45, -0.06, lo - 1.1, 8.45, -0.06, lo, 0.025, IRON) }
  // rods
  const rods = [[0, 8.6], [0, 11.24], [0, 14.52], [0, 16.7], [0, 18.95], [1, 0.4], [1, 1.8], [2, 0.3], [2, 2.7], [2, 5], [2, 7.8], [2, 10.7]]
  for (const [i, x] of rods) { const W = WALLS[i], d = i === 1 ? 2.45 : i ? 2.72 : 2.22, y = i ? 6.35 : 6.3; k.pole(...W.at(x, 0.02), y, ...W.at(x + (i ? 0.25 : 0.1), d), hi + 0.02, 0.013, '#b9bdb4|steel'); piece(k, W, x, y - 0.06, 0.13, 0.13, 0.02, 0.04, '#8f9a78|steel') }
  const name = (W, x, w) => k.sign('WARREN VIEW HOTEL', ...W.at(x, 0.02), lo + 0.2, w, 0.36, 0, { ink: '#f4f3ee', font: '700 90px Avenir Next, Arial, sans-serif', rot: W.r })
  name(run(LIP[0], LIP[1]), 9.4, 4.5); name(run(LIP[2], LIP[3]), 8.2, 4.5); k.sign('THE WAZZA', ...run(LIP[1], LIP[2]).at(2.2, 0.02), lo + 0.17, 2.6, 0.42, 0, { ink: '#f4f3ee', font: '900 90px Avenir Next, Arial, sans-serif', rot: run(LIP[1], LIP[2]).r })
  // a light box for the bottle shop, hung under the front edge
  { const W = run([12.1, -2.05], [15.5, -2.05]); piece(k, W, 1.7, 3.05, 3.4, 0.36, 0, 0.14, '#e9ebe8'); for (const x of [0.5, 2.9]) { piece(k, W, x, 3.055, 0.98, 0.35, 0, 0.15, '#27477c'); k.pole(...W.at(x, 0), 3.4, ...W.at(x, 0), lo + 0.1, 0.01, IRON) } for (const f of [1, -1]) { k.sign('BOTTLESHOP', ...W.at(1.7, f * 0.08), 3.1, 1.36, 0.25, 0, { ink: '#1d2a44', back: '#eef0ec', font: '600 80px Georgia, serif', rot: f > 0 ? 0 : PI }); k.signs.at(-1).bright = 0.35 } }
  // the oval sign on a bracket over the corner
  { const W = run([19.6, -1.9], [21.2, -0.4]); k.pole(...W.at(1.1, 0), hi, ...W.at(1.1, 0), hi + 0.95, 0.02, IRON); const p = W.at(1.1, 0); for (const f of [0, PI]) k.sign('', p[0] + Math.sin(W.r + f) * 0.03, p[1] - Math.cos(W.r + f) * 0.03, hi + 0.35, 0.95, 0.6, 0, { rot: W.r + f, draw: badge }) }
}

// the single-storey lounge along Stanmore Road, and the flat roofs behind
function lounge(k) {
  const F = run(REAR[0], REAR[1]), h = 3.55, holes = [win(0.5, 2.35, 0.95, 2.45), win(2.6, 3.65, -0.02, 2.45), win(4.4, 5.35, -0.02, 2.45), win(5.6, 8.55, 0.95, 2.45)]
  wall(k, F, { y0: -1.6, y1: h, col: '#1d2022|brick', inner: '#c9c6bc', holes, t: 0.18 }); fixed(k, F, holes[0], { cols: 2, frame: DARK }); fixed(k, F, holes[3], { cols: 3, frame: DARK }); doors(k, F, holes[1], { leaves: 1, col: '#8a4a22|wood', head: 2.2 })
  behind(k, h - 0.2)
  piece(k, F, 9.1, -1.6, 0.8, h + 1.7, 0.1, 0.3, GREEN); piece(k, F, 9.1, h + 0.1, 0.9, 0.08, 0.1, 0.4, '#8ea35c|concrete')
  piece(k, F, 4.3, 2.92, 8.8, 0.66, 0.95, 1.9, '#191c1e|steel'); piece(k, F, 4.3, 3.58, 8.9, 0.05, 0.95, 2, '#8d4a3b'); k.sign('VIP LOUNGE', ...F.at(3.2, 0.03), 2.5, 1.5, 0.32, 0, { ink: '#ffb199', back: '#6d1712', font: '800 80px Avenir Next, Arial, sans-serif', rot: F.r }); k.signs.at(-1).bright = 0.5
  for (let i = 1; i < 6; i++) { const W = run(REAR[i], REAR[(i + 1) % REAR.length]); if (i < 5) wall(k, W, { y0: -2.6, y1: h, col: i < 3 ? '#77894f' : '#8c9468', inner: '#c9c6bc', t: 0.18, holes: i === 4 ? [win(2.3, 3.3, -0.2, 2.1)] : [] }); if (i === 4) doors(k, W, win(2.3, 3.3, -0.2, 2.1), { leaves: 1, col: '#33383a', blind: '#4a5052' }) }
  const red = '#a4604f'
  level(k.to, [[20.45, 12.98], [20.3, 21.95], [8.25, 20.68], [8.15, 13]], [], h - 0.14, red); level(k.to, [[8.15, 10.2], [8.15, 15], [1.95, 15.15], [1.85, 10.2]], [], h - 0.14, red); level(k.to, [[12.7, 10.2], [12.7, 13], [8.1, 13], [8.1, 10.2]], [], h - 0.42, '#6b3129')
  k.box(10.4, 13.05, h - 0.2, 4.6, 0.14, 0.45, WHITE); for (const s of [2.4, 4, 5.6, 7.2]) k.box(s, 12.6, h - 0.16, 0.12, 4.8, 0.05, '#8f5143')
  const unit = (s, q, r = 0) => { k.box(s, q, h - 0.13, 0.95, 0.42, 0.72, '#dcdcd5', { r }); k.box(s, q, h + 0.59, 1, 0.46, 0.03, '#a9adab|steel', { r }) }; unit(16.8, 18.6, 0.05); unit(15.8, 19.4, 0.05); unit(17.4, 13.8); unit(14.3, 13.8)
  k.box(10.5, 11.5, h - 0.42, 1.6, 0.9, 0.95, '#7a3a30'); k.box(8.9, 11.2, h - 0.42, 0.8, 0.8, 1.25, '#9aa09d|steel'); k.cyl(8.9, 11.2, h + 0.83, 0.3, 0.12, '#6f7674|steel'); k.box(6.2, 11.3, h - 0.14, 1.9, 0.6, 0.5, '#8b918e|steel'); k.pole(6.2, 11.3, h + 0.3, 6.2, 10.2, 7.4, 0.17, '#a2a8a5|steel')
}

// The rooms behind the public bar, seen when it's open: the lounge its sign promises, a kitchen, a cellar. What's in them is a guess.
function behind(k, H) {
  const part = (a, b, holes = []) => wall(k, run(a, b), { y0: 0, y1: H, t: 0.12, col: '#c9c6bc', inner: '#c9c6bc', holes, ends: false }), way = (a) => win(a, a + 0.95, -0.1, 2.1), box = (s0, q0, s1, q1) => [[s0, q0], [s1, q0], [s1, q1], [s0, q1]]
  part([12.86, 12.6], [12.86, 21.2], [way(6.6)]); part([8.12, 13.3], [12.8, 13.3], [way(3.2)]); part([8.16, 10.1], [8.16, 15], [way(3.4)])
  level(k.to, [[12.92, 12.6], [20.3, 12.6], [20.25, 21.9], [12.92, 21.15]], [], 0.03, '#54283a|carpet'); level(k.to, [[8.2, 13.36], [12.8, 13.36], [12.8, 21.1], [8.2, 20.65]], [], 0.03, '#8f9290|tile'); level(k.to, box(8.2, 10.1, 12.8, 13.24), [], 0.03, '#77787a|concrete'); level(k.to, [[1.85, 10.1], [8.1, 10.1], [8.1, 14.95], [1.95, 15.1]], [], 0.03, '#77787a|concrete')
  // the lounge: machines back to back down the middle and along one wall, a cashier's counter at the end
  const play = (s, q, r) => { k.prop('machine', s, q, 0.03, r, { a: ['#43235e|glow', '#6a2032|glow', '#1d4766|glow'][Math.round(q * 3) % 3], b: ['#7c5a1c|glow', '#276a50|glow'][Math.round(q * 2) % 2] }); k.prop('stool_back', s + Math.sin(r) * 0.78, q - Math.cos(r) * 0.78, 0.03, r + PI, { a: '#2b2024|leather' }) }
  for (const i of range(6)) { play(16.95, 14.6 + i * 0.86, PI / 2); play(16.25, 14.6 + i * 0.86, -PI / 2); play(13.35, 14 + i * 0.86, PI / 2) }
  k.box(16.6, 16.75, 0, 0.1, 5.3, 1.3, '#201b1e|wood'); k.rect(17.6, 20.1, 20, 20.65, 0, 1.05, '#3a2620|wood', { top: '#2a2225|marble' }); k.rect(17.5, 20, 20.1, 20.75, 1.05, 0.04, '#2a2225|marble'); for (const q of [14.5, 16.6, 18.7]) k.box(19.3, q, 2.2, 0.05, 1.1, 0.04, '#ffc98a', { bag: k.glow })
  // the kitchen
  stoves(k, 8.5, 12.5, 20.5); for (const q of [15.2, 17.3]) { k.box(10.5, q, 0.86, 3, 0.75, 0.04, '#b9bcbd|steel'); k.box(10.5, q, 0.2, 2.9, 0.65, 0.03, '#a9acad|steel'); for (const e of [-1.4, 1.4]) for (const f of [-0.3, 0.3]) k.box(10.5 + e, q + f, 0.03, 0.04, 0.04, 0.84, '#a9acad|steel') } for (const [m, s, q] of [['plates', 9.4, 15.2], ['pot', 10.2, 15.2], ['bowl', 11, 15.1], ['plates', 11.5, 17.3], ['pan', 9.8, 17.3], ['bowl', 10.6, 17.35]]) k.prop(m, s, q, 0.9, s)
  // the cellar: kegs, crates and shelves of wine
  for (const i of range(9)) k.prop('keg', 2.4 + (i % 5) * 0.5, 13.9 + ((i / 5) | 0) * 0.52, 0.03, i); for (const i of range(6)) k.prop('keg', 6.2 + (i % 3) * 0.52, 13.9 + ((i / 3) | 0) * 0.52, 0.03, i); k.rect(4.8, 10.3, 7.9, 10.7, 0, 0.05, '#8b8f90|steel'); for (const e of [4.82, 6.35, 7.88]) k.box(e, 10.5, 0, 0.03, 0.41, 1.32, '#7d8182|steel'); for (const y of [0.4, 0.85, 1.3]) { k.rect(4.8, 10.3, 7.9, 10.7, y, 0.03, '#8b8f90|steel'); for (const i of range(15)) k.prop('wine_bottle', 4.95 + i * 0.2, 10.5, y + 0.03, i, { solid: false }) } for (const [s, q, y] of [[8.9, 10.7, 0.03], [9.5, 10.7, 0.03], [9.2, 10.7, 0.38], [12.2, 10.9, 0.03], [12.2, 11.5, 0.03]]) k.prop('carton', s, q, y, 0, { a: '#b08a5c' })
}

// ---- the garden and the street wall
export const POLE = [3.326, -2.428], FAR = [16, -17.1]  // the pole outside the old doorway, and one of the line across the road
export const GROUNDS = [[-15.8, 0], [0, 0], [0, 10], [2, 15.3], [8, 15], [8, 24.6], [-12.6, 24.6], [-13.4, 12.8], [-15.8, 6.9]].map(place)  // the hotel's own yard, which nothing else is to be put in
const YARD = -1.42, DECK = -0.12, LAWN = -0.62
export function yard(k) {
  // bark chips in the beds at the kerb
  for (const b of KERBED) { const a = b[0][0] - 0.75, c = b.at(-1)[0] + 0.75, at = (s, q) => [s, q, street(s) + q * 0.045 + 0.035]; for (const i of range(4)) { const u = a + ((c - a) * i) / 4, w = a + ((c - a) * (i + 1)) / 4; k.to.quad(at(u, -3.42), at(w, -3.42), at(w, -2.42), at(u, -2.42), '#3b2b20|concrete') } }
  k.lay = 'pub'; k.chairs = 'chair_bent'; k.seatCol = '#1c1d1f'; k.legs = '#1c1d1f'
  const BRICK = '#8f5a43|herring', OLD = '#474d50|wood', wallTop = (s) => (s < -11.95 ? 0.45 : s < -2.73 ? 0.95 : 1.25), W = run([-15.8, 0], [0, 0]), x = (s) => s + 15.8
  k.outside(() => {
    // paving at three levels
    k.slab([[-15.7, 0.15], [-8.45, 0.15], [-8.45, 6.9], [-15.7, 6.9]], YARD - 1.2, YARD, '#6f6a62|concrete'); k.slab([[-8.45, 0.15], [-6.04, 0.15], [-6.04, 1.35], [-4.86, 1.35], [-4.86, 0.15], [-0.03, 0.15], [-0.03, 0.905], [-3.37, 0.905], [-3.37, 6.4], [-0.53, 6.4], [-0.53, 10.9], [-8.45, 10.9]], -2.4, DECK, '#6d655b|wood'); k.slab([[-13.2, 12.8], [-7.95, 12.8], [-7.95, 10.9], [1.75, 10.9], [1.75, 15.35], [7.95, 15.05], [7.95, 24.4], [-12.4, 24.4]], -3.4, LAWN, BRICK)
    k.box(-3.2, 11.065, LAWN - 0.3, 5, 0.3, 0.55, '#5c5a54|concrete')
    // Enmore Road wall: three painted lengths, a pair of timber gates and an opening with steps
    const seg = (a, b, y1) => { const L = b - a, y0 = street(a) - 0.4; piece(k, W, x((a + b) / 2), y0, L, y1 - y0, -0.1, 0.2, '#15171a'); piece(k, W, x((a + b) / 2), y1, L + 0.04, 0.06, -0.1, 0.26, '#0f1113') }
    seg(-15.8, -11.95, 0.45); seg(-8.7, -6.05, 0.95); seg(-4.85, -2.73, 0.95); seg(-2.73, -0.05, 1.25)
    for (const [a, b, y1] of [[-11.93, -10.45, 0.2], [-10.41, -8.72, 0.12]]) { const g = Math.min(street(a), street(b)) - 0.02; for (const i of range(9)) { const w = (b - a) / 9; piece(k, W, x(a + (i + 0.5) * w), g + 0.05, w - 0.008, y1 - g - 0.05, -0.14, 0.03, '#16191c|wood') } for (const y of [g + 0.35, y1 - 0.3]) piece(k, W, x((a + b) / 2), y, b - a, 0.09, -0.175, 0.04, '#121416|wood') } for (const s of [-11.94, -8.71]) piece(k, W, x(s), street(s) - 0.3, 0.1, 2.05, -0.14, 0.12, '#101214|wood')
    { const g = street(-5.45) - 0.05, n = 6; for (const i of range(n - 1)) piece(k, W, x(-5.45), g - 0.4, 1.2, 0.4 + ((DECK - g) * (i + 1)) / n, 0.02 - 0.27 * i - (1.38 - 0.27 * i) / 2, 1.38 - 0.27 * i, '#5d554b|concrete') }
    for (const [i, a, b, y1] of [[0, -15.76, -11.99, 0.45], [1, -8.66, -6.09, 0.95], [2, -4.81, -0.06, 1.25]]) { const y0 = street(a) - 0.12; k.sign('', ...W.at(x((a + b) / 2), 0.012), y0, b - a, y1 - y0 + 0.02, 0, { rot: 0, draw: MURAL[i], px: 2048 }) }
    slatbox(k, OLD); shed(k)
    for (const [s, y, r] of [[-15.6, -0.35, 0.62], [-15.5, 0.25, 0.55], [-14.9, 0.38, 0.42], [-14.3, 0.46, 0.3], [-15.2, -0.05, 0.4]]) k.plant('ivy', s, -0.02, y, r, { rot: 0 })
    // clear-roofed pergolas either side of the tree
    const pergola = (a, b, c, d, y, n) => { for (const s of [a, b]) for (const i of range(n)) k.box(s, c + 0.15 + (i * (d - c - 0.3)) / (n - 1), LAWN, 0.11, 0.11, y - LAWN, '#5c3324|wood'); for (const s of [a, b]) k.rect(s - 0.04, c, s + 0.04, d, y, 0.18, '#5c3324|wood'); for (const i of range(Math.round((d - c) / 0.9) + 1)) k.rect(a - 0.25, c + (i * (d - c)) / Math.round((d - c) / 0.9) - 0.025, b + 0.25, c + (i * (d - c)) / Math.round((d - c) / 0.9) + 0.025, y + 0.18, 0.11, '#6b3f2a|wood'); k.prop('sheet_clear', (a + b) / 2, (c + d) / 2, y + 0.31, 0, { s: [b - a + 0.6, 1, d - c + 0.2], solid: false }); for (const i of range(Math.round((b - a) / 0.76))) k.box(a + 0.38 + i * 0.76, (c + d) / 2, y + 0.31, 0.025, d - c + 0.2, 0.02, '#b9c0bd|steel') }
    pergola(-1.3, 7.6, 16.4, 23.6, 2.15, 4); pergola(-7.2, 1.2, 11.3, 14.6, 2.25, 3)
    // boundary walls and fences
    for (const [a, b, y1, c] of [[[7.95, 24.6], [-12.5, 24.6], 1.9, '#a2b1ae'], [[-12.6, 24.6], [-13.4, 12.8], 1.7, '#a2b1ae'], [[-13.4, 12.8], [-15.8, 6.9], 0.9, '#6a5f54'], [[-15.8, 6.9], [-15.9, 0], 0.5, '#1b1e20']]) { const R = run(a, b); piece(k, R, R.L / 2, -3.6, R.L, y1 + 3.6, 0, 0.18, c); piece(k, R, R.L / 2, y1, R.L, 0.05, 0, 0.26, '#a39f93|concrete') }
    furnish(k)
  })
}

function slatbox(k, OLD) {
  const F = run([-8.43, 2.3], [-3.36, 2.3]), door = [2.5, 3.64], y0 = DECK - 0.35, n = 19, top = 2.48
  for (const i of range(n)) { const y = y0 + (i * (top - y0)) / n, h = (top - y0) / n - 0.022, c = ['#474d50|wood', '#50565a|wood', '#3f4548|wood'][(i * 5) % 3]; if (y < 1.85) { piece(k, F, door[0] / 2, y, door[0], h, 0, 0.03, c); piece(k, F, (door[1] + F.L) / 2, y, F.L - door[1], h, 0, 0.03, c) } else piece(k, F, F.L / 2, y, F.L, h, 0, 0.03, c); k.box(-8.43, 4.4, y, 0.03, 4.2, h, c) }
  for (const x of [0.05, 1.3, door[0] - 0.05, door[1] + 0.05, F.L - 0.05]) piece(k, F, x, y0, 0.09, top - y0, -0.06, 0.09, OLD); piece(k, F, (door[0] + door[1]) / 2, 1.85, 1.3, 0.09, 0.01, 0.1, '#2c3032|wood')
  // its wire gate, standing open, and the bulkhead light
  { const L = run(F.at(door[1], 0.04), F.at(door[1] + 0.35, 1.1)); surround(k.to, L, { a: 0, b: L.L, sill: DECK + 0.02, head: 1.82 }, 0.045, 0.02, -0.02, '#7c8583|steel'); for (const i of range(9)) k.pole(...L.at(0.1 + i * 0.12), DECK + 0.05, ...L.at(0.1 + i * 0.12), 1.8, 0.004, '#8d9593|steel'); for (const i of range(14)) k.pole(...L.at(0.04), DECK + 0.1 + i * 0.13, ...L.at(L.L - 0.04), DECK + 0.1 + i * 0.13, 0.004, '#8d9593|steel') }
  k.box(-5.36, 2.2, 2.02, 0.13, 0.1, 0.22, '#ffd68c', { bag: k.glow }); k.box(-5.36, 2.19, 2.24, 0.16, 0.12, 0.03, IRON); k.box(-5.36, 2.19, 1.99, 0.16, 0.12, 0.03, IRON)
  // corrugated wall and the lean-to roof over the bistro, part iron and part clear
  k.box(-5.9, 4.9, 1.7, 5.1, 0.05, 1.3, '#a3a9a6|steel', { rib: 0.076 }); const a = [-8.7, 3.9, 3.02], b = [-0.75, 3.9, 3.02], c = [-0.75, 10.95, 3.72], d = [-8.7, 10.95, 3.72], at = (u, v) => [0, 1, 2].map((i) => (a[i] * (1 - u) + b[i] * u) * (1 - v) + (d[i] * (1 - u) + c[i] * u) * v)
  for (const i of range(8)) { const u0 = i / 8, u1 = (i + 1) / 8, clear = i > 2 && i % 2, st = (u) => [(u * 7.95) / 0.076, 0.5], Q = [at(u0, 0), at(u1, 0), at(u1, 1), at(u0, 1)], q = Q.map(([s, t, y]) => [s, t, y - 0.012]); if (clear) k.prop('sheet_clear', (Q[0][0] + Q[1][0]) / 2, (Q[0][1] + Q[2][1]) / 2, (Q[0][2] + Q[2][2]) / 2, 0, { s: [7.95 / 8, 1, 7.09], tilt: Math.atan2(0.7, 7.05), solid: false }); else { k.to.quad(...Q, '#565d60|steel', [st(u0), st(u1), st(u1), st(u0)]); k.to.quad(q[3], q[2], q[1], q[0], '#4a5053|steel') } }
  for (const i of range(6)) { const p = at(0, i / 5), q = at(1, i / 5); k.pole(p[0], p[1], p[2] - 0.07, q[0], q[1], q[2] - 0.07, 0.04, '#3f3128|wood') } for (const s of [-8.4, -5.9, -3.45]) k.box(s, 4.05, DECK, 0.1, 0.1, 3.02 - DECK, '#3f3128|wood')
  lights(k, [[-8.6, 3.85, 2.98], [-6.6, 3.8, 2.72], [-4.6, 3.8, 2.75], [-3.3, 1.3, 2.9]]); lights(k, [[-8.4, 4.2, 2.8], [-4.6, 7.4, 2.5], [-0.9, 10.6, 3.1]])
}
// bulbs on a drooping wire
export function lights(k, P, step = 0.42, R = 0.035) { for (let i = 1; i < P.length; i++) { const [a, b] = [P[i - 1], P[i]], L = Math.hypot(...a.map((v, j) => v - b[j])), n = Math.max(2, Math.round(L / step)), sag = 0.028 * L; let was = a; for (let j = 1; j <= n; j++) { const t = j / n, p = [0, 1, 2].map((e) => a[e] + (b[e] - a[e]) * t - (e === 2 ? sag * 4 * t * (1 - t) : 0)); k.pole(...was, ...p, 0.004, '#1b1c1d'); if (j < n) k.box(p[0], p[1], p[2] - R * 2, R, R, R * 1.6, '#ffd9a0', { bag: k.glow, bare: true }); was = p } } }

// the shed whose gable faces the street over the front yard, nearly hidden by ivy
function shed(k) {
  const s0 = -12.35, s1 = -8.02, q0 = 6.9, q1 = 12.7, m = (s0 + s1) / 2, eave = 2.95, ridge = 4, over = 0.28, half = (s1 - s0) / 2, low = eave - (over * (ridge - eave)) / half, W = '#667a48', BLACK = '#17191c'
  for (const R of [run([s0, q0], [s1, q0]), run([s1, q1], [s0, q1])]) sheet(k.to, R, [[0, -2.6], [R.L, -2.6], [R.L, eave], [R.L / 2, ridge], [0, eave]], [], 0, W); for (const R of [run([s1, q0], [s1, q1]), run([s0, q1], [s0, q0])]) piece(k, R, R.L / 2, -2.6, R.L, eave + 2.6, -0.05, 0.1, W)
  for (const f of [-1, 1]) {
    const E = m + f * (half + over), a = [E, q0 - over, low + 0.06], b = [E, q1 + over, low + 0.06], c = [m, q1 + over, ridge + 0.06], d = [m, q0 - over, ridge + 0.06], P = f > 0 ? [a, b, c, d] : [b, a, d, c], under = P.map(([u, v, y]) => [u, v, y - 0.1]).reverse()
    k.to.quad(...P, '#6f7577|steel', P.map((p) => [p[1] / 0.2, 0.5])); k.to.quad(...under, '#1d2022')
    for (const q of [q0 - over, q1 + over]) k.pole(E, q, low, m, q, ridge, 0.07, BLACK)
  }
  for (const s of [-11.6, -10.65, -9.7, -8.8]) for (const y of [0.35, 1.25, 2.1, 2.75, 3.25]) if (y + 0.62 < ridge - (Math.abs(s - m) / half) * (ridge - eave) && !(s > -10.3 && y < 1)) k.plant('ivy', s, q0 - 0.03, y, 0.86, { rot: 0 }); for (const [q, y] of [[7.6, 0.6], [7.6, 1.9], [9, 1.3], [9.1, 2.2], [10.4, 2]]) k.plant('ivy', s0 - 0.02, q, y, 0.85, { rot: -PI / 2 })
  // the tall steel mast behind it, stayed by two wires
  const [u, v] = [-11.35, 13.2]; k.pole(u, v, LAWN, u, v, 10.7, 0.088, '#4a5054|steel'); k.pole(u, v, 10.7, u, v, 13.6, 0.062, '#4a5054|steel'); for (const [y, w] of [[10.7, 0.2], [5.05, 0.44]]) k.pole(u - w, v, y, u + w, v, y, 0.028, '#4a5054|steel'); for (const e of [-1, 1]) k.pole(u + e * 0.19, v, 10.7, u + e * 0.42, v, 5.05, 0.006, '#73797b|steel'); k.pole(u, v - 0.03, 13.74, u, v + 0.03, 13.74, 0.14, '#c9ccca|steel')
}

function furnish(k) {
  // the front yard: black umbrellas, tables and plants behind the wall
  for (const [s, q] of [[-13.4, 2.6], [-10.6, 3.4], [-13.2, 5.4]]) { k.umbrella(s, q, YARD, 1.35, '#17191c', '#17191c', '#17191c'); k.table(s, q, YARD, 0.8, 0.8, { side: 1, ends: 1, col: '#4a3a2e', h: 0.74, base: 'pedestal' }) }
  for (const [s, q, r, kind] of [[-15.1, 1.2, 1.1, 'bird'], [-15.2, 3.6, 1.3, 'bird'], [-8.9, 0.9, 0.7, 'fern'], [-7.6, 1.1, 0.75, 'bird'], [-3.9, 1.5, 0.6, 'fern']]) k.plant(kind, s, q, s < -8.4 ? YARD : DECK, r)
  // the bistro under the clear roof
  for (const [s, q] of [[-7.4, 6], [-5.2, 6], [-7.4, 8.4], [-5.2, 8.4], [-3, 8.4]]) k.table(s, q, DECK, 1.2, 0.75, { side: 2, col: '#8a6a4b' })
  // the garden proper: round tables on crossed boards out in the open, slatted red-stained ones under cover
  for (const [i, [s, q]] of [[-6.6, 12.9], [-4, 12.9], [-1.4, 12.9], [0.4, 18], [3.2, 18], [6, 18], [0.4, 21.6], [3.2, 21.6], [6, 21.6]].entries()) k.table(s, q, LAWN, 1.55, 0.78, { side: 2, r: i % 3 === 1 ? PI / 2 : 0, col: '#74301f' })
  for (const [i, [s, q]] of [[-9.9, 14.8], [-11, 17.4], [-9.3, 19.4], [-11.1, 21.2], [-8.6, 22.9], [-5.4, 23], [-2.9, 22.6], [-1.9, 14.9]].entries()) { k.prop('round', s, q, LAWN + 0.71, 0, { s: [0.45, 0.03, 0.45], a: i % 3 ? '#4a3a34|wood' : '#6d5a50|wood' }); for (const r of [0.4, 0.4 + PI / 2]) k.box(s, q, LAWN, 0.5, 0.05, 0.71, '#2a2523|wood', { r: r + i }); k.tops.push({ u: s, v: q, y: LAWN + 0.74, r: 0, w: 0.9, d: 0.9, R: 0.45 }); for (const j of range(3 + (i % 2))) { const a = j * (6.283 / (3 + (i % 2))) + 0.4 + i; k.chair(s + Math.cos(a) * 0.72, q + Math.sin(a) * 0.72, LAWN, a - PI / 2) } }
  tree(k); cover(k); signpost(k, -7.7, 16.6)
  for (const [s, q, r, kind] of [[-12.2, 13.7, 0.8, 'dragon'], [-12.1, 23.6, 0.95, 'bird'], [7.3, 15.7, 0.5, 'agave'], [-8.6, 11.6, 0.45, 'agave'], [1.2, 15.8, 0.5, 'fern'], [7.4, 23.9, 0.8, 'bird'], [-0.6, 23.9, 0.7, 'dragon'], [-7.5, 17.7, 0.7, 'dragon'], [-6.9, 16.9, 0.55, 'bird']]) { k.cyl(s, q, LAWN, 0.24, 0.42, r > 0.65 ? '#9a8f88|concrete' : '#d2cbbf|concrete', { r2: 0.3 }); k.plant(kind, s, q, LAWN + 0.4, r) }
  k.plant('bangalow', -1.55, 15.75, LAWN, 1.9)
  lights(k, [[-7.2, 11.4, 2.2], [-5.4, 17.6, 3.3], [-12.4, 21, 1.8]]); lights(k, [[1.1, 14.6, 2.2], [-3.4, 18.2, 3.2], [-1.2, 23.5, 2.1]]); lights(k, [[-12.8, 15.5, 1.8], [-6.2, 18, 3.3]])
  bunting(k, [-1.3, 16.35, 2.05], [7.6, 16.35, 2.05], 26); bunting(k, [-7.2, 14.65, 2.15], [1.2, 14.65, 2.15], 24)
}
// the big old tree in its raised bed, lights wound round every limb. Its place and size are from the aerial and the photo of the street.
function tree(k) {
  const o = [-5.2, 18.9], z = 1.22, at = ([x, y, w]) => [o[0] + x * z, o[1] - w * z, LAWN + y * z], N = 14, R = (i) => { const a = (i / N) * 2 * PI; return [o[0] + Math.cos(a) * (2.05 + 0.3 * Math.sin(a * 2 + 1)), o[1] + Math.sin(a) * (1.75 + 0.2 * Math.cos(a * 3))] }
  k.prop('old_tree', ...o, LAWN, 0, { s: z, a: '#6b5847|bark', solid: false }); k.body(...o, 0, 1.1, 1.1, LAWN, 3)
  for (const [p, r] of TIPS) k.plant('weep', ...at(p), r * z)
  for (const p of wound(0.15)) { const [u, v, y] = at(p); k.box(u, v, y, 0.032, 0.032, 0.04, '#ffd08a', { bag: k.glow, bare: true }) }
  // the bed: dark painted bricks with a pale brick capping, bark chips inside
  k.flat(range(N).map(R), LAWN + 0.3, '#4e3427|concrete'); for (const i of range(N)) { const W = run(R(i), R(i + 1)); piece(k, W, W.L / 2, LAWN - 0.05, W.L + 0.06, 0.4, 0, 0.23, '#39413f|brick'); piece(k, W, W.L / 2, LAWN + 0.35, W.L + 0.1, 0.075, 0, 0.29, '#8d8375|brick') }
  for (const i of range(9)) { const a = i * 0.7 + 0.2; k.plant(['fern', 'agave', 'bird'][i % 3], o[0] + Math.cos(a) * 1.55, o[1] + Math.sin(a) * 1.3, LAWN + 0.3, 0.36 + (i % 3) * 0.13) }
}
// along the back wall: a lean-to on timber posts, wall lights and heaters under it, slats over old brick in the corner; the name on a dark fence at the side
function cover(k) {
  const POST = '#5c3324|wood', a = -12.2, b = -1.7, y0 = 1.98, y1 = 2.28
  for (const s of [a + 0.1, -8.7, -5.2, b - 0.1]) k.box(s, 22.15, LAWN, 0.14, 0.14, y0 - LAWN, POST); k.rect(a, 22.05, b, 22.25, y0, 0.2, '#8d5c3a|wood'); k.to.quad([a - 0.1, 21.9, y0 + 0.2], [b + 0.1, 21.9, y0 + 0.2], [b + 0.1, 24.6, y1 + 0.2], [a - 0.1, 24.6, y1 + 0.2], '#7d8482|steel', [[0, 0.5], [(b - a) / 0.2, 0.5], [(b - a) / 0.2, 0.5], [0, 0.5]]); k.to.quad([a - 0.1, 24.6, y1 + 0.18], [b + 0.1, 24.6, y1 + 0.18], [b + 0.1, 21.9, y0 + 0.18], [a - 0.1, 21.9, y0 + 0.18], '#7a5a42|wood')
  for (const s of [-7.6, -5.4, -3.2]) k.prop('sconce', s, 24.49, 1.35, 0, { a: '#2a2c2d|steel', solid: false }); for (const s of [-6.5, -4.3]) { k.box(s, 24.4, 1.74, 0.9, 0.12, 0.13, '#23211f|steel'); k.box(s, 24.32, 1.77, 0.78, 0.03, 0.05, '#ff9a55', { bag: k.glow }) }
  k.box(-10.6, 24.47, LAWN, 3.6, 0.06, 1.05, '#8a5b47|oldbrick'); for (const i of range(9)) k.box(-10.6, 24.44, 0.46 + i * 0.165, 3.6, 0.03, 0.135, i % 3 ? '#8f5f3d|wood' : '#7c5135|wood')
  const W = run([-13.4, 12.8], [-12.6, 24.6]); for (const i of range(28)) piece(k, W, 1.4 + i * 0.25, LAWN, 0.238, 1.95 + (i % 2) * 0.004, 0.11, 0.024, i % 4 ? '#25292b|wood' : '#2d3133|wood'); k.sign('', ...W.at(4.9, 0.128), LAWN + 0.55, 2.7, 1.2, 0, { rot: W.r, draw: arch, px: 900 })
}
const board = (words) => (x, w, h) => { const n = h * 0.5; x.fillStyle = '#463c33'; x.beginPath(); x.moveTo(n, 0); x.lineTo(w, 0); x.lineTo(w, h); x.lineTo(n, h); x.lineTo(0, h / 2); x.fill(); x.fillStyle = '#e4ded0'; x.font = `600 ${Math.round(h * 0.6)}px Chalkboard SE, Comic Sans MS, sans-serif`; x.textAlign = 'center'; x.textBaseline = 'middle'; x.fillText(words, w * 0.54, h * 0.55, w * 0.84) }
// boards pointing every which way
function signpost(k, s, q) { k.box(s, q, LAWN, 0.13, 0.13, 2.25, '#4d3b2e|wood'); for (const [i, w] of ['EAT HERE', 'DOGS', 'KIDS', 'GROWN-UPS', 'THE BAR'].entries()) { const r = [-0.35, 0.5, -0.1, 0.3, -0.55][i], y = LAWN + 1.98 - i * 0.24, L = 0.72 + (i % 2) * 0.22; for (const [f, e] of [[r, 1], [r + PI, -1]]) k.sign('', s + Math.sin(f) * 0.082, q - Math.cos(f) * 0.082, y - 0.1, L, 0.19, 0, { rot: f, draw: board(w), px: 512 }) } }
function bunting(k, a, b, n) { const p = (t, d = 0) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t - 0.9 * t * (1 - t) * 0.5 - d]; for (const i of range(n)) { const e = [...p((i + 0.5) / n, 0.2)]; k.to.quad(p((i + 0.12) / n), p((i + 0.88) / n), e, e, ['#9c2f26', '#e8e2d2', '#2c3f57'][i % 3]); k.pole(...p(i / n), ...p((i + 1) / n), 0.004, '#d8d2c4') } }
function arch(x, w, h) { x.fillStyle = x.strokeStyle = '#e9e7de'; x.lineWidth = h * 0.02; x.textAlign = 'center'; x.textBaseline = 'middle'; for (const r of [0.44, 0.4]) { x.beginPath(); x.arc(w / 2, h * 0.52, w * r * 0.9, PI * 1.12, PI * 1.88); x.stroke() } x.font = `700 ${Math.round(h * 0.15)}px Georgia, serif`; x.fillText('THE', w / 2, h * 0.36); x.font = `700 ${Math.round(h * 0.25)}px Georgia, serif`; x.fillText('WARREN VIEW', w / 2, h * 0.58, w * 0.92); x.font = `600 ${Math.round(h * 0.11)}px Georgia, serif`; x.fillText('ENMORE', w / 2, h * 0.79) }
// the footpath in front, from the photo: two beds of big-leaved shrubs at the kerb, a drive down to the black gates, a stretch patched with asphalt, and pale concrete along the edge of the road
const KERBED = [[[-4.42, 0.8], [-3.5, 0.74], [-2.3, 0.72], [-1.35, 0.76]], [[4.05, 0.7], [4.95, 0.76]]]
export const KERBSIDE = { drops: [[...place([-10.2, -3.55]), 1.9]], apron: { at: AT, turn: TURN * RAD, from: -26, to: -3.5, end: 2.6, w: 2.55 }, tarred: [-8.2, -4.9], inlet: [-6.95, -5.87], beds: KERBED.flat().map(([s]) => [...place([s, -2.93]), 0.72]) }
export const NEXT = [[-26, -0.4], [-16, -0.4], [-16.5, 5.2], [-26, 5]].map(place)  // next door's front garden, planted from the photo
// what grows in the ground around it: [kind, x, y, r, how much taller than usual]. Placed from the photo of the street: tall strelitzias at the left, a wide old tree over the back fence
export const PLANTS = [['nicolai', -16.3, 2.9, 1.75], ['nicolai', -14.7, 6.4, 2], ['nicolai', -14.4, 10.2, 1.9], ['bird', -14.9, 4.4, 1.5], ['bird', -13.5, 8.2, 1.7], ['shrub', -17.6, 1.6, 1.2], ['shrub', -20.4, 2.2, 1], ['fig', -18, 30, 6.3, 1.45], ['gum', -11.4, 28.4, 3.6, 1.3], ['broad', -5.5, 31, 3.3, 1.45], ['fig', -30, 33, 5, 1.4], ['gum', 3.2, 26.8, 2.4],
  ...KERBED.flat().map(([s, r]) => ['philo', s, -2.93, r])].map(([kind, s, q, r, h = 1]) => [kind, ...place([s, q]), r, h, true])
// after dark: soft light under both runs of awning, and a lamp each in the garden and the bistro
export const EVENING = { panels: [{ at: place([13.9, -1.15]), h: 3.5, w: 10.4, d: 1.5, turn: TURN, power: 2.6 }, { at: place([22.05, 7.4]), h: 3.5, w: 11.6, d: 1.9, turn: TURN + 90, power: 2.1 }], bulbs: [{ at: place([-6.8, 17.2]), h: 2.6, power: 38, reach: 17 }, { at: place([-5.4, 6.2]), h: 2.35, power: 12, reach: 10 }] }

// ---- paintings
function bloom(x, u, v, R, col, heart = '#f3efe6') {
  x.save(); x.translate(u, v); x.lineJoin = x.lineCap = 'round'
  for (const [n, d, r, t] of [[7, 0.64, 0.4, 0], [6, 0.4, 0.36, 0.5], [5, 0.2, 0.3, 0.2]]) for (let i = 0; i < n; i++) { const a = (i / n) * 6.283 + t; x.beginPath(); x.ellipse(Math.cos(a) * R * d, Math.sin(a) * R * d, R * r, R * r * 0.92, a, 0, 6.3); x.fillStyle = col; x.fill(); x.lineWidth = R * 0.055; x.strokeStyle = '#101215'; x.stroke(); x.beginPath(); x.arc(Math.cos(a) * R * (d + r * 0.28), Math.sin(a) * R * (d + r * 0.28), R * r * 0.42, a - 0.9, a + 0.9); x.lineWidth = R * 0.035; x.stroke() }
  x.beginPath(); x.moveTo(0, R * 0.26); x.bezierCurveTo(-R * 0.42, -R * 0.02, -R * 0.2, -R * 0.36, 0, -R * 0.14); x.bezierCurveTo(R * 0.2, -R * 0.36, R * 0.42, -R * 0.02, 0, R * 0.26); x.fillStyle = heart; x.fill(); x.lineWidth = R * 0.05; x.stroke(); x.restore()
}
const leaf = (x, u, v, L, a, col = '#4f8a45') => { x.save(); x.translate(u, v); x.rotate(a); x.beginPath(); x.moveTo(0, 0); x.quadraticCurveTo(L * 0.45, -L * 0.34, L, 0); x.quadraticCurveTo(L * 0.45, L * 0.34, 0, 0); x.fillStyle = col; x.fill(); x.strokeStyle = '#101215'; x.lineWidth = L * 0.05; x.beginPath(); x.moveTo(L * 0.08, 0); x.lineTo(L * 0.8, 0); for (const i of [0.3, 0.5]) { x.moveTo(L * i, 0); x.lineTo(L * (i + 0.12), -L * 0.12); x.moveTo(L * i, 0); x.lineTo(L * (i + 0.12), L * 0.12) } x.stroke(); x.restore() }
const scatter = (x, w, h, seed) => { let s = seed; const r = () => (s = (s * 16807) % 2147483647) / 2147483647; for (let i = 0; i < (w * h) / 5200; i++) leaf(x, r() * w, r() * h, h * (0.09 + r() * 0.07), r() * 6.28, ['#4f8a45', '#6a9e4d', '#3f7340'][i % 3]); for (let i = 0; i < 16; i++) { x.fillStyle = ['#c8432f', '#4d86c0', '#e7b23c'][i % 3]; x.beginPath(); x.arc(r() * w, r() * h, h * 0.012, 0, 6.3); x.fill() } }
const mug = (x, u, v, h) => { const w = h * 0.62; x.lineJoin = 'round'; x.lineWidth = h * 0.045; x.strokeStyle = '#101215'; x.beginPath(); x.ellipse(u + w * 0.62, v + h * 0.1, w * 0.3, h * 0.26, 0, 0, 6.3); x.strokeStyle = '#e2a52c'; x.lineWidth = h * 0.1; x.stroke(); x.fillStyle = '#e2a52c'; x.strokeStyle = '#101215'; x.lineWidth = h * 0.045; x.beginPath(); x.roundRect(u - w / 2, v - h * 0.34, w, h * 0.84, h * 0.08); x.fill(); x.stroke(); for (const i of [-0.22, 0.02, 0.26]) { x.beginPath(); x.moveTo(u + w * i, v - h * 0.12); x.lineTo(u + w * i, v + h * 0.34); x.stroke() } x.fillStyle = '#f3efe6'; x.beginPath(); for (const [a, b, r] of [[-0.34, -0.38, 0.2], [-0.08, -0.46, 0.24], [0.22, -0.4, 0.21], [0.44, -0.3, 0.14]]) { x.moveTo(u + w * a + h * r, v + h * b); x.arc(u + w * a, v + h * b, h * r, 0, 6.3) } x.fill() }
const can = (x, u, v, h, t) => { const w = h * 0.56; x.save(); x.translate(u, v); x.rotate(t); x.fillStyle = '#4d7fb5'; x.strokeStyle = '#101215'; x.lineWidth = h * 0.035; x.beginPath(); x.roundRect(-w / 2, -h / 2, w, h, h * 0.1); x.fill(); x.stroke(); x.fillStyle = '#cfd8de'; x.beginPath(); x.ellipse(0, -h * 0.43, w * 0.42, h * 0.07, 0, 0, 6.3); x.fill(); x.stroke(); x.fillStyle = '#f3efe6'; x.beginPath(); x.arc(0, h * 0.06, w * 0.36, 0, 6.3); x.fill(); x.stroke(); x.fillStyle = '#c8432f'; x.beginPath(); for (let i = 0; i < 10; i++) { const a = -1.571 + (i * PI) / 5, r = w * (i % 2 ? 0.12 : 0.27); x.lineTo(Math.cos(a) * r, h * 0.06 + Math.sin(a) * r) } x.fill(); x.restore() }
// a cockatoo with its crest up
export const cockatoo = (x, u, v, h) => { x.save(); x.translate(u, v); x.scale(h, h); x.lineJoin = x.lineCap = 'round'; x.strokeStyle = '#101215'; x.lineWidth = 0.026; for (let i = 0; i < 6; i++) { x.fillStyle = i % 2 ? '#f2cf4a' : '#e8b62f'; x.beginPath(); x.moveTo(-0.02, -0.26); x.quadraticCurveTo(-0.16 - i * 0.055, -0.5 + i * 0.045, -0.3 - i * 0.03, -0.5 + i * 0.085); x.quadraticCurveTo(-0.16, -0.32 + i * 0.03, -0.1, -0.16); x.fill(); x.stroke() } x.fillStyle = '#f3efe6'; x.beginPath(); x.moveTo(-0.28, 0.52); x.bezierCurveTo(-0.4, 0.1, -0.24, -0.34, 0.02, -0.32); x.bezierCurveTo(0.24, -0.31, 0.27, -0.12, 0.2, 0); x.bezierCurveTo(0.3, 0.2, 0.32, 0.4, 0.26, 0.52); x.closePath(); x.fill(); x.stroke(); x.fillStyle = '#2a2d31'; x.beginPath(); x.moveTo(0.19, -0.2); x.bezierCurveTo(0.42, -0.24, 0.42, 0, 0.27, 0.06); x.bezierCurveTo(0.3, -0.03, 0.22, -0.05, 0.17, -0.05); x.closePath(); x.fill(); x.stroke(); x.beginPath(); x.arc(0.07, -0.16, 0.035, 0, 6.3); x.fill(); for (const [a, b] of [[-0.14, 0.14], [-0.02, 0.26], [0.08, 0.38], [-0.18, 0.34]]) { x.beginPath(); x.arc(a, b, 0.09, 0.2, 2.6); x.stroke() } x.restore() }
const ground = (x, w, h) => { x.fillStyle = '#101215'; x.fillRect(0, 0, w, h) }
export const MURAL = [
  (x, w, h) => { ground(x, w, h); scatter(x, w, h * 0.86, 11); bloom(x, w * 0.56, h * 0.2, h * 0.22, '#c23b2e'); bloom(x, w * 0.66, h * 0.8, h * 0.17, '#c23b2e'); bloom(x, w * 0.9, h * 0.6, h * 0.17, '#4d86c0'); mug(x, w * 0.17, h * 0.6, h * 0.42); mug(x, w * 0.41, h * 0.62, h * 0.4); can(x, w * 0.79, h * 0.3, h * 0.42, 0.22) },
  (x, w, h) => { ground(x, w, h); scatter(x, w, h * 0.88, 29); cockatoo(x, w * 0.28, h * 0.3, h * 0.58); bloom(x, w * 0.75, h * 0.24, h * 0.21, '#c23b2e'); bloom(x, w * 0.24, h * 0.76, h * 0.19, '#c23b2e'); bloom(x, w * 0.66, h * 0.76, h * 0.2, '#4d86c0') },
  (x, w, h) => { ground(x, w, h); scatter(x, w, h * 0.86, 53); x.fillStyle = '#101215'; x.fillRect(w * 0.03, h * 0.1, w * 0.5, h * 0.26); x.fillStyle = '#f3efe6'; x.font = `900 ${Math.round(h * 0.13)}px Arial Black, Arial, sans-serif`; x.textAlign = 'left'; x.textBaseline = 'middle'; x.fillText('MEET ME AT', w * 0.05, h * 0.17, w * 0.46); x.fillStyle = '#e7b23c'; x.fillText('THE WAZZA', w * 0.05, h * 0.3, w * 0.46); bloom(x, w * 0.13, h * 0.6, h * 0.17, '#c23b2e'); bloom(x, w * 0.37, h * 0.68, h * 0.18, '#c23b2e'); can(x, w * 0.6, h * 0.36, h * 0.4, -0.18); bloom(x, w * 0.8, h * 0.26, h * 0.18, '#4d86c0'); cockatoo(x, w * 0.9, h * 0.52, h * 0.42); bloom(x, w * 0.68, h * 0.78, h * 0.15, '#c23b2e') },
]
// the notices on the front, all our own
function session(x, w, h) { x.fillStyle = '#a8342b'; x.fillRect(0, 0, w, h); x.save(); x.translate(w / 2, h * 0.52); for (let i = 0; i < 18; i++) { x.rotate(Math.PI / 9); x.fillStyle = 'rgba(236,190,150,.2)'; x.beginPath(); x.moveTo(0, 0); x.lineTo(w, -w * 0.09); x.lineTo(w, w * 0.09); x.fill() } x.restore(); x.fillStyle = '#efe4cd'; x.beginPath(); x.arc(w / 2, h * 0.52, w * 0.33, 0, 6.3); x.fill(); cockatoo(x, w * 0.5, h * 0.53, h * 0.4); x.fillStyle = '#efe4cd'; x.textAlign = 'center'; x.textBaseline = 'middle'; for (const [t, y, s] of [['SUNDAY', 0.11, 0.1], ['SESSION', 0.205, 0.1], ['IN THE GARDEN', 0.87, 0.06]]) { x.font = `900 ${Math.round(h * s)}px Arial Black, Arial, sans-serif`; x.fillText(t, w / 2, h * y, w * 0.84) } }
function specials(x, w, h) { x.fillStyle = '#e4e6e3'; x.fillRect(0, 0, w, h); x.fillStyle = '#27406b'; x.textAlign = 'center'; x.textBaseline = 'middle'; x.font = `700 ${Math.round(h * 0.11)}px Chalkboard SE, Comic Sans MS, sans-serif`; x.fillText('SPECIALS', w / 2, h * 0.13, w * 0.8); x.lineCap = 'round'; x.lineWidth = h * 0.012; for (let i = 0; i < 7; i++) { x.strokeStyle = i % 3 === 1 ? '#a8342b' : '#2c2f33'; const y = h * (0.27 + i * 0.097), L = 0.45 + ((i * 7) % 5) * 0.07; x.beginPath(); x.moveTo(w * 0.1, y); for (let j = 1; j < 26; j++) x.lineTo(w * (0.1 + (L * j) / 26), y + Math.sin(j * 2.3 + i) * h * 0.013 * ((j * 5 + i) % 7 ? 1 : 0)); x.moveTo(w * 0.8, y); for (let j = 1; j < 6; j++) x.lineTo(w * (0.8 + j * 0.022), y + Math.sin(j * 2.6 + i) * h * 0.013); x.stroke() } }
function notice(x, w, h) { x.fillStyle = '#e6e1d0'; x.fillRect(0, 0, w, h); x.fillStyle = '#3a3d3c'; for (let i = 0; i < 7; i++) x.fillRect(w * 0.12, h * (0.12 + i * 0.11), w * (i ? 0.56 + ((i * 3) % 4) * 0.06 : 0.76), h * (i ? 0.035 : 0.06)) }
function badge(x, w, h) { x.fillStyle = '#e8e6dc'; x.beginPath(); x.ellipse(w / 2, h / 2, w * 0.49, h * 0.48, 0, 0, 6.3); x.fill(); x.lineWidth = h * 0.05; x.strokeStyle = '#1b2a22'; x.stroke(); x.fillStyle = '#1b2a22'; x.textAlign = 'center'; x.textBaseline = 'middle'; x.font = `700 ${Math.round(h * 0.2)}px Georgia, serif`; x.fillText('THE', w / 2, h * 0.24); x.font = `700 ${Math.round(h * 0.23)}px Georgia, serif`; x.fillText('WARREN VIEW', w / 2, h * 0.5, w * 0.84); x.font = `700 ${Math.round(h * 0.17)}px Georgia, serif`; x.fillText('EST. ENMORE', w / 2, h * 0.76, w * 0.6) }
