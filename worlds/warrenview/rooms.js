// The Warren View's two rooms: the public bar on the street corner, and Teddy's upstairs. The outside is in exterior.js.
// Both are drawn in the frame of the street front (s along Enmore Road, q in from it, heights above the room's own floor) and moved to the middle of the room at the end.
//
// Teddy's was measured from three of its own photos: the camera in each was worked out from the windows, whose places outside are known, and all three agree on
// the bar to about 10 cm. The public bar was laid out by eye from photos of 2017 and 2025. The stairs, toilets and kitchens are guesses. Every picture on the walls is our own.
import { band, level, outline, piece, run, sheet, surround, wall } from '../../src/kit/joinery.js'
import { bank, round, stoves } from '../../src/kit/rooms.js'
import { FLOOR, OPEN, T, TURN, UP, WALLS, cockatoo, lights, place, upper } from './exterior.js'

const PI = Math.PI, IN = 0.34, range = (n) => Array.from({ length: Math.max(0, n) }, (_, i) => i)
const BLACK = '#17181a|wood', IRON = '#1b1d1f|steel', STEEL = '#b9bcbd|steel', BRASS = '#b08a4e|brass', CREAM = '#e3d6b8', WALNUT = '#5b3a27|wood', BRICK = '#96694a|oldbrick', LIMED = '#cbc0ae|oldbrick', TAN = '#a97b49|leather', OLIVE = '#4b5637'

// ---- helpers
// moves everything drawn so far
function shift(k, du, dv) {
  for (const b of [k.cut, k.out, k.glass, k.glow, ...k.caps]) for (let i = 0; i < b.p.length; i += 3) { b.p[i] += du; b.p[i + 2] -= dv }
  for (const L of [k.props, k.seats, k.stands, k.uses, k.tops, k.plants, k.doors, k.signs]) for (const q of L) { q.u += du; q.v += dv }
  for (const q of k.solids) { q[0] += du; q[1] += dv }
  for (const f of [k.floors, k.posts]) for (const q of f) q[0] = q[0].map(([u, v]) => [u + du, v + dv])
}
// openings in outer wall i, on one floor, with heights from that floor
const holes = (i, up, drop) => OPEN[i].filter((h) => upper(h) === up).map((h) => ({ ...h, sill: h.sill - drop, head: h.head - drop, ...(h.spring && { spring: h.spring - drop }) }))
// lines an outer wall: its thickness behind the drawn skin, then the room's own face
const lining = (k, i, H, col, open, { x0 = 0, x1 = WALLS[i].L, reveal = '#cfc8b8' } = {}) => wall(k, WALLS[i], { y0: 0, y1: H, out: -T, t: IN - T, col: reveal, inner: col, holes: open, x0, x1, ends: false })
// that face as a run of its own, looking into the room, with the same openings on it
const face = (i, open = []) => { const W = WALLS[i]; return { R: run(W.at(W.L, -IN), W.at(0, -IN)), H: open.map((h) => ({ ...h, a: W.L - h.b, b: W.L - h.a })) } }
const trim = (k, R, h, col, wide = 0.1, out = 0.03) => surround(k.to, R, h, wide, out, -0.02, col, wide - 0.005)  // its inner edge stands 5 mm into the opening, clear of the wall's own
// an upright block that goes through the cut, its cut face dark like every other wall's
const pier = (k, s0, q0, s1, q1, y1, col, y0 = 0) => { k.rect(s0, q0, s1, q1, y0, y1 - y0, col); k.cuts.forEach((c, i) => c > y0 && c < y1 && k.rect(s0 - 0.004, q0 - 0.004, s1 + 0.004, q1 + 0.004, c - 0.012, 0.02, '#4b4438', { bag: k.caps[i], bare: true })) }
// a solid with any outline, too low to stand on
const mass = (k, P, y0, y1, col, top = col) => { k.flat(P, y1, top); P.forEach((p, i) => { const q = P[(i + 1) % P.length]; k.to.quad([...p, y0], [...q, y0], [...q, y1], [...p, y1], col) }) }
// the strip between two offsets of a bent line, its corners mitred. Positive is to the right of the way it goes.
const ribbon = (L, a, b) => {
  const N = L.slice(1).map((p, i) => { const l = Math.hypot(p[0] - L[i][0], p[1] - L[i][1]); return [(p[1] - L[i][1]) / l, -(p[0] - L[i][0]) / l] })
  const side = (o) => L.map((p, i) => { const m = N[i - 1] || N[i], n = N[i] || m, d = 1 + m[0] * n[0] + m[1] * n[1]; return [p[0] + ((m[0] + n[0]) / d) * o, p[1] + ((m[1] + n[1]) / d) * o] })
  return [...side(b), ...side(a).reverse()]
}
// bottles in a line from a to b
const KINDS = [['spirit', '#b8792c'], ['tall_bottle', '#d8dde0'], ['squat', '#9a4a1e'], ['spirit', '#e6e2d2'], ['tall_bottle', '#4c8a6a'], ['spirit', '#8a2f22'], ['squat', '#d8a23e'], ['spirit', '#5b8fb0'], ['tall_bottle', '#c9b26a'], ['spirit', '#37512f']]
const bottles = (k, a, b, y, { gap = 0.1, seed = 1, wine, size = 1 } = {}) => { const L = Math.hypot(b[0] - a[0], b[1] - a[1]), n = Math.floor(L / gap); for (const i of range(n)) { const t = (i + 0.5) / n, j = (i * 7 + seed * 5 + ((i * i) % 5)) % KINDS.length, [m, c] = wine ? ['wine_bottle'] : KINDS[j], z = size * (0.92 + ((i * 13 + seed) % 7) * 0.025); k.prop(m, a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, y, i * 1.7, { a: c, solid: false, s: z }) } }
// the hall inside the old hotel doorway: its floor stops at the porch that comes in from the street, and so do the walls round it
const hall = (k, y) => { for (const q of [[0.34, 0.34, 4.08, 5], [4.08, 1.25, 5.84, 5], [5.84, 0.34, 6.02, 5]]) k.rect(...q, y - 0.02, 0.05, '#4a3122|wood', { deck: 0.13 }) }
const snug = (h) => (h.kind === 'porch' ? { ...h, a: h.a - 0.09, b: h.b + 0.09, head: h.head + 0.1, spring: undefined, through: true } : h)
// a framed picture on run R, painted by draw
const picture = (k, R, x, y, w, h, draw, frame = '#2a1c14|wood', { wide = 0.035, px = 768, bright } = {}) => { piece(k, R, x, y, w, h, 0.012, 0.028, frame); k.sign('', ...R.at(x, 0.029), y + wide, w - 2 * wide, h - 2 * wide, 0, { rot: R.r, draw, px, bright, rough: 0.5 }) }
// timber blinds, let right down
const blind = (k, R, h) => { const n = Math.round((h.head - h.sill - 0.12) / 0.05); piece(k, R, (h.a + h.b) / 2, h.head - 0.09, h.b - h.a - 0.03, 0.075, -0.05, 0.05, '#5e3320|wood'); for (const i of range(n)) piece(k, R, (h.a + h.b) / 2, h.sill + 0.03 + i * 0.05, h.b - h.a - 0.04, 0.043, -0.05 - (i % 2) * 0.002, 0.007, '#7d4527|wood', { bare: true }) }
// a round marble table with a metal edge
const marble = (k, s, q, R, h, col) => { k.cyl(s, q, h - 0.04, R + 0.006, 0.034, BRASS); round(k, s, q, R, h, `${col}|marble`, { base: 'tulip', leg: '#b08a4e' }) }

// ---- the public bar
const BAR = [13.375, 6.285]
function publicBar(k) {
  const H = 3.6, GREY = '#aeb0ac', DADO = 1.24
  Object.assign(k, { lay: 'pub', stools: 'stool_turned', seatCol: '#1d1c1d', legs: '#4a2a1c' })
  const front = holes(0, false, 0.06), side = holes(2, false, 0.06)
  // floor, and the rooms you see through to: stairs behind the old hotel door, the bistro behind the bar
  const ROOM = [[6.1, IN], [18.92, IN], [20.31, 1.67], [20.31, 12.23], [13.17, 12.23], [13.17, 9.71], [6.1, 9.71]]
  level(k.to, ROOM, [], 0.03, '#222224|lino'); hall(k, 0); k.rect(-0.16, 5.1, 6.02, 9.71, -0.02, 0.05, '#5a4030|wood', { deck: 0.13 }); k.floors.length = 0
  for (const [a, b] of [[[16.05, 1.9], [16.05, 9]], [[7.6, 2.1], [16.05, 2.1]]]) k.pole(...a, 0.033, ...b, 0.033, 0.012, '#d9d8d2')
  // walls
  lining(k, 0, H, GREY, front.filter((h) => h.a > 6), { x0: 6.1 }); lining(k, 1, H, GREY); lining(k, 2, H, GREY, side); lining(k, 3, H, GREY); lining(k, 4, H, GREY, [], { x1: WALLS[4].L + IN }); lining(k, 5, H, GREY, [], { x0: -IN, x1: 6.73 })
  lining(k, 0, H, '#d9d2c0', front.filter((h) => h.a < 6).map(snug), { x1: 6.1 }); lining(k, 5, H, BRICK, holes(5, false, 0.06), { x0: 6.73, reveal: BRICK }); lining(k, 6, H, BRICK, [], { x1: WALLS[6].L + IN, reveal: BRICK }); pier(k, -0.34, 5.14, -0.16, 6.09, H, '#d9d2c0'); pier(k, T, 0.34, 0.34, 5.14, H, '#d9d2c0'); pier(k, 0.34, 4.98, 6.02, 5.14, H, '#d9d2c0')
  const PART = run([6.02, 9.71], [6.02, 0.34]), WAY = { a: 0.1, b: 1.85, sill: -0.1, head: 2.5 }; wall(k, PART, { y0: 0, y1: H, t: 0.16, col: '#cdbfa6', inner: GREY, holes: [WAY], ends: false })
  const P = run([6.18, 0.34], [6.18, 9.71]), PW = { ...WAY, a: P.L - WAY.b, b: P.L - WAY.a }
  // black boarding to elbow height with a rail, black timber round every opening, and a moulding under the ceiling
  const BACK_ = run([6.1, 9.71], [13.17, 9.71]), lined = [[0, front], [1], [2, side], [3], [4]].map(([i, open]) => { const f = face(i, open); return [f.R, f.H] }).concat([[BACK_, []], [P, [PW]]])
  // how far along a run the room itself reaches: the walls behind go on into its corners
  const reach = (R) => { const X = ROOM.flatMap(([s, q]) => { const a = s - R.a[0], b = q - R.a[1]; return Math.abs(a * R.n[0] + b * R.n[1]) < 0.1 ? [a * R.t[0] + b * R.t[1]] : [] }); return { x0: Math.min(...X), x1: Math.max(...X) } }
  for (const [R, open] of lined) {
    const street = R.L > 18, o = reach(R); band(k, R, 0.03, DADO, 0.03, BLACK, open, { ...o, o: { rib: 0.105 } }); band(k, R, DADO, DADO + 0.05, 0.055, BLACK, open, o); band(k, R, H - 0.3, H, 0.09, BLACK, [], o); band(k, R, H - 0.62, H - 0.56, 0.04, BLACK, [], o)
    for (const h of open) if (!street || h.b < 12.9) trim(k, R, h, BLACK, 0.11, 0.045)
  }
  ceiling(k, H, ROOM)
  // the way in: two half-glazed leaves
  for (const [s, r, way] of [[12.61, 0, -1], [13.62, PI, 1]]) k.door(s, 0.12, 0.03, r, 0.49, 2.15, { kind: 'door_glass', a: '#5b2a1b', way })
  counter(k); island(k); publicTables(k)
  // ledge along the street window
  k.rect(16.7, IN, 18.75, 0.7, 1.02, 0.045, '#5a2418|wood'); for (const s of [16.9, 17.8, 18.6]) k.box(s, 0.48, 0.78, 0.05, 0.26, 0.24, IRON); k.top(17.7, 0.52, 1.065, 0, 2, 0.34); for (const s of [17.1, 17.8, 18.45]) k.stool(s, 1, 0.03, '#1d1c1d', 0.67, 0)
  // boards and posters, on the partition and the walls
  k.box(6.22, 6.79, 1.3, 0.06, 1.88, 1.52, BLACK); k.sign('', 6.262, 6.41, 1.36, 1.04, 1.4, 0, { rot: PI / 2, draw: gig, px: 900 }); k.sign('', 6.262, 7.32, 1.36, 0.72, 1.4, 0, { rot: PI / 2, draw: upstairs, px: 768 })
  const B = face(3).R, X = (s) => s - 12.83, lounge = X(18.9)
  piece(k, B, lounge, 0.03, 0.9, 2.06, 0.025, 0.05, '#23262a|wood'); trim(k, B, { a: lounge - 0.45, b: lounge + 0.45, sill: -0.1, head: 2.1 }, BLACK, 0.09, 0.05); k.sign('VIP LOUNGE', ...B.at(lounge, 0.055), 2.27, 1.1, 0.2, 0, { ink: '#ffb59c', back: '#5f1712', font: '700 80px Avenir Next, Arial, sans-serif', rot: B.r, bright: 0.45 }); k.pole(...B.at(lounge - 0.36, 0.09), 0.95, ...B.at(lounge - 0.36, 0.09), 1.25, 0.012, BRASS)
  picture(k, B, X(16.9), 1.42, 1.15, 0.8, track); picture(k, B, X(15.3), 1.42, 0.62, 0.8, glassful); picture(k, face(2).R, 8.55, 1.42, 0.62, 0.86, crest, BLACK); picture(k, BACK_, 2.2, 1.45, 1.2, 0.82, gigWide, BLACK); picture(k, BACK_, 4.6, 1.45, 0.62, 0.82, glassful, BLACK)
  // clusters of enamel shades on black pipe
  for (const [s, q, r] of [[15.9, 2.1, 0], [18, 5.7, 1], [16.9, 9.9, 0.5], [10.4, 1.9, 0], [13.2, 9, 0], [14.4, 11, 0.4], [18.6, 9.2, 1.2]]) { k.pole(s, q, 2.98, s, q, H, 0.016, IRON); for (const e of [-1, 0, 1]) { const x = s + Math.cos(r) * e * 0.42, z = q + Math.sin(r) * e * 0.42 + (e ? 0 : 0.26); k.pole(s, q, 3, x, z, 3, 0.012, IRON); k.hang('dome', x, z, 2.5 + (e + 1) * 0.07, 0.18, '#5d3527|glaze', 0.33 - (e + 1) * 0.07) } }
  stairs(k); bistro(k)
  k.body(9.45, 11.15, 0, 6.75, 2.85, 0, 2)
}

