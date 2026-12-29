// The street close up. Near a venue the carriageway lies a kerb's height below the footpath, with a
// concrete kerb and gutter, worn asphalt and road paint that stays crisp at eye level. All of it comes
// from the street map: widths, junctions, which side people drive on and what that country paints.
// Metres east and north of the pin throughout, as in the map.
import * as THREE from 'three'
import { numberOf, pairs } from '../geo.js'
import { along, beside, measure, network } from '../life/roads.js'
import { region } from '../life/hours.js'
import { microtexture } from './microtexture.js'

const KERB = 0.15 // how far the gutter lies below the footpath
const CROWN = 0.09 // and how much of that the middle of the road makes up again
const NEAR = 58, END = 78 // full detail out to here, and gone by here
const { smoothstep } = THREE.MathUtils
const range = (n) => Array.from({ length: Math.max(0, n) }, (_, i) => i)

// kerb to kerb. The map's widths are for the lanes, so streets with parking get room for it.
export const carriage = (w) => (w >= 6 && w < 14 ? w + 2.4 : w)

// ---- junctions
// where the kerbs of two streets meet, and how far back along each the corner starts to round
export function corners(roads, wide, half) {
  const out = [], net = network(roads.filter((r) => r[0] >= 5), ([a, b]) => Math.hypot(a, b) < half)
  for (const n of net.nodes.values()) {
    if (n.out.length < 3) continue
    const E = n.out.map(([e, d]) => {
      const q = net.line(e, d).pts, t = [q[1][0] - q[0][0], q[1][1] - q[0][1]], L = Math.hypot(...t) || 1
      return { u: [t[0] / L, t[1] / L], w: wide(e.w) / 2, len: e.len, a: Math.atan2(t[1], t[0]) }
    }).sort((s, t) => s.a - t.a)
    E.forEach((e, i) => {
      const f = E[(i + 1) % E.length], t = (f.a - e.a + 2 * Math.PI) % (2 * Math.PI)
      if (t > 0.5 && t < 2.5) out.push({ p: n.p, u: e.u, v: f.u, a: e.w, b: f.w, r: Math.min(5.5, e.len * 0.3, f.len * 0.3) })
    })
  }
  return out
}
// one rounded corner as a filled patch, `more` metres outside the kerb. X, Y: metres to dots
export function corner(c, { p, u, v, a, b, r }, more, X, Y) {
  const A = a + more, B = b + more, sin = u[0] * v[1] - u[1] * v[0], q = r - more * 0.4
  const o = [p[0] + (u[0] * B + v[0] * A) / sin, p[1] + (u[1] * B + v[1] * A) / sin]
  c.beginPath()
  c.moveTo(X(p[0]), Y(p[1]))
  c.lineTo(X(o[0] + u[0] * q), Y(o[1] + u[1] * q))
  c.quadraticCurveTo(X(o[0]), Y(o[1]), X(o[0] + v[0] * q), Y(o[1] + v[1] * q))
  c.closePath()
  c.fill()
}

// ---- road paint
// centre: the line between the two directions, on narrower and on wider streets. lane: between lanes going the same way. Dashes are [on, off] in metres.
const RULES = {
  AU: { centre: [[3, 9]], main: 'double', lane: [3, 9], yield: [0.6, 0.6], cross: 'lines' },
  GB: { centre: [[2, 4]], main: [4, 2], lane: [2, 7], yield: [0.6, 0.3], cross: 'studs' },
  US: { centre: [[3, 9]], main: 'double', lane: [3, 9], tint: 'yellow', yield: null, cross: 'bars' },
  TH: { centre: [[3, 9]], main: 'double', lane: [3, 9], tint: 'yellow', yield: null, cross: 'bars' },
  JP: { centre: [[5, 5]], main: [], lane: [5, 5], yield: null, cross: 'bars' },
}
RULES.NZ = RULES.AU
RULES.IE = RULES.GB
export const NAMES = { Australia: 'AU', 'New Zealand': 'NZ', Thailand: 'TH', 'United States': 'US', USA: 'US', 'United States of America': 'US', 'United Kingdom': 'GB', Ireland: 'IE', Japan: 'JP' }

