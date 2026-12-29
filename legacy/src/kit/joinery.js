// Building parts for venues whose walls are drawn window by window instead of with a repeating pattern: runs of wall with real openings
// (square or arched), sash windows, panelled doors, and hipped roofs whose valleys and ridges meet as they would on site.
// Everything goes into a Kit (fitout.js), in that kit's own metres. A run goes from a to b with the outside on the right-hand side.
import * as THREE from 'three'

const V2 = ([x, y]) => new THREE.Vector2(x, y), range = (n) => Array.from({ length: Math.max(0, n) }, (_, i) => i)
export const run = (a, b) => {
  const L = Math.hypot(b[0] - a[0], b[1] - a[1]), t = [(b[0] - a[0]) / L, (b[1] - a[1]) / L], n = [t[1], -t[0]]
  return { a, b, L, t, n, r: Math.atan2(t[1], t[0]), at: (x, out = 0) => [a[0] + t[0] * x + n[0] * out, a[1] + t[1] * x + n[1] * out] }
}
// An opening is { a, b, sill, head, spring }: from, to, heights, and where the curve starts if its top is arched. grow: metres bigger all round
const ARC = 14
export function outline(o, grow = 0) {
  const a = o.a - grow, b = o.b + grow, lo = o.sill - grow, hi = o.head + grow
  if (o.spring == null) return [[a, lo], [b, lo], [b, hi], [a, hi]]
  const m = (a + b) / 2, w = (b - a) / 2, R = hi - o.spring
  return [[a, lo], [b, lo], ...range(ARC + 1).map((i) => { const t = (i / ARC) * Math.PI; return [m + Math.cos(t) * w, o.spring + Math.sin(t) * R] })]
}
// how high an opening is at x
export const topAt = (o, x) => { if (o.spring == null) return o.head; const m = (o.a + o.b) / 2, w = (o.b - o.a) / 2, k = Math.min(1, Math.abs(x - m) / w); return o.spring + (o.head - o.spring) * Math.sqrt(1 - k * k) }

// a flat upright sheet with holes in it, `out` metres in front of the run's line; back: seen from behind
export function sheet(bag, W, ring, holes, out, col, back) {
  const pts = [...ring, ...holes.flat()]; bag.next()
  for (const t of THREE.ShapeUtils.triangulateShape(ring.map(V2), holes.map((h) => h.map(V2)))) {
    let q = t.map((i) => pts[i]); const up = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[2][0] - q[0][0]) > 0; if (up === !!back) q = [q[0], q[2], q[1]]
    bag.tri(...q.map(([x, y]) => [...W.at(x, out), y]), col, null, q.map(([x, y]) => [x, y, -9, -9]))
  }
}
// the sides of an opening, from one depth to another. open: without the first of them, its foot
export const reveal = (bag, W, path, o0, o1, col, open) => path.forEach((p, i) => { if (open && !i) return; const q = path[(i + 1) % path.length]; bag.quad([...W.at(p[0], o0), p[1]], [...W.at(q[0], o0), q[1]], [...W.at(q[0], o1), q[1]], [...W.at(p[0], o1), p[1]], col) })
// a frame that follows an opening round: `wide` metres across, standing between two depths
export function surround(bag, W, o, wide, o0, o1, col, grow = 0) {
  const A = outline(o, grow), B = outline(o, grow - wide); bag.next()
  A.forEach((p, i) => { const j = (i + 1) % A.length; bag.quad([...W.at(p[0], o0), p[1]], [...W.at(A[j][0], o0), A[j][1]], [...W.at(B[j][0], o0), B[j][1]], [...W.at(B[i][0], o0), B[i][1]], col) })
  reveal(bag, W, B, o0, o1, col); if (grow) reveal(bag, W, [...A].reverse(), o0, o1, col)
}

