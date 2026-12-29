// Everyone in the scene. The people are Microsoft Rocketbox avatars (MIT licence, packed by figures/make.mjs), moved by recorded movement: sitting, talking, drinking, on the phone, walking.
// Each person's skeleton is worked out here every frame, then all copies of one model are drawn together, in three levels of detail.
import * as THREE from 'three'
import { drape, tension } from './drape.js'
import { dress } from './wardrobe.js'
import { covers } from './cover.js'
import { headFrame, dry, wash } from './salon.js'
import { PALETTE_WIDTH, prepareSkin, skin, skinHandles } from './skin.js'
import { axle, runningFoot } from './exercise.js'
import { solveArm } from './arms.js'
import { operate } from './desk.js'
import { stroke, limbs } from './strokes.js'
import { shoes, plant, clearance } from './footing.js'
import { walkOnGround, leftMidstance } from './stride.js'
import { supportDepth, shoulders } from './repose.js'
import { things } from '../wares.js'

const C = (h) => new THREE.Color(h), N2 = (n) => String(n).padStart(2, '0'), names = (k, L) => L.map((n) => `${k}_${N2(n)}`)
export const pickFrom = (L, r) => L[Math.floor(r() * L.length) % L.length]
const WOMEN = [...names('Female_Adult', [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13, 14, 15, 17]), ...names('Business_Female', [3])], MEN = [...names('Male_Adult', [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 18, 20]), ...names('Business_Male', [4, 7]), 'Male_Adult_08_Linen']
// painted over someone else's body (figures/repaint.py), and always in their own colours
const BODY = { Male_Adult_08_Linen: 'Male_Adult_08' }
const SMART = [...names('Business_Female', [1, 2, 3, 4]), ...names('Business_Male', [1, 2, 3, 5])], STAFF = ['Business_Male_06', 'Female_Adult_08', 'Male_Adult_08', 'Female_Adult_01', 'Male_Adult_02', 'Female_Adult_15', 'Business_Male_07', 'Female_Adult_07', 'Male_Adult_11'], SPORT = ['Sports_Female_02', 'Sports_Male_04', 'Male_Adult_09', 'Female_Adult_17'], SWIM = ['Sports_Female_01', 'Sports_Male_01']; export const swims = (id) => SWIM.includes(id)
// too casual for a hotel
const LOOSE = new Set(['Female_Adult_12', 'Female_Adult_03', 'Male_Adult_01', 'Male_Adult_04', 'Male_Adult_10', 'Male_Adult_12', 'Male_Adult_17'])
// The brush and dryer need a separate hair mesh. Some heads only have
// painted stubble. Keep those in the street and staff rotations.
const styleable = new Set([
  ...WOMEN, ...names('Business_Female',[1,2,4]), ...names('Business_Male',[1,2,3]),
  ...names('Male_Adult',[1,2,3,4,5,6,7,8,9,10]), 'Male_Adult_08_Linen',
])
// who's in town: a mix of faces for each venue, few enough to load quickly. Dealt like cards, so everyone's been seen once before anyone comes round again
let town = [...WOMEN, ...MEN], beach = town, salon = town.filter(id => styleable.has(id)), crew = STAFF, hands = new Map()
const deal = (L, r) => { let h = hands.get(L); if (!h?.length) { h = [...L]; for (let i = h.length - 1; i > 0; i--) { const j = Math.floor(r() * (i + 1)); [h[i], h[j]] = [h[j], h[i]] } hands.set(L, h) } return h.pop() }
export const gather = (r, smart) => {
  const some = (L, n) => { const a = L.filter((id) => !smart || !LOOSE.has(id)); return Array.from({ length: Math.min(n, a.length) }, () => a.splice(Math.floor(r() * a.length), 1)[0]) }
  hands = new Map()
  town = [...some(WOMEN, smart ? 8 : 10), ...some(MEN, smart ? 8 : 10), ...(smart ? some(SMART, 6) : [])]
  beach = town.filter(x => !SMART.includes(x))
  salon = town.filter(id => styleable.has(id))
  crew = some(STAFF, 5)
  return town
}
// what someone looks like. staff: the colour of the uniform. turn: how far their top's colour is shifted, so two people in the same shirt don't match
export const outfit = (r, staff, kind) => {
  const at = r()
  let id
  if (staff) id = kind === 'kitchen' && at < .5 ? 'Chef_Female_01' : deal(kind === 'gym' ? SPORT : crew, r)
  else if (kind === 'swim') id = deal(SWIM, r)
  else if (kind === 'spa' || kind === 'gym') id = deal(SPORT, r)
  else if (kind === 'pool') id = deal(at < .7 ? SWIM : beach, r)
  else id = deal(kind === 'salon' ? salon : town, r)
  const o = { id, staff: staff && id !== 'Chef_Female_01' ? C(staff) : null, turn: (r() - 0.5) * 2, tone: 0.86 + r() * 0.3, legs: 0.8 + r() * 0.4, size: 0.955 + r() * 0.085, wide: 0.97 + r() * 0.08, beat: r() * 6.28, smile: 0.15 + r() * 0.5 }
  // Keep the same build and gait when a guest changes into sportswear.
  // The last two training models have street clothes in the source atlas.
  if (kind === 'gym' || (!staff && kind === 'spa'))
    o.kit = kind === 'spa' ? 3 : id === 'Male_Adult_09' || id === 'Female_Adult_17' ? 2 : 1
  return BODY[id] ? { ...o, turn: 0, tone: 1, legs: 1 } : o
}
// What someone's doing with their hands.
export const ACT = { rest: 0, talk: 1, drink: 2, phone: 3, work: 4, tray: 5, type: 6, run: 7, eat: 8, bike: 9, lie: 10, style: 11, use: 12, menu: 13 }
// how long a stride is at a given pace, and how far through it a step takes you
export const strideAt = (v, size = 1) => (0.72 + 0.46 * Math.min(1.8, v)) * size, stepBy = (d, v, size = 1) => (d / strideAt(v, size)) * 2 * Math.PI
// Coming and going: thinned out in a fine pattern instead of shrinking.
export const THIN = 'float thinned(vec2 p){ return fract(52.9829189 * fract(dot(floor(p), vec2(.06711056, .00583715)))); }\n'
// sends the graphics card only the part of each list that's in use
export const send = (n, ...lists) => { if (n) for (const a of lists) { a.clearUpdateRanges(); a.addUpdateRange(0, n * a.itemSize); a.needsUpdate = true } }

// ---- files, kept between venues
const BASE = import.meta.env?.BASE_URL || '/', files = new Map(), ARR = { Uint16Array, Int8Array, Uint8Array, Int16Array, Float32Array }
const get = (k, f) => { if (!files.has(k)) files.set(k, f()); return files.get(k) }
const unpack = async (name) => { const b = await (await fetch(`${BASE}people/${name}.bin`)).arrayBuffer(), n = new DataView(b).getUint32(0, true), h = JSON.parse(new TextDecoder().decode(new Uint8Array(b, 4, n))); for (const p of h.parts) h[p.k] = new ARR[p.t](b, 4 + n + p.at, p.n); return h }
const moves = (sex) => get(sex, async () => { const m = await unpack(sex); m.leftMidstance = leftMidstance(sex === 'female'); m.clip = Object.fromEntries(m.clips.map((c) => [c.name, c])); return m })
const model = (id) => get(id, async () => {
  const [m, img] = await Promise.all([unpack(BODY[id] || id), fetch(`${BASE}people/${id}.webp`).then((r) => r.blob())]), n = m.kind.length
  m.move = await moves(m.rest[0].t[1] > 0.91 ? 'female' : 'male'); m.img = img
  const face = (k) => { const a = new Int8Array(n * 3); for (let i = 0; i < m.heads; i++) for (let e = 0; e < 3; e++) a[i * 3 + e] = m.face[i * 9 + k * 3 + e]; return a }
  m.lists = { position: [m.pos, 3, true], normal: [m.nor, 3, true], uv: [m.uv, 2, true], bone: [m.bone, 4, false], weight: [m.weight, 4, true], part: [m.kind, 1, false], blink: [face(0), 3, true], smile: [face(1), 3, true], jaw: [face(2), 3, true] }
  if (m.occlusion) m.lists.occlusion = [m.occlusion, 1, true]
  if (m.facial) {
    const v=new Uint16Array(n*4)
    m.facial.forEach((k,i)=>v.set(m.camera.subarray(i*4,4*i+4),4*k))
    m.lists.cameras=[v,4,true]
  }
  m.soles = shoes(m)
  m.depth = supportDepth(m)
  m.spine = m.rest.slice(1,5).reduce((length,b) => length+Math.hypot(...b.t),0)
  m.t = Float32Array.from(m.rest.flatMap((b) => b.t)); m.skin = prepareSkin(m); m.shin = [Math.hypot(...m.rest[7].t), Math.hypot(...m.rest[8].t)]; m.arm = [Math.hypot(...m.rest[16].t), Math.hypot(...m.rest[17].t)]; return m
})