// Every stroke of paint near the venue. line: points; w: its width; dash; tint. poly: a filled shape. text: numerals on the road.
export function markings(m, country, extra = []) {
  const rule = RULES[NAMES[country] || country] || RULES.JP, left = region(country).left ? 1 : -1, out = [...extra], drops = []
  const main = m.road.map((r, i) => [r, m.oneway?.[i] || 0]).filter(([r]) => r[0] >= 5)
  if (!main.length) return { out, drops }
  const net = network(main.map((q) => q[0]), ([x, y]) => Math.hypot(x, y) < m.r, null, main.map((q) => q[1])), half = (e) => carriage(e.w) / 2
  const line = (pts, w, o) => out.push({ line: pts, w, ...o })
  // Byron's roundabout: its arms run into each other, so nothing is painted there
  const skip = m.id.startsWith('55182e4b') ? ([x, y]) => Math.hypot(x - 6.46, y + 32.96) < 32 : () => false
  // Wide streets that meet have traffic lights. The map often draws one big junction as several, joined by short pieces of road: those count as one, with nothing painted inside.
  const busy = (n) => n.out.filter(([e]) => e.w >= 10).length > 2, up = new Map(), root = (n) => { while (up.get(n) !== n) n = up.get(n); return n }
  for (const n of net.nodes.values()) if (n.out.length > 2) up.set(n, n)
  const node = (e, d) => net.nodes.get(d > 0 ? e.a : e.b)
  for (const e of net.edges) { const a = node(e, 1), b = node(e, -1); if (a !== b && up.has(a) && up.has(b) && busy(a) && busy(b) && e.len < 32) up.set(root(a), root(b)) }
  const inner = (e) => { const a = node(e, 1), b = node(e, -1); return a !== b && up.has(a) && up.has(b) && root(a) === root(b) && e.len < 45 }
  const away = (l, x, y) => { let d = 1e9; for (let i = 1; i < l.pts.length; i++) { const a = l.pts[i - 1], b = l.pts[i], ex = b[0] - a[0], ey = b[1] - a[1], t = Math.max(0, Math.min(1, ((x - a[0]) * ex + (y - a[1]) * ey) / (ex * ex + ey * ey || 1))); d = Math.min(d, Math.hypot(a[0] + ex * t - x, a[1] + ey * t - y)) } return d }
  // each arm of a junction: how far along it the other streets end, and who gives way
  const ends = new Map(), sets = new Map()
  for (const n of up.keys()) { const r = root(n); sets.set(r, [...(sets.get(r) || []), n]) }
  for (const set of sets.values()) {
    const all = [...new Set(set.flatMap((n) => n.out.map(([e]) => e)))], lights = set.length > 1 || busy(set[0])
    const A = set.flatMap((n) => n.out.filter(([e]) => !inner(e)).map(([e, d]) => { const l = net.line(e, d), q = along(l, Math.min(l.len, 7)), L = Math.hypot(q[0] - n.p[0], q[1] - n.p[1]) || 1; return { e, d, l, u: [(q[0] - n.p[0]) / L, (q[1] - n.p[1]) / L] } }))
    let best = null, top = 0
    for (const a of A) for (const b of A) if (a !== b && a.u[0] * b.u[0] + a.u[1] * b.u[1] < -0.82 && a.e.w + b.e.w > top) { top = a.e.w + b.e.w; best = [a, b] }
    for (const a of A) {
      const h = half(a.e), rest = all.filter((e) => e !== a.e); let back = 0
      while (back < Math.min(26, a.l.len * 0.6)) { const [x, y, hx, hy] = along(a.l, back); if ([-h, 0, h].every((o) => rest.every((e) => away(e, x - hy * o, y + hx * o) > half(e)))) break; back += 0.5 }
      ends.set(`${a.d > 0 ? 'a' : 'b'}${net.edges.indexOf(a.e)}`, { back, lights, waits: lights || !best?.includes(a), open: Math.max(0, ...A.filter((b) => b !== a && !best?.includes(b)).map((b) => half(b.e))) })
    }
  }
  net.edges.forEach((e, i) => {
    if (inner(e)) return
    const h = half(e), W = h * 2, E = [ends.get(`a${i}`), ends.get(`b${i}`)], l = net.line(e, 1)
    // where the lines stop at each end, and what's painted across there
    const stop = E.map((q) => (!q ? 0 : q.lights ? q.back + 5.2 : q.waits ? q.back + 0.9 : 0))
    E.forEach((q, j) => {
      if (!q?.waits || e.len < q.back + 9 || skip(j ? e.pts.at(-1) : e.pts[0])) return
      const l2 = net.line(e, j ? -1 : 1), across = (s, a, b) => { const [x, y, hx, hy] = along(l2, s); return [[x - hy * a, y + hx * a], [x - hy * b, y + hx * b]] }
      const arrives = !e.one || (e.one > 0) === !!j, from = e.one ? -h + 0.35 : 0.1, to = h - 0.35
      // leaving the junction along this arm, whoever is coming the other way keeps to the far side
      const side = (s) => (e.one ? across(s, from, to) : across(s, -left * from, -left * to))
      if (arrives && q.lights) line(side(q.back + 4.6), 0.3)
      else if (arrives) line(side(q.back + 0.55), rule.yield ? 0.3 : 0.38, { dash: rule.yield })
      if (!q.lights) return
      const s0 = q.back + 0.9, s1 = q.back + 3.5
      if (rule.cross === 'bars') for (let v = -h + 0.5; v < h - 0.4; v += 0.95) { const a = across(s0, v, v)[0], b = across(s1, v, v)[0]; line([a, b], 0.48) }
      else for (const s of [s0, s1]) line(across(s, -h + 0.2, h - 0.2), rule.cross === 'studs' ? 0.1 : 0.15, { dash: rule.cross === 'studs' ? [0.1, 0.5] : [0.6, 0.6] })
      for (const v of [-h, h]) drops.push([...across((s0 + s1) / 2, v, v)[0], 1.1])
    })
    const open = (o, trim = 0) => { const c = stop.map((s, j) => Math.max(s, E[j] && !E[j].waits ? trim * (E[j].open + 0.6) : 0)); return e.len - c[0] - c[1] < 5 ? null : beside(l, o, c[0], c[1]).pts }
    const lay = (o, w, opt, trim) => { const p = open(o, trim); if (!p || p.some(skip)) return; line(p, w, opt) }
    const each = Math.max(1, Math.round(h / 3.35))
    if (e.one) { const n = Math.max(1, Math.round(W / 3.4)); if (e.w >= 6) for (let j = 1; j < n; j++) lay(-h + (W * j) / n, 0.1, { dash: rule.lane }); return }
    if (e.w < 6.6) return
    const tint = rule.tint
    if (e.w >= 9.5 && rule.main === 'double') for (const o of [-0.1, 0.1]) lay(o, 0.1, { tint }, 1)
    else lay(0, 0.12, { dash: e.w >= 9.5 ? rule.main : rule.centre[0], tint }, e.w >= 9.5 ? 1 : 0)
    if (e.w >= 9.5) for (let j = 1; j < each; j++) for (const s of [-1, 1]) lay((s * h * j) / each, 0.1, { dash: rule.lane })
  })
  return { out, drops, net }
}
// lays the paint on a canvas. X, Y: metres to dots; k: dots a metre; col: what each tint becomes
export function draw(c, list, X, Y, k, col) {
  c.save()
  c.lineCap = 'butt'
  c.lineJoin = 'round'
  for (const q of list) {
    c.strokeStyle = c.fillStyle = col(q.tint)
    if (q.text) {
      c.save()
      c.translate(X(q.at[0]), Y(q.at[1]))
      c.rotate(-q.turn)
      c.font = `700 ${q.h * k}px "Arial Narrow", Arial, sans-serif`
      c.textAlign = 'center'
      c.textBaseline = 'alphabetic'
      const w = c.measureText(q.text).width
      c.scale((q.w * k) / w, 1.38)
      c.fillText(q.text, 0, 0)
      c.restore()
      continue
    }
    c.beginPath()
    for (const [i, [x, y]] of (q.line || q.poly).entries()) i ? c.lineTo(X(x), Y(y)) : c.moveTo(X(x), Y(y))
    if (q.poly) { c.closePath(); c.fill(); continue }
    c.setLineDash((q.dash || []).map((v) => v * k))
    c.lineWidth = Math.max(0.7, q.w * k)
    c.stroke()
  }
  c.restore()
}

