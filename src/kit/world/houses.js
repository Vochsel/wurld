// The houses and shops round about: a real roof on every pitched one, and whatever stands in front of the near ones.
// The map only gives an outline, a height and whether the roof is pitched. Everything else here is a rule, made to look like the country it's in.
import * as THREE from 'three'
import { areaOf, inset, inside, pairs } from '../geo.js'
import { carriage } from './street.js'

export const TILE = 1, IRON = 2, SHINGLE = 3, PANEL = 4
const FOOTPATH = 3.1  // from the kerb to the front fence

// What roofs are made of: how common, and in which colours.
const ROOFS = {
  AU: [[TILE, 0.5, ['#97583f', '#a3654b', '#89503e', '#7a584a', '#a76f51']], [TILE, 0.12, ['#6c6863', '#7a7671']], [IRON, 0.38, ['#8f9698', '#a2a7a5', '#626b70', '#717b75', '#75463b', '#b2b5b0']]],
  GB: [[SHINGLE, 0.55, ['#595e65', '#65696d', '#52555b']], [TILE, 0.45, ['#7e4a39', '#6b5046', '#8b5a45']]],
  US: [[SHINGLE, 0.76, ['#6c6761', '#81796e', '#56575a', '#867360', '#706965']], [TILE, 0.24, ['#a4634b', '#ae7252']]],
  JP: [[TILE, 0.7, ['#4a5056', '#5b6269', '#3f454b']], [IRON, 0.3, ['#5a6973', '#6c5248', '#4a5b57']]],
  TH: [[IRON, 0.5, ['#8b9192', '#6d7c78', '#7a4a3e', '#a0a5a3']], [TILE, 0.5, ['#8d4d3a', '#a25941', '#5e7267', '#794537']]],
}
const DRY = [[TILE, 1, ['#ad7052', '#a1644b', '#8f6a55']]], like = { NZ: 'AU', IE: 'GB' }
export function roofing(country, place, rnd) {
  const list = place === 'dry' ? DRY : ROOFS[like[country] || country] || ROOFS.US; let k = rnd(); const c = rnd()
  for (const [kind, share, tones] of list) { if (k < share || kind === list.at(-1)[0] && share === list.at(-1)[1]) return [kind, tones[Math.floor(c * tones.length)]]; k -= share }
}

// Which side of a building faces the street, and how much ground lies between that wall and the kerb.
export function streetside(m, reach = 350) {
  const [ox, oy] = m.centre, S = []
  for (const r of m.road) { if (r[0] < 4) continue; const p = pairs(r.slice(1)); for (let i = 1; i < p.length; i++) { const [a, b] = [p[i - 1], p[i]], ex = b[0] - a[0], ey = b[1] - a[1]; if (Math.hypot((a[0] + b[0]) / 2 - ox, (a[1] + b[1]) / 2 - oy) < reach + Math.hypot(ex, ey) / 2) S.push([a[0], a[1], ex, ey, r[0]]) } }
  return (ring) => {
    let best = null; ring.forEach((p, i) => {
      const q = ring[(i + 1) % ring.length], dx = q[0] - p[0], dy = q[1] - p[1], len = Math.hypot(dx, dy); if (len < 3.4) return; const mx = (p[0] + q[0]) / 2, my = (p[1] + q[1]) / 2, nx = dy / len, ny = -dx / len
      for (const [x, y, ex, ey, w] of S) { const t = Math.max(0, Math.min(1, ((mx - x) * ex + (my - y) * ey) / (ex * ex + ey * ey || 1))), ux = x + ex * t - mx, uy = y + ey * t - my, d = Math.hypot(ux, uy); if (d > 42 || ux * nx + uy * ny < d * 0.8) continue; const gap = d - carriage(w) / 2, score = gap - (w >= 10 ? 2 : 0); if (!best || score < best.score) best = { i, gap, w, len, score } }
    }); return best
  }
}

