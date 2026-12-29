// Cars that drive the real streets the way cars do. The front wheels follow the lane and the back wheels are towed along behind them, so a car can only turn by moving.
// They slow for bends, keep their distance, give way at junctions, and park: nose in and reversing out, or backed in along the kerb.
import * as THREE from 'three'
import { KIND, cars } from './cars.js'
import { along, beside, curve, network, rounded } from './roads.js'
import { busy } from './hours.js'
import { BEAM, pickFrom } from './people.js'

const REACH = 420, EASY = 2.2, LOCK = 0.62, unit = (x, y) => { const l = Math.hypot(x, y) || 1; return [x / l, y / l] }, turnTo = (a, b) => Math.atan2(a[0] * b[1] - a[1] * b[0], a[0] * b[0] + a[1] * b[1])
// the way a line is heading, without the little jumps between its points
const heading = (l, s) => { const a = along(l, Math.max(0, s - 0.4)), b = along(l, Math.min(l.len, s + 0.4)); return unit(b[0] - a[0], b[1] - a[1]) }
export function traffic(scene, keep, night, { roads, oneway, place, rnd, clear, own = [], ground, vehicles }) {
  if (vehicles?.dynamic) vehicles = { ...vehicles, cabin: true, driverSide: place.left ? -1 : 1 }
  const main = roads.map((r, i) => [r, oneway?.[i] || 0]).filter(([r]) => r[0] >= 5), draw = cars(scene, keep, night, 130, vehicles), net = network(main.map((q) => q[0]), ([x, y]) => Math.hypot(x, y) < REACH, ([x, y]) => Math.hypot(x, y) > REACH * 0.75, main.map((q) => q[1])), side = place.left ? 1 : -1, miles = net.edges.reduce((a, e) => a + e.len, 0), cap = Math.min(80, Math.round(miles / 55))
  const lane = (e) => (e.one ? (e.w > 9 ? side * e.w * 0.2 : 0) : side * Math.min(3.2, 0.7 + e.w * 0.13)), may = (e, d) => !e.one || e.one === d
  const kinds = Object.entries(place.kinds).flatMap(([k, n]) => Array(n).fill(k)), last = [], tone = () => { let c, n = 0; do c = pickFrom(place.paint, rnd); while (last.includes(c) && n++ < 9); last.push(c); if (last.length > 3) last.shift(); return new THREE.Color(c) }
  let lastKind = ''
  const make = () => {
    // Retain regional model weights and a single random draw per vehicle.
    const options = vehicles?.dynamic ? kinds.filter(k => k !== lastKind) : kinds
    const kind = pickFrom(options.length ? options : kinds, rnd)
    lastKind = kind
    const q = KIND[kind]; return { kind, paint: tone(), v: 0, k: 0, wait: 0, hold: 0, top: 8.5 + rnd() * 4, id: rnd(), base: q.axle * 2, half: q.L / 2, R: [0, 0], h: [1, 0], steer: 0, roll: 0, lean: 0, dip: 0, acc: 0 } }

  // how fast a line can be taken at each point: bends set the limit, and braking for them starts early enough
  const paced = (l, end = 99) => { const n = Math.max(1, Math.ceil(l.len / 2)), lim = new Float32Array(n + 1); for (let i = n; i >= 0; i--) { const s = (i / n) * l.len, a = heading(l, Math.max(0, s - 3)), b = heading(l, Math.min(l.len, s + 3)), t = Math.abs(turnTo(a, b)), d = Math.min(6, l.len); lim[i] = Math.min(t < 0.02 ? 99 : Math.max(2.8, Math.sqrt((EASY * d) / t)), i === n ? end : Math.sqrt(lim[i + 1] ** 2 + 2 * EASY * (l.len / n))) } l.lim = lim; return l }
  const pace = (l, s) => l.lim[Math.min(l.lim.length - 1, Math.floor((s / l.len) * (l.lim.length - 1) + 0.5))]
  const legOf = (e, d) => { const key = d > 0 ? 'fw' : 'bw'; if (!e[key]) { const l = rounded(beside(net.line(e, d), lane(e), net.cut(net.head(e, d), e, 4), net.cut(net.tail(e, d), e, 4))); e[key] = Object.assign(l, { e, d, node: net.tail(e, d), gate: !net.tail(e, d).out.some(([q, b]) => q !== e && may(q, b)), via: new Map() }); paced(l) } return e[key] }
  const turnOf = (l, to) => { if (!l.via.has(to)) { const a = along(l, l.len), b = along(to, 0), q = Object.assign(curve([a[0], a[1]], heading(l, l.len), [b[0], b[1]], heading(to, 0), 0.39, 24), { turn: true, from: l, to, node: l.node, bend: turnTo(heading(l, l.len), heading(to, 0)), hits: new Map() }); l.via.set(to, paced(q)) } return l.via.get(to) }
  const next = (l) => { const h = heading(l, l.len); let best = null, top = -1; for (const [q, b] of l.node.out) { if (q === l.e || !may(q, b)) continue; const g = heading(legOf(q, b), 0), k = Math.max(0, 0.75 + h[0] * g[0] + h[1] * g[1]) * Math.sqrt(q.w) * rnd(); if (k > top) { top = k; best = legOf(q, b) } } return best && turnOf(l, best) }
  // whether two ways through a junction cross or join
  const crosses = (a, b) => { if (a === b || a.from === b.from) return false; if (a.to === b.to) return true; if (!a.hits.has(b)) a.hits.set(b, a.pts.some((p) => b.pts.some((q) => Math.hypot(p[0] - q[0], p[1] - q[1]) < 2.3))); return a.hits.get(b) }

  // bays: the venue's own, then along the kerb
  const legs = net.edges.flatMap((e) => [1, -1].filter((d) => may(e, d)).map((d) => legOf(e, d))), bays = [], near = (x, y) => { let best = null, far = 45; for (const l of legs) for (let s = 0; s <= l.len; s += 1) { const p = along(l, s), q = Math.hypot(p[0] - x, p[1] - y); if (q < far) { far = q; best = { leg: l, s } } } return best }
  for (const [x, y, a, stay] of own) { const n = near(x, y), h = [Math.sin(a), -Math.cos(a)], p = n && along(n.leg, n.s); bays.push({ x, y, h, own: true, u: rnd() * 0.9, stay, ...n, wide: p ? Math.hypot(p[0] - x, p[1] - y) : 0, out: p ? (p[0] - x) * h[0] + (p[1] - y) * h[1] > 0 : false }) }
  const kerb = []; for (const l of legs) { const e = l.e; if (e.w < 6 || e.w >= 14 || (e.one && e.w < 7)) continue; const off = beside(net.line(e, l.d), side * (e.w / 2 + 0.25), net.cut(net.head(e, l.d), e, 4), net.cut(net.tail(e, l.d), e, 4)); for (let s = 11; s < l.len - 19; s += 6.6) { if (rnd() < 0.34) continue; const p = along(off, (s / l.len) * off.len), h = heading(off, (s / l.len) * off.len), r = Math.hypot(p[0], p[1]); if (r > 210 || !clear(p[0], p[1], 1.3) || Math.abs(turnTo(h, heading(l, s))) > 0.25) continue; kerb.push({ x: p[0], y: p[1], h, u: rnd(), leg: l, s, r }) } }
  // A parallel kerb bay needs room for the entire car, and must leave
  // the turn out of each perpendicular parking space clear.
  if (vehicles && own.length) {
    for (let i=kerb.length-1;i>=0;i--) {
      const p=kerb[i]
      if (own.some(([x,y,r]) => {
        const a=p.x-x, b=p.y-y
        return Math.abs(a*Math.sin(r)-b*Math.cos(r))<6.85 &&
          Math.abs(a*Math.cos(r)+b*Math.sin(r))<3.72
      })) kerb.splice(i,1)
    }
  }
  bays.push(...kerb.sort((a, b) => a.r - b.r).slice(0, 90)); const byLeg = new Map(); for (const b of bays) if (b.leg) byLeg.set(b.leg, [...(byLeg.get(b.leg) || []), b])
  const ahead = (b) => bays.find((o) => o !== b && o.leg === b.leg && !o.own && o.s > b.s && o.s < b.s + 7.5), rear = (c, b) => [b.x - b.h[0] * c.base * 0.5, b.y - b.h[1] * c.base * 0.5], swing = (b) => Math.min(7.5, Math.max(5, b.wide * 0.85))

  let on = [], t0 = null, want = 0, room = 0
  const mid = (c) => [c.R[0] + (c.h[0] * c.base) / 2, c.R[1] + (c.h[1] * c.base) / 2]
  const start = (c, leg, s, settle = true) => { c.mode = 'drive'; c.leg = leg; c.s = s; c.turn = leg.turn ? null : next(leg); c.aim = null; if (settle) { const p = along(leg, s); c.h = heading(leg, s); c.R = [p[0] - c.h[0] * c.base, p[1] - c.h[1] * c.base]; } }
  const seek = (c) => { const F = (byLeg.get(c.leg) || []).filter((b) => !b.car && !b.held && b.s > c.s + 16 && stopAt(c, b) < c.leg.len - 0.5 && (b.own || b.u < room)); if (!F.length || rnd() > (F.some((b) => b.own) ? 0.75 : 0.3)) return; c.aim = F.find((b) => b.own) || pickFrom(F, rnd); c.aim.held = c }
  // where the front wheels are when the car leaves the lane for a bay: before it for nosing in, past it for backing in
  const stopAt = (c, b) => (b.own ? (b.out ? b.s + swing(b) + c.base : b.s - swing(b) + c.base) : b.s + c.base * 0.5 + 7.2)
  const gates = legs.filter((l) => net.head(l.e, l.d).out.length < 2)
  const parkIn = (c, b) => { c.R = rear(c, b); c.h = b.h; c.steer = 0; c.v = 0 }
  const fill = () => {
    on = []; for (const n of net.nodes.values()) n.busy = []; for (const b of bays) { b.car = b.u < room ? { ...make(), k: 1, until: 5 + rnd() * (b.own ? 90 : 500) } : null; b.held = null; if (b.car) parkIn(b.car, b) }
    const all = legs.reduce((a, l) => a + l.len, 0); for (let i = 0; legs.length && i < want; i++) { let q = rnd() * all; for (const l of legs) if ((q -= l.len) < 0) { const s = Math.min(l.len - 1, 5 + rnd() * l.len), p = along(l, s); if (l.len > 12 && !on.some((o) => { const r = mid(o); return Math.hypot(r[0] - p[0], r[1] - p[1]) < 13 })) { const c = make(); c.k = 1; start(c, l, s); c.v = Math.min(c.top, pace(l, s)) * 0.8; on.push(c) } break } }
  }
  // a set move along a curve that the back wheels follow exactly, forwards or in reverse
  const move = (c, to, way, rev, then) => { const h = rev ? [-c.h[0], -c.h[1]] : c.h; c.mode = 'park'; c.man = paced(curve(c.R, h, to, way, 0.46, 60)); c.s = 0; c.from = c.h; c.goal = rev ? [-way[0], -way[1]] : way; c.rev = rev; c.then = then; c.v = 0; c.last = null }
  const free = (l, a, b, me) => !on.some((o) => o !== me && (o.mode === 'park' ? Math.hypot(mid(o)[0] - along(l, (a + b) / 2)[0], mid(o)[1] - along(l, (a + b) / 2)[1]) < 15 : (o.leg === l && o.s > a && o.s < b) || (o.leg.turn && o.leg.to === l && a < 4)))
  const join = (c, l, s) => start(c, l, Math.min(l.len - 0.2, s), false)
  // the point s metres along the way I'm going, on through the next junction
  const reach = (c, s) => { let l = c.leg; if (s > l.len) { const n = l.turn ? l.to : c.turn; if (n) { s -= l.len; l = n; if (s > l.len && l.turn) { s -= l.len; l = l.to } } } if (s > l.len) { const p = along(l, l.len), h = heading(l, l.len); return [p[0] + h[0] * (s - l.len), p[1] + h[1] * (s - l.len)] } return along(l, s) }
  const leave = (b) => {
    const c = b.car, r = swing(b), ax = c.base / 2, end = !b.leg ? 0 : b.own ? (b.out ? b.s + r : b.s - r) : b.s - ax + 8.6
    if (!b.leg || end < 0.5 || end + c.base > b.leg.len - 0.5 || (!b.own && ahead(b)?.car)) { c.until = b.leg && !b.own ? 60 : 1e9; return } if (!free(b.leg, end - 30, end + 14, c)) { c.until = 1.5; return }
    const p = along(b.leg, end), t = heading(b.leg, end), back = b.own && !b.out; b.car = null; on.push(c); c.blink = back ? 0 : -side
    move(c, [p[0], p[1]], back ? [-t[0], -t[1]] : t, back, () => { c.hold = back ? 0.7 : 0; c.blink = 0; join(c, b.leg, end + c.base) })
  }
  // what a car's lamps throw on the road: a beam ahead in four lengths, each laid along the slope under it, and a red patch behind
  const lamps = (shade, x, y, hx, hy, q, a, k, lit) => {
    const at = (d) => [x + hx * d, y + hy * d], h = (d) => ground(...at(d)); let from = h(q.L / 2)
    for (let i = 0; i < 4 && lit < 3; i++) { const b = q.L / 2 + BEAM[i + 1], [u, v] = at(q.L / 2 + (BEAM[i] + BEAM[i + 1]) / 2), to = h(b); shade.draw(u, (from + to) / 2 + 0.06 + i * 0.02, -v, 11, BEAM[i + 1] - BEAM[i], a, 3.1 * k, 2 + i / 10, to - from); from = to }
    const r = -q.L / 2 - 1.1, [u, v] = at(r); shade.draw(u, h(r) + 0.06, -v, 3.4, 2.4, a + Math.PI, (lit === 2 ? 1.5 : 0.55) * k, 4, h(r - 1.2) - h(r + 1.2))
  }
  return {
    bays, net, cap, legs, get list() { return on },
    clock(t, sky) { const jump = t0 == null || Math.abs(t - t0) > 25; want = Math.round(cap * Math.max(0.03, busy('traffic', t, sky))); room = busy('parked', t, sky) * 0.85; t0 = t; if (jump) fill() },
    // walking: the people out on the streets. Drivers stop for anyone crossing
    step(dt, arrive, depart, walking = []) {
      if (!dt) return
      for (const b of bays) if (b.car && !b.car.held && (b.car.until -= dt) < 0) { if (b.own && depart && !b.car.called) { b.car.called = true; if (depart(b, () => { b.car && (b.car.held = false, b.car.until = 0.6) })) { b.car.held = true; continue } } if (b.own || b.u >= room || rnd() < 0.5) leave(b); else b.car.until = 60 + rnd() * 300 }
      if (on.filter((c) => c.mode === 'drive').length < want && gates.length && rnd() < dt * 1.5) { const l = pickFrom(gates, rnd); if (l.len > 15 && !on.some((o) => o.leg === l && o.s < 18)) { const c = make(); start(c, l, 4); c.v = 7; on.push(c) } }
      const over = walking.filter((p) => p.to && p.then && !p.off && p.x != null), gone = new Set(), spots = on.map((c) => { const m = mid(c); return [m, c.R, [c.R[0] + c.h[0] * c.base, c.R[1] + c.h[1] * c.base]] })
      on.forEach((c, i) => {
        c.k = Math.min(1, c.k + dt * 0.9); const was = c.v
        if (c.hold > 0) { c.hold -= dt; c.v = 0; c.brake = true; c.acc *= 0.9; c.dip *= 0.9; return }
        if (c.mode === 'park') {
          const l = c.man, end = l.len - c.s, top = Math.min(c.rev ? 1.7 : 2.4, Math.sqrt(1.6 * end) + 0.12); c.v += Math.max(-3 * dt, Math.min(1.1 * dt, top - c.v)); c.brake = top < c.v - 0.2
          const m = Math.min(end, c.v * dt); c.s += m; const p = along(l, c.s), t = heading(l, c.s), r = c.rev ? -1 : 1, e = Math.max(0, 1 - c.s / 1.2), z = Math.max(0, 1 - (l.len - c.s) / 1.2), h = unit(t[0] * r * (1 - e) * (1 - z) + c.from[0] * e + c.goal[0] * z, t[1] * r * (1 - e) * (1 - z) + c.from[1] * e + c.goal[1] * z), turn = turnTo(c.h, h), go = c.rev ? -m : m; c.R = [p[0], p[1]]; c.h = h; c.roll += go / KIND[c.kind].r; if (m > 1e-4) steer(c, Math.atan((c.base * turn) / go), dt); c.lean *= 0.95; c.acc *= 0.95; c.dip *= 0.95
          if (c.s >= l.len - 0.02) { c.v = 0; const f = c.then; c.rev = false; f() } return
        }
        const l = c.leg, rest = l.len - c.s; let top = Math.min(c.top, pace(l, c.s), Math.sqrt((EASY * 1.4 * c.base) / Math.max(0.01, Math.abs(Math.sin(c.steer)))))
        // the junction ahead: take a turn when no one's crossing, and don't stop in the middle of it
        if (c.turn) {
          top = Math.min(top, Math.sqrt(pace(c.turn, 0) ** 2 + 2 * EASY * rest)); const n = l.node, Q = (n.busy ||= [])
          if (!c.sure) { if (rest < 5 + (c.v * c.v) / (2 * EASY)) { const jam = c.wait < 12 && on.some((o) => o !== c && o.leg === c.turn.to && o.s < 9 && o.v < 1.2); if (!jam && (c.wait > 20 || !Q.some((o) => o.c !== c && crosses(o.t, c.turn)))) { c.sure = { c, t: c.turn, n }; Q.push(c.sure) } } if (!c.sure) top = Math.min(top, Math.sqrt(2 * EASY * Math.max(0, rest - 0.8))) }
        }
        if (c.sure && l === c.sure.t.to && c.s > c.base + 2.5) { const q = c.sure; q.n.busy = q.n.busy.filter((o) => o !== q); c.sure = null }
        if (c.aim) { const d = stopAt(c, c.aim) - c.s; top = Math.min(top, Math.sqrt(2 * 1.5 * Math.max(0, d)) + (c.aim.own && !c.aim.out ? 1.6 : 0.25)) }
        // whoever's in front, along the way I'm going
        for (let j = 0; j < on.length; j++) {
          const o = on[j]; if (o === c || gone.has(o)) continue; let gap = 1e9
          if (o.mode === 'drive') { const q = o.leg; if (q === l) { if (o.s > c.s || (o.s === c.s && o.id > c.id)) gap = o.s - c.s } else if (c.turn && q === c.turn) gap = rest + o.s; else if (c.turn && q === c.turn.to) gap = rest + c.turn.len + o.s; else if (l.turn && q === l.to) gap = rest + o.s; else if (q.turn && (q.from === l || (l.turn && q.from === l.from)) && o.s < 7) gap = q.from === l ? rest + o.s : o.s > c.s ? o.s - c.s : 1e9; else if (l.turn && q.turn && q.to === l.to && c.wait < 6) { const a = q.len - o.s; if (a < rest || (a === rest && o.id > c.id)) gap = rest - a } gap -= c.base / 2 + o.half + c.half - o.base / 2 - (c.half - c.base / 2) }
          else { const [p, , f] = spots[i], h = c.h; for (const q of spots[j]) { const x = q[0] - p[0], y = q[1] - p[1], w = x * h[0] + y * h[1], s = Math.abs(x * h[1] - y * h[0]); if (w > 1 && w < 26 && s < 2.1 && f) gap = Math.min(gap, w - c.half - 1.4) } if (o.into === undefined && c.wait > 25) gap = 1e9 }
          if (gap < 8 + c.v * 2.6) top = Math.min(top, Math.max(0, o.mode === 'park' ? Math.sqrt(2 * EASY * Math.max(0, gap - 1.5)) : o.v + (gap - 1.7 - 0.75 * c.v) * 0.7))
        }
        if (c.wait < 9) for (const p of over) { const x = p.x - c.R[0], y = p.y - c.R[1], w = x * c.h[0] + y * c.h[1] - c.base / 2 - c.half; if (w < -0.3 || w > 22) continue; const g = reach(c, c.s + w + c.half - c.base / 2), s = Math.hypot(p.x - g[0], p.y - g[1]); if (s < 2.3) top = Math.min(top, Math.sqrt(2 * EASY * Math.max(0, w - 1.2))) }
        c.brake = top < c.v - 0.35 || (top < 0.4 && c.v < 0.6); c.v = Math.max(0, c.v + Math.max(-6.5 * dt, Math.min((2.4 - c.v * 0.1) * dt, (top - c.v) * Math.min(1, dt * 6)))); if (top < 0.05 && c.v < 0.08) c.v = 0; c.wait = c.v < 0.25 ? c.wait + dt : 0
        // steer for a point a little way ahead in the lane, as far as the wheels will turn. The front wheels go where they point and the back wheels follow
        const F = [c.R[0] + c.h[0] * c.base, c.R[1] + c.h[1] * c.base], g = reach(c, c.s + 2.2 + c.v * 0.22), bend = Math.max(-LOCK, Math.min(LOCK, turnTo(c.h, [g[0] - F[0], g[1] - F[1]]))), m = c.v * dt, turned = (m * Math.sin(bend)) / c.base, co = Math.cos(turned), si = Math.sin(turned)
        c.h = unit(c.h[0] * co - c.h[1] * si, c.h[0] * si + c.h[1] * co); const go = m * Math.cos(bend); c.R = [c.R[0] + c.h[0] * go, c.R[1] + c.h[1] * go]; c.roll += m / KIND[c.kind].r; if (c.v > 0.05) steer(c, bend, dt)
        // how far along the lane that has brought us
        if (m > 0) { const x = c.R[0] + c.h[0] * c.base, y = c.R[1] + c.h[1] * c.base; let far = 1e9, to = c.s; for (let i = 1; i <= 8; i++) { const s = c.s + (m * i) / 4, p = reach(c, s), d = Math.hypot(p[0] - x, p[1] - y); if (d < far - 1e-6) { far = d; to = s } } c.s = to; c.wide = far }
        let L = c.leg; if (c.s >= L.len && !(L.gate && !c.turn)) { c.s -= L.len; if (L.turn) { const q = c.sure; start(c, L.to, c.s, false); c.sure = q; seek(c) } else if (c.turn) { c.leg = c.turn; c.turn = null } L = c.leg }
        const side_ = (turned / dt) * c.v; c.lean += (Math.max(-0.05, Math.min(0.05, side_ * 0.012)) - c.lean) * Math.min(1, dt * 4); c.acc += ((c.v - was) / dt - c.acc) * Math.min(1, dt * 4); c.dip = Math.max(-0.03, Math.min(0.04, -c.acc * 0.009))
        const T = c.turn || (L.turn ? L : null); c.blink = c.aim && stopAt(c, c.aim) - c.s < 28 ? side : T && Math.abs(T.bend) > 0.5 && (L.turn || rest < 32) ? Math.sign(T.bend) : 0
        if (L.gate && !c.turn) { const r = L.len - c.s; if (r < 14) c.k = Math.min(c.k, Math.max(0, r / 14)); if (r < 0.3) { gone.add(c); if (c.sure) c.sure.n.busy = c.sure.n.busy.filter((o) => o !== c.sure) } }
        if (c.aim && c.s >= stopAt(c, c.aim) - 0.35 && (c.v < 0.5 || (c.aim.own && !c.aim.out))) {
          const b = c.aim; c.aim = null; if (c.sure) { c.sure.n.busy = c.sure.n.busy.filter((o) => o !== c.sure); c.sure = null } const v = c.v, back = !b.own || b.out; c.into = b; move(c, rear(c, b), back ? [-b.h[0], -b.h[1]] : b.h, back, () => { c.into = undefined; c.blink = 0; b.held = null; gone.add(c); parkIn(c, b); b.car = Object.assign(c, { k: 1, called: false, held: false, lean: 0, dip: 0, until: b.own ? 45 + rnd() * 90 : 90 + rnd() * 400 }); if (b.own) arrive?.(b) }); if (back) c.hold = 0.5; else c.v = v
        }
      }); if (gone.size) on = on.filter((c) => !gone.has(c))
    },
    draw(shade, sunny, dark, now = 0, hole = null, see = null) {
      draw.begin(); const tick = now % 0.8 < 0.42, put = (c, lit) => {
        const q = KIND[c.kind], [x, y] = mid(c), [hx, hy] = c.h; if (hole?.(x, y)) return; const distance = see?.(x, ground(x, y), -y, dark > 0.3 ? 28 : 5)
        if (see && !distance) return
        const pixels = see?.height ? q.L * see.height / (.574 * distance) : Infinity
        if (pixels < 1.2) return
        const g0 = ground(c.R[0], c.R[1]), g1 = ground(c.R[0] + hx * c.base, c.R[1] + hy * c.base), z = (g0 + g1) / 2 + 0.03, a = Math.atan2(hx, -hy), up = Math.atan2(g1 - g0, c.base)
        draw.draw(c, x, z, -y, a, { pixels, k: c.k, on: lit, pitch: -up, steer: c.steer, roll: c.roll, lean: c.lean, dip: c.dip, blink: tick ? c.blink || 0 : 0 }); shade.draw(x + sunny[0] * 0.4, z + 0.03, -y + sunny[1] * 0.4, q.W + 0.9, q.L + 0.9, a, 0.34 * c.k, -1); if (dark > 0.3 && lit) lamps(shade, x, y, hx, hy, q, a, dark * c.k, lit)
      }
      for (const b of bays) if (b.car) put(b.car, 0); for (const c of on) put(c, c.rev && c.mode === 'park' ? 3 : c.brake ? 2 : 1); draw.end()
    },
    get moving() { return on.length },
  }
}
// the front wheels take a moment to turn
function steer(c, to, dt) { const g = Math.max(-0.62, Math.min(0.62, to)) - c.steer; c.steer += Math.max(-1.6 * dt, Math.min(1.6 * dt, g * Math.min(1, dt * 9))) }
