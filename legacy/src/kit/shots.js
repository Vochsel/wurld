// The cinematic camera: still frames and slow moves chosen to suit where you're looking, one crossfading into the next.
// Each shot is { len: seconds, at(k) -> [eye, looking at] } with k from 0 to 1. Positions are in scene directions: x east, y up, z south.
import * as THREE from 'three'
import { approachPath, turnAtCloud } from './film/orbit.js'
import { along } from './life/roads.js'

const V3 = (x, y, z) => new THREE.Vector3(x, y, z), mix = (a, b, k) => a + (b - a) * k, soft = (k) => k * k * (3 - 2 * k) * 0.35 + k * 0.65
const polar = (to, d, up, a) => V3(to.x + d * Math.cos(up) * Math.sin(a), to.y + d * Math.sin(up), to.z + d * Math.cos(up) * Math.cos(a)), pickOf = (L) => L[Math.floor(Math.random() * L.length)], way = () => (Math.random() < 0.5 ? -1 : 1)


// The camera sets its own pace: mostly held frames and slow drifts. Out in the open it now and then travels a little; in a small room it hardly moves.
const REEL = {
  out: ['push', 'frame', 'truck', 'person', 'wide', 'frame', 'pan', 'person', 'travel', 'frame', 'rise'],
  room: ['push', 'frame', 'person', 'pan', 'frame', 'truck', 'person', 'frame', 'rise'],
  small: ['frame', 'person', 'pan', 'frame', 'push', 'person'],
}
const order = (k, make) => Object.assign(REEL[k].map((x) => () => make(x)), { make })