// The tightest box round an outline, turned to sit with it.
function frame(ring) {
  let best = null
  ring.forEach((p, i) => { const q = ring[(i + 1) % ring.length], l = Math.hypot(q[0] - p[0], q[1] - p[1]); if (l < 0.8) return; const c = (q[0] - p[0]) / l, s = (q[1] - p[1]) / l; let x0 = 1e9, x1 = -1e9, y0 = 1e9, y1 = -1e9; for (const [x, y] of ring) { const u = x * c + y * s, v = y * c - x * s; if (u < x0) x0 = u; if (u > x1) x1 = u; if (v < y0) y0 = v; if (v > y1) y1 = v } const a = (x1 - x0) * (y1 - y0); if (!best || a < best.a - 0.01) best = { a, c, s, x0, x1, y0, y1 } })
  return best
}
const lines = (v) => { const o = []; for (const x of [...v].sort((a, b) => a - b)) if (!o.length || x - o.at(-1) > 0.7) o.push(x); return o }
// An L or a T is made of boxes: the biggest one inside the outline first, then whatever adds most. Each gets a roof, and where two run into each other is the valley.
function wings(ring, F) {
  const P = ring.map(([x, y]) => [x * F.c + y * F.s, y * F.c - x * F.s]); if (P.some(([x, y], i) => { const [a, b] = P[(i + 1) % P.length], u = Math.abs(a - x), v = Math.abs(b - y); return Math.min(u, v) > 0.22 * Math.hypot(u, v) && Math.hypot(u, v) > 1 })) return null
  const X = lines(P.map((p) => p[0])), Y = lines(P.map((p) => p[1])), nx = X.length - 1, ny = Y.length - 1; if (nx < 1 || ny < 1 || nx * ny > 48) return null
  const size = (i, j) => (X[i + 1] - X[i]) * (Y[j + 1] - Y[j]), free = Array.from({ length: nx }, (_, i) => Array.from({ length: ny }, (_, j) => inside((X[i] + X[i + 1]) / 2, (Y[j] + Y[j + 1]) / 2, P))), used = free.map((r) => r.map(() => false)), out = []
  while (out.length < 4) {
    let best = null
    for (let i0 = 0; i0 < nx; i0++) for (let j0 = 0; j0 < ny; j0++) for (let i1 = i0; i1 < nx; i1++) for (let j1 = j0; j1 < ny; j1++) { let fresh = 0, all = 0, ok = true; for (let i = i0; ok && i <= i1; i++) for (let j = j0; j <= j1; j++) { if (!free[i][j]) { ok = false; break } all += size(i, j); if (!used[i][j]) fresh += size(i, j) } if (ok && fresh > 5 && (!best || fresh + all * 0.01 > best.k)) best = { k: fresh + all * 0.01, i0, j0, i1, j1 } }
    if (!best) break; for (let i = best.i0; i <= best.i1; i++) for (let j = best.j0; j <= best.j1; j++) used[i][j] = true; out.push([X[best.i0], Y[best.j0], X[best.i1 + 1], Y[best.j1 + 1]])
  }
  return out.length ? out : null
}
// four corners with each side moved out by its own distance
function grow(q, d) {
  const L = q.map((p, i) => { const n = q[(i + 1) % 4], l = Math.hypot(n[0] - p[0], n[1] - p[1]) || 1; return [p[0] + (n[1] - p[1]) / l * d[i], p[1] - (n[0] - p[0]) / l * d[i], n[0] - p[0], n[1] - p[1]] })
  return q.map((_, i) => { const A = L[(i + 3) % 4], C = L[i], det = A[2] * C[3] - A[3] * C[2]; if (Math.abs(det) < 1e-6) return [C[0], C[1]]; const t = ((C[0] - A[0]) * C[3] - (C[1] - A[1]) * C[2]) / det; return [A[0] + A[2] * t, A[1] + A[3] * t] })
}
const mid = (a, b) => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]