// grey boards between heavy black beams, with a stepped moulding inside each bay
function ceiling(k, H, ROOM) {
  level(k.to, ROOM, [], H, '#a3a5a2', true); level(k.to, ROOM, [], H + 0.04, '#6d6a62')
  const S = [6.1, 9.35, 12.55, 16.1, 20.31], Q = [IN, 3.95, 7.55, 12.23], B = (a, b, c, d) => k.rect(a, b, c, d, H - 0.27, 0.27, BLACK)
  for (const s of S.slice(1, -1)) B(s - 0.13, IN, s + 0.13, s > 13 ? 12.23 : 9.71); for (const q of Q.slice(1, -1)) B(6.1, q - 0.13, 20.31, q + 0.13)
  for (const i of range(4)) for (const j of range(3)) { const a = S[i] + 0.45, c = S[i + 1] - 0.45, b = Q[j] + 0.45, d = (j === 2 && i < 2 ? 9.71 : Q[j + 1]) - 0.45; if (j === 2 && i === 2) continue; for (const e of [0, 0.14]) for (const [u0, v0, u1, v1] of [[a + e, b + e, c - e, b + e + 0.05], [a + e, d - e - 0.05, c - e, d - e], [a + e, b + e, a + e + 0.05, d - e], [c - e - 0.05, b + e, c - e, d - e]]) k.rect(u0, v0, u1, v1, H - 0.035 + e * 0.1, 0.041 - e * 0.1, '#202224') }
}

// White tiles, black bands and a frieze of diamonds under a thick red-brown timber top. Its long front faces the corner of the room.
const COUNTER = [[7.6, 3.2], [15.2, 3.2], [15.2, 7.9], [10.2, 7.9]]
function counter(k) {
  const lay = (y0, y1, col, out = 0) => mass(k, ribbon(COUNTER, out, -0.5), y0, y1, col)
  lay(0, 0.1, '#141517|tile', -0.05); lay(0.1, 0.19, '#e9e9e4|tile'); lay(0.19, 0.24, '#141517|glaze', 0.003); lay(0.24, 0.735, '#ecece8|tile'); lay(0.735, 0.835, '#141517|glaze', 0.003); lay(0.835, 0.955, '#c9ccd0|glaze', 0.002); lay(0.955, 1, '#141517|glaze', 0.005)
  for (const [i, a] of COUNTER.slice(0, -1).entries()) {
    const W = run(a, COUNTER[i + 1]), n = Math.round(W.L / 0.115), at = (x, y) => [...W.at(x, 0.005), y]; k.to.next(); for (const j of range(n)) { const x = ((j + 0.5) * W.L) / n; k.to.quad(at(x - 0.032, 0.895), at(x, 0.868), at(x + 0.032, 0.895), at(x, 0.922), '#23262b|glaze') }
    for (const y of [0.846, 0.94]) piece(k, W, W.L / 2, y, W.L, 0.006, 0.003, 0.006, '#4a4e55', { bare: true })
    k.body(...W.at(W.L / 2, -0.25), W.r, W.L, 0.62, 0, 1.05); k.top(...W.at(W.L / 2, -0.08), 1.065, W.r, W.L - 0.6, 0.42); k.tops.at(-1).bare = true
    piece(k, W, W.L / 2, 1.066, Math.min(2.2, W.L - 1.2), 0.008, -0.06, 0.2, '#141516|cloth', { bare: true })  // bar mats
  }
  mass(k, ribbon(COUNTER, 0.13, -0.56), 1, 1.062, '#5c2317|wood'); level(k.to, ribbon(COUNTER, 0.13, -0.56), [], 1, '#3a1710|wood', true)
  k.pole(7.7, 3.05, 0.2, 15.33, 3.05, 0.2, 0.02, BRASS); k.pole(15.35, 3.05, 0.2, 15.35, 8.05, 0.2, 0.02, BRASS); k.pole(15.35, 8.05, 0.2, 10.3, 8.05, 0.2, 0.02, BRASS)
  // taps, glasses and things on it
  for (const [s, q, r] of [[9.6, 3.5, 0], [12.4, 3.5, 0], [14.9, 6.3, PI / 2], [12.4, 7.6, PI]]) k.prop('taps', s, q, 1.062, r, { solid: false, s: 1.15 })
  for (const [s, q] of [[14.86, 5.2], [11.2, 3.52], [13.6, 7.56]]) { k.box(s, q, 1.062, 0.42, 0.3, 0.02, '#4a3020|wood'); k.prop('tumblers', s, q, 1.082, 0.2, { s: 0.95 }) }
  k.prop('till', 14.75, 4.25, 1.062, -PI / 2, { solid: false }); k.prop('till', 10.5, 3.62, 1.062, PI, { solid: false }); k.prop('shakers', 14.95, 7.1, 1.062, 0); k.prop('menu', 15.05, 3.9, 1.064, 1.2); k.prop('posy', 8.2, 3.4, 1.062, 0, { s: 1.3 })
  k.stand(9.6, 4.36, 0.03, 0, { use: 'pull', item: 'beer' }); k.stand(12.4, 4.36, 0.03, 0, { use: 'pull', item: 'beer' }); k.stand(14.05, 5.6, 0.03, PI / 2, { use: 'shake', item: 'shaker' }); k.stand(12.9, 6.74, 0.03, PI, { use: 'pull', item: 'beer' })
  k.use('order', 15.86, 4.25, 0.03, -PI / 2); k.use('order', 10.5, 2.6, 0.03, PI)
  for (const s of [8.2, 8.95, 9.7, 11.3, 12.05, 14]) k.stool(s, 2.76, 0.03, '#1d1c1d', 0.67, PI); for (const q of [5.2, 5.95, 6.7, 7.4]) k.stool(15.64, q, 0.03, '#1d1c1d', 0.67, -PI / 2); for (const s of [10.8, 11.6, 13.2, 14, 14.7]) k.stool(s, 8.34, 0.03, '#1d1c1d', 0.67, 0)
}

// The back bar stands free in the middle, between two square columns: bottles below, a clock on a half barrel above. Fridges and coffee line the partition.
function island(k) {
  k.rect(11.3, 4.35, 12, 6.85, 0, 0.9, '#1c1a19|wood'); k.rect(11.26, 4.31, 12.05, 6.89, 0.9, 0.045, '#5c2317|wood')
  for (const q of [4.6, 6.6]) { k.box(11.62, q, 0.9, 0.3, 0.3, 1.2, '#1a1b1d|wood'); k.box(11.62, q, 2.1, 0.44, 0.44, 0.07, '#1a1b1d|wood'); k.box(11.62, q, 2.17, 0.38, 0.38, 0.06, '#1a1b1d|wood'); k.box(11.62, q, 2.23, 0.3, 0.3, 1.38, '#d7d8d4') }
  k.rect(11.42, 4.72, 11.47, 6.48, 0.95, 1.15, '#2a1d16|wood')
  for (const [j, y] of [1.17, 1.47, 1.77].entries()) { k.rect(11.45, 4.75, 11.78, 6.45, y - 0.03, 0.026, '#3b2519|wood'); bottles(k, [11.58, 4.8], [11.58, 6.4], y, { seed: j + 2 }); bottles(k, [11.7, 4.84], [11.7, 6.42], y, { seed: j + 7, gap: 0.11 }) }
  bottles(k, [11.75, 4.8], [11.75, 6.4], 0.945, { seed: 5 }); bottles(k, [11.88, 4.85], [11.88, 6.35], 0.945, { seed: 9, gap: 0.12 }); for (const q of [4.2, 7]) { k.rect(11.42, q - 0.12, 11.82, q + 0.12, 1.5, 0.028, '#3b2519|wood'); bottles(k, [11.5, q], [11.8, q], 1.53, { seed: 3 }) }
  for (const y of [2.12, 2.42]) { for (const e of [0, 0.16]) k.rect(11.5, 4.78, 11.82, 6.42, y + e, 0.03, '#8a4a28|wood'); for (const i of range(9)) k.prop('wine_bottle', 11.82, 4.92 + i * 0.17, y + 0.075, 0, { roll: PI / 2, solid: false }) }
  // the clock, a round face in a turned timber rim
  k.pole(11.66, 5.15, 2.78, 11.66, 6.05, 2.78, 0.2, '#8a4a28|wood'); for (const q of [5.22, 5.98]) k.pole(11.66, q - 0.02, 2.78, 11.66, q + 0.02, 2.78, 0.206, '#c69a4c|brass'); k.pole(11.6, 5.6, 3.18, 11.76, 5.6, 3.18, 0.41, '#8a4a28|wood'); k.prop('dial', 11.75, 5.6, 3.18, PI / 2, { solid: false, s: 0.56 }); k.hands = [720, 60].map((period, i) => ({ period, p: k.prop('hand', 11.75 + (i ? 0.07 : 0.056), 5.6, 3.18, PI / 2, { s: i ? [0.5, 0.56, 0.56] : [0.7, 0.39, 0.56], solid: false }) }))
  for (const [q, w, t] of [[4.05, 0.72, welcome], [7.2, 0.72, bottleshop]]) { k.box(11.7, q, 2.35, 0.03, w, 0.95, BLACK); k.sign('', 11.72, q, 2.39, w - 0.07, 0.87, 0, { rot: PI / 2, draw: t, px: 640 }); for (const e of [-1, 1]) k.pole(11.7, q + e * w * 0.4, 3.3, 11.7, q + e * w * 0.4, 3.6, 0.004, IRON) }
  // fridges, the coffee machine and a tiled back bench against the partition
  const cold = (q) => { k.rect(6.2, q - 0.36, 6.8, q + 0.36, 0, 1.97, '#191a1c|steel'); k.rect(6.8, q - 0.31, 6.808, q + 0.31, 0.16, 1.62, '#fff1d2', { bag: k.glow }); for (const y of [0.2, 0.55, 0.9, 1.25, 1.57]) { k.rect(6.81, q - 0.31, 6.9, q + 0.31, y - 0.012, 0.01, STEEL); for (const i of range(6)) k.prop(i % 3 ? 'wine_bottle' : 'tall_bottle', 6.86, q - 0.26 + i * 0.104, y, 0, { a: ['#d8a23e', '#4c8a6a'][(i / 3) | 0], solid: false, s: 0.82 }) } k.box(6.93, q, 0.13, 0.012, 0.66, 1.68, '#cfe0e2', { bag: k.glass }); for (const e of [-1, 1]) k.box(6.93, q + e * 0.335, 0.12, 0.035, 0.035, 1.72, IRON); k.pole(6.965, q + 0.29, 0.8, 6.965, q + 0.29, 1.3, 0.011, STEEL); k.body(6.55, q, 0, 0.78, 0.74, 0, 1.97) }
  for (const q of [3.95, 4.7, 5.45]) cold(q)
  k.rect(6.2, 5.9, 6.85, 7.7, 0, 0.9, '#1c1a19|wood'); k.rect(6.2, 5.88, 6.9, 7.74, 0.9, 0.04, STEEL); k.prop('espresso', 6.5, 6.7, 0.94, PI / 2, { a: '#26282b', solid: false }); k.prop('grinder', 6.5, 7.32, 0.94, PI / 2, { solid: false }); k.prop('cup_stack', 6.45, 6.12, 0.94, 0); k.stand(7.45, 6.7, 0.03, -PI / 2, { use: 'coffee' })
  k.rect(6.2, 7.45, 9.1, 7.92, 0, 0.92, '#1c1a19|wood'); k.rect(6.2, 7.42, 9.14, 7.96, 0.92, 0.045, '#5c2317|wood'); k.prop('glasses', 7.6, 7.7, 0.965, 0); k.prop('glasses', 8.1, 7.7, 0.965, 0); k.prop('plates', 8.7, 7.68, 0.965, 0)
}