// A run of wall, `t` thick, with its openings cut right through.
export function wall(k, W, { y0, y1, t = 0.14, col, holes = [], x0 = 0, x1 = W.L, out = 0, inner = col, ends = true }) {
  holes = holes.filter((h) => h.b > x0 && h.a < x1)
  // a doorway reaches the foot of the wall, so it's a notch in the outline rather than a hole
  const ring = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], foot = holes.filter((h) => h.sill <= y0 + 0.005).map((h) => ({ ...h, sill: y0 })).sort((p, q) => p.a - q.a), H = holes.filter((h) => h.sill > y0 + 0.005).map((h) => outline(h)), bag = k.to
  const face = [ring[0], ...foot.flatMap((h) => [[h.a, y0], ...outline(h).slice(2).reverse(), [h.b, y0]]), ...ring.slice(1)]
  sheet(bag, W, face, H, out, col); sheet(bag, W, face, H, out - t, inner, true); for (const h of H) reveal(bag, W, h, out, out - t, col); for (const h of foot) reveal(bag, W, outline(h), out, out - t, col, h.through)
  if (ends) reveal(bag, W, [...ring].reverse(), out, out - t, col)
  // people can't pass through it, except by the way in
  { let x = x0; const block = (a, b) => b - a > 0.05 && k.solids.push([...W.at((a + b) / 2, out - t / 2), W.r, b - a, t, y0, y1]); for (const h of holes.filter((h) => h.kind === 'way').sort((p, q) => p.a - q.a)) { block(x, h.a); x = h.b } block(x, x1) }
  // what shows where the building is sliced open: solid wall between the openings
  k.cuts.forEach((c, i) => { if (c < y0 + 0.02 || c > y1 - 0.02) return; for (const [a, b] of between(holes, c, x0, x1)) k.box(...W.at((a + b) / 2, out - t / 2), c - 0.012, b - a + 0.012, t + 0.012, 0.02, CUT, { r: W.r, bag: k.caps[i], bare: true }) })
}
const CUT = '#4b4438'
// the stretches of wall left between its openings at height y
function between(holes, y, x0, x1) {
  const out = []; let x = x0
  for (const h of [...holes].sort((p, q) => p.a - q.a)) { if (y < h.sill || y > h.head) continue; const m = (h.a + h.b) / 2, w = ((h.b - h.a) / 2) * (h.spring == null || y < h.spring ? 1 : Math.sqrt(1 - ((y - h.spring) / (h.head - h.spring)) ** 2)); if (m - w > x + 0.01) out.push([x, m - w]); x = Math.max(x, m + w) }
  if (x1 > x + 0.01) out.push([x, x1]); return out
}
// A band along a wall that stops at each opening: a dado, a plinth, a run of tiles
export function band(k, W, y0, y1, out, col, holes = [], { x0 = 0, x1 = W.L, o = {} } = {}) {
  const put = (a, b, lo, hi) => { if (b - a > 0.02 && hi - lo > 0.01) k.box(...W.at((a + b) / 2, out / 2 - 0.003), lo, b - a, out + 0.006, hi - lo, col, { r: W.r, ...o }) }; let x = x0  // let a little way into the wall
  for (const h of [...holes].sort((p, q) => p.a - q.a)) { if (h.b < x0 || h.a > x1) continue; put(x, Math.min(x1, h.a), y0, y1); if (h.sill > y0) put(h.a, h.b, y0, Math.min(y1, h.sill - 0.004)); x = Math.max(x, h.b) }
  put(x, x1, y0, y1)
}