// One slope. The first two corners are its eaves. With each corner goes how far along and how far up the slope it is, so the courses run true: what it's made of is in the thousands, its age in the hundreds.
export function lay(B, pts, hs, o, tone = o.tone) {
  const [a, b] = pts, l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1, dx = (b[0] - a[0]) / l, dy = (b[1] - a[1]) / l, k = Math.hypot(1, o.tan), w = pts.map(([x, y]) => [-(o.kind * 1000 + 100 + (x - a[0]) * dx + (y - a[1]) * dy), Math.max(0, (y - a[1]) * dx - (x - a[0]) * dy) * k + 100 * o.age]), p = pts.map(([x, y], i) => [x, hs[i], -y])
  for (let i = 2; i < pts.length; i++) B.tri(p[0], p[i - 1], p[i], [w[0], w[i - 1], w[i]], tone)
}
const at3 = ([x, y], h) => [x, h, -y]
const quad = (B, a, b, c, d, tone) => { B.tri(a, b, c, null, tone); B.tri(a, c, d, null, tone) }
// the board along the edge of a roof, and the lining under it back to the wall
function eaves(B, a, b, wa, wb, y, tone) { const lo = y - 0.17; quad(B, at3(a, lo), at3(b, lo), at3(b, y), at3(a, y), tone); quad(B, at3(a, lo), at3(wa, lo), at3(wb, lo), at3(b, lo), tone) }
// ridge tiles, or a folded cap: a low strip astride the line where two slopes meet
function cap(B, a, b, ya, yb, drop, tone) {
  const l = Math.hypot(b[0] - a[0], b[1] - a[1]); if (l < 0.3) return; const nx = (b[1] - a[1]) / l * 0.13, ny = -(b[0] - a[0]) / l * 0.13, lo = 0.02 - drop, hi = 0.06, off = ([x, y], s) => [x + nx * s, y + ny * s]
  quad(B, at3(off(a, 1), ya + lo), at3(off(b, 1), yb + lo), at3(b, yb + hi), at3(a, ya + hi), tone); quad(B, at3(off(b, -1), yb + lo), at3(off(a, -1), ya + lo), at3(a, ya + hi), at3(b, yb + hi), tone)
}

// A roof on four corners, the first side a long one. hipped: the end at the second corner, then the end at the last.
function span(B, q, hipped, o) {
  const { e, tan, over, tone, trim } = o, end = hipped.map((h) => (h ? over : over * 0.62)), E = over ? grow(q, [over, end[0], over, end[1]]) : q, m1 = mid(E[1], E[2]), m0 = mid(E[3], E[0]), L = Math.hypot(m1[0] - m0[0], m1[1] - m0[1]) || 1, ax = [(m1[0] - m0[0]) / L, (m1[1] - m0[1]) / L], W = areaOf(E) / L / 2
  let a = hipped[0] ? W : 0, b = hipped[1] ? W : 0; if (a + b > L) { const k = L / (a + b); a *= k; b *= k }
  const R1 = [m1[0] - ax[0] * a, m1[1] - ax[1] * a], R0 = [m0[0] + ax[0] * b, m0[1] + ax[1] * b], ye = e - over * tan, yr = ye + W * tan
  lay(B, [E[0], E[1], R1, R0], [ye, ye, yr, yr], o); lay(B, [E[2], E[3], R0, R1], [ye, ye, yr, yr], o)
  if (over) { eaves(B, E[0], E[1], q[0], q[1], ye, trim); eaves(B, E[2], E[3], q[2], q[3], ye, trim) }
  for (const [n, i, j, R] of [[0, 1, 2, R1], [1, 3, 0, R0]]) {
    if (hipped[n]) { lay(B, [E[i], E[j], R], [ye, ye, yr], o); if (over) eaves(B, E[i], E[j], q[i], q[j], ye, trim); continue }
    const top = mid(q[i], q[j]), up = yr - 0.02; B.tri(at3(q[i], e), at3(q[j], e), at3(top, up), null, o.wall)
    // the boards up a gable, and the lining behind them
    if (over) for (const [p, s, yp, ys, wp, ws, hp, hs] of [[E[i], R, ye, yr, q[i], top, e, up], [R, E[j], yr, ye, top, q[j], up, e]]) { quad(B, at3(p, yp - 0.2), at3(s, ys - 0.2), at3(s, ys), at3(p, yp), trim); quad(B, at3(p, yp - 0.05), at3(wp, hp - 0.05), at3(ws, hs - 0.05), at3(s, ys - 0.05), trim) }
  }
  if (o.close) { const c = tone.map((x) => x * (o.kind === IRON ? 0.96 : 0.88)); cap(B, R0, R1, yr, yr, 0.13 * tan, c); if (hipped[0]) for (const p of [E[1], E[2]]) cap(B, p, R1, ye, yr, 0.09 * tan, c); if (hipped[1]) for (const p of [E[3], E[0]]) cap(B, p, R0, ye, yr, 0.09 * tan, c) }
  return { R0, R1, yr, W, L, E, ye, tan }
}