function publicTables(k) {
  const TOP = '#6a2a1b'; for (const [s, q, n, a] of [[7.5, 1.5, 3, 0.5], [10.3, 1.3, 2, 0], [17.35, 2.45, 4, 0.4], [18.65, 4.6, 4, 0.9], [17.7, 7.2, 4, 0.2], [18.75, 9.05, 3, 1.9], [16.9, 10.75, 4, 0.7], [14.3, 11.1, 4, 0.2]]) { round(k, s, q, 0.43, 1.05, TOP, { base: 'pedestal', y: 0.03 }); for (const i of range(n)) { const t = a + (i / n) * 2 * PI; k.stool(s + Math.cos(t) * 0.68, q + Math.sin(t) * 0.68, 0.03, '#1d1c1d', 0.67, t - PI / 2) } }
  k.prop('extinguisher', 13.35, 9.95, 0.03, 0); k.plant('fern', 19.9, 11.85, 0.42, 0.5); k.prop('planter', 19.9, 11.85, 0.03, 0, { s: 0.95, a: '#2c2e31' })
}

// Up beside the old hotel door: eleven steps, a landing, and eleven back the other way
const STAIR = { s0: 0.95, s1: 3.75, s2: 4.9, q0: 2.35, q1: 3.5, q2: 4.65 }
function stairs(k, y = 0) {
  const { s0, s1, s2, q0, q1, q2 } = STAIR, n = 11, w = (s1 - s0) / n, h = (FLOOR - 0.03) / (2 * n), OAK = '#5c3b27|wood'
  for (const i of range(n)) { k.rect(s0 + i * w, q1 + 0.03, s0 + (i + 1) * w + 0.02, q2, y + Math.max(0.03, i * h - 0.12), (i + 1) * h - Math.max(0, i * h - 0.12), OAK); k.rect(s0 + (n - 1 - i) * w - 0.02, q0, s0 + (n - i) * w, q1 - 0.03, y + 2 + i * h - 0.12, h + 0.12, OAK) }
  k.rect(s1, q0, s2, q2, y + 1.85, 0.15, OAK); for (const s of [s1, s2 - 0.1]) k.rect(s, q0, s + 0.1, q0 + 0.1, y + 0.03, 1.85, OAK)
  for (const [q, a, b] of [[q1 + 0.05, 0.03, 2], [q1 - 0.05, 4, 2]]) k.pole(s0, q, y + a + 0.95, s1, q, y + b + 0.95, 0.025, WALNUT); for (const i of range(n + 1)) for (const [q, h0] of [[q1 + 0.05, i * h], [q1 - 0.05, FLOOR - i * h]]) k.pole(s0 + i * w, q, y + h0, s0 + i * w, q, y + h0 + 0.97, 0.011, IRON)
}

// the brick bistro behind the partition, open to the garden: seen, but not part of the zone
function bistro(k) {
  k.lay = 'pub'; const P = run([-0.16, 6.1], [-0.16, 9.71]); picture(k, P, 1.5, 1.4, 1.5, 0.9, gigWide, BLACK)
  for (const [s, q] of [[1.2, 6.3], [1.2, 8.6], [3.4, 7.4], [4.9, 6.2]]) { k.table(s, q, 0.03, 1.15, 0.72, { col: '#7d5a3c', base: 'pedestal' }); k.tops.pop(); for (const e of [-1, 1]) for (const f of [-0.28, 0.28]) k.prop('chair_bent', s + f, q + e * 0.56, 0.03, e > 0 ? 0 : PI, { a: '#1c1d1f' }) }
  lights(k, [[-0.1, 5.3, 3], [2.9, 7.5, 2.75], [5.9, 9.5, 3]], 0.4, 0.04); lights(k, [[-0.1, 9.5, 3], [2.9, 7.4, 2.8], [5.9, 5.3, 3]], 0.4, 0.04)
}

// ---- upstairs
const TEDDYS = [8.65, 5.025], CEIL = 2.96, BACK = 9.3, ARCH = 19.41
function teddys(k) {
  Object.assign(k, { lay: 'bar', stools: 'stool_oval', seatCol: '#39452f', legs: '#3a241a', arms: 'arm_curl', base: 'tulip' })
  const open = WALLS.map((_, i) => holes(i, true, FLOOR + 0.06)), line = (i, col, o) => lining(k, i, CEIL, col, open[i], o)
  // floors: dark boards, patterned tiles at the bar and in the little corner room
  k.rect(-3.02, 1.26, 0.34, 6.1, -0.02, 0.05, '#d8cfa6|encaustic'); const UNDER = 6.36, Q = IN - 0.01  // they stop inside the walls, not flush with them
  k.rect(0.34, Q, STAIR.s0, 6.1, -0.02, 0.05, '#3f2a1e|wood', { deck: 0.13 }); k.rect(STAIR.s0, Q, UNDER, STAIR.q0, -0.02, 0.05, '#3f2a1e|wood', { deck: 0.13 }); k.rect(STAIR.s0, STAIR.q2, UNDER, 6.1, -0.02, 0.05, '#3f2a1e|wood', { deck: 0.13 }); k.rect(STAIR.s2, STAIR.q0, UNDER, STAIR.q2, -0.02, 0.05, '#3f2a1e|wood', { deck: 0.13 })
  k.rect(UNDER, Q, 16.5, 9.56, -0.02, 0.05, '#3f2a1e|wood', { deck: 0.13 }); k.rect(16.5, Q, 20.32, 9.56, -0.02, 0.05, '#d8cfa6|encaustic'); k.rect(16.47, IN, 16.53, 9.3, 0.03, 0.006, BRASS); k.rect(-0.17, 6.1, UNDER, 9.72, -0.02, 0.05, '#8d8f8c|tile'); k.rect(13.16, 9.56, 20.32, 12.24, -0.02, 0.05, '#7b7e7f|concrete'); k.floors.length = 0
  // outer walls, room by room
  line(0, LIMED, { x1: 2.3 }); line(0, CREAM, { x0: 2.3, x1: 6.1 }); line(0, CREAM, { x0: 6.1, x1: 15.02 }); line(0, CREAM, { x0: 15.02 }); line(1, CREAM); line(2, CREAM); line(3, '#dfe1de'); line(4, '#dfe1de', { x1: WALLS[4].L + IN }); line(6, '#dfe1de', { x1: WALLS[6].L + IN }); line(7, LIMED, { x0: -IN }); line(8, LIMED, { reveal: '#23272a' }); line(9, LIMED, { x1: WALLS[9].L + IN }); line(10, LIMED, { x0: -IN })
  teddysWalls(k, open); rafters(k); teddysBar(k); barTables(k); lounge(k); dining(k); corner(k, open); well(k); landing(k); service(k)
  k.body(16.7, 11.2, 0, 8, 3, 0, 2)
}

