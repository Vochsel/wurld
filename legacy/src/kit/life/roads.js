// The street map as a network: where roads meet, which lane to be in, and lines to drive or walk along. Metres east and north.
import { pairs } from '../geo.js'

export const measure = (pts) => { const cum = [0]; for (let i = 1; i < pts.length; i++) cum.push(cum[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1])); return { pts, cum, len: cum.at(-1) } }
// the point s metres along, and the way it's heading
export function along(l, s) { let i = 1; while (i < l.cum.length - 1 && l.cum[i] < s) i++; const a = l.pts[i - 1], b = l.pts[i], d = l.cum[i] - l.cum[i - 1] || 1, k = Math.min(1, Math.max(0, (s - l.cum[i - 1]) / d)); return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, (b[0] - a[0]) / d, (b[1] - a[1]) / d] }
// a line `off` metres to the left of another, with a bit taken off each end
export function beside(l, off, c0 = 0, c1 = 0) {
  const p = [along(l, c0), ...l.pts.slice(1, -1).map((q, i) => [...q, l.cum[i + 1]]).filter((q) => q[2] > c0 + 0.5 && q[2] < l.len - c1 - 0.5), along(l, l.len - c1)].map((q) => [q[0], q[1]])
  return measure(p.map(([x, y], i) => { const a = p[Math.max(0, i - 1)], b = p[Math.min(p.length - 1, i + 1)], d = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1; return [x - ((b[1] - a[1]) / d) * off, y + ((b[0] - a[0]) / d) * off] }))
}
// the same line with its corners rounded off, up to r metres either side of each
export function rounded(l, r = 6) {
  const p = l.pts, o = [p[0]]; for (let i = 1; i < p.length - 1; i++) { const [x, y] = p[i], a = p[i - 1], b = p[i + 1], A = Math.hypot(a[0] - x, a[1] - y), B = Math.hypot(b[0] - x, b[1] - y), q = Math.min(r, A * 0.48, B * 0.48); if (q < 0.4) { o.push(p[i]); continue } const u = [x + ((a[0] - x) / A) * q, y + ((a[1] - y) / A) * q], v = [x + ((b[0] - x) / B) * q, y + ((b[1] - y) / B) * q]; for (let t = 0; t <= 1; t += 0.2) o.push([0, 1].map((j) => (1 - t) ** 2 * u[j] + 2 * t * (1 - t) * p[i][j] + t * t * v[j])) }
  o.push(p.at(-1)); return measure(o)
}
export function curve(a, ha, b, hb, k = 0.38, n = 14) { const d = Math.hypot(b[0] - a[0], b[1] - a[1]) * k, p = [a[0] + ha[0] * d, a[1] + ha[1] * d], q = [b[0] - hb[0] * d, b[1] - hb[1] * d], o = []; for (let i = 0; i <= n; i++) { const t = i / n, u = 1 - t; o.push([0, 1].map((j) => u * u * u * a[j] + 3 * u * u * t * p[j] + 3 * u * t * t * q[j] + t * t * t * b[j])) } return measure(o) }

// oneway: for each road, 1 if it only runs the way it's drawn, -1 if only the other way.
// Roads split wherever they meet. ends: node -> the edges leaving it, each with the direction it's taken in (1 or -1)
export function network(roads, near, prune, oneway = []) {
  const lines = roads.map((r, i) => ({ w: r[0], one: oneway[i] || 0, pts: pairs(r.slice(1)) })), used = new Map(), id = (p) => `${p[0]},${p[1]}`; for (const l of lines) l.pts.forEach((p, i) => used.set(id(p), (used.get(id(p)) || 0) + (i && i < l.pts.length - 1 ? 1 : 2)))
  let edges = []; for (const l of lines) { let from = 0; for (let i = 1; i < l.pts.length; i++) if (used.get(id(l.pts[i])) > 1) { const pts = l.pts.slice(from, i + 1); from = i; if (!pts.some(near)) continue; const e = { w: l.w, one: l.one, ...measure(pts), a: id(pts[0]), b: id(pts.at(-1)) }; if (e.len > 0.5) edges.push(e) } }
  const join = () => { const m = new Map(); for (const e of edges) for (const [k, d, p] of [[e.a, 1, e.pts[0]], [e.b, -1, e.pts.at(-1)]]) { if (!m.has(k)) m.set(k, { p, out: [] }); m.get(k).out.push([e, d]) } return m }
  let nodes = join(); if (prune) for (let i = 0; i < 12; i++) { const keep = edges.filter((e) => ![e.a, e.b].some((k) => { const n = nodes.get(k); return n.out.length === 1 && !prune(n.p) })); if (keep.length === edges.length || !keep.length) break; edges = keep; nodes = join() }
  const back = (e) => (e.rev ||= measure([...e.pts].reverse())), cut = (n, e, more = 2.5) => Math.min(e.len * 0.4, n.out.length > 2 ? Math.max(...n.out.map(([q]) => q.w)) / 2 + more : n.out.length > 1 ? 4 : 0)
  return { edges, nodes, line: (e, d) => (d > 0 ? e : back(e)), tail: (e, d) => nodes.get(d > 0 ? e.b : e.a), head: (e, d) => nodes.get(d > 0 ? e.a : e.b), cut }
}

// The map splits a street into pieces and often gives neighbours slightly different widths. Pieces that run straight on from each other are evened out, so kerbs don't step in and out.
export function even(roads) {
  const ends = new Map(), up = roads.map((_, i) => i), root = (i) => { while (up[i] !== i) i = up[i] = up[up[i]]; return i }
  roads.forEach((r, i) => { const n = r.length; if (n < 5) return; for (const [x, y, a, b] of [[r[1], r[2], r[3], r[4]], [r[n - 2], r[n - 1], r[n - 4], r[n - 3]]]) { const L = Math.hypot(a - x, b - y) || 1, k = `${x},${y}`; (ends.get(k) || ends.set(k, []).get(k)).push([i, (a - x) / L, (b - y) / L]) } })
  for (const E of ends.values()) for (let p = 0; p < E.length; p++) for (let q = p + 1; q < E.length; q++) { const [i, a, b] = E[p], [j, c, d] = E[q]; if (i !== j && roads[i][0] >= 5 && roads[j][0] >= 5 && Math.abs(roads[i][0] - roads[j][0]) <= 4.5 && a * c + b * d < -0.8) up[root(i)] = root(j) }
  const sum = new Map(); roads.forEach((r, i) => { const s = sum.get(root(i)) || [0, 0], l = measure(pairs(r.slice(1))).len; s[0] += r[0] * l; s[1] += l; sum.set(root(i), s) })
  return roads.map((r, i) => { const [a, l] = sum.get(root(i)); return l ? [Math.round((a / l) * 10) / 10, ...r.slice(1)] : r })
}
