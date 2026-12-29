// Venues modelled by hand from photos, plans and aerials, in metres. u runs along the front, v runs back from the street, y is up.
// Everything in the "cut" bag is sliced away above the cutting height, so the roof lifts off and the walls stop at the waist, like a floor plan.
import * as THREE from 'three'
import { grove } from './trees.js'
import { Blocks, PIT, LIP, lipOf, ccw } from './geo.js'
import { hatched } from './infill.js'
import { MAT, PICS, of, read } from './surface.js'
import { arm, bank, dish, round, row, sofa, stoves } from './rooms.js'
import { size } from './props.js'
import { SHEEN, lit, made, painted, stock } from './wares.js'

const C = (h) => (typeof h === 'string' ? read(h).c.clone() : new THREE.Color(h))
// Triangles, with what each is made of. e: where a point is on its face, in metres from the middle, and half the face's size: used for grain, tiles and soft edges.
class Bag {
  constructor() { this.p = []; this.n = []; this.c = []; this.s = []; this.e = []; this.m = []; this.tag = 0.5; this.k = 7 }
  // things drawn in one go share a number, so one plank or stone looks the same all round
  next() { this.k = (this.k * 16807) % 2147483647; this.tag = 0.1 + 0.8 * (this.k / 2147483647) }
  // col: a colour, or [r, g, b, material]. st: stripes. E: places on the face. N: normals, for anything round
  tri(a, b, c, col, st, E, N) { const q = [a, b, c].map(([u, v, y]) => [u, y, -v]), x = q[1].map((k, i) => k - q[0][i]), z = q[2].map((k, i) => k - q[0][i]), n = [x[1] * z[2] - x[2] * z[1], x[2] * z[0] - x[0] * z[2], x[0] * z[1] - x[1] * z[0]], l = Math.hypot(...n) || 1, k = Array.isArray(col) ? { c: { r: col[0], g: col[1], b: col[2] }, m: col[3] } : read(col); q.forEach((r, i) => { this.p.push(...r); if (N) this.n.push(N[i][0], N[i][2], -N[i][1]); else this.n.push(n[0] / l, n[1] / l, n[2] / l); this.c.push(k.c.r, k.c.g, k.c.b); this.s.push(...(st ? st[i] : [0, 0])); this.e.push(...(E ? E[i] : [0, 0, 0, 0])); this.m.push(k.m + this.tag) }) }
  // another bag's triangles, moved and turned
  take(o, u, v, r) { const c = Math.cos(r), s = Math.sin(r); for (let i = 0; i < o.p.length; i += 3) { const x = o.p[i], z = -o.p[i + 2], a = o.n[i], b = -o.n[i + 2]; this.p.push(u + x * c - z * s, o.p[i + 1], -(v + x * s + z * c)); this.n.push(a * c - b * s, o.n[i + 1], -(a * s + b * c)) } for (const k of ['c', 's', 'e', 'm']) for (const q of o[k]) this[k].push(q) }
  // paler and closer to one colour, for rooms that aren't the one being looked at
  mute(col, k) { const q = C(col); for (let i = 0; i < this.c.length; i += 3) { if (Math.floor(this.m[i / 3]) === MAT.art) continue; this.c[i] += (q.r - this.c[i]) * k; this.c[i + 1] += (q.g - this.c[i + 1]) * k; this.c[i + 2] += (q.b - this.c[i + 2]) * k } }
  // soft: its edges are rounded off a little. Grain runs along the boards if there are any, otherwise the long way.
  quad(a, b, c, d, col, st, soft) {
    const x = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]) / 2, y = Math.hypot(d[0] - a[0], d[1] - a[1], d[2] - a[2]) / 2, pic = Array.isArray(col) && col[3] === MAT.art, up = !pic && (st ? Math.abs(st[0][0] - st[1][0]) > 1e-6 : y > x), g = soft ? 1 : -1, E = [[-x, -y], [x, -y], [x, y], [-x, y]].map(([p, q]) => (up ? [q, p, g * y, g * x] : [p, q, g * x, g * y]))
    this.tri(a, b, c, col, st && [st[0], st[1], st[2]], [E[0], E[1], E[2]]); this.tri(a, c, d, col, st && [st[0], st[2], st[3]], [E[0], E[2], E[3]])
  }
  geometry() { const g = new THREE.BufferGeometry(), a = (k, v, s) => g.setAttribute(k, new THREE.Float32BufferAttribute(v, s)); a('position', this.p, 3); a('normal', this.n, 3); a('color', this.c, 3); a('st', this.s, 2); a('edge', this.e, 4); a('mat', this.m, 1); return g }
}
const turn = (u, v, r, a, b) => { const c = Math.cos(r), s = Math.sin(r); return [u + a * c - b * s, v + a * s + b * c] }

