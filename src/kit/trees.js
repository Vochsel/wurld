// Trees and plants grown from simple rules: a trunk and limbs, then clumps thatched all over with leaves that hang like roof tiles, lit as one soft crown.
// Each kind has a few shapes and two levels of detail; every tree is a turned, scaled and slightly tinted copy of one of them.
import * as THREE from 'three'
import { LIPS, PIT, dice } from './geo.js'

const C = (h) => new THREE.Color(h), V = (x, y, z) => new THREE.Vector3(x, y, z), mix = (a, b, k) => a + (b - a) * k, SHAPES = 3
const balls = [0, 1, 2].map((d) => new THREE.IcosahedronGeometry(1, d).attributes.position)
const lump = (x, y, z, s) => 0.5 + 0.25 * (Math.sin(x * 2.3 + s) * Math.cos(z * 2.9 - s * 1.7) + Math.sin(y * 3.1 + s * 2.3 + x))

class Plant {
  constructor(r) { this.p = []; this.n = []; this.c = []; this.w = []; this.r = r }
  // sway: how much this corner moves in the wind
  v(p, n, c, w) { this.p.push(p.x, p.y, p.z); this.n.push(n.x, n.y, n.z); this.c.push(c.r, c.g, c.b); this.w.push(w) }
  limb(a, b, ra, rb, col, n = 6, sway = 0) {
    const d = b.clone().sub(a).normalize(), s = V(1, 0, 0.01).cross(d).normalize(), t = d.clone().cross(s), at = (o, r, i) => { const k = (i / n) * 2 * Math.PI, q = s.clone().multiplyScalar(Math.cos(k)).addScaledVector(t, Math.sin(k)); return [o.clone().addScaledVector(q, r), q] }, lo = C(col).multiplyScalar(0.8), hi = C(col)
    for (let i = 0; i < n; i++) { const [p, x] = at(a, ra, i), [q, y] = at(a, ra, i + 1), [r, z] = at(b, rb, i + 1), [u, w] = at(b, rb, i); this.v(p, x, lo, 0); this.v(q, y, lo, 0); this.v(r, z, hi, sway); this.v(p, x, lo, 0); this.v(r, z, hi, sway); this.v(u, w, hi, sway) }
  }
  // a clump: lumpy, darker underneath and near the middle of the crown
  // shade: how much darker, for when leaves go over it
  clump(o, r, sq, pal, crown, seed, d = 1, shade = 0) {
    const inner = this.foliage && shade && !this.distant ? .42 : 1  // seen through gaps in the leaves, the middle of a crown is in deep shade
    const under = this.foliage && shade && !this.distant; if (this.foliage && shade) r *= this.distant ? .96 : .746
    if (this.distant) d = 0
    const P = balls[d], Q = [V(0, 0, 0), V(0, 0, 0), V(0, 0, 0)], n = V(0, 0, 0), f = V(0, 0, 0), e = V(0, 0, 0), col = C('#000')
    for (let i = 0; i < P.count; i += 3) {
      Q.forEach((q, j) => { const x = P.getX(i + j), y = P.getY(i + j), z = P.getZ(i + j), k = r * mix(0.62, 1.22, lump(x * 3.1, y * 2.7, z * 3.3, seed)); q.set(o.x + x * k, o.y + y * k * sq * (under && y > 0 ? .66 : 1), o.z + z * k) })
      f.copy(Q[1]).sub(Q[0]).cross(e.copy(Q[2]).sub(Q[0])).normalize(); const j = (this.r() - 0.5) * 0.14
      for (const q of Q) { n.copy(q).sub(crown.at).divide(crown.size).multiplyScalar(0.8).addScaledVector(f, 0.18).normalize(); this.v(q, n, this.leafCol(col, q, crown, pal, j * 0.4 - shade).multiplyScalar(inner), 0.6) }
    }
  }
  leafCol(col, q, crown, [lo, hi], j) { const h = (q.y - crown.at.y) / crown.size.y, out = Math.hypot((q.x - crown.at.x) / crown.size.x, (q.z - crown.at.z) / crown.size.z, h); return col.copy(lo).lerp(hi, Math.min(1, Math.max(0, 0.5 + h * 0.4 + (out - 0.85) * 0.5 + j))) }
  // loose leaves over a clump
  spray(o, r, sq, pal, crown, k, size, droop = 0) {
    const n = V(0, 0, 0), col = C('#000')
    for (let i = 0; i < k; i++) {
      const a = this.r() * 6.283, e = Math.asin(mix(-0.55, 1, this.r())), d = V(Math.cos(a) * Math.cos(e), Math.sin(e), Math.sin(a) * Math.cos(e)), c = V(o.x + d.x * r * 1.02, o.y + d.y * r * sq * 1.02, o.z + d.z * r), s = size * mix(0.6, 1.3, this.r()), u = V(this.r() - 0.5, (this.r() - 0.5) * (1 - droop), this.r() - 0.5).normalize(), t = d.clone().multiplyScalar(1 - droop).add(V(0, -droop * 1.3, 0)).add(V(this.r() - 0.5, this.r() - 0.5, this.r() - 0.5).multiplyScalar(0.8)).normalize()
      n.copy(c).sub(crown.at).divide(crown.size).add(d.multiplyScalar(0.4)).normalize(); const p = [c.clone().addScaledVector(u, -s * 0.5), c.clone().addScaledVector(u, s * 0.5), c.clone().addScaledVector(t, s * 1.15)]; this.leafCol(col, c, crown, pal, (this.r() - 0.4) * 0.35); p.forEach((x) => this.v(x, n, col, 1))
    }
  }
  // leaves laid over a clump from the bottom up, each pointing down and out over the one below. It follows the clump's own lumps.
  thatch(o, r, sq, pal, crown, k, size, seed, droop = 0) {
    if (this.foliage) return this.foliage.thatch(this, o, r, sq, pal, crown, k, size, seed, droop)
    const n = V(0, 0, 0), d = V(0, 0, 0), col = C('#000'), dim = C('#000')
    for (let i = 0; i < k; i++) {
      const h = 1 - (1.72 * (i + 0.5)) / k, a = i * 2.39996 + this.r() * 0.5, w = Math.sqrt(Math.max(0, 1 - h * h)); d.set(Math.cos(a) * w, h, Math.sin(a) * w); const R = r * mix(0.62, 1.22, lump(d.x * 3.1, d.y * 2.7, d.z * 3.3, seed)) * mix(0.97, 1.07, this.r()), c = V(o.x + d.x * R, o.y + d.y * R * sq, o.z + d.z * R), s = size * mix(0.75, 1.25, this.r())
      const t = V(d.x * 0.75, -0.42 - droop * 1.3 - Math.max(0, h) * 0.12, d.z * 0.75).add(V(this.r() - 0.5, this.r() - 0.5, this.r() - 0.5).multiplyScalar(0.75)).normalize(), u = t.clone().cross(d).add(V(this.r() - 0.5, this.r() - 0.5, this.r() - 0.5).multiplyScalar(0.4)).normalize(), b = c.clone().addScaledVector(t, -s * 0.45), e = c.clone().addScaledVector(t, s * 0.75), m = c.clone().addScaledVector(d, s * 0.1), W = s * mix(0.36, 0.2, droop)
      n.copy(c).sub(crown.at).divide(crown.size).multiplyScalar(0.75).addScaledVector(d, 0.6).normalize(); this.leafCol(col, c, crown, pal, (this.r() - 0.42) * 0.42); dim.copy(col).multiplyScalar(0.82)
      const l = m.clone().addScaledVector(u, -W), g = m.clone().addScaledVector(u, W); this.v(b, n, dim, 0.7); this.v(g, n, col, 0.9); this.v(e, n, col, 1); this.v(b, n, dim, 0.7); this.v(e, n, col, 1); this.v(l, n, col, 0.9)
    }
  }
  // a long leaf that arches out and down. teeth: how many leaflets a side; 0 draws it whole
  frond(o, a, len, rise, fall, wide, pal, teeth, steps = 6) {
    const dir = V(Math.cos(a), 0, Math.sin(a)), side = V(-Math.sin(a), 0, Math.cos(a)), at = (k) => o.clone().addScaledVector(dir, len * (k - 0.12 * k * k)).add(V(0, rise * len * Math.sin(Math.min(1, k * 1.25) * 1.57) - fall * len * k * k, 0)), up = (k) => V(dir.x * k * 0.7, 1 - k * 0.3, dir.z * k * 0.7).normalize(), W = (k) => wide * len * Math.sin(Math.min(1, 0.16 + k * 0.95) * 3.05), col = C('#000')
    const N = teeth || steps
    for (let i = 0; i < N; i++) {
      const k0 = (i + 0.4) / N, k1 = teeth ? (i + 1.25) / N : (i + 1.4) / N, p = at(Math.min(1, k0)), q = at(Math.min(1, k1)), n = up(k0)
      for (const s of [-1, 1]) { const e = at(Math.min(1, k0 + 0.16)).addScaledVector(side, s * W(k0)).add(V(0, -W(k0) * 0.5, 0)), m = n.clone().addScaledVector(side, s * 0.4).normalize(); col.copy(pal[0]).lerp(pal[1], mix(0.3, 1, k0) * mix(0.75, 1, this.r())); this.v(p, m, col, k0); this.v(q, m, col, k1); this.v(e, m, col, k0 + 0.3); if (!teeth) { const f = at(Math.min(1, k1 + 0.1)).addScaledVector(side, s * W(Math.min(1, k1))).add(V(0, -W(Math.min(1, k1)) * 0.5, 0)); this.v(q, m, col, k1); this.v(f, m, col, k1 + 0.3); this.v(e, m, col, k0 + 0.3) } }
    }
  }
  geometry() { const g = new THREE.BufferGeometry(), a = (k, v, s) => g.setAttribute(k, new THREE.Float32BufferAttribute(v, s)); a('position', this.p, 3); a('normal', this.n, 3); a('color', this.c, 3); a('sway', this.w, 1); return g }
}

