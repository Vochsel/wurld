// Life around a venue: its guests and staff, people on the footpaths, traffic and parking. Any venue gets it from its furniture and its street map.
import { dice, groundOf, inside, numberOf, pairs } from '../geo.js'
import { crowd } from './crowd.js'
import { gather, people, shades } from './people.js'
import { traffic } from './traffic.js'
import { walkers } from './walkers.js'
import { busy, region } from './hours.js'

export function life(scene, keep, night, m, { G, own, film = false, density = 1, vehicles, doors = [], bays = [], country, smart = false, dodge = [], blocked = () => false }) {
  const rnd = dice(1 + (numberOf(m.id, 7) % 99991)), place = region(country), folk = people(scene, keep, { all: gather(rnd, smart), film, contact: film ? (...args) => shade.draw(...args) : null }), shade = shades(scene, keep, 1200, true), groups = []
  const ground = groundOf(m); let hole = null
  // clear of buildings and trees, looked up in 24 m squares
  const map = new Map(), put = (k, v) => (map.get(k) || map.set(k, []).get(k)).push(v), sq = 24; for (const b of [...m.buildings.map((q) => pairs(q.slice(3))), ...own]) { const X = b.map((p) => p[0]), Y = b.map((p) => p[1]); if (Math.min(...X) > 460 || Math.max(...X) < -460 || Math.min(...Y) > 460 || Math.max(...Y) < -460) continue; for (let i = Math.floor(Math.min(...X) / sq); i <= Math.max(...X) / sq; i++) for (let j = Math.floor(Math.min(...Y) / sq); j <= Math.max(...Y) / sq; j++) put(`${i},${j}`, b) }
  const clear = (x, y, pad = 0) => { const L = map.get(`${Math.floor(x / sq)},${Math.floor(y / sq)}`); if (blocked(x, y) || bays.some(([a, b, r]) => { const X = x - a, Y = y - b, f = X * Math.sin(r) - Y * Math.cos(r), l = X * Math.cos(r) + Y * Math.sin(r); return Math.abs(f) < 3 && Math.abs(l) < 1.4 })) return false; return !L || ![[0, 0], [pad, 0], [-pad, 0], [0, pad], [0, -pad]].some(([a, b]) => L.some((r) => inside(x + a, y + b, r))) }
  // Road paint sits 3 cm above terrain. The forecourt is a separate slab.
  // Sample the two axles independently as cars cross its short approach.
  const paved = bays.filter(b => b[4] != null)
  const roadGround = !paved.length ? ground : (x, y) => {
    const h = ground(x, y)
    let weight = 0, surface = h
    for (const [u, v, r, , height] of paved) {
      const f = Math.abs((x-u)*Math.sin(r) - (y-v)*Math.cos(r))
      const l = Math.abs((x-u)*Math.cos(r) + (y-v)*Math.sin(r))
      const w = Math.min(1, 3.5-f, 2.3-l)
      if (w > weight) { surface = G+height-.03; weight = w }
    }
    return h + weight*(surface-h)
  }
  const cars = traffic(scene, keep, night, { roads: m.road, oneway: m.oneway, place, rnd, clear, own: bays, ground: roadGround, vehicles }), street = walkers({ roads: m.road, rnd, clear, doors, ground, dodge }); let sky = null, last = null, long = [0, 0, 0], drivers = new Map()
  const cast = (x, y, z, k) => { shade.draw(x, y + 0.02, z, 0.62 * k, 0.62 * k, 0, 0.3); if (long[2] > 0.02) shade.draw(x + long[0] * 0.5, y + 0.025, z + long[1] * 0.5, 0.5 * k, (Math.hypot(long[0], long[1]) + 0.5) * k, Math.atan2(long[0], long[1]), long[2]) }
  // rings spreading over the water from whoever's in it
  const ripple = (x, y, z, k, size, beat) => { const t = folk.clock.value * 0.55 + beat; for (const j of [0, 0.5]) { const q = (t + j) % 1; shade.draw(x, y + j * 0.002, z, (0.7 + q * 1.5) * (0.6 + size), (0.7 + q * 1.5) * (0.6 + size), 0, 0.115 * k * (1 - q) * Math.min(1, q * 6), 3) } }
  return {
    groups, cars, street, ground,
    add(o) { const g = crowd({ rnd, density, ...o }); g.id = o.id; g.kind = o.kind; g.far = o.far; groups.push(g); if (last) g.clock(...last); return g },
    // where the ground is open, nobody walks or drives
    set hole(f) { hole = f }, get folk() { return folk },
    // t: the venue's time in minutes; quiet: places with nothing scheduled
    clock(t, w, quiet = new Set()) {
      sky = w
      last = [t, w, false]
      for (const group of groups) {
        group.clock(t, w, quiet.has(group.id))
        if (group.show && !group.far) folk.prepare(group.list)
      }
      cars.clock(t, w)
      street.clock(density * Math.max(0.02, busy('street', t, w)), t)
    },
    sun(v, dull) { const k = 1.6 / Math.max(0.16, v.y); long = v.y > 0 && dull < 1 ? [-v.x * k, -v.z * k, 0.26 * (1 - dull) * Math.min(1, v.y / 0.06)] : [0, 0, 0] },
    step(dt, still) {
      folk.clock.value += still ? 0 : dt; if (!last) return; const d = Math.max(0, Math.min(0.1, dt)), first = groups.find((g) => g.show && g.seats.length)
      if (!still) { cars.step(d, (b) => { const p = first?.visit(b.x + b.h[1] * 1.3, b.y - b.h[0] * 1.3); if (p) drivers.set(b, [first, p]) }, (b, f) => { const q = drivers.get(b); drivers.delete(b); return !!q && q[0].recall(q[1], f) }, street.list); street.step(d); groups.forEach((g) => g.step(d)) }
    },
    draw(cut, dark, view) { folk.begin(view); shade.begin(view); cars.draw(shade, long, dark, folk.clock.value, hole, view); street.draw(folk, shade, cast, hole); for (const g of groups) g.draw(folk, cast, cut, film?.water ? null : ripple); folk.end(); shade.end() },
    get tally() { return { people: folk.count, drawn: folk.drawn, faded: groups.filter((g) => g.show).reduce((n, g) => n + g.list.filter((p) => p.k < 1).length, 0), driving: cars.moving, parked: cars.bays.filter((b) => b.car).length, bays: cars.bays.length, street: street.out, inside: groups.filter((g) => g.show).map((g) => [g.kind, g.size]) } },
  }
}