const dim = (col) => '#' + C(col).multiplyScalar(0.55).getHexString(), EMPTY = { props: 1, seats: 1, stands: 1, uses: 1, doors: 1, tops: 1, solids: 1, floors: 1, signs: 1, posts: 1, plants: 1 }
// what gets put in front of people, in each kind of place
export const MENU = {
  dine: { food: ['steak', 'fish', 'pasta', 'salad', 'roast', 'pizza', 'salad'], drink: ['red', 'white', 'tumbler', 'spritz', 'red', 'tumbler'], set: true, mid: ['candle', 'shakers', 'posy'] },
  cafe: { food: ['burger', 'eggs', 'croissant', 'muffin', 'burger', 'salad', 'cake', 'doughnut'], drink: ['flat_white', 'latte', 'paper_cup', 'juice', 'smoothie', 'flat_white'], mid: ['shakers', 'posy'] },
  bar: { food: [], drink: ['spritz', 'martini', 'red', 'beer', 'white', 'tumbler'], mid: ['candle'] },
  pub: { food: ['burger', 'steak', 'pizza', 'fish'], drink: ['beer', 'red', 'beer', 'white', 'spritz'], mid: ['shakers', 'candle'] },
  quiet: { food: [], drink: ['flat_white', 'latte', 'tumbler', 'flat_white'], mid: ['posy', 'books'] },
  none: { food: [], drink: [], mid: [] },
  work: { food: [], drink: ['flat_white', 'tumbler', 'paper_cup'], mid: [] },
}
export class Kit {
  constructor(cuts) { this.cut = new Bag(); this.out = new Bag(); this.glass = new Bag(); this.glow = new Bag(); this.caps = cuts.map(() => new Bag()); this.cuts = cuts; for (const k in EMPTY) this[k] = []; this.to = this.cut; this.lay = 'cafe'; this.chairs = 'chair_cafe'; this.stools = 'stool_ring' }
  // somewhere to sit: r is the way it faces (0 looks to the front), h the seat's height, front how far ahead of the sitter its edge is, rest how far they lean back into it
  seat(u, v, y, r, h = 0.45, pose = 'sit', front = 0.24, rest = 0) { const q = { u, v, y, r, h, pose, front, rest }; this.seats.push(q); return q }
  // somewhere staff work. o.use: what they do there; o.item: what they hold
  stand(u, v, y, r, o) { this.stands.push({ u, v, y, r, h: 0, stand: true, ...o }) }
  // somewhere anyone can go and do something: look at a picture, go through a rail of clothes, help themselves
  use(use, u, v, y, r, o) { this.uses.push({ use, u, v, y, r, h: 0, stand: true, ...o }) }
  // a model from props.js. s: its size, all round or [across, up, deep]. a, b: its two colours
  prop(name, u, v, y, r = 0, { a, b, s = 1, tilt = 0, roll = 0, solid = true } = {}) { const z = Array.isArray(s) ? s : [s, s, s], q = { name, u, v, y, r, s: z, tilt, roll, A: made(name, 0, a), B: made(name, 1, b) }, f = size(name); if (solid && f?.length) this.solids.push([u, v, r, f[0] * z[0], f[1] * z[2], y, y + f[2] * z[1]]); this.props.push(q); return q }
  // a round bar between two points: level or upright
  // sliced: cut through with the walls it hangs on
  pole(u0, v0, y0, u1, v1, y1, R, col) { const L = Math.hypot(u1 - u0, v1 - v0), rod = this.sliced ? 'rod_cut' : 'rod'; return L < 0.01 ? this.prop(rod, u0, v0, (y0 + y1) / 2, 0, { s: [R, Math.abs(y1 - y0), R], a: col }) : this.prop(rod, (u0 + u1) / 2, (v0 + v1) / 2, (y0 + y1) / 2, Math.atan2(v1 - v0, u1 - u0), { s: [R, Math.hypot(L, y1 - y0), R], roll: Math.atan2(y1 - y0, L) - Math.PI / 2, a: col }) }
  // takes up room without being drawn
  body(u, v, r, w, d, y0, y1) { this.solids.push([u, v, r, w, d, y0, y1]) }
  // somewhere to put things down, at height y
  top(u, v, y, r, w, d, R) { this.tops.push({ u, v, y, r, w, d, R }) }
  // The silvered backing also works on the cut floor and in Smooth mode.
  // Side is -1 or 1 at a station, and zero on the rear wall.
  mirror(u, v, y, w, h, side = 0, depth = .012, silver = '#e6eef0|steel') {
    this.box(u, v, y, side ? depth : w, side ? w : depth, h, silver)
    const offset = depth / 2 + .0016
    this.mirrors ??= []
    this.mirrors.push({ x: u - offset * side, y: y + h / 2, z: -v + (side ? 0 : offset), side, w, h })
  }
  // a framed picture on a wall, looking the way r faces. n: which picture
  art(n, u, v, y, w, h, r, { frame = '#3a2a20|wood', t = 0.035, view = true, floor = 0.03 } = {}) { const p = (a, b) => turn(u, v, r, a, b), f = 0.02 + Math.min(w, h) * 0.03; this.box(...p(0, 0), y, w, t, h, frame, { r }); this.to.next(); const q = [[-1, 0], [1, 0], [1, 1], [-1, 1]].map(([a, b]) => [...p(a * (w / 2 - f), -t / 2 - 0.004), y + (b ? h - f : f)]); this.to.quad(...q, [(n + 0.5) / 16, 1, 1, MAT.art]); if (view && y < 1.7) this.use('look', ...p(0, -1.25), floor, r + Math.PI) }
  // one leaf of a door, hinged at u, v and reaching w along r. It swings when someone comes by.
  door(u, v, y, r, w, h, { kind = 'door', a, way = 1 } = {}) { const [mu, mv] = turn(u, v, r, w / 2, 0); this.doors.push({ u: mu, v: mv, way, prop: this.prop(kind, u, v, y, r, { a, s: [w, h, 1], solid: false }) }) }
  // another kit placed inside this one
  join(o, u, v, r) { for (const b of ['cut', 'out', 'glass', 'glow']) this[b].take(o[b], u, v, r); this.caps.forEach((b, i) => o.caps[i] && b.take(o.caps[i], u, v, r)); for (const p of o.plants) { const [a, b] = turn(u, v, r, p.u, p.v); this.plants.push({ ...p, u: a, v: b }) } for (const p of o.props) { const [a, b] = turn(u, v, r, p.u, p.v), q = { ...p, u: a, v: b, r: p.r + r }; p.twin = q; this.props.push(q) } }
  mute(col, k) { for (const t of ['cut', 'out', 'glass']) this[t].mute(col, k); const q = C(col); for (const p of this.props) for (const t of ['A', 'B']) p[t] = { ...p[t], c: p[t].c.clone().lerp(q, k) } }
  plant(k, u, v, y, r, o = {}) { this.plants.push({ k, u, v, y, r, ...o }) }
  ball(u, v, y, r, col) { const g = new THREE.IcosahedronGeometry(r, 2), a = g.attributes.position; this.to.next(); for (let i = 0; i < a.count; i += 3) this.to.tri(...[0, 1, 2].map((j) => [u + a.getX(i + j), v - a.getZ(i + j), y + a.getY(i + j)]), col, null, null, [0, 1, 2].map((j) => [a.getX(i + j) / r, -a.getZ(i + j) / r, a.getY(i + j) / r])); g.dispose() }
  hip(u, v, r, w, d, y, h, col, bag = this.to) { const p = (a, b, k) => [...turn(u, v, r, a, b), k], R = Math.max(0, (w - d) / 2), A = p(-w / 2, -d / 2, y), B = p(w / 2, -d / 2, y), C2 = p(w / 2, d / 2, y), D = p(-w / 2, d / 2, y), E = p(-R, 0, y + h), F = p(R, 0, y + h), dark = '#' + C(col).multiplyScalar(0.9).getHexString(); bag.quad(A, B, F, E, col); bag.quad(C2, D, E, F, col); bag.tri(B, C2, F, dark); bag.tri(D, A, E, dark); bag.quad(D, C2, B, A, dark) }
  // a thin painted line, trimmed to half-width a
  lineOn(u0, v0, u1, v1, y, t, col, a) { const f = (u) => v0 + ((u - u0) / (u1 - u0)) * (v1 - v0), x0 = Math.max(-a, Math.min(u0, u1)), x1 = Math.min(a, Math.max(u0, u1)); if (x1 - x0 < 0.1) return; const L = Math.hypot(x1 - x0, f(x1) - f(x0)); this.box((x0 + x1) / 2, (f(x0) + f(x1)) / 2, y, L, t, 0.006, col, { r: Math.atan2(f(x1) - f(x0), x1 - x0) }) }
  outside(f) { this.to = this.out; f(); this.to = this.cut }
  // Nothing may start or stop right where the building is sliced open: the slice and the surface would flicker through each other
  safe(y, h, bag) { if (bag !== this.cut && bag !== this.glass && bag !== this.glow) return [y, h]; for (const c of this.cuts) { if (Math.abs(y + h - c) < 0.035) h = c - 0.04 - y; if (Math.abs(y - c) < 0.035) { h -= c + 0.04 - y; y = c + 0.04 } } return [y, Math.max(0.004, h)] }
  // board: lines up the sides. deck: lines along the top. rib: upright lines on the sides.
  box(u, v, y, w, d, h, col, { r = 0, board, deck, rib, bag = this.to, top = col, bare } = {}) {
    [y, h] = this.safe(y, h, bag); if (bag === this.glass) { y += 0.006; h = Math.max(0.004, h - 0.006) }  // a glass case stands just clear of its counter
    if (!bare && bag === this.cut && Math.min(w, d) > 0.05) this.cuts.forEach((c, i) => { if (y < c - 0.02 && y + h > c + 0.02) this.box(u, v, c - 0.028, w + 0.01, d + 0.01, 0.02, dim(col), { r, bag: this.caps[i], bare: true }) })
    if (bag !== this.glow && !this.caps.includes(bag) && w * d > 0.004) this.solids.push([u, v, r, w, d, y, y + h]); bag.next()
    const soft = !bare && Math.min(w, d) > 0.012 && h > 0.012 && bag !== this.glass, q = [[-w / 2, -d / 2], [w / 2, -d / 2], [w / 2, d / 2], [-w / 2, d / 2]].map(([a, b]) => turn(u, v, r, a, b)), at = (i, k) => [...q[i % 4], k]; if (h > 6 && w * d > 0.5) this.posts.push([q, y, y + h])  // big enough to need filling where it's cut
    for (let i = 0; i < 4; i++) { const L = i % 2 ? d : w, st = board ? [[y / board, 0.2], [y / board, 0.2], [(y + h) / board, 0.2], [(y + h) / board, 0.2]] : rib ? [[0, 0.2], [L / rib, 0.2], [L / rib, 0.2], [0, 0.2]] : null; bag.quad(at(i, y), at(i + 1, y), at(i + 1, y + h), at(i, y + h), col, st, soft) }
    const D = deck && [[0, 0.28], [0, 0.28], [d / deck, 0.28], [d / deck, 0.28]]; bag.quad(at(0, y + h), at(1, y + h), at(2, y + h), at(3, y + h), top, D, soft && !deck); if (y > 0.5 && bag !== this.glass) bag.quad(at(3, y), at(2, y), at(1, y), at(0, y), col, null, soft)
  }
  rect(u0, v0, u1, v1, y, h, col, o) { this.box((u0 + u1) / 2, (v0 + v1) / 2, y, Math.abs(u1 - u0), Math.abs(v1 - v0), h, col, o) }
  cyl(u, v, y, r, h, col, { n = 14, r2 = r, bag = this.to } = {}) {
    [y, h] = this.safe(y, h, bag); n = Math.max(n, r > 0.3 ? 30 : r > 0.1 ? 20 : r > 0.03 ? 12 : 6); if (bag === this.cut && r > 0.04) this.cuts.forEach((c, i) => { if (y < c - 0.02 && y + h > c + 0.02) { const R = r + ((r2 - r) * (c - y)) / h; this.flat(Array.from({ length: n }, (_, j) => [u + R * Math.cos((j / n) * 2 * Math.PI), v + R * Math.sin((j / n) * 2 * Math.PI)]), c - 0.008, dim(col), this.caps[i]) } }); if (r > 0.04) this.solids.push([u, v, 0, r * 1.8, r * 1.8, y, y + h]); bag.next()
    const lean = Math.atan2(r - r2, h), nz = Math.sin(lean), nr = Math.cos(lean), H = -Math.max(r2, 0.01)
    for (let i = 0; i < n; i++) { const a = (i / n) * 2 * Math.PI, b = ((i + 1) / n) * 2 * Math.PI, P = (t, R, k) => [u + R * Math.cos(t), v + R * Math.sin(t), k], N = (t) => [nr * Math.cos(t), nr * Math.sin(t), nz], F = (t) => [r2 * Math.cos(t), r2 * Math.sin(t), H, H]; bag.tri(P(a, r, y), P(b, r, y), P(b, r2, y + h), col, null, null, [N(a), N(b), N(b)]); bag.tri(P(a, r, y), P(b, r2, y + h), P(a, r2, y + h), col, null, null, [N(a), N(b), N(a)]); if (r2 > 0.02) bag.tri(P(a, r2, y + h), P(b, r2, y + h), [u, v, y + h], col, null, [F(a), F(b), [0, 0, H, H]]) }
  }
  // a sloping roof sheet; ribs run down the slope unless told otherwise
  sheet(pts, col, along = 'u', bag = this.to) { const st = (p) => [(along === 'u' ? p[0] : p[1]) / 0.32, 0.16]; for (let i = 1; i < pts.length - 1; i++) bag.tri(pts[0], pts[i], pts[i + 1], col, [st(pts[0]), st(pts[i]), st(pts[i + 1])]) }
  flat(pts, y, col, bag = this.to) { const s = pts.map(([a, b]) => new THREE.Vector2(a, b)), e = ([a, b]) => [a, b, -0.9, -0.9]; for (const t of THREE.ShapeUtils.triangulateShape(s, [])) { const q = t.map((i) => [...pts[i], y]), up = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[2][0] - q[0][0]) > 0, Q = up ? q : [q[0], q[2], q[1]]; bag.tri(...Q, col, null, Q.map(e)) } }
  slab(pts, y0, y1, col, side = col, bag = this.to) { if (y1 < 0.6) this.floors.push([pts, y1]); this.flat(pts, y1, col, bag); pts.forEach((p, i) => { const q = pts[(i + 1) % pts.length]; bag.quad([...p, y0], [...q, y0], [...q, y1], [...p, y1], side) }) }
  // a wall with holes in it: [from, to, sill, head, frame colour, bare, how many panes]. Heights are from the wall's foot.
  wall(u0, v0, u1, v1, y0, h, col, { t = 0.16, holes = [], inset = 0, ...o } = {}) {
    const L = Math.hypot(u1 - u0, v1 - v0), r = Math.atan2(v1 - v0, u1 - u0), at = (a) => [u0 + (a / L) * (u1 - u0), v0 + (a / L) * (v1 - v0)]
    const part = (a, b, lo, hi) => { a = Math.max(inset, a); b = Math.min(L - inset, b); if (b - a < 0.02 || hi - lo < 0.02) return; const [u, v] = at((a + b) / 2); this.box(u, v, y0 + lo, b - a, t, hi - lo, col, { r, ...o, bare: true }); this.cuts.forEach((c, i) => { if (y0 + lo < c - 0.02 && y0 + hi > c + 0.02) this.box(u, v, c - 0.012, b - a + (a < 0.02 || b > L - 0.02 ? t : 0) + 0.014, t + 0.014, 0.02, '#4b4438', { r, bag: this.caps[i] }) }) }
    let x = 0
    for (const [a, b, sill, head, frame = '#fbfaf5', bare, panes] of [...holes].sort((p, q) => p[0] - q[0])) {
      part(x, a, 0, h); part(a, b, 0, sill); part(a, b, head, h); x = b; const [u, v] = at((a + b) / 2), F = 0.09
      for (const s of [a + F / 2, b - F / 2]) { const [p, q] = at(s); this.box(p, q, y0 + sill, F, t + 0.08, head - sill, frame, { r }) }
      this.box(u, v, y0 + head - F, b - a, t + 0.08, F, frame, { r }); if (sill > 0.05) this.box(u, v, y0 + sill, b - a + 0.1, t + 0.2, 0.06, frame, { r })
      if (!bare) { this.box(u, v, y0 + sill + 0.01, b - a - Math.min(.13, (b-a)*.42), 0.03, head - sill - 0.04, '#a9c6cc', { r, bag: this.glass }); const n = panes || Math.max(1, Math.round((b - a) / 0.85)); for (let i = 1; i < n; i++) { const [p, q] = at(a + ((b - a) * i) / n); this.box(p, q, y0 + sill, 0.05, t, head - sill, frame, { r }) } }
    }
    part(x, L, 0, h)
  }
  chair(u, v, y, r, col = this.seatCol || '#a9693c', kind = this.chairs) { const q = this.seat(u, v, y, r, 0.48); q.chair = this.prop(kind, u, v, y, r, kind === 'chair_gold' ? { a: '#c79a4a', b: col } : { a: col, b: this.legs }); return q }
  stool(u, v, y, col = '#a9693c', h = 0.68, r = Math.PI, kind = this.stools) { const q = this.seat(u, v, y, r, h + 0.05, 'sit', 0.18); q.chair = this.prop(kind, u, v, y, r, { a: col, b: this.legs, s: [1, (h + 0.05) / 0.71, 1] }); return q }
  // seats: how many along each long side, and whether the short ends have one. base: pedestal, tulip or legs
  table(u, v, y, w, d, { r = 0, side = 0, ends = 0, col = '#8d5630', chairs = this.seatCol || '#a9693c', h = 0.74, base = this.base || (w > 1.3 ? 'legs' : 'pedestal') } = {}) {
    const p = (a, b) => turn(u, v, r, a, b); this.box(u, v, y + h - 0.036, w, d, 0.036, of(col, 'wood'), { r }); this.top(u, v, y + h, r, w, d); this.body(u, v, r, w * 0.9, d * 0.9, y, y + h - 0.04)
    if (base === 'legs') { this.box(u, v, y + h - 0.1, w - 0.24, d - 0.2, 0.066, of(col, 'wood'), { r }); for (const a of [-1, 1]) for (const b of [-1, 1]) this.prop('leg', ...p(a * (w / 2 - 0.1), b * (d / 2 - 0.09)), y, 0, { a: col, s: [1.1, h - 0.036, 1.1] }) } else for (const a of w > 1.3 ? [-1, 1] : [0]) this.prop(base, ...p(a * (w / 2 - 0.4), 0), y, r, { a: base === 'tulip' ? undefined : '#232323', s: [1, h - 0.036, Math.min(1.1, d * 1.3)] })
    for (let i = 0; i < side; i++) { const a = ((i + 0.5) / side - 0.5) * w; this.chair(...p(a, d / 2 + 0.22), y, r, chairs); this.chair(...p(a, -d / 2 - 0.22), y, r + Math.PI, chairs) }
    if (ends) { this.chair(...p(w / 2 + 0.22, 0), y, r - Math.PI / 2, chairs); this.chair(...p(-w / 2 - 0.22, 0), y, r + Math.PI / 2, chairs) }
  }
  picnic(u, v, y, w, r = 0, col = '#7d6552') {
    const p = (a,b) => turn(u,v,r,a,b)
    this.prop('picnic',u,v,y,r,{ a:col,s:[w/2,1,1],solid:false })
    this.body(u,v,r,w,.75,y+.7,y+.745)
    this.top(u,v,y+.745,r,w,.75)
    for (const s of [-1,1]) {
      this.body(...p(s*w*.36,0),r,.104,1.37,y,y+.7)
      this.body(...p(0,s*.72),r,w,.285,y+.42,y+.465)
      for (const e of [-1,1]) this.seat(...p(e*w*.24,s*.72),y,r+(s>0 ? 0 : Math.PI),.47,'sit',.16)
    }
  }
  umbrella(u, v, y, R, a, b, fringe = '#fff7e6') {
    this.cyl(u,v,y,.026,2.686,'#d8b27a|wood')
    this.cyl(u,v,y,.24,.07,'#8d8a83|concrete',{ r2:.2 })
    this.cyl(u,v,y+.07,.047,.114,'#735f48|brass')
    this.cyl(u,v,y+2.675,.054,.07,'#bf9b5b|brass',{ r2:.035 })
    this.prop('parasol_frame',u,v,y,0,{ s:[R,1,R],solid:false })
    const cloth = [a,b].map(c => of(c,'cloth'))
    fringe = of(fringe,'cloth')
    // Sewn gores sag between the ribs. A second seam follows each scallop.
    const segments = 6, panels = 8
    const rings = [[.454,2.53],[.74,2.325],[1,2.085]]
    for (let i=0;i<panels;i++) {
      const fabric = cloth[i%2]
      const point = (j,r,h,drop=0) => {
        const t = j/segments, angle = (i+t)*2*Math.PI/panels
        const sag = Math.sin(t*Math.PI), d = R*r*(1-.051*sag)
        return [u+d*Math.cos(angle),v+d*Math.sin(angle),y+h-.038*r*sag-drop]
      }
      this.to.next()
      for (let j=0;j<segments;j++) {
        const panel = (p,q,col) => this.to.quad(point(j,...q),point(j+1,...q),point(j+1,...p),point(j,...p),col)
        this.to.tri(point(j,...rings[0]),point(j+1,...rings[0]),[u,v,y+2.68],fabric)
        panel(rings[0],rings[1],fabric)
        panel(rings[1],rings[2],fabric)
        const hem = t => .119-.031*Math.cos(t*2*Math.PI/segments)
        const edge = (t,k) => point(t,1,2.085,hem(t)+k)
        this.to.quad(edge(j,0),edge(j+1,0),point(j+1,...rings[2]),point(j,...rings[2]),fringe)
        this.to.quad(edge(j,.013),edge(j+1,.013),edge(j+1,0),edge(j,0),fabric)
      }
    }
  }
  rail(pts, y, h, col, { gap = 0.17, top = col } = {}) { for (let i = 1; i < pts.length; i++) { const [a, b] = pts[i - 1], [c, d] = pts[i], L = Math.hypot(c - a, d - b), r = Math.atan2(d - b, c - a), n = Math.max(1, Math.round(L / gap)); this.box((a + c) / 2, (b + d) / 2, y + h - 0.06, L, 0.1, 0.06, top, { r }); this.box((a + c) / 2, (b + d) / 2, y + 0.1, L, 0.05, 0.05, col, { r }); for (let k = 0; k <= n; k++) this.box(a + ((c - a) * k) / n, b + ((d - b) * k) / n, y, gap > 0.5 ? 0.08 : 0.07, 0.04, h - 0.06, col, { r }) } }
  // a light hung from the ceiling, its lowest point at y. up: how far to the ceiling
  hang(kind, u, v, y, R, col, up = 0.9, r = 0) { const tall = { dome: 0.97, drum: 1, globe: 2.1, drop: 2.5, wicker: 1.4, cone: 2.3, flare: 0.88, hoop: 0, chandelier: 0 }[kind] ?? 1, flat = kind === 'drum' ? 0.7 : 1; this.prop(kind, u, v, y, r, { a: col, s: kind === 'chandelier' ? R : [R, R * flat, R] }); const t = kind === 'chandelier' ? 1.1 * R : tall * R * flat; if (kind === 'hoop') for (let i = 0; i < 3; i++) this.pole(u + R * Math.cos(i * 2.094), v + R * Math.sin(i * 2.094), y, u + R * Math.cos(i * 2.094), v + R * Math.sin(i * 2.094), y + up, 0.003, '#2a2826'); else this.pole(u, v, y + t, u, v, y + up + t * 0.2, 0.005, '#2a2826') }
  lamp(u, v, y, r, col) { this.hang('dome', u, v, y, r, col, 0.7) }
  van(u, v, r, low, high, { L = 4.4, W = 1.75, H = 1.95, y = 0.05 } = {}) { const p = (a, b) => turn(u, v, r, a, b); this.box(u, v, y + 0.3, L, W, H * 0.42, low, { r }); this.box(...p(-0.1, 0), y + 0.3 + H * 0.42, L - 0.35, W - 0.14, H * 0.38, high, { r }); this.box(...p(-0.1, 0), y + 0.36 + H * 0.42, L - 0.7, W - 0.1, H * 0.24, '#33444c', { r }); this.box(...p(L / 2 - 0.27, 0), y + 0.36 + H * 0.42, 0.06, W - 0.4, H * 0.26, '#33444c', { r }); for (const a of [-1, 1]) for (const b of [-1, 1]) this.box(...p(a * L * 0.3, b * (W / 2 - 0.1)), y, 0.62, 0.24, 0.62, '#24211f', { r }) }
  // draw: paints it on a canvas px dots across, instead of writing words
  sign(text, u, v, y, w, h, face, { ink = '#5f8f62', back = null, font = '900 92px Arial Black, Arial, sans-serif', upright = false, rot, draw, px, bright, rough, soft } = {}) { this.signs.push({ text, u, v, y, w, h, face, ink, back, font, upright, rot, draw, px, bright, rough, soft }) }
  // Once a place is furnished: finds the bit of table in front of every seat, lays it, and puts something in the middle of each table. Works for any seat near any top, however they got there.
  set() {
    const M = MENU[this.lay] || MENU.cafe; if (this.laid) return this; this.laid = true
    for (const q of this.seats) { if (q.pose !== 'sit') continue; const du = Math.sin(q.r), dv = -Math.cos(q.r); let best = null
      for (const t of this.tops) { const low = t.y - q.y < 0.62, h = t.y - q.y; if (h < 0.3 || h > 1.2 || (h > 0.95 && q.h < 0.6)) continue; const c = Math.cos(t.r), s = Math.sin(t.r), on = (k) => { const x = q.u + du * k - t.u, z = q.v + dv * k - t.v; return t.R ? Math.hypot(x, z) < t.R : Math.abs(x * c + z * s) < t.w / 2 && Math.abs(-x * s + z * c) < t.d / 2 }; let a = 0.08; while (a < (low ? 0.86 : 0.6) && !on(a)) a += 0.02; if (!on(a)) continue; let b = a; while (b < a + 1 && on(b)) b += 0.02; const k = a + Math.min(0.19, (b - a) / 2); if (!best || k < best.k) best = { k, low, y: t.y, t } }
      if (best) { q.place = { d: best.k, y: best.y - q.y, low: best.low }; if (M.set && !best.low && best.t.w > 0.5) this.prop('setting', q.u + du * best.k, q.v + dv * best.k, best.y, q.r + Math.PI, { a: this.napkin || '#e9e4d8', solid: false }) } }
    this.tops.forEach((t, i) => { if (t.bare || !M.mid.length) return; const w = t.R ? t.R * 2 : t.w, n = t.R || w < 1.5 ? 1 : Math.floor(w / 1.3); if ((t.R || Math.min(t.w, t.d) / 2) < 0.24) return; for (let j = 0; j < n; j++) { const [u, v] = turn(t.u, t.v, t.r, ((j + 0.5) / n - 0.5) * w, 0); M.mid.forEach((m, e) => { if (e && (i + j + e) % 2) return; const a = e * 2.1 + i; this.prop(m, u + Math.cos(a) * 0.055 * (M.mid.length > 1), v + Math.sin(a) * 0.055 * (M.mid.length > 1), t.y, i * 1.3, { a: m === 'books' ? ['#a5563f', '#3f6272', '#c9a35e'][i % 3] : m === 'posy' ? ['#e58fa2', '#f0c25b', '#f4f0e6', '#c9596b'][i % 4] : undefined, b: m === 'books' ? '#3a4a44' : undefined, solid: false, s: m === 'books' ? 0.8 : 1 }) }) } })
    return this
  }
}