// the walls inside: a brick one the length of the bar room, the old cross wall opened up on steel posts, and the one with the fire
const LINE = { s0: 10.85, s1: 11.13 }
function teddysWalls(k, open) {
  const DOOR = { a: 18.42, b: 19.28, sill: -0.1, head: 2.08 }, flip = (h, from) => ({ ...h, a: from - h.b, b: from - h.a })
  wall(k, run([20.31, 9.6], [12.6, 9.6]), { y0: 0, y1: CEIL, t: 0.3, col: '#dfe1de', inner: BRICK, holes: [flip(DOOR, 20.31)], ends: false })
  // further along it is the outer wall itself, windows and all. glass: those windows, by where they are along the street
  const glass = open[5].filter((h) => h.b < 6).map((h) => flip(h, 12.83)), rest = open[5].filter((h) => h.a > 6.5).map((h) => flip(h, 12.83))
  wall(k, run([12.6, 9.91], [6.1, 9.91]), { y0: 0, y1: CEIL, t: 0.61, col: BRICK, inner: BRICK, holes: glass.map((h) => flip(h, 12.6)), ends: false }); wall(k, run([6.1, 9.91], [-0.5, 9.91]), { y0: 0, y1: CEIL, t: 0.2, col: '#dfe1de', inner: '#dfe1de', holes: rest.map((h) => flip(h, 6.1)), ends: false })
  const R = run([6.4, BACK], [20.31, BACK]), x = (s) => s - 6.4, on = (h) => ({ ...h, a: x(h.a), b: x(h.b) }), hole = (h) => [[h.a, h.sill], [h.b, h.sill], [h.b, h.head], [h.a, h.head]], [w1, w2] = glass.map(on), door = on(DOOR)
  // plaster left on the brick: torn away at one edge in the bar, whole in the dining room
  const TEAR = [[0, 0.06], [0.2, -0.05], [0.5, 0.02], [0.72, -0.1], [1, -0.03], [1.24, -0.12], [1.5, 0.05], [1.76, -0.02], [2, -0.13], [2.24, 0.04], [2.5, -0.04], [2.74, 0.09], [CEIL, 0.02]]
  sheet(k.to, R, [[x(LINE.s1), 0], ...TEAR.map(([y, o]) => [x(13.45) + o, y]), [x(LINE.s1), CEIL]], [hole(w1)], 0.012, CREAM); sheet(k.to, R, [[x(7.55), 0], [x(LINE.s0), 0], [x(LINE.s0), CEIL], [x(7.55), CEIL]], [hole(w2)], 0.012, CREAM)
  for (const h of [w1, w2]) { trim(k, R, h, BLACK, 0.12, 0.045); blind(k, R, h) }
  // timber left from older rooms, a rail at chair height, a tall skirting
  for (const [a, b] of [[LINE.s1, 18.42], [7.55, LINE.s0]]) { band(k, R, 0.03, 0.17, 0.03, BLACK, [], { x0: x(a), x1: x(b) }); band(k, R, 0.17, 0.24, 0.026, '#6b3a22|wood', [], { x0: x(a), x1: x(b) }) }
  band(k, R, 0.58, 0.625, 0.026, '#6b3a22|wood', [w1, { a: x(15.15), b: x(16.35), sill: 0, head: 1 }], { x0: x(LINE.s1), x1: x(18.36) }); for (const s of [18.36, 16.38, 15.1, 12.45]) piece(k, R, x(s), 0.24, 0.05, CEIL - 0.24, 0.014, 0.03, '#5e3320|wood')
  for (const s of [12.62, 13.24]) vent(k, R, x(s), 2.62)
  // the service door beside the bar: grey steel with a little window
  { const m = (door.a + door.b) / 2; piece(k, R, m, 0.03, 0.86, 2.05, -0.06, 0.045, '#3c3d3f|steel'); trim(k, R, door, BLACK, 0.06, 0.02); piece(k, R, m + 0.2, 1.35, 0.14, 0.32, -0.035, 0.006, '#dfe8ea', { bag: k.glow }); piece(k, R, m - 0.32, 0.95, 0.05, 0.2, -0.03, 0.02, STEEL) }
  mantel(k, R, x(15.73)); picture(k, R, x(12.9), 1.38, 0.54, 0.74, shoes)
  // the old cross wall: a stub at each end, a steel over the gap, posts and teal curtains
  pier(k, LINE.s0, IN, LINE.s1, 1.9, CEIL, BRICK); pier(k, LINE.s0, 8.55, LINE.s1, BACK, CEIL, BRICK); k.rect(LINE.s0 + 0.04, 1.9, LINE.s1 - 0.04, 8.55, 2.7, 0.24, '#1d1c1b|steel')
  for (const q of [4.18, 5.86]) { k.cyl(10.99, q, 0.03, 0.085, 2.67, '#5b4a38|brass'); k.cyl(10.99, q, 0.03, 0.15, 0.03, '#2b2723|steel') } for (const [q, w] of [[2.55, 1.25], [7.75, 1.5]]) { k.prop('curtain', 10.99, q, 0.05, PI / 2, { s: [w, 2.6, 0.19], a: '#1d5a56|velvet', solid: false }); k.body(10.99, q, 0, 0.2, w, 0, 2.6) } k.pole(10.99, 1.95, 2.67, 10.99, 8.5, 2.67, 0.014, BRASS)
  // the wall behind the fire, with the way through to the stairs
  const X = run([6.1, 9.6], [6.1, IN]), C = { a: 3.95, b: 5.05, sill: -0.1, head: 2.25 }; wall(k, X, { y0: 0, y1: CEIL, t: 0.3, col: '#33312f', inner: CREAM, holes: [C], ends: false }); trim(k, X, C, BLACK, 0.1, 0.03); trim(k, run([6.4, IN], [6.4, 9.6]), flip(C, 9.6 - IN), BLACK, 0.1, 0.03)
}
const vent = (k, R, x, y) => { piece(k, R, x, y, 0.28, 0.2, 0.012, 0.024, '#d3c5a3'); for (const i of range(4)) for (const j of range(8)) piece(k, R, x - 0.105 + j * 0.03, y + 0.035 + i * 0.037, 0.018, 0.025, 0.0245, 0.002, '#3b3023', { bare: true }) }

// a painted timber mantel with a cast-iron grate, and a dandy over it
function mantel(k, R, x) {
  const P = '#e8e0cd'; for (const s of [-1, 1]) { piece(k, R, x + s * 0.47, 0.03, 0.2, 0.86, 0.07, 0.14, P); piece(k, R, x + s * 0.47, 0.03, 0.24, 0.14, 0.08, 0.16, P); piece(k, R, x + s * 0.47, 0.84, 0.24, 0.05, 0.085, 0.17, P) } piece(k, R, x, 0.79, 0.76, 0.2, 0.06, 0.12, P); piece(k, R, x, 0.97, 1.16, 0.05, 0.085, 0.17, P); piece(k, R, x, 1.02, 1.3, 0.045, 0.12, 0.24, '#1b1a19|wood')
  piece(k, R, x, 0.03, 0.74, 0.76, 0.006, 0.012, '#0f0e0e'); piece(k, R, x, 0.1, 0.56, 0.05, 0.12, 0.16, IRON); for (const i of range(9)) piece(k, R, x - 0.26 + i * 0.065, 0.1, 0.014, 0.26, 0.19, 0.014, IRON); piece(k, R, x, 0.36, 0.58, 0.02, 0.19, 0.02, IRON); piece(k, R, x, 0.03, 1.3, 0.025, 0.26, 0.5, '#2a2a2b|tile')
  k.body(...R.at(x, 0.1), R.r, 1.3, 0.3, 0, 1.1); picture(k, R, x, 1.1, 0.86, 1.12, dandy, '#8a5f30|brass', { wide: 0.05, px: 1024 }); piece(k, R, x + 0.72, 2.2, 0.95, 0.03, 0.1, 0.035, IRON); piece(k, R, x + 0.72, 2.196, 0.9, 0.004, 0.1, 0.02, '#ffe2b0', { bag: k.glow }); for (const s of [-1, 1]) k.prop('candle', ...R.at(x + s * 0.5, 0.13), 1.066, 0, { s: [1.3, 2, 1.3] })
}

// ceiling joists laid bare under a black roof space
function rafters(k) {
  level(k.to, UP, [], CEIL + 0.03, '#141413', true); level(k.to, UP, [], CEIL + 0.05, '#4a4338')
  for (const [a, b, q0, q1] of [[11.13, 20.2, 0.55, 9.15], [6.4, 10.85, 0.6, 9.15], [-2.95, 6.1, 1.5, 6]]) for (const i of range(Math.floor((q1 - q0) / 0.45) + 1)) k.rect(a, q0 + i * 0.45 - 0.024, b, q0 + i * 0.45 + 0.024, CEIL - 0.13, 0.16, i % 4 === 1 ? '#5a3d27|wood' : '#46301f|wood')
  for (const s of [14.5, 17.15]) { k.rect(s - 0.07, IN + 0.1, s + 0.07, BACK, CEIL - 0.03, 0.053, '#2a2b2d|steel'); k.box(s, 0.53, 0.03, 0.13, 0.13, CEIL - 0.06, '#191a1c|steel') }
  k.box(15.6, 5.1, CEIL - 0.16, 0.86, 0.86, 0.12, '#c9c7bf'); k.box(15.6, 5.1, CEIL - 0.165, 0.5, 0.5, 0.01, '#6f706d'); for (const [s, q] of [[12.4, 3], [13.8, 7.6], [15.9, 2.4], [12.4, 6], [9.2, 2.6], [8.6, 6.8], [9.9, 7.9], [2.2, 1.2], [5.6, 3.2]]) k.prop('spot', s, q, CEIL - 0.3, s, { solid: false })
}

