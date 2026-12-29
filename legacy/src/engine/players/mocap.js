// See figures/capture.py and figures/fairway.py. The body targets and
// club share a timeline. The renderer samples at its own frame rate.
import { Vector3, Quaternion, Euler } from 'three'
import raw from './captures.json' with { type: 'json' }
import round from './round.json' with { type: 'json' }
import { clamp, lerp, soft } from '../shared.js'
import { IMPACT } from '../ball.js'

export { IMPACT }
export const drives = ['64_01', '64_08']
export const putts = ['64_12', '64_15']
export const hasChip = Boolean(raw.chip)
const V = (...args) => new Vector3(...args)
const rotate = (x, y, z) => new Quaternion().setFromEuler(new Euler(x, y, z, 'YXZ'))
const clips = new Map()

function read(key) {
  if (clips.has(key)) return clips.get(key)
  const { hz, count, impact, data } = round[key] ?? raw[key]
  const binary = atob(data)
  const view = new DataView(Uint8Array.from(binary, (ch) => ch.charCodeAt(0)).buffer)
  if (binary.length !== 53 * 2 * count) throw new Error('Invalid motion data for ' + key)
  const samples = Float32Array.from({ length: 53 * count }, (_, i) => view.getInt16(2 * i, true) / 8192)
  const take = { hz, count, impact, samples }
  clips.set(key, take)
  return take
}

function sample(clip, n) {
  const { count, samples } = clip
  n = clamp(n, 0, count - 1)
  const i = Math.min(Math.floor(n), count - 2),
    u = n - i
  const field = (j) => lerp(samples[53 * i + j], samples[53 * (i + 1) + j], u)
  const point = (j) => V(field(j), field(j + 1), field(j + 2))
  const rot = (j) => new Quaternion(field(j), field(j + 1), field(j + 2), field(j + 3)).normalize()
  const foot = (j) => Array.from({ length: 7 }, (_, k) => field(j + k))
  return {
    skull: point(47),
    shoulders: point(50),
    root: point(0),
    hips: rot(3),
    chest: rot(7),
    eyes: rot(11),
    left: foot(15),
    right: foot(22),
    wrists: [point(41), point(44)],
    elbows: [point(29), point(32)],
    hands: point(35),
    dir: point(38).normalize(),
  }
}

// The optical recordings finish with the golfer watching the ball.
// Ease the club back outside the torso for a continuous practice loop.
function reset(pose, start, k) {
  const lift = Math.sin(k * Math.PI)
  for (const name of ['hips', 'chest', 'eyes']) pose[name].slerp(start[name], k)
  for (const [i, w] of pose.wrists.entries()) w.lerp(start.wrists[i], k)
  for (const name of ['root', 'hands', 'skull', 'shoulders']) pose[name].lerp(start[name], k)
  for (const name of ['left', 'right']) pose[name] = pose[name].map((v, i) => lerp(v, start[name][i], k))
  const swing = 0.012
  // Clear the turf during the return. Swinging out horizontally instead
  // would stretch the trail hand away from the grip on uphill lies.
  pose.hover = 0.042 * lift
  pose.hands.x += lift * swing * 0.62
  pose.hands.z += lift * swing
  const arc = new Quaternion().setFromUnitVectors(pose.dir, start.dir)
  pose.dir.applyQuaternion(new Quaternion().slerp(arc, k))
  for (const [i, p] of pose.elbows.entries()) {
    p.lerp(start.elbows[i], k)
    p.z += lift * swing * 0.58
    pose.wrists[i].z += lift * swing
    pose.wrists[i].x += lift * swing * 0.62
  }
}

function aim(pose, x, y, z, weight) {
  if (weight <= 0) return
  const facing = V(0, 0, 1).applyQuaternion(pose.eyes)
  const delta = new Quaternion().setFromUnitVectors(facing, V(x, y, z).normalize())
  pose.eyes.premultiply(new Quaternion().slerp(delta, weight))
}