const BOARD = '#f6f3ea', TIN = '#8d9a97', DECK = '#b8997a'

// Top Shop, 65 Carlyle St. Roof, walls and yard measured from the NSW Government aerial; fronts, colours, counter and servery from the cafe's own photos.
function topShop(k, film) {
  const GRASS = film ? '#899362|turf' : '#98a87a', CONC = film ? '#d8d3c6|concrete' : '#d8d3c6'
  const F = 0.32, W = 2.75, B = { board: 0.19 }, pink = '#eba9b8', green = '#5d7a4f'
  // Keep the entire upper shelf above the 1.5 m floor-plan cut, including
  // its underside. The film pans and the viewer use the same support heights.
  const counter = F + 0.965, shelves = [counter + 0.02, counter + 0.275], pastries = []
  k.outside(() => {
    k.slab([[-17, -20.6], [-10, -20], [0, -22.6], [6.8, -23.2], [13, -22.3], [16.8, -21], [18.6, -17.6], [17, -13.6], [17, 1], [16.6, 11.5], [-9, 10.5], [-9.4, -8], [-17, -11]], -3, 0.04, GRASS, '#b9b19c')
    k.slab([[9.6, -15], [11.9, -13.7], [11.9, 1.2], [9.2, 1.2]], 0.04, 0.09, CONC); k.slab([[7.4, -15], [11.6, -15], [11.6, -14], [11, -22.7], [8.8, -23], [7.4, -18]], 0.04, 0.1, CONC); k.slab([[11.9, -13.9], [17.1, -13.9], [17.1, 1], [11.9, 1]], 0.04, 0.07, film ? '#85827e|concrete' : '#8d8b86'); k.slab([[9, 6], [16.7, 6.8], [16.6, 11.4], [8, 10.3]], 0.04, 0.08, CONC)
    for (let i = 1; i < 6; i++) k.box(14.4, -13.9 + i * 2.55, 0.07, 4.6, 0.09, 0.012, '#f3f1ea'); for (let i = 0; i < 6; i++) k.box(12.3, -12.6 + i * 2.55, 0.07, 0.15, 1.7, 0.12, '#cfcabd')
        // deck out the front, one step up
    k.rect(2.6, -15.2, 10.3, -12.05, 0.04, F - 0.06, DECK, { deck: 0.16 }); k.rect(5.2, -12.05, 9.6, -10.05, 0.04, F - 0.04, DECK, { deck: 0.16 }); k.rect(3.4, -15.75, 7, -15.2, 0.04, 0.14, DECK, { deck: 0.16 })
    k.picnic(4.1, -13.4, F, 1.8, 1.57); k.picnic(6.7, -12.1, F, 1.8); k.picnic(9.1, -14.3, F, 1.7, 0.1); k.umbrella(9.1, -14.3, F, 1.45, '#f3c56d', '#fbe3b0')
    for (const [u, v] of [[6.1, -16.2], [7.05, -16.5]]) { k.cyl(u, v, 0.04, 0.26, 0.62, '#f4f1ea', { r2: 0.42 }); k.plant('bird', u, v, 0.55, 1.15) }
    // servery stand, its picket rail and the tables further along
    k.rect(9.1, -9.3, 10.75, -4.7, 0.09, F - 0.1, DECK, { deck: 0.16 }); k.rail([[9.5, -9.3], [10.72, -9.3], [10.72, -4.75]], F, 1.02, '#fbfaf5'); for (const v of [-8.4, -7.3, -6.2]) k.stool(10.35, v, F, '#d9b98c', 0.68, -Math.PI / 2)
    for (const v of [-2.6, 0.1]) { k.picnic(10.55, v, 0.09, 1.6, 1.57); k.umbrella(10.55, v, 0.09, 1.3, '#ee9d58', '#f8d3a0') }
    // planting, placed from the aerial and the photos: dragon tree by the gable, palms behind the side tables, a big tree at the front left, hedges, dense trees to the north-west
    k.plant('dragon', 1.2, -13.7, 0.04, 1.75); k.plant('agave', 2.3, -12.8, 0.05, 0.6); k.plant('agave', 0.2, -12.9, 0.05, 0.5); k.plant('fern', 3.1, -12.7, 0.05, 0.6)
    k.plant('bangalow', 9.7, 3.4, 0.04, 1.7); k.plant('palm', 9.5, 8.7, 0.04, 2.3); k.plant('bangalow', 11.2, 5.5, 0.04, 1.5); k.plant('bird', 9.6, 2.3, 0.04, 1)
    k.plant('fig', -12.6, -15.6, 0.04, 3.3); k.plant('gum', -14.4, -9.8, 0.04, 2.6); k.plant('broad', -11.6, 1.5, 0.04, 2.4); k.plant('pandanus', -9.9, -17.4, 0.04, 1.5)
    for (let i = 0; i < 11; i++) k.plant('shrub', -8.2 + i * 0.78, -15.1 + (i % 3) * 0.12, 0.02, 0.62); for (let i = 0; i < 10; i++) k.plant('shrub', -10 + (i % 2) * 0.4, -7.6 + i * 1.5, 0.02, 0.95, { h: 1.25 }); for (let i = 0; i < 6; i++) k.plant('fern', -6.8 + i * 1.3, -14.7, 0.03, 0.5)
  })
  // floors, and the ceiling under the roof
  k.rect(0.48, -10.04, 8.92, -4.05, 3.02, 0.04, '#f4f0e6'); k.rect(0.48, -11.9, 5.1, -10.04, 2.86, 0.04, '#f4f0e6'); k.rect(5.78, -3.95, 8.92, 1.1, 3.02, 0.04, '#f4f0e6'); k.rect(0.48, -10.08, 5.1, -10.03, 2.88, 0.17, '#f4f0e6')
  k.slab([[0.4, -12], [5.2, -12], [5.2, -10], [9, -10], [9, 1.2], [5.7, 1.2], [5.7, -4], [0.4, -4]], 0.04, F, '#b9946a|wood'); k.rect(0.5, -11.9, 5.1, -4.094, F, 0.012, '#b9946a|wood', { deck: 0.14 }); k.rect(5.1, -9.9, 8.9, -4.094, F, 0.012, '#b9946a|wood', { deck: 0.14 }); k.rect(5.7, -3.9, 8.95, 1.15, F, 0.012, '#c9c7c0|slab')
  // walls: gable room, entry, the side along Massinger St
  k.wall(0.4, -12, 5.2, -12, F, W, BOARD, { ...B, holes: [[1.45, 3.25, 0.85, 2.15]] }); k.wall(0.4, -4, 0.4, -12, F, W, BOARD, B); k.wall(5.2, -12, 5.2, -10, F, W, BOARD, B)
  k.wall(5.2, -10, 9, -10, F, W, BOARD, { ...B, holes: [[0.35, 2.05, 0, 2.2, '#fbfaf5', true], [2.4, 3.6, 0, 2.2]] }); for (const e of [0, 1]) k.door(e ? 7.16 : 5.64, -10, F, e ? Math.PI : 0, 0.75, 2.08, { kind: 'door_glass', a: '#fbfaf5', way: e ? 1 : -1 })
  k.wall(9, -10, 9, 1.2, F, W, BOARD, { ...B, holes: [[1.3, 4.7, 1.0, 2.35, pink, true], [6.4, 7.1, 0.9, 2.1], [9, 9.7, 0.9, 2.1]] })
  k.wall(9, 1.2, 5.7, 1.2, F, W, BOARD, B); k.wall(0.4, -4, 6.1, -4, F, W - 0.006, '#efe9dc'); k.wall(8.1, -4, 9, -4, F, W - 0.006, '#efe9dc'); k.wall(5.7, -4, 5.7, 1.2, F, W - 0.006, '#efe9dc')
  k.box(9.05, -7, F + 0.2, 0.2, 3.5, 0.75, pink, { board: 0.19 }); k.box(9.12, -7, F + 1.02, 0.5, 3.55, 0.06, '#9a6b4a')
  k.stand(7.3, -7.5, F, 0, { use: 'till' }); k.stand(7.66, -5.8, F, Math.PI / 2, { use: 'coffee' }); k.stand(7.72, -8.35 + 0.6, F, Math.PI / 2); k.stand(6.98, -1.65, F, Math.PI / 2, { use: 'plate', item: 'knife' }); k.stand(7.3, -0.28, F, Math.PI, { use: 'cook', item: 'pan' })
  // the counter: cake cabinet facing the door, glass cabinets, coffee bench under the servery window, menu on the back wall
  { const T = counter, P = Math.PI, each = (n, f) => { for (let i = 0; i < n; i++) f(i) }; k.lay = 'cafe'; k.chairs = 'chair_bent'
  // a white panelled counter with a glass cabinet full of baking on two levels
  k.rect(5.7, -8.7, 7.7, -8.05, F, 0.92, '#fbf8f0', { board: 0.19 })
  k.rect(5.64, -8.78, 7.74, -8.0, F + 0.92, 0.045, '#8f6a48|wood')
  const D = [5.8, -8.72, 6.98, -8.14]
  k.rect(...D, shelves[1] - 0.015, 0.015, '#dfe7e6|glaze')
  k.rect(...D, T, shelves[0] - T, '#fbfaf5|glaze')
  k.rect(...D, T + 0.47, 0.03, '#fbfaf5|steel')
  k.rect(5.79, -8.75, 6.99, -8.735, shelves[0], 0.45, '#dbe7e6', { bag: k.glass })
  for (const u of [5.8, 6.97]) k.rect(u - 0.008, D[1], u + 0.008, D[3], shelves[0], 0.45, '#dbe7e6', { bag: k.glass })
  k.rect(5.84, -8.7, 6.94, -8.69, T + 0.445, 0.015, '#ffe2b0', { bag: k.glow })
  const kinds = [['croissant', 'muffin', 'doughnut', 'croissant'], ['doughnut', 'cake', 'loaf', 'muffin']]
  shelves.forEach((height, tier) => each(16, (i) => {
    const column = Math.floor(i / 4), name = kinds[tier][column]
    const item = k.prop(name, 5.92 + Math.floor(i / 2) * 0.133, -8.58 + (i % 2) * 0.23, height, i * 0.3, { s: name === 'loaf' ? 0.5 : 0.85 })
    pastries.push({ item, tier, column, index: i % 4 })
  }))
  k.prop('till', 7.3, film?.interactive ? -8.098 : -8.24, T, P, { solid: false }); k.prop('posy', 7.6, -8.6, T, 0, { s: 1.5, solid: false }); k.prop('cake_stand', 7.08, -8.4, T, 0, { s: 0.7, solid: false }); k.use('order', 7.3, -9.3, F, P); k.use('look', 6.3, -9.35, F, P)
  // shelves of bread and tins behind it, and the pink-framed servery with its coffee machine
  k.rect(5.7, -8.05, 6.35, -5, F, 0.92, '#fbf8f0', { board: 0.19 }); k.rect(5.66, -8, 6.4, -4.95, F + 0.92, 0.045, '#8f6a48|wood'); each(3, (i) => k.prop('basket', 6.02, -7.5 + i * 0.55, T, P / 2)); k.prop('plates', 6.05, -5.85, T, 0); k.prop('plates', 6.05, -5.55, T, 0); k.prop('bowl', 6.05, -5.2, T, 0); k.prop('fruit', 6.05, -5.2, T + 0.015, 0)
  k.rect(8.25, -9.2, 8.92, -4.7, F, 0.92, '#fbf8f0', { board: 0.19 }); k.rect(8.2, -9.25, 8.9, -4.65, F + 0.92, 0.045, '#efe2d0|wood'); k.prop('espresso', 8.5, -5.8, T, -P / 2, { a: '#f0a3b5', solid: false }); k.prop('grinder', 8.55, -5.15, T, -P / 2, { solid: false }); k.prop('grinder', 8.55, -6.45, T, -P / 2, { solid: false }); each(6, (i) => k.prop('cup_stack', 8.66 - (i % 2) * 0.12, -6.8 - ((i / 2) | 0) * 0.12, T, 0)); each(3, (i) => k.prop('carton', 8.4, -7.2 - i * 0.1, T, 0, { a: '#e8f0f2' })); each(5, (i) => k.prop('bags', 8.6, -7.75 - i * 0.16, T, P / 2, { solid: false })); each(6, (i) => k.prop('tall_bottle', 8.75, -8.62 - i * 0.09, T, 0, { a: ['#c98a3f', '#e9c69c', '#7fc1b4'][i % 3] })); k.use('order', 9.78, -7.85, 0.32 - 0.02, -P / 2)
  // chalk menus, a pantry shelf and a drinks fridge along the back wall
  k.art(PICS.menu, 5.5, -4.1, F + 1.0, 0.8, 0.8, 0, { view: false }); k.art(PICS.menu2, 4.62, -4.1, F + 1.0, 0.8, 0.8, 0, { view: true, floor: F }); k.art(PICS.surf, 0.5, -7.85, F + 0.98, 0.95, 0.68, P / 2, { floor: F }); k.art(PICS.sea, 0.5, -9.95, F + 0.98, 0.6, 0.68, P / 2, { floor: F, view: false })
  for (const u of [0.72, 2.08]) k.rect(u - 0.02, -4.5, u + 0.02, -4.12, F, 1.95, '#a98558|wood'); each(4, (j) => { k.rect(0.74, -4.5, 2.06, -4.12, F + 0.1 + j * 0.45, 0.03, '#a98558|wood'); each(9, (i) => (i + j) % 6 !== 5 && k.prop(['tin', 'carton', 'product', 'tub_jar'][(((i / 3) | 0) + j) % 4], 0.86 + i * 0.135, -4.33, F + 0.13 + j * 0.45, 0, { a: ['#ee9fb4', '#5b88a8', '#f0c25b', '#f2efe6', '#8aa66a'][(((i / 3) | 0) + j * 2) % 5] })) }); k.use('pick', 1.4, -5.1, F, P, { item: 'tin' })
  k.rect(2.5, -4.32, 4.1, -4.1, F, 2, '#3f464a|steel'); for (const u of [2.53, 3.3, 4.07]) k.rect(u - 0.03, -4.78, u + 0.03, -4.32, F, 2, '#3f464a|steel'); k.rect(2.5, -4.78, 4.1, -4.32, F + 1.9, 0.1, '#3f464a|steel'); k.rect(2.56, -4.335, 4.04, -4.325, F + 0.2, 1.65, '#e8f3f5', { bag: k.glow }); each(4, (j) => { k.rect(2.56, -4.74, 4.04, -4.34, F + 0.12 + j * 0.42, 0.02, '#dfe5e6|steel'); each(11, (i) => i !== 5 && k.prop(((i / 3) | 0) % 2 ? 'juice' : 'tall_bottle', 2.64 + i * 0.132, -4.6, F + 0.14 + j * 0.42, 0, { a: ['#e8a33a', '#d9596b', '#7fae5a', '#e8edf0'][(((i / 3) | 0) + j) % 4] })) }); k.rect(2.56, -4.8, 4.04, -4.785, F + 0.12, 1.75, '#cfe0e4', { bag: k.glass }); k.use('pick', 3.3, -5.4, F, P, { item: 'juice' })
  for (const [u, v, c] of [[6.9, -7.6, '#b8362c'], [7.6, -5.9, '#b8362c'], [2.2, -9.6, '#27415e'], [2.2, -7, '#2f6f9a'], [6.4, -9.2, '#27415e']]) k.hang('dome', u, v, F + 1.85, 0.21, c + '|glaze', 0.75)
  // kitchen and indoor tables: likely, not seen
  stoves(k, 5.85, 8.85, 1.08); k.rect(5.85, -3.7, 6.5, 0.1, F, 0.9, '#c4c8c9|steel'); each(3, (i) => k.prop(['plates', 'pot', 'bowl'][i], 6.15, -3.2 + i * 1.1, F + 0.9, 0)); k.rect(7.4, -2.5, 8.2, -0.95, F, 0.9, '#d3d6d6|steel'); k.box(7.72, -1.65, F + 0.9, 0.34, 0.5, 0.025, '#b98a55|wood'); k.prop('loaf', 7.72, -1.75, F + 0.925, 0.6); dish(k, 7.85, -2.25, F + 0.9, 1); dish(k, 7.85, -1.15, F + 0.9, 4)
  for (const [u, v, r] of [[1.5, -11, 0], [1.5, -8.9, 0], [1.5, -6.8, 0], [4, -11, 0], [3.5, -6.6, 0.5], [3.7, -8.8, 0.8]]) { k.table(u, v, F, 0.72, 0.72, { r, ends: 1, col: '#a97c50', chairs: '#c9a878' }) } for (const [u, v] of [[0.75, -5.6], [4.8, -10.4]]) { k.prop('planter', u, v, F, 0, { a: '#f4f1ea', s: 0.85 }); k.plant('bird', u, v, F + 0.34, 0.6) }
  }
  // the taller block behind and the low side roofs: outside only
  const T = [[-4.4, -8], [0.3, -8], [0.3, -3.95], [5.6, -3.95], [5.6, 1.5], [7.7, 1.5], [7.7, 8.8], [-4.4, 8.8]]; T.forEach((p, i) => { const q = T[(i + 1) % T.length]; k.wall(...p, ...q, 0.04, 4.95, BOARD, B); const L = Math.hypot(q[0] - p[0], q[1] - p[1]), r = Math.atan2(q[1] - p[1], q[0] - p[0]); k.box((p[0] + q[0]) / 2, (p[1] + q[1]) / 2, 4.95, L + 0.3, 0.32, 0.1, '#6d7a72', { r }) })
  k.sheet([[-4.3, 8.7, 4.6], [1.6, 2.8, 4.9], [1.6, -3.9, 4.9], [0.3, -3.9, 4.8], [0.3, -7.9, 4.8], [-4.3, -7.9, 4.6]], '#b9c0bf', 'v'); k.sheet([[-4.3, 8.7, 4.6], [7.6, 8.7, 4.6], [1.6, 2.8, 4.9]], '#c3c9c7'); k.sheet([[7.6, 8.7, 4.6], [7.6, 1.6, 4.6], [1.6, 1.6, 4.9], [1.6, 2.8, 4.9]], '#b9c0bf', 'v'); k.sheet([[1.6, 1.6, 4.9], [5.5, 1.6, 4.7], [5.5, -3.9, 4.7], [1.6, -3.9, 4.9]], '#bcc3c1', 'v')
  k.slab(T.map(([u, v]) => [1.6 + (u - 1.6) * 0.985, 0.4 + (v - 0.4) * 0.985]), 0.04, 0.5, '#dcd6c6')
  k.wall(-8, -8, -8, 4, 0.04, 2.5, BOARD, B); k.wall(-8, 4, -4.4, 4, 0.04, 2.5, BOARD, B); k.sheet([[-8.2, -8, 2.55], [-4.4, -8, 3.1], [-4.4, 4.2, 3.1], [-8.2, 4.2, 2.55]], TIN, 'v'); k.rect(-7.9, -8, -4.5, 3.9, 0.04, 0.4, '#dcd6c6')
  k.rect(-8.2, -14.2, 0.2, -8.1, 0.04, F - 0.04, DECK, { deck: 0.16 }); k.rect(-8.4, -14.4, 0.1, -8, 2.75, 0.22, '#e9e6dc', { top: '#9aa5a3' }); for (const u of [-8, -4, -0.1]) k.box(u, -14, F, 0.12, 0.12, 2.45, '#fbfaf5'); k.rail([[-8, -8.1], [-8, -14], [-1.2, -14]], F, 0.95, '#fbfaf5')
  // front roofs
  const e = 3.02, p = 5.05; k.sheet([[0.2, -10.3, e - 0.1], [9.4, -10.3, e - 0.1], [3.6, -6.3, p]], TIN); k.sheet([[9.4, -10.3, e - 0.1], [9.4, 1.4, e - 0.1], [5.65, 1.4, 4.25], [5.65, -4, 4.25], [3.6, -4, p], [3.6, -6.3, p]], '#97a4a0', 'v'); k.sheet([[0.2, -10.3, e - 0.1], [3.6, -6.3, p], [3.6, -4, p], [0.3, -4, 3.9]], TIN, 'v')
  for (const s of [-1, 1]) k.sheet([[2.8 + s * 2.85, -12.45, e - 0.12], [2.8, -12.45, 4.4], [2.8, -7.55, 4.4], [2.8 + s * 2.85, -10.25, e - 0.12]], s > 0 ? '#97a4a0' : TIN, 'v'); k.cut.tri([0.4, -12.08, F + W], [5.2, -12.08, F + W], [2.8, -12.08, 4.3], BOARD, [[(F + W) / 0.19, 0.2], [(F + W) / 0.19, 0.2], [4.3 / 0.19, 0.2]])
  for (const s of [-1, 1]) { const a = [2.8, 4.44], b = [2.8 + s * 2.9, 2.93]; k.cut.quad([a[0], -12.47, a[1]], [b[0], -12.47, b[1]], [b[0], -12.47, b[1] - 0.2], [a[0], -12.47, a[1] - 0.2], '#fbfaf5') }
  k.cut.tri([2.5, -7.55, 4.42], [4.7, -7.55, 4.42], [3.6, -7.3, 5.15], BOARD); k.sheet([[2.4, -7.65, 4.38], [3.6, -7.65, 5.2], [3.6, -5.6, 5.2], [2.4, -6, 4.6]], TIN, 'v'); k.sheet([[4.8, -7.65, 4.38], [3.6, -7.65, 5.2], [3.6, -5.6, 5.2], [4.8, -6, 4.6]], '#97a4a0', 'v')
  k.box(3.6, -4.9, 5.05, 1.15, 1.15, 0.85, '#e8e2d2', { rib: 0.12 }); k.cyl(1.9, -7.1, 4, 0.17, 0.75, '#557060'); k.cyl(film ? 8.66 : 7, -1.4, film ? 3.06 : 3.7, 0.22, 0.9, film ? '#c9cdcd|steel' : '#c9cdcd')
  const solar = (a, b, c, d) => { k.cut.quad(a, b, c, d, film ? '#1a2536|photovoltaic' : '#1f2c44') }; for (let i = 0; i < 3; i++) solar([3.3, -11.9 + i * 1.1, 4.22], [5.2, -11.9 + i * 1.1, 3.23], [5.2, -10.9 + i * 1.1, 3.23], [3.3, -10.9 + i * 1.1, 4.22]); for (let i = 0; i < 4; i++) solar([6.2, -4.6 + i * 1.15, 4.17], [8.2, -4.6 + i * 1.15, 3.44], [8.2, -3.55 + i * 1.15, 3.44], [6.2, -3.55 + i * 1.15, 4.17])
  film?.ridgeVent?.(k,3.6,-4.9,5.05)
  // porch and servery awning
  k.rect(5.2, -13.9, 9.6, -10.1, 2.7, 0.16, '#fbfaf5'); k.sheet([[5.1, -14, 2.87], [9.7, -14, 2.87], [5.9, -10.2, 3.4], [5.1, -10.2, 3.4]], TIN); k.sheet([[9.7, -14, 2.87], [9.7, -10.2, 2.87], [5.9, -10.2, 3.4]], '#97a4a0', 'v'); for (const [u, v] of [[5.4, -13.65], [9.35, -13.65]]) k.box(u, v, F, 0.12, 0.12, 2.4, '#fbfaf5')
  k.sheet([[9.05, -9.3, 3.0], [9.05, -4.7, 3.0], [10.8, -4.7, 2.62], [10.8, -9.3, 2.62]], '#a5aeaa', 'v'); for (const v of [-9.2, -4.8]) k.box(10.68, v, F, 0.11, 0.11, 2.32, green); k.box(10.7, -7, 2.28, 0.06, 4.2, 0.4, '#f7f4ea')
  k.sign('THE TOP SHOP', 10.75, -7, 2.29, 4, 0.38, 0, { ink: '#5f9068', back: '#f7f4ea' }); k.sign('TOP SHOP', 2.8, -12.1, 3.12, 2.3, 0.46, 1, { ink: '#c99a35' })
  film?.cafe?.(k, shelves, pastries)
}