const pal = (a, b) => [C(a), C(b)]
// a leafy crown on limbs. clumps are spread through a flattened ball
function leafy(t, full, { bark, cols, high, crown: [cx, cy], n, size, trunk, leaf, droop = 0, open = 0.62, fork = 0.45 }) {
  if (full) { n = Math.round(n * 1.9); size *= 0.74 }
  const crown = { at: V(0, high, 0), size: V(cx, cy, cx) }, top = high - cy * fork, bend = V((t.r() - 0.5) * 0.5, 0, (t.r() - 0.5) * 0.5), neck = V(bend.x, top * 0.62, bend.z), O = []
  for (let i = 0; i < n; i++) { const a = i * 2.39996 + t.r() * 0.7, h = n < 3 ? 0 : 1 - (2 * (i + 0.5)) / n, w = Math.sqrt(1 - h * h); O.push([V(Math.cos(a) * w * cx * open, high + h * cy * open, Math.sin(a) * w * cx * open), size * mix(0.8, 1.15, t.r())]) }
  t.limb(V(0, -0.4, 0), neck, trunk, trunk * 0.72, bark, full ? 7 : 4)
  O.slice(0, full ? 9 : 2).forEach(([o]) => t.limb(neck, V(mix(neck.x, o.x, 0.85), o.y - size * 0.2, mix(neck.z, o.z, 0.85)), trunk * 0.5, trunk * 0.16, bark, full ? 5 : 3, 0.3))
  O.forEach(([o, r], i) => { const seed = i * 1.9 + t.r() * 9; t.clump(o, r * (full ? 0.93 : 1), 0.82, cols, crown, seed, full ? 1 : n > 3 ? 0 : 1, full ? 0.22 : 0); if (full) t.thatch(o, r, 0.82, cols, crown, Math.round((900 + 260 * size * size) / n * (1.2 + (cx > 4 ? 0.5 : 0))), leaf * 1.3, seed, droop); else t.spray(o, r, 0.82, cols, crown, Math.round(36 / n), leaf * 2, droop) })
}
function palmy(t, full, { bark, cols, high, lean = 0.5, thick = 0.17, fronds, len, wide = 0.2, skirt = 0 }) {
  const a = t.r() * 6.283, at = (k) => V(Math.cos(a) * lean * k * k, high * k, Math.sin(a) * lean * k * k), n = full ? 7 : 3, o = at(1)
  for (let i = 0; i < n; i++) { const flare = i ? 0 : thick * 0.5; t.limb(at(i / n).add(V(0, i ? 0 : -0.4, 0)), at((i + 1) / n), thick * (1 - 0.3 * (i / n)) + flare, thick * (1 - 0.3 * ((i + 1) / n)) * (full ? 1.1 : 1), i % 2 ? bark : '#' + C(bark).multiplyScalar(0.9).getHexString(), full ? 7 : 4) }
  if (full) t.limb(at(0.93), o.clone().add(V(0, 0.35, 0)), thick * 1.25, thick * 0.5, '#8f9a5a', 7)
  const F = full ? fronds : Math.ceil(fronds * 0.55); for (let i = 0; i < F; i++) { const up = 1 - i / F, b = i * 2.39996 + t.r() * 0.3; t.frond(o.clone().add(V(0, 0.2, 0)), b, len * mix(0.85, 1.08, t.r()), mix(0.02, 0.62, up), mix(0.75, 0.5, up), wide, cols, full ? 13 : 0, 3) }
  if (skirt) for (let i = 0; i < (full ? 9 : 4); i++) t.frond(o, i * 0.7, len * 0.6, -0.1, 1.1, wide, pal('#8d7a52', '#b39c6c'), full ? 7 : 0, 2)
}
// long thin leaves in a tuft
const tuft = (t, o, n, len, wide, cols, up = 0.5) => { for (let i = 0; i < n; i++) t.frond(o, i * 2.39996, len * mix(0.75, 1.05, t.r()), mix(0.1, up * 1.6, (i % 7) / 6), 0.45, wide, cols, 0, 2) }