// The whole roof. ring: the walls, anticlockwise; e: the top of them; top: about how high the ridge should be; gabled: whether the ends are walls carried up to a point.
export function roof(B, ring, o) {
  const F = frame(ring); if (!F) return null; const du = F.x1 - F.x0, dv = F.y1 - F.y0, back = (u, v) => [u * F.c - v * F.s, u * F.s + v * F.c], box = ([x0, y0, x1, y1]) => (x1 - x0 >= y1 - y0 ? [back(x0, y0), back(x1, y0), back(x1, y1), back(x0, y1)] : [back(x1, y0), back(x1, y1), back(x0, y1), back(x0, y0)])
  const half = Math.min(du, dv) / 2, ends = o.gabled ? [false, false] : [true, true], steep = (w) => Math.max(0.2, Math.min(0.72, (o.top - o.e) / w))
  if (ring.length === 4) {
    const s = ring.map((p, i) => Math.hypot(ring[(i + 1) % 4][0] - p[0], ring[(i + 1) % 4][1] - p[1])), k = s[0] + s[2] >= s[1] + s[3] ? 0 : 1, q = [0, 1, 2, 3].map((i) => ring[(i + k) % 4])
    return span(B, q, ends, { ...o, tan: steep(Math.min(s[0] + s[2], s[1] + s[3]) / 4) })
  }
  const parts = o.near ? wings(ring, F) : null
  if (parts && parts.reduce((a, [x0, y0, x1, y1]) => a + (x1 - x0) * (y1 - y0), 0) > Math.abs(areaOf(ring)) * 0.9) {
    const [x0, y0, x1, y1] = parts[0], tan = steep(Math.min(x1 - x0, y1 - y0) / 2); let main = null
    parts.forEach((p, n) => {
      const long = p[2] - p[0] >= p[3] - p[1], tips = long ? [[p[2], (p[1] + p[3]) / 2], [p[0], (p[1] + p[3]) / 2]] : [[(p[0] + p[2]) / 2, p[3]], [(p[0] + p[2]) / 2, p[1]]]
      // an end that runs into another wing, or finishes flush with its far side, is always sloped
      const r = span(B, box(p), tips.map(([u, v]) => ends[0] || parts.some((b, k) => k !== n && u > b[0] - 0.8 && u < b[2] + 0.8 && v > b[1] - 0.8 && v < b[3] + 0.8)), { ...o, tan }); main ||= r
    }); return main
  }
  // any other shape: every corner runs up to the nearest point of one ridge down the middle
  const tan = steep(half), E = o.over ? inset(ring, -o.over) : ring, wide = du >= dv, lo = (wide ? F.x0 : F.y0) + half, hi = (wide ? F.x1 : F.y1) - half, c = wide ? (F.y0 + F.y1) / 2 : (F.x0 + F.x1) / 2, ye = o.e - o.over * tan, yr = o.e + half * tan
  const R = ring.map(([x, y]) => { const u = x * F.c + y * F.s, v = y * F.c - x * F.s, t = Math.max(Math.min(lo, hi), Math.min(Math.max(lo, hi), wide ? u : v)); return wide ? back(t, c) : back(c, t) })
  E.forEach((p, i) => { const j = (i + 1) % E.length; lay(B, [p, E[j], R[j], R[i]], [ye, ye, yr, yr], { ...o, tan }); if (o.over) eaves(B, p, E[j], ring[i], ring[j], ye, o.trim) })
  const R0 = wide ? back(Math.min(lo, hi), c) : back(c, Math.min(lo, hi)), R1 = wide ? back(Math.max(lo, hi), c) : back(c, Math.max(lo, hi)); if (o.close) cap(B, R0, R1, yr, yr, 0.13 * tan, o.tone.map((x) => x * 0.88))
  return { R0, R1, yr, W: half, L: Math.max(du, dv), ye }
}