// Three Blue Ducks at URBNSURF. Every wall, bench and table comes from Pattern Studio's published ground floor and mezzanine plans; px, py are positions on that drawing.
function ducks(k, film) {
  const U = (x) => (x - 64) / 34.3, V = (y) => -(y - 250) / 34.8, H = 6.9, M = 3.5, steel = '#c3c6c4', wood = '#a9764c|wood', char = '#3a3532|wood', brick = '#c9c5bb|brick', dark = '#5e3226|wood', ss = '#c4c8c9|steel', hide = '#7a3f2c|leather', oak = '#8a6040', S = { rib: 0.28 }, at = (x, y) => [U(x), V(y)], R = (a, b, c, d, y, h, col, o) => k.rect(U(a), V(b), U(c), V(d), y, h, col, o), wall = (a, b, c, d, h, col, o) => k.wall(...at(a, b), ...at(c, d), 0.12, h, col, o), m = 1 / 34.3
  k.lay = 'dine'; k.chairs = 'chair_mid'; k.stools = 'stool_ring'; k.seatCol = '#94643f'; k.napkin = '#4b5560'
  k.outside(() => {
    k.slab([at(-20, 215), at(1420, 215), at(1420, 1150), at(1175, 1165), at(960, 1222), at(640, 1312), at(560, 1328), at(430, 1298), at(235, 1232), at(-20, 1150)], -3, 0.05, '#d3cbb9', '#a9a08b')
    // terrace
    for (const x of [478, 663, 850]) k.table(...at(x, 990), 0.05, 2, 0.8, { side: 2, ends: 1, col: wood }); for (const x of [569, 756]) k.table(...at(x, 990), 0.05, 0.8, 0.8, { side: 1, ends: 1, r: Math.PI / 4, col: wood }); R(350, 950, 383, 1033, 0.05, 0.9, brick, { board: 0.12 }); R(943, 950, 976, 1033, 0.05, 0.9, brick, { board: 0.12 })
    for (const x of [490, 576, 750, 838]) k.picnic(...at(x, 1113), 0.05, 1.9, Math.PI / 2, wood); for (const x of [370, 955]) { R(x - 14, 1088, x + 14, 1138, 0.05, 0.4, wood); for (const s of [-1, 1]) R(x + s * 40 - 9, 1075, x + s * 40 + 9, 1150, 0.05, 0.6, '#7d8a86') }
    k.cyl(...at(663, 1115), 0.05, 0.8, 0.42, '#8d8778'); k.cyl(...at(663, 1115), 0.47, 0.5, 0.06, '#e2873c', { bag: k.glow }); k.cyl(...at(211, 1075), 0.05, 1.15, 0.45, '#8d8778'); k.plant('broad', ...at(211, 1075), 0.4, 1.7); for (let i = 0; i < 8; i++) { const a = (i / 8) * 6.283; k.cyl(U(211) + Math.cos(a) * 1.9, V(1075) + Math.sin(a) * 1.9, 0.05, i % 2 ? 0.2 : 0.3, i % 2 ? 0.45 : 0.7, wood, { n: 10 }) }
    R(425, 1187, 715, 1217, 0.05, 0.95, '#7a5236|wood', { deck: 0.2 }); for (let i = 0; i < 10; i++) k.stool(U(452 + i * 26.5), V(1178), 0.05, '#a9764c', 0.6); for (let i = 0; i < 6; i++) k.cyl(U(455 + i * 46), V(1231), 0.05, 0.3, 0.45, wood, { n: 10 })
    k.rail([at(235, 1225), at(430, 1290), at(560, 1320), at(640, 1305), at(960, 1215), at(1175, 1160)], 0.05, 1.05, '#4a3a30', { gap: 1.2, top: '#7a5236|wood' })
    for (const [x, y] of [[40, 1225], [1065, 1236], [14, 857], [1418, 1234], [180, 235], [494, 235], [877, 238], [1231, 235]]) k.plant(x > 900 ? 'gum' : 'broad', ...at(x, y), 0, 1.9); for (let i = 0; i < 12; i++) k.plant(i % 3 ? 'sage' : 'agave', U(250 + i * 78), V(1300 + (i % 3) * 14 - Math.abs(i - 5) * 9), -0.05, 0.75)
  })
  // lined with dark timber, under a black ceiling on steel beams
  { const line = (a, b, c, d, y, h) => R(a, b, c, d, y, h, dark, { rib: 0.3 }); line(359, 343, 967, 344.5, 0.13, 3.3); line(1279.5, 520, 1282, 866, 2.6, 3.95); line(976, 343, 1282, 344.5, 0.13, 6.4); line(359, 864.4, 1282, 866, 3.42, 3.1); R(1279.5, 520, 1282, 866, 0.13, 2.4, '#e9e7e0|tile'); R(154, 344.6, 1279, 864, 6.62, 0.05, '#2c2826', {}); for (let i = 0; i < 8; i++) R(200 + i * 140, 346, 207 + i * 140, 862, 6.34, 0.26, '#26282a|steel') }
  k.rect(U(150), V(340), U(1388), V(515), 0.05, 0.07, '#68676a|concrete'); k.rect(U(150), V(515), U(1285), V(869), 0.05, 0.07, '#68676a|concrete')
  // shell: corrugated steel, timber-framed glass to the terrace
  const doors = (a, b) => [(a - 0) * m, (b - 0) * m, 0, 3.1, '#7b4427']; wall(150, 340, 1388, 340, H - 0.12, steel, S); wall(150, 869, 150, 340, H - 0.12, steel, S); wall(1388, 340, 1388, 515, H - 0.12, steel, S); wall(1388, 515, 1285, 515, H - 0.12, steel, S); wall(1285, 515, 1285, 869, H - 0.12, steel, S)
  wall(150, 869, 355, 869, H - 0.12, steel, S); wall(355, 869, 970, 869, H - 0.12, steel, { ...S, holes: [doors(8, 200), doors(215, 405), doors(420, 605)] }); wall(970, 869, 1285, 869, H - 0.12, steel, { ...S, holes: [[0.3, 5.4, 1, 2.6, '#7b4427']] })
  // containers and cool rooms at the back, lockers at the side
  for (const [a, b, c, d, col] of [[350, 250, 766, 334, '#59686b'], [770, 250, 975, 334, '#59686b'], [1088, 250, 1170, 455, '#d9dcda'], [1180, 250, 1262, 352, '#d9dcda'], [64, 395, 146, 810, '#8f9a98']]) { wall(a, b, c, b, 2.5, col, S); wall(c, b, c, d, 2.5, col, S); wall(c, d, a, d, 2.5, col, S); wall(a, d, a, b, 2.5, col, S); R(a, b, c, d, 2.6, 0.08, col); R(a, b, c, d, 0.05, 0.05, '#bdb8ad') }
  // toilets
  const thin = { t: 0.09 }, pale = '#e6e2d8'; wall(313, 340, 313, 797, 2.8, pale, thin); wall(355, 340, 355, 869, 2.8, dark, { rib: 0.3 }); wall(150, 570, 313, 570, 2.8, pale, thin); wall(247, 463, 247, 525, 2.8, pale, thin); wall(247, 525, 313, 525, 2.8, pale, thin); wall(155, 734, 313, 734, 2.1, pale, thin); for (let i = 0; i < 6; i++) wall(155 + i * 31.6, 734, 155 + i * 31.6, 797, 2.1, pale, thin); wall(155, 797, 313, 797, 2.8, pale, thin); wall(155, 406, 250, 406, 2.1, pale, thin); for (let i = 1; i < 4; i++) wall(155 + i * 31.6, 345, 155 + i * 31.6, 406, 2.1, pale, thin); wall(247, 614, 313, 614, 2.1, pale, thin); wall(247, 614, 247, 677, 2.1, pale, thin); wall(247, 677, 313, 677, 2.1, pale, thin)
  for (let i = 0; i < 5; i++) k.box(U(171 + i * 31.6), V(782), 0.12, 0.38, 0.6, 0.42, '#fbfbf8|glaze'); for (let i = 0; i < 3; i++) k.box(U(172 + i * 31), V(356), 0.12, 0.38, 0.6, 0.42, '#fbfbf8|glaze'); R(157, 458, 174, 565, 0.8, 0.15, '#fbfbf8|glaze'); R(157, 575, 174, 684, 0.8, 0.15, '#fbfbf8|glaze')
  // bar
  const P = Math.PI, each = (n, f) => { for (let i = 0; i < n; i++) f(i) }, slabTop = '#d6d0c3|concrete', put = (m, x, y, h, r, o) => k.prop(m, ...at(x, y), h, r, { solid: false, ...o })
  R(473, 345, 925, 372, 0.12, 0.95, char, { rib: 0.15 }); R(471, 345, 927, 374, 1.07, 0.04, slabTop); R(510, 410, 928, 442, 0.12, 1.08, char, { rib: 0.15 }); R(510, 442.2, 928, 445, 0.12, 1.06, brick); R(507, 407, 931, 449, 1.2, 0.045, slabTop); R(452, 410, 475, 517, 0.12, 1.08, brick); R(449, 407, 478, 520, 1.2, 0.045, slabTop); R(400, 408, 432, 517, 0.12, 0.95, ss)
  put('espresso', 585, 358, 1.11, 0, { a: '#2a2b2d' }); put('grinder', 562, 358, 1.11, 0); put('grinder', 608, 358, 1.11, 0); put('taps', 680, 425, 1.245, 0); put('till', 885, film?.interactive ? 418 : 421, 1.245, P); put('shaker', 806, 418, 1.245, 0); put('bucket', 770, 428, 1.245, 0); put('bowl', 748, 428, 1.245, 0); put('fruit', 748, 428, 1.26, 0); for (const x of [530, 545, 632, 650, 720]) put(x > 600 ? 'glasses' : 'cup_stack', x, 420, 1.245, 0); each(5, (i) => put('plates', 415, 420 + i * 20, 1.07, 0)); put('posy', 520, 432, 1.245, 0, { s: 1.7 }); put('basket', 463, 440, 1.245, 0); put('menu', 463, 470, 1.245, 0.2); put('menu', 463, 482, 1.245, -0.1); each(4, (i) => put(i % 2 ? 'glasses' : 'tumblers', 700 + i * 40, 358, 1.11, 0))
  each(3, (j) => { R(500, 345, 900, 353, 1.65 + j * 0.45, 0.035, wood); R(501, 352.5, 899, 353.2, 1.63 + j * 0.45, 0.012, '#ffd9a0', { bag: k.glow }); row(k, U(505), U(895), V(349), 1.685 + j * 0.45, 0.115, j) })
  k.stand(...at(585, 387), 0.12, P, { use: 'coffee' }); k.stand(...at(680, 399), 0.12, 0, { use: 'pull', item: 'beer' }); k.stand(...at(800, 398), 0.12, 0, { use: 'shake', item: 'shaker' }); k.stand(...at(885, 398), 0.12, 0, { use: 'till' }); k.stand(...at(416, 392), 0.12, 0); k.use('order', ...at(885, 466), 0.12, P); for (const x of [560, 660, 760, 860]) k.hang('drop', ...at(x, 428), 2.15, 0.12, undefined, 1.2)
  // stairs up to the mezzanine
  for (let i = 0; i < 16; i++) R(515 - (i + 1) * 9.6, 521, 515 - i * 9.6, 562, 0.12 + (i * (M - 0.3)) / 16, 0.07, wood); k.rail([at(515, 563), at(360, 563)], 0.12, 1, '#b7bbba', { gap: 0.4 })
  // brick fireplace bench with its flue
  R(586, 543, 842, 563, 0.12, 1.15, brick, { board: 0.12, top: '#cfc7b8' }); R(632, 540, 698, 572, 0.12, 1.4, brick, { board: 0.12 }); R(640, 571, 690, 574, 0.35, 0.6, '#1b1917'); R(646, 573.8, 684, 574.8, 0.37, 0.05, '#f08a35', { bag: k.glow }); for (let i = 0; i < 7; i++) k.cyl(U(649 + i * 5.4), V(576), 0.42, 0.075, 0.2 + ((i * 5) % 7) * 0.035, i % 2 ? '#ffb347' : '#f0702a', { r2: 0.008, n: 8, bag: k.glow }); k.cyl(...at(665, 556), 1.5, 0.22, H - 1.5, '#d2d5d4'); each(6, (i) => k.stool(U(716 + i * 23), V(536), 0.12, '#a9764c', 0.66, 0)); R(583, 540, 632, 566, 1.27, 0.03, slabTop); R(698, 540, 845, 566, 1.27, 0.03, slabTop); k.top(U(771), V(553), 1.3, 0, 4.2, 0.7); k.tops.at(-1).bare = true; each(6, (i) => put('candle', 590 + i * 8, 553 + (i % 2) * 6, 1.3, 0, { s: [1, 1 + (i % 3) * 0.5, 1] })); each(7, (i) => k.pole(U(650 + (i % 2)), V(577 + (i % 3) * 2), 0.42 + i * 0.03, U(680 - (i % 2)), V(577 + ((i + 1) % 3) * 2), 0.44 + i * 0.03, 0.03, '#4a3020|wood'))
  each(8, (i) => k.pole(U(590 + (i % 4) * 9), V(565.5), 0.2 + ((i / 4) | 0) * 0.17, U(590 + (i % 4) * 9), V(545), 0.2 + ((i / 4) | 0) * 0.17, 0.07, '#8a6a4a|wood'))
  // dining room: booths on a timber step, long tables, a planted bench, big metal pendants
  R(356, 613, 476, 798, 0.12, 0.1, '#94704e|wood', { deck: 0.14 }); for (const y of [667, 746]) { k.table(...at(414, y), 0.22, 1.75, 0.78, { col: oak }); for (const s of [-1, 1]) bank(k, U(414) - 0.9, U(414) + 0.9, V(y + s * 22), hide, -s, 'channel', 0.22); k.hang('dome', ...at(414, y), 2, 0.24, '#8f9290|steel', 1.2) }
  for (const y of [632, 711, 789]) { k.table(...at(656, y), 0.12, 2.6, 0.95, { side: 4, ends: 1, col: oak }); for (const x of [549, 763]) k.table(...at(x, y), 0.12, 0.85, 0.85, { side: 1, ends: 1, r: y === 711 ? 0 : P / 4, col: oak }) }
  R(874, 616, 896, 797, 0.12, 1.15, dark, { rib: 0.2 }); R(858, 616, 874, 797, 0.12, 0.28, hide); each(6, (i) => { const y = 633 + i * 29.5; put('pad', 864.5, y, 0.4, -P / 2, { s: [0.86, 0.17, 0.48], a: hide }); each(3, (j) => put('pad', 872, y - 10 + j * 10, 0.53, -P / 2, { s: [0.3, 0.62, 0.14], a: hide })); k.seat(...at(863, y), 0.12, -P / 2, 0.45); k.table(...at(838, y), 0.12, 0.62, 0.62, { col: oak }); k.chair(...at(818, y), 0.12, P / 2) }); R(876, 616, 890, 797, 1.27, 0.1, '#5a4a38'); for (let i = 0; i < 7; i++) k.plant('fern', U(883), V(626 + i * 27), 1.32, 0.42)
  for (const y of [672, 750]) for (const x of [549, 610, 702, 763]) k.hang('dome', ...at(x, y), 2.55, 0.34, '#8f9290|steel', 3.4); each(3, (i) => k.art([PICS.surf, PICS.sea, PICS.dunes][i], U(355) + 0.12, V([585, 706, 822][i]), 1.12, 0.8, 0.62, P / 2, { view: !i, floor: 0.12 }))
  // open kitchen
  wall(970, 520, 970, 869, 1.15, char, { rib: 0.15 }); R(975, 517, 1000, 840, 0.12, 0.95, ss); k.cyl(...at(1068, 547), 0.12, 0.95, 0.9, '#8a8378|brick'); k.cyl(...at(1068, 547), 1.02, 0.95, 0.75, '#e9e5da|chalk', { r2: 0.35 }); k.box(U(1068), V(576), 1.1, 0.5, 0.1, 0.25, '#f08a35', { bag: k.glow }); R(1038, 578, 1070, 805, 0.12, 0.92, ss); R(1080, 578, 1110, 805, 0.12, 0.92, ss); R(1150, 515, 1215, 695, 0.12, 0.92, ss); R(1150, 730, 1205, 855, 0.12, 0.92, ss); R(1255, 560, 1280, 850, 0.12, 0.92, ss); R(1003, 843, 1140, 865, 0.12, 0.92, ss); for (const y of [610, 670, 730]) { R(1042, y, 1066, y + 34, 1.04, 0.05, '#232325|steel'); put('pan', 1054, y + 9, 1.09, -1.2); put('pot', 1054, y + 25, 1.09, 0.4) } each(7, (i) => { const y = 535 + i * 45; if (i % 3 === 2) put('plates', 987, y, 1.07, 0); else dish(k, ...at(985, y), 1.07, i) }); each(5, (i) => put(['bowl', 'plates', 'pot', 'crate_fruit', 'loaf'][i], 1095, 595 + i * 45, 1.04, i, { a: '#c8412f', s: i === 3 ? 0.5 : 0.9 })); each(4, (i) => put(['crate_fruit', 'loaf', 'bowl', 'plates'][i], 1185, 540 + i * 42, 1.04, 0, { a: '#7fa34a', s: i ? 0.9 : 0.5 })); each(6, (i) => put(i % 2 ? 'plates' : 'pot', 1267, 580 + i * 48, 1.04, 0)); each(3, (i) => put('loaf', 1020 + i * 14, 854, 1.04, i))
  k.stand(...at(1014, 612), 0.12, -P / 2, { use: 'plate', item: 'tongs' }); k.stand(...at(1014, 748), 0.12, -P / 2, { use: 'plate', item: 'knife' }); k.stand(...at(1025, 682), 0.12, P / 2, { use: 'cook', item: 'pan' }); k.stand(...at(1136, 640), 0.12, P / 2, { use: 'plate', item: 'knife' }); for (const y of [560, 640, 720, 800]) k.hang('cone', ...at(987, y), 1.95, 0.13, '#8f9290|steel', 1.6)
  R(1235, 355, 1259, 455, 0.12, 0.92, ss); R(1295, 430, 1350, 455, 0.12, 0.92, ss)
  // mezzanine: an L over the toilets and the bar
  const F = M + 0.15; R(155, 345, 355, 865, M, 0.15, '#94704e|wood', { deck: 0.14 }); R(355, 345.4, 967.3, 440, M, 0.15, '#94704e|wood', { deck: 0.14 }); R(515, 440, 967.3, 520, M, 0.15, '#94704e|wood', { deck: 0.14 }); k.rail([at(355, 860), at(355, 575)], F, 1.05, '#b7bbba', { gap: 0.22, top: wood }); k.rail([at(515, 520), at(970, 520)], F, 1.05, '#b7bbba', { gap: 0.22, top: wood }); wall(970, 345, 970, 520, H - 0.12, dark, { rib: 0.3 })
  bank(k, U(432), U(966), V(357.5), hide, 1, 'channel', F); for (const x of [490, 600, 662, 724, 804, 867, 930]) { k.table(...at(x, 382), F, x === 490 ? 1.6 : 1.05, 0.7, { col: oak }); for (const s of x === 490 ? [-20, 0, 20] : [-9, 9]) k.chair(...at(x + s, 402), F, Math.PI) }
  for (const x of [511, 696, 883]) k.table(...at(x, 464), F, 1.7, 0.8, { side: 2, ends: 1, col: oak }); for (const x of [603, 790]) k.table(...at(x, 464), F, 0.8, 0.8, { side: 1, ends: 1, r: Math.PI / 4, col: oak })
  R(158, 415, 317, 435, F, 1.08, char, { rib: 0.15 }); R(156, 412, 320, 439, F + 1.08, 0.045, slabTop); R(160, 347, 340, 368, F, 0.95, char); row(k, U(165), U(335), V(354), F + 0.95, 0.115, 2); put('glasses', 200, 424, F + 1.125, 0); put('tumblers', 230, 424, F + 1.125, 0); put('bucket', 280, 424, F + 1.125, 0); wall(424, 345, 424, 440, H - 0.12, dark, thin); for (const x of [212, 258]) k.table(...at(x, 505), F, 0.75, 0.75, { side: 1, ends: 1, r: Math.PI / 4, col: oak }); for (const y of [585, 778]) { R(171, y - 48, 297, y + 52, F, 0.03, '#a79f8c|carpet'); round(k, ...at(234, y), 0.42, 0.4, oak, { base: 'tulip', y: F + 0.03 }); sofa(k, ...at(234, y - 32), 0, 2, hide, { y: F + 0.03 }); for (const s of [-1, 1]) arm(k, ...at(234 + s * 26, y + 34), P - s * 0.45, '#5f7480', 'arm_open', F + 0.03) } k.table(...at(233, 689), F, 2.6, 1, { side: 4, ends: 1, col: oak }); for (let i = 0; i < 9; i++) k.stool(U(334), V(628 + i * 24), F, '#a9764c', 0.66, P / 2)
  // roof with its solar panels, and the canopy over the terrace
  R(143, 333, 1395, 876, H, 0.28, '#f1f1ed'); for (let i = 0; i < 7; i++) for (const y of [410, 610]) R(235 + i * 160, y, 355 + i * 160, y + 165, H + 0.28, 0.1, '#24334d'); R(350, 869, 1375, 1036, 3.35, 0.18, '#e8e8e3'); for (let i = 0; i < 8; i++) R(372 + i * 123, 885, 478 + i * 123, 1020, 3.53, 0.08, '#33465e'); for (const x of [355, 561, 766, 970, 1175, 1365]) k.box(...at(x, 1030), 0.05, 0.14, 0.14, 3.3, '#d8d9d5')
}

