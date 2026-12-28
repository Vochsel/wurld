// Where people can walk in a furnished place, worked out from the furniture itself, so no room needs a path drawn by hand.
// Every 15 cm square knows how far it is from the nearest thing. Routes keep to the open middle of an aisle, squeeze between chairs only when there's no other way, and round their corners.
import { inside } from '../geo.js'

const TIGHT = 0.13, ROOMY = 0.3, FAR = 0.6, edge = (u, v, ring) => { let d = 1e9; for (let i = 0; i < ring.length; i++) { const a = ring[i], b = ring[(i + 1) % ring.length], x = b[0] - a[0], y = b[1] - a[1], t = Math.max(0, Math.min(1, ((u - a[0]) * x + (v - a[1]) * y) / (x * x + y * y || 1))); d = Math.min(d, Math.hypot(u - a[0] - x * t, v - a[1] - y * t)) } return d }
export class Nav {
  // solids: [u, v, r, w, d, y0, y1]. Something low and broad is a step up, like a stage; anything else is walked round. floors: [outline, height]; box: [u0, v0, u1, v1]; wet: outlines of pools
  constructor(solids, floors, [u0, v0, u1, v1], door, { step = 0.15, y = 0.03, wet = [] } = {}) {
    Object.assign(this, { u0, v0, step }); const W = (this.W = Math.ceil((u1 - u0) / step)), H = (this.H = Math.ceil((v1 - v0) / step)), n = W * H, gap = (this.gap = new Float32Array(n).fill(FAR)), lift = (this.lift = new Float32Array(n).fill(y))
    for (const [ring, h] of floors) { const x = ring.map((p) => p[0]), z = ring.map((p) => p[1]); this.each(Math.min(...x), Math.min(...z), Math.max(...x), Math.max(...z), (u, v, i) => { if (h > lift[i] && inside(u, v, ring)) lift[i] = h }) }
    const low = ([, , , w, d, , b]) => b < (Math.min(w, d) > 1.5 ? 0.55 : 0.28) && w * d > 1.2, L = solids.filter((q) => q[5] <= 1.5 && q[6] >= 0.12); for (const q of [...L.filter(low), ...L.filter((x) => !low(x))]) {
      const [u, v, r, w, d, , b] = q, flat = low(q), m = flat ? 0 : FAR, c = Math.cos(r), s = Math.sin(r), X = Math.abs(c) * w / 2 + Math.abs(s) * d / 2 + m, Y = Math.abs(s) * w / 2 + Math.abs(c) * d / 2 + m
      this.each(u - X, v - Y, u + X, v + Y, (x, z, i) => { const p = Math.abs((x - u) * c + (z - v) * s) - w / 2, q = Math.abs(-(x - u) * s + (z - v) * c) - d / 2; if (flat) { if (p < 0 && q < 0) lift[i] = Math.max(lift[i], b); return } if (b < lift[i] + 0.1) return; const e = p > 0 && q > 0 ? Math.hypot(p, q) : Math.max(p, q); if (e < gap[i]) gap[i] = e })
    }
    for (const ring of wet) { const x = ring.map((p) => p[0]), z = ring.map((p) => p[1]); this.each(Math.min(...x) - FAR, Math.min(...z) - FAR, Math.max(...x) + FAR, Math.max(...z) + FAR, (u, v, i) => { const e = inside(u, v, ring) ? -1 : edge(u, v, ring); if (e < gap[i]) gap[i] = e }) }
    this.cost = Float32Array.from(gap, (g) => (g < 0.2 ? 7 : g < ROOMY ? 2.6 : g < 0.45 ? 1.35 : 1)); this.g = new Float32Array(n); this.from = new Int32Array(n); this.seen = new Uint32Array(n); this.run = 0
    // only what can be reached from the door counts
    this.ok = new Uint8Array(n); this.spots = []; const start = (this.door = this.near(...door, true)); if (start < 0) return
    const q = [start]; this.ok[start] = 1; for (let k = 0; k < q.length; k++) for (const j of this.around(q[k])) if (!this.ok[j]) { this.ok[j] = 1; q.push(j) }
    this.spots = q.filter((k) => gap[k] > ROOMY)
  }
  each(a, b, c, d, f) { const { W, H, u0, v0, step } = this, I1 = Math.min(W, Math.ceil((c - u0) / step)), J1 = Math.min(H, Math.ceil((d - v0) / step)), I0 = Math.max(0, Math.floor((a - u0) / step)); for (let j = Math.max(0, Math.floor((b - v0) / step)); j < J1; j++) for (let i = I0; i < I1; i++) f(u0 + (i + 0.5) * step, v0 + (j + 0.5) * step, j * W + i) }
  open(i, j, k) { if (i < 0 || j < 0 || i >= this.W || j >= this.H) return false; const q = j * this.W + i; return this.gap[q] >= TIGHT && Math.abs(this.lift[q] - this.lift[k]) < 0.5 }
  // the squares next to one, diagonals too as long as they don't clip a corner
  around(k) { const { W } = this, i = k % W, j = (k - i) / W, o = [], l = this.open(i - 1, j, k), r = this.open(i + 1, j, k), u = this.open(i, j - 1, k), d = this.open(i, j + 1, k); if (l) o.push(k - 1); if (r) o.push(k + 1); if (u) o.push(k - W); if (d) o.push(k + W); if (l && u && this.open(i - 1, j - 1, k)) o.push(k - W - 1); if (r && u && this.open(i + 1, j - 1, k)) o.push(k - W + 1); if (l && d && this.open(i - 1, j + 1, k)) o.push(k + W - 1); if (r && d && this.open(i + 1, j + 1, k)) o.push(k + W + 1); return o }
  at(k) { const i = k % this.W; return [this.u0 + (i + 0.5) * this.step, this.v0 + ((k - i) / this.W + 0.5) * this.step] }
  cell(u, v) { const i = Math.floor((u - this.u0) / this.step), j = Math.floor((v - this.v0) / this.step); return i < 0 || j < 0 || i >= this.W || j >= this.H ? -1 : j * this.W + i }
  height(u, v) { const k = this.cell(u, v); return k < 0 ? this.lift[0] : this.lift[k] }
  // The pelvis moves over a step across part of a stride. Keep height()
  // piecewise flat so the soles can still find each individual tread.
  support(u, v) {
    const here = this.height(u,v)
    const x = (u-this.u0)/this.step - .5, y = (v-this.v0)/this.step - .5
    const radius = .35/this.step
    let sum = 0, mass = 0
    for (let j=Math.max(0,Math.ceil(y-radius));j<=Math.min(this.H-1,y+radius);j++)
      for (let i=Math.max(0,Math.ceil(x-radius));i<=Math.min(this.W-1,x+radius);i++) {
        const d = ((i-x)**2 + (j-y)**2)/(radius*radius)
        if (d >= 1) continue
        const h = this.lift[j*this.W+i]
        if (Math.abs(h-here) > .45) continue
        const w = (1-d)**2
        sum += w*h
        mass += w
      }
    return mass ? sum/mass : here
  }
  // A raised cell casts a small clearance envelope onto the approach
  // and departure. Bilinear interpolation keeps ankles moving continuously
  // where the exact floor itself has a vertical face.
  stepClearance(u, v) {
    const col = (u-this.u0)/this.step, row = (v-this.v0)/this.step
    const i = Math.floor(col), j = Math.floor(row)
    if (i<0 || j<0 || i>=this.W || j>=this.H) return this.lift[0]
    if (!this.edgeLift) {
      const stride = this.W + 1, patch = this.edgeLift = new Float32Array(stride*(this.H+1))
      for (let z=0;z<=this.H;z++) for (let x=0;x<=this.W;x++) {
        let high = -Infinity
        for (let dy=-1;dy<1;dy++) for (let dx=-1;dx<1;dx++) {
          if (x+dx>=0 && x+dx<this.W && z+dy>=0 && z+dy<this.H)
            high = Math.max(high,this.lift[(z+dy)*this.W+x+dx])
        }
        patch[z*stride+x]=high
      }
    }
    const w = this.W+1, a = j*w+i, p = this.edgeLift, x = col-i, z = row-j
    return (p[a]*(1-x)+p[a+1]*x)*(1-z) + (p[a+w]*(1-x)+p[a+w+1]*x)*z
  }
  room(u, v) { const k = this.cell(u, v); return k < 0 ? 0 : this.gap[k] }
  // the closest free square to a point
  near(u, v, any) { let best = -1, far = 1e9; for (const r of [0.3, 0.6, 1.2, 2.4, 4.8, 9]) { this.each(u - r, v - r, u + r, v + r, (x, z, i) => { if (any ? this.gap[i] < ROOMY : !this.ok[i]) return; const d = (x - u) ** 2 + (z - v) ** 2; if (d < far) { far = d; best = i } }); if (best >= 0) return best } return best }
  // the free square with the clearest step across to a point hemmed in by furniture
  beside(u, v) { const c = this.cell(u, v); if (c >= 0 && this.ok[c]) return c; let best = -1, least = 1e9; this.each(u - 1.1, v - 1.1, u + 1.1, v + 1.1, (x, z, i) => { if (!this.ok[i]) return; const d = Math.hypot(x - u, z - v); if (d > 1.1 || d >= least) return; let hit = 0; for (let t = 0.06; t < d; t += 0.06) if (this.room(u + ((x - u) * t) / d, v + ((z - v) * t) / d) < 0.02) hit += 0.06; if (d + hit * 4 < least) { least = d + hit * 4; best = i } }); return best >= 0 ? best : this.near(u, v) }
  // a straight walk that never comes closer to anything than `least`
  clear(a, b, least = 0.2) { const L = Math.hypot(b[0] - a[0], b[1] - a[1]), n = Math.ceil(L / (this.step * 0.5)); let h = this.height(...a); for (let i = 1; i <= n; i++) { const k = this.cell(a[0] + ((b[0] - a[0]) * i) / n, a[1] + ((b[1] - a[1]) * i) / n); if (k < 0 || this.gap[k] < least || Math.abs(this.lift[k] - h) > 0.5) return false; h = this.lift[k] } return true }
  // the easiest way from one square to another (A*), then pulled straight and rounded
  path(a, b) {
    if (a < 0 || b < 0 || !this.ok[a] || !this.ok[b]) return null; if (a === b) return [this.at(a)]
    const { W, g, from, seen, cost, step } = this, run = (this.run += 2), done = run + 1, bi = b % W, bj = (b - bi) / W, heap = [], F = [], left = (k) => { const i = Math.abs((k % W) - bi), j = Math.abs(Math.floor(k / W) - bj); return Math.max(i, j) + 0.4142 * Math.min(i, j) }
    const push = (k, f) => { let i = heap.length; heap.push(k); F.push(f); while (i) { const p = (i - 1) >> 1; if (F[p] <= f) break; heap[i] = heap[p]; F[i] = F[p]; i = p } heap[i] = k; F[i] = f }
    const pop = () => { const k = heap[0], e = heap.pop(), f = F.pop(), n = heap.length; if (n) { let i = 0; for (;;) { let c = 2 * i + 1; if (c >= n) break; if (c + 1 < n && F[c + 1] < F[c]) c++; if (F[c] >= f) break; heap[i] = heap[c]; F[i] = F[c]; i = c } heap[i] = e; F[i] = f } return k }
    seen[a] = run; g[a] = 0; from[a] = a; push(a, left(a)); let found = false
    while (heap.length) { const k = pop(); if (seen[k] === done) continue; seen[k] = done; if (k === b) { found = true; break } for (const j of this.around(k)) { if (seen[j] === done) continue; const w = g[k] + (Math.abs(j - k) === 1 || Math.abs(j - k) === W ? 1 : 1.4142) * cost[j] + Math.abs(this.lift[j] - this.lift[k]) * 12; if (seen[j] === run && g[j] <= w) continue; seen[j] = run; g[j] = w; from[j] = k; push(j, w + left(j)) } }
    if (!found) return null; const p = [b]; while (p.at(-1) !== a) p.push(from[p.at(-1)]); p.reverse()
    const P = p.map((k) => this.at(k)), out = [P[0]]; let i = 0
    while (i < p.length - 1) { let j = i + 1, least = this.gap[p[i + 1]]; for (let q = i + 2, low = Math.min(this.gap[p[i]], least); q < p.length && q < i + 90; q++) { low = Math.min(low, this.gap[p[q]]); if ((q - i) % 3 && q < p.length - 1) continue; if (this.clear(P[i], P[q], Math.min(ROOMY, low))) j = q; else if (q - j > 24) break } out.push(P[j]); i = j }
    return this.round(out)
  }
  // corners cut to a curve wherever there's room for one
  round(L) {
    const o = [L[0]]; for (let i = 1; i < L.length - 1; i++) { const a = L[i - 1], b = L[i], c = L[i + 1], p = Math.hypot(a[0] - b[0], a[1] - b[1]), q = Math.hypot(c[0] - b[0], c[1] - b[1]); let r = Math.min(0.7, p * 0.45, q * 0.45), set = null; for (; r > 0.1; r *= 0.6) { const A = [b[0] + ((a[0] - b[0]) * r) / p, b[1] + ((a[1] - b[1]) * r) / p], B = [b[0] + ((c[0] - b[0]) * r) / q, b[1] + ((c[1] - b[1]) * r) / q], C = [0.25, 0.5, 0.75].map((t) => [0, 1].map((e) => A[e] * (1 - t) ** 2 + 2 * b[e] * t * (1 - t) + B[e] * t * t)); if (this.clear(A, B, Math.min(0.24, this.room(...b)))) { set = [A, ...C, B]; break } } o.push(...(set || [b])) }
    if (L.length > 1) o.push(L.at(-1)); return o
  }
}