// Five arches lit from below, wine along the top, a ladder at the street end; in front, a long timber-topped bar on a brass-ribbed front.
const ARCHES = [[0.98, 2.17, 'spirits'], [2.39, 3.55, 'glass'], [3.84, 4.6, 'taps'], [4.9, 6.08, 'glass'], [6.3, 7.47, 'spirits']]
function teddysBar(k) {
  const A = run([ARCH, BACK], [ARCH, 0.81]), L = A.L, top = 2.4, W = '#e6dcc6', open = ARCHES.map(([a, b]) => ({ a, b, sill: 0.95, head: 2.26, spring: 2.26 - (b - a) / 2 }))
  wall(k, A, { y0: 0, y1: top, t: 0.42, col: W, holes: open, ends: false }); level(k.to, [A.at(0, 0), A.at(0, -0.42), A.at(L, -0.42), A.at(L, 0)].reverse(), [], top, W); piece(k, A, L / 2, top, L, CEIL - top, -0.42, 0.04, '#cfc4ab')
  k.body(19.86, 5, 0, 0.9, 8.6, 0, 2.4); for (const c of k.caps) k.box(20.08, 5.1, 1.608, 0.46, 8.4, 0.02, '#4b4438', { bag: c, bare: true })
  for (const [i, h] of open.entries()) {
    const [a, b, kind] = ARCHES[i], m = (a + b) / 2, w = b - a; k.sign('', ...A.at(m, -0.405), 0.95, w, 1.33, 0, { rot: A.r, draw: (x, W_, H_) => smoky(x, W_, H_, i, kind === 'spirits'), px: 512, bright: kind === 'spirits' ? 1.25 : 0.85, rough: 0.35 })  // old mirror, in panes
    // light washing forward over the plaster from a strip at the back
    { const edge = outline(h).slice(1), P = [...edge, outline(h)[0]]; for (const j of range(7)) { const o0 = -0.4 + j * 0.055, f = (1 - j / 7) ** 1.7, c = `#${[0xff, 0xdc, 0xa2].map((v) => Math.round(v * (kind === 'spirits' ? 0.6 + 0.4 * f : 0.5 + 0.42 * f)).toString(16).padStart(2, '0')).join('')}|glow`; k.to.next(); for (let e = 0; e < P.length - 1; e++) { const p = P[e], q = P[e + 1], cx = m, cy = h.spring, pull = ([x, y]) => [x + Math.sign(cx - x) * Math.min(0.004, Math.abs(cx - x)), y > cy ? y - 0.004 : y]; const [a1, b1] = [pull(p), pull(q)]; k.to.quad([...A.at(a1[0], o0), a1[1]], [...A.at(b1[0], o0), b1[1]], [...A.at(b1[0], o0 + 0.055), b1[1]], [...A.at(a1[0], o0 + 0.055), a1[1]], c) } } }
    for (const j of range(3)) piece(k, A, a + (w * (j + 0.5)) / 3 + w / 6 - (j === 2 ? 0.004 : 0), 0.95, 0.012, 1.31, -0.398, 0.012, BRASS, { bare: true }); for (const y of [1.36, 1.8]) piece(k, A, m, y, w, 0.012, -0.398, 0.012, BRASS, { bare: true })
    if (kind === 'spirits') { for (const [j, d] of [-0.31, -0.19, -0.07].entries()) { const y = 1.12 - j * 0.055; piece(k, A, m, 0.95, w - 0.02, y - 0.95, d, 0.118, '#fff0cf', { bag: k.glow }); bottles(k, A.at(a + 0.04, d), A.at(b - 0.04, d), y, { seed: i + j * 3 + 1, gap: 0.088 }) } }
    else if (kind === 'glass') { bottles(k, A.at(a + 0.03, -0.24), A.at(b - 0.03, -0.24), 0.95, { wine: true, gap: 0.085 }); bottles(k, A.at(a + 0.05, -0.12), A.at(b - 0.05, -0.12), 0.95, { wine: true, gap: 0.09 }); for (const y of [1.36, 1.72]) { piece(k, A, m, y, w - 0.02, 0.01, -0.2, 0.3, '#cfe0e2', { bag: k.glass }); for (const e of [-0.28, 0, 0.28]) for (const d of [-0.28, -0.13]) k.prop('glasses', ...A.at(m + e, d), y + 0.012, A.r, { solid: false, s: 0.85 }) } }
    else { k.pole(...A.at(a + 0.12, -0.2), 1.42, ...A.at(b - 0.12, -0.2), 1.42, 0.022, BRASS); for (const j of range(5)) { const p = A.at(a + 0.16 + j * 0.11, -0.2); k.pole(...p, 1.42, ...A.at(a + 0.16 + j * 0.11, -0.13), 1.34, 0.009, BRASS); k.pole(...p, 1.44, ...p, 1.56, 0.011, '#1b1a19|glaze') } }
    piece(k, A, m, 0.945, w, 0.008, -0.2, 0.4, kind === 'spirits' ? '#fff0cf' : STEEL, kind === 'spirits' ? { bag: k.glow } : {})
  }
  bottles(k, A.at(0.06, -0.12), A.at(L - 0.15, -0.12), top, { wine: true, gap: 0.095 }); bottles(k, A.at(0.1, -0.26), A.at(L - 0.2, -0.26), top, { wine: true, gap: 0.1 }); piece(k, A, L / 2, CEIL - 0.1, L, 0.03, -0.05, 0.05, IRON); piece(k, A, L / 2, CEIL - 0.106, L, 0.006, -0.05, 0.03, '#ffdca4', { bag: k.glow })
  // the bench below: fridges and steel doors
  k.rect(18.78, 1.5, ARCH, 8.6, 0.08, 0.83, '#1a1b1c|steel'); k.rect(18.74, 1.45, ARCH, 8.62, 0.91, 0.035, STEEL); k.rect(18.86, 1.5, ARCH, 8.6, 0, 0.08, '#111'); for (const i of range(10)) { const q = 1.86 + i * 0.7, cold = i % 4 !== 2; k.rect(18.765, q - 0.31, 18.78, q + 0.31, 0.16, 0.68, cold ? '#ffe7bd' : STEEL, cold ? { bag: k.glow } : {}); if (cold) { for (const y of [0.18, 0.5]) for (const j of range(6)) k.prop(j % 2 ? 'wine_bottle' : 'tall_bottle', 18.735, q - 0.25 + j * 0.1, y, 0, { a: ['#d8a23e', '#4c8a6a'][i % 2], solid: false, s: 0.8 }); k.box(18.69, q, 0.15, 0.01, 0.62, 0.7, '#cfe0e2', { bag: k.glass }) } k.box(18.69, q + 0.34, 0.1, 0.03, 0.035, 0.78, IRON) }
  // the ladder on its rail
  { const q = 1.56, foot = 18.98, head = 19.36; for (const e of [-1, 1]) k.pole(foot, q + e * 0.2, 0.95, head, q + e * 0.2, 2.86, 0.02, '#3a2318|wood'); for (const i of range(7)) { const t = 0.08 + i * 0.14; k.pole(foot + (head - foot) * t, q - 0.2, 0.95 + 1.91 * t, foot + (head - foot) * t, q + 0.2, 0.95 + 1.91 * t, 0.014, '#3a2318|wood') } k.pole(19.38, 0.95, 2.5, 19.38, 9.1, 2.5, 0.012, IRON) }
  // the bar itself, rounded at both ends
  const snug = (out, q0, q1, back = 17.38) => { const s = 16.7 + out, r = 0.62 - out * 0.75, P = []; for (const i of range(8)) { const t = (i / 7) * (PI / 2); P.push([s + r - Math.sin(t) * r, q1 - out + -r * 0.7 + Math.cos(t) * r * 0.7]) } for (const i of range(8)) { const t = (i / 7) * (PI / 2); P.push([s + r - Math.cos(t) * r, q0 + out + r * 0.7 - Math.sin(t) * r * 0.7]) } return [...P, [back, q0 + out], [back, q1 - out]].reverse() }
  const Q0 = 1.2, Q1 = 7.96, lid = snug(0, Q0, Q1), front = snug(0.31, Q0, Q1); mass(k, lid, 1, 1.05, '#4d2d1c|wood'); mass(k, snug(0.025, Q0, Q1), 0.965, 1, '#3c2216|wood'); level(k.to, lid, [], 0.965, '#2e1a11|wood', true)
  mass(k, snug(0.36, Q0, Q1), 0, 0.1, '#131313|tile'); mass(k, front, 0.1, 0.965, '#8f8a74|steel'); mass(k, snug(0.3, Q0, Q1, 17.3), 0.1, 0.135, BRASS); k.body(17.2, (Q0 + Q1) / 2, 0, 0.6, Q1 - Q0 - 0.2, 0, 1.05); k.top(17, (Q0 + Q1) / 2, 1.05, PI / 2, Q1 - Q0 - 1, 0.5); k.tops.at(-1).bare = true
  k.rect(16.995, Q0 + 0.7, 17.004, Q1 - 0.7, 0.93, 0.03, '#ffe2ac', { bag: k.glow }); k.sign('', 16.997, (Q0 + Q1) / 2, 0.13, Q1 - Q0 - 1.3, 0.8, 0, { rot: -PI / 2, draw: underlit, px: 512, bright: 0.9, soft: true })
  for (const i of range(16)) { const q = 1.75 + i * 0.378; let was = [17, q, 0.13]; for (const p of [[17, q, 0.74], [16.985, q, 0.83], [16.93, q, 0.905], [16.84, q, 0.95], [16.76, q, 0.965]]) { k.pole(...was, ...p, 0.012, BRASS); was = p } }
  for (const i of range(8)) k.stool(16.42, 2.2 + i * 0.7 + (i > 3 ? 0.55 : 0), 0.03, '#8d8872', 0.68, PI / 2, 'stool_disc')
  k.use('order', 16.08, 4.95, 0.03, PI / 2); k.stand(17.95, 3.4, 0.03, -PI / 2, { use: 'shake', item: 'shaker' }); k.stand(17.95, 6.4, 0.03, -PI / 2, { use: 'shake', item: 'shaker' }); k.stand(18.2, 5, 0.03, -PI / 2, { use: 'pull', item: 'beer' })
  k.prop('till', 17.2, 1.95, 1.05, -PI / 2, { solid: false }); k.prop('till', 17.2, 4.95, 1.05, PI / 2, { solid: false }); for (const [m, q] of [['shaker', 3.6], ['tumblers', 2.8], ['glasses', 5.9], ['bucket', 6.7], ['posy', 7.4]]) k.prop(m, 17.18, q, 1.05, PI / 2, { solid: false }); for (const q of [3.1, 4.4, 6.2]) k.prop('candle', 16.86, q, 1.05, 0)
  for (const q of [2.45, 3.95, 5.6, 7.1]) k.hang('flare', 17.45, q, 2.04, 0.21, '#1d1b19|steel', CEIL - 2.2)
}

// high tables with chevron tops on crossed legs, over worn rugs
function high(k, s, q, w, L, along, seats, col = '#8a5a34|chevron') {
  const h = 1.05, r = along ? PI / 2 : 0, at = (a, b) => (along ? [s - b, q + a] : [s + a, q + b]); k.box(s, q, h - 0.045, L, w, 0.045, col, { r }); k.box(s, q, h - 0.12, L - 0.3, w - 0.25, 0.075, WALNUT, { r }); k.top(s, q, h, r, L, w); k.body(s, q, r, L * 0.95, w * 0.9, 0, h - 0.05)
  if (L > 1.3) for (const e of [-1, 1]) { for (const f of [-1, 1]) k.pole(...at(e * (L / 2 - 0.34), f * w * 0.36), 0.03, ...at(e * (L / 2 - 0.34), -f * w * 0.2), h - 0.1, 0.036, WALNUT); k.pole(...at(e * (L / 2 - 0.34), -w * 0.3), 0.33, ...at(e * (L / 2 - 0.34), w * 0.3), 0.33, 0.026, WALNUT) } else k.prop('pedestal', s, q, 0.03, 0, { s: [0.8, h - 0.08, 0.8], a: '#7d6238|brass' })
  if (L > 1.3) k.pole(...at(-L / 2 + 0.34, 0), 0.33, ...at(L / 2 - 0.34, 0), 0.33, 0.026, WALNUT); const n = seats; for (const e of [-1, 1]) for (const i of range(n)) { const a = ((i + 0.5) / n - 0.5) * (L - 0.1), [u, v] = at(a, e * (w / 2 + 0.17)); k.stool(u, v, 0.03, '#39452f', 0.68, r + (e > 0 ? 0 : PI)) }
}
const rug = (k, s, q, w, d, col = '#5d7078') => k.rect(s - w / 2, q - d / 2, s + w / 2, q + d / 2, 0.03, 0.012, `${col}|persian`)
function barTables(k) {
  rug(k, 13.75, 6.55, 4.3, 3.3); rug(k, 14.1, 2.55, 4, 2.7, '#6f7f80'); high(k, 12.75, 6.75, 0.78, 2.1, true, 4); high(k, 14.65, 6.75, 0.78, 2.1, true, 4); for (const [s, q] of [[12.6, 3.95], [14.9, 3.75], [12.7, 1.9], [15.3, 1.85]]) high(k, s, q, 0.78, 0.78, true, 1, '#7a4a2c|wood')
  // glasses on a wire trolley between the windows
  for (const y of [0.1, 0.9]) k.rect(16.45, 0.38, 17.02, 0.72, y, 0.025, IRON); for (const s of [16.47, 17]) for (const q of [0.4, 0.7]) k.pole(s, q, 0.03, s, q, 1, 0.009, IRON); for (const i of range(9)) k.pole(16.47 + i * 0.066, 0.71, 0.12, 16.47 + i * 0.066, 0.71, 0.9, 0.004, IRON); k.prop('tumblers', 16.85, 0.55, 0.925, 0); k.prop('tumblers', 16.85, 0.55, 1.1, 0.1); k.box(16.6, 0.55, 0.925, 0.24, 0.24, 0.12, '#7d4527|wood')
  { const { R, H } = face(0, holes(0, true, FLOOR + 0.06)), x = (s) => 19.06 - s; for (const h of H.filter((h) => h.b < 6.5)) { trim(k, R, h, BLACK, 0.13, 0.05); blind(k, R, h) } picture(k, R, x(16.87), 1.35, 0.5, 0.68, glassful); for (const s of [16.87, 14.9]) vent(k, R, x(s), 2.6); band(k, R, 0.03, 0.17, 0.03, BLACK, [], { x1: 7.9 }); const E = [[0.17, 0.05], [0.5, -0.06], [0.9, 0.07], [1.3, -0.04], [1.7, 0.1], [2.1, -0.05], [2.5, 0.06], [CEIL, -0.02]]; sheet(k.to, R, [...E.map(([y, o]) => [x(15.02) + o, y]), [x(LINE.s1), CEIL], [x(LINE.s1), 0.17]].reverse(), H.filter((h) => h.a > x(15.02) && h.b < 7.9).map((h) => [[h.a, h.sill], [h.b, h.sill], [h.b, h.head], [h.a, h.head]]), 0.012, BRICK) }
}