const flat = (t, P, n, cols) => P.forEach((p, i) => t.v(p, n, cols[i], 0.12))
const KIND = {
  broad: { r: 3, f: (t, x) => leafy(t, x, { bark: '#7d6a56', cols: pal('#66834f', '#c0d394'), high: 5, crown: [3, 2.4], n: x ? 9 : 4, size: x ? 1.45 : 1.9, trunk: 0.24, leaf: 0.34 }) },
  plane: { r: 3.2, f: (t, x) => leafy(t, x, { bark: '#b0a48e', cols: pal('#6d8a4f', '#ccd99a'), high: 6.2, crown: [3.1, 3.2], n: x ? 10 : 4, size: x ? 1.5 : 2.1, trunk: 0.22, leaf: 0.4 }) },
  fig: { r: 4.4, f: (t, x) => leafy(t, x, { bark: '#8d8272', cols: pal('#4b6d49', '#a0bf7c'), high: 5, crown: [4.4, 2.5], n: x ? 12 : 5, size: x ? 1.7 : 2.3, trunk: 0.5, leaf: 0.36, open: 0.68 }) },
  gum: { r: 2.7, f: (t, x) => leafy(t, x, { bark: '#d9d0c1', cols: pal('#748d6c', '#c6d2b0'), high: 7.4, crown: [2.7, 2.9], n: x ? 9 : 4, size: x ? 1.05 : 1.6, trunk: 0.17, leaf: 0.36, droop: 0.65, open: 0.78, fork: 1.1 }) },
  paperbark: { r: 2.5, f: (t, x) => leafy(t, x, { bark: '#e3dccd', cols: pal('#63815c', '#b6c89c'), high: 7, crown: [2.5, 3.1], n: x ? 9 : 4, size: x ? 1.15 : 1.6, trunk: 0.26, leaf: 0.3, droop: 0.4, open: 0.72, fork: 1.2 }) },
  mesquite: { r: 2.6, f: (t, x) => { for (const s of x ? [-0.35, 0.3] : []) t.limb(V(0, -0.2, 0), V(s * 2.4, 2, s), 0.12, 0.07, '#5e4f41', 5); leafy(t, x, { bark: '#5e4f41', cols: pal('#6f7d4c', '#b4bb7f'), high: 2.7, crown: [2.6, 1.15], n: x ? 9 : 3, size: x ? 0.92 : 1.4, trunk: 0.15, leaf: 0.24, droop: 0.3, open: 0.8 }) } },
  shrub: { r: 1, f: (t, x) => { const c = { at: V(0, 0.55, 0), size: V(1, 0.8, 1) }, p = pal('#688650', '#bcd08a'); for (let i = 0; i < (x ? 4 : 1); i++) { const o = x ? V(Math.cos(i * 1.7) * 0.42, 0.5 + (i % 2) * 0.12, Math.sin(i * 1.7) * 0.42) : V(0, 0.45, 0), r = x ? 0.58 : 0.9; t.clump(o, r * (x ? 0.93 : 1), 0.9, p, c, i * 3, 1, x ? 0.22 : 0); if (x) t.thatch(o, r, 0.9, p, c, 95, 0.2, i * 3) } } },
  sage: { r: 0.8, f: (t, x) => { const c = { at: V(0, 0.35, 0), size: V(0.8, 0.5, 0.8) }, p = pal('#8b9068', '#c9c9a0'); t.clump(V(0, 0.3, 0), 0.62, 0.7, p, c, 2, x ? 1 : 0, x ? 0.2 : 0); if (x) t.thatch(V(0, 0.32, 0), 0.68, 0.75, p, c, 120, 0.17, 2); else t.spray(V(0, 0.32, 0), 0.68, 0.75, p, c, 8, 0.18) } },
  palm: { r: 2.5, f: (t, x) => palmy(t, x, { bark: '#a7957b', cols: pal('#55793a', '#abc46c'), high: 7, lean: 1.1, fronds: 17, len: 2.7 }) },
  coconut: { r: 2.9, f: (t, x) => palmy(t, x, { bark: '#a3937d', cols: pal('#5c8038', '#bccb66'), high: 8.2, lean: 2.1, thick: 0.16, fronds: 18, len: 3.1, wide: 0.17 }) },
  date: { r: 2.6, f: (t, x) => palmy(t, x, { bark: '#8b7355', cols: pal('#5d7750', '#a3b684'), high: 6.8, lean: 0.15, thick: 0.27, fronds: 30, len: 2.8, wide: 0.13, skirt: 1 }) },
  bangalow: { r: 2, f: (t, x) => { palmy(t, x, { bark: '#b7b09e', cols: pal('#4a7236', '#9dbd62'), high: 6, lean: 0.4, thick: 0.13, fronds: 11, len: 2.3, wide: 0.24 }) } },
  pandanus: { r: 1.8, f: (t, x) => { for (let i = 0; i < 4; i++) { const a = i * 1.6 + 0.3, h = 2 + (i % 3) * 0.6, o = V(Math.cos(a) * 0.85, h, Math.sin(a) * 0.85), m = V(Math.cos(a) * 0.2, h * 0.55, Math.sin(a) * 0.2); t.limb(V(0, -0.2, 0), m, 0.13, 0.1, '#8a7760', 6); t.limb(m, o, 0.1, 0.09, '#94826a', 6); tuft(t, o, x ? 22 : 9, 1.15, 0.06, pal('#58793f', '#a3b866'), 0.6) } } },
  dragon: { r: 1.7, f: (t, x) => { const trunk = V(0.06, 1.5, 0); t.limb(V(0, -0.2, 0), trunk, 0.19, 0.15, '#93836e', 8); for (let i = 0; i < 6; i++) { const a = i * 1.05, k = i % 2, m = V(Math.cos(a) * 0.55, 2.1 + k * 0.25, Math.sin(a) * 0.55), o = V(Math.cos(a) * (0.75 + k * 0.35), 2.75 + k * 0.5, Math.sin(a) * (0.75 + k * 0.35)); t.limb(trunk, m, 0.11, 0.085, '#93836e', 6); t.limb(m, o, 0.085, 0.07, '#9d8d77', 6); tuft(t, o, x ? 24 : 9, 0.72, 0.045, pal('#5c7a4a', '#a9bf7e'), 0.9) } } },
  bird: { r: 1, f: (t, x) => { const n = x ? 12 : 7; for (let i = 0; i < n; i++) { const a = i * 2.39996, h = 0.75 + (i / n) * 1.1, o = V(Math.cos(a) * 0.32, h, Math.sin(a) * 0.32); t.limb(V(0, 0, 0), o, 0.025, 0.018, '#7f9a55', 4, 0.2); t.frond(o, a, 0.72, 0.62, 0.5, 0.17, pal('#4d7a3c', '#97ba62'), 0, 4) } } },
  // leaves only, hanging in strings, for a tree whose limbs are drawn by hand (world/oldtree.js)
  weep: { r: 1, f: (t, x) => { const c = { at: V(0, 0.15, 0), size: V(1.05, 0.95, 1.05) }, p = pal('#667d48', '#c3cd85'); for (const [i, [a, b, d, r]] of (x ? [[0, 0, 0, 0.72], [0.42, -0.16, 0.24, 0.52], [-0.36, -0.12, -0.34, 0.52], [-0.1, 0.24, 0.3, 0.46]] : [[0, 0, 0, 0.95]]).entries()) if (x) t.thatch(V(a, b, d), r, 0.8, p, c, 120, 0.26, i * 3, 1); else t.spray(V(a, b, d), r, 0.8, p, c, 16, 0.5, 1) } },
  // a mat of ivy two metres square, flat against a wall and facing +z
  ivy: { r: 1, f: (t, x) => {
    const p = pal('#36542f', '#a3bf66'), col = C('#000'), dim = C('#000')
    for (let i = 0, N = x ? 760 : 130; i < N; i++) {
      const a = t.r() * 2 - 1, b = t.r() * 2 - 1, edge = Math.max(Math.abs(a), Math.abs(b)); if (edge > 0.82 + 0.18 * Math.sin(a * 9 + b * 7) * Math.cos(b * 11 - a * 5)) continue
      const z = 0.03 + 0.17 * t.r() * (0.6 + 0.4 * Math.sin(a * 4 + 1) * Math.cos(b * 5)), s = (x ? 0.115 : 0.26) * mix(0.7, 1.35, t.r()), o = V(a * 1.08, b * 1.08, z), tip = V((t.r() - 0.5) * 1.1, -1, 0.25 + 0.5 * t.r()).normalize(), out = V((t.r() - 0.5) * 0.9, 0.5, 1).normalize(), u = tip.clone().cross(out).normalize()
      col.copy(p[0]).lerp(p[1], Math.min(1, 0.1 + (z / 0.2) * 0.55 * (0.5 + t.r()))); dim.copy(col).multiplyScalar(0.72)
      const at = o.clone().addScaledVector(tip, -s * 0.4), l = o.clone().addScaledVector(u, -s * 0.52), g = o.clone().addScaledVector(u, s * 0.52), e = o.clone().addScaledVector(tip, s * 0.72)
      flat(t, [at, g, e, at, e, l], out, [dim, col, col, dim, col, col])
    }
  } },
// a low mound of philodendron: every leaf cut into fingers, held out over the ones below, the odd one turning
  philo: { r: 1, f: (t, x) => {
    const core = { at: V(0, 0.5, 0), size: V(1, 1, 1) }, green = pal('#2c4120', '#8c9c54'), old = pal('#5c4a26', '#b39a52'), dim = C('#000'), lit = C('#000'); t.clump(V(0, 0.36, 0), 0.6, 0.86, pal('#0e150b', '#1c2813'), core, 3, x ? 1 : 0)
    for (let i = 0, N = x ? 205 : 40; i < N; i++) {
      const h = 1 - (1.16 * (i + 0.5)) / N, a = i * 2.39996 + t.r() * 0.6, w = Math.sqrt(1 - Math.min(1, h * h)), R = mix(0.7, 1, t.r() ** 0.6), len = (x ? 0.5 : 0.8) * mix(0.78, 1.2, t.r()), wide = len * 0.56
      const out = V(Math.cos(a) * w, h * 0.75 + 0.12, Math.sin(a) * w).normalize(), d = V(Math.cos(a) * mix(0.5, 1, w), mix(0.35, -0.42, w), Math.sin(a) * mix(0.5, 1, w)).add(V(t.r() - 0.5, (t.r() - 0.5) * 0.8, t.r() - 0.5).multiplyScalar(0.95)).normalize(), n = out.clone().add(V((t.r() - 0.5) * 0.5, 0.55, (t.r() - 0.5) * 0.5)); n.addScaledVector(d, -n.dot(d)).normalize()
      const at = V(Math.cos(a) * w * R * 0.8, 0.16 + Math.max(-0.1, h) * 1.02 * R, Math.sin(a) * w * R * 0.8).addScaledVector(d, -len * 0.42), u = d.clone().cross(n), mid = (k) => at.clone().addScaledVector(d, len * k).add(V(0, -len * 0.3 * k * k, 0)), p = t.r() < (h < 0.3 ? 0.2 : 0.06) ? old : green
      lit.copy(p[0]).lerp(p[1], Math.min(1, Math.max(0, (R - 0.7) * 1.7 + h * 0.3 + (t.r() - 0.4) * 0.5))); dim.copy(lit).multiplyScalar(0.62)
      const m = x ? 5 : 3, half = 0.385 / m
      for (let j = 0; j < m; j++) for (const s of [-1, 1]) {
        const k = 0.1 + (0.8 * (j + 0.5)) / m, L = wide * (0.62 + 0.42 * Math.sin(k * 2.9)) * (1 - 0.38 * k), th = mix(0.05, 1, k), f = u.clone().multiplyScalar(s * Math.cos(th)).addScaledVector(d, Math.sin(th)).addScaledVector(n, -0.24).normalize(), A = mid(k - half), B = mid(k + half), M = mid(k).addScaledVector(f, L * 0.66), E = M.clone().addScaledVector(d, -half * len * 0.95), F = M.clone().addScaledVector(d, half * len * 0.95), T = mid(k).addScaledVector(f, L), q = n.clone().addScaledVector(u, s * 0.35).normalize()
        flat(t, [A, B, F, A, F, E, E, F, T], q, [dim, dim, lit, dim, lit, lit, lit, lit, lit])
      }
      const c = mid(0.86); flat(t, [c.clone().addScaledVector(u, -wide * 0.13), c.clone().addScaledVector(u, wide * 0.13), mid(1.14)], n, [lit, lit, lit])
    }
  } },
  // the giant bird of paradise, grown old: ringed trunks, each with its leaves in one flat fan, torn into strips by the wind, dead ones hanging below
  nicolai: { r: 1.8, f: (t, x) => {
    const green = pal('#35482f', '#93a56c'), dead = pal('#5d4b33', '#a08c66'), col = C('#000'), dim = C('#000')
    const leaf = (o, d, side, len, wide, droop, p, n) => {
      const mid = (k) => o.clone().addScaledVector(d, len * k).add(V(0, -droop * len * k * k, 0)), face = side.clone().cross(d).normalize(); if (face.y < 0) face.negate(); const W = (k) => wide * Math.sin(Math.min(1, 0.1 + k * 0.92) * 3.0) ** 0.7
      for (let j = 0; j < n; j++) for (const s of [-1, 1]) {
        const k = j / n, l = (j + (t.r() < 0.6 ? 0.96 : 0.7)) / n, sag = t.r() * 0.5, A = mid(k), B = mid(l), E = mid(Math.min(1.04, k + 0.1)).addScaledVector(side, s * W(k)).addScaledVector(face, W(k) * 0.35).add(V(0, -W(k) * sag, 0)), F = mid(Math.min(1.08, l + 0.1)).addScaledVector(side, s * W(l)).addScaledVector(face, W(l) * 0.35).add(V(0, -W(l) * sag, 0)), q = face.clone().addScaledVector(side, -s * 0.3).normalize()
        col.copy(p[0]).lerp(p[1], 0.25 + 0.6 * t.r()); dim.copy(col).multiplyScalar(0.72); for (const [v, c, w] of [[A, dim, k * 0.5], [B, dim, l * 0.5], [F, col, 0.3 + l * 0.6], [A, dim, k * 0.5], [F, col, 0.3 + l * 0.6], [E, col, 0.3 + k * 0.6]]) t.v(v, q, c, w)
      }
    }
    for (let i = 0; i < 4; i++) {
      const a = i * 2.39996 + t.r() * 0.6, H = [4.5, 3.1, 3.9, 2][i] * mix(0.92, 1.08, t.r()), lean = 0.3 + 0.45 * t.r(), top = V(Math.cos(a) * (0.25 + lean), H, Math.sin(a) * (0.25 + lean)), f = a + 0.9 + t.r() * 1.4, side = V(-Math.sin(f), 0, Math.cos(f)), n = x ? 9 : 6
      t.limb(V(Math.cos(a) * 0.22, -0.2, Math.sin(a) * 0.22), top, 0.115, 0.1, '#857a66', x ? 9 : 5, 0.06)
      if (x) for (let j = 1; j < H / 0.3; j++) { const p = V(Math.cos(a) * 0.22, -0.2, Math.sin(a) * 0.22).lerp(top, (j * 0.3) / H); t.limb(p, p.clone().add(V(0, 0.05, 0)), 0.126, 0.108, j % 2 ? '#6e6350' : '#968a74', 9, 0.06) }
      for (let j = 0; j < n; j++) {
        const g = mix(-1.35, 1.35, (j + 0.5) / n) + (t.r() - 0.5) * 0.22, d = V(Math.cos(f) * Math.sin(g), Math.cos(g), Math.sin(f) * Math.sin(g)).add(V((t.r() - 0.5) * 0.25, 0, (t.r() - 0.5) * 0.25)).normalize(), stem = mix(0.95, 0.6, Math.abs(g) / 1.4), o = top.clone().addScaledVector(d, stem)
        t.limb(top, o, 0.045, 0.024, '#6f8a4c', x ? 5 : 3, 0.25); leaf(o, d, side, mix(1.05, 1.45, t.r()), 0.33, mix(0.12, 0.42, Math.abs(g) / 1.4), green, x ? 11 : 4)
      }
      for (let j = 0; j < (x ? 5 : 2); j++) { const b = f + (j % 2 ? 0 : Math.PI) + (t.r() - 0.5) * 1.2; leaf(top.clone().add(V(Math.cos(b) * 0.13, -0.05 - 0.1 * j, Math.sin(b) * 0.13)), V(Math.cos(b) * 0.32, -1, Math.sin(b) * 0.32).normalize(), V(-Math.sin(b), 0, Math.cos(b)), 0.9 + 0.5 * t.r(), 0.15, 0.1, dead, x ? 6 : 3) }
    }
  } },
  fern: { r: 0.8, f: (t) => tuft(t, V(0, 0.05, 0), 16, 0.85, 0.13, pal('#4f7a3a', '#a2c268'), 0.7) },
  agave: { r: 0.7, f: (t) => tuft(t, V(0, 0.05, 0), 18, 0.75, 0.09, pal('#7c9384', '#c1cfb4'), 1.2) },
  saguaro: { r: 0.9, f: (t, x) => { const g = '#7d9466', arm = (o, h, r) => { const m = o.clone().add(V(0, h, 0)); t.limb(o, m, r, r * 0.95, g, x ? 10 : 6); t.limb(m, m.clone().add(V(0, r * 0.9, 0)), r * 0.95, r * 0.35, '#a4b488', x ? 10 : 6) }; arm(V(0, -0.3, 0), 5.2, 0.3); const n = 1 + Math.floor(t.r() * 3); for (let i = 0; i < n; i++) { const a = i * 2.4 + t.r(), y = 1.9 + i * 0.5, e = V(Math.cos(a) * 0.85, y + 0.25, Math.sin(a) * 0.85); t.limb(V(0, y, 0), e, 0.19, 0.19, g, x ? 8 : 5); arm(e, 1.2 + t.r(), 0.2) } } },
  prickly: { r: 0.8, f: (t) => { for (let i = 0; i < 9; i++) { const a = i * 2.4, r = 0.12 + (i % 3) * 0.22, c = { at: V(0, 0.4, 0), size: V(0.7, 0.7, 0.7) }; t.clump(V(Math.cos(a) * r, 0.25 + (i % 4) * 0.24, Math.sin(a) * r), 0.24, 1.15, pal('#6f8a5c', '#a9bd86'), c, i, 0) } } },
  norfolk: { r: 2.4, f: (t, x) => { t.limb(V(0, -0.3, 0), V(0, 13, 0), 0.26, 0.05, '#76654f', x ? 7 : 4); const L = x ? 12 : 6; for (let j = 0; j < L; j++) { const k = j / L, y = 2 + k * 10.6, n = x ? 7 : 5; for (let i = 0; i < n; i++) t.frond(V(0, y, 0), (i / n) * 6.283 + j * 0.5, mix(2.5, 0.45, k), 0.12, 0.05, 0.2, pal('#3f5c3c', '#87a06c'), x ? 6 : 0, 2) } } },
}
KIND.pot = { r: 1, f: KIND.bird.f }