// ---- windows and doors
const GLASS = '#a9c6cc'
export const piece = (k, W, x, y, w, h, out, d, col, o) => k.box(...W.at(x, out), y, w, d, h, col, { r: W.r, ...o })
// A double-hung sash window: a box frame, two sashes one behind the other, glazing bars, a sill. cols, rows: panes in each sash
export function sash(k, W, o, { frame = '#23272a', cols = 2, rows = 1, set = 0.09, sill = '#7d9650', proud = 0.09 } = {}) {
  const mid = o.sill + (o.head - o.sill) * 0.5, bar = 0.022, rail = 0.05, x0 = o.a + 0.055, x1 = o.b - 0.055, w = x1 - x0
  surround(k.to, W, o, 0.055, -set + 0.02, -set - 0.12, frame)
  const leaf = (lo, hi, out, arched) => {
    for (const x of [x0 + rail / 2, x1 - rail / 2]) piece(k, W, x, lo, rail, (arched ? topAt(o, x) - 0.05 : hi) - lo, out, 0.04, frame)
    piece(k, W, (x0 + x1) / 2, lo, w, arched ? 0.045 : 0.06, out, 0.04, frame); if (!arched) piece(k, W, (x0 + x1) / 2, hi - 0.045, w, 0.045, out, 0.04, frame)
    for (let i = 1; i < cols; i++) { const x = x0 + (w * i) / cols; piece(k, W, x, lo, bar, (arched ? topAt(o, x) - 0.05 : hi) - lo, out, 0.028, frame, { bare: true }) }
    for (let j = 1; j < rows; j++) piece(k, W, (x0 + x1) / 2, lo + ((hi - lo) * j) / rows, w, bar, out, 0.028, frame, { bare: true })
  }
  leaf(mid - 0.02, o.head - 0.055, -set - 0.03, o.spring != null); leaf(o.sill + 0.05, mid + 0.025, -set - 0.075)
  sheet(k.glass, W, outline(o, -0.05), [], -set - 0.0525, GLASS)
  if (proud) { piece(k, W, (o.a + o.b) / 2, o.sill - 0.094, o.b - o.a + 0.18, 0.1, proud / 2 - 0.05, proud + 0.1, sill); piece(k, W, (o.a + o.b) / 2, o.sill - 0.13, o.b - o.a + 0.1, 0.035, proud / 2 - 0.06, proud + 0.02, sill) }
}
// a fixed window: a frame, uprights, and a strip of lights along the top if asked
export function fixed(k, W, o, { frame = '#23272a', cols = 1, transom, set = 0.09, wide = 0.06 } = {}) {
  surround(k.to, W, o, wide, -set + 0.02, -set - 0.09, frame); sheet(k.glass, W, outline(o, -wide + 0.005), [], -set - 0.03, GLASS)
  for (let i = 1; i < cols; i++) { const x = o.a + ((o.b - o.a) * i) / cols; piece(k, W, x, o.sill + wide, wide * 0.8, (transom && i % 2 ? transom : topAt(o, x) - 0.03) - o.sill - wide, -set - 0.03, 0.07, frame) }
  if (transom) piece(k, W, (o.a + o.b) / 2, transom, o.b - o.a - 0.08, wide * 0.8, -set - 0.03, 0.07, frame)
}
// upright iron bars across an opening, on flat straps
export function bars(k, W, o, { col = '#1b1d1f|steel', gap = 0.115, out = 0.0 } = {}) {
  const n = Math.round((o.b - o.a) / gap); for (let i = 1; i < n; i++) { const x = o.a + ((o.b - o.a) * i) / n, p = W.at(x, out); k.pole(...p, o.sill + 0.03, ...p, topAt(o, x) - 0.03, 0.008, col) }
  for (const y of [o.sill + 0.12, (o.sill + (o.spring ?? o.head)) / 2, (o.spring ?? o.head) - 0.06]) piece(k, W, (o.a + o.b) / 2, y, o.b - o.a, 0.03, out, 0.008, col, { bare: true })
}
// Timber doors that fill an opening: leaves with glass above a panel, a fanlight over them. open: how far each leaf is swung in, in radians
export function doors(k, W, o, { col = '#5b2c1c|wood', leaves = 2, glass = 0.95, head = 2.12, set = 0.1, frame = col, kick, open = 0, blind } = {}) {
  const w = o.b - o.a, H = Math.min(head, o.head - o.sill - 0.05), F = 0.07; surround(k.to, W, o, F, -set + 0.03, -set - 0.1, frame)
  if (o.head - o.sill - H > 0.2) { piece(k, W, (o.a + o.b) / 2, o.sill + H, w - 0.08, 0.07, -set - 0.03, 0.1, frame); sheet(k.glass, W, [[o.a + F, o.sill + H + 0.07], [o.b - F, o.sill + H + 0.07], [o.b - F, o.head - F], [o.a + F, o.head - F]], [], -set - 0.03, GLASS) }
  const each = (w - 2 * F) / leaves
  for (let i = 0; i < leaves; i++) {
    const left = i < leaves / 2 || leaves === 1, hinge = W.at(left ? o.a + F : o.b - F, -set - 0.03), r = W.r + (left ? open : Math.PI - open), L = { r, at: (x, q = 0) => [hinge[0] + Math.cos(r) * x + Math.sin(r) * q, hinge[1] + Math.sin(r) * x - Math.cos(r) * q] }, y = o.sill + 0.015, h = H - 0.03, g = h * (glass / 2.1), b = 0.11, m = each / 2
    for (const x of [b / 2, each - b / 2]) piece(k, L, x, y, b, h, 0, 0.045, col); for (const [lo, t] of [[0, 0.2], [g, 0.12], [h - 0.11, 0.11]]) piece(k, L, m, y + lo, each - 2 * b, t, 0, 0.045, col)
    piece(k, L, m, y + 0.2, each - 2 * b, g - 0.2, 0, 0.02, col); piece(k, L, m, y + 0.27, each - 2 * b - 0.12, g - 0.34, 0, 0.034, col); if (kick) piece(k, L, m, y + 0.02, each - 0.04, 0.2, 0, 0.052, kick)
    if (blind) piece(k, L, m, y + g + 0.12, each - 2 * b, h - g - 0.23, 0, 0.012, blind); else sheet(k.glass, L, [[b, y + g + 0.1], [each - b, y + g + 0.1], [each - b, y + h - 0.1], [b, y + h - 0.1]], [], 0, GLASS)
    for (const s of [-1, 1]) k.pole(...L.at(each - 0.06, s * 0.05), y + 0.95, ...L.at(each - 0.06, s * 0.05), y + 1.25, 0.012, '#b08d4f|brass')
  }
}
// a flat face at one height, with holes; down: seen from below
export function level(bag, ring, holes, y, col, down) {
  const pts = [...ring, ...holes.flat()]; bag.next()
  for (const t of THREE.ShapeUtils.triangulateShape(ring.map(V2), holes.map((h) => h.map(V2)))) { let q = t.map((i) => pts[i]); const up = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[2][0] - q[0][0]) > 0; if (up === !!down) q = [q[0], q[2], q[1]]; bag.tri(...q.map(([a, b]) => [a, b, y]), col, null, q.map(([a, b]) => [a, b, -9, -9])) }
}