// see(eye, to): no building and no tree between them. open(eye, to): no tree anywhere near the middle of the picture. free(eye): not inside a building, a tree or the ground
export function outside({ aim, dist, angle, tall, girth, see, open, free, legs, cars, ground, faces }) {
  const mid = V3(aim.x, aim.y, aim.z), turns = Array.from({ length: 36 }, (_, i) => (i / 36) * 2 * Math.PI), d = Math.max(26, dist), ok = (e, to) => free(e) && see(e, to) && open(e, to)
  // where the camera could stand: every bearing, near and far, low and high, that has a clean view. Tried a few at a time, lower ones first
  const stand = (seen, lows = [0.14, 0.22, 0.34, 0.5, 0.75]) => { const L = []; for (const u of lows) { for (const a of turns) for (const z of [0.6, 0.78, 0.98]) { const e = polar(mid, d * z, u, a); if (seen(e, u, a, d * z)) L.push([a, u, d * z, see(e, polar(V3(mid.x, ground(mid.x, -mid.z) + 3, mid.z), d * z * 0.5, 0, a))]) } if (L.filter((p) => p[3]).length > 5) break } const bare = L.filter((p) => p[3]), M = bare.length ? bare : L, facing = [0.4, -0.2, -2].map((k) => M.filter(([a]) => Math.cos(a - angle) > k)).find((l) => l.length > 2); return pickOf(facing || M) }  // best from the front, with nothing across the foreground either
  const side = (e, to) => V3(to.z - e.z, 0, e.x - to.x).normalize()
  const frame = (len, move) => { const p = stand((e) => ok(e, mid) && (!move || [0.5, 1].every((k) => { const [f, to] = move(e, k); return ok(f, to) }))); if (!p) return null; const e = polar(mid, p[2], p[1], p[0]); return { len, at: (k) => (move ? move(e, soft(k)) : [e, mid]) } }
  const make = (kind) => {
    const q = way()
    if (kind === 'frame') return frame(9)
    if (kind === 'push') return frame(13, (e, k) => [e.clone().lerp(mid, 0.1 * k), mid])
    if (kind === 'pan') return frame(12, (e, k) => [e, mid.clone().addScaledVector(side(e, mid), q * mix(-0.09, 0.09, k) * e.distanceTo(mid))])
    if (kind === 'truck') return frame(13, (e, k) => { const s = side(e, mid).multiplyScalar(q * mix(-0.04, 0.04, k) * e.distanceTo(mid)); return [e.clone().add(s), mid.clone().addScaledVector(s, 0.6)] })
    if (kind === 'rise') return frame(12, (e, k) => [e.clone().add(V3(0, 0.07 * k * d, 0)), mid])
    // the zone's own side of the building
    if (kind === 'person') { const f = pickOf(faces); if (!f) return make('truck'); const D = Math.max(20, Math.min(dist * 0.42, 46)), z = 0.07; for (const u of [0.16, 0.3, 0.45, 0.62]) for (const t of [0, 0.3, -0.3, 0.6, -0.6]) if ([-z, z].every((g) => ok(polar(f.at, D, u, f.a + t + g), f.at))) return { len: 11, at: (k) => [polar(f.at, D, u, f.a + t + q * mix(-z, z, soft(k))), f.at] }; return null }
    // the whole place from higher up
    if (kind === 'wide') { const p = stand((e) => free(e) && see(e, mid), [0.62, 0.8, 1]); if (!p) return null; const z = 0.08; return { len: 11, at: (k) => [polar(mid, p[2] * 1.15, p[1], p[0] + q * mix(-z, z, soft(k))), mid] } }
    return pickOf([glide, ride, sweep])()
  }
  const sweep = () => { const p = stand((e, u, a, D) => [0, 0.2, 0.4].every((t) => ok(polar(mid, D, u, a + q0 * t), mid))); return p && { len: 13, at: (k) => [polar(mid, p[2], p[1], p[0] + q0 * 0.4 * soft(k)), mid] } }, q0 = way()
  // along a street towards the venue, a few metres up
  const glide = () => {
    const L = []; for (const l of legs) for (let s = 0; s + 26 < l.len; s += 12) { const p = along(l, s), q = along(l, s + 26), a = Math.hypot(p[0] - mid.x, p[1] + mid.z), e = Math.hypot(q[0] - mid.x, q[1] + mid.z); if (a < girth + 24 || a > Math.max(130, tall * 3, girth * 4) || a - e < 9 || e < girth + 16) continue; L.push([l, s, a]) } if (!L.length) return null
    for (let i = 0; i < 14; i++) { const [l, s, a] = pickOf(L), y = Math.min(16, 3.4 + (a - girth) * 0.05), eye = (k) => { const p = along(l, s + 26 * k); return V3(p[0], ground(p[0], p[1]) + mix(y + 2, y, k), -p[1]) }; if (![0, 0.25, 0.5, 0.75, 1].every((k) => ok(eye(k), mid))) continue; const path = new THREE.CatmullRomCurve3(Array.from({ length: 9 }, (_, j) => eye(j / 8))); return { len: 13, at: (k) => [path.getPoint(k), mid] } } return null
  }
  // behind a car for a while
  const ride = () => { const L = cars().filter((c) => c.mode === 'drive' && c.k > 0.95 && c.v > 3 && Math.hypot(c.R[0] - mid.x, c.R[1] + mid.z) < 190 && Math.hypot(c.R[0] - mid.x, c.R[1] + mid.z) > 20); if (!L.length) return null; const c = pickOf(L), g = ground(c.R[0], c.R[1]), h = [...c.h]; let eye = V3(c.R[0] - h[0] * 11, g + 4.6, -(c.R[1] - h[1] * 11)), to = V3(c.R[0] + h[0] * 9, g + 1, -(c.R[1] + h[1] * 9)); if (!free(eye) || !open(eye, to)) return null; const want = V3(0, 0, 0); return { len: 9, fov: 40, focus: 12, at(k, dt) { const y = ground(c.R[0], c.R[1]); h[0] += (c.h[0] - h[0]) * Math.min(1, dt * 1.4); h[1] += (c.h[1] - h[1]) * Math.min(1, dt * 1.4); const l = Math.hypot(h[0], h[1]) || 1; want.set(c.R[0] - (h[0] / l) * 11, y + 4.6, -(c.R[1] - (h[1] / l) * 11)); eye.lerp(want, Math.min(1, dt * 3)); want.set(c.R[0] + c.h[0] * 9, y + 1, -(c.R[1] + c.h[1] * 9)); to.lerp(want, Math.min(1, dt * 3)); return [eye.clone(), to.clone()] }, over: () => c.k < 0.6 || c.mode !== 'drive' || !free(eye) || !open(eye, to) } }
  return order('out', make)
}