// ---- small dark things: joints between slabs, cracks, covers, drains, patches where the road was dug up
function wear(c, net, m, X, Y, k, rnd) {
  const ink = (a) => { c.strokeStyle = c.fillStyle = `rgba(0,255,0,${a})` }, stroke = (P, w) => { c.beginPath(); P.forEach(([x, y], i) => (i ? c.lineTo(X(x), Y(y)) : c.moveTo(X(x), Y(y)))); c.lineWidth = w * k; c.stroke() }
  c.globalCompositeOperation = 'lighter'
  c.lineCap = 'round'
  c.lineJoin = 'round'
  for (const e of net.edges) {
    if (Math.min(...e.pts.map(([x, y]) => Math.hypot(x - m.centre[0], y - m.centre[1]))) > 160) continue
    const h = carriage(e.w) / 2, at = (s, o) => { const [x, y, hx, hy] = along(e, s); return [x - hy * o, y + hx * o] }
    for (const side of [-1, 1]) {
      ink(0.62)
      for (let s = 0.4; s < e.len; s += 1.5) stroke([at(s, side * (h + 0.17)), at(s, side * (h + 2.46))], 0.022)
      ink(0.45)
      for (let s = 0; s + 1.5 < e.len; s += 1.5) stroke([at(s, side * (h + 1.32)), at(s + 1.5, side * (h + 1.32))], 0.018)
      for (let s = 9 + rnd() * 20; s < e.len - 4; s += 26 + rnd() * 24) { ink(0.5); const o = side * (h + 0.5 + rnd() * 1.1), a = 0.3 + rnd() * 0.25; stroke([at(s - a, o - 0.24), at(s + a, o - 0.24), at(s + a, o + 0.24), at(s - a, o + 0.24), at(s - a, o - 0.24)], 0.035) }
      ink(0.34) // chewing gum
      for (let n = Math.round(e.len * 1.1); n > 0; n--) { const [x, y] = at(rnd() * e.len, side * (h + 0.25 + rnd() * 2.1)); c.beginPath(); c.arc(X(x), Y(y), (0.014 + rnd() * 0.02) * k, 0, 7); c.fill() }
      // drains in the gutter
      for (let s = 14 + rnd() * 18; s < e.len - 9; s += 38 + rnd() * 22) for (const j of range(8)) { ink(0.95); stroke([at(s + j * 0.11, side * (h - 0.36)), at(s + j * 0.11, side * (h - 0.05))], 0.055) }
    }
    for (let s = 8 + rnd() * 25; s < e.len - 6; s += 24 + rnd() * 36) { // covers
      const p = at(s, (rnd() - 0.5) * h * 1.1); ink(0.3); c.beginPath(); c.arc(X(p[0]), Y(p[1]), 0.31 * k, 0, 7); c.fill(); ink(0.6); c.lineWidth = 0.035 * k; c.beginPath(); c.arc(X(p[0]), Y(p[1]), 0.34 * k, 0, 7); c.stroke()
    }
    for (let s = 5 + rnd() * 20; s < e.len - 8; s += 13 + rnd() * 30) { // patches, their cut edges sealed with tar
      const o = (rnd() - 0.5) * h * 1.3, a = 0.8 + rnd() * 3.6, b = Math.min(h - Math.abs(o) - 0.5, 0.35 + rnd() * 0.8); if (b < 0.2) continue
      const P = [at(s, o - b), at(Math.min(e.len, s + a), o - b), at(Math.min(e.len, s + a), o + b), at(s, o + b)]; ink(0.1 + rnd() * 0.2); c.beginPath(); P.forEach(([x, y], i) => (i ? c.lineTo(X(x), Y(y)) : c.moveTo(X(x), Y(y)))); c.closePath(); c.fill(); ink(0.42); stroke([...P, P[0]], 0.04)
    }
    for (let s = 2 + rnd() * 9; s < e.len - 3; s += 5 + rnd() * 11) { // cracks wander; some have been sealed
      let u = s, o = (rnd() - 0.5) * h * 1.7; const lengthways = rnd() < 0.6, P = [at(u, o)]; for (const _ of range(5 + Math.floor(rnd() * 11))) { u += lengthways ? 0.28 + rnd() * 0.3 : (rnd() - 0.5) * 0.4; o += lengthways ? (rnd() - 0.5) * 0.3 : 0.26 + rnd() * 0.22; if (u > e.len || Math.abs(o) > h - 0.4) break; P.push(at(u, o)) } ink(0.5); stroke(P, rnd() < 0.3 ? 0.06 : 0.02)
    }
  }
  c.globalCompositeOperation = 'source-over'
}