function betweenStrokes(pose, t, putt) {
  const period = putt ? 11 : 10.5
  const pre = t > 7 ? t - period : t
  const breath = Math.sin((pre * 2 * Math.PI * 3) / period)
  const rest = soft(-3.16, -2.1, pre) * (1 - soft(0.06, 0.42, pre))
  // Glance from the ball to the line before settling into the address.
  // Carry small breathing and weight movements over the loop boundary.
  const glance = soft(-2.15, -1.43, pre) * (1 - soft(-0.89, -0.19, pre))
  aim(pose, 0.914, putt ? -0.59 : -0.12, 0.39, glance)
  pose.root.x += rest * 0.0095 * breath
  pose.root.y += rest * 0.0042 * breath
  pose.chest.multiply(rotate(0.008 * rest * breath, 0.032 * glance, 0.012 * rest * breath))
  const waggle = rest * (0.51 + 0.49 * Math.cos(pre * 5.8))
  pose.hover = (pose.hover || 0) + (putt ? 0.003 : 0.016) * waggle
  pose.dir.applyAxisAngle(V(0, 0, 1), -(putt ? 0.007 : 0.034) * waggle)
}

// At the end of a captured drive the club springs back up from behind
// the lead shoulder. Keep tracking it over the shoulder and into the
// player's line of sight, then bring it down in front of the sternum.
// These are recovery controls for the two-handed grip, in metres.
function recover(p, start, t) {
  const settle = soft(4.02, 5.54, t),
    lower = soft(4.28, 5.96, t)
  const address = soft(5.92, 8.09, t)
  const unwind = soft(5.99, 7.72, t)
  const place = (v, dst, s = settle) => v.lerp(V(...dst), s)
  place(p.root, [0.199, -0.01, 0.031])
  place(p.skull, [0.239, 1.68, 0.121])
  place(p.shoulders, [0.223, 1.525, 0.086])
  p.hips.slerp(rotate(0.038, 1.108, 0), settle)
  p.chest.slerp(rotate(-0.014, 1.365, -0.039), settle)
  p.eyes.slerp(rotate(-0.23 + 0.196 * soft(4.21, 6.74, t), 1.492, 0.047), settle)
  const arc = Math.sin(Math.PI * lower)
  const down = Math.sin(Math.PI * address)
  place(p.hands, [0.561, 1.086, 0.096], lower)
  p.hands.addScaledVector(V(0.222, 0.121, -0.096), arc)
  const across = V(...[0.275, 0.019, -0.961])
  // Let the shaft trail the wrists on the way down. Swing the tip above
  // the player instead of taking a shortcut through the back of the head.
  const carry = soft(4.267, 5.928, t)
  place(p.dir, [0.87, 0.475, 0.118], carry)
  p.dir.addScaledVector(V(0.11, 0.816, -0.123), Math.sin(Math.PI * carry)).normalize()
  for (const [i, side] of [1, -1].entries()) {
    const wrist = p.wrists[i]
    place(wrist, [0.499 - 0.037 * side, 1.14 - 0.019 * side, 0.082], lower)
    wrist.addScaledVector(across, 0.056 * side * lower).addScaledVector(V(0.263, 0.064, -0.091), arc)
    const elbow = p.elbows[i]
    place(elbow, i === 0 ? [0.289, 1.199, -0.111] : [0.264, 1.18, 0.294], lower)
    elbow.addScaledVector(V(0.146, 0.012, -0.02), arc)
  }
  for (const name of ['left', 'right']) {
    const foot = p[name]
    for (let i = 0; i < foot.length; i++) foot[i] = lerp(foot[i], start[name][i], unwind)
  }
  for (const name of ['hips', 'chest']) p[name].slerp(start[name], unwind)
  p.eyes.slerp(start.eyes, soft(6.25, 7.57, t))
  for (const name of ['root', 'skull', 'shoulders']) p[name].lerp(start[name], unwind)
  const reach = V(0.095, 0.002, 0.179).multiplyScalar(down)
  p.hands.lerp(start.hands, address).add(reach)
  for (let i = 0; i < 2; i++) {
    p.wrists[i].lerp(start.wrists[i], address).add(reach)
    p.elbows[i].lerp(start.elbows[i], address).addScaledVector(reach, 0.67)
  }
  p.dir
    .lerp(start.dir, address)
    .addScaledVector(V(0.18, 0.028, 0.315), down)
    .normalize()
  p.hover = 0.082 * down
}