const U0 = (x) => (x - 64) / 34.3, V0 = (y) => -(y - 250) / 34.8
export const FIT = {
  '55182e4b': { at: [0, 0], turn: -20, cuts: [1.5], levels: ['Outside', 'Inside'], from: 0.36, dist: 47, up: 0.6, aim: [4.2, -8.6], draw: topShop, solid: [[[[-4.4, -8], [0.3, -8], [0.3, -3.95], [5.6, -3.95], [5.6, 1.5], [7.7, 1.5], [7.7, 8.8], [-4.4, 8.8]], 4.9]], kind: 'cafe', staff: '#eba9b8', door: [6.2, -10.7], box: [-9, -18, 13, 9], paving: 0.07, bays: Array.from({ length: 6 }, (_, i) => [14.45, -12.62 + i * 2.55, i % 3 === 1 ? -Math.PI / 2 : Math.PI / 2]), zone: [[0.5, -11.9], [5.1, -11.9], [5.1, -9.9], [8.9, -9.9], [8.9, -4.1], [0.5, -4.1]], floor: 0.34, lamps: [[3, -8, 2.4], [7.4, -7, 2.4]], note: 'From the cafe’s photos and an NSW Government aerial. Kitchen, indoor tables and left side are guesses.' },
  '61f7f2eb': { at: [41.05, -55.69], turn: -49.6, cuts: [1.5, 4.95], levels: ['Outside', 'Ground floor', 'Mezzanine'], look2: [[15.5, -5.5], 25, 3.4], from: -0.72, dist: 72, up: 0.68, aim: [19, -13], draw: ducks, kind: 'restaurant', staff: '#2f3b46', door: [U0(420), V0(840)], box: [1, -23.5, 40, -1], zone: [[8.6, -2.8], [26.3, -2.8], [26.3, -17.7], [8.6, -17.7]], floor: 0.13, lamps: [[14, -12, 3], [21, -12, 3], [14, -5, 5.6]], note: 'Laid out from Pattern Studio’s published floor plans and photos. Heights are estimates.' },
}