// In a room with its walls and ceiling whole: the camera stands on the floor among the furniture, where a person could.
// rect: [u0, v0, u1, v1] in the room's own directions; put(u, v, y) turns those into the scene; solids: [u, v, turned, wide, deep, bottom, top]; within(u, v): inside the room; people(): who's sitting there; folk(): everyone
export function inside({ rect: [u0, v0, u1, v1], floor, solids, put, back, within = () => true, folk, people, kit }) {
  const small = Math.min(u1-u0,v1-v0)<6
  // A long line of sight can end in an empty wall. Score staffed points
  // and tables inside the middle of the frame as well as free distance.
  // One point per station keeps a wall of tiny bottles from dominating.
  const subjects = []
  if (kit) {
    for (const p of kit.stands) if (p.use && Math.abs(p.y-floor)<.55)
      subjects.push([p.u,p.v,p.use==='till' ? .86 : 1])
    for (const p of kit.tops) if (p.y-floor>.37 && p.y-floor<1.3)
      subjects.push([p.u,p.v,.53])
    for (const p of kit.props) if (p.y-floor<1.49 && p.y>=floor-.06 &&
      /^(espresso|taps|massage|dial|treadmill|salon_chair|barbell|till|drape)$/.test(p.name))
      subjects.push([p.u,p.v,.72])
  }
  const content = (u,v,a,rays) => {
    const c=Math.cos(a), s=Math.sin(a)
    let points=0
    for (const [x,z,relevance] of subjects) {
      const dx=x-u, dz=z-v
      const front=dx*c+dz*s, side=dz*c-dx*s
      if (front<1.04 || Math.abs(side)>front*.73) continue
      const i = Math.max(0,Math.min(4,2+Math.round(4.72*side/front)))
      if (front>rays[i]+.32) continue
      points += relevance*(1-Math.abs(side)/front)*Math.min(1,front/2.6)
    }
    return Math.min(3.5,points)*(small ? 2.23 : .651)
  }
  const boxes = solids.filter((q) => q[6] > floor + 0.5).map(([u, v, r, w, d, a, b]) => [u, v, Math.cos(r), Math.sin(r), w / 2, d / 2, a, b])
  const clear = (u, v, y, pad = 0.42) => u > u0 + 0.5 && u < u1 - 0.5 && v > v0 + 0.5 && v < v1 - 0.5 && within(u, v) && !boxes.some(([a, b, c, s, w, d, lo, hi]) => { if (y < lo - 0.2 || y > hi + 0.28) return false; const x = u - a, z = v - b; return Math.abs(x * c + z * s) < w + pad && Math.abs(-x * s + z * c) < d + pad })
  // how far you can see from there before something's in the way
  const reach = (u, v, y, a, fall = 0.05, most = 16) => {
    const x = Math.cos(a), z = Math.sin(a); let t = most; if (x) t = Math.min(t, ((x > 0 ? u1 : u0) - u) / x); if (z) t = Math.min(t, ((z > 0 ? v1 : v0) - v) / z)
    for (const [p, q, c, s, w, d, lo, hi] of boxes) { const ox = (u - p) * c + (v - q) * s, oz = -(u - p) * s + (v - q) * c, dx = x * c + z * s, dz = -x * s + z * c; let n = 0, f = t; for (const [o, e, h] of [[ox, dx, w], [oz, dz, d]]) { if (Math.abs(e) < 1e-6) { if (Math.abs(o) > h) f = -1; continue } const i = (-h - o) / e, j = (h - o) / e; n = Math.max(n, Math.min(i, j)); f = Math.min(f, Math.max(i, j)) } if (n < f && y - fall * n < hi && y - fall * n > lo) t = n }
    return t
  }
  // the best places to stand, each looking down the longest open view
  const spots = []; const stepU = Math.max(0.7, (u1 - u0) / 14), stepV = Math.max(0.7, (v1 - v0) / 12)
  for (let u = u0 + 0.6; u < u1 - 0.5; u += stepU) for (let v = v0 + 0.6; v < v1 - 0.5; v += stepV) for (const h of [1.3, 1.75, 2.1]) {
    const y = floor + h; if (!clear(u, v, y)) continue; let best = null
    for (let i=0;i<16;i++) {
      const a = i*Math.PI/8, R = [-.42,-.2,0,.2,.42].map(t=>reach(u,v,y,a+t))
      if (Math.min(...R)<1.7) continue
      const depth = R.reduce((p,q)=>p+Math.min(q,12),0)/5
      const k = depth + content(u,v,a,R) - Math.abs(h-1.64)*.352
      if (!best || k>best.k) best = {u,v,y,a,k,far:R[2]}
    }
    if (best) spots.push(best) }
  spots.sort((p, q) => q.k - p.k); const good = []; for (const p of spots) { if (good.length > 15) break; if (!good.some((q) => Math.hypot(p.u - q.u, p.v - q.v) < 1.3 && Math.cos(p.a - q.a) > 0.7)) good.push(p) }
  let turn = Math.floor(Math.random() * 3)
  const look = (p, a = p.a, du = 0, dv = 0, dy = 0) => { const D = Math.max(2.4, p.far * 0.62); return [put(p.u + du, p.v + dv, p.y + dy), put(p.u + du + Math.cos(a) * D, p.v + dv + Math.sin(a) * D, Math.max(floor + 0.95, p.y - 0.13 * D) + dy)] }
  // nobody's head fills the frame: no one within arm's reach, or a step further when they're in front of the camera
  const roomy = (p, m) => !folk().some((f) => { const [u, v] = back(f), x = u - p.u, z = v - p.v, d = Math.hypot(x, z); return d < 0.8 || (d < m && (x * Math.cos(p.a) + z * Math.sin(p.a)) / d > 0.45) })
  const view = (len, fits, at) => { for (let i = 0; i < good.length * 3; i++) { const p = good[(turn + i) % good.length], pass = Math.floor(i / good.length); if (!fits(p) || (pass < 2 && !roomy(p, pass ? 1.8 : 2.8))) continue; turn = (turn + i + 1) % good.length; return { len, fov: 50, focus: Math.max(3, p.far * 0.7), at: (k) => at(p, soft(k)) } } return null }
  const make = (kind) => {
    const q = way(), along_ = (p, m) => [Math.cos(p.a) * m, Math.sin(p.a) * m], across = (p, m) => [-Math.sin(p.a) * m, Math.cos(p.a) * m]
    if (kind === 'frame' || kind === 'wide') return view(9, () => true, (p) => look(p))
    if (kind === 'push' || kind === 'travel') { const m = kind === 'push' ? 0.8 : 1.9; return view(kind === 'push' ? 13 : 14, (p) => p.far > m + 2.4 && [0.35, 0.7, 1].every((k) => { const [x, z] = along_(p, m * k); return clear(p.u + x, p.v + z, p.y, 0.34) }), (p, k) => { const [x, z] = along_(p, m * k), [e] = look(p, p.a, x, z), [, to] = look(p); return [e, to] }) || make('truck') }
    if (kind === 'truck') { const m = 0.45; return view(13, (p) => [-1, -0.5, 0.5, 1].every((k) => { const [x, z] = across(p, m * k); return clear(p.u + x, p.v + z, p.y, 0.34) }), (p, k) => { const [x, z] = across(p, q * mix(-m, m, k)); return look(p, p.a, x, z) }) || make('pan') }
    if (kind === 'pan') return view(12, (p) => [-0.6, 0.6].every((t) => reach(p.u, p.v, p.y, p.a + t) > 1.5), (p, k) => look(p, p.a + q * mix(-0.15, 0.15, k)))
    if (kind === 'rise') return view(12, (p) => p.y < floor + 1.5, (p, k) => look(p, p.a, 0, 0, 0.35 * k)) || make('pan')
    // someone sitting there, from a little way off
    const L = people().map((p) => ({ ...p, l: back(p) })).filter((p) => p.l[0] > u0 && p.l[0] < u1 && p.l[1] > v0 && p.l[1] < v1 && Math.abs(p.y) < 2 && within(p.l[0], p.l[1])); for (let i = 0; i < 10 && L.length; i++) {
      const p = pickOf(L), [u, v] = p.l, y = p.y + p.head - 0.17, f = put(u, v, 0), t = Math.atan2(Math.cos(p.a), Math.sin(p.a))  // which way they face, as an angle in the scene (x, z)
      for (const D of [3.1, 2.5, 3.8, 2]) for (const o of [0.5, -0.5, 0.85, -0.85, 0.2]) { const w = V3(f.x + Math.cos(t + o) * D, 0, f.z + Math.sin(t + o) * D), [a, b] = back(w), h = y + 0.16, face = Math.atan2(v - b, u - a); if (!clear(a, b, h, 0.3) || folk().some((g) => { const d = Math.hypot(g.x - w.x, g.z - w.z), e = Math.hypot(g.x - f.x, g.z - f.z); return d < 0.7 || (e > 0.3 && d < D - 0.4 && ((g.x - w.x) * (f.x - w.x) + (g.z - w.z) * (f.z - w.z)) / d / D > 0.86) }) || reach(a, b, h, face, 0.16 / D, D - 0.55) < D - 0.6) continue; const m = 0.16, e = put(a, b, h), to = put(u, v, y - 0.1); const s = V3(to.z - e.z, 0, e.x - to.x).normalize().multiplyScalar(m * q); return { len: 10, fov: 34, focus: 1.6, who: p.who, at: (k) => [e.clone().addScaledVector(s, mix(-1, 1, soft(k))), to] } } }
    return make('frame')
  }
  return good.length ? order(Math.min(u1 - u0, v1 - v0) < 6 ? 'small' : 'room', make) : []
}