// ---- the skeleton. Bones: 0 pelvis, 1-3 spine, 4 neck, 5 head, 6-9 left leg, 10-13 right leg, 14-23 left arm, 24-33 right arm (collarbone, upper, fore, hand, thumb x2, first finger x2, the rest x2)
const NB = 34, FAR = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 24, 25, 26, 27], quats = () => new Float32Array(NB * 4), q0 = quats(), q1 = quats(), q2 = quats(), W = quats(), X = new Float32Array(NB * 3), hip = [0, 0, 0], h1 = [0, 0, 0], h2 = [0, 0, 0], mix = (a, b, k) => a + (b - a) * k, clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x)), soft = (a, b, x) => { const t = clamp((x - a) / (b - a)); return t * t * (3 - 2 * t) }
const mask = (f) => Float32Array.from({ length: NB }, (_, b) => f(b)), ALL = mask(() => 1), ARMS = mask((b) => (b >= 14 ? 1 : b > 2 ? 0.5 : 0)), RIGHT = mask((b) => (b >= 24 ? 1 : b > 3 && b < 6 ? 0.5 : 0)), UPPER = mask((b) => (b >= 14 || (b > 3 && b < 6) ? 1 : b > 0 && b < 4 ? 0.7 : 0))
// a moment of a recording, t seconds in, going round
function sample(out, at, m, c, t) {
  const f = ((((t / c.long) % 1) + 1) % 1) * c.n, i = Math.min(c.n - 1, Math.floor(f)), k = f - i, a = (c.at + i) * NB * 4, b = (c.at + ((i + 1) % c.n)) * NB * 4, R = m.rot
  for (let j = 0; j < NB * 4; j += 4) { const x = R[a + j], y = R[a + j + 1], z = R[a + j + 2], w = R[a + j + 3], s = x * R[b + j] + y * R[b + j + 1] + z * R[b + j + 2] + w * R[b + j + 3] < 0 ? -k : k, l = 1 - k, p = x * l + R[b + j] * s, q = y * l + R[b + j + 1] * s, r = z * l + R[b + j + 2] * s, u = w * l + R[b + j + 3] * s, n = 1 / Math.sqrt(p * p + q * q + r * r + u * u); out[j] = p * n; out[j + 1] = q * n; out[j + 2] = r * n; out[j + 3] = u * n }
  const A = (c.at + i) * 3, B = (c.at + ((i + 1) % c.n)) * 3; for (let e = 0; e < 3; e++) at[e] = mix(m.hip[A + e], m.hip[B + e], k)
}
function blend(a, b, w, M) { for (let j = 0; j < NB; j++) { const k = w * M[j]; if (k < 0.002) continue; const i = j * 4, s = a[i] * b[i] + a[i + 1] * b[i + 1] + a[i + 2] * b[i + 2] + a[i + 3] * b[i + 3] < 0 ? -k : k, l = 1 - k, x = a[i] * l + b[i] * s, y = a[i + 1] * l + b[i + 1] * s, z = a[i + 2] * l + b[i + 2] * s, u = a[i + 3] * l + b[i + 3] * s, n = 1 / Math.sqrt(x * x + y * y + z * z + u * u); a[i] = x * n; a[i + 1] = y * n; a[i + 2] = z * n; a[i + 3] = u * n } }
// turns bone b, already placed, by a quaternion in the scene's own directions
const turn = (b, x, y, z, w) => { const i = b * 4, a = W[i], c = W[i + 1], d = W[i + 2], e = W[i + 3]; W[i] = w * a + x * e + y * d - z * c; W[i + 1] = w * c - x * d + y * e + z * a; W[i + 2] = w * d + x * c - y * a + z * e; W[i + 3] = w * e - x * a - y * c - z * d }
const arc = (b, ux, uy, uz, vx, vy, vz) => { const l = 1 / Math.sqrt((ux * ux + uy * uy + uz * uz) * (vx * vx + vy * vy + vz * vz) || 1e-12), w = 1 + (ux * vx + uy * vy + uz * vz) * l; if (w < 1e-4) return; const x = (uy * vz - uz * vy) * l, y = (uz * vx - ux * vz) * l, z = (ux * vy - uy * vx) * l, n = 1 / Math.sqrt(x * x + y * y + z * z + w * w); turn(b, x * n, y * n, z * n, w * n) }
// where bone b goes, given its parent
function hang(b, p, q, t) {
  const i = p * 4, x = W[i], y = W[i + 1], z = W[i + 2], w = W[i + 3], a = t[b * 3], c = t[b * 3 + 1], d = t[b * 3 + 2], u = 2 * (y * d - z * c), v = 2 * (z * a - x * d), o = 2 * (x * c - y * a); X[b * 3] = X[p * 3] + a + w * u + y * o - z * v; X[b * 3 + 1] = X[p * 3 + 1] + c + w * v + z * u - x * o; X[b * 3 + 2] = X[p * 3 + 2] + d + w * o + x * v - y * u
  const j = b * 4, e = q[j], f = q[j + 1], g = q[j + 2], h = q[j + 3]; W[j] = w * e + x * h + y * g - z * f; W[j + 1] = w * f - x * g + y * h + z * e; W[j + 2] = w * g + x * f - y * e + z * h; W[j + 3] = w * h - x * e - y * f - z * g
}
// bends a leg or an arm so its end lands on [x, y, z]. b: thigh or upper arm; the next two bones follow it. px, py, pz: which way the knee or elbow points when the limb is straight
function reach(b, L, x, y, z, k, q, t, px, py, pz, pole = 0) {
  const H = b * 3, K = H + 3, A = H + 6, hx = X[H], hy = X[H + 1], hz = X[H + 2], kx = X[K] - hx, ky = X[K + 1] - hy, kz = X[K + 2] - hz, ax = X[A] - X[K], ay = X[A + 1] - X[K + 1], az = X[A + 2] - X[K + 2]; x = mix(X[A], x, k); y = mix(X[A + 1], y, k); z = mix(X[A + 2], z, k)
  let dx = x - hx, dy = y - hy, dz = z - hz; const l = Math.sqrt(dx * dx + dy * dy + dz * dz) || 1e-6, D = clamp(l, Math.abs(L[0] - L[1]) + 0.02, (L[0] + L[1]) * 0.998); dx /= l; dy /= l; dz /= l
  const bias = .05 + pole * .245
  let ex = kx*(1-pole) + px*bias, ey = ky*(1-pole) + py*bias, ez = kz*(1-pole) + pz*bias
  const s = ex * dx + ey * dy + ez * dz; ex -= dx * s; ey -= dy * s; ez -= dz * s; const e = Math.sqrt(ex * ex + ey * ey + ez * ez) || 1e-6, m = (L[0] * L[0] - L[1] * L[1] + D * D) / (2 * D), r = Math.sqrt(Math.max(0, L[0] * L[0] - m * m)) / e, nx = dx * m + ex * r, ny = dy * m + ey * r, nz = dz * m + ez * r
  const F = (b + 2) * 4, f0 = W[F], f1 = W[F + 1], f2 = W[F + 2], f3 = W[F + 3]; arc(b, kx, ky, kz, nx, ny, nz); X[K] = hx + nx; X[K + 1] = hy + ny; X[K + 2] = hz + nz; const tx = hx + dx * D, ty = hy + dy * D, tz = hz + dz * D; arc(b + 1, ax, ay, az, tx - X[K], ty - X[K + 1], tz - X[K + 2]); X[A] = tx; X[A + 1] = ty; X[A + 2] = tz
  return [f0, f1, f2, f3]
}
// ---- using things. Where each hand is (left, right: x to their left, y from the floor, z ahead, in metres), what's in it, and where they look, at time t. k: the place itself, for anything it has of its own.
const TAU = Math.PI * 2, wave = (t, T) => Math.sin((t / T) * TAU), part = (t, T) => (((t / T) % 1) + 1) % 1, go = (a, b, k) => [mix(a[0], b[0], k), mix(a[1], b[1], k), mix(a[2], b[2], k)], held = (name, at, tilt = 0, spin = 0, roll = 0, o = {}) => ({ name, at, tilt, spin, roll, ...o })
const HEAD_R = [-0.07, 1.42, 0.19], DOWN_L = null
export const USE = {
  coffee: (t) => { const q = 0.5 + 0.5 * wave(t, 2.6), L = [0.25, 1.17 + 0.012 * wave(t, 0.9), 0.4], R = [-0.17 + 0.09 * q, 1.2, 0.4]; return { L, R, hold: [held('jug', [L[0] - 0.02, L[1] - 0.06, L[2] + 0.08], 0.25)], look: 0.15, bow: 0.12 } },
  pull: (t) => { const q = soft(0.1, 0.25, part(t, 7)) * (1 - soft(0.7, 0.85, part(t, 7))), L = [0.07, 1.19 - 0.02 * q, 0.3], R = [-0.08, 1.46, 0.42 - 0.12 * q]; return { L, R, hold: [held('beer', [0.05, 1.13, 0.4], 0, 0, 0.3 * q)], bow: 0.08 } },
  shake: (t, station, size, width, amt=1) => {
    // Lift to one shoulder, shake twice in rhythm, then lower the tin.
    const time=part(t,6.42)*6.42
    const lift=soft(.382,.938,amt)*soft(.26,1.21,time)*(1-soft(3.97,4.96,time))
    const beat=soft(.664,.995,amt)*soft(.81,1.39,time)*(1-soft(3.66,4.19,time))*(1-.78*Math.exp(-(((time-2.52)/.156)**2)))
    const wave=beat*Math.sin(17.72*t+.766*Math.cos(t*3.74))
    const sway=beat*Math.cos(17.72*t+.766*Math.cos(t*3.74))
    const x=-.048-.063*lift+.019*sway, y=1.096+.199*lift+.048*wave, z=.314-.047*lift+.059*wave
    return { L:[x+.062,y+.169,z], R:[x-.055,y+.083,z-.022],
      nod:.235-.108*lift, look:-.17-.129*lift, bow:.047+.026*sway,
      hold:[held('shaker',[x,y,z], .068+.598*lift+.078*sway,0,-.041-.312*lift+.064*wave)] }
  },
  pour: (t) => { const q = soft(0, 0.15, part(t, 6)) * (1 - soft(0.75, 0.9, part(t, 6))), L = [0.09, 1.14, 0.36], R = [-0.13, 1.3 + 0.08 * q, 0.33]; return { L, R, hold: [held('empty', [0.06, 1.1, 0.44]), held('wine_bottle', [-0.1 - 0.02 * q, 1.2 + 0.14 * q, 0.42], 0, 0, -1.9 * q)], bow: 0.06 } },
  till: (t) => { const f = Math.max(0, Math.sin(t * 5.3)) * soft(0, .11, part(t, 6)) * (1-soft(.6,.73,part(t,6))); return { L: [0.12, 1.13, 0.38], R: [-0.09 + 0.05 * wave(t, 1.7), 1.15 - 0.02 * f, 0.41], look: 0, bow: 0.05 } },
  order: (t) => { const q = part(t, 11), pay = soft(0.62, 0.7, q) * (1 - soft(0.9, 0.97, q)), point = soft(0.08, 0.16, q) * (1 - soft(0.3, 0.38, q)); return { R: go(go([-0.24, 0.92, 0.12], [-0.26, 1.35, 0.42], point), [-0.12, 1.14, 0.42], pay), r: Math.max(pay, point), pay, hold: pay > 0.4 ? [held('phone', [-0.12, 1.15, 0.52], -1.2)] : [], talk: q < 0.6 ? 1 : 0, look: point * -0.25 } },
  cook: (t) => { const s = soft(0, .3, part(t, 5)) * (1 - soft(.4, .55, part(t, 5))) * wave(t, .42), R = [-0.13, 1.1 + 0.025 * Math.max(0, s), 0.33 + 0.045 * s], a = t * 3.1; return { L: [0.17 + 0.05 * Math.cos(a), 1.13, 0.42 + 0.05 * Math.sin(a)], R, hold: [held('pan', [R[0] - 0.01, R[1] - 0.07, R[2] + 0.36], 0.05 - 0.12 * Math.max(0, s), Math.PI)], bow: 0.12 } },
  plate: (t, k) => { const cut = k.item === 'knife', f = cut ? Math.sin(t * 7) ** 2 * soft(0, .09, part(t, 4)) * (1 - soft(.62, .75, part(t, 4))) : 0.5 + 0.5 * wave(t, 2.4), R = cut ? [-0.08, 1.0 + 0.045 * f, 0.36] : go([-0.2, 1.0, 0.42], [0, 1.04, 0.4], f); return { L: [0.1, 0.98, 0.4], R, hold: [held(cut ? 'knife' : 'tongs', [R[0], R[1] - 0.01, R[2] + 0.08], 0.35, cut ? 0.45 : 0)], bow: 0.2 } },
  massage(t, station, size=1) {
    const client = station?.client?.by
    const phase = t*2.38
    const pads = client?.shoulders
    const wrist = side => {
      const pad = pads?.[side>0 ? 0 : 1]
      // The therapist stands to the right of the bed. Their left hand
      // works the deltoid, their right the top of the shoulder.
      const u = pad?.x ?? (side>0 ? .173 : .142)
      const v = pad?.z ?? (side>0 ? -.291 : -.421)
      const h = pad?.y ?? .882
      const roll = side*Math.sin(phase)
      return [
        .355+v+.016*side+.013*roll,
        h+.033*size-.005*side*Math.cos(phase),
        .667-u-.073*size+.011*Math.cos(phase),
      ]
    }
    const bow = .804+1.61*(size-1)+.026*Math.sin(phase*2)
    return { L:wrist(1),R:wrist(-1),bow,hinge:true,nod:.146,look:.068*Math.sin(phase*.5) }
  },
  dry, wash,
  look: (t) => { const q = part(t, 17), think = soft(0.2, 0.28, q) * (1 - soft(0.6, 0.68, q)); return { L: [-0.02, 1.16, 0.23], R: HEAD_R, l: think, r: think, look: 0.35 * wave(t, 13) } },
  browse: (t) => { const x = 0.32 * wave(t, 8), f = 0.03 * wave(t, 1.1); return { L: [x + 0.14, 1.33, 0.36], R: [x - 0.1 + f, 1.34, 0.37], look: x * 1.3 } },
  pick(t,k) {
    const q = part(t,10)
    const out = soft(.02,.12,q)*(1-soft(.2,.32,q)) + soft(.72,.82,q)*(1-soft(.9,.99,q))
    const carry = q > .13 && q < .835
    const R = go([-.07,1.12,.27],[-.16,1.27,.5],out)
    // Orient the wrist for the product before the fingers close. Return
    // it to the same spot and open the hand before lowering the arm.
    const item = held(k.item || 'product',[R[0]+.03,R[1]-.05,R[2]+.1],-.3,.3*wave(t,4),0,{a:'#d9a35a'})
    return {
      L:[.08,1.12,.27], l:carry ? 1-out : 0, R, r:soft(0,.095,q)*(1-soft(.915,1,q)),
      hold:carry ? [item] : [], reach:item, bow:.06*soft(.04,.155,q)*(1-soft(.83,.947,q)),
    }
  },
  buffet: (t) => { const q = 0.5 - 0.5 * Math.cos((t / 3.2) * TAU), R = go([-0.16, 1.16, 0.46], [0.05, 1.17, 0.32], q), P = [0.12, 1.06, 0.33]; return { L: [0.17, 1.05, 0.25], R, hold: [held('plate', P), held('salad', [P[0], P[1] + 0.012, P[2]], 0, 0, 0, { size: 0.8 }), held('tongs', [R[0], R[1] - 0.02, R[2] + 0.07], 0.6)], bow: 0.1 } },
  curl: (t) => { const f = (o) => { const q = 0.5 - 0.5 * Math.cos((t / 3 + o) * TAU); return [0.81 + 0.42 * q, 0.1 + 0.3 * Math.sin(q * Math.PI * 0.8)] }, [a, b] = f(0), [c, d] = f(0.5), L = [0.24, a, b], R = [-0.24, c, d]; return { L, R, hold: [held('dumbbell', [0.24, a - 0.02, b + 0.07], 0, Math.PI / 2), held('dumbbell', [-0.24, c - 0.02, d + 0.07], 0, Math.PI / 2)] } },
  press: (t) => { const q = soft(0.05, 0.4, part(t, 4.4)) * (1 - soft(0.55, 0.95, part(t, 4.4))), y = 1.36 + 0.5 * q; return { L: [0.34, y, 0.18 - 0.1 * q], R: [-0.34, y, 0.18 - 0.1 * q], hold: [held('barbell', [0, y + 0.03, 0.26 - 0.1 * q], 0, 0, 0, { a: k_(t) })] } },
  stretch: (t) => { const s = wave(t, 7); return { L: [0.16 - 0.2 * s, 1.86 - 0.12 * Math.max(0, -s), 0.05], R: [-0.16 - 0.2 * s, 1.86 - 0.12 * Math.max(0, s), 0.05] } },
  swing: (t) => { const q = 0.5 - 0.5 * Math.cos((t / 1.9) * TAU), y = 0.68 + 0.62 * q, z = 0.14 + 0.4 * Math.sin(q * 1.6); return { L: [0.04, y, z], R: [-0.04, y, z], hold: [held('kettlebell', [0, y - 0.24 + 0.1 * q, z + 0.09 + 0.13 * q], -1 * q, 0, 0, { a: '#c0392f' })], bow: 0.7 * (1 - q) } },
  fold: (t) => { const s = wave(t, 2.8); return { L: [0.14 + 0.05 * s, 0.93, 0.42], R: [-0.14 - 0.05 * s, 0.93, 0.42], bow: 0.18 } },
  // cleaning a table in circles, sweeping the floor, watering a plant
  wipe: (t, k) => { const a = t * 3.1, y = (k.top ?? 0.75) + 0.045, x = -0.1 + 0.17 * Math.sin(t * 0.6), R = [x + 0.08 * Math.cos(a), y, 0.44 + 0.06 * Math.sin(a)]; return { L: [0.24, y + 0.01, 0.36], R, hold: [held('cloth', [R[0], y - 0.03, R[2] + 0.09])], bow: y < 0.6 ? 0.85 : y < 0.95 ? 0.5 : 0.15 } },
  sweep: (t) => { const s = wave(t, 1.7), lift = Math.max(0, wave(t + 0.42, 1.7)) * 0.03, roll = 0.34 * s, C_ = Math.cos(roll), S_ = Math.sin(roll), O = [0.02 + 0.05 * s, 1.0 + lift, 0.4], on = (d) => [O[0] - S_ * d, O[1] + C_ * d * 0.97, O[2] - 0.05 - d * 0.22]; return { L: on(0.24), R: on(-0.14), hold: [held('broom', O, -0.22, 0, roll)], bow: 0.16, look: 0.1 * s } },
  water: (t) => { const q = soft(0.05, 0.2, part(t, 8)) * (1 - soft(0.8, 0.95, part(t, 8))), R = [-0.14 + 0.04 * wave(t, 3), 1.02 + 0.1 * q, 0.33]; return { R, hold: [held('can', [R[0], R[1] - 0.02, R[2] + 0.07], 0.12 + 0.5 * q)], bow: 0.12 } },
  mirror: (t, k) => ({ L: [0.17, 1.36, 0.17], R: [-0.17, 1.36, 0.17], hold: [held('hanger', [0, 1.36, 0.27], 0, 0.25 * wave(t, 6), 0, { a: k.tone })], look: 0.3 * wave(t, 5) }),
}
const k_ = () => '#2b2c2e'
// eaten with the fingers rather than a fork
const FINGER = new Set(['croissant', 'muffin', 'doughnut', 'pizza'])
const SIT = { chair: 'sit_chair_idle', table: 'sit_table_idle' }, DOES = { 1: ['talk', UPPER], 2: ['drink', ARMS], 3: ['phone_text', UPPER], 4: ['work_table', UPPER], 11: ['work_table', ARMS] }