const cache = new Map()  // shapes are the same for every venue, so they're kept between models
function shape(kind, i, full, foliage, distant = false) {
  const key = `${kind}|${i}|${full}|${!!(full && foliage)}|${distant}`
  if (!cache.has(key)) {
    const t = new Plant(dice(101 + i * 977 + kind.length * 31))
    t.distant = distant
    const leafy = distant && /^(fig|broad|gum|plane|paperbark|shrub|sage)$/.test(kind)
    if (full || leafy) t.foliage = foliage
    if (!(distant ? foliage.distant(t,kind) : t.foliage?.grow(t,kind))) KIND[kind].f(t, full || leafy)
    const g = t.geometry()
    t.foliage?.mapSprays(t, g)
    cache.set(key, g)
  }
  return cache.get(key)
}

export const breeze = () => ({
  roomBounds: { value: new THREE.Vector4() }, roomPose: { value: new THREE.Vector4(1, 0, 0, 0) },
  time: { value: 0 }, wind: { value: 0.06 }, dir: { value: new THREE.Vector2(1, 0) }, pit: { value: new THREE.Vector4() }, pitT: { value: 0 }, pitY: { value: 1e6 }, lipA: { value: new THREE.Vector4(0, 0, 1, 0) }, lipB: { value: new THREE.Vector4() }, lipS: { value: new THREE.Vector4() }, lipN: { value: 0 }, lipE: { value: Array.from({ length: LIPS }, () => new THREE.Vector4()) }, lipK: { value: Array.from({ length: LIPS }, () => new THREE.Vector3()) }, sky: { value: new THREE.Color('#dfe8e8') } })