// From the street by day, glass shows more of the sky and the buildings opposite than of the dim room behind it. Old panes are never quite flat.
const STREET = `
if (pane > .001) {
  vec3 face = normalize(inverseTransformDirection(normal, viewMatrix)+(vec3(grain(vWo*2.3),grain(vWo*2.3+9.),grain(vWo*2.3+17.))-.5)*.022), ray = reflect(normalize(vWo-cameraPosition), face);
  float way = atan(ray.z,ray.x)*7., roofs = .1+.24*mix(hash31(vec3(floor(way),3.,7.)),hash31(vec3(floor(way*2.7),5.,1.)),.4), open_ = smoothstep(roofs-.035,roofs+.035,ray.y);
  vec3 seen = (reflectedLight.indirectSpecular*7.+reflectedLight.directSpecular*.4)*mix(.13,1.,open_)*(.72+.56*grain(ray*vec3(4.,7.,4.)));
  float hides = mix(diffuseColor.a,.8+.2*pow(graze,3.),pane); outgoingLight = mix(outgoingLight,(seen+vec3(.008,.01,.011))/hides,pane); diffuseColor.a = hides;
}
`
// Window glass. veil: how much it also glows from outside after dark; pane: how much of the street it mirrors
const clearly = (mt, film) => { const veil = { value: 0 }, pane = { value: 0 }, was = mt.onBeforeCompile; mt.onBeforeCompile = (sh) => { was(sh); sh.uniforms.veil = veil; sh.uniforms.pane = pane; sh.fragmentShader = 'uniform float veil, pane;\n' + sh.fragmentShader.replace('int id = int(floor(vMat + .001))', 'int id = 7').replace('#include <opaque_fragment>', film ? SHEEN('.32', '.008', '.2', '+ veil').replace('#include <opaque_fragment>', STREET + '#include <opaque_fragment>') : SHEEN('.34', '.02', '.26', '+ veil')) }; mt.customProgramCacheKey = () => `glass${!!film}`; return { veil, pane } }
// a plain material that follows the lowered walls
export const lippy = (mt, air) => { if (!air) return mt; mt.onBeforeCompile = (sh) => { Object.assign(sh.uniforms, lipOf(air)); sh.vertexShader = 'varying vec3 vWo;\n' + sh.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nvWo = (modelMatrix * vec4(transformed, 1.)).xyz;'); sh.fragmentShader = LIP + 'varying vec3 vWo;\n' + sh.fragmentShader.replace('#include <color_fragment>', '#include <color_fragment>\nif (lipped(vWo)) discard;') }; mt.customProgramCacheKey = () => 'lippy'; return mt }
// Turns a finished drawing into meshes inside group g; anything that isn't "outside" is sliced off above the plane.
// solid: the colour things show where they're sliced through
export function mount(k, g, plane, keep, air, solid, exterior = false) {
  k.set(); const coat = (sh) => { sh.vertexShader = 'attribute vec2 st; attribute vec4 edge; attribute float mat; varying vec2 vSt; varying vec3 vWo, vLo; varying vec4 vEdge; varying float vMat;\n' + sh.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nvSt = st; vEdge = edge; vMat = mat; vLo = position; vWo = (modelMatrix * vec4(transformed, 1.)).xyz;'); painted(sh, air, solid) }
  const mesh = (bag, o, cast = true, cut = true) => { if (!bag.p.length) return null; const mt = keep(new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.88, side: THREE.DoubleSide, ...(cut ? { clippingPlanes: [plane], clipShadows: true } : {}), ...o })); mt.onBeforeCompile = coat; mt.customProgramCacheKey = () => `coat${solid || ''}`; const m = new THREE.Mesh(keep(bag.geometry()), mt); m.castShadow = cast; m.receiveShadow = true; if (!o?.transparent) m.renderOrder = 1; g.add(m); return m }  // people and furniture first, then the room behind them, then the building and the town: nothing is painted only to be covered
  mesh(k.cut); { const o = mesh(k.out, {}, true, false); if (o) o.material.defines.FLOCK = '' } const glass = mesh(k.glass, { transparent: true, opacity: 1, roughness: 0.12, emissive: '#ffb75e', emissiveIntensity: 0, depthWrite: false }, false), sheer = glass && clearly(glass.material, air?.film?.facades), glow = mesh(k.glow, { emissive: '#ffc06a', emissiveIntensity: 0.6 }, false), caps = k.caps.map((b) => { const m = mesh(b, { roughness: 1 }, false, false); if (m) m.visible = false; return m }), wares = stock(k.props, g, k.cuts.length ? plane : null, keep, air, plane)
  if (k.cuts.length && !exterior) for (const m of wares) m.userData.indoors = true
  for (const s of k.signs) {
    const c = document.createElement('canvas'), x = c.getContext('2d'); c.width = s.px || 1024; c.height = Math.max(8, Math.round((c.width * s.h) / s.w)); if (s.draw) s.draw(x, c.width, c.height); if (s.back) { x.fillStyle = s.back; x.fillRect(0, 0, c.width, c.height) } x.font = s.font.replace(/\d+px/, `${Math.round(c.height * 0.8)}px`); x.fillStyle = s.ink; x.textAlign = 'center'; x.textBaseline = 'middle'; x.fillText(s.text, c.width / 2, c.height * 0.53, c.width * 0.94)
    const t = keep(new THREE.CanvasTexture(c)); t.colorSpace = THREE.SRGBColorSpace; t.anisotropy = 8; const m = new THREE.Mesh(keep(new THREE.PlaneGeometry(s.w, s.h)), lippy(keep(new THREE.MeshStandardMaterial({ map: t, alphaTest: s.soft ? 0.004 : s.back ? 0 : 0.45, ...(s.soft ? { transparent: true, depthWrite: false } : {}), roughness: s.rough ?? 0.9, ...(s.bright ? { emissiveMap: t, emissive: '#ffffff', emissiveIntensity: s.bright } : {}), clippingPlanes: [plane] })), air)); m.receiveShadow = true; m.position.set(s.u, s.y + s.h / 2, -s.v); m.rotation.y = s.rot ?? (s.face ? 0 : Math.PI / 2); if (s.upright) m.rotateZ(Math.PI / 2); g.add(m)
  }
  // nothing is left hanging in the air once the walls are cut: plants above that go with them
  const rooted = (p) => !k.cuts.length || p.y < k.cuts[0] - 0.1, set = (L) => L.map((p) => ({ ...p, x: p.u, z: -p.v })), low = k.plants.filter(rooted), up = air?.film?.foliage ? k.plants.filter((p) => !rooted(p)) : []
  if (low.length) g.add(grove(set(low), keep, air, null, exterior)); if (up.length) g.add(grove(set(up), keep, air, null, exterior, plane))
  let dark = 0, inside = false, outer = false
  // street: these are outside windows, looked at from the street
  return { glass, glow, caps, wares, within(on) { inside = on; this.dusk(dark) }, street(on) { if (outer === on) return; outer = on; this.dusk(dark) }, dusk(n) { dark = n; if (glass) { glass.material.emissiveIntensity = inside ? 0 : n * 0.8; sheer.veil.value = inside ? 0 : n * 0.22; sheer.pane.value = outer && !inside ? Math.max(0, 1 - n * 1.4) : 0 } lit.value = 0.75 + n * 1.5; if (glow) glow.material.emissiveIntensity = 0.6 + n * 1.4 } }
}

export function fitout(id, G, scene, keep, night, line, air, film) {
  const f = FIT[id.slice(0, 8)]; if (!f) return null
  const k = new Kit(f.cuts), g = new THREE.Group(), r = (f.turn * Math.PI) / 180, plane = new THREE.Plane(new THREE.Vector3(0, -1, 0), G + 12); f.draw(k, film); g.position.set(f.at[0], G, -f.at[1]); g.rotation.y = r; scene.add(g)
  const spot = ([u, v], y = 0) => { const p = new THREE.Vector3(u, y, -v).applyAxisAngle(new THREE.Vector3(0, 1, 0), r); return p.add(g.position) }
  const made = mount(k, g, plane, keep, air), caps = made.caps, put = ([u, v]) => [f.at[0] + u * Math.cos(r) - v * Math.sin(r), f.at[1] + u * Math.sin(r) + v * Math.cos(r)]
  const lamps = f.lamps.map(([u, v, y]) => { const l = new THREE.PointLight('#ffd6a6', 0, 16, 1.6); l.position.set(u, y, -v); g.add(l); return l })
  const ring = f.zone.map((p) => { const q = spot(p); return [q.x, -q.z] }), lg = keep(new THREE.BufferGeometry().setFromPoints([...f.zone, f.zone[0]].map(([u, v]) => new THREE.Vector3(u, f.floor + 0.03, -v)))), edge = new THREE.Line(lg, keep(new THREE.LineBasicMaterial({ color: line, depthTest: false, transparent: true, toneMapped: false }))); edge.renderOrder = 6; g.add(edge)
  // parts nobody has seen inside are shown solid where they're cut through
  const lids = (f.solid || []).map(([q, top]) => { const B = new Blocks(); B.cap(ccw(q), 0, 1); const o = new THREE.Mesh(keep(B.geometry()), hatched(keep, '#b3a896')); o.receiveShadow = true; g.add(o); return [o, top] })
  let want = 12, high = 12, level = 0, plain = false
  return {
    bulbs: lamps, clean(on) { plain = on; edge.visible = level === 1 && !plain },
    ...f, kit: k, rot: r, spot: (u, v, y) => spot([u, v], y), bays: (f.bays || []).map(([u, v, a, stay]) => [...put([u, v]), a + r, stay, f.paving]), doors: [put(f.door)], get cut() { return high },
    ring, near: [spot(f.look?.[0] || [(Math.min(...f.zone.map((p) => p[0])) + Math.max(...f.zone.map((p) => p[0]))) / 2, (Math.min(...f.zone.map((p) => p[1])) + Math.max(...f.zone.map((p) => p[1]))) / 2], 0.8), f.look?.[1] || 27], upper: f.look2 && [spot(f.look2[0], f.look2[2]), f.look2[1]], aim: spot(f.aim, 1.4), mid: spot(f.aim), inside: (x, y) => { const c = spot([(Math.min(...f.zone.map((p) => p[0])) + Math.max(...f.zone.map((p) => p[0]))) / 2, (Math.min(...f.zone.map((p) => p[1])) + Math.max(...f.zone.map((p) => p[1]))) / 2]); return Math.hypot(x - c.x, y + c.z) < f.dist * 0.42 },
    open(n, now, whole) { made.within(!!whole); level = whole ? 0 : n; edge.visible = level === 1 && !plain; want = level ? f.cuts[n - 1] : 9; if (high > 9) high = 9; if (now) { high = want; plane.constant = G + high; caps.forEach((m, i) => { if (m) m.visible = level === i + 1 }) } },
    // moves the slice; says whether shadows need drawing again
    step(dt) { lids.forEach(([o, top]) => { o.visible = high < top; o.position.y = high - 0.01 }); if (Math.abs(high - want) < 0.004) { caps.forEach((m, i) => { if (m) m.visible = level === i + 1 }); return false } const d = want - high; high = Math.abs(d) < 0.02 ? want : high + d * Math.min(1, dt * 3.4) + Math.sign(d) * dt * 0.4; if (Math.sign(want - high) !== Math.sign(d)) high = want; plane.constant = G + high; caps.forEach((m) => { if (m) m.visible = false }); return true },
    dusk(n) { lamps.forEach((l) => { l.intensity = 26 * n }); made.dusk(n) },
  }
}