const PERSON = `
  #ifdef HELD
    attribute vec4 held, heldNormal;
    varying float vHand;
  #endif
  attribute float who, part; attribute vec4 bone, weight; attribute vec3 blink, smile, jaw; uniform highp sampler2D bones; uniform vec3 lo, size; uniform float clock; varying vec4 vTop, vMore, vKit; varying float vPart;
  vec4 row(int i){ return texelFetch(bones, ivec2(i, int(who + .5)), 0); }
  ${drape}
  void pose(inout vec3 p, inout vec3 n){
    vec4 C = row(104), D = row(103); vTop = row(102); vMore = D; vec4 mid = vec4(0., 1., 0., 1.); vec3 off = (modelMatrix * vec4(dot(row(0), mid), dot(row(1), mid), dot(row(2), mid), 1.)).xyz - cameraPosition; off.y = max(0., abs(off.y) - 1.); vMore.z *= smoothstep(.42, .78, length(off)); vPart = part; float beat = C.z, blinkTime=mod(clock+beat*3.61,3.4+beat*.33);
    float shut=max(C.w,smoothstep(.0,.064,blinkTime)*(1.-smoothstep(.084,.193,blinkTime)));
    p = lo + p * size + ${'${MOST}'} * (blink * shut + smile * C.x + jaw * C.y);
    #ifdef HELD
      // Hair uses the two unused expression channels for its uncapped
      // shape and normals. Keep the same deformation in the depth pass.
      if((part>1.5 && part<2.5 && uv.x<.5) || (part>8.5 && part<9.5)) {
        p = lo + position * size;
        if(abs(row(105).z)>.5){
          p+=.03*blink;
          n=smile;
        }
      }
    #endif
    vKit = vec4(p,row(105).z);
    #ifdef TAILORED
      if (part<.5 || (part>2.5 && part<3.5)) gatherFabric(p,n,row(106),row(107),C.z);
      if(part>8.5 && part<9.5 && uv.x>.46) {
        // The band stays pinned to the skull while the suspended locks
        // turn towards gravity. Use the same head frame in both passes.
        vec3 down=normalize(-row(16).xyz);
        float t=uv.y;
        float sway=sin(clock*2.7+C.z+t*3.5)+.32*sin(clock*4.46+C.z-t*6.2);
        float loose=smoothstep(.198,.96,t);
        vec3 angle=normalize(vec3(down.x*.59+.043*sway,-1.,min(down.z,.168)*.658));
        p+=(angle+vec3(0.,1.,0.))*.206*loose;
      }
    #endif
    vec4 q = vec4(p, 1.), r0 = vec4(0.), r1 = vec4(0.), r2 = vec4(0.); for (int k = 0; k < 4; k++) { float w = weight[k]; if (w > 0.) { int b = int(bone[k] + .5) * 3; r0 += w * row(b); r1 += w * row(b + 1); r2 += w * row(b + 2); } }
    p = vec3(dot(r0, q), dot(r1, q), dot(r2, q)); n = normalize(vec3(dot(r0.xyz, n), dot(r1.xyz, n), dot(r2.xyz, n)));
    #ifdef HELD
      vHand=row(105).z<0.?-2.:heldNormal.w;
      int side=vKit.x>0.?0:1;
      int locks=int(row(105).w+.5);
      if(held.w>.0 && (locks & (1<<side))!=0){
        int index=120+3*side;
        vec4 u=row(index), v=row(index+1), w=row(index+2);
        vec4 grip=vec4(.256*held.xyz,1.);
        // The spread pose was fitted to a golf handle with a 12.4 mm
        // radius. Open the fingers locally for the thicker trolley bar.
        float r=length(grip.xy);
        float pad=max(0.,row(105).x-.0124)*(1.-smoothstep(.016,.05,r));
        grip.xy+=grip.xy*(pad/max(r,.001));
        vec3 grasp=vec3(dot(u,grip),dot(v,grip),dot(w,grip));
        vec3 gn=vec3(dot(u.xyz,heldNormal.xyz),dot(v.xyz,heldNormal.xyz),dot(w.xyz,heldNormal.xyz));
        p=mix(p,grasp,held.w);
        n=normalize(mix(n,gn,held.w));
      }
    #endif
  }\n`.replace('${MOST}', '.03')
