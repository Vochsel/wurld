// From the repository root, after installing web dependencies and syncing Teven:
//   node web/scripts/fairway-motion.mjs [--check]
// Reuse the site's marker, grip, leg and club solvers at bake time. The
// portable result needs only WURLD's standard clip reader and skinning.
import { readFileSync, writeFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import { inflateSync } from 'node:zlib'
import assert from 'node:assert/strict'

// Use the site's installed Three even in a checkout with no legacy/node_modules.
const fileAt = path => new URL('../../' + path, import.meta.url)
const web = fileAt('web/package.json').href
registerHooks({
  resolve(name, ctx, next) {
    return next(name, name === 'three' || name.startsWith('three/') ? { ...ctx, parentURL: web } : ctx)
  },
})
const source = name => import(fileAt('legacy/src/' + name + '.js'))
const THREE = await import('three')
const { people, ACT, outfit } = await source('kit/life/people')
const { strokePose, IMPACT, radius, teedCentre, puttDuration, puttLength } = await source('engine/swing')
const { dice, soft } = await source('engine/shared')
const { watching } = await source('engine/players/company')
const { equipment } = await source('engine/players/clubs')
const v = (...a) => new THREE.Vector3(...a)
const q = () => new THREE.Quaternion()

// The solver needs joint data and shoe vertices only. Its browser loader
// asks for portrait textures as well, which never enter the pose.
globalThis.fetch = async src => {
  assert.match(src, /^\/people\/(male|female|Fairway_0[1345])\.(bin|webp)$/)
  return new Response(src.endsWith('.bin') ? readFileSync(fileAt('legacy/public' + src)) : null)
}
globalThis.createImageBitmap = async () => ({})

// Bilinear height at each contact (hf_project, linear). The
// constant 30 mm turf lift cancels between actor, ball and foot targets.
const file = readFileSync(fileAt('library/places/teven/survey/terrain.bin'))
assert.equal(file.toString('utf8', 0, 4), 'WGD1')
const n = file.readUInt32LE(4), terrain = inflateSync(file.subarray(12))
assert.equal(file.readFloatLE(8), n)
function height(x, z) {
  const u = x + (n - 1) / 2, w = z + (n - 1) / 2
  const i = Math.floor(u), j = Math.floor(w), a = u - i, b = w - j
  const h = d => terrain.readFloatLE(4 * (i + j * n + d))
  return (h(0) * (1 - a) + h(1) * a) * (1 - b) + (h(n) * (1 - a) + h(n + 1) * a) * b
}

const { nodes } = JSON.parse(readFileSync(fileAt('library/places/teven/place.json')))
function station(putt, observer) {
  const index = nodes.people.inputs.geometry.indexOf(observer?.name ?? (putt ? 'putter' : 'driver'))
  const row = nodes.people_at.params.points.split(',').map(s => s.trim().split(/\s+/).map(Number))
  const [x, z, angle, size] = row.find(p => p[4] === index)
  const a = (180 - angle) * Math.PI / 180, dx = Math.cos(a), dz = -Math.sin(a)
  const ground = (u, w) => height(x + u * dx - w * dz, z + u * dz + w * dx) - height(x, z)
  const offset = putt ? .64 : .906
  const ball = ((putt ? radius : teedCentre) + ground(0, offset * size)) / size
  const look = { ...outfit(dice(27)), id: putt ? 'Fairway_03' : 'Fairway_01', size, wide: 1 }
  if (observer) {
    look.id = 'Fairway_' + nodes[observer.name].params.character.split('/')[1]
    look.beat = observer.beat
  }
  return { player: observer ? { look, hole: 9, ...observer } : { look }, ground, offset, ball, putt, x, z, a, dx, dz, size }
}

// The seeded pair for the ninth in golf.js. The first observer has a hand
// on his hip, the second keeps her left arm relaxed. Keep their own phases.
const observers = [
  { name: 'ninth_hip', i: 1, off: 4.9847282, beat: 2.3785946 },
  { name: 'ninth_rest', i: 2, off: 5.2173616, beat: 1.2889618 },
]
function observe(site, seconds) {
  const { x, z, a, size, player, ground } = site
  const [bx, bz] = nodes.ball_at.params.points.split(' ').map(Number)
  const { dx, dz } = station(true)
  const age = Math.max(0, seconds - 140 / 120 - .14 - .07 * player.i)
  const u = Math.min(1, age / puttDuration)
  const run = (puttLength - .04) * u * (2 - u) * soft(0, .24, age)
  const tx = bx + dx * run, tz = bz + dz * run
  const delta = Math.atan2(tx - x, tz - z) - a
  const azimuth = Math.atan2(Math.sin(delta), Math.cos(delta))
  const elevation = Math.atan2(height(x, z) + 1.631 * size - height(tx, tz) - radius, Math.hypot(tx - x, tz - z))
  return watching(player, seconds, azimuth, elevation, true, (u, w) => ground(u * size, w * size) / size)
}

// The observers also need open hands on the veranda. Fit their six
// existing right-finger bones to the source grip in handle space. The
// centroid fixes each segment's position and its long axis fixes the curl.
function watchFingers(m, handle, X, W) {
  for (let b = 28; b < 34; b++) {
    const inv = new THREE.Matrix4().set(...m.rest[b].inv, 0, 0, 0, 1)
    const from = v(), to = v(), along = v()
    let total = 0
    m.hand.forEach((j, i) => {
      if (m.bone[j * 4] !== b) return
      const weight = m.grasp[i * 4 + 3] / 32767
      const bind = v(...m.lo.map((x, k) => x + m.pos[j * 3 + k] * (m.hi[k] - x) / 65535)).applyMatrix4(inv)
      const goal = v().fromArray(m.grasp, i * 4).multiplyScalar(.256 / 32767).applyMatrix4(handle)
      from.addScaledVector(bind, weight)
      to.addScaledVector(goal, weight)
      along.addScaledVector(goal, weight * bind.x)
      total += weight
    })
    assert(total > 0)
    from.divideScalar(total)
    along.addScaledVector(to, -from.x).normalize()
    const rotation = q().fromArray(W, 4 * b)
    const aim = q().setFromUnitVectors(v(1, 0, 0).applyQuaternion(rotation), along)
    // The outer fingers share a chain. Keep some bend from the original
    // hand pose to avoid separating the little finger from the others.
    const blend = b < 30 ? 1 : .54
    rotation.premultiply(q().slerp(aim, blend))
    rotation.toArray(W, 4 * b)
    const target = to.divideScalar(total).sub(from.applyQuaternion(rotation))
    v().fromArray(X, 3 * b).lerp(target, blend).toArray(X, 3 * b)
  }
}

// The observers also appear with empty hands elsewhere. Preserve their
// existing bind and compensate here for the source's clavicle offset, so
// the upper body follows the source palette while they hold a club.
function bindOffsets(m) {
  const world = []
  return m.move.up.map((parent, i) => {
    const { t, q: rotation, inv } = m.rest[i]
    const mat = new THREE.Matrix4().compose(v(...t), q().fromArray(rotation).normalize(), v(1, 1, 1))
    if (parent >= 0) mat.premultiply(world[parent])
    world.push(mat)
    return v().setFromMatrixPosition(mat).applyMatrix4(new THREE.Matrix4().set(...inv, 0, 0, 0, 1))
  })
}

// Keep the existing Teven edit. The drive has a 0.9 s takeaway to top and
// 0.3 s return. Ease smoothly through these landmarks in the CMU recording.
function phase(putt, t) {
  if (putt) return 1.27 * t
  const knots = [[-1.6, -1.95, .55], [-1.2, -1.615, 1.28], [-.30, -28 / 60, 1.43],
    [0, 0, 1.32], [.4, .47, 1.05], [1, .93, 0]]
  const i = knots.findIndex(row => row[0] >= t)
  const [a, x, u] = knots[i - 1], [b, y, w] = knots[i]
  const k = (t - a) / (b - a)
  return x + (y - x) * k * k * (3 - 2 * k) + (b - a) * k * (1 - k) * ((1 - k) * u - k * w)
}

// Use the same clubface as in the interactive renderer, including the
// measured roll of the wrists and the levelling of the sole near the turf.
// Only transforms are needed here. WURLD builds the club procedurally.
const equipmentParts = {}
const clubs = equipment({
  paint: g => g, merge: gs => gs[0], cyl: () => null, mat: name => name,
  many(g, name) {
    const part = { instanceMatrix: { count: 1 }, setMatrixAt(i, m) { this.matrix = m.clone() } }
    equipmentParts[name] = part
    return part
  },
})
function placement(c, putt) {
  clubs.begin()
  const kind = putt ? 'putter' : 'drive'
  clubs.draw(c, 0, 0, 0, 0, 1, kind)
  const head = equipmentParts[kind].matrix
  const face = q().setFromRotationMatrix(head)
  const tip = v().setFromMatrixPosition(head)
  // Aim the rigid shaft into the heel. A few centimetres of steel seat
  // inside the crown as the solver squares the face through impact.
  const heel = putt ? v(-.039, -.008, -.036) : v(-.051, -.003, -.029)
  const shaft = heel.applyQuaternion(face).add(tip).sub(c.hands).normalize()
  return { hands: c.hands, shaft, tip, face }
}

const tilt = angle => q().setFromAxisAngle(v(1, 0, 0), angle)
const yaw = angle => q().setFromAxisAngle(v(0, 1, 0), angle)

// Fairway has a narrower stance and a lower address than the capture suit.
// Hinge above the hips before the arm solve. The legs stay under the shoe
// solver and the gaze stays independent as the shoulders wind up.
function adapt(pose, time, putt) {
  const s = time - IMPACT
  const address = putt ? 1 : 1 - soft(-1.56, -.76, s)
  const bend = putt ? 1 : address + .38 * soft(-.41, -.12, s) * (1 - soft(-.02, .35, s))
  pose.stance.back += bend * (putt ? .029 : .046)
  pose.stance.feet.forEach((foot, i) => {
    foot[0] *= putt ? .68 : .93
    foot[1] += putt ? (i ? .018 : -.017) : -.005
    foot[2] += putt ? (i ? .18 : .30) : (i ? .24 : .17)
  })
  const centre = pose.centreUpperBody
  pose.centreUpperBody = ctx => {
    centre(ctx)
    const { X, W } = ctx
    const pivot = v().fromArray(X, 6) // Spine1
    const turn = yaw(.10 * bend).multiply(tilt((putt ? .45 : .60) * bend))
    const gaze = yaw((putt ? .46 : .10) * address).multiply(tilt((putt ? -.055 : .06) * address))
    for (const i of [2, 3, 4, 5, 14, 15, 24, 25]) {
      v().fromArray(X, 3 * i).sub(pivot).applyQuaternion(turn).add(pivot).toArray(X, 3 * i)
      q().fromArray(W, 4 * i).premultiply(i === 5 ? gaze : turn).toArray(W, 4 * i)
    }
  }

  // Retain the marker path at the business end. Refit the handle and both
  // wrist targets together, then run the original two-bone IK exactly once.
  const grasp = pose.grasp
  pose.grasp = ctx => {
    const targets = []
    grasp({ ...ctx, hand: (...args) => targets.push(args) })
    const { hands, dir, length, roll, take } = pose.club
    const tip = hands.clone().addScaledVector(dir, length)
    const before = putt ? 1 - soft(-.7, -.3, s) : 1 - soft(-1.60, -1.36, s)
    tip.x -= (putt ? .055 : .043) * before
    const delta = yaw(-(putt ? .105 : .138) * before).multiply(tilt((putt ? -.177 : -.014) * bend))
    const ray = dir.clone().applyQuaternion(delta)
    const span = putt ? .868 : 1.010
    // The hand markers reverse briefly where the strike constraint lets
    // go. Keep the measured head path and guide the handle through the
    // neighbouring positions four keys before and five keys after impact.
    if (!putt && Math.abs(s) < .056) {
      const u = (s + .056) / .112
      const guide = v(-.05, .852, .436).lerp(v(.425, .937, .255), u)
        .addScaledVector(v(.013, -.068, -.056), 4 * u * (1 - u))
      const steer = q().setFromUnitVectors(ray, tip.clone().sub(guide).normalize())
      steer.slerp(q(), soft(.019, .056, Math.abs(s)))
      delta.premultiply(steer)
      ray.applyQuaternion(steer)
    }
    const grip = tip.addScaledVector(ray, -span)
    pose.club = placement({ hands: grip, dir: ray, length: span, roll: roll.applyQuaternion(delta), take }, putt)
    delta.premultiply(q().setFromUnitVectors(ray, pose.club.shaft))
    for (const [bone, x, y, z, weight, hold, pole] of targets) {
      const wrist = v(x, y, z).sub(hands).applyQuaternion(delta).add(grip)
      hold[0].premultiply(delta)
      ctx.hand(bone, wrist.x, wrist.y, wrist.z, weight, hold, pole)
    }
  }
}

// Use the same draw callback as the film tests. Only the two explicit CMU
// takes are sampled. Keep the local poses at 120 Hz through impact.
let avatar, positions, quats
const film = { onPose(p, m, data, i, lod, X, W) {
  avatar = m
  positions = X.slice()
  quats = W.slice()
} }
const cast = people(new THREE.Scene(), x => x, { max: 2, film })
async function frame(site, elapsed, observer) {
  const { putt, offset, player, ground, ball } = site
  const t = observer ? elapsed : IMPACT + phase(putt, elapsed)
  const pose = observer ? observe(site, t) : strokePose(t, putt, offset, ball, putt ? '64_15' : '64_01')
  if (!observer) adapt(pose, t, putt)
  cast.clock.value = t
  for (let attempts = 0; attempts < 100; attempts++) {
    cast.begin(() => 2)
    cast.draw(player, 0, 0, 0, 0, { ground, act: ACT.use, amt: 1, use: { use: observer ? 'watch' : 'golf', pose } })
    cast.end()
    if (pose.club) {
      if (!observer) return { positions, quats, club: pose.club }
      watchFingers(avatar, pose.handles[1], positions, quats)
      const club = placement(pose.club, true)
      // The resting putter sits higher up the palm. Keep the same fitted
      // shaft length and seat the ferrule in the heel of the head.
      club.hands = club.tip.clone().add(v(-.039, -.008, -.036).applyQuaternion(club.face))
        .addScaledVector(club.shaft, -.855)
      return { positions, quats, club }
    }
    if (!cast.waiting) break
    await new Promise(resolve => setImmediate(resolve))
  }
  throw new Error('Failed to load ' + player.look.id)
}

// wurld-anim/src/pack.rs. Local joint transforms are stored track-major.
// The site solver rotates around the abdomen as the arms rise, moving the
// hip sockets relative to Spine. Preserve those translations when present.
const meta = {
  id: 'cmu/fairway', name: 'Fairway drive, putt and observers', licence: 'LicenseRef-CMU-Mocap (strokes), MIT (idle)',
  author: 'Carnegie Mellon University Graphics Lab, Microsoft, WURLD',
  source: 'CMU 64_01 and 64_15 via players/captures.json, observers via players/company.js. See library/motions/cmu/LICENCE.md.',
}
const helpers = ['L', 'R'].flatMap(side => [' Twist1', ' Twist2', ' Grip'].map(name => side + name))
const clips = [], parts = [], chunks = []
function part(name, type, values) {
  const data = Buffer.alloc(values.length * (type === 'f32' ? 4 : 2))
  values.forEach((x, i) => {
    assert(Number.isFinite(x))
    if (type === 'f32') data.writeFloatLE(x, i * 4)
    else data.writeInt16LE(Math.round(32767 * x), i * 2)
  })
  parts.push({ name, type, offset: chunks.reduce((n, b) => n + b.length, 0), count: values.length })
  chunks.push(data)
}

for (const [name, observer] of [['drive'], ['putt'], ...observers.map(p => [p.name, p])]) {
  const putt = name !== 'drive'
  const site = station(putt, observer)
  const impact = observer ? 0 : putt ? 140 : 188
  const rate = observer ? 12 : 120
  const keys = observer ? 55 : impact + 121
  const extra = observer ? [] : helpers
  const gripping = observer ? [27] : [17, 27]
  let offsets
  const rotations = [], translations = [], moves = []
  for (let f = 0; f < keys; f++) {
    const { positions, quats, club } = await frame(site, (f - impact) / rate, observer)
    const { hands, shaft, tip, face } = club
    if (observer) {
      const { ground, size } = site
      const clearance = tip.y - ground(tip.x * size, tip.z * size) / size
      assert(Math.abs(clearance - .020) < .001, 'Resting putter lifted from the green')
    } else if (f === impact) {
      assert(tip.distanceTo(v(0, site.ball, site.offset)) < .0001)
      assert(face.angleTo(q()) < .001)
    }
    function record(i, r, t, move) {
      rotations[i] ??= []
      translations[i] ??= []
      rotations[i].push(...r.normalize().toArray())
      translations[i].push(...t.toArray())
      moves[i] = Boolean(moves[i] || move)
    }
    const pos = i => v().fromArray(positions, i * 3)
    const rot = i => q().fromArray(quats, i * 4).normalize()
    for (const i of gripping) {
      const palm = v(.082, .025, 0).applyQuaternion(rot(i)).add(pos(i))
      const offset = palm.sub(hands)
      assert(Math.abs(offset.dot(shaft)) < .13 && offset.cross(shaft).length() < .001, 'Hand left the grip')
    }
    if (observer) {
      offsets ??= bindOffsets(avatar)
      offsets.forEach((p, i) => pos(i).add(p.clone().applyQuaternion(rot(i))).toArray(positions, i * 3))
    }
    avatar.move.up.forEach((parent, i) => {
      const inv = parent < 0 ? q() : rot(parent).invert()
      const t = parent < 0 ? pos(i) : pos(i).sub(pos(parent)).applyQuaternion(inv)
      record(i, inv.multiply(rot(i)), t, parent < 0 || i === 14 || i === 24 || t.distanceTo(v(...avatar.rest[i].t)) > .00001)
    })
    // Match the two distributed forearm rolls in kit/life/skin.js. Split
    // pronation from wrist flexion so the glove keeps its full diameter.
    const axis = v(.082, .025, 0).normalize()
    const into = v(-axis.y, axis.x, 0)
    for (const [side, wrist] of (observer ? [] : gripping).entries()) {
      const relative = rot(wrist - 1).invert().multiply(rot(wrist))
        .multiply(q().fromArray(avatar.rest[wrist].q).invert())
      const twist = 2 * Math.atan2(relative.x * Math.sign(relative.w), Math.abs(relative.w))
      const roll = THREE.MathUtils.clamp(twist, -1.86, 1.86) * (1 - soft(2.4, Math.PI, Math.abs(twist)))
      const first = avatar.move.bones.length + 3 * side
      record(first, tilt(.5 * roll), v(), false)
      record(first + 1, tilt(roll), v(), false)
      // Closed fingers are in the shaft frame. Pivot at the palm as the
      // lie changes, undoing the reference angle used in fairway.py.
      const rise = axis.clone().applyQuaternion(rot(wrist)).dot(shaft)
      const turn = (side === 0 ? -1 : 1) * (Math.asin(rise) - Math.asin(.436))
      record(first + 2, q().setFromAxisAngle(into, turn), v(), false)
    }
    const count = avatar.move.bones.length + extra.length
    record(count, q().setFromUnitVectors(v(0, 1, 0), shaft), hands, true)
    record(count + 1, face, tip, true)
  }
  const joints = [...avatar.move.bones, ...extra, 'Club', 'ClubHead']
  part('rotation' + clips.length, 'i16', rotations.flat())
  part('translation' + clips.length, 'f32', translations.filter((_, i) => moves[i]).flat())
  clips.push({ name, duration: (keys - 1) / rate, looped: false, joints, moves, keys })
}
const json = Buffer.from(JSON.stringify({ wurld: 1, kind: 'clips', meta, clips, parts }))
const header = Buffer.alloc(4 + Math.ceil(json.length / 4) * 4, 32)
header.writeUInt32LE(header.length - 4)
json.copy(header, 4)
const output = 'library/motions/cmu/fairway.wclips'
const bytes = Buffer.concat([header, ...chunks])
if (process.argv[2] === '--check') assert(readFileSync(fileAt(output)).equals(bytes), 'Stale ' + output)
else writeFileSync(fileAt(output), bytes)
console.log(output, bytes.length, 'bytes')