// ---- distance to the kerb
// how far each dot is from the edge of a shape, from a picture of it with softened edges: twice the exact one-dimensional pass (Felzenszwalb and Huttenlocher)
function distances(a, n) {
  const far = 1e10, outer = new Float64Array(n * n), inner = new Float64Array(n * n), f = new Float64Array(n), v = new Uint16Array(n), z = new Float64Array(n + 1)
  for (let i = 0; i < n * n; i++) { const t = a[i * 4 + 3] / 255; outer[i] = t === 1 ? 0 : t === 0 ? far : Math.max(0, 0.5 - t) ** 2; inner[i] = t === 1 ? far : t === 0 ? 0 : Math.max(0, t - 0.5) ** 2 }
  const pass = (g, start, step) => {
    for (let q = 0; q < n; q++) f[q] = g[start + q * step]
    v[0] = 0; z[0] = -far; z[1] = far
    for (let q = 1, k = 0; q < n; q++) { let s; do { const r = v[k]; s = (f[q] - f[r] + q * q - r * r) / (q - r) / 2 } while (s <= z[k] && --k > -1); k++; v[k] = q; z[k] = s; z[k + 1] = far }
    for (let q = 0, k = 0; q < n; q++) { while (z[k + 1] < q) k++; const r = v[k]; g[start + q * step] = f[r] + (q - r) * (q - r) }
  }
  for (const g of [outer, inner]) { for (let x = 0; x < n; x++) pass(g, x, n); for (let y = 0; y < n; y++) pass(g, y * n, 1) }
  return Float32Array.from(outer, (d, i) => Math.sqrt(d) - Math.sqrt(inner[i]))
}
// the kerb as lines, the road always on the same side: marching squares, joined up and thinned out
function contour(at, n, keep) {
  const next = new Map(), key = (x, y, down) => (y * n + x) * 2 + down, where = new Map()
  const cut = (x, y, down) => { const k = key(x, y, down); if (!where.has(k)) { const a = at(x, y), b = down ? at(x, y + 1) : at(x + 1, y), t = a / (a - b); where.set(k, down ? [x, y + t] : [x + t, y]) } return k }
  for (let y = 0; y < n - 1; y++) for (let x = 0; x < n - 1; x++) {
    const c = (at(x, y) < 0 ? 1 : 0) | (at(x + 1, y) < 0 ? 2 : 0) | (at(x + 1, y + 1) < 0 ? 4 : 0) | (at(x, y + 1) < 0 ? 8 : 0); if (!c || c === 15 || !keep(x, y)) continue
    const B = () => cut(x, y, 0), R = () => cut(x + 1, y, 1), T = () => cut(x, y + 1, 0), L = () => cut(x, y, 1), go = (a, b) => next.set(a, b)
    // going so that the road is on the left
    if (c === 1) go(B(), L()); else if (c === 2) go(R(), B()); else if (c === 3) go(R(), L()); else if (c === 4) go(T(), R()); else if (c === 5) { go(B(), L()); go(T(), R()) } else if (c === 6) go(T(), B()); else if (c === 7) go(T(), L()); else if (c === 8) go(L(), T()); else if (c === 9) go(B(), T()); else if (c === 10) { go(R(), B()); go(L(), T()) } else if (c === 11) go(R(), T()); else if (c === 12) go(L(), R()); else if (c === 13) go(B(), R()); else go(L(), B())
  }
  const into = new Set(next.values()), out = [], walk = (k) => { const p = [where.get(k)], first = k; while (next.has(k)) { const q = next.get(k); next.delete(k); k = q; p.push(where.get(k)); if (k === first) break } return p }
  for (const k of [...next.keys()]) if (!into.has(k)) out.push(walk(k)); for (const k of [...next.keys()]) if (next.has(k)) out.push(walk(k))
  return out.filter((p) => p.length > 6)
}
function smooth(p, times) { const ring = Math.hypot(p[0][0] - p.at(-1)[0], p[0][1] - p.at(-1)[1]) < 1e-6; for (let t = 0; t < times; t++) p = p.map((q, i) => { if (!ring && (!i || i === p.length - 1)) return q; const a = p[i ? i - 1 : p.length - 2], b = p[i < p.length - 1 ? i + 1 : 1]; return [(a[0] + 2 * q[0] + b[0]) / 4, (a[1] + 2 * q[1] + b[1]) / 4] }); return p }
function thin(p, off, longest) {
  const keep = new Uint8Array(p.length); keep[0] = keep[p.length - 1] = 1; const work = [[0, p.length - 1]]
  while (work.length) { const [a, b] = work.pop(); if (b - a < 2) continue; const ex = p[b][0] - p[a][0], ey = p[b][1] - p[a][1], L = Math.hypot(ex, ey); let far = -1, k = -1; for (let i = a + 1; i < b; i++) { const d = L < 1e-6 ? Math.hypot(p[i][0] - p[a][0], p[i][1] - p[a][1]) : Math.abs((p[i][0] - p[a][0]) * ey - (p[i][1] - p[a][1]) * ex) / L; if (d > far) { far = d; k = i } } if (far > off || L > longest) { if (far <= off) k = (a + b) >> 1; keep[k] = 1; work.push([a, k], [k, b]) } }
  return p.filter((_, i) => keep[i])
}

// within a few metres of the kerb, the distance to the line itself. The picture is only good to a few centimetres, which shows as a wavy gutter.
function trueUp(D, lines, N, dot, cx, cy) {
  const near = new Float32Array(N * N).fill(1e9), M = 3, at = (v, c) => (v - c) * dot + N / 2 - 0.5
  for (const L of lines) {
    // which way is out onto the footpath: along each piece, and at the points between two
    const out = L.slice(1).map(([x, y], i) => { const ex = x - L[i][0], ey = y - L[i][1], l = Math.hypot(ex, ey) || 1; return [ey / l, -ex / l] }), corner = L.map((_, i) => { const a = out[Math.max(0, i - 1)], b = out[Math.min(out.length - 1, i)]; return [a[0] + b[0], a[1] + b[1]] })
    for (let i = 1; i < L.length; i++) {
      const [ax, ay] = L[i - 1], [bx, by] = L[i], ex = bx - ax, ey = by - ay, q = ex * ex + ey * ey || 1e-9
      for (let y = Math.max(0, Math.ceil(at(Math.min(ay, by) - M, cy))); y <= Math.min(N - 1, at(Math.max(ay, by) + M, cy)); y++) for (let x = Math.max(0, Math.ceil(at(Math.min(ax, bx) - M, cx))); x <= Math.min(N - 1, at(Math.max(ax, bx) + M, cx)); x++) {
        const u = (x + 0.5 - N / 2) / dot + cx, v = (y + 0.5 - N / 2) / dot + cy, t = Math.max(0, Math.min(1, ((u - ax) * ex + (v - ay) * ey) / q)), px = u - ax - ex * t, py = v - ay - ey * t, d = Math.hypot(px, py), k = y * N + x
        if (d >= M || d >= near[k]) continue
        const n = t === 0 ? corner[i - 1] : t === 1 ? corner[i] : out[i - 1]
        near[k] = d
        D[k] = px * n[0] + py * n[1] < 0 ? -d : d
      }
    }
  }
}