const P = new THREE.Vector3(), Q = new THREE.Quaternion(), E = new THREE.Euler(0, 0, 0, 'YXZ'), S = new THREE.Vector3(), M = new THREE.Matrix4(), WIDE = PALETTE_WIDTH

export function people(scene, keep, { max = 360, all: crowd = [], ready, film = false, contact } = {}) {
  const blankets = film?.interactive ? covers(scene,keep) : null
  const clock = { value: 0 }, data = new Float32Array(WIDE * max * 4), tex = keep(new THREE.DataTexture(data, WIDE, max, THREE.RGBAFormat, THREE.FloatType)), cast = new Map(); tex.needsUpdate = true; let gone = false; keep({ dispose() { gone = true } })
  const bring = (id) => { if (cast.has(id)) return cast.get(id); const o = { m: null, k: 0 }; cast.set(id, o); model(id).then(async (m) => {
    const small = !film && Math.min(innerWidth, innerHeight) < 600, img = await createImageBitmap(m.img, { premultiplyAlpha: 'none', colorSpaceConversion: 'none', ...(small ? { resizeWidth: 768, resizeHeight: 512, resizeQuality: 'high' } : {}) }); if (gone) return img.close()
    const map = keep(new THREE.Texture(img)); map.onUpdate = () => { map.onUpdate = null; img.close() }; map.flipY = false; map.colorSpace = THREE.SRGBColorSpace; map.anisotropy = 8; map.needsUpdate = true; const mt = keep(new THREE.MeshStandardMaterial({ map, roughness: 0.78, side: THREE.DoubleSide, defines: { STANDARD: '', MOVING: '' } })), own = { bones: { value: tex }, clock, lo: { value: new THREE.Vector3(...m.lo) }, size: { value: new THREE.Vector3(...m.hi).sub(new THREE.Vector3(...m.lo)) } }
    if (m.hand) mt.defines.HELD=1
    if (m.tailored) mt.defines.TAILORED=1
    if (m.facial) map.repeat.y=2/3
    mt.alphaTest = .315
    mt.alphaToCoverage = film?.msaa > 1
    mt.onBeforeCompile = sh => {
      Object.assign(sh.uniforms, own)
      sh.vertexShader = PERSON + sh.vertexShader
        .replace('#include <beginnormal_vertex>', 'vec3 bp = position, objectNormal = normal; pose(bp, objectNormal);')
        .replace('#include <begin_vertex>', 'vec3 transformed = bp;')
      if (m.occlusion && film?.fabric) film.fabric(sh, THIN, m)
      else dress(sh, THIN)
    }
    mt.customProgramCacheKey = () => m.occlusion && film?.fabric ? 'person-fitted' : 'person'
    const shade = keep(new THREE.MeshDepthMaterial({ depthPacking: THREE.RGBADepthPacking, side: THREE.DoubleSide }))
    if (m.hand) shade.defines={...shade.defines,HELD:1}
    if (m.tailored) shade.defines.TAILORED=1
    shade.map = map
    shade.onBeforeCompile = sh => {
      Object.assign(sh.uniforms, own)
      sh.vertexShader = PERSON + sh.vertexShader.replace('#include <begin_vertex>',
        'vec3 bp = position, bn = normal; pose(bp, bn); vec3 transformed = bp;')
      // Alpha is a clothing mask on the body, coverage only on the hair.
      sh.fragmentShader = 'varying float vPart;\n' + sh.fragmentShader.replace('#include <alphatest_fragment>',
        'if (vPart > 1.5 && vPart < 2.5 && diffuseColor.a < .315) discard;')
    }
    shade.customProgramCacheKey = () => 'person-shade'
    o.L = [0, 1, 2].map((k) => { const g = keep(new THREE.InstancedBufferGeometry()); for (const [n, [a, c, norm]] of Object.entries(m.lists)) g.setAttribute(n, new THREE.BufferAttribute(a, c, norm)); g.setIndex(new THREE.BufferAttribute(m[`tri${k}`], 1)); const who = new THREE.InstancedBufferAttribute(new Float32Array(max), 1); who.setUsage(THREE.DynamicDrawUsage); g.setAttribute('who', who); g.instanceCount = 0; const mesh = new THREE.Mesh(g, mt); mesh.frustumCulled = false; mesh.receiveShadow = true; mesh.castShadow = !!film?.shadows; mesh.customDepthMaterial = shade; mesh.visible = false; scene.add(mesh); return { mesh, g, who, n: 0 } })
    if (swims(id)) film?.water?.register(o.L, own, map, PERSON)
    o.m = m; ready?.()
  }).catch((e) => { o.failed = true; console.warn(`${id} could not be loaded`, e) }); return o }
  // The initial cast loads behind the scene transition. Their first frame
  // already has a settled pose, sometimes holding items with no fade.
  const prepare = id => {
    const actor = bring(id)
    if ((film?.interactive || film?.detail) && !actor.m) actor.k = 1
  }
  for (const id of crowd) prepare(id)
  // things they hold
  const thing = (geos, n = 90) => { const g = keep(geos), c = new THREE.InstancedMesh(g, keep(new THREE.MeshStandardMaterial({ roughness: 0.4, vertexColors: true, defines: { STANDARD: '', MOVING: '' } })), n); c.frustumCulled = false; c.count = 0; c.instanceMatrix.setUsage(THREE.DynamicDrawUsage); scene.add(c); return c }
  const held = { phone: thing(phone()), tray: thing(tray(film), 30) }, ware = things(scene, keep, 220, film?.pantry), give = (c, m) => { if (c.count < c.instanceMatrix.count) c.setMatrixAt(c.count++, m) }
  let n = 0, all = 0, see = null, drawn = [0, 0, 0], last = 0, dt = 0
  return {
    // Uniforms, swimmers and gym outfits are chosen per room. Request
    // just the ones in use before the crossfade into a newly opened room.
    prepare(list) {
      if (film?.interactive || film?.detail) for (const p of list) prepare(p.look.id)
    },
    clock, ware, begin(view) { blankets?.begin(); ware.begin(); n = all = 0; drawn = [0, 0, 0]; see = view; dt = clamp(clock.value - last, 0, 0.1); last = clock.value; for (const o of cast.values()) if (o.L) { for (const l of o.L) l.n = 0; o.k = Math.min(1, o.k + (dt || 1) * 3) } for (const c of Object.values(held)) c.count = 0 },
    // how far off a point is, or 0 if it's out of sight
    away: (x, y, z, r) => (see ? see(x, y, z, r) : 1),
    // a person p at x, height y, z, turned by a. tilt lays them down; hip is how high they sit; look turns the head; table: there's one in front of them.
    draw(p, x, y, z, a, { step = 0, pedals = step, stride = 1, walk = 0, sit = 0, hip: seat = 0.55, act = 0, amt = 0, look = 0, tilt = 0, bed = null, k = 1, table = false, back = 0, front = 0.24, rest = 0, swim = null, use = null, place = null, food = null, drink = 'paper_cup', cupCol, load = null, ground = null } = {}) {
      if (k < 0.02) return; all++; const off = see ? see(x, y + 0.9, z, 1.3) : 1; if (!off || n >= max) return; const o = p.look, who = bring(o.id), m = who.m; if (!m) return
      const lod = film?.detail?.(p) ?? (off < (film ? 21 : 9) ? 0 : off < (film ? 48 : 26) ? 1 : 2), mv = m.move, s = o.size, t = clock.value, beat = o.beat, c = mv.clip, seated = sit > 0.001, far = lod === 2, T = m.t, own = t + beat * 40, high = soft(0.68, 0.8, seat)
      // At a high counter, rest the forearms forward and look towards
      // the person across the bar. The low chair idle leans back.
      const atBar = film && !bed && high > .2 && !tilt && !swim && !back
      if (atBar) table = true
      const gazeDown = atBar && (act === ACT.rest || act === ACT.talk) ? sit * high * .189 * amt : 0
      // the pose: standing, walking, sitting, then whatever the hands are up to
      // Blend at equal phases of the stride. Both the body pose and the
      // distance travelled per cycle must use the same gait weight.
      const gait = soft(.83,1.36,stride/s)
      const running = act === ACT.run && !seated ? soft(.18,.94,amt)*walk : 0
      const idle = (act === ACT.rest || bed) && (beat*7.3)%1 < .3 ? amt*soft(0,1,p.relax ?? (1-walk)) : 0
      sample(q0,hip,mv,c.idle,own)
      if (idle > 0 && walk < 1 && sit < 1 && (!bed || bed.sit < 1)) {
        sample(q1,h1,mv,c.idle_look_around,own)
        blend(q0,q1,idle,ALL)
        for (let e=0;e<3;e++) hip[e]=mix(hip[e],h1[e],idle)
      }
      if (walk > .001) {
        const phase = step/(2*Math.PI)
        sample(q1,h1,mv,c.stroll,phase*c.stroll.long)
        if (gait > 0) {
          sample(q2,h2,mv,c.walk,phase*c.walk.long)
          blend(q1,q2,gait,ALL)
          for (let e=0;e<3;e++) h1[e]=mix(h1[e],h2[e],gait)
        }
        blend(q0,q1,walk,ALL)
        for (let e=0;e<3;e++) hip[e]=mix(hip[e],h1[e],walk)
      }
      if (seated) { sample(q1, h1, mv, c[table ? SIT.table : SIT.chair], own); h1[1] += (seat + 0.055) / s - c_sit(mv); if (sit > 0.998) { q0.set(q1); for (let e = 0; e < 3; e++) hip[e] = h1[e] } else { blend(q0, q1, sit, ALL); for (let e = 0; e < 3; e++) hip[e] = mix(hip[e], h1[e], sit) } }
      const salon = p.at?.styled ? 'chair' : p.at?.back < -.9 ? 'basin' : null
      if (salon && seated) {
        // Recline until the neck meets the cushion at the basin rim.
        // Spine length varies independently of the character scale.
        if (salon==='basin') back = -sit*clamp(1.303+2.18*(m.spine*s-.54),1.22,1.532)
        // Hold the gaze on the mirror as the stylist works, retaining
        // the small weight shifts of the original seated clip.
        look *= 1-.89*sit
        sample(q1,h1,mv,c[SIT.chair],.12)
        for (let b=0;b<=5;b++)
          Q.fromArray(q0,b*4).slerp(Q2.fromArray(q1,b*4),.78*sit).toArray(q0,b*4)
      }
      if (bed && bed.flat > 0) {
        // Ease out the standing clip's sway before the shoulder blades
        // touch the padding. Keep the hand and finger animation alive.
        for (let b=0;b<14;b++)
          Q.fromArray(q0,b*4).slerp(Q2.fromArray(m.rest[b].q),bed.flat).toArray(q0,b*4)
      }
      const does = act === ACT.phone && film?.handling && !far ? null : DOES[act]; if (does && amt > 0.01) { sample(q1, h1, mv, c[act === ACT.phone && (beat * 3.7) % 1 > 0.72 && !seated ? 'phone_talk' : does[0]], own * (act === ACT.style ? 1.2 : 1)); blend(q0, q1, act === ACT.drink && place ? soft(0.4, 1, amt) : amt, seated && act === ACT.drink ? RIGHT : does[1]) }
      // hang the bones from the hips up. Leaning forward to sit down or stand up; the head turning to look
      let job = null
      const device=use?.device || p.at?.device
      if (film?.interactive && device && (act===ACT.type || (use?.use==='till' && act===ACT.use))) {
        job=operate(device,own,s,o.wide,T,(p.at?.pull||0)*.3*sit)
        look=job.look*amt
      } else if (use && act === ACT.use) {
        if (film?.pour && use.use === 'pour') job = film.pour(p.cue == null ? own : 4 + p.cue, s)
        else job = use.pose ?? USE[use.use]?.(p.cue ?? own, use, s, o.wide, amt)
        job?.fit?.(m)
        if (job?.look) look += job.look * amt
      }
      const water = swim && stroke(swim, t, beat)
      const service = (use?.use === 'pour' || use?.use === 'shake') && job
      const engaged = job || act === ACT.type || act === ACT.style
      const breathe = Math.sin(own*(1.379+.021*beat)+.17*Math.sin(own*.948))
      const voice = act === ACT.talk || job?.talk
      const speech = voice ? amt * soft(-.33,.38, Math.sin(own*2.167)+.55*Math.cos(own*1.788)) : 0
      // Gaze follows the action. Ease out any head turns baked into a
      // standing clip when reading, measuring a pour or swimming.
      const eating = act === ACT.eat || act === ACT.drink
      const onCall = act === ACT.phone && (beat * 3.7) % 1 > .72 && !seated
      const reading = act === ACT.menu || (act === ACT.phone && !onCall)
      const attention = bed ? bed.flat : water ? water.dip : service ? amt : film && (reading || eating || onCall) ? .94*amt : film && engaged ? .64*amt : 0
      if (!job) look *= 1 - attention * .91
      if (attention > .001) {
        for (let b = water ? 0 : service ? 1 : 4; b <= 5; b++)
          Q.fromArray(q0,b*4).slerp(Q2.fromArray(m.rest[b].q),attention).toArray(q0,b*4)
      }
      if (bed) look = mix(look,.097*Math.sin(beat*5)+.016*breathe,bed.sit)
      else if (water) look = look * (1-water.active) + water.look
      else if (film) {
        const glance = soft(.57,.93,Math.cos(own*1.057+.42*Math.sin(own*1.784)))
        const relax = (1-walk*.7)*(1-attention)
        look += relax * (.03*breathe + (.092 + .093*speech)*glance*Math.sin(own*.65))
        if (act === ACT.menu) look += .071*amt*Math.sin(own*2.5)
        if (act === ACT.phone) look -= (onCall ? .16 : .261)*amt
        if (eating) look -= .062*amt
      }
      const nodding = film && !water ? -.015*breathe+speech*.058*Math.sin(own*6.18)+.019*Math.sin(own*.85) : 0
      const busyHands = table || act === ACT.menu || act === ACT.eat || act === ACT.type || act === ACT.work, nod = nodding + gazeDown + (job?.nod || 0) * amt + (act === ACT.menu ? 0.34 : act === ACT.phone ? onCall ? .03 : .37 : act === ACT.eat ? .158 : 0) * amt + (water?.nod || 0), ease_ = table ? 0 : -rest * sit * (busyHands ? 1-amt : 1)
      const up = mv.up; X[0] = X[1] = X[2] = 0; W[0] = q0[0]; W[1] = q0[1]; W[2] = q0[2]; W[3] = q0[3]
      // the recorded sitting sometimes tips a long way back: nobody goes further than what's behind them. Found by looking at where the neck is over the hips
      let tuck = 0; if (sit > 0.02 && (!tilt || bed) && !swim) { for (let b = 1; b < 5; b++) hang(b, up[b], q0, T); tuck = sit * (1-(bed?.lift || 0)) * Math.max(0, -(0.05 + rest * 0.8) - Math.atan2(X[14], X[13]) - ease_) * 1.45 }
      const lean = .156*running + (film && !water ? .012*breathe*(1-walk) : 0) + ease_ + tuck + Math.sin(Math.PI * (bed ? bed.sit : sit)) * 0.5 + (act === ACT.bike ? (.81 + .167*(1-soft(.49,.556,m.arm[0]+m.arm[1]))) * amt : 0) + back, list = far ? FAR : null, count = far ? FAR.length : NB, bow = act === ACT.style ? 0.12 * amt : job ? (job.bow || 0) * amt : place && act === ACT.eat ? 0.16 * amt : 0
      X[0] = hip[0]; X[1] = hip[1]; X[2] = hip[2] - sit * 0.03 + sit * Math.max(0, front / s + 0.06 - m.shin[0]) * (1 - high); W[0] = q0[0]; W[1] = q0[1]; W[2] = q0[2]; W[3] = q0[3]
      if(job?.joints) {
        // Optical tracks already include stance, weight and head motion.
        // Apply the rotations to the bind pose, independent of the idle clip.
        for(let b=0;b<NB;b++)q0.set(m.rest[b].q,b*4)
        W.set(m.rest[0].q,0)
        X[1]=m.rest[0].t[1]
        // Apply world-space corrections before attaching the next child.
        // Preserve the clip's small breathing and gaze movements.
        const r=job.joints[0]
        turn(0,r.x,r.y,r.z,r.w)
      }
      for (let i = 1; i < count; i++) { const b = far ? list[i] : i; hang(b, up[b], q0, T);
      if(job?.joints?.[b]) {
        const r=job.joints[b]
        turn(b,r.x,r.y,r.z,r.w)
      }
      if (job?.joints?.[b]) continue
      if (job?.twist && b < 4) turn(b, 0, Math.sin(job.twist/6), 0, Math.cos(job.twist/6)); if (water && b < 4) turn(b, 0, Math.sin(water.roll*.073), 0, Math.cos(water.roll*.073)); if (b < 4 && Math.abs(lean + bow) > 0.001) {
        const angle = job?.hinge || job?.forward ? lean/6+bow*(b===1 ? .39 : .055) : (lean+bow)/6
        turn(b,Math.sin(angle),0,0,Math.cos(angle))
      } else if ((b === 4 || b === 5) && (look || lean || nod)) { const y_ = look * 0.5, l = (back ? 0 : -(lean - tuck) * 0.35 - tuck * 0.5) + nod * 0.5, a = Math.sin(y_ / 2), d = Math.cos(y_ / 2), e = Math.sin(l / 2), f = Math.cos(l / 2); turn(b, e, 0, 0, f); turn(b, 0, a, 0, d) } }
      // Action clips can specify a planted stance in skeleton metres. Move the pelvis
      // before solving either chain so the hands and feet agree about weight transfer.
      if (job?.stance) {
        const {shift = 0, drop = 0, back = 0} = job.stance
        const dx = shift-X[0], dz = -back-X[2]
        for (let j=0; j<X.length; j+=3) {
          X[j]+=dx
          X[j+1]-=drop
          X[j+2]+=dz
        }
      }
      job?.centreUpperBody?.({X,W,m})
      if (job?.hinge) {
        // A tall therapist with short forearms may need to soften both
        // knees as well. Solve this before grounding the feet.
        const reach = m.arm[0]+m.arm[1]-.016
        let lower = 0
        for (const [j,goal] of [[45,job.L],[75,job.R]]) {
          const horizontal = (X[j]-goal[0]/s)**2 + (X[j+2]-goal[2]/s)**2
          const vertical = Math.sqrt(Math.max(0,reach*reach-horizontal))
          lower = Math.max(lower,X[j+1]-goal[1]/s-vertical)
        }
        const drop = Math.min(.136,lower)*soft(.52,1,amt)
        for (let j=1;j<X.length;j+=3) X[j]-=drop
      }
      if (running > .001) {
        // Let the knee compress after impact and the centre of mass crest
        // between steps. Use the measured thigh and shin lengths rather
        // than forcing short and tall figures onto the same arc.
        const leg = m.shin[0]+m.shin[1]
        const weight = Math.cos(step-1.086)
        const dx = (.019*weight-X[0])*running
        const dy = (leg+.009-.034*Math.cos(2*step-2.172)-(X[19]+X[31])*.5)*running
        for (let j=0;j<X.length;j+=3) { X[j]+=dx; X[j+1]+=dy }
      }
      const foot = (b, x_, y_, z_, w, flat) => {
        if (w > 0) {
          const track=job?.stance?.feet?.[b===6?0:1]
          const f = reach(b, m.shin, x_, y_, z_, w, q0, T, track ? 7.2*track[5] : 0, 0, track ? .615+5.4*track[6] : 1, track ? 1 : running)
          if (flat) W.set(f, (b + 2) * 4)
        }
        hang(b + 3, b + 2, q0, T)
      }
      const riding = act === ACT.bike ? soft(.02,.91,amt)*soft(0,.86,sit) : 0
      if (seated) for (const [b, d] of [[6, 1], [10, -1]]) { const i = (b + 2) * 3, lo = Math.max(0.2, front / s + 0.075), fz = clamp(X[i + 2], lo, lo + 0.2), hx = d * Math.max(0.09, Math.abs(X[i])); foot(b, hx, mix(.09,seat/s-.42,high), mix(fz,.3,high),soft(0,1,sit),true) }
      else if (walk > .001 && (!far || film)) { const r = stride / s / mix(c.stroll.speed*c.stroll.long,c.walk.speed*c.walk.long,gait); for (const b of [6, 10]) { const i = (b + 2) * 3; foot(b, X[i], X[i + 1], X[i + 2] * mix(1, r, walk), 1, true) } }
      if (job?.stance?.feet) for (const [i,sole] of m.soles.entries()) {
        const [x,z,yaw,pitch,lift]=job.stance.feet[i]
        const {b,ankle,toe}=sole, j=b+2
        Q.setFromEuler(E.set(pitch,yaw,0)).multiply(ankle).toArray(W,j*4)
        toe.toArray(q0,(j+1)*4)
        foot(b,x,.102+lift,z,1,true)
      }
      if (running > .001) for (const [i,sole] of m.soles.entries()) {
        const side = i ? -1 : 1, b = sole.b, j = b+2, a = j*3
        const { forward,lift,toe } = runningFoot(step,side,stride)
        Q.setFromEuler(E.set(toe,.049*side,0)).multiply(sole.ankle)
        Q2.fromArray(W,j*4).slerp(Q,running).toArray(W,j*4)
        Q2.fromArray(q0,(j+1)*4).slerp(sole.toe,running).toArray(q0,(j+1)*4)
        hang(j+1,j,q0,T)
        const surface = X[a+1]-clearance(sole,X,W,0,0,0)
        foot(b,side*.086,surface+lift+.003,forward/(s*o.wide),running,true)
      }
      if (job?.footfall && ground && walk === 1)
        walkOnGround(m, X, W, foot, step, s, s * o.wide, ground, job.footfall, job.stance?.feet)
      else if (!swim && !tilt && riding < 1 && running < .999 && (!bed || !bed.lift) && (film || !far))
        plant(m, X, W, q0, foot, sit, high, walk, s, s * o.wide, ground, job?.stance?.feet, job?.stance?.lift)
      if (riding > 0) for (const [i,sole] of m.soles.entries()) {
        const { b, ankle, toe } = sole, j = b+2
        const side = i ? -1 : 1
        const plane = (axle.y + axle.pad - side*axle.radius*Math.sin(pedals))/s
        const forward = (axle.z + side*axle.radius*Math.cos(pedals))/(s*o.wide)
        const across = side*axle.side/(s*o.wide)
        // Ease the shoe out of the mount pose, then use the actor's own
        // sole thickness so it rests on the pedal, even on the upstroke.
        const a = j*3
        const height = X[a+1]-clearance(sole,X,W,0,0,0)
        foot(b,across,plane+height,forward-.091,riding,true)
        Q.fromArray(W,j*4).slerp(ankle,riding).toArray(W,j*4)
        Q.fromArray(q0,(j+1)*4).slerp(toe,riding).toArray(q0,(j+1)*4)
        hang(j+1,j,q0,T)
        const gap = clearance(sole,X,W,plane,0,0)
        foot(b,X[a],X[a+1]+(.002-gap)*riding,X[a+2],1,true)
      }
      if (contact && off < 25 && !tilt && !swim && act !== ACT.bike && act !== ACT.lie) {
        // The two shoes cast separate shadows at the height of the tread
        // below them. Fade the lifting heel instead of sliding a single disk.
        const c=Math.cos(a), sn=Math.sin(a)
        for (const b of [8,12]) {
          const j=b*3
          const u=(X[j]*.43+X[j+3]*.57)*s*o.wide, v=(X[j+2]*.43+X[j+5]*.57)*s*o.wide
          const level=ground?.(u,v) || 0
          const lift=Math.max(0,Math.min(X[j+1]-.099,X[j+4]-.019)*s-level)
          if(lift>.198) continue
          const yaw=a+Math.atan2(X[j+3]-X[j],X[j+5]-X[j+2])
          contact(x+c*u+sn*v,y+level+.009,z-sn*u+c*v,.243*s+lift,.421*s+lift,yaw,.493*k*Math.exp(-lift*14))
        }
      }
      if (bed && bed.lift > 0) {
        const w = bed.lift, c = Math.cos(bed.tilt), sn = -Math.sin(bed.tilt)
        const shin = m.shin[0]+m.shin[1]
        for (const [l,d] of [[6,1],[10,-1]]) {
          // Lift the shoes over the edge first. Express the heel's path
          // in the frame of the pelvis as the torso tips back.
          const length = shin*(.753+.238*bed.flat)
          const height = .176*(1-bed.flat) - .037
          const ahead = length*c + height*sn
          const up = height*c - length*sn
          reach(l,m.shin,d*.119,X[l*3+1]+up,X[l*3+2]+ahead,w,q0,T,.07*d,c,sn,1)
          Q.setFromEuler(E.set(.372*bed.flat,-.15*d*bed.flat,0)).multiply(m.soles[d>0?0:1].ankle)
          Q2.fromArray(W,(l+2)*4).slerp(Q,w).toArray(W,(l+2)*4)
          Q.fromArray(q0,(l+3)*4).slerp(Q2.fromArray(m.rest[l+3].q),w).toArray(q0,(l+3)*4)
          hang(l+3,l+2,q0,T)
          if (bed.flat > .6) {
            // In a horizontal pose local +Z is up. Use the same measured
            // shoe vertices as the ground solver to rest on the foot roll.
            const support = bed.treatment ? .051/(s*o.wide) : .002
            const gap = clearance(m.soles[d>0?0:1],X,W,X[2]-m.depth+support,0,-1,0)
            const dz = -gap*soft(.6,1,bed.flat)
            const j = (l+2)*3
            reach(l,m.shin,X[j],X[j+1],X[j+2]+dz,1,q0,T,.04*d,c,sn,1)
            hang(l+3,l+2,q0,T)
          }
        }
      }
      // hands that need to be somewhere: under a tray, on a keyboard, on handlebars, on someone's hair
      let controls = 0
      const hand = (b, x_, y_, z_, w, grip = job?.grips?.[b], pole = null) => {
        if (w <= .0001) return
        controls |= b === 15 ? 1 : 2
        solveArm(X, W, b, m.arm, x_, y_, z_, w, pole, job?.gripLocked)
        const h = b + 2
        hang(h, b + 1, q0, T)
        if (grip) Q.fromArray(W, h * 4).slerp(grip[0], w).toArray(W, h * 4)
        if (!far) for (let i = h + 1; i < h + 7; i++) {
          if (grip) Q.fromArray(q0, i * 4).slerp(grip[i - h], w).toArray(q0, i * 4)
          hang(i, up[i], q0, T)
        }
      }
      if (job && use?.use === 'stretch') {
        // A direct interpolation between waist and overhead passes
        // through the shoulder. Sweep the wrists forward and outward.
        for (const [b,d,target] of [[15,1,job.L],[25,-1,job.R]]) {
          const arc = 1-amt
          hand(b,target[0]/s+d*.23*arc,target[1]/s,target[2]/s+.92*arc,amt)
        }
      }
      if (bed && bed.sit > .001) {
        for (const [b,d] of [[15,1],[25,-1]]) {
          const f = bed.flat, rest = .005*Math.sin(own*1.43+2*d)
          const above = bed.back > .2 ? .098 : -.038
          hand(b,d*(.266-.031*f),X[1]+mix(.04,-.064,f)+rest,X[2]+mix(.254,above,f),bed.sit,null,[d*.657,-.41,-.53])
        }
      }
      // A swimmer needs an elbow pole as well as a wrist path. At
      // recovery the elbow leads, then turns out for the catch.
      if (water && water.dip > .001) {
        const arms = m.arm[0] + m.arm[1], legs = m.shin[0] + m.shin[1]
        for (const [h,l,d] of [[15,6,1],[25,10,-1]]) {
          const key = limbs(water, X[h*3+1], X[l*3+1], arms, legs, d)
          const w = water.dip
          hand(h, ...key.wrist, w, null, key.pole)
          // A flat paddle on the pull, a relaxed palm on recovery.
          const palm = h+2, ankle = l+2, u = Math.sin(key.pitch), v = Math.cos(key.pitch)
          // A sculling hand trails the forearm. Limit wrist deviation
          // through recovery while retaining the pitch of a flat paddle.
          const follow = S.fromArray(X, palm*3).sub(P.fromArray(X,(h+1)*3)).normalize()
          const dir = P.set(.06*d, v, u).normalize()
          const deviation = dir.angleTo(follow)
          const flex = water.style === 'float' ? .43 : .76
          if (deviation > flex) dir.applyAxisAngle(cross.crossVectors(dir,follow).normalize(),deviation-flex)
          const pad = S.set(0, -u, v)
          pad.addScaledVector(dir,-pad.dot(dir)).normalize()
          Q.setFromRotationMatrix(M2.makeBasis(dir, pad, cross.crossVectors(dir,pad)))
          Q2.fromArray(W,palm*4).slerp(Q,w).toArray(W,palm*4)
          if (!far) for (let j=palm+1; j<=palm+6; j++) {
            Q.fromArray(q0,j*4).slerp(Q2.fromArray(m.rest[j].q),w*.94).toArray(q0,j*4)
            hang(j,up[j],q0,T)
          }
          foot(l, ...key.ankle, w, true)
          Q.setFromEuler(E.set(key.point,key.spread,0)).multiply(m.soles[d>0?0:1].ankle)
          Q2.fromArray(W,ankle*4).slerp(Q,w).toArray(W,ankle*4)
          Q.fromArray(q0,(l+3)*4).slerp(Q2.fromArray(m.rest[l+3].q),w).toArray(q0,(l+3)*4)
          hang(l+3,ankle,q0,T)
        }
      }
      // Two-handed tools must keep a common grip even beyond the finger LOD.
      job?.grasp?.({ X, W, arm: m.arm, hand, far })
      const props = !far && amt > .01 && film?.handling?.({
        act, amt, own, beat, sit, salon, s, wide:o.wide, X, W, arm: m.arm, knuckles: T[92]-T[98], hand, place, drink, food, load, cupCol, job, use: job && use?.use
      })
      // Each wrist has one constraint. Fall back to the work surface for
      // whichever hand is free after the tool has taken its grip.
      if (amt > .01 && !far && job) {
        if (job.L && !(controls & 1)) hand(15, job.L[0] / s, job.L[1] / s, job.L[2] / s, amt * (job.l ?? 1))
        if (job.R && !(controls & 2)) hand(25, job.R[0] / s, job.R[1] / s, job.R[2] / s, amt * (job.r ?? 1))
      }
      // a menu is held up by its sides at a comfortable distance, whatever the table is doing
      let card = null; if (!props && act === ACT.menu && place && !far && amt > 0.01) { const y_ = Math.max(X[10] + 0.03, place.y / s + 0.17), z_ = Math.min(place.d / s + 0.04, X[11] + 0.4), tip = 1.02, dy = Math.sin(tip), dz = Math.cos(tip); card = [y_, z_, tip]; for (const [h, d] of [[15, 1], [25, -1]]) hand(h, d * (0.105 / s + 0.052), y_ - 0.055 * dy - 0.045, z_ - 0.055 * dz - 0.062, amt) }
      let fork = 0; if (!props && place && !far && amt > 0.01) {
        const py = place.y / s, pz = place.d / s
        if (act === ACT.drink) { const w = soft(0, 0.4, amt) * (1 - soft(0.45, 0.9, amt)); if (w > 0.01) hand(25, -0.18 / s, py + 0.1, pz - 0.03, w) }
        // down to the plate, up to the mouth, a pause to chew
        else if (act === ACT.eat) { const q = part(own, 5.2 + beat * 0.4), up_ = soft(0.3, 0.48, q) * (1 - soft(0.6, 0.78, q)), dab = 0.012 * Math.sin(own * 9) * (1 - up_); fork = up_ + 1e-3; hand(25, mix(-0.1, -0.075, up_), mix(py + 0.12 + dab, X[16] - 0.13, up_), mix(pz - 0.1, X[17] + 0.21, up_), amt); hand(15, 0.17, py + 0.05, pz - 0.11, amt * 0.9) }
      }
      if (!props && amt > 0.01 && !far && !job) {
        if (act === ACT.tray) hand(25, -0.2, X[1] + 0.2, 0.3, amt)
        else if (act === ACT.run) {
          // The forward arm opposes the leading foot. Elbows trail the
          // rib cage, hands rise and move gently inwards on the upswing.
          for (const [b,d] of [[15,1],[25,-1]]) {
            const swing = Math.cos(step+.473)*d
            hand(b,d*(.184+.041*swing),X[1]+.187-.108*swing,
              .182-.178*swing,amt,null,[d*.23,-.59,-.81])
          }
        }
        else if (act === ACT.type) for (const [b, d] of [[15, 1], [25, -1]]) hand(b, d * (0.11 + 0.02 * Math.sin(t * 3 + beat + d)), X[1] + 0.16 + 0.006 * Math.sin(t * 13 + d * 2 + beat), 0.36, amt);
        else if (act === ACT.bike) for (const [b, d] of [[15, 1], [25, -1]]) hand(b, d * 0.2, X[1] + 0.22, 0.5, amt)
        else if (act === ACT.style) for (const [b, d] of [[15, 1], [25, -1]]) hand(b, d * (0.12 + 0.05 * Math.sin(t * 1.7 + beat + d)), 1.22 + 0.06 * Math.sin(t * 1.3 + d + beat), 0.42 + 0.05 * Math.sin(t * 2.1 + d), amt * 0.9)
      }
      // into the scene, and into the list the graphics card reads
      if (water) {
        // Pivot at this actor's pelvis. A supine swimmer travels head first.
        const mid=X[1]*s, weight=water.active
        const yaw=a + (swim.lie<0 ? Math.PI*soft(.0,.96,weight) : 0)
        const vertical=mix(y+mid,swim.y+s*(water.height+water.rise),water.dip)
        Q.setFromEuler(E.set(water.pitch,yaw,0)).multiply(Q2.setFromAxisAngle(UP,water.roll*.56))
        P.set(-X[0]*s*o.wide,-mid,-X[2]*s*o.wide).applyQuaternion(Q)
        P.x+=x; P.y+=vertical; P.z+=z
        M.compose(P,Q,S.set(s*o.wide,s,s*o.wide))
        film?.water?.wake(water, X, M, swim.y, a, k, beat)
      }
      else if (bed && bed.lift > 0) {
        // Rotate around the seated hips, never the feet. Motion clips
        // differ in height; bed and pillow stay put through the blend.
        const u = bed.lift, width = s*o.wide
        Q.setFromEuler(E.set(tilt,a,0))
        P.set(-X[0]*width,-X[1]*s,-X[2]*width).applyQuaternion(Q)
        P.y += bed.height+m.depth*width
        P.multiplyScalar(u)
        P.x += x; P.y += y; P.z += z
        M.compose(P,Q,S.set(width,s,width))
      } else { Q.setFromEuler(E.set(tilt, a, 0)); M.compose(P.set(x, y, z), Q, S.set(s * o.wide, s, s * o.wide)) }
      let at = n * WIDE * 4
      skin(data, at, M, X, W, m.skin, list)
      if (m.tailored) tension(m,data,at)
      if (m.hand) skinHandles(data,at,M,job?.handles)
      film?.onPose?.(p,m,data,at,lod,X,W)
      if (salon && sit > .94) headFrame(p,m,data,at,x,y,z,a)
      if (bed?.treatment && bed.flat > .93) {
        if (!far) shoulders(p,m,data,at,x,y,z,a)
        blankets?.draw(p,m,data,at,x,y+bed.height,z,a)
      }
      at += 102 * 4; if (o.staff) { data[at] = o.staff.r; data[at + 1] = o.staff.g; data[at + 2] = o.staff.b; data[at + 3] = 1 } else { data[at] = o.turn; data[at + 3] = 0 } data[at + 4] = o.tone; data[at + 5] = o.legs; data[at + 6] = k * who.k; data[at + 8] = water ? .08 : service ? .17 : o.smile*(.81+.175*breathe)+.17*speech
      const syllable = .411+.235*Math.sin(own*22.2)+.21*Math.sin(own*31.4)+.136*Math.cos(own*15.3)
      if (job?.smile != null) data[at + 8] = job.smile
      const chew = act === ACT.eat ? .15*amt*Math.max(0,Math.sin(own*8.07)) : 0
      data[at + 9] = water ? .34*water.inhale : .612*speech*Math.max(0,syllable)+chew
      data[at + 7] = swim?.dip || 0
      data[at + 10] = beat
      data[at + 11] = bed && bed.back < .2 ? soft(.45,.95,bed.flat) : salon==='basin' ? soft(.67,.98,sit) : 0
      data[at+12] = job?.handleRadius ?? swim?.y ?? 0
      data[at+13] = swim?.dip || 0
      data[at+14] = o.bare ? 1 : o.kit || 0
      const l = who.L[lod]; l.who.array[l.n++] = n++; drawn[lod]++
      if (far || k * who.k < 0.9 || amt < 0.4) return; { const e = see?.lens; if (e && Math.hypot(x - e.x, Math.max(0, Math.abs(y + 1 - e.y) - 1), z - e.z) < .72) return }  // what they hold goes when they do, right in front of the lens
      if (props) {
        for (const prop of props) {
          M3.compose(prop.at, prop.q, S.setScalar(prop.scale)).premultiply(M)
          if (held[prop.name]) give(held[prop.name], M3)
          else ware.put(prop.name, M3, prop.a)
        }
        return
      }
      if (job?.hold && amt > 0.6) for (const h of job.hold) carry(h.name, h.at[0] / s, h.at[1] / s, h.at[2] / s, h.tilt || 0, h.spin || 0, h.roll || 0, h.size || 1, h.a)
      if (card) carry('menu', 0, card[0], card[1], -card[2], Math.PI, 0, 1)
      if (act === ACT.eat && place && food && amt > 0.6) { const px = X[81] + 0.02, py = X[82] - 0.01, pz = X[83] + 0.06; if (FINGER.has(food)) carry(food, px + 0.03, py, pz, 0, 0, 0, 0.7); else { S.set(mix(0.02, X[15], fork), mix(place.y / s + 0.02, X[16] + 0.045, fork), mix(place.d / s, X[17] + 0.1, fork)); P.set(px, py, pz); M2.lookAt(S, P, UP); Q.setFromRotationMatrix(M2); M3.compose(P, Q, ONE).premultiply(M); ware.put('fork', M3) } }
      if (amt > 0.5 || (act === ACT.drink && place)) { if (act === ACT.drink) hold(drink, 27, 0.085, M, 0, cupCol); else if (act === ACT.phone) hold(held.phone, 27, 0.085, M, 1); else if (act === ACT.tray) hold(held.tray, 27, 0.06, M, 2, load) }
    },
    end() { ware.end(); for (const o of cast.values()) if (o.L) for (const l of o.L) { l.g.instanceCount = l.n; l.mesh.visible = l.n > 0; send(l.n, l.who) } for (const c of Object.values(held)) { c.visible = c.count > 0; send(c.count, c.instanceMatrix) } if (n) { tex.needsUpdate = true } },
    get failed() { return [...cast.keys()].filter(id => cast.get(id).failed) },
    get count() { return all }, get drawn() { return drawn }, get waiting() { return [...cast.values()].filter((o) => !o.m && !o.failed).length },
  }
  // puts something in a hand: out along the palm, kept level (a cup tips as it nears the mouth; a phone faces its owner)
  function carry(name, x, y, z, tilt, spin, roll, size, a) { M3.compose(P.set(x, y, z), Q.setFromEuler(E.set(tilt, spin, roll)), Array.isArray(size) ? S.fromArray(size) : S.setScalar(size)).premultiply(M); ware.put(name, M3, a) }
  function hold(c, b, out, body, kind, more) {
    const i = b * 4, x = W[i], y = W[i + 1], z = W[i + 2], w = W[i + 3], dx = 1 - 2 * (y * y + z * z), dy = 2 * (x * y + z * w), dz = 2 * (x * z - y * w), nx = 2 * (x * y - z * w), ny = 1 - 2 * (x * x + z * z), nz = 2 * (y * z + x * w), side = 0.035; P.set(X[b * 3] + dx * out + nx * side, X[b * 3 + 1] + dy * out + ny * side, X[b * 3 + 2] + dz * out + nz * side)
    if (kind === 1) { M2.lookAt(P, S.set(X[15], X[16] + 0.08, X[17] + 0.05), UP); Q.setFromRotationMatrix(M2) } else if (kind === 0) Q.setFromEuler(E.set(-1.1 * soft(0.24, 0.12, Math.hypot(P.x - X[15], P.y - X[16] - 0.04, P.z - X[17] - 0.1)), 0, 0)); else {
      if (film) {
        // The tray rests on the palm. Sideways offsets for cups would
        // change its height as the wrist turns during a walking cycle.
        P.x = X[b * 3] + dx * .076
        P.y = X[b * 3 + 1] + dy * .076 + .035
        P.z = X[b * 3 + 2] + dz * .076
      } else P.y += .05
      Q.identity()
    }
    // glasses are held by the stem or the middle, not the foot
    if (kind === 0) { P.sub(S.set(0, GRIP[c] || 0.05, 0).applyQuaternion(Q)); M3.compose(P, Q, ONE).premultiply(body); return ware.put(c, M3, more) }
    M3.compose(P, Q, ONE).premultiply(body); give(c, M3); if (kind === 2 && more) { const tx = P.x, ty = P.y + 0.01, tz = P.z; if (more.food) { carry('plate', tx + 0.03, ty, tz - 0.02, 0, 0, 0, 1); carry(more.food, tx + 0.03, ty + 0.011, tz - 0.02, 0, 0, 0, 1) } if (more.drink) carry(more.drink, tx - 0.1, ty, tz + 0.07, 0, 0, 0, 1) }
  }
}
const GRIP = { red: 0.1, white: 0.1, empty: 0.1, spritz: 0.12, martini: 0.08, flat_white: 0.035, latte: 0.055, beer: 0.075, paper_cup: 0.055 }
const cross = new THREE.Vector3(), Q2 = new THREE.Quaternion(), M2 = new THREE.Matrix4(), M3 = new THREE.Matrix4(), UP = new THREE.Vector3(0, 1, 0), ONE = new THREE.Vector3(1, 1, 1), c_sit = (m) => (m.sat ??= m.hip[m.clip.sit_chair_idle.at * 3 + 1])
const tinted = (list) => { const P = [], N = [], K = [], I = []; for (const [g, h] of list) { const c = C(h), p = g.attributes.position, n = g.attributes.normal, b = P.length / 3; for (let i = 0; i < p.count; i++) { P.push(p.getX(i), p.getY(i), p.getZ(i)); N.push(n.getX(i), n.getY(i), n.getZ(i)); K.push(c.r, c.g, c.b) } for (let i = 0; i < g.index.count; i++) I.push(b + g.index.getX(i)); g.dispose() } const o = new THREE.BufferGeometry(); o.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); o.setAttribute('normal', new THREE.Float32BufferAttribute(N, 3)); o.setAttribute('color', new THREE.Float32BufferAttribute(K, 3)); o.setIndex(I); return o }
const phone = () => tinted([[new THREE.BoxGeometry(0.072, 0.145, 0.009), '#1b1c20'], [new THREE.BoxGeometry(0.064, 0.13, 0.002).translate(0, 0, 0.0055), '#6f8fb0']])
const tray = film => tinted(film ? [
  [new THREE.CylinderGeometry(.188,.18,.018,48), '#302a26'],
  [new THREE.CylinderGeometry(.178,.18,.002,48).translate(0,.009,0), '#211e1d'],
  [new THREE.TorusGeometry(.186,.003,5,48).rotateX(Math.PI/2).translate(0,.01,0), '#bc9b64'],
] : [[new THREE.CylinderGeometry(.19,.18,.018,24), '#2e2a27']])