// plants: [{ k: kind, x, y, z, r: crown radius, h: extra height, rot, near }], in scene directions
// where each crown is, so the camera can keep out of them and look past them: [x, z, radius, bottom, top]
const TALL = new Map(); export function crowns(plants) { return plants.map((p) => { if (!TALL.has(p.k)) { const g = shape(p.k, 0, false); g.computeBoundingBox(); TALL.set(p.k, g.boundingBox.max.y) } const s = p.r / KIND[p.k].r, h = TALL.get(p.k) * s * (p.h || 1) * 1.05; return [p.x, p.z, p.r, h < 2.5 ? p.y : p.y + h * 0.28, p.y + h] }) }

// clip: a plane the plants are cut off at
export function grove(plants, keep, air, outdoor, exterior = !!outdoor, clip = null) {
  const g = new THREE.Group(), sets = new Map(), o = new THREE.Object3D(), tint = C('#fff')
  plants.forEach((p, i) => { const key = `${p.k}|${(i * 7 + 3) % SHAPES}|${p.near !== false}`; if (!sets.has(key)) sets.set(key, []); sets.get(key).push([p, i]) })
  if (!plants.length) return g
  const mt = keep(new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.95, side: THREE.DoubleSide, ...(clip ? { clippingPlanes: [clip], clipShadows: true } : {}) })); mt.defines.MOVING = ''
  if (exterior && air.roomBounds) mt.defines.STREET_TREE = 1
  mt.onBeforeCompile = (sh) => {
    Object.assign(sh.uniforms, { gustT: air.time, gustA: air.wind, gustD: air.dir, pit: air.pit, pitT: air.pitT, pitY: air.pitY })
    sh.vertexShader = PIT + 'attribute float sway; uniform float gustT; uniform float gustA; uniform vec2 gustD;\n' + sh.vertexShader.replace('#include <project_vertex>', `
      vec4 at = instanceMatrix * vec4(transformed, 1.); float ph = dot(instanceMatrix[3].xyz, vec3(.13, .3, .17)), k = gustA * sway * (.35 + position.y * .07);
      at.xz += gustD * k * (.7 + sin(gustT * 1.4 + ph)) + vec2(sin(gustT * 2.7 + ph + position.y * 1.9 + position.x * 2.), cos(gustT * 2.3 + ph + position.x * 2.2)) * k * .45;
      vec4 mvPosition = modelViewMatrix * at; gl_Position = opened((modelMatrix * vec4(instanceMatrix[3].xyz, 1.)).xyz) ? vec4(2., 2., 2., 1.) : projectionMatrix * mvPosition;`)
    // Keep exterior fronds on the far side of windows even when a gust
    // bends them into the selected room. Preserve indoor pot plants.
    if (sh.defines.STREET_TREE) {
      Object.assign(sh.uniforms,{roomBounds:air.roomBounds,roomPose:air.roomPose})
      sh.vertexShader = 'varying vec3 frond;\n'+sh.vertexShader.replace('vec4 mvPosition = modelViewMatrix * at;',
        'frond=(modelMatrix*at).xyz; vec4 mvPosition=modelViewMatrix*at;')
      sh.fragmentShader = 'varying vec3 frond; uniform vec4 roomBounds,roomPose;\n'+sh.fragmentShader.replace('#include <clipping_planes_fragment>', `
        #include <clipping_planes_fragment>
        if (frond.y>roomPose.z && frond.y<roomPose.w) {
          vec2 d=frond.xz-roomBounds.xy;
          vec2 p=vec2(d.x*roomPose.x-d.y*roomPose.y,d.x*roomPose.y+d.y*roomPose.x);
          if (all(lessThan(abs(p),roomBounds.zw))) discard;
        }`)
    }
    air.film?.foliage?.surface(sh)
    // leaves are lit as part of the whole crown, whichever way each one faces
    sh.fragmentShader = sh.fragmentShader.replace('#include <normal_fragment_begin>', 'float faceDirection = 1.; vec3 normal = normalize(vNormal); vec3 nonPerturbedNormal = normal;')
  }
  let leaf
  for (const [key, L] of sets) {
    const [kind, i, full] = key.split('|'), R = KIND[kind].r
    const geometry = shape(kind, +i, full === 'true', air.film?.foliage, !!outdoor && full !== 'true')
    if (geometry.attributes.uv && !leaf) {
      leaf = keep(mt.clone())
      leaf.defines = { ...mt.defines }
      leaf.clippingPlanes = mt.clippingPlanes  // the plane itself, which moves: a copy would stay put
      leaf.onBeforeCompile = mt.onBeforeCompile
      leaf.map = air.film.foliage.branches()
      leaf.alphaTest = .32
      leaf.alphaToCoverage = air.film.msaa > 1
    }
    const m = new THREE.InstancedMesh(geometry, geometry.attributes.uv ? leaf : mt, L.length)
    L.forEach(([p, j], q) => { const s = p.r / R, w = ((j * 37) % 11) / 11; o.position.set(p.x, p.y, p.z); o.rotation.set(0, p.rot ?? j * 2.4, 0); o.scale.set(s, s * (p.h || 1) * (0.9 + w * 0.22), s); o.updateMatrix(); m.setMatrixAt(q, o.matrix); m.setColorAt(q, tint.setRGB(0.94 + w * 0.12, 0.95 + ((j * 13) % 7) * 0.013, 0.9 + ((j * 5) % 9) * 0.012)) })
    m.castShadow = m.receiveShadow = true; m.frustumCulled = false; g.add(keep(m))
    if (outdoor) {
      let secondary
      const close = full === 'true'
      if (geometry.attributes.position.count > (close ? 1800 : 1200)) {
        const low = shape(kind, +i, false, air.film.foliage, close)
        secondary = new THREE.InstancedMesh(low, low.attributes.uv ? leaf : mt, L.length)
        secondary.frustumCulled = false
        secondary.receiveShadow = true
        secondary.setColorAt(0, tint)
        g.add(keep(secondary))
      }
      outdoor.batch(m, secondary, L.map(([p]) => p.r), close ? (geometry.attributes.uv ? 29 : 46) : 11)
    }
  }
  return g
}