export function recorded(t, putt = false, key = (putt ? putts : drives)[0]) {
  const clip = read(key)
  const n = clip.impact + (t - IMPACT) * clip.hz
  const chip = key === 'chip' || key === 'pitch'
  putt ||= key === 'putt'
  const drive = !chip && !putt
  const end = putt ? Math.min(clip.count - 1, clip.impact + 186) : clip.count - 1
  // Decelerate over the last few captured frames. The performer is
  // still moving when the cameras cut. Preserve the incoming velocity.
  const tail = drive ? 0.107 * clip.hz : putt ? 0.057 * clip.hz : 0
  const remaining = clamp((end + tail - n) / (2 * tail || 1))
  const position = n >= end - tail ? end - tail * remaining * remaining : Math.max(0, n)
  const pose = sample(clip, position)
  if (Object.hasOwn(round, key)) {
    pose.mixamo = true
    // Setup and address share a stance, but have their own movements
    // before the shot. Return to the first frame of that same sequence.
    const home = sample(clip, Math.max(0, clip.impact - IMPACT * clip.hz))
    if (putt && t > 5.23) reset(pose, home, soft(5.23, 7.82, t))
    if (!putt && t > 4.02) recover(pose, home, t)
    if (t > 7 || t < 0.42 || (key === 'pitch' && n <= 0)) betweenStrokes(pose, t, putt)
    // Offset from the middle finger joints to the centre of the grip.
    // The strike constraint takes over when the club reaches the grass.
    const low = (1 - soft(0.79, 1.21, pose.hands.y)) * (1 - soft(0.22, 0.71, Math.abs(pose.hands.x)))
    const offset = V(0, putt ? 0.017 : -0.023, putt ? 0.012 : -0.02).multiplyScalar(low)
    pose.hands.add(offset)
    for (const wrist of pose.wrists) wrist.add(offset)
    // Leave the last part of the gaze to the eyes instead of making
    // the brim point directly at the ball.
    const facing = V(0, 0, 1).applyQuaternion(pose.eyes)
    pose.eyes.multiply(rotate(-0.313 * soft(0.55, 0.98, -facing.y), 0, 0))
  } else {
    if (drive && t > 4.02) recover(pose, sample(clip, 0), t)
    if (chip && position > end - 55) reset(pose, sample(clip, 0), soft(end - 55, end, position))
    if (putt && position === end && t > 5.23) reset(pose, sample(clip, 0), soft(5.23, 7.029, t))
    if (!chip) betweenStrokes(pose, t, putt)
  }
  pose.chip = chip
  pose.putt = putt
  pose.take = key
  return pose
}

