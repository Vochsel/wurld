// The people in one place: a room, a terrace, a cafe. Everything comes from its furniture: where the seats are, where staff stand, and what's in the way.
// Guests arrive with a plan for the time of day (day.js), queue, sit, eat, look round, swim and leave; staff serve, clean and set up. Everyone finds their own way (nav.js) and steps round each other.
import { Nav } from './nav.js'
import { stations, neighbour, seatedClient, toolRate } from './activity.js'
import { workstations } from './desk.js'
import { cycle, workout, runningStride } from './exercise.js'
import { recline } from './repose.js'
import { busy } from './hours.js'
import { CHORES, course, phase, plan } from './day.js'
import { basin } from './swim.js'
import * as THREE from 'three'
import { MENU } from '../fitout.js'
import { move } from '../wares.js'
import { ACT, outfit, pickFrom, stepBy, strideAt, swims } from './people.js'
// how much longer than usual people stay in their seat
const LINGER = { restaurant: 3.4, banquet: 3.4, meeting: 4, terrace: 2.2, lounge: 2.2, bar: 1.8, marble: 1.8, pool: 1.6 }

// What people do with themselves in each kind of place, more likely ones repeated.
const TABLES = new Set(['restaurant', 'cafe', 'banquet', 'terrace', 'meeting', 'office'])
const EAT = [ACT.eat, ACT.eat, ACT.talk, ACT.talk, ACT.drink, ACT.rest, ACT.phone], SIP = [ACT.drink, ACT.drink, ACT.talk, ACT.talk, ACT.talk, ACT.rest, ACT.phone], WAIT = [ACT.phone, ACT.phone, ACT.talk, ACT.rest, ACT.rest, ACT.drink]
const DO = { cafe: [...EAT, ACT.type], restaurant: EAT, banquet: EAT, bar: SIP, marble: SIP, pub: SIP, terrace: SIP, lounge: [...SIP, ACT.type], lobby: WAIT, salon: [ACT.rest, ACT.rest, ACT.phone, ACT.talk], spa: [ACT.rest], office: [ACT.type, ACT.type, ACT.type, ACT.talk, ACT.drink], meeting: [ACT.talk, ACT.type, ACT.rest, ACT.drink], bedroom: [ACT.rest, ACT.phone], shop: [ACT.rest, ACT.phone, ACT.talk], pool: [ACT.rest, ACT.phone, ACT.drink] }
const CREW = { salon: [ACT.style], office: [ACT.type], lobby: [ACT.type, ACT.type, ACT.talk], spa: [ACT.type, ACT.style], gym: [ACT.rest, ACT.talk], shop: [ACT.rest, ACT.talk], boutique: [ACT.rest, ACT.talk] }, TRAY = new Set(['restaurant', 'bar', 'marble', 'pub', 'terrace', 'cafe', 'banquet', 'pool', 'lounge'])

