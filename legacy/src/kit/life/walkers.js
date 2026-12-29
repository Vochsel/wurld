// People out on the footpaths around a venue, some of them in twos, some heading in through its door or coming out.
import { along, beside, network } from './roads.js'
import { ACT, outfit, stepBy, strideAt } from './people.js'

const off = (a, b) => Math.atan2(Math.sin(b - a), Math.cos(b - a))
// dodge: [x, y, r] for each post, pole and planted bed on the footpaths. People step aside for it and back again.
export function walkers({ roads, rnd, clear, doors, ground, dodge = [], reach = 190 }) {
  const cells = new Map(), cell = (x, y) => `${Math.floor(x / 6)},${Math.floor(y / 6)}`; for (const q of dodge) for (const i of [-6, 0, 6]) for (const j of [-6, 0, 6]) { const k = cell(q[0] + i, q[1] + j); if (!cells.has(k)) cells.set(k, []); cells.get(k).push(q) }
  const aside = (x, y, hx, hy) => { for (const [a, b, r] of cells.get(cell(x, y)) || []) { const u = x - a, v = y - b, t = Math.abs(u * hx + v * hy) / (r + 1), w = v * hx - u * hy; if (t >= 1) continue; const room = (r + 0.28) * Math.cos((t * Math.PI) / 2) ** 2; if (Math.abs(w) < room) { const by = (w < 0 ? -room : room) - w; x -= hy * by; y += hx * by } } return [x, y] }
  const free = (a, b) => { const n = Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / 0.8); for (let i = 2; i <= n; i++) if (!clear(a[0] + ((b[0] - a[0]) * i) / n, a[1] + ((b[1] - a[1]) * i) / n, 0.3)) return false; return true }
  const net = network(roads.filter((r) => r[0] < 16), ([x, y]) => Math.hypot(x, y) < reach), open = (l) => { let bad = 0, n = 0; for (let s = 1; s < l.len; s += 3) { const p = along(l, s); n++; if (!clear(p[0], p[1], 0.3)) bad++ } return bad <= n * 0.12 }
  const path = (e, d, side) => { const k = `${d}${side}`; if (e[k] === undefined) { const o = e.w < 3 ? side * 0.45 : side * (e.w / 2 + 2.5), l = beside(net.line(e, d), o, Math.min(e.len * 0.3, net.cut(net.head(e, d), e)), Math.min(e.len * 0.3, net.cut(net.tail(e, d), e))); e[k] = open(l) ? Object.assign(l, { e, d, side }) : null } return e[k] }
  const all = net.edges.flatMap((e) => [1, -1].flatMap((d) => [1, -1].map((s) => path(e, d, s)))).filter(Boolean), miles = all.reduce((a, l) => a + l.len, 0) / 2, cap = Math.min(110, Math.round(miles / 24)); let on = [], want = 0, t0 = null
  const make = () => ({ look: outfit(rnd), pace: 0.95 + rnd() * 0.5, v: 0, step: rnd() * 6, k: 0, phone: rnd() < 0.14, mate: rnd() < 0.26 ? { look: outfit(rnd), lag: rnd() * 0.6 } : null }), go = (p, l, s) => { p.l = l; p.s = s; p.to = null }, amid = (p) => { go(p, ...any()); const q = along(p.l, p.s); p.x = q[0]; p.y = q[1]; p.a = p.h = Math.atan2(q[2], -q[3]); p.v = p.pace }  // already walking when first seen
  const closest = (x, y, far) => { let b = null; for (const l of all) for (let s = 0; s <= l.len; s += 2) { const p = along(l, s), d = Math.hypot(p[0] - x, p[1] - y); if (d < far && free([x, y], p)) { far = d; b = { l, s, p } } } return b }
  const gates = doors.map(([x, y]) => ({ x, y, by: closest(x, y, 45) })).filter((g) => g.by)
  const any = () => { let q = rnd() * miles * 2; for (const l of all) if ((q -= l.len) < 0) return [l, rnd() * l.len]; return [all[0], 0] }
  return {
    cap, get list() { return on }, clock(level, t) { want = Math.round(cap * level); if (t0 != null && Math.abs(t - t0) < 25) { t0 = t; return } t0 = t; on = []; if (all.length) for (let i = 0; i < want; i++) { const p = make(); p.k = 1; amid(p); on.push(p) } },
    step(dt) {
      if (!all.length) return; if (on.length < want && rnd() < dt * 2) { const p = make(); if (gates.length && rnd() < 0.35) { const g = gates[Math.floor(rnd() * gates.length)]; Object.assign(p, { x: g.x, y: g.y, to: [g.by.p[0], g.by.p[1]], then: g.by }) } else amid(p); on.push(p) }
      on = on.filter((p) => {
        p.k = Math.min(1, Math.max(0, p.k + dt * (p.off ? -1.4 : 1.4))); if (p.off && !p.k) return false
        // slow into a sharp turn, come up to pace gently, and turn the body rather than snapping round
        const bend = p.a == null || p.h == null ? 0 : off(p.a, p.h), goal = p.off ? 0.35 : p.pace * Math.max(0.25, Math.cos(Math.min(1.5, Math.abs(bend)))); p.v += Math.max(-2.5 * dt, Math.min(1.6 * dt, goal - p.v)); const m = p.v * dt; p.step += stepBy(m, p.v, p.look.size)
        const face = (x, y) => { p.h = Math.atan2(x, -y); if (p.a == null) p.a = p.h; else p.a += Math.max(-3.4 * dt, Math.min(3.4 * dt, off(p.a, p.h))) }
        if (p.to) { const x = p.to[0] - p.x, y = p.to[1] - p.y, d = Math.hypot(x, y); if (d < m + 0.05) { if (p.then) { go(p, p.then.l, p.then.s); p.then = null } else if (!p.off) { p.off = true; p.to = [p.x + x * 9, p.y + y * 9] } } else { p.x += (x / d) * m; p.y += (y / d) * m; face(x / d, y / d) } return true }
        p.s += m; const q = along(p.l, p.s), [ax, ay] = aside(q[0], q[1], q[2], q[3]), gx = ax - p.x, gy = ay - p.y, gone = Math.hypot(gx, gy); p.x = ax; p.y = ay; if (gone > m * 0.3 && gone < m * 3) face(gx / gone, gy / gone); else face(q[2], q[3])
        for (const g of gates) if (!p.seen && !p.off && g.by.l === p.l && Math.abs(g.by.s - p.s) < 0.6) { p.seen = true; if (rnd() < 0.3) { p.to = [g.x, g.y]; p.then = null; return true } }
        if (p.s >= p.l.len) { p.seen = false; if (p.off) return true; if (on.length > want && rnd() < 0.5) { p.off = true; return true } const n = net.tail(p.l.e, p.l.d), opts = n.out.flatMap(([e, d]) => [1, -1].map((s) => (e === p.l.e ? null : path(e, d, s)))).filter(Boolean); let l = null, best = 14; for (const o of opts) { const a = o.pts[0], d = Math.hypot(a[0] - p.x, a[1] - p.y) + rnd() * 9; if (d < best) { best = d; l = o } } if (!l) l = path(p.l.e, -p.l.d, -p.l.side) || path(p.l.e, -p.l.d, p.l.side); if (!l) { p.off = true; return true } p.to = l.pts[0]; p.then = { l, s: 0 } }
        return true
      })
    },
    draw(people, shade, cast, hole) {
      const surface = (x, y, z, a) => {
        const c = Math.cos(a), s = Math.sin(a)
        return (u, v) => ground(x + c*u + s*v, y + s*u - c*v) + .05 - z
      }
      for (const p of on) {
        if (p.a == null || hole?.(p.x, p.y)) continue; const z = ground(p.x, p.y) + 0.05, walk = Math.min(1, p.v / 0.5); people.draw(p, p.x, z, -p.y, p.a, { ground: surface(p.x, p.y, z, p.a), step: p.step, stride: strideAt(p.v, p.look.size), walk, act: p.phone && !p.mate ? ACT.phone : p.mate ? ACT.talk : 0, amt: p.phone && !p.mate ? 1 : p.mate ? 0.5 : 0, look: p.mate ? 0.5 : 0, k: p.k }); cast(p.x, z, -p.y, p.k)
        if (p.mate) { const hx = Math.sin(p.a), hy = -Math.cos(p.a), [x, y] = aside(p.x - hy * 0.66 - hx * p.mate.lag * 0.25, p.y + hx * 0.66 - hy * p.mate.lag * 0.25, hx, hy); const height = ground(x, y) + .05; people.draw(p.mate, x, height, -y, p.a, { ground: surface(x, y, height, p.a), step: p.step + 0.7 + p.mate.lag, stride: strideAt(p.v, p.look.size), walk, act: ACT.talk, amt: 0.3, look: -0.5, k: p.k }); cast(x, height, -y, p.k) }
      }
    },
    get out() { return on.length },
  }
}