// A zone in the open air: a terrace, a pool. ok(eye, to): a clear view, with no wall or tree in it
export function terrace({ aim, w, d, angle, floor, ok, people, clear = () => true }) {
  const mid = V3(aim.x, floor + 0.8, aim.z), R = Math.max(w, d), turns = Array.from({ length: 24 }, (_, i) => angle + (i % 2 ? -1 : 1) * Math.ceil(i / 2) * 0.26)
  const find = (D, ups, spread) => { const L = []; for (const u of ups) { for (const a of turns) if ([-spread, 0, spread].every((t) => ok(polar(mid, D, u, a + t), mid))) L.push([a, u]); if (L.length > 3) break } return pickOf(L.slice(0, 8)) }
  const make = (kind) => {
    const q = way(), hold = kind === 'frame', z = hold ? 0 : kind === 'travel' ? 0.28 : 0.08
    if (kind === 'person') { const L = people(); for (let i = 0; i < 8 && L.length; i++) { const p = pickOf(L), at = V3(p.x, p.y + p.head - 0.28, p.z); for (const o of [0.5, -0.5, 0.9, -0.9]) for (const D of [4, 5.5]) { const e = polar(at, D, 0.12, p.a + o); if (ok(e, at) && clear(e, at)) { const m = 0.05; return { len: 10, fov: 32, focus: 2.4, who: p.who, at: (k) => [polar(at, D, 0.12, p.a + o + q * mix(-m, m, soft(k))), at] } } } } }
    const D = kind === 'wide' ? R * 1.35 + 6 : R * 0.8 + 5, p = find(D, kind === 'wide' ? [0.5, 0.7, 0.9] : [0.16, 0.28, 0.42, 0.6, 0.85], z); if (!p) return null
    if (kind === 'push') return { len: 13, fov: 36, at: (k) => [polar(mid, D * mix(1, 0.88, soft(k)), p[1], p[0]), mid] }
    return { len: hold ? 9 : 13, fov: 36, at: (k) => [polar(mid, D, p[1], p[0] + q * mix(-z, z, soft(k))), mid] }
  }
  return order('out', make)
}