// how high the drawn ground is: the same flat triangles, so what's laid on it neither floats nor sinks
export function surface(m) {
  const n = m.heights[0].length, P = (i, j) => { const a = ((j % n) / n) * 2 * Math.PI; return [m.rings[i] * Math.cos(a), m.rings[i] * Math.sin(a), m.heights[i][j % n]] }
  return (x, y) => {
    const r = Math.hypot(x, y), j = Math.min(n - 1, Math.floor((((Math.atan2(y, x) / (2 * Math.PI)) % 1) + 1) % 1 * n)); let i = 0; while (i < m.rings.length - 2 && m.rings[i + 1] < r) i++
    const B = P(i + 1, j), D = P(i, j + 1), side = (B[0] - D[0]) * (y - D[1]) - (B[1] - D[1]) * (x - D[0]), A = P(i, j), first = i && ((B[0] - D[0]) * (A[1] - D[1]) - (B[1] - D[1]) * (A[0] - D[0])) * side >= 0, C = first ? A : P(i + 1, j + 1)
    const d = (D[1] - C[1]) * (B[0] - C[0]) + (C[0] - D[0]) * (B[1] - C[1]) || 1e-9, u = ((D[1] - C[1]) * (x - C[0]) + (C[0] - D[0]) * (y - C[1])) / d, v = ((C[1] - B[1]) * (x - C[0]) + (B[0] - C[0]) * (y - C[1])) / d
    return B[2] * u + D[2] * v + C[2] * (1 - u - v)
  }
}

const shared = /* glsl */ `
  uniform sampler2D tKerb, tPaint, tGrit; uniform vec3 kerbAt, tar; uniform float paintHalf, paintDot; uniform vec4 apronAt, apron; uniform vec2 tarred;
  float streetK, streetRough, laid; vec3 streetBump, streetCol;`