// ---- roofs
const clip = (P, f) => { const out = []; P.forEach((p, i) => { const q = P[(i + 1) % P.length], a = f(p), b = f(q); if (a >= 0) out.push(p); if ((a > 0 && b < 0) || (a < 0 && b > 0)) { const t = a / (a - b); out.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]) } }); return out }
const size = (P) => Math.abs(P.reduce((s, [x, y], i) => { const [a, b] = P[(i + 1) % P.length]; return s + x * b - a * y }, 0) / 2)
// Hipped roofs over convex outlines (counter-clockwise), all rising at the same slope from the eaves. Where two overlap only the higher one is kept, so they meet in proper valleys.
// Gives back the faces, and the ridges and hips where they fold, to be capped.
export function hips(rings, slope, y0) {
  const S = rings.map((R) => R.map((p, i) => { const q = R[(i + 1) % R.length], L = Math.hypot(q[0] - p[0], q[1] - p[1]), n = [-(q[1] - p[1]) / L, (q[0] - p[0]) / L]; return { p, t: [(q[0] - p[0]) / L, (q[1] - p[1]) / L], n, h: ([x, y]) => slope * ((x - p[0]) * n[0] + (y - p[1]) * n[1]) } }))
  const faces = [], folds = [], high = (j, i) => (j < i ? 1e-4 : -1e-4)
  S.forEach((E, i) => {
    const own = E.map((e, a) => E.reduce((P, g, b) => (a === b || P.length < 3 ? P : clip(P, (p) => g.h(p) - e.h(p))), rings[i]))
    E.forEach((e, a) => {
      let parts = [own[a]]
      S.forEach((O, j) => { if (j === i) return; const next = []; for (let rest of parts) { for (const g of O) { if (rest.length < 3) break; const above = (p) => g.h(p) - e.h(p) + high(j, i), out = clip(rest, (p) => -above(p)); if (out.length > 2 && size(out) > 1e-3) next.push(out); rest = clip(rest, above) } } parts = next })
      for (const P of parts) if (P.length > 2 && size(P) > 1e-3) faces.push({ ring: P, e, at: (p) => y0 + e.h(p) })
      // where this face folds against the next ones of the same roof, as far as no other roof covers it
      for (let b = a + 1; b < E.length; b++) {
        const on = own[a].filter((p) => Math.abs(E[b].h(p) - e.h(p)) < 1e-6); if (on.length < 2) continue; const [p, q] = [on[0], on.at(-1)]; if (Math.hypot(p[0] - q[0], p[1] - q[1]) < 0.05) continue
        const free = []; for (let s = 0, was = -1; s <= 60; s++) { const x = [p[0] + ((q[0] - p[0]) * s) / 60, p[1] + ((q[1] - p[1]) * s) / 60], open = !S.some((O, j) => j !== i && Math.min(...O.map((g) => g.h(x))) > e.h(x) + 0.02 + (j < i ? -0.021 : 0)); if (open && was < 0) was = s; if (was >= 0 && (!open || s === 60)) { const end = open ? s : s - 1; if (end > was) free.push([was / 60, end / 60]); was = -1 } }
        for (const [s, t] of free) folds.push([s, t].map((f) => { const x = [p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f]; return [...x, y0 + e.h(x)] }))
      }
    })
  })
  return { faces, folds }
}
// Lays tiles over those faces, running up from each eave, and beds half-round caps along the folds.
export function tiled(k, { faces, folds }, col, cap = col) {
  const bag = k.to; bag.next()
  for (const { ring, e, at } of faces) {
    const f = (p) => { const dx = p[0] - e.p[0], dy = p[1] - e.p[1], up = dx * e.n[0] + dy * e.n[1]; return [dx * e.t[0] + dy * e.t[1], Math.hypot(up, at(p) - at(e.p)), -9, -9] }
    for (let i = 1; i < ring.length - 1; i++) { const q = [ring[0], ring[i], ring[i + 1]]; bag.tri(...q.map((p) => [...p, at(p)]), col, null, q.map(f)) }
  }
  for (const [a, b] of folds) capping(k, a, b, cap)
}
// half-round ridge tiles from a to b, each lapping the next
export function capping(k, a, b, col, R = 0.115) {
  const L = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]), n = Math.max(1, Math.round(L / 0.42)), t = [(b[0] - a[0]) / L, (b[1] - a[1]) / L, (b[2] - a[2]) / L], s = Math.hypot(t[0], t[1]) || 1, side = [-t[1] / s, t[0] / s, 0], up = [side[1] * t[2], -side[0] * t[2], s]
  const at = (d, r, q) => [0, 1, 2].map((i) => a[i] + t[i] * d + side[i] * Math.cos(q) * r + up[i] * (Math.sin(q) * r - R * 0.35))
  for (let i = 0; i < n; i++) { k.to.next(); const d0 = (L * i) / n, d1 = (L * (i + 1)) / n + 0.03, r0 = R * 0.93, r1 = R * 1.05; for (let j = 0; j < 8; j++) { const p = (j / 8) * Math.PI, q = ((j + 1) / 8) * Math.PI; k.to.quad(at(d0, r0, q), at(d0, r0, p), at(d1, r1, p), at(d1, r1, q), col); k.to.tri(at(d1, r1, p), at(d1, r1, q), at(d1, 0, 0), col) } }
}