// A film can also supply endpoints in a room's own floor plan. Dolly and target
// interpolate separately, keeping verticals steady even on a very slow slide.
export function track({ eye, end = eye, aim, to = aim, fov = 36, focus, spin = 0.32, overlap = .4 }, point, kind, seconds) {
  const A = point(eye), B = point(end), T = point(aim), U = point(to)
  if (kind !== 'down' && kind !== 'up') {
    return { fov, focus, at(k) { const t = soft(k); return [A.clone().lerp(B, t), T.clone().lerp(U, t)] } }
  }
  const d = A.distanceTo(T), a = Math.atan2(A.x - T.x, A.z - T.z), pitch = Math.asin((A.y - T.y) / d)
  const distance = approachPath(d, fov, seconds, overlap)
  const heading = turnAtCloud(a,spin)
  const horizon = V3(0,point([0,0,0]).y,0)
  return { fov, focus: d, at(k) {
    const elapsed = (kind === 'down' ? k : 1-k) * seconds
    const x = THREE.MathUtils.clamp((elapsed-overlap/2-.419) / Math.max(.1,seconds-overlap/2-.419),0,1)
    const move = 1-(1-x)**2.32*(1+2.32*x)
    const lean = 1-(1-x)**3.74*(1+3.74*x)
    const target = horizon.clone().lerp(U,lean)
    const turn = mix(heading,a,move)+spin*x*x*(1-x)*1.62
    return [polar(target,distance(elapsed),mix(Math.PI/2-.001,pitch,lean),turn),target]
  } }
}