// behind the two windows further down the street: a buttoned bench, velvet chairs round green marble, and a gas fire under a steel hood
function lounge(k) {
  const { R, H } = face(0, holes(0, true, FLOOR + 0.06)), x = (s) => 19.06 - s, V = '#a32800'
  rug(k, 8.75, 2.5, 3.7, 2.7, '#7a5a48'); bank(k, 6.75, 10.7, 0.78, TAN, -1, 'chester', 0.03); for (const h of H.filter((h) => h.a > 8.5 && h.b < 12.5)) { trim(k, R, h, BLACK, 0.13, 0.05); piece(k, R, (h.a + h.b) / 2, h.head - 0.2, h.b - h.a - 0.03, 0.18, -0.05, 0.06, '#6a3a22|wood') }
  picture(k, R, x(8.53), 1.4, 0.4, 0.56, glassful); picture(k, R, x(10.45), 1.38, 0.48, 0.66, shoes); piece(k, R, x(8.6), 1.02, 4.4, 0.04, 0.02, 0.04, WALNUT)
  for (const [s, q, turns] of [[7.35, 1.58, [1.25]], [8.75, 1.6, [1.75]], [10.1, 1.58, [1.4]], [8.1, 3.75, [0.2, 2.2, 4.5]], [9.85, 3.6, [0.7, 3.5]]]) { marble(k, s, q, 0.34, 0.6, OLIVE); for (const t of turns) { const u = s + Math.cos(t) * 0.8, v = q + Math.sin(t) * 0.8; k.seat(u, v, 0.03, t - PI / 2, 0.44, 'sit', 0.33, 0.16); k.prop('arm_curl', u, v, 0.03, t - PI / 2, { a: `${V}|velvet` }) } }
  // the fire: a black steel box and a tapering hood, its flue going up through the roof
  const F = run([6.4, IN], [6.4, 9.6]), f = 2.76, w = 1.02, d = 0.56; F.at(0); piece(k, F, f, 0.03, w, 1.2, d / 2, d, '#1c1b1b|steel'); piece(k, F, f, 0.4, w - 0.2, 0.6, d + 0.004, 0.012, '#0d0c0c'); surround(k.to, F, { a: f - w / 2 + 0.08, b: f + w / 2 - 0.08, sill: 0.38, head: 1.04 }, 0.05, d + 0.075, d, '#232222|steel', 0.0); k.prop('flames', ...F.at(f, d + 0.035), 0.43, F.r, { solid: false, s: [0.8, 1, 0.55] }); for (const [o, n] of [[0.02, 1], [0.045, 2], [0.066, 3]]) k.sign('', ...F.at(f + (n - 2) * 0.03, d + o), 0.43, w - 0.24, 0.46, 0, { rot: F.r, draw: (x, W_, H_) => blaze(x, W_, H_, n), px: 512, bright: 2.6, soft: true }); piece(k, F, f, 1.23, w + 0.06, 0.05, d / 2 + 0.01, d + 0.05, '#232222|steel'); piece(k, F, f, 0.27, w - 0.16, 0.07, d + 0.003, 0.01, '#2c2b2a|steel')
  { const y0 = 1.28, y1 = 2.08, a = [[f - w / 2, 0], [f + w / 2, 0], [f + w / 2, d], [f - w / 2, d]], b = [[f - 0.12, 0.14], [f + 0.12, 0.14], [f + 0.12, 0.38], [f - 0.12, 0.38]], P = (p, y) => [...F.at(...p), y]; k.to.next(); a.forEach((p, i) => { const j = (i + 1) % 4; k.to.quad(P(p, y0), P(a[j], y0), P(b[j], y1), P(b[i], y1), '#2c2521|steel') }); k.cyl(...F.at(f, 0.26), y1, 0.1, CEIL - y1, STEEL); k.cyl(...F.at(f, 0.26), y1 - 0.03, 0.115, 0.1, '#1c1b1b|steel') }
  sheet(k.to, F, [[1.95, 0], [3.9, 0], [3.92, 0.6], [3.86, 1.2], [3.9, 2], [3.84, CEIL], [1.95, CEIL], [2.03, 2.5], [1.93, 2.1], [2.05, 1.6], [1.94, 1.1], [2, 0.5]], [], 0.01, BRICK); picture(k, F, 1.35, 1.35, 0.62, 0.92, sketch, '#8a5f30|brass', { wide: 0.045 }); for (const e of [0.03, 1.93]) piece(k, F, e + 0.03, 0.03, 0.05, CEIL, 0.014, 0.03, '#5e3320|wood')
  k.body(6.7, IN + f, 0, 0.7, 1.1, 0, 1.6); k.prop('floor_lamp', 10.45, 4.75, 0.03, 0); picture(k, run([LINE.s0, 1.9], [LINE.s0, IN]), 0.62, 1.45, 0.42, 0.56, crest, '#8a5f30|brass')
  k.plant('fern', 6.85, 3.95, 0.4, 0.45); k.prop('planter', 6.85, 3.95, 0.03, 0, { s: 0.9, a: '#3a3a3c' })
}

// and behind that, green velvet chairs at cream marble, along a wall of concrete sheets
function dining(k) {
  pier(k, 6.4, 5.95, 7.55, BACK, CEIL, '#8a8579|concrete'); const F = run([7.55, 5.95], [7.55, BACK]); for (const x of [1.12, 2.24]) piece(k, F, x, 0.03, 0.008, CEIL, 0.001, 0.004, '#3c3a35', { bare: true }); for (const y of [1.5]) piece(k, F, F.L / 2, y, F.L, 0.008, 0.001, 0.004, '#3c3a35', { bare: true })
  rug(k, 9.15, 7, 2.9, 3.3, '#7f6a5a'); bank(k, 7.62, 10.8, BACK - 0.37, TAN, 1, 'chester', 0.03); const R = run([6.4, BACK], [20.31, BACK]); picture(k, R, 10.35 - 6.4, 1.35, 0.52, 0.72, portraitRed, '#8a6a4a|wood', { wide: 0.05 }); band(k, R, 1.02, 1.06, 0.045, WALNUT, [], { x0: 7.6 - 6.4, x1: 10.8 - 6.4 })
  const T = (s, q, sides) => { k.box(s, q, 0.72, 0.68, 0.68, 0.03, '#e8dfc9|marble'); k.cyl(s, q, 0.03, 0.2, 0.02, BRASS); k.cyl(s, q, 0.03, 0.035, 0.69, BRASS); k.top(s, q, 0.75, 0, 0.68, 0.68); k.body(s, q, 0, 0.6, 0.6, 0, 0.72); for (const a of sides) k.chair(s - Math.sin(a) * 0.52, q + Math.cos(a) * 0.52, 0.03, a, '#15493c', 'chair_hoop') }
  k.legs = undefined; for (const s of [8.2, 9.25, 10.3]) T(s, 8.33, [PI]); T(8.55, 6.35, [0, PI, PI / 2, -PI / 2]); T(10, 6.35, [0, PI, PI / 2, -PI / 2]); k.legs = '#3a241a'
  for (const [s, q] of [[8.7, 6.35], [10, 6.35], [8.7, 8.2], [10, 8.2]]) k.hang('flare', s, q, 2.05, 0.16, '#1d1b19|steel', CEIL - 2.2)
}

// the little room at the far corner: whitewashed brick, a ledge at each window
function corner(k, open) {
  const LEDGE = '#4a2f22|wood', A = face(9, open[9]), B = face(8, open[8]); for (const f of [A, B]) for (const h of f.H) trim(k, f.R, h, '#23272a|wood', h.kind === 'wide' ? 0.12 : 0.14, 0.05)
  k.rect(-2.95, 1.27, 0.2, 1.6, 0.97, 0.045, LEDGE); k.rect(-3.01, 1.27, -2.68, 5.95, 0.97, 0.045, LEDGE); for (const s of [-2.2, -1.2, -0.2]) k.box(s, 1.42, 0.75, 0.025, 0.24, 0.22, IRON); for (const q of [2.2, 3.4, 4.6, 5.7]) k.box(-2.88, q, 0.75, 0.24, 0.025, 0.22, IRON)
  k.top(-1.3, 1.44, 1.015, 0, 2.6, 0.32); k.top(-2.84, 3.8, 1.015, PI / 2, 3.9, 0.32); for (const s of [-1.9, -1.2, -0.5]) k.stool(s, 1.88, 0.03, '#b98a55', 0.62, 0, 'stool_board'); for (const q of [2.35, 3.05, 3.75, 4.45, 5.15]) k.stool(-2.4, q, 0.03, '#b98a55', 0.62, -PI / 2, 'stool_board')
  round(k, -0.7, 4.4, 0.36, 1.04, '#8a5a34', { y: 0.03 }); for (const t of [0.6, 2.7, 4.8]) k.stool(-0.7 + Math.cos(t) * 0.6, 4.4 + Math.sin(t) * 0.6, 0.03, '#b98a55', 0.62, t - PI / 2, 'stool_board')
  // scraps of old dark plaster
  const scrap = (R, P, col = '#43231f') => sheet(k.to, R, torn(P), [], 0.008, col), bL = B.R.L, aL = A.R.L; scrap(A.R, [[aL - 0.36, 1.03], [aL - 0.02, 1.03], [aL - 0.02, 2.62], [aL - 0.14, 2.5], [aL - 0.2, 1.95], [aL - 0.34, 1.5]]); scrap(B.R, [[0.02, 1.03], [0.1, 1.03], [0.16, 1.7], [0.1, 2.3], [0.02, 2.5]]); scrap(B.R, [[0.02, 0.12], [0.5, 0.2], [1.25, 0.16], [1.62, 0.34], [1.3, 0.5], [0.72, 0.52], [0.3, 0.72], [0.02, 0.9]]); scrap(B.R, [[bL - 0.9, 0.05], [bL - 0.2, 0.05], [bL - 0.24, 0.32], [bL - 0.7, 0.26]]); scrap(A.R, [[0.5, 2.2], [0.8, 2.12], [0.95, 2.6], [0.62, 2.74]], '#b9a98f')
  lights(k, [[-2.9, 1.4, 2.75], [-1.2, 3.8, 2.6], [0.2, 6, 2.75]], 0.5, 0.035); lights(k, [[-2.9, 6, 2.75], [-1.2, 3.8, 2.65], [0.2, 1.4, 2.75]], 0.5, 0.035)
}

// down the stairwell: the hall below, and the thickness of the floor round its edge
function well(k) {
  // The public bar draws the same hall. Both can be on show at once, so this one is a little smaller all round and its floor and stairs a little lower.
  const y = -FLOOR, { s0, s2, q0, q2 } = STAIR, W = '#d9d2c0', E = 0.016, n = k.to.p.length; hall(k, y); stairs(k, y); for (let i = n; i < k.to.p.length; i += 3) { k.to.p[i] += 0.008; k.to.p[i + 1] -= E }
  for (const q of [[0.2, 5 - 0.03, 6.1, 5.12], [0.2, 0.35, 0.34 + E, 5], [6.02 - E, 0.35, 6.14, 5]]) k.rect(...q, y, FLOOR - 0.35, W)
  // its street side has the same openings as the front of the building
  wall(k, run([0.2, 0.2], [6.1, 0.2]), { y0: y, y1: -0.35, t: 0.138, col: W, holes: OPEN[0].filter((h) => !upper(h) && h.a < 6).map(snug).map((h) => ({ ...h, a: h.a - 0.206, b: h.b - 0.194, sill: h.sill - FLOOR - 0.066, head: h.head - FLOOR - 0.054, ...(h.spring && { spring: h.spring - FLOOR - 0.06 }) })), ends: false })
  for (const q of [[s0 - 0.06, q0 - 0.06, s2 + 0.06, q0], [s0 - 0.06, q2, s2 + 0.06, q2 + 0.06], [s0 - 0.06, q0, s0, q2], [s2, q0, s2 + 0.06, q2]]) k.rect(...q, -0.36, 0.335, '#cfc7b4')
}

// the top of the stairs, where the name is in lights
function landing(k) {
  const { s0, s2, q0, q1, q2 } = STAIR; k.rail([[s0, q1], [s0, q2], [s2, q2], [s2, q0], [s0, q0]], 0.03, 0.98, IRON, { gap: 0.13, top: WALNUT }); k.body((s0 + s2) / 2, (q0 + q2) / 2, 0, s2 - s0, q2 - q0, 0, 1)
  const X = run([6.1, 9.6], [6.1, IN]), x = (q) => 9.6 - q; k.sign('', ...X.at(x(1.75), 0.03), 1.62, 1.75, 0.66, 0, { draw: neon, rot: X.r, bright: 2.2 }); k.sign('bar, cocktails, food & tunes', ...X.at(x(1.6), 0.03), 1.44, 1.15, 0.15, 0, { ink: '#ffc63e', font: '500 90px Brush Script MT, Snell Roundhand, cursive', rot: X.r, bright: 1.9 })
  k.rect(5.68, 0.85, 6.08, 2.65, 0.03, 0.82, '#1f1a17|wood'); k.rect(5.64, 0.81, 6.09, 2.69, 0.85, 0.035, '#1f1a17|wood'); k.prop('arrangement', 5.8, 2.38, 0.885, 0, { solid: false, s: 0.6 }); for (const [q, h] of [[1.1, 3], [1.2, 4.2], [1.28, 2.4], [1.36, 3.3]]) k.prop('candle', 5.86 + (q - 1.2) * 0.5, q, 0.885, 0, { s: [1.7, h, 1.7], solid: false })
  { const { R, H } = face(0, holes(0, true, FLOOR + 0.06)); for (const h of H.filter((h) => h.a > 13)) trim(k, R, h, BLACK, 0.12, 0.045) }
  for (const [s, q, r] of [[2.2, 1.15, 0.5 + PI], [3.6, 1.1, PI - 0.4]]) { k.seat(s, q, 0.03, r, 0.44, 'sit', 0.33, 0.16); k.prop('arm_tub', s, q, 0.03, r, { a: '#1d5a56|velvet', b: '#3a241a' }) } marble(k, 2.9, 1.25, 0.24, 0.55, OLIVE)
}