// Things on the roof of a near house: a chimney, a television aerial, and solar panels on the side that gets the sun.
export function rooftop(B, block, ring, r, o, rnd, { country, paint }) {
  const C = (h, k = 1) => paint(new THREE.Color(h), k), dx = r.R1[0] - r.R0[0], dy = r.R1[1] - r.R0[1], l = Math.hypot(dx, dy), F = frame(ring), long = F.x1 - F.x0 >= F.y1 - F.y0, ux = l > 0.5 ? dx / l : long ? F.c : -F.s, uy = l > 0.5 ? dy / l : long ? F.s : F.c, turn = Math.atan2(uy, ux), on = (u, v) => [r.R0[0] + ux * u - uy * v, r.R0[1] + uy * u + ux * v], old = rnd(), a = rnd(), b = rnd(), clay = ['#8f5a45', '#a06c52', '#c9bfae', '#7b5344'][Math.floor(rnd() * 4)]
  if (old < 0.5) { const [x, y] = on(l * (a < 0.5 ? 0.14 : 0.8), (b - 0.5) * r.W * 0.9), h = r.yr - o.e + 0.35 + b * 0.5; if (inside(x, y, ring)) { block(B, x, y, o.e, 0.82, 0.56, h, turn, C(clay)); if (o.close) { block(B, x, y, o.e + h, 0.96, 0.7, 0.13, turn, C(clay, 0.86)); for (const s of [-1, 1]) { const [px, py] = [x + ux * 0.2 * s, y + uy * 0.2 * s]; block(B, px, py, o.e + h + 0.13, 0.2, 0.2, 0.34, turn, C('#a3634a')) } } } }
  if (o.close && a > 0.45) { const [x, y] = on(l * b, 0.05), t = turn + a * 5, m = C('#a9adae'); block(B, x, y, r.yr, 0.035, 0.035, 1.9, t, m); block(B, x, y, r.yr + 1.72, 1.25, 0.03, 0.03, t, m); for (let i = 0; i < 6; i++) { const s = (i / 5 - 0.5) * 1.15; block(B, x + Math.cos(t) * s, y + Math.sin(t) * s, r.yr + 1.75, 0.018, 0.62 - i * 0.05, 0.018, t, m) } }
  if (o.close && r.E && rnd() < (country === 'AU' ? 0.34 : 0.1)) {
    // the long slope that faces the midday sun
    const south = country === 'AU' || country === 'NZ' ? 1 : -1, n = [-uy, ux], k = n[1] * south > 0 ? 1 : -1, along = Math.min(l + r.W * 0.7, 9), up = Math.hypot(r.W, r.W * r.tan), cols = Math.floor((along - 0.4) / 1.06), rows = Math.min(2, Math.floor((up - 1) / 1.74)); if (cols < 3 || rows < 1) return
    const c = 1 / Math.hypot(1, r.tan), u0 = l / 2 - cols * 0.53, far = 0.45 + rows * 1.74, p = (u, d) => { const v = d * c * k; return [r.R0[0] + ux * u + n[0] * v, r.R0[1] + uy * u + n[1] * v] }, h = (d) => r.yr - d * c * r.tan + 0.1, dark = [0.02, 0.025, 0.04], A = p(k > 0 ? u0 + cols * 1.06 : u0, far), Bq = p(k > 0 ? u0 : u0 + cols * 1.06, far), Cq = p(k > 0 ? u0 : u0 + cols * 1.06, 0.45), D = p(k > 0 ? u0 + cols * 1.06 : u0, 0.45)
    lay(B, [A, Bq, Cq, D], [h(far), h(far), h(0.45), h(0.45)], { kind: PANEL, tan: r.tan, age: 0, tone: dark }); quad(B, at3(A, h(far) - 0.09), at3(Bq, h(far) - 0.09), at3(Bq, h(far)), at3(A, h(far)), C('#8f9496'))
  }
}