// Soft shadows under everything that moves, so the big shadow picture doesn't have to be redrawn every frame. long: stretched away from the sun.
// lit: a venue's street. The light from car lamps is laid on the ground the same way, and both multiply what's already there, so road paint, gravel and lamplight show through and a shadow never brightens a dark street.
// Without it they're a plain dark colour laid over the ground, which the outdoor engine's tone and exposure are tuned to; that one has no lamps to draw.
// shape: -1 box, 0 round, 2 to 2.3 the four lengths of a headlamp beam, 3 ripple, 4 tail lamps. rise: how much higher the far end is than the near one.
export const BEAM = [0, 4, 9, 15, 24]
export function shades(scene, keep, max = 1200, lit = false) {
  const g = keep(new THREE.PlaneGeometry(1, 1).rotateX(-Math.PI / 2)), kind = new THREE.InstancedBufferAttribute(new Float32Array(max * 2), 2); kind.setUsage(THREE.DynamicDrawUsage); g.setAttribute('kind', kind)
  const mt = keep(new THREE.ShaderMaterial({
    transparent: true, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -4,
    // ground * (1 + rgb - a): a shadow has a, a light has only rgb
    ...(lit && { blending: THREE.CustomBlending, blendSrc: THREE.DstColorFactor, blendDst: THREE.OneMinusSrcAlphaFactor, blendSrcAlpha: THREE.ZeroFactor, blendDstAlpha: THREE.OneFactor }),
    vertexShader: 'attribute vec2 kind; varying vec2 vK; varying vec2 vU; void main(){ vK = kind; vU = uv * 2. - 1.; gl_Position = projectionMatrix * viewMatrix * instanceMatrix * vec4(position, 1.); }',
    fragmentShader: /* glsl */ `varying vec2 vK; varying vec2 vU;
      float bell(float x) { return exp(-x*x); }
      void main() {
        float r = length(vU), s = vK.y;
        if (s > 3.5) { gl_FragColor = vec4(vec3(1.5,.07,.03)*vK.x*bell(vU.x*1.7)*smoothstep(1.,.2,-vU.y)*smoothstep(1.,.7,vU.y),0.); return; }
        if (s > 2.5) { float w = smoothstep(.7,.86,r)*(1.-smoothstep(.9,1.,r))+.45*smoothstep(.36,.5,r)*(1.-smoothstep(.54,.64,r)); gl_FragColor = vec4(vec3(.93,.99,1.)*vK.x*w*3.2,0.); return; }
        if (s > 1.5) {
          // d metres ahead of the lamps, x to the side: two lobes that spread and run together, brightest a few metres out
          float i = floor((s-2.)*10.+.5), n = i < .5 ? 0. : i < 1.5 ? ${BEAM[1]}. : i < 2.5 ? ${BEAM[2]}. : ${BEAM[3]}., f = i < .5 ? ${BEAM[1]}. : i < 1.5 ? ${BEAM[2]}. : i < 2.5 ? ${BEAM[3]}. : ${BEAM[4]}.;
          float d = mix(n,f,.5-.5*vU.y), x = vU.x*5.5, w = .46+.19*d;
          float light = (bell((x-.66)/w)+bell((x+.66)/w))*smoothstep(.35,3.7,d)*exp(-max(0.,d-3.7)/6.4)*(1.-smoothstep(16.,24.,d))*(1.-smoothstep(4.1,5.4,abs(x)));
          gl_FragColor = vec4(vec3(1.,.91,.74)*vK.x*light,0.); return;
        }
        vec2 q = 1.-smoothstep(vec2(.62),vec2(1.),abs(vU)); float a = vK.x*(s < -.5 ? q.x*q.y : 1.-smoothstep(.25,1.,r));
        gl_FragColor = vec4(${lit ? 'vec3(.27,.285,.32)*a' : 'vec3(.005,.006,.008)'},a);
      }` }))
  const mesh = new THREE.InstancedMesh(g, mt, max); mesh.frustumCulled = false; mesh.count = 0; mesh.renderOrder = 1; mesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage); scene.add(mesh); let n = 0, see = null
  return {
    begin(view) { n = 0; see = view },
    // angle: a turn about the upright, or a whole rotation for a shadow lying on a slope
    draw(x, y, z, w, l, angle, dark, shape = 0, rise = 0) {
      if (n >= max || dark < 0.01 || (see && !see(x, y, z, (w + l) * 0.71))) return
      const rotation = angle?.isQuaternion ? angle : Q.setFromEuler(E.set(0, angle, 0))
      M.compose(P.set(x, y, z), rotation, S.set(w, 1, l))
      if (rise) M.elements[9] = rise
      mesh.setMatrixAt(n, M)
      kind.setXY(n, dark, shape)
      n++
    },
    end() { mesh.count = n; mesh.visible = n > 0; send(n, mesh.instanceMatrix, kind) },
  }
}