// toilets and a kitchen, guessed: nobody has photographed them
function service(k) {
  const W = '#dfe1de', Y = CEIL; pier(k, -0.16, 6.09, 6.1, 6.21, Y, '#33312f'); for (const s of [1.4, 4.5]) { k.rect(s - 0.42, 6.05, s + 0.42, 6.09, 0.03, 2.05, '#5e3320|wood'); k.sign(s < 3 ? 'W' : 'M', s, 6.045, 1.5, 0.16, 0.16, 0, { ink: '#d9b45c', rot: 0, font: '600 80px Georgia, serif' }) }
  pier(k, 2.94, 6.21, 3.06, 9.71, Y, W); for (const [a, b] of [[-0.16, 2.94], [3.06, 6.1]]) { for (const i of range(2)) k.rect(a + ((b - a) * (i + 1)) / 3 - 0.02, 8.3, a + ((b - a) * (i + 1)) / 3 + 0.02, 9.71, 0.15, 1.9, '#3a4a46'); for (const i of range(3)) { const m = a + ((b - a) * (i + 0.5)) / 3; k.rect(m - 0.38, 8.28, m + 0.38, 8.32, 0.15, 1.9, '#3a4a46'); k.box(m, 9.55, 0.03, 0.4, 0.2, 0.75, '#f3f2ee|glaze'); k.cyl(m, 9.25, 0.03, 0.15, 0.36, '#f3f2ee|glaze', { r2: 0.19 }) } k.rect(a + 0.1, 6.23, a + 1.5, 6.7, 0.78, 0.05, '#2b2c2d|marble'); for (const e of [0.45, 1.15]) k.prop('sink', a + e, 6.5, 0.83, PI, { solid: false }) }
  stoves(k, 14, 19.6, 12.2); k.rect(14.2, 9.75, 18, 10.35, 0.1, 0.78, STEEL); k.rect(14.15, 9.72, 18.05, 10.4, 0.88, 0.04, STEEL); for (const [m, s] of [['plates', 14.6], ['plates', 15.2], ['bowl', 15.9], ['pot', 16.6], ['pan', 17.3]]) k.prop(m, s, 10.05, 0.92, 0.3)
}