// m.dip is set here: how far below the footpath the road is at a point, which everything standing on it follows.
// own: what a venue knows about its own kerb. drops: [x, y, r] where it comes down for a drive; apron: a strip of concrete along the edge of the road, { at, turn, from, to, end, w }, in metres
// along the street from `at`: pale slabs, then from `to` an older one cut off at a slant by `end`; tarred: [from, to], a stretch of footpath patched with asphalt; inlet: [from, to], where storm water runs in through holes in the kerb.
export function street(m, { country, keep, coarse, bays = [], extra, own = {}, tar = '#5a5a58', kerbCol = '#a5a29a' }) {
  const roads = m.road.filter((r) => r[0] >= 5), [cx, cy] = m.centre, paint = markings(m, country, extra)
  const near = roads.some((r) => { const p = pairs(r.slice(1)); return p.some((q, i) => { const a = p[Math.max(0, i - 1)], ex = q[0] - a[0], ey = q[1] - a[1], t = Math.max(0, Math.min(1, ((cx - a[0]) * ex + (cy - a[1]) * ey) / (ex * ex + ey * ey || 1))); return Math.hypot(a[0] + ex * t - cx, a[1] + ey * t - cy) < NEAR + 14 }) })
  if (!near) return { paint }
  // the carriageway, drawn once and turned into distances from its edge
  const N = 1024, dot = N / (2 * END), c = new OffscreenCanvas(N, N).getContext('2d', { willReadFrequently: true }), X = (x) => (x - cx) * dot + N / 2, Y = (y) => (y - cy) * dot + N / 2
  c.lineCap = c.lineJoin = 'round'
  for (const r of roads) { c.lineWidth = carriage(r[0]) * dot; c.beginPath(); for (let i = 1; i < r.length; i += 2) i > 1 ? c.lineTo(X(r[i]), Y(r[i + 1])) : c.moveTo(X(r[i]), Y(r[i + 1])); c.stroke() }
  for (const q of corners(roads, carriage, 300)) corner(c, q, 0, X, Y)
  const D = distances(c.getImageData(0, 0, N, N).data, N).map((d) => d / dot)
  const lines = contour((x, y) => D[y * N + x], N, (x, y) => Math.hypot(x - N / 2, y - N / 2) < (END - 1.5) * dot).map((raw) => thin(smooth(raw, 8), 0.05, 26).map(([x, y]) => [(x + 0.5 - N / 2) / dot + cx, (y + 0.5 - N / 2) / dot + cy]))
  trueUp(D, lines, N, dot, cx, cy)
  const off = (x, y) => { const u = Math.max(0, Math.min(N - 1.001, X(x) - 0.5)), v = Math.max(0, Math.min(N - 1.001, Y(y) - 0.5)), i = Math.floor(u), j = Math.floor(v), f = u - i, g = v - j, k = j * N + i; return (D[k] * (1 - f) + D[k + 1] * f) * (1 - g) + (D[k + N] * (1 - f) + D[k + N + 1] * f) * g }
  // where the kerb comes down: lanes, the venue's own drives, and crossings
  const drops = [...paint.drops, ...(own.drops || [])].map((d) => [...d])
  for (const r of m.road) if (r[0] >= 3 && r[0] < 5) { const l = measure(pairs(r.slice(1))); for (let s = 0; s <= l.len; s += 1) { const [x, y] = along(l, s); if (Math.hypot(x - cx, y - cy) < END && Math.abs(off(x, y)) < 1.2) drops.push([x, y, r[0] / 2 + 0.3]) } }
  for (const [x, y, a] of bays) for (let s = -7; s <= 7; s += 0.8) { const u = x + Math.sin(a) * s, v = y - Math.cos(a) * s; if (Math.abs(off(u, v)) < 1.2) drops.push([u, v, 1.9]) }
  const drop = (x, y) => { let k = 0; for (const [a, b, r] of drops) { const d = Math.hypot(x - a, y - b); if (d < r + 0.9) k = Math.max(k, 1 - smoothstep(d, r, r + 0.9)) } return k }
  const depth = (x, y, d) => (KERB - CROWN * smoothstep(-d, 0, 5)) * (1 - smoothstep(Math.hypot(x - cx, y - cy), NEAR + 6, END - 5)) * (1 - 0.86 * drop(x, y) * smoothstep(d, -0.8, -0.04))
  m.dip = (x, y) => { if (Math.hypot(x - cx, y - cy) > END - 2) return 0; const d = off(x, y); return d >= 0 ? 0 : depth(x, y, d) * smoothstep(-d, 0, 0.12) }

  // paint and wear, in two channels of one picture
  const S = coarse ? 2048 : 4096, H = 64, k = S / (2 * H), pc = document.createElement('canvas').getContext('2d'); pc.canvas.width = pc.canvas.height = S; pc.fillStyle = '#000'; pc.fillRect(0, 0, S, S)
  const PX = (x) => (x - cx) * k + S / 2, PY = (y) => S / 2 - (y - cy) * k; let seed = 1 + (numberOf(m.id, 6) % 99991); const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647
  if (paint.net) wear(pc, paint.net, m, PX, PY, k, rnd); pc.globalCompositeOperation = 'lighter'; draw(pc, paint.out, PX, PY, k, () => '#f00'); pc.globalCompositeOperation = 'source-over'
  const tPaint = keep(new THREE.CanvasTexture(pc.canvas)); tPaint.format = THREE.RGFormat; tPaint.anisotropy = 16
  const tKerb = keep(new THREE.DataTexture(Uint16Array.from(D, THREE.DataUtils.toHalfFloat), N, N, THREE.RedFormat, THREE.HalfFloatType)); tKerb.minFilter = tKerb.magFilter = THREE.LinearFilter; tKerb.needsUpdate = true
  const U = { tKerb: { value: tKerb }, tPaint: { value: tPaint }, tGrit: { value: microtexture() }, kerbAt: { value: new THREE.Vector3(cx, cy, END) }, paintHalf: { value: H }, paintDot: { value: 1 / k }, apronAt: { value: new THREE.Vector4(...(own.apron?.at || [0, 0]), Math.cos(own.apron?.turn || 0), Math.sin(own.apron?.turn || 0)) }, apron: { value: new THREE.Vector4(own.apron?.from || 0, own.apron?.to || 0, own.apron?.end || 0, own.apron?.w || 0) }, tarred: { value: new THREE.Vector2(...(own.tarred || [0, 0])) }, tar: { value: new THREE.Color(tar) } }

  // The ground is left out where the road is, and its footpaths get joints and stains. The road has the same shader with asphalt laid over the map's flat colour.
  const pave = (sh, road) => {
    Object.assign(sh.uniforms, U)
    sh.fragmentShader = shared + sh.fragmentShader
      .replace('diffuseColor *= sampled;', road ? asphalt : /* glsl */ `diffuseColor *= sampled;
      streetK = 0.; streetRough = 1.; streetBump = vec3(0.); streetCol = vec3(0.); laid = 0.;
      { vec2 rel = vec2(vXZ.x,-vXZ.y)-kerbAt.xy; float rr = length(rel);
        if (rr < kerbAt.z-2.) {
          float sd = texture2D(tKerb, rel/(2.*kerbAt.z)+.5).r;
          if (sd < .09) discard;
          float px = length(fwidth(vXZ))+1e-5, near = 1.-smoothstep(.012,.06,px), k = (1.-smoothstep(${NEAR - 6}.,${NEAR + 6}.,rr))*(1.-smoothstep(2.44,2.52,sd));
          if (k > 0.) {
            vec3 at = vec3(vXZ.x,0.,vXZ.y); float grey = 1.-smoothstep(0.,.03,diffuseColor.g-diffuseColor.r);
            vec4 grit = texture2D(tGrit,vXZ/1.3); float joint = texture2D(tPaint, rel/(2.*paintHalf)+.5).g;
            float slab = grain(floor(vec3(vXZ.x*.55+vXZ.y*.31,0.,vXZ.y*.55-vXZ.x*.31))*3.7), stain = smoothstep(.56,.82,grain(at*1.1+4.)*.6+grain(at*4.3)*.4);
            float t = (.93+.14*slab)*(1.-.2*stain)*(1.+(grit.r-.5)*.26*near)*(.88+.24*grain(at*.6));
            streetCol = diffuseColor.rgb*t*(1.-.62*joint); laid = k*grey;
            if (tarred.y > tarred.x) { vec2 d = rel+kerbAt.xy-apronAt.xy; float u = dot(d,apronAt.zw)+(grain(at*2.)-.5)*.12, q = dot(d,vec2(-apronAt.w,apronAt.z)), on = smoothstep(tarred.x-px,tarred.x+px,u)*(1.-smoothstep(tarred.y-px,tarred.y+px,u))*step(-9.,q);
              float edge = on*(1.-smoothstep(.02,.05+px,min(u-tarred.x,tarred.y-u)));
              streetCol = mix(streetCol,vec3(.088,.086,.083)*(.72+.56*grain(at*.8))*(1.+(grit.r-.5)*near)*(1.-.5*edge),on*.94); }
            streetBump = vec3(grit.r-texture2D(tGrit,(vXZ+vec2(.004,0.))/1.3).r,0.,grit.r-texture2D(tGrit,(vXZ+vec2(0.,.004))/1.3).r)*.22*near*k*grey;
          }
        }
      }`)
      .replace('#include <normal_fragment_maps>', `#include <normal_fragment_maps>
      normal = normalize(normal+(viewMatrix*vec4(streetBump,0.)).xyz);`)
      .replace('vec2 cq = ', 'diffuseColor.rgb = mix(diffuseColor.rgb,streetCol,laid);\n      vec2 cq = ')
      .replace('float footprint = length(fwidth(vXZ));', 'float footprint = length(fwidth(vXZ));\n    roughnessFactor = mix(roughnessFactor,streetRough,streetK);')
  }

  const top = surface(m)
  // short enough steps along each kerb to follow it down to a crossing and up again
  const steps = lines.map((L) => L.flatMap(([x, y], i) => { if (!i) return [[x, y]]; const [a, b] = L[i - 1], n = Math.max(1, Math.ceil(Math.hypot(x - a, y - b) / 0.7)); return Array.from({ length: n }, (_, k) => [a + ((x - a) * (k + 1)) / n, b + ((y - b) * (k + 1)) / n]) }))
  // the way out onto the footpath at each point of a kerb
  const outward = (L, i) => { const a = L[Math.max(0, i - 1)], b = L[Math.min(L.length - 1, i + 1)], l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1; return [(b[1] - a[1]) / l, -(b[0] - a[0]) / l] }
  // the carriageway: a grid over the middle and, by the kerbs, strips that follow them
  function road(uv) {
    const step = 0.6, n = Math.ceil((2 * END) / step), id = new Map(), P = [], I = [], V = [], C = [], put = (x, y, h) => { P.push(x, h, -y); V.push(...uv(x, y)); C.push(1, 1, 1); return P.length / 3 - 1 }
    const vertex = (i, j) => { const q = j * (n + 1) + i; if (!id.has(q)) { const x = cx - END + i * step, y = cy - END + j * step, d = off(x, y); id.set(q, d > -0.8 && Math.hypot(x - cx, y - cy) < END - 3 ? -1 : put(x, y, top(x, y) - depth(x, y, d))) } return id.get(q) }
    for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) { const x = cx - END + (i + 0.5) * step, y = cy - END + (j + 0.5) * step; if (Math.hypot(x - cx, y - cy) > END - 0.4 || off(x, y) > 0.62) continue; const a = vertex(i, j), b = vertex(i + 1, j), d = vertex(i, j + 1), e = vertex(i + 1, j + 1); if (Math.min(a, b, d, e) >= 0) I.push(a, b, e, a, e, d) }
    const across = [0.03, -0.06, -0.2, -0.36, -0.62, -0.95, -1.75], w = across.length
    for (const L of steps) L.forEach(([x, y], i) => { const [nx, ny] = outward(L, i), base = P.length / 3; for (const o of across) { const u = x + nx * o, v = y + ny * o; put(u, v, top(u, v) - depth(u, v, Math.min(-0.02, o)) + (o > -1 ? 0.004 : -0.004)) } if (i) for (let k = 0; k < w - 1; k++) { const p = base - w + k, q = base + k; I.push(p, q + 1, p + 1, p, q, q + 1) } })
    const g = new THREE.BufferGeometry(), set = (k, v, s) => g.setAttribute(k, new THREE.Float32BufferAttribute(v, s)); set('position', P, 3); set('uv', V, 2); set('color', C, 3); g.setIndex(I); g.computeVertexNormals(); return g
  }
  // the kerb: a battered face, a rounded nose and a flat top, poured in lengths
  function kerb({ pit, pitT }) {
    const P = [], I = [], T = []
    for (const L of steps) {
      let run = 0
      L.forEach(([x, y], i) => {
        const [nx, ny] = outward(L, i), d = depth(x, y, -0.03), base = P.length / 3
        if (i) run += Math.hypot(x - L[i - 1][0], y - L[i - 1][1])
        ;[[-0.012, -d - 0.05], [0.012, -Math.min(d, 0.03)], [0.045, 0.004], [0.158, 0.008], [0.17, -0.03]].forEach(([o, up], j) => { const u = x + nx * o, v = y + ny * o; P.push(u, top(u, v) + up, -v); T.push(run, j) })
        if (i) for (let j = 0; j < 4; j++) { const p = base - 5 + j, q = base + j; I.push(p, q, q + 1, p, q + 1, p + 1) }
      })
    }
    if (!P.length) return null
    const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); g.setAttribute('uv', new THREE.Float32BufferAttribute(T, 2)); g.setIndex(I); g.computeVertexNormals()
    const mt = keep(new THREE.MeshStandardMaterial({ color: kerbCol, roughness: 0.92, side: THREE.DoubleSide }))
    mt.onBeforeCompile = (sh) => {
      Object.assign(sh.uniforms, { tGrit: U.tGrit, pit, pitT, apronAt: U.apronAt, inlet: { value: new THREE.Vector2(...(own.inlet || [0, 0])) } })
      sh.vertexShader = 'varying vec2 vRun; varying vec3 vWo;\n' + sh.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nvRun = uv; vWo = position;')
      sh.fragmentShader = 'varying vec2 vRun; varying vec3 vWo; uniform sampler2D tGrit; uniform vec4 pit, apronAt; uniform vec2 inlet; uniform float pitT;\n' + sh.fragmentShader.replace('#include <color_fragment>', /* glsl */ `#include <color_fragment>
        { vec2 pd = vWo.xz - pit.xy; if (pit.z > 0. && all(lessThan(abs(vec2(pd.x*cos(pitT)-pd.y*sin(pitT), pd.x*sin(pitT)+pd.y*cos(pitT))), pit.zw))) discard; }
        { float px = length(fwidth(vWo))+1e-5, near = 1.-smoothstep(.012,.06,px), j = abs(fract(vRun.x/2.4+.5)-.5)*2.4;
          float face = 1.-smoothstep(.6,1.9,vRun.y); vec4 grit = texture2D(tGrit,vec2(vWo.x+vWo.z,vWo.y*2.+vWo.x-vWo.z)/1.1);
          diffuseColor.rgb *= (.78+.42*grain(vWo*vec3(1.7,.3,1.7)))*(1.+(grit.r-.5)*.3*near)*(1.-.55*(1.-smoothstep(.006,.012+px,j)))*(1.-face*(.24+.3*grain(vWo*vec3(5.,9.,5.))));
          if (inlet.y > inlet.x) { vec2 d = vec2(vWo.x,-vWo.z)-apronAt.xy; float u = dot(d,apronAt.zw), q = dot(d,vec2(-apronAt.w,apronAt.z)), hole = abs(fract((u-inlet.x)/.27)-.5)*.27;
            diffuseColor.rgb *= 1.-.95*step(-6.,q)*step(inlet.x,u)*step(u,inlet.y)*(1.-smoothstep(.088-px,.088+px,hole))*(1.-smoothstep(.78,.86,vRun.y))*smoothstep(.12,.2,vRun.y); } }`)
    }
    mt.customProgramCacheKey = () => 'kerb'
    const o = new THREE.Mesh(keep(g), mt); o.castShadow = o.receiveShadow = true; o.renderOrder = 3; return o
  }
  return { paint, pave, road, kerb, off, lines }
}