// The rig has two torso links between the pelvis and the neck. Spread
// measured chest motion over them. The head uses its own marker cluster.
// Protract the collarbone that reaches across the chest on each side.
export function body(p, t) {
  const { hips, chest, eyes, root } = p
  const torso = [hips, hips, hips.clone().slerp(chest, 0.626), hips.clone().slerp(chest, 0.894), chest, eyes]
  const joints = torso.map((q, i) => (i === 0 ? q : q.clone().multiply(torso[i - 1].clone().invert())))
  for (const side of [1, -1]) {
    const hinge = V(side, 0, 0).applyQuaternion(chest)
    const across = soft(0.04, 0.88, hinge.z)
    const transfer = soft(0.94, 1.53, p.hands.y)
    const lift = side > 0 && !p.putt && !p.chip ? 0.267 : 0.105
    const q = rotate(
      0,
      -side * (0.657 + 0.181 * across - 0.272 * transfer),
      side * lift * (1 - transfer) * (1 - 0.85 * soft(0.065, 0.21, p.hands.x)),
    )
    joints[side === 1 ? 14 : 24] = chest.clone().multiply(q).multiply(chest.clone().invert())
  }
  function centreUpperBody({ X, W, m }) {
    // A frame formed from shoulder markers loses the component of lateral
    // lean along the shoulder line. Recover it from the marker centres,
    // preserving link lengths and the independent gaze measurement.
    const armLift = soft(1.05, 1.54, p.hands.y)
    if (!armLift || p.chip || p.putt) return
    const pivot = V().fromArray(X, 3),
      head = V().fromArray(X, 15)
    const r = new Quaternion()
    const marker = m.cap ? V(0, m.cap[4] - 39, m.cap[3]).multiplyScalar(0.001) : V(0, m.hi[1] - 0.139, 0.026)
    const inv = m.rest[5].inv
    const pos = marker.clone()
    marker.set(...[0, 4, 8].map((i) => inv[i] * pos.x + inv[i + 1] * pos.y + inv[i + 2] * pos.z + inv[i + 3]))
    marker.applyQuaternion(r.fromArray(W, 20))
    const measured = head.clone().add(marker)
    const mid = V().fromArray(X, 45).lerp(V().fromArray(X, 75), 0.5)
    const delta = p.skull.clone().sub(measured).lerp(p.shoulders.clone().sub(mid), 0.235)
    const smaller = clamp((0.56 - m.arm[0] - m.arm[1]) / 0.067) * soft(0.067, 0.214, root.x)
    delta.x -= 0.048 * smaller
    delta.z += 0.028 * smaller
    delta.y = 0
    const arm = head.sub(pivot)
    const aim = arm.clone().addScaledVector(delta, armLift)
    aim.y = Math.sqrt(Math.max(0.01, arm.lengthSq() - aim.x * aim.x - aim.z * aim.z))
    const bend = new Quaternion().setFromUnitVectors(arm.normalize(), aim.normalize())
    for (const bone of [1, 2, 3, 4, 5, 14, 15, 24, 25]) {
      V()
        .fromArray(X, 3 * bone)
        .sub(pivot)
        .applyQuaternion(bend)
        .add(pivot)
        .toArray(X, 3 * bone)
      if (bone !== 5)
        r.fromArray(W, 4 * bone)
          .premultiply(bend)
          .toArray(W, 4 * bone)
    }
  }
  const room = (1 - soft(0.095, 0.37, Math.abs(p.hands.x))) * (1 - soft(0.86, 1.18, p.hands.y))
  const approach = p.putt
    ? 1
    : p.chip
      ? 1 - soft(0.143, 0.263, p.hands.z)
      : soft(0.086, 0.45, Math.abs(t - IMPACT))
  const back = (p.putt ? 0.038 : p.chip ? 0.061 : 0.065) * room * approach - root.z
  return {
    joints,
    centreUpperBody,
    stance: { feet: [p.left, p.right], shift: root.x, back, drop: -root.y - 0.02 },
  }
}

export function span(key) {
  const { count, impact, hz } = read(key)
  return { seconds: (count - 1) / hz, contact: impact / hz }
}

export function gesture(key, seconds) {
  const clip = read(key)
  return sample(clip, seconds * clip.hz)
}

// In a single take, give the golfer one approach, strike and follow
// through. Extend only the waiting period before the original recording.
// This avoids replaying the entire practice loop as the lens moves in.
export function strokeClock(time, take, phase, action) {
  if (!action || action.take !== take) return phase
  // An interactive replay can pause or seek while the weather, trees
  // and other groups keep moving on the world's own clock.
  const t = action.clock ?? time - action.zero
  return t >= -0.36 ? t : -0.36 + 2.37 * Math.expm1((t + 0.36) / 2.37)
}

// Only the airborne ball uses the director's speed ramp. The golfer
// swings through impact in real time, even when seeking the live replay.
export function ballAge(t, take, action) {
  const seconds = t - IMPACT
  return seconds > 0 && action?.take === take && action?.flight ? action.flight(seconds) : seconds
}

// Share the phase of the looping approach shot with the film's edit list.
export function pitchTime(time) {
  return time % 10.5
}
const chipSpan = hasChip ? span('chip') : null
export function chipTime(time) {
  if (!chipSpan) return time
  const lead = chipSpan.contact - IMPACT
  const cycles = Math.floor((time + lead) / chipSpan.seconds)
  return time - cycles * chipSpan.seconds
}
