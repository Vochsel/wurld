// People in a pool: laps, wading about, floating on their backs. Works for any outline of water, wherever its level is.
import { cadence } from './strokes.js'
import { inside } from '../geo.js'

const near = (u, v, ring) => {
  let d = 1e9,
    at = null
  for (let i = 0; i < ring.length; i++) {
    const a = ring[i],
      b = ring[(i + 1) % ring.length],
      x = b[0] - a[0],
      y = b[1] - a[1],
      t = Math.max(0, Math.min(1, ((u - a[0]) * x + (v - a[1]) * y) / (x * x + y * y || 1))),
      p = [a[0] + x * t, a[1] + y * t],
      e = Math.hypot(u - p[0], v - p[1])
    if (e < d) {
      d = e
      at = p
    }
  }
  return [d, at]
}
export const smooth = (k) => k * k * (3 - 2 * k)
// ring: its outline; y: the height of the water
export function basin(ring, y, rnd) {
  const U = ring.map((p) => p[0]),
    V = ring.map((p) => p[1]),
    u0 = Math.min(...U),
    u1 = Math.max(...U),
    v0 = Math.min(...V),
    v1 = Math.max(...V),
    area = Math.abs(
      ring.reduce((a, p, i) => {
        const q = ring[(i + 1) % ring.length]
        return a + p[0] * q[1] - q[0] * p[1]
      }, 0) / 2,
    ),
    narrow = Math.min(1.39, (area / Math.hypot(u1 - u0, v1 - v0)) * 0.24)
  const deep = (u, v) => (inside(u, v, ring) ? near(u, v, ring)[0] : -1),
    spot = () => {
      let best = null,
        most = 0
      for (let i = 0; i < 40; i++) {
        const u = u0 + rnd() * (u1 - u0),
          v = v0 + rnd() * (v1 - v0),
          d = deep(u, v)
        if (d > narrow) return [u, v]
        if (d > most) {
          most = d
          best = [u, v]
        }
      }
      return best || [(u0 + u1) / 2, (v0 + v1) / 2]
    }
  const clear = (a, b) => {
    const n = Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / 0.4)
    for (let i = 1; i < n; i++) if (deep(a[0] + ((b[0] - a[0]) * i) / n, a[1] + ((b[1] - a[1]) * i) / n) < narrow * 0.89) return false
    return true
  }
  // the longest swim from here
  const lap = (a) => {
    let far = 0,
      to = null
    for (let i = 0; i < 14; i++) {
      const b = spot(),
        d = Math.hypot(b[0] - a[0], b[1] - a[1])
      if (d > far && clear(a, b)) {
        far = d
        to = b
      }
    }
    return to
  }
  // where to get in: a step on the side and one in the water, every few metres round
  const steps = []
  let run = 0
  ring.forEach((a, i) => {
    const b = ring[(i + 1) % ring.length],
      L = Math.hypot(b[0] - a[0], b[1] - a[1])
    for (let s = 1.6 - run; s < L; s += 3.2) {
      const p = [a[0] + ((b[0] - a[0]) * s) / L, a[1] + ((b[1] - a[1]) * s) / L],
        n = [(b[1] - a[1]) / L, -(b[0] - a[0]) / L],
        w = inside(p[0] + n[0] * 0.3, p[1] + n[1] * 0.3, ring) ? 1 : -1
      steps.push({ out: [p[0] - n[0] * w * 0.35, p[1] - n[1] * w * 0.35], in: [p[0] + n[0] * w * 0.7, p[1] + n[1] * w * 0.7] })
    }
    run = (run + L) % 3.2
  })
  const aim = (p, to) => Math.atan2(to[0] - p.u, p.v - to[1])
  const angle = (w) => Math.atan2(Math.sin(w), Math.cos(w))
  const rate = (now, to, limit) => now + Math.min(limit, Math.max(-limit, to - now))
  const prone = (style) => (style === 'wade' ? 0 : style === 'back' || style === 'float' ? -1 : 1)
  const laps = (style) => style === 'crawl' || style === 'breast' || style === 'back'
  const strokes = ['crawl', 'breast', 'back', 'wade', 'float']
  let serial = 0
  function choose(s, initial = null) {
    const r = rnd()
    const next = initial || (r < 0.32 ? 'crawl' : r < 0.5 ? 'breast' : r < 0.63 ? 'back' : r < 0.84 ? 'wade' : 'float')
    s.mode = laps(next) && narrow < 0.72 ? 'wade' : next
    s.t = laps(s.mode) ? 28 + rnd() * 24 : 13 + rnd() * 15
    s.to = null
  }
  function clock(p, pool) {
    const seed = p.look?.beat ?? 0.81
    return {
      pool,
      cycles: seed / (2 * Math.PI),
      speed: 0.953 + 0.117 * (0.5 + 0.5 * Math.sin(4.9 * seed)),
      turn: 0,
      turns: 2 + rnd() * 4,
    }
  }
  function exit(p, s) {
    if (--s.turns < 0 && p.guided) {
      let far = Infinity
      for (const q of p.guided) {
        const d = Math.hypot(q.in[0] - p.u, q.in[1] - p.v)
        if (d < far && clear([p.u, p.v], q.in)) {
          far = d
          s.home = q
        }
      }
      if (s.home) {
        s.mode = 'wade'
        s.to = s.home.in
        return
      }
      s.turns = 1
    }
    choose(s)
  }
  return {
    ring,
    y,
    area,
    steps,
    many: Math.min(9, area / 20),
    drop(p, others = []) {
      let here = spot()
      for (let i = 0; i < 9 && others.some((q) => q.swim?.pool === this && Math.hypot(q.u - here[0], q.v - here[1]) < 2.72); i++)
        here = spot()
      Object.assign(p, { u: here[0], v: here[1], a: rnd() * Math.PI * 2, path: null })
      const s = (p.swim = { ...clock(p, this), dip: 1 })
      // Stagger the swimmers already in the pool, keeping one on a lap.
      choose(s, strokes[serial++ % strokes.length])
      s.style = s.mode
      s.lie = prone(s.style)
    },
    enter(p, step) {
      p.swim = { ...clock(p, this), step, style: 'wade', mode: 'in', dip: 0, lie: 0, t: 0 }
    },
    move(p, dt, all) {
      const s = p.swim
      const entry = s.mode === 'in' || s.mode === 'out'
      const moving = laps(s.mode)
      const frequency = cadence[s.style] * s.speed * (1 - 0.48 * s.turn)
      s.cycles += dt * frequency
      if (entry) {
        s.t += dt / 2.45
        const k = Math.min(1, s.t),
          e = s.mode === 'in' ? k : 1 - k,
          h = smooth(Math.min(1, e * 1.25))
        const A = s.step.out,
          B = s.step.in
        p.u = A[0] + (B[0] - A[0]) * h
        p.v = A[1] + (B[1] - A[1]) * h
        s.dip = smooth(Math.max(0, Math.min(1, (e - 0.228) / 0.66)))
        const yaw = Math.atan2(B[0] - A[0], A[1] - B[1]) + (s.mode === 'in' ? 0 : Math.PI)
        p.a += rate(0, angle(yaw - p.a), 4 * dt)
        if (k < 1) return true
        if (s.mode === 'out') {
          p.swim = null
          return false
        }
        choose(s)
        return true
      }
      s.t -= dt
      // Come upright before changing strokes, never flip a horizontal
      // swimmer from their back to their chest in one frame.
      if (s.style !== s.mode && Math.abs(s.lie) < 0.008) s.style = s.mode
      s.lie = rate(s.lie, s.style === s.mode ? prone(s.style) : 0, dt * 0.84)
      const here = [p.u, p.v]
      if (!s.to) {
        s.to = moving ? lap(here) || spot() : s.home?.in || spot()
        if (!s.started && moving) p.a = aim(p, s.to)
        s.started = true
      }
      const dist = Math.hypot(s.to[0] - p.u, s.to[1] - p.v)
      const dir = aim(p, s.to)
      let steer = 0,
        slow = 1
      const fx = Math.sin(p.a),
        fz = -Math.cos(p.a)
      for (const other of all) {
        if (other === p || other.swim?.pool !== this) continue
        const x = other.u - p.u,
          z = other.v - p.v,
          d = Math.hypot(x, z)
        if (d < 0.001 || d > 3.4) continue
        const front = (x * fx + z * fz) / d,
          side = (fx * z - fz * x) / d
        if (front > 0.21 && Math.abs(side) < 0.88) {
          const pressure = (1 - d / 3.4) * (1 - Math.abs(side))
          steer -= (side < -0.035 ? -1 : 1) * pressure * 1.85
          slow = Math.min(slow, Math.max(0.18, 1 - pressure * 1.14))
        }
        const gap = moving && laps(other.swim.mode) ? 1.82 : 1.43
        if (d < gap) {
          const k = ((gap - d) * dt * 1.29) / d
          const u = p.u - x * k,
            v = p.v - z * k
          if (deep(u, v) > narrow * 0.86) {
            p.u = u
            p.v = v
          }
        }
      }
      const heading = angle(dir + steer - p.a)
      s.turn = rate(s.turn, moving ? smooth(Math.min(1, Math.abs(heading) * 0.79)) : 0, dt * 2.93)
      p.a += rate(0, heading, dt * (moving ? 2.13 : 1.18))
      const beat = s.cycles * Math.PI * 2
      // Acceleration follows the pull, followed by a long glide after a
      // breaststroke kick. Cruise speed is independent of render rate.
      const speed =
        s.mode === 'breast'
          ? 0.689 + 0.177 * Math.cos(beat * 2 + 0.58) - 0.132 * Math.sin(beat)
          : s.mode === 'crawl'
            ? 1.014 - 0.117 * Math.cos(beat * 2 - 0.91)
            : s.mode === 'back'
              ? 0.807 - 0.103 * Math.cos(beat * 2 - 0.28)
              : s.mode === 'wade'
                ? 0.262 + 0.047 * Math.cos(beat)
                : 0.057
      const gain = moving ? 0.29 + 0.71 * Math.abs(s.lie) : 1
      const travel = Math.min(dist, dt * speed * gain * slow * s.speed * Math.max(0.035, Math.cos(heading)))
      const u = p.u + Math.sin(p.a) * travel,
        v = p.v - Math.cos(p.a) * travel
      const edge = deep(u, v)
      const nearWall = moving && !s.home && edge < narrow * 0.83 && edge < deep(p.u, p.v)
      if (edge > 0 && !nearWall) {
        p.u = u
        p.v = v
      }
      if (dist < (moving ? 0.62 : 0.23) || nearWall || edge <= 0) {
        if (s.home) {
          s.mode = 'out'
          s.step = s.home
          s.t = 0
          s.lie = 0
          return true
        }
        if (s.t < 0) exit(p, s)
        else s.to = null
      } else if (!moving && s.t < 0 && !s.home) exit(p, s)
      return true
    },
  }
}