// Reserve a clear view at both ends of a dolly move. Decide who is visible
// once, before exposure, so guests never pop in or out as the camera passes.
export function sightline(group, shot, zone, tracked, aspect) {
  const width = tracked ? Math.tan(shot.fov * Math.PI/360) * aspect : shot.who ? .22 : .62
  const bounds = (tracked ? [0,.5,1] : [.5]).map(t => {
    const [eye, target] = shot.at(t, 0)
    const dx = target.x-eye.x, dz = target.z-eye.z
    const horizontal = Math.hypot(dx,dz) || 1
    const far = tracked ? Math.max(2.5,Math.min(4.3,horizontal+.25)) : shot.who ? eye.distanceTo(target)-.5 : 3.2
    return {eye, x:dx/horizontal, z:dz/horizontal, far}
  })
  const blocked = (u,v,limit=Infinity) => {
    const [east,north] = group.out([u,v])
    return bounds.some(({eye,x,z,far}) => {
      if (Math.abs(group.y-eye.y) >= 3.5) return false
      const dx=east-eye.x, dz=-north-eye.z, distance=dx*x+dz*z
      return distance > -.5 && distance < Math.min(far,limit) &&
        Math.abs(dx*z-dz*x) < .45+width*Math.max(0,distance)
    })
  }
  group.keep = zone ? blocked : null
  for (const p of group.list) {
    const seated = p.seat && !p.path
    // A customer and the person working on them are one subject. An
    // unoccupied-looking chair or bed breaks the contact in this shot.
    const limit = !seated ? Infinity : (!tracked || p.at?.station) ? 0 : p.staff ? 1.45 : 3.52
    // A swimmer is below a pool-side camera and can be the subject of
    // a tracking shot. Only clear standing foreground traffic.
    p.hid = !!zone && !p.swim && p.cue == null && p !== shot.who && limit > 0 && blocked(p.u,p.v,limit)
  }
}