// What stands before the front wall. A shop has an awning over the footpath and a parapet to hide its roof; a house has a verandah or a porch, and a low wall along the footpath.
// It gives back the ground taken up, so nothing is planted there.
export function forecourt(B, block, ring, f, { g, e, pitch, ground, tone, trim, door, country }, rnd, paint) {
  const p = ring[f.i], q = ring[(f.i + 1) % ring.length], L = f.len, c = (q[0] - p[0]) / L, s = (q[1] - p[1]) / L, r = Math.atan2(s, c), xy = (u, v) => [p[0] + c * u + s * v, p[1] + s * u - c * v], C = (h, k = 1) => paint(new THREE.Color(h), k), taken = []
  const box = (u, v, z, w, d, h, a, b) => { const [x, y] = xy(u, v); block(B, x, y, z, w, d, h, r, a, b || a) }, claim = (u0, u1, v0, v1) => taken.push([xy(u0, v0), xy(u1, v0), xy(u1, v1), xy(u0, v1)])
  if (f.shop) {
    const n = f.bays, w = L / n, D = Math.min(2.75, f.gap - 0.65), hues = ['#2f3437', '#e4e0d6', '#5b2a26', '#2c4a43', '#c9a04a', '#33405a', '#d7d3c8', '#7f8583']
    if (D > 1.1) for (let i = 0; i < n; i++) { const h = Math.floor(rnd() * hues.length), z = 3.02 + (rnd() < 0.3 ? 0.18 : 0); box((i + 0.5) * w, D / 2 - 0.02, g + z, w - 0.03, D, 0.34, C(hues[h]), C('#8d9394')); box((i + 0.5) * w, D / 2 - 0.05, g + z - 0.03, w - 0.2, D - 0.2, 0.03, C('#dcd9d0')) }
    // the parapet, with a moulding along it, and a raised middle on some
    const top = pitch ? e : e + 0.7; if (pitch) box(L / 2, -0.13, e - 0.3, L, 0.3, 1.4, tone)
    const z = pitch ? e + 1.1 : top; box(L / 2, 0.02, z - 0.06, L + 0.1, 0.5, 0.15, trim); box(L / 2, 0.03, z - 0.62, L, 0.2, 0.1, trim); if (rnd() < 0.42) { const m = Math.min(L * 0.46, 4.2); box(L / 2, -0.06, z + 0.09, m, 0.3, 0.55, tone); box(L / 2, -0.04, z + 0.64, m + 0.16, 0.42, 0.11, trim) }
    return taken
  }
  const yard = f.gap - FOOTPATH, u = (door + 0.5) * L / f.bays, white = C('#dcd8cd'), k = rnd()
  if (yard > 2.4 && L > 6 && k < (country === 'AU' || country === 'NZ' ? 0.66 : 0.22)) {
    // a verandah the width of the house: a floor, posts and a lean-to roof of iron
    const D = Math.min(2.1, yard - 0.4), hi = Math.min(2.85, e - g - 0.12), lo = hi - 0.42, tan = 0.42 / (D + 0.25); lay(B, [xy(-0.1, D + 0.25), xy(L + 0.1, D + 0.25), xy(L + 0.1, 0), xy(-0.1, 0)], [g + lo, g + lo, g + hi, g + hi], { kind: IRON, tan, age: Math.floor(k * 13), tone: C(['#8f9698', '#626b70', '#75463b', '#a2a7a5'][Math.floor(rnd() * 4)]) })
    box(L / 2, D + 0.2, g + lo - 0.13, L + 0.2, 0.06, 0.13, white); box(L / 2, D - 0.06, g + lo - 0.24, L, 0.09, 0.2, white); box(L / 2, D / 2, g - 0.6, L, D, 0.72, C('#a59c8e'), C('#b9b2a5')); const n = Math.max(2, Math.round(L / 2.7)); for (let i = 0; i <= n; i++) box(0.1 + i * (L - 0.2) / n, D - 0.06, g + 0.12, 0.11, 0.11, lo - 0.34, white); box(u, D + 0.2, g - 0.5, 1.3, 0.4, 0.5, C('#a59c8e')); claim(-0.3, L + 0.3, -0.2, D + 0.7)
  } else if (yard > 1.7 && k < 0.9) {
    const D = Math.min(1.5, yard - 0.2); box(u, D / 2, g + 2.42, 2.1, D, 0.16, white, tone); for (const t of [-0.92, 0.92]) box(u + t, D - 0.1, g, 0.13, 0.13, 2.42, white); box(u, D / 2, g - 0.5, 2.1, D, 0.6, C('#a59c8e'), C('#b9b2a5')); claim(u - 1.3, u + 1.3, -0.2, D + 0.4)
  } else { box(u, 0.18, g - 0.5, 1.2, 0.42, 0.62, C('#a59c8e')); claim(u - 0.9, u + 0.9, -0.2, 1) }
  // the front wall or fence, with a gap at the path to the door
  if (yard > 0.9 && yard < 13 && k < 0.8) {
    const [mx, my] = xy(L / 2, yard), z = ground(mx, my), style = rnd(), col = style < 0.45 ? C(['#8a5947', '#9c6d55', '#7a5145'][Math.floor(style * 6.6)]) : style < 0.75 ? tone : white, h = style < 0.75 ? 0.62 + style * 0.5 : 1, gate = 0.62
    for (const [a, b] of [[-0.6, u - gate], [u + gate, L + 0.6]]) { if (b - a < 0.6) continue; const n = Math.max(1, Math.ceil((b - a) / 5)); for (let i = 0; i < n; i++) { const x0 = a + (b - a) * i / n, x1 = a + (b - a) * (i + 1) / n, y0 = ground(...xy((x0 + x1) / 2, yard)); if (style < 0.75) { box((x0 + x1) / 2, yard, y0 - 0.4, x1 - x0 + 0.01, 0.22, h + 0.4, col); box((x0 + x1) / 2, yard, y0 + h, x1 - x0 + 0.05, 0.29, 0.07, C('#b3aa9b')) } else { for (const y of [0.28, 0.76]) box((x0 + x1) / 2, yard, y0 + y, x1 - x0, 0.04, 0.07, col); for (let v = x0 + 0.06; v < x1; v += 0.15) box(v, yard + 0.03, y0 + 0.06, 0.08, 0.022, h - 0.06, col) } } }
    if (Number.isFinite(z)) for (const t of [-gate - 0.02, gate + 0.02]) box(u + t, yard, z - 0.4, 0.32, 0.32, h + 0.62, col, C('#b3aa9b')); claim(-0.7, L + 0.7, yard - 0.35, yard + 0.35)
  }
  return taken
}