// ---- pictures and boards, all painted here
const fill = (x, w, h, c) => { x.fillStyle = c; x.fillRect(0, 0, w, h) }, blob = (x, u, v, a, b, c, t = 0) => { x.fillStyle = c; x.beginPath(); x.ellipse(u, v, a, b, t, 0, 6.3); x.fill() }
const words = (x, t, u, v, size, c, font = 'Arial Black, Arial, sans-serif', most) => { x.fillStyle = c; x.font = `900 ${Math.round(size)}px ${font}`; x.textAlign = 'center'; x.textBaseline = 'middle'; x.fillText(t, u, v, most) }
const speckle = (x, w, h, c, n, r) => { let s = 9; const f = () => (s = (s * 16807) % 2147483647) / 2147483647; x.fillStyle = c; x.globalAlpha = 0.16; for (let i = 0; i < n; i++) { x.beginPath(); x.arc(f() * w, f() * h, r * f() * w, 0, 6.3); x.fill() } x.globalAlpha = 1 }
const CHALK = 'Chalkboard SE, Comic Sans MS, sans-serif'
function dandy(x, w, h) {  // the house cockatoo in a smoking jacket
  const g = x.createRadialGradient(w * 0.4, h * 0.4, 0, w * 0.5, h * 0.5, h * 0.75); g.addColorStop(0, '#3f5a3c'); g.addColorStop(0.5, '#1f2a22'); g.addColorStop(1, '#0d100e'); x.fillStyle = g; x.fillRect(0, 0, w, h); speckle(x, w, h, '#8fa06a', 130, 0.05)
  x.fillStyle = '#28304f'; x.beginPath(); x.moveTo(w * 0.02, h); x.bezierCurveTo(w * 0.06, h * 0.7, w * 0.26, h * 0.6, w * 0.42, h * 0.58); x.lineTo(w * 0.62, h * 0.58); x.bezierCurveTo(w * 0.82, h * 0.62, w * 0.96, h * 0.74, w * 0.98, h); x.fill(); cockatoo(x, w * 0.5, h * 0.42, h * 0.62)
  for (const s of [-1, 1]) { x.fillStyle = '#7a1f2a'; x.beginPath(); x.moveTo(w * 0.5, h * 0.99); x.lineTo(w * (0.5 + s * 0.2), h * 0.6); x.lineTo(w * (0.5 + s * 0.34), h * 0.72); x.closePath(); x.fill() } x.fillStyle = '#e9e2cf'; x.beginPath(); x.moveTo(w * 0.36, h * 0.63); x.lineTo(w * 0.5, h * 0.94); x.lineTo(w * 0.64, h * 0.63); x.fill(); for (const s of [-1, 1]) { x.fillStyle = '#c9a03c'; x.beginPath(); x.moveTo(w * 0.5, h * 0.7); x.lineTo(w * (0.5 + s * 0.11), h * 0.66); x.lineTo(w * (0.5 + s * 0.11), h * 0.75); x.fill() }
}
function glassful(x, w, h) { fill(x, w, h, '#1c1412'); const g = x.createRadialGradient(w / 2, h * 0.5, 0, w / 2, h * 0.5, w * 0.7); g.addColorStop(0, '#7a2a1c'); g.addColorStop(1, 'rgba(28,20,18,0)'); x.fillStyle = g; x.fillRect(0, 0, w, h); fill2(x, 0, h * 0.72, w, h * 0.28, '#8d2f1e'); x.fillStyle = 'rgba(235,225,205,.28)'; x.fillRect(w * 0.3, h * 0.38, w * 0.4, h * 0.38); x.fillStyle = '#d2541f'; x.fillRect(w * 0.32, h * 0.5, w * 0.36, h * 0.245); for (const [a, b, c] of [[0.38, 0.52, '#f2a45a'], [0.53, 0.56, '#f7c98a'], [0.44, 0.63, '#ee8a3c']]) { x.save(); x.translate(w * a, h * b); x.rotate(a * 2); x.fillStyle = c; x.fillRect(0, 0, w * 0.1, w * 0.1); x.restore() } x.strokeStyle = '#f0e6d2'; x.lineWidth = w * 0.012; x.strokeRect(w * 0.3, h * 0.38, w * 0.4, h * 0.38); blob(x, w * 0.67, h * 0.38, w * 0.09, w * 0.05, '#e8862e', -0.6) }
const fill2 = (x, u, v, w, h, c) => { x.fillStyle = c; x.fillRect(u, v, w, h) }
function shoes(x, w, h) { fill(x, w, h, '#241018'); speckle(x, w, h, '#a5324a', 60, 0.12); for (const [s, t] of [[-1, -0.25], [1, 0.12]]) { x.save(); x.translate(w * (0.5 + s * 0.16), h * 0.52); x.rotate(t); x.fillStyle = '#c23a2e'; x.beginPath(); x.moveTo(-w * 0.2, h * 0.16); x.quadraticCurveTo(-w * 0.02, h * 0.1, w * 0.05, -h * 0.05); x.quadraticCurveTo(w * 0.13, -h * 0.1, w * 0.17, -h * 0.02); x.quadraticCurveTo(w * 0.1, h * 0.08, w * 0.02, h * 0.17); x.closePath(); x.fill(); x.strokeStyle = '#2a0c0a'; x.lineWidth = w * 0.03; x.beginPath(); x.moveTo(w * 0.15, 0); x.lineTo(w * 0.17, h * 0.17); x.stroke(); x.restore() } x.globalAlpha = 0.5; blob(x, w * 0.5, h * 0.76, w * 0.36, h * 0.03, '#000'); x.globalAlpha = 1 }
function sketch(x, w, h) { fill(x, w, h, '#efe8d8'); x.strokeStyle = '#2b2724'; x.lineCap = 'round'; x.lineWidth = w * 0.012; x.beginPath(); x.moveTo(w * 0.62, h * 0.2); x.bezierCurveTo(w * 0.3, h * 0.12, w * 0.24, h * 0.42, w * 0.44, h * 0.46); x.bezierCurveTo(w * 0.2, h * 0.56, w * 0.22, h * 0.82, w * 0.5, h * 0.84); x.bezierCurveTo(w * 0.8, h * 0.84, w * 0.82, h * 0.58, w * 0.56, h * 0.48); x.bezierCurveTo(w * 0.76, h * 0.4, w * 0.74, h * 0.2, w * 0.56, h * 0.19); x.stroke(); x.beginPath(); x.arc(w * 0.46, h * 0.28, w * 0.012, 0, 6.3); x.stroke(); x.beginPath(); x.moveTo(w * 0.4, h * 0.6); x.bezierCurveTo(w * 0.5, h * 0.7, w * 0.62, h * 0.66, w * 0.68, h * 0.56); x.stroke() }
function portraitRed(x, w, h) { fill(x, w, h, '#a81f25'); x.fillStyle = '#e8dfca'; x.fillRect(w * 0.2, h * 0.17, w * 0.6, h * 0.62); x.fillStyle = '#5a5650'; x.fillRect(w * 0.23, h * 0.19, w * 0.54, h * 0.58); x.save(); x.beginPath(); x.rect(w * 0.23, h * 0.19, w * 0.54, h * 0.58); x.clip(); cockatoo(x, w * 0.5, h * 0.56, h * 0.5); x.restore(); words(x, 'EST. ENMORE', w / 2, h * 0.88, h * 0.055, '#e8dfca', 'Georgia, serif') }
function crest(x, w, h) { fill(x, w, h, '#14233f'); x.strokeStyle = '#d9b45c'; x.lineWidth = w * 0.025; x.strokeRect(w * 0.07, h * 0.05, w * 0.86, h * 0.9); blob(x, w / 2, h * 0.42, w * 0.3, w * 0.3, '#d9b45c'); blob(x, w / 2, h * 0.42, w * 0.26, w * 0.26, '#14233f'); words(x, 'W', w / 2, h * 0.43, w * 0.34, '#d9b45c', 'Georgia, serif'); words(x, 'DARTS NIGHT', w / 2, h * 0.76, w * 0.11, '#f0e6d2'); words(x, 'EVERY TUESDAY', w / 2, h * 0.85, w * 0.075, '#d9b45c') }
function track(x, w, h) { fill(x, w, h, '#c9bda0'); fill2(x, 0, h * 0.55, w, h * 0.45, '#8d8468'); fill2(x, w * 0.12, h * 0.34, w * 0.76, h * 0.34, '#6d6449'); fill2(x, w * 0.1, h * 0.29, w * 0.8, h * 0.06, '#5a523c'); for (let i = 0; i < 9; i++) fill2(x, w * (0.15 + i * 0.08), h * 0.38, w * 0.055, h * 0.14, '#ded3b8'); for (const a of [0.24, 0.32, 0.68, 0.76]) blob(x, w * a, h * 0.7, w * 0.03, w * 0.03, '#3a3428'); fill2(x, 0, h * 0.75, w, h * 0.012, '#4a4434'); words(x, 'ENMORE BY TRAM', w / 2, h * 0.9, h * 0.075, '#3a3428', 'Georgia, serif') }
// the edge of old plaster: a rough outline, broken up finer and finer
function torn(P) { let s = 7; const f = () => (s = (s * 16807) % 2147483647) / 2147483647 - 0.5; for (const j of range(3)) P = P.flatMap((p, i) => { const q = P[(i + 1) % P.length], dx = q[0] - p[0], dy = q[1] - p[1], o = f() * [0.3, 0.34, 0.4][j]; return [p, [(p[0] + q[0]) / 2 - dy * o, (p[1] + q[1]) / 2 + dx * o]] }); return P }
// mirror gone smoky with age, lit from below
function smoky(x, w, h, n, bright) {
  let s = 11 + n * 97; const f = () => (s = (s * 16807) % 2147483647) / 2147483647, g = x.createLinearGradient(0, h, 0, 0); for (const [t, c] of bright ? [[0, '#fff0c8'], [0.34, '#f3cd8c'], [0.7, '#b98a4e'], [1, '#7d5a30']] : [[0, '#d9b67a'], [0.4, '#b48b52'], [0.75, '#7f6038'], [1, '#574026']]) g.addColorStop(t, c); x.fillStyle = g; x.fillRect(0, 0, w, h)
  // what it reflects: the dark of the ceiling and its rafters, more towards the top
  x.globalAlpha = 0.5; for (const i of range(5)) { x.fillStyle = '#1d140c'; const y = h * (0.02 + i * 0.075); x.fillRect(0, y, w, h * 0.035) } x.globalAlpha = 1
  for (const [m, a, c] of [[70, 0.1, '#2a1c10'], [90, 0.09, '#f4e3b8'], [260, 0.16, '#1c130b']]) for (const i of range(m)) { const u = f() * w, v = f() * h, r = (m > 200 ? 0.006 : 0.05) * w * (0.4 + f() * 1.6), q = x.createRadialGradient(u, v, 0, u, v, r); q.addColorStop(0, c); q.addColorStop(1, c + '00'); x.globalAlpha = a * (0.5 + f()); x.fillStyle = q; x.beginPath(); x.ellipse(u, v, r, r * (0.5 + f()), f() * 3, 0, 6.3); x.fill() } x.globalAlpha = 1
}
// light falling down the front of the bar from under its top
function underlit(x, w, h) { const g = x.createLinearGradient(0, 0, 0, h); for (const [t, a] of [[0, 0.95], [0.1, 0.72], [0.3, 0.4], [0.62, 0.15], [1, 0]]) g.addColorStop(t, `rgba(255,214,150,${a})`); x.fillStyle = g; x.fillRect(0, 0, w, h); x.globalCompositeOperation = 'destination-in'; const e = x.createLinearGradient(0, 0, w, 0); for (const [t, a] of [[0, 0], [0.05, 1], [0.95, 1], [1, 0]]) e.addColorStop(t, `rgba(0,0,0,${a})`); x.fillStyle = e; x.fillRect(0, 0, w, h); x.globalCompositeOperation = 'source-over' }
// flames, soft all round: every tongue is laid down a few times over, narrower and hotter each time
function blaze(x, w, h, n) {
  let s = 31 * n; const f = () => (s = (s * 16807) % 2147483647) / 2147483647; x.globalCompositeOperation = 'lighter'
  const tongue = (u, wide, tall, lean, c, a) => { const g = x.createLinearGradient(0, h, 0, h - tall); g.addColorStop(0, `rgba(${c},0)`); g.addColorStop(0.12, `rgba(${c},${a})`); g.addColorStop(0.55, `rgba(${c},${a * 0.75})`); g.addColorStop(1, `rgba(${c},0)`); x.fillStyle = g; x.beginPath(); x.moveTo(u - wide, h); x.bezierCurveTo(u - wide * 1.5, h - tall * 0.34, u - wide * 0.1 + lean * 0.3, h - tall * 0.55, u + lean, h - tall); x.bezierCurveTo(u + wide * 0.5 + lean * 0.5, h - tall * 0.6, u + wide * 1.5, h - tall * 0.3, u + wide, h); x.fill() }
  for (const i of range(9)) { const u = w * (0.1 + 0.8 * ((i + 0.5 + (f() - 0.5) * 0.7) / 9)), mid = 1 - Math.abs(u / w - 0.5) * 1.1, tall = h * (0.42 + f() * 0.5) * mid, wide = w * (0.028 + f() * 0.022), lean = (f() - 0.5) * w * 0.09; for (const [k, c, a] of [[1.7, '255,70,10', 0.09], [1.35, '255,96,18', 0.14], [1, '255,132,30', 0.28], [0.66, '255,182,70', 0.4], [0.36, '255,232,160', 0.55]]) tongue(u, wide * k, tall * (0.55 + 0.45 * Math.min(1, k)), lean * k, c, a) }
  for (const i of range(13)) tongue(w * (0.08 + 0.84 * (i / 12)), w * 0.024, h * (0.14 + f() * 0.07), 0, '60,110,255', 0.16)
  x.globalCompositeOperation = 'source-over'
}
// the name in one unbroken tube of light, letter by letter: each a list of strokes in a box a metre high
const TUBE = [[[[0, 0.12], [0.25, 0.02], [0.85, 0.05], [1, 0]], [[0.52, 0.05], [0.42, 0.5], [0.3, 0.98]]], [[[0.62, 0.1], [0.3, 0.12], [0.22, 0.45], [0.06, 0.95], [0.5, 0.96]], [[0.2, 0.5], [0.52, 0.47]]], [[[0.3, 0.1], [0.05, 0.96], [0.45, 0.94], [0.72, 0.5], [0.6, 0.14], [0.12, 0.08]]], [[[0.3, 0.1], [0.05, 0.96], [0.45, 0.94], [0.72, 0.5], [0.6, 0.14], [0.12, 0.08]]], [[[0.08, 0.08], [0.16, 0.42], [0.4, 0.5], [0.66, 0.06]], [[0.6, 0.18], [0.4, 0.7], [0.12, 1.25]]], [[[0.72, 0.12], [0.4, 0.04], [0.2, 0.3], [0.5, 0.52], [0.52, 0.84], [0.06, 0.92]]]]
function neon(x, w, h) {
  const H = h * 0.62, step = [0, 0.84, 1.42, 2.14, 2.86, 3.42], W = w / 4.4; x.lineCap = x.lineJoin = 'round'
  for (const [wide, col] of [[0.05, '#f0a92c'], [0.03, '#fff0b8']]) { x.lineWidth = h * wide; x.strokeStyle = col; TUBE.forEach((L, i) => { for (const P of L) { const at = ([a, b]) => [w * 0.05 + (step[i] + a * 0.86) * W, h * 0.1 + b * H]; x.beginPath(); x.moveTo(...at(P[0])); for (let j = 1; j < P.length - 1; j++) { const p = at(P[j]), q = at(P[j + 1]), end = j === P.length - 2; x.quadraticCurveTo(...p, ...(end ? q : [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2])) } if (P.length === 2) x.lineTo(...at(P[1])); x.stroke() } }) }
}
function gig(x, w, h) { fill(x, w, h, '#f2c230'); x.fillStyle = '#4a2a7c'; for (let i = 0; i < 7; i++) { x.save(); x.translate(w * 0.6, h * 0.42); x.rotate(i * 0.9); x.beginPath(); x.ellipse(w * 0.16, 0, w * 0.27, h * 0.07, 0, 0, 6.3); x.fill(); x.restore() } x.save(); x.translate(w * 0.115, h * 0.5); x.rotate(-PI / 2); words(x, 'LIVE AT THE', 0, 0, w * 0.15, '#4a2a7c', undefined, h * 0.8); x.restore(); words(x, 'WAZZA', w * 0.6, h * 0.28, w * 0.24, '#fff6dc', undefined, w * 0.7); fill2(x, w * 0.24, h * 0.5, w * 0.7, h * 0.4, '#2a1b48'); for (const [i, t] of ['FRI  LOUD', 'SAT  LOUDER', 'SUN  SLOW', 'MON  VINYL', 'FREE ENTRY'].entries()) words(x, t, w * 0.59, h * (0.55 + i * 0.075), h * 0.045, i % 2 ? '#f2c230' : '#fff6dc') }
const gigWide = (x, w, h) => { fill(x, w, h, '#2fa0b8'); for (let i = 0; i < 12; i++) blob(x, w * ((i * 0.37) % 1), h * ((i * 0.61) % 1), h * 0.13, h * 0.13, ['#f2c230', '#e4573d', '#f3ead2'][i % 3]); fill2(x, w * 0.1, h * 0.3, w * 0.8, h * 0.42, '#1d2a44'); words(x, 'SUNDAY SESSION', w / 2, h * 0.45, h * 0.16, '#f3ead2', undefined, w * 0.72); words(x, 'IN THE BEER GARDEN', w / 2, h * 0.61, h * 0.085, '#f2c230', undefined, w * 0.7) }
const board = (x, w, h) => { fill(x, w, h, '#1b1d1e'); speckle(x, w, h, '#ffffff', 50, 0.1) }
const welcome = (x, w, h) => { board(x, w, h); for (const [i, t] of ['WELCOME', 'TO THE', 'WAZZA!'].entries()) words(x, t, w / 2, h * (0.24 + i * 0.25), h * 0.155, '#e9e6dc', CHALK, w * 0.86) }
const bottleshop = (x, w, h) => { board(x, w, h); words(x, 'Bottleshop', w / 2, h * 0.24, h * 0.15, '#f2d25a', CHALK, w * 0.86); x.save(); x.translate(w * 0.46, h * 0.56); x.rotate(-0.5); x.fillStyle = '#7fbf6a'; x.beginPath(); x.roundRect(-w * 0.12, -h * 0.05, w * 0.24, h * 0.1, h * 0.03); x.fill(); x.fillRect(w * 0.1, -h * 0.02, w * 0.12, h * 0.04); x.restore(); words(x, 'around the back', w / 2, h * 0.84, h * 0.09, '#e9e6dc', CHALK, w * 0.8) }
const upstairs = (x, w, h) => { board(x, w, h); words(x, 'TEDDYS', w * 0.46, h * 0.17, h * 0.13, '#f09a4a', CHALK, w * 0.76); fill2(x, w * 0.1, h * 0.32, w * 0.56, h * 0.17, '#e9e6dc'); words(x, 'NOW OPEN', w * 0.38, h * 0.37, h * 0.06, '#1b1d1e', CHALK); words(x, 'UPSTAIRS', w * 0.38, h * 0.445, h * 0.06, '#1b1d1e', CHALK); x.strokeStyle = '#f09a4a'; x.lineWidth = w * 0.06; x.lineCap = x.lineJoin = 'round'; x.beginPath(); x.moveTo(w * 0.2, h * 0.68); x.quadraticCurveTo(w * 0.78, h * 0.72, w * 0.82, h * 0.3); x.stroke(); x.beginPath(); x.moveTo(w * 0.7, h * 0.36); x.lineTo(w * 0.83, h * 0.24); x.lineTo(w * 0.93, h * 0.38); x.stroke(); words(x, 'WED TO SUN', w * 0.5, h * 0.88, h * 0.055, '#e07a86', CHALK) }

// ---- as src/kit/venue.js takes them, by the ids they have in geo.json
const drawn = ([cx, cy], w, d, ring, draw, o) => ({ at: place([cx, cy]), turn: TURN, w, d, deep: true, outline: ring.map(([s, q]) => [s - cx, q - cy]), draw(k) { draw(k); shift(k, -cx, -cy) }, ...o })
export const ROOMS = {
  mainbar: drawn(BAR, 14.55, 12.57, [[6.1, 0], [19.06, 0], [20.65, 1.52], [20.65, 12.57], [12.83, 12.57], [12.83, 10.05], [6.1, 10.05]], publicBar, { type: 'pub', lit: 1.8, H: 3.6, door: 13.115 - BAR[0] }),
  teddys: drawn(TEDDYS, 24, 10.05, UP, teddys, { type: 'bar', lit: 1.5, H: CEIL, entry: [0.55 - TEDDYS[0], 1.6 - TEDDYS[1]], voids: [[[STAIR.s0, STAIR.q0], [STAIR.s2, STAIR.q0], [STAIR.s2, STAIR.q2], [STAIR.s0, STAIR.q2]].map(place)], lampTint: '#ffb870', inward: [, 0.86, 1.32] }),
}