const WAITING = [ACT.talk, ACT.talk, ACT.rest, ACT.phone], M = new THREE.Matrix4(), Q = new THREE.Quaternion(), P = new THREE.Vector3(), S = new THREE.Vector3(), UP = new THREE.Vector3(0, 1, 0), ease = (x) => x * x * (3 - 2 * x)
const near = (a, b) => Math.atan2(Math.sin(b - a), Math.cos(b - a))
const TAIL = new Set(['lie', 'recline']), local = (q, a, b) => [q.u + Math.cos(q.r) * a + Math.sin(q.r) * b, q.v + Math.sin(q.r) * a - Math.cos(q.r) * b], dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1])
// The ways to a seat: each is where you walk to, then the last steps in among the furniture, ending where you'd stand to sit down. Chairs are pulled out and stepped into from the side; a sofa, you stand in front of; a bench behind tables, you slip in between them.
const waysOf = (q) => { if (q.stand) return [[[0, 0]]]; if (q.pose === 'run') return [[[0, -1.05], [0, 0]]]; if (q.pose === 'bike') return [-0.52, 0.52].map((s) => [[s, 0]]); if (TAIL.has(q.pose)) return [-0.68, 0.68].map((s) => [[s, 0.1]]); if (q.chair) return [-1, 1].flatMap((s) => [[[s * 0.46, 0], [0, 0.02]], [[s * 0.4, -0.78], [s * 0.4, -0.04], [0, 0.02]]]); if (q.place && !q.place.low) { const D = q.front + 0.02; return [0, 0.35, -0.35, 0.5, -0.5, 0.65, -0.65, 0.8, -0.8, 0.95, -0.95].map((x) => (x ? [[x, 0.8], [x, D], [0, D]] : [[0, D]])) } return [[[0, q.front + 0.11]], [[-0.55, q.front + 0.2], [0, q.front + 0.11]], [[0.55, q.front + 0.2], [0, q.front + 0.11]]] }
// kit: the drawn furniture. at, y, turn: where it stands. cut: heads above this height are hidden with the floor above. wet: pools, as [outline in the scene's own directions, height of the water]
export function crowd({ density = 1, kit, at, y, turn, kind, box = [0, 0, 1, 1], door = [0, 0], rnd, staff, tone, walk = true, floor = 0.03, always = false, wet = [] }) {
  kit.set?.(); let t0 = null, sky = null; const menu = () => MENU[course(kit.lay, t0 ?? 1140)] || MENU.cafe
  const c = Math.cos(turn), s = Math.sin(turn), out = ([u, v]) => [at[0] + u * c - v * s, at[1] + u * s + v * c], back = (x, z) => { const a = x - at[0], b = z - at[1]; return [a * c + b * s, -a * s + b * c] }, clump = (q) => Math.abs(Math.sin(Math.floor(q.u / 2.1) * 12.9 + Math.floor(q.v / 2.1) * 78.2 + at[0]) * 43758.5) % 1
  const seats = kit.seats.map((q) => ({ ...q, order: clump(q) * 0.8 + rnd() * 0.3 })).sort((a, b) => a.order - b.order), stands = kit.stands.map((q) => ({ ...q, order: rnd() })), uses = kit.uses.map((q) => ({ ...q })), doors = kit.doors.map((q) => ({ ...q, open: 0 })), pools = wet.map(([ring, h]) => basin(ring.map((p) => back(...p)), h - y, rnd)); let nav, on = [], quiet = false, show = always, jobs = null
  const trainers = seats.filter(q => q.meter)
  workstations([...stands,...seats],kit.props||[])
  const appointments = kind === 'salon' || kind === 'spa'
  if (kind === 'spa') seats.sort((a,b) => Number(!!b.station)-Number(!!a.station))
  if (appointments) for (const q of stands) {
    if (q.station) q.client = seats.find(o => o.station === q.station)
  }
  const work = () => {
    const vacant = free(stands)
    if (!appointments) return vacant
    const waiting = vacant.filter(seatedClient)
    return waiting.length ? waiting : vacant.filter(q => !q.client || q.client.by)
  }
  const grid = () => { if (nav === undefined) { nav = walk ? new Nav(kit.solids, kit.floors, box, door, { y: floor, wet: pools.map((p) => p.ring) }) : null; if (nav && nav.spots.length > 30) furnish(nav) } return nav && nav.spots.length > 30 ? nav : null }
  // What only shows once it's known where people can walk: places to queue, ways into each pool
  const furnish = (n) => {
    for (const q of uses.filter((o) => o.use === 'order')) { let last = q; for (let i = 1; i < 4; i++) { const [u, v] = local(q, i % 2 ? 0.07 : -0.05, -0.72 * i); if (n.room(u, v) < 0.24 || !n.ok[n.cell(u, v)]) break; const w = { u, v, y: q.y, r: q.r, h: 0, stand: true, wait: true, next: last }; uses.push(w); last = w } }
    for (const p of pools) p.guided = p.steps.filter((s) => { const k = n.near(...s.out); return k >= 0 && dist(n.at(k), s.out) < 0.75 })
  }
  // Cleaning and tidying: a side of every table, beside the plants, and open floor to sweep
  const chores = () => { const n = grid(); if (!n) return {}; if (jobs) return jobs; jobs = { wipe: [], water: [], sweep: [] }; const face = (u, v, tu, tv) => Math.atan2(tu - u, -(tv - v))
    for (const t of kit.tops) if (t.y - floor > 0.35 && t.y - floor < 1.15) { let best = null; for (let i = 0; i < 8; i++) { const a = i * 0.785 + t.r, R = (t.R || Math.min(t.w, t.d) / 2) + 0.36, u = t.u + Math.cos(a) * R, v = t.v + Math.sin(a) * R, g = n.room(u, v), k = n.cell(u, v); if (k >= 0 && n.ok[k] && (!best || g > best.g)) best = { g, u, v } } if (best) jobs.wipe.push({ use: 'wipe', chore: true, u: best.u, v: best.v, y: n.height(best.u, best.v), r: face(best.u, best.v, t.u, t.v), h: 0, stand: true, top: t.y }) }
    for (const p of kit.plants) { const k = n.near(p.u, p.v); if (k < 0) continue; const [u, v] = n.at(k); if (Math.hypot(u - p.u, v - p.v) < 1) jobs.water.push({ use: 'water', chore: true, u, v, y: n.lift[k], r: face(u, v, p.u, p.v), h: 0, stand: true }) }
    for (let i = 0; i < 24; i++) { const k = pickFrom(n.spots, rnd), [u, v] = n.at(k); jobs.sweep.push({ use: 'sweep', chore: true, u, v, y: n.lift[k], r: rnd() * 6.28, h: 0, stand: true }) } return jobs }
  const free = (L) => L.filter((q) => !q.by && !q.kept), take = (p, q) => { if (p.seat) p.seat.by = null; p.seat = q; if (q) q.by = p }, stay = (p) => { p.until = p.staff ? 5 + rnd() * 14 : (25 + rnd() * 80) * (LINGER[kind] || 1) }
  const beside = p => {
    const other = neighbour(p, on, ACT.talk)
    return other ? Math.atan2(other.u-p.u,p.v-other.v) : null
  }
  const attend = (p,dt,initial=false) => {
    let angle = 0
    if (!p.path && p.at && !p.staff && (p.act === ACT.rest || p.act === ACT.talk)) {
      p.listen = (p.listen ?? 0) - dt
      if (p.listen <= 0) {
        p.listen = 1.06 + p.hand*1.18
        p.partner = neighbour(p,on,ACT.talk)
      }
      const other = p.partner
      if (other?.at && !other.path && !other.off && (p.act === ACT.talk || other.act === ACT.talk)) {
        const face = Math.atan2(other.u-p.u,p.v-other.v)
        const aim = Math.max(-.94, Math.min(.94,near(p.a,face)))
        angle = aim * (p.act === ACT.talk ? 1 : .77)
      }
    } else {
      p.partner = null
      p.listen = 0
      if (p.path && p.i < p.path.length-1) {
        // Look into a corner before the shoulders follow.
        const [x,z] = p.path[p.i+1]
        angle = .36 * Math.max(-1,Math.min(1,near(p.a,Math.atan2(x-p.u,p.v-z))))
      }
    }
    // A brief stop to give way isn't long enough to begin looking around.
    // Release this pose gradually as the next walk starts.
    const resting = !p.path && p.go < .12
    p.relax = initial ? +resting : Math.max(0, Math.min(1,(p.relax || 0) + dt*(resting ? 1.62 : -2.48)))
    if (initial) p.gaze = angle
    else p.gaze += Math.max(-dt*2.04,Math.min(dt*2.04,(angle-p.gaze)*dt*3.55))
  }
  // ---- food and drink. What's in front of someone goes: a menu, a wait, then a plate and a glass that empty as they're used, then the empties until they're taken away
  const order = () => ({ food: menu().food.length && rnd() < 0.86 ? pickFrom(menu().food, rnd) : null, drink: menu().drink.length ? pickFrom(menu().drink, rnd) : null, left: 1, sips: 1 })
  const lay = (q, now) => { if (kind==='meeting' || !q.place || !menu().drink.length) return; const m = (q.meal = { ...order(), at: 0, t: 6 + rnd() * 10, grow: 1 }); if (q.place.low) m.food = null; if (now) { const x = rnd(); m.at = x < 0.08 ? 0 : x < 0.2 ? 1 : x < 0.9 ? 2 : 3; m.left = 0.25 + rnd() * 0.75; m.sips = 0.3 + rnd() * 0.7; if (m.at === 3) { m.left = 0; m.sips = 0.1 } m.t = 8 + rnd() * 25 } }
  const serve = (q) => { const m = q.meal; if (!m) return; if (m.at === 1) { m.at = 2; m.grow = 0 } else if (m.at === 3) { if (q.by && !q.by.staff && rnd() < 0.6) { q.meal = { ...order(), at: 1, t: 25, grow: 1 }; if (q.place.low || rnd() < 0.5) q.meal.food = null } else q.meal = null } }
  const dine = (q, p, dt) => { const m = q.meal; m.grow = Math.min(1, m.grow + dt * 3); m.t -= dt; if (!p) { if (m.at < 2) q.meal = null; else if (m.at === 2) { m.at = 3; m.t = 25 } else if (m.t < -30) q.meal = null; return } if (m.at === 0 && m.t < 0) { m.at = 1; m.t = 22 } else if (!m.due && m.at === 1 && m.t < -14) serve(q); else if (m.at === 2) { if (p.act === ACT.eat) m.left = Math.max(0, m.left - dt / 70); if (p.act === ACT.drink) m.sips = Math.max(0.1, m.sips - dt / 60); if ((!m.food || m.left < 0.04) && m.sips < 0.15) {
    // Put down the fork or glass before the server clears this course.
    if ((p.act === ACT.eat || p.act === ACT.drink) && p.amt > .005) {
      p.next = ACT.rest; p.change = 1
      return
    }
    m.at = 3; m.t = 20 } } else if (!m.due && m.at === 3 && m.t < -40) serve(q) }
  const choose = (p) => {
    if (p.seat?.client) return seatedClient(p.seat) ? ACT.use : ACT.rest
    if (p.seat?.styled || p.seat?.back < -.9) return ACT.rest
    const seat=p.seat
    if (seat?.wait) return pickFrom(WAITING,rnd) === ACT.phone ? ACT.phone : beside(p)==null ? ACT.rest : ACT.talk
    if (seat?.use && (!p.staff || seat.chore || rnd()<.86)) return ACT.use
    if (kind==='meeting' && seat && !seat.stand) {
      // Conference seating comes with laptops or paper pads. Nobody
      // needs a dinner menu or types through a neighbour's notebook.
      if (seat.device && rnd()<.57) return ACT.type
      return rnd()<.55 && beside(p)!=null ? ACT.talk : ACT.rest
    }
    if (seat?.place && menu().drink.length && !p.staff) {
      const m=seat.meal
      if (!m || m.at===1 || m.at===3) {
        const a=pickFrom(WAITING,rnd)
        return a===ACT.talk && beside(p)==null ? ACT.rest : a
      }
      if (m.at===0) return seat.place.low ? ACT.rest : ACT.menu
      const eat=m.food && m.left>.04, a=pickFrom(eat ? EAT : SIP,rnd)
      return (a===ACT.talk && beside(p)==null) || (a===ACT.eat && !eat) || (a===ACT.drink && !m.drink)
        ? (eat ? ACT.eat : ACT.rest) : a
    }
    if (seat?.pose==='run') return ACT.run
    if (seat?.pose==='bike') return ACT.bike
    if (seat?.pose==='lie' || seat?.pose==='recline') return ACT.lie
    const actions=p.staff ? CREW[kind] || [ACT.rest] : DO[kind] || WAIT
    const a=pickFrom(actions,rnd)
    if ((a===ACT.type && !seat?.device) || (a===ACT.style && !seat?.client)) return ACT.rest
    return (a===ACT.talk && beside(p)==null) || a===ACT.eat ? ACT.rest : a
  }
  // ---- getting about
  // how to get to a seat on this floor. Upstairs and out on a fenced terrace there's no way, and people stay where they are
  // Check the last steps as well as the walk to the aisle. A vacant tile
  // can be on the other side of a window or a neighbouring table. Ignore
  // the chair itself during the final turn as it slides back to make room.
  const ways = (q) => {
    const n = grid()
    if (!n) return []
    if (q.ways) return q.ways
    const choices = []
    for (const w of waysOf(q)) {
      const pts = w.map(([a,b]) => local(q,a,b)), k = n.beside(...pts[0])
      if (k < 0 || Math.abs(q.y-n.lift[k]) > .7) continue
      let a = n.at(k), clearance = 1
      const off = dist(a,pts[0])
      if (off >= (q.stand ? 1.3 : 1.05)) continue
      for (const b of pts) {
        const steps = Math.max(1,Math.ceil(dist(a,b)/(n.step*.4)))
        for (let i=0; i<=steps; i++) {
          const u = a[0]+(b[0]-a[0])*i/steps, v = a[1]+(b[1]-a[1])*i/steps
          if (Math.hypot(u-q.u,v-q.v) < (q.chair ? .3 : .21)) continue
          clearance = Math.min(clearance,n.room(u,v))
        }
        a = b
      }
      choices.push({pts,k,off,clearance})
    }
    // For fixed benches and gym equipment the approach can intentionally
    // overlap the seat base. Choose the least obstructed side in that case.
    const gap = Math.min(.035,Math.max(...choices.map(w => w.clearance)))
    const clear = choices.filter(w => w.clearance >= gap)
    const good = clear.filter(w => w.off < .24)
    q.ways = good.length ? good.slice(0,q.chair ? 4 : 2) : clear.sort((a,b) => a.off-b.off).slice(0,1)
    return q.ways
  }
  const beyond = (q) => !!grid() && !ways(q).length, post = (q) => (ways(q)[0]?.pts || waysOf(q)[0].map(([a, b]) => local(q, a, b))).at(-1)
  const settle = (p) => { const q = p.seat; Object.assign(p, { u: q.u, v: q.v, path: null, at: q }); p.from ||= post(q); if (q.chair || q.place) q.held = p; if (!p.k) p.a = q.r; p.change = 0; stay(p); if (q.use && !p.staff) p.until = 9 + rnd() * 16;
    if (p.staff) {
      p.load = null
      if (q.use && !q.chore) p.until += 4 + 8*p.hand
    }
    if (q.chore) p.until = 7 + rnd() * 9; if (q.wait) p.until = 40; if (!p.staff && q.place && (!q.meal || q.meal.at === 3)) lay(q, !p.k) }
  // goal: a seat, or a square of floor. From a seat, the way out is the side nearest where they're going
  const walkTo = (p, goal, then) => {
    const n = grid(); if (!n) return false; const seat = typeof goal === 'object', ends = seat ? ways(goal) : [{ k: goal, pts: [] }]; if (!ends.length || ends[0].k < 0) return false
    const to = n.at(ends[0].k), outs = p.at ? ways(p.at) : null; if (outs && !outs.length) return false; const out = outs?.reduce((a, b) => (dist(b.pts[0], to) < dist(a.pts[0], to) ? b : a)), start = out ? out.k : n.near(p.u, p.v), here = n.at(start)
    let best = null; for (const e of ends.length > 2 ? [...ends].sort((a, b) => dist(n.at(a.k), here) + a.pts.length * 0.4 - dist(n.at(b.k), here) - b.pts.length * 0.4).slice(0, 2) : ends) { const L = n.path(start, e.k); if (!L) continue; let d = 0; for (let i = 1; i < L.length; i++) d += dist(L[i], L[i - 1]); if (!best || d < best.d) best = { d, L, e } } if (!best) return false
    const lead = out ? [...out.pts].reverse() : []; p.path = [...lead, ...best.L, ...best.e.pts]; p.i = 0; p.lead = lead.length; p.tail = best.L.length + lead.length; p.then = then; p.dodge = 0; if (out) p.from = out.pts.at(-1); p.to = best.e.pts.at(-1) || null; return true
  }
  const sitDown = (p) => { p.from = p.to; settle(p) }
  const send = (p, L = p.staff ? work() : free(seats)) => { if (p.at && beyond(p.at)) return false; const q = pickFrom(L.filter((o) => (!o.kept || o.kept === p) && !beyond(o)).slice(0, 8), rnd); if (!q || !walkTo(p, q, () => sitDown(p))) return false; take(p, q); return true }
  // somewhere to do something, if there's floor to stand on there
  const usable = (q) => { if (!grid()) return false; if (q.ok === undefined) { const w = ways(q)[0]; q.ok = !!w && w.off < 0.45 } return q.ok }
  // A server carries only a real order or a return. Claim the table
  // while walking so two staff never deliver the same place setting.
  function fetch_(p) {
    if (!grid() || !menu().drink.length || !p.at || !stands.includes(p.at)) return false
    const pending = seats.filter(q => q.meal && (q.meal.at === 1 || q.meal.at === 3)
      && !q.meal.due && !beyond(q) && ways(q).length)
    pending.sort((a,b) => a.meal.at-b.meal.at || a.meal.t-b.meal.t)
    for (const q of pending) {
      const m = q.meal
      // Leave a shoulder's width beside the diner and approach from the
      // nearest free aisle without reordering the seat's navigation paths.
      const approach = ways(q).reduce((best, route) => {
        const [u,v] = nav.at(route.k)
        const score = Math.abs(Math.hypot(u-q.u,v-q.v)-.71) + Math.hypot(u-p.u,v-p.v)*.12
          + (on.some(o => o !== p && o.k > .4 && Math.hypot(o.u-u,o.v-v) < .48) ? 4 : 0)
        return score < best.score ? { k:route.k, score } : best
      },{ score:Infinity })
      if (!walkTo(p,approach.k,() => {
        p.face = Math.atan2(q.u-p.u,p.v-q.v)
        p.until = 1.92
        p.change = 2
        p.handoff = { q, m, time: 0 }
      })) continue
      p.home = p.at
      p.home.kept = p
      take(p,null)
      p.ticket = m
      m.due = true
      p.load = m.at === 1 ? { food:m.food, drink:m.drink } : null
      return true
    }
    return false
  }
  function handoff(p,dt) {
    const task = p.handoff
    task.time += dt
    if (task.time < .89) return
    const { q, m } = task
    if (q.meal === m) {
      const clearing = m.at === 3
      serve(q)
      p.load = clearing ? { plate: !!m.food, drink: m.drink ? 'empty' : null } : null
    }
    m.due = false
    p.ticket = p.handoff = null
    p.next = p.load ? ACT.tray : ACT.rest
  }
  const roam = (p) => { const n = grid(); if (!n || !walkTo(p, pickFrom(n.spots, rnd), () => { p.until = 3 + rnd() * 9 })) return false; take(p, null); return true }
  const leave = (p) => { if (p.ticket) p.ticket.due = false; if (p.home) p.home.kept = null; p.ticket = p.handoff = p.home = null; const n = grid(); p.going = true; if (p.mine?.kept === p) p.mine.kept = null; if (!n || (p.at && beyond(p.at)) || p.swim || !walkTo(p, n.near(...door), () => { p.off = true })) { p.off = true; return } take(p, null) }
  // ---- what next. A step of someone's plan: finds a free place for it and sets off
  const KIND = { sit: (q) => q.pose === 'sit' && !q.styled && !(q.back < -0.9), table: (q) => q.place && !q.place.low && q.pose === 'sit' && !q.styled, bar: (q) => q.h > 0.6 && q.pose === 'sit', soft: (q) => q.rest > 0.1, style: (q) => q.styled, wash: (q) => q.back < -0.9, run: (q) => q.pose === 'run', bike: (q) => q.pose === 'bike', lie: (q) => q.pose === 'lie', recline: (q) => q.pose === 'recline' }
  const matches = (q, s) => (KIND[s] ? !q.stand && KIND[s](q) : q.use === s), some = (s) => (KIND[s] ? seats : uses).filter((q) => matches(q, s))
  const go = (p, s) => {
    if (s === 'mill') return roam(p); if (s === 'back') { const q = p.mine; return !!q && (!q.by || q.by === p) && q !== p.at && walkTo(p, q, () => sitDown(p)) && (take(p, q), true) }
    if (s === 'swim') { if (!swims(p.look.id)) return false; const L = pools.flatMap((b) => (b.guided || []).map((e) => [b, e])).filter(([, e]) => !e.busy); if (!L.length) return false; const [b, e] = pickFrom(L.sort((x, z) => dist(x[1].out, [p.u, p.v]) - dist(z[1].out, [p.u, p.v])).slice(0, 5), rnd), n = grid(); if (!walkTo(p, n.near(...e.out), () => { p.guided = b.guided; b.enter(p, { ...e, out: [p.u, p.v] }) })) return false; take(p, null); return true }
    let L = some(s); if (KIND[s] && !L.length && ['table', 'bar', 'soft'].includes(s)) L = some('sit'); if (!KIND[s]) L = L.filter(usable); let F = L.filter((q) => !q.by && q !== p.last && (!q.kept || q.kept === p)); if (s === 'order' && L.length) { const line = uses.filter((q) => q.wait && !q.by && q.next.by && usable(q)); F = F.filter((q) => !uses.some((w) => w.next === q && w.by)); if (!F.length) F = line.slice(0, 1) }
    if (!F.length || !send(p, F)) return false; p.last = p.seat; if (KIND[s]) { if (p.todo?.includes('back')) { if (p.mine && p.mine !== p.seat && p.mine.kept === p) p.mine.kept = null; p.mine = p.seat; p.seat.kept = p } } return true
  }
  // the next thing on their plan that can be done here. With nothing left they go, or start again if it's a place people linger
  const onward = (p) => { while (p.todo?.length) if (go(p, p.todo.shift())) return true; if (p.at && beyond(p.at)) { stay(p); return true } if (rnd() < 0.45) { p.todo = plan(kind, t0, rnd); if (!p.at || rnd() < 0.5) while (p.todo.length) if (go(p, p.todo.shift())) return true; if (p.at) { stay(p); return true } } leave(p); return true }
  const chore = (p) => { const J = chores(), L = J[pickFrom(CHORES[phase(kind, t0, sky)], rnd)]?.filter((q) => !q.by && (q.use !== 'wipe' || !on.some((o) => o !== p && o.at && !o.staff && Math.hypot(o.at.u - q.u, o.at.v - q.v) < 0.95))); return !!L?.length && send(p, [...L].sort((a, b) => Math.hypot(a.u - p.u, a.v - p.v) - Math.hypot(b.u - p.u, b.v - p.v)).slice(0, 6)) }
  const make = (st, swimmer) => ({ look: outfit(rnd, st && (staff || '#25282b'), swimmer ? 'swim' : kind), staff: st, k: 0, step: rnd() * 6, pace: 0.9 + rnd() * 0.35, go: 0, down: 0, act: 0, amt: 0, change: 0, gaze: 0, dodge: 0, tray: st && TRAY.has(kind) && rnd() < 0.6, a: 0, u: door[0], v: door[1], hand: rnd(), todo: st ? null : plan(kind, t0 ?? 720, rnd) })
  const level = () => busy(kind, t0, sky) * (quiet ? 0.12 : 1), roving = (k) => (k > 0.05 && walk ? Math.ceil(k * ((kit.browse || Math.min(4, seats.length / 14)) + kit.uses.length * 0.32)) : 0), dips = (k) => Math.round(k * pools.reduce((a, p) => a + p.many, 0))
  const goals = () => {
    const k = level(), f = phase(kind, t0, sky)
    const crew = k > 0.02 ? stands.length * Math.min(1, 0.35 + k * 0.65) : walk && !quiet && (f === 'open' || f === 'close') ? Math.min(3, stands.length) : 0
    // Keep small groups together at quiet times. A large dining hall needs fewer tables
    // occupied in proportion than a six-seat counter to feel equally busy on camera.
    const cover = density * Math.min(1, Math.sqrt(58 / Math.max(1, seats.length))) ** (1 - density)
    const guests = Math.round(seats.length * .78 * k * cover)
    const staff = Math.ceil(crew * Math.sqrt(density))
    return [guests, appointments ? Math.min(staff, guests + 1) : staff, roving(k * cover), dips(k * density)]
  }
  const add = (st) => {
    const p = make(st, !st && !walk && pools.length), n = grid()
    on.push(p)
    if (!st && pools.length && !n) { pickFrom(pools, rnd).drop(p); return p }
    // A generated lobby can have a chair across the nominal entrance.
    // Start from the doorway's first walkable square.
    if (n && n.room(p.u,p.v) < .2) [p.u,p.v] = n.at(n.door)
    const o = pickFrom((st ? work() : free(seats)).slice(0,8), rnd)
    if (o && beyond(o)) {
      take(p,o)
      settle(p)
      p.a = o.r
      p.hip = o.h+.1
      p.down = o.stand || o.pose === 'run' ? 0 : 1
    } else if (!(st ? send(p) : p.todo.some((s,i) => {
      if (!go(p,s)) return false
      p.todo.splice(0,i+1)
      return true
    }) || send(p)) && !roam(p)) p.off = true
    return p
  }
  // someone caught mid-stroll: part-way along, already facing where they're going and at full pace
  const strolling = (p) => { const L = p.path; if (!L?.length || L.length < 2) return; p.i = Math.min(L.length - 1, 1 + Math.floor(rnd() * Math.max(1, p.tail - 1))); const a = L[p.i - 1], b = L[p.i]; p.u = a[0]; p.v = a[1]; p.a = Math.atan2(b[0] - p.u, -(b[1] - p.v)); p.go = p.pace; p.act = p.next = p.tray ? ACT.tray : ACT.rest; p.amt = 1; p.at = null }
  // A place as you'd find it: everyone is put where they belong first, part-way through their plan, with nothing easing into place
  const fill = () => {
    for (const q of trainers) { q.by = null; workout(q,0,0,move) }
    on = []; for (const q of [...seats, ...stands, ...uses, ...Object.values(jobs || {}).flat()]) q.by = q.meal = q.kept = q.held = null; const [n, m, r, w] = goals(), g = grid(), f = phase(kind, t0, sky)
    const seat = (p, q) => { on.push(p); take(p, q); settle(p); p.k = 1; p.change = 4 + rnd() * 14; p.until = Math.max(5 + rnd() * 6, p.until * rnd()); if (!p.staff) { for (let i = 0; i < 6; i++) { const L = plan(kind, t0, rnd), j = L.findIndex((s) => matches(q, s)); if (j >= 0) { p.todo = L.slice(j + 1); break } } if (p.todo.includes('back')) { p.mine = q; q.kept = p } } }
    for (const q of seats.slice(0, n)) seat(make(false), q); const crew = stations(stands, m); for (const q of crew) { const J = f === 'open' || f === 'close' ? chores()[pickFrom(CHORES[f], rnd)]?.filter((o) => !o.by) : null; seat(make(true), J?.length ? pickFrom(J, rnd) : q) }
    for (let i = 0; g && i < r; i++) { const p = make(false); [p.u, p.v] = g.at(pickFrom(g.spots, rnd)); p.k = 1; const u = i % 4 ? pickFrom(uses.filter((q) => !q.by && !q.wait && usable(q)), rnd) : null; if (u) seat(p, u); else { on.push(p); if (roam(p)) strolling(p) } }
    for (let i = 0; i < w; i++) { const p = make(false, true), b = pickFrom(pools, rnd); p.k = 1; p.act = p.next = 0; p.amt = 1; p.guided = b.guided?.length ? b.guided : null; b.drop(p, on); on.push(p) }
    // Assign all hips before posing the first stylist.
    for (const p of on) if (p.at) p.down = p.at.stand || p.at.pose === 'run' ? 0 : 1
    for (const p of on) if (p.at) {
      p.a = p.at.r
      p.hip = p.at.h+.1
      if (p.at.pose === 'lie' && p.at.station) p.cover = 1
      p.act = choose(p)
      p.amt = 1
      p.next = undefined
    }
    // Pick conversation partners after every person has an action. Start
    // mid-conversation instead of turning all heads on the first frame.
    for (const p of on) if (p.at) attend(p,0,true)
  }
  // One step along the way. Everyone keeps to their side when someone's coming and slows behind someone in front
  const pace = (p, dt) => {
    const L = p.path, n = nav, last = p.i >= L.length - 1, goal = L[p.i]; if (!goal) { const f = p.then; p.path = null; f?.(); return }
    const x = goal[0] - p.u, z = goal[1] - p.v, d = Math.hypot(x, z) || 1e-6, dx = x / d, dz = z / d, close = p.i >= p.tail || p.i < p.lead, turn = near(p.a, Math.atan2(x, -z)); if (me.keep && !p.hid && !me.keep(p.u, p.v) && me.keep(p.u + dx * 0.5, p.v + dz * 0.5)) { p.go = 0; return }  // filming: nobody crosses in front of the lens
    let slow = close ? 0.62 : 1, push = 0
    if (!close && !(last && d < 0.7)) for (const o of on) { if (o === p || o.k < 0.4 || o.swim || (o.at && !o.at.stand)) continue; const a = o.u - p.u, b = o.v - p.v, e = Math.hypot(a, b); if (e > 1.35 || e < 1e-3) continue; const f = a * dx + b * dz, s = dx * b - dz * a; if (f < -0.15 || Math.abs(s) > 0.55) continue; const meets = o.path && Math.sin(o.a) * dx - Math.cos(o.a) * dz < -0.3; push += (Math.abs(s) < 0.06 || meets ? -1 : s > 0 ? -1 : 1) * (0.6 - Math.abs(s)) * (1.35 - e); if (f > 0 && f < 0.75 && Math.abs(s) < 0.32) slow = Math.min(slow, meets ? 0.6 : 0.25) }
    p.wait = slow < 0.3 ? (p.wait || 0) + dt : Math.max(0, (p.wait || 0) - dt); if (p.wait > 2.5) slow = 0.7; p.dodge += (Math.max(-1, Math.min(1, push * 2)) - p.dodge) * Math.min(1, dt * 5)
    const want = p.pace * slow * Math.max(0.1, Math.cos(Math.min(1.47, Math.abs(turn)))) * (last ? Math.min(1, 0.25 + d * 0.9) : 1); p.go += Math.max(-3.4 * dt, Math.min(1.8 * dt, want - p.go)); const g = p.go * dt; p.a += Math.max(-5 * dt, Math.min(5 * dt, turn))
    // A clear place for the next footfall can still lead straight through
    // a chair further along the aisle. Keep sight of the next waypoint
    // when rounding a corner or stepping to the side to let someone pass.
    const aisle = p.i >= p.lead && p.i+1 < p.tail
    if (d < g + (last ? (p.going ? .4 : .03) : close ? .07 : .13)
        && (!aisle || d <= g || n.clear([p.u,p.v],L[p.i+1],.13))) {
      p.i++
      if (last) { const f=p.then; p.path=null; f?.() }
      return
    }
    p.u += dx*g
    p.v += dz*g
    let side = 0
    if (!close && Math.abs(p.dodge) > .02) {
      const k = p.dodge * dt * .75, u = p.u-dz*k, v = p.v+dx*k
      if (n.room(u,v) > .2 && n.clear([u,v],goal,.13)) {
        p.u = u
        p.v = v
        side = k
      }
    }
    p.step += stepBy(Math.hypot(g,side),p.go,p.look.size)
  }
  // chairs are tucked in when nobody's there, pulled out for someone to sit down or get up, and drawn in once they have
  const slide = (q, dt) => { const p = q.held?.at === q ? q.held : q.by, by = p && Math.hypot(p.u - q.u, p.v - q.v) < 1.15, up = !!p && (p.path ? by || p.down > 0.02 : p.down < 0.98), w = up ? 1 : p && !p.path ? 0 : -0.45; if (q.pull === undefined) q.pull = w; else if (Math.abs(w - q.pull) < 1e-3 && q.was === q.pull) return; else q.pull += Math.max(-dt * 1.6, Math.min(dt * 2.6, w - q.pull)); if (q.was === q.pull) return; q.was = q.pull; move(q.chair, q.pull * 0.3, q.pull > 0 ? 0.35 * q.pull * (1 - (p ? ease(p.down) : 0)) : 0) }
  // what's on the table in front of someone: x to their left, z ahead
  const put = (people, name, q, x, z, dy, spin, sx = 1, sy = sx) => { const a = q.u + Math.cos(q.r) * x + Math.sin(q.r) * z, b = q.v + Math.sin(q.r) * x - Math.cos(q.r) * z, [X, Z] = out([a, b]); people.ware.put(name, M.compose(P.set(X, y + q.y + q.place.y + dy, -Z), Q.setFromAxisAngle(UP, q.r + turn + spin), S.set(sx, sy, sx))) }
  const served = (people, q) => {
    const m = q.meal, z = q.place.d, p = q.held?.at === q ? q.held : null; { const [X, Z] = out([q.u, q.v]), f = people.away(X, y + q.y + 0.8, -Z, 0.6); if (!f || f > 34) return } const g = ease(m.grow)
    if (m.at === 0) { if (!p || p.act !== ACT.menu || p.amt < 0.4) put(people, 'menu', q, 0, z, 0.001, Math.PI); return } if (m.at < 2) return
    if (m.food) { put(people, 'plate', q, 0, z, 0, 0, g); const k = m.left; if (k > 0.04) put(people, m.food, q, 0, z, 0.0105, q.u * 7, g * (0.45 + 0.55 * k), g * (0.55 + 0.45 * k)) }
    if (m.drink && !(p && p.act === ACT.drink && p.amt >= 0.4)) put(people, m.at === 3 && ['red', 'white', 'spritz', 'martini'].includes(m.drink) ? 'empty' : m.drink, q, m.food ? -0.2 : -0.12, z + (m.food ? 0.05 : 0), 0, 2, g)
  }
  const me = {
    out, back, seats, uses, stands, pools, y, turn, get show() { return show }, set show(v) { const was = show; show = v || always; if (show && !was && t0 != null) fill() }, get list() { return on }, get size() { return on.length }, get nav() { return grid() }, get phase() { return phase(kind, t0, sky) },
    clock(t, w, q) {
      // Use the local time selected on the schedule, including scrubbing.
      if (kit.hands && t !== t0) for (const { p,period } of kit.hands) {
        p.roll = -(t % period) * Math.PI * 2 / period
        move(p)
      }
      const jump = t0 == null || Math.abs(t - t0) > 25 || q !== quiet; t0 = t; sky = w; quiet = q; if (jump && show) fill() },
    // For a filmed action, use one of the normal crew at a real workstation.
    // Set the mark on the cut, before the lens decides who is in the way.
    direct(task, seconds) {
      const q = stands.find(o => o.use === task)
      if (!q) return
      const crew = on.filter(p => p.staff && !p.going && !p.off)
      const p = q.by || crew.find(p => p.at?.stand) || crew.find(p => !p.load) || crew[0]
      if (!p) return
      if (p.ticket) p.ticket.due = false
      if (p.home) p.home.kept = null
      p.ticket = p.handoff = p.home = null
      take(p, q)
      Object.assign(p, { u:q.u, v:q.v, a:q.r, at:q, from:[q.u,q.v], go:0, down:0,
        k:1, gaze:0, act:ACT.use, amt:1, next:ACT.use, change:seconds+.2, until:seconds+.2,
        load:null, path:null, then:null, cue:0 })
    },
    // someone walks in from a point outside; f runs if they're later called back
    visit(x, z) { if (!show || !grid() || (density < 1 && rnd() >= density)) return null; const p = make(false); [p.u, p.v] = back(x, z); p.from_ = [p.u, p.v]; p.guest = true; on.push(p); return (p.todo.length && go(p, p.todo.shift())) || send(p) || roam(p) ? p : (on.pop(), null) },
    recall(p, f) { if (!on.includes(p) || p.off || p.swim) return false; p.going = true; const ok = walkTo(p, nav.near(...p.from_), () => { p.off = true; f() }); if (ok) take(p, null); else p.going = false; return ok },
    step(dt) {
      if (!show || t0 == null) return; const [n, m, r, w] = goals(), all = n + r + w, guests = on.filter((p) => !p.staff && !p.going && !p.guest).length, crew = on.filter((p) => p.staff && !p.going).length
      if (grid() || pools.length) { if (guests < all && rnd() < dt * 0.5) add(false); if (guests > all + 1 && rnd() < dt * 0.5) { const p = pickFrom(on.filter((q) => !q.staff && !q.going && !q.guest && (q.at || (q.swim && !q.guided)) && !q.path), rnd); if (p) leave(p) } if (crew < m && rnd() < dt * 0.4) add(true); if (crew > m && rnd() < dt * 0.3) { const p = on.find((q) => q.staff && !q.going); if (p) leave(p) } } else if (Math.abs(guests - all) > 1 || crew !== m) fill()
      for (const q of seats) { if (q.meal) dine(q, q.held?.at === q && !q.held.off ? q.held : null, dt); if (q.chair) slide(q, dt) }
      for (const d of doors) { let o = 0; for (const p of on) if (p.go > 0.1 && Math.abs(p.u - d.u) < 1.5 && Math.abs(p.v - d.v) < 1.5) o = Math.max(o, 1 - Math.max(0, Math.hypot(p.u - d.u, p.v - d.v) - 0.9) / 0.6); const n = d.open + Math.max(-dt * 0.9, Math.min(dt * 2.4, Math.min(1, o) - d.open)); if (Math.abs(n - d.open) > 1e-4) { d.open = n; move(d.prop, 0, d.way * 1.45 * ease(n)) } }
      for (const q of uses) if (q.rail && (q.by || q.stir > 0.01)) { q.stir = Math.max(0, Math.min(1, (q.stir || 0) + (q.by && !q.by.path && q.by.act === ACT.use ? dt * 2 : -dt))); q.t = (q.t || 0) + dt; const x = 0.32 * Math.sin((q.t / 8) * 6.283); q.rail.forEach((h, i) => { const d = (i - (q.rail.length - 1) / 2) * 0.094 - x; if (Math.abs(d) < 0.35 || h.off) { const w = Math.exp(-((d / 0.13) ** 2)); h.off = w > 0.02; move(h, 0, q.stir * w * 0.5 * Math.sin(q.t * 5 + i)) } }) }
      for (const q of trainers) q.rate = 0
      on = on.filter((p) => {
        p.k = Math.min(1, Math.max(0, p.k + dt * (p.off ? -2 : 2))); if (p.off && !p.k) { take(p, null); if (p.mine?.kept === p) p.mine.kept = null; return false } if (p.off) return true
        if (p.cue != null) p.cue = p.path || p.change < 0 ? null : p.cue + dt
        if (p.handoff) handoff(p,dt)
        // hands: finish one thing before starting another
        if (p.swim) { p.act = p.next = 0; p.amt = 1; if (!p.swim.pool.move(p, dt, on)) { p.until = 1.5; p.go = 0 } return true }
        if (p.seat?.client && !p.path) {
          const client = seatedClient(p.seat)
          const ready = client && Math.abs(near(p.a,p.seat.r)) < .16
          p.next = ready ? ACT.use : ACT.rest
          p.change = 1
          if (client) p.seat.rise = ((client.look?.size || 1)-1) * .65
          if (ready && client.until > 1.5) p.until = Math.max(p.until,1.5)
          if (!p.seat.client.by) p.until = Math.min(p.until,1.12)
        }
        const q = p.path ? null : p.seat, still = q || p.go < .05
        const plan = p.path ? (p.load ? ACT.tray : ACT.rest) : p.act
        if (p.path) p.next = plan
        else if ((p.change -= dt) < 0) {
          p.next = still ? choose(p) : ACT.rest
          p.change = 6 + rnd()*16
        }
        // Racking the bar takes time, even if the next path is ready.
        const use = p.act === ACT.use && p.at?.use
        const speed = toolRate(use)
        if (p.next !== undefined && p.next !== p.act) {
          p.amt -= dt*(speed || (p.act === ACT.drink ? .92 : 1.27))
          if (p.amt <= 0) { p.amt = 0; p.act = p.next }
        } else p.amt = Math.min(1,p.amt + dt*(speed || (p.act === ACT.drink ? .87 : 1.26)))
        attend(p,dt)
        if (p.at?.pose === 'run' && p.act === ACT.run) {
          const speed = (2.52+.196*Math.sin(p.look.beat*4.85))*ease(p.amt)
          p.at.rate = speed
          p.step += Math.PI*2*speed*dt/runningStride(speed,p.look.size)
        }
        if (p.at?.gear && p.act === ACT.bike) {
          // The pedals stop where the last rider left them. Preserve that
          // phase while the next cyclist climbs into the saddle.
          const rpm = 71+9*Math.sin(p.look.beat*2.79)+3.5*Math.sin(t0*.83+p.look.beat)
          p.at.rate = rpm*ease(p.amt)*ease(p.down)
          cycle(p.at,(p.at.phase || 0)+dt*p.at.rate*Math.PI/30,move)
        }
        // turn round first, then sit; stand up fully before walking off
        const chair = q && !q.stand && q.pose !== 'run', ready = chair && Math.abs(near(p.a, q.r)) < 0.35 && (!q.chair || q.pull > 0.8 || p.down > 0)
        const lying = TAIL.has((q || p.at)?.pose)
        const rate = chair ? (ready ? (lying ? .412 : 1.15) : 0) : lying ? -.443 : -1.35
        p.down = Math.max(0, Math.min(1, p.down + dt*rate))
        if ((q?.station && q.pose === 'lie') || p.cover) {
          const resting = q && p.down === 1 && p.until > 1.24
          p.cover = Math.max(0,Math.min(1,(p.cover || 0)+dt*(resting ? .96 : -1.15)))
        }
        if (p.path) {
          // Release the current tool and unwind the elbow before stepping
          // away from the bench. Otherwise the hand teleports to the hips.
          if (p.down > .01 || (p.at && p.amt > .008 && p.act !== plan)) return true; if (p.at) { if (p.from) [p.u, p.v] = p.from; p.at = null; p.down = 0 } pace(p, dt); return true }
        p.go = Math.max(0, p.go - dt * 2.5); if (!p.seat && p.face != null) p.a += Math.max(-3.2 * dt, Math.min(3.2 * dt, near(p.a, p.face))); if (p.seat) p.a += Math.max(-3.2 * dt, Math.min(3.2 * dt, near(p.a, p.seat.r)));
        if (p.seat?.wait && !p.seat.next.by && !p.going && send(p, [p.seat.next])) return true  // the queue moves up
        if ((p.until -= dt) > 0) return true; p.face = null
        if (appointments && p.staff && p.at?.client && !p.at.client.by) {
          if (!send(p) && !chore(p)) p.until = 2
          return true
        }
        if (p.staff && p.home) {
          const home = p.home
          if ((!home.by && send(p,[home])) || send(p)) { home.kept = null; p.home = null }
          else p.until = 1.5
          return true
        }
        if (p.staff) { const f = phase(kind, t0, sky); if (p.at && beyond(p.at)) stay(p); else if (f === 'open' || f === 'close' || f === 'shut') chore(p) || stay(p); else if ((p.tray || !on.some(o => o.tray && o.at && !o.off)) && rnd() < 0.85 && fetch_(p)) return true; else if (rnd() < (f === 'quiet' ? 0.5 : 0.14) && chore(p)) return true; else if (p.at?.use && rnd() < .52) stay(p); else if (rnd() < .93) send(p) || stay(p); else roam(p) || stay(p) } else if (grid()) onward(p); else stay(p)
        return true
      })
      for (const q of trainers) workout(q,q.rate,dt,move)
    },
    draw(people, cast, cut = 99, ripple) {
      if (!show) return; for (const q of seats) if (q.meal && q.y + q.place.y < cut) served(people, q); const g = nav; for (const p of on) {
        if (p.hid) continue; const sz = p.look.size; if (p.swim) { const s = p.swim, lv = s.pool.y, h = (g ? g.height(p.u, p.v) : floor), Y = h + (lv - 1.17 * sz - h) * s.dip, [x, z] = out([p.u, p.v]); if (lv > cut) continue; people.draw(p, x, y + Y, -z, p.a + turn, { k: p.k, swim: { lie: s.lie, dip: s.dip, y: y + lv, mode: s.mode, style: s.style, cycles: s.cycles, turn: s.turn }, look: p.gaze }); ripple?.(x, y + lv + 0.012, -z, p.k * s.dip, s.lie > 0.5 ? 1 : 0.5, p.look.beat); continue }
        const q = p.at || (p.path ? null : p.seat), m = q?.meal
        const bed = TAIL.has(q?.pose) && p.down > 0 ? recline(q,p.down,p.from) : null
        const e = bed ? bed.sit : p.down * p.down * (3 - 2 * p.down)
        const sat = q && !q.stand && p.from ? (bed ? bed.shift : 1-e) : 0
        const U = q ? q.u + (sat ? (p.from[0] - q.u) * sat : 0) : p.u, V = q ? q.v + (sat ? (p.from[1] - q.v) * sat : 0) : p.v
        const b = q?.chair && p.down > 0 ? (q.pull || 0) * 0.3 * ease(Math.min(1, p.down * 1.6)) : 0, [x, z] = out([U - Math.sin(p.a) * b, V + Math.cos(p.a) * b]), lift = !g ? q?.y ?? floor : !q ? g.support(U,V)
          : q.stand || e === 1 || Math.abs(g.height(U,V)-q.y) > .45 ? q.y : q.y*e + g.support(U,V)*(1-e); if (lift > cut) continue; const a = p.a + turn
        if (bed) {
          people.draw(p,x,y+lift,-z,a+bed.swivel,{
            bed, tilt:bed.tilt, k:p.k, act:ACT.lie, amt:1, look:p.gaze, back:bed.flat*bed.back,
            sit:bed.sit*(1-bed.flat), hip:q.h+.084, step:p.step, walk:Math.min(1,p.go/.45)*(1-bed.sit),
          })
          continue
        }
        const run = q?.pose === 'run'
        const belt = run && p.act === ACT.run ? ease(p.amt) : 0
        const walking = Math.max(belt, Math.min(1,p.go/.45))
        if (q && !run) p.hip = q.h + .1
        const sin = Math.sin(p.a), cos = Math.cos(p.a)
        const ground = !g || run ? null : (du, dv) => {
          const x = U + du*cos + (dv-b)*sin, v = V + du*sin - (dv-b)*cos
          const floor = g.height(x,v)
          const extra = walking > 0 ? g.stepClearance(x,v)-floor : 0
          const delta = floor + (extra < .45 ? extra*walking : 0) - lift
          return Math.abs(delta) <= .45 ? delta : 0
        }
        people.draw(p, x, y + lift + (run && !g ? q.h : 0), -z, a, { ground, step:p.step, pedals:q?.phase ?? 0, stride: belt ? runningStride(q.rate || 0,sz) : strideAt(p.go,sz), walk: walking, sit: e, hip: p.hip || 0.56, front: q?.front, rest: q?.rest, act: p.act, amt: p.amt, look: p.gaze, k: p.k, table: !!q?.place && !q.place.low || (!menu().drink.length && TABLES.has(kind)), back: (q?.back || 0) * e, use: q?.use ? q : null, place: q?.place || null, food: m?.at === 2 ? m.food : null, drink: m?.drink || (menu().drink.length ? 'flat_white' : 'paper_cup'), load: p.load }); if (!q || q.stand) cast(x, y + lift + 0.02, -z, p.k)
      }
    },
  }; return me
}