const asphalt = /* glsl */ `diffuseColor *= sampled;
      { vec2 rel = vec2(vXZ.x,-vXZ.y)-kerbAt.xy; float rr = length(rel), sd = texture2D(tKerb, rel/(2.*kerbAt.z)+.5).r;
        float px = length(fwidth(vXZ))+1e-5, near = 1.-smoothstep(.006,.035,px), mid = 1.-smoothstep(.05,.3,px);
        streetK = 1.-smoothstep(${NEAR - 6}.,${NEAR + 6}.,rr);
        vec3 at = vec3(vXZ.x,0.,vXZ.y); vec4 grit = texture2D(tGrit,vXZ/1.1), blot = texture2D(tGrit,vXZ.yx/9.7);
        vec2 marks = vec2(0.);
        if (rr < paintHalf) { vec2 uv = rel/(2.*paintHalf)+.5; marks = texture2D(tPaint,uv).rg; float e = .45*paintDot/(2.*paintHalf); // up close, four more looks round the dot take the steps off slanting edges
          marks.r = mix(marks.r,(texture2D(tPaint,uv+vec2(e,e)).r+texture2D(tPaint,uv+vec2(-e,e)).r+texture2D(tPaint,uv+vec2(e,-e)).r+texture2D(tPaint,uv-vec2(e,e)).r)*.25,near); }
        // Lanes are counted in from the kerb. Tyres polish two strips of each; oil drips down the middle.
        float lane = fract(-sd/3.3), along = 1.-smoothstep(6.4,8.6,-sd), old = grain(at*.21+3.)*.55+grain(at*.83)*.3+blot.a*.15;
        float tyre = exp(-pow((lane-.27)/.1,2.))+exp(-pow((lane-.73)/.1,2.)), oil = exp(-pow((lane-.5)/.08,2.));
        vec3 c = tar*mix(vec3(.7,.72,.76),vec3(1.32,1.3,1.25),smoothstep(.22,.78,old));
        c *= 1.+along*mid*(.1*tyre-.2*oil*smoothstep(.35,.75,grain(at*.5+11.)));
        c *= 1.+((grit.r-.5)*.95+(grit.a-.5)*.4)*near+(blot.a-.5)*.32*mid;
        c += vec3(.12,.118,.112)*smoothstep(.7,.9,grit.r)*near*.55;
        c *= 1.-.68*marks.g;
        streetRough = .93-.1*tyre-.07*marks.g;
        // the gutter: a strip of concrete, darkest where water and leaves collect against the kerb
        float g = smoothstep(-.345-px,-.33+px,sd), dirt = smoothstep(-.2,-.01,sd)*(.35+.65*grain(at*2.1));
        vec3 pan = vec3(.27,.262,.24)*(.72+.42*grain(at*1.3))*(1.+(grit.r-.5)*.3*near); pan = mix(pan,vec3(.075,.062,.045),dirt*.82);
        pan *= 1.-.9*marks.g;
        float leaf = smoothstep(.76,.81,grain(at*vec3(31.,1.,23.)))*smoothstep(-.42,-.04,sd)*smoothstep(.5,.75,grain(at*.7+5.))*near;
        c = mix(c,pan,g);
        if (apron.w > 0.) { vec2 d = rel+kerbAt.xy-apronAt.xy; float u = dot(d,apronAt.zw), q = dot(d,vec2(-apronAt.w,apronAt.z)), across = clamp(-sd/apron.w,0.,1.), fresh = 1.-smoothstep(apron.y-px,apron.y+px,u+(across-.5)*.12), last = apron.z-2.4*(1.-across);
          float ragged = (grain(at*.9)-.5)*.05+(grain(at*6.)-.5)*.03, on = step(-8.6,q)*step(apron.x,u)*(1.-smoothstep(last-px,last+px,u+ragged*2.))*smoothstep(-apron.w-px,-apron.w+px,sd+ragged);
          float bay = floor((u-apron.y)/4.4), joint = min(abs(fract((u-apron.y)/4.4+.5)-.5)*4.4,min(abs(sd+apron.w+ragged),abs(u-last))); joint = 1.-smoothstep(.006,.011+px*1.1,joint);
          float crack = (1.-fresh)*(1.-smoothstep(.003,.009+px*.8,abs(grain(at*.42+9.)-.5)*.42))*mid;
          vec3 slab = mix(vec3(.235,.23,.215)*(.72+.5*grain(at*1.4)),vec3(.47,.472,.46)*(.9+.14*grain(at*.7))*(.93+.12*grain(vec3(bay,3.,7.))),fresh)*(1.+(grit.r-.5)*.3*near)*(.94+.12*grain(at*9.));
          slab *= 1.-.22*smoothstep(.55,.8,grain(at*.35+2.))*(1.-.5*fresh); slab = mix(slab,vec3(.085,.075,.058),dirt*.6*g); slab *= 1.-.72*max(joint*(.35+.65*near),crack);
          c = mix(c,slab,on); streetRough = mix(streetRough,.9,on); }
        c = mix(c,vec3(.125,.085,.045)*(.6+.8*grit.g),leaf*.8);
        // Paint: sharpened from its picture, then worn where tyres cross it.
        float cell = .5*px/paintDot, s = clamp(cell,.07,.5), worn = grain(at*11.)*.45+grain(at*41.)*.55;
        float white = smoothstep(.5-s,.5+s,marks.r+(worn-.5)*.12*near*step(.02,marks.r)); white *= mix(1.,smoothstep(.16,.42,worn+.12*(1.-tyre)),.55*mid)*.93;
        float gold = smoothstep(.05,.16,sampled.r-sampled.b);
        c = mix(c,mix(vec3(.61,.61,.585),vec3(.6,.36,.055),gold)*(.86+.24*grain(at*3.1))*(1.+(grit.r-.5)*.2*near),white);
        streetRough = mix(streetRough,.7,max(white,g*.4));
        streetBump = vec3(grit.r-texture2D(tGrit,(vXZ+vec2(.004,0.))/1.1).r,0.,grit.r-texture2D(tGrit,(vXZ+vec2(0.,.004))/1.1).r)*.5*near*(1.-.6*white)*streetK;
        streetCol = c; laid = streetK;
      }`
