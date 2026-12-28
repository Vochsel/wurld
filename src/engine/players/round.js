// Retarget the unencumbered Mixamo walk to a golfer pushing a trolley.
// All displacements are in the character's local, unscaled metre frame.
import { Euler, Matrix4, Quaternion, Vector3 } from 'three'
import { curved } from '../../kit/film/handling.js'
import { clamp, lerp, soft } from '../shared.js'
import { gesture } from './mocap.js'

const v = (...xyz) => new Vector3(...xyz)
const rot = (x, y, z) => new Quaternion().setFromEuler(new Euler(x, y, z, 'YXZ'))

// Convert independent measurements of the pelvis, ribs and head to
// parent-relative turns for this skeleton's three sections of spine.
function torso(hips, chest, eyes) {
  const q = [hips, hips, hips.clone().slerp(chest, 0.56), hips.clone().slerp(chest, 0.91), chest, eyes]
  return q.map((r, i) => (i ? r.clone().multiply(q[i - 1].clone().invert()) : r))
}

function relaxed(hand, shoulder, wrist, pole, bend = 0.32) {
  const palm = wrist.clone().sub(shoulder).normalize()
  const axis = v(-1, 0.025, -0.12)
  axis.addScaledVector(palm, -axis.dot(palm)).normalize()
  const q = new Quaternion().setFromUnitVectors(v(1, 0, 0), palm)
  const base = v(0, 1, 0).applyQuaternion(q)
  q.premultiply(new Quaternion().setFromUnitVectors(base, axis))
  const fingers = curved(q, bend, bend * 0.91, 1, bend * 0.76)
  hand(15, wrist.x, wrist.y, wrist.z, 1, fingers, pole)
}

export function followStride(job, path, m, size, offset) {
  const phase = path.step / (2 * Math.PI) - m.move.leftMidstance
  const frame = 30 + phase * 62
  const p = gesture('walk', (frame - 62 * Math.floor(frame / 62)) / 60)
  const sway = 0.63 + 0.07 * Math.cos(offset * 2)
  const hips = new Quaternion().slerp(p.hips, sway)
  const chest = new Quaternion().slerp(p.chest, 0.54)
  chest.premultiply(rot(job.bow + 0.012, job.twist, 0))
  const eyes = p.eyes.premultiply(rot(job.bow + job.nod, job.look + job.twist, 0))
  const stride = clamp(path.stride / (size * 1.836), 0.57, 0.88)
  const feet = [p.left, p.right].map((f, i) => {
    const at = phase - i * 0.5
    const step = at - Math.round(at)
    const swing = step < 0 ? soft(0.078, 0.232, -step) : soft(0.169, 0.319, step)
    // The recorded gait was faster with a much longer step. Shorten
    // its travel and toe roll together, leaving a quiet stance interval.
    const level = i ? 0.058 : -0.045
    const yaw = level + 0.54 * swing * f[2]
    return [f[0], f[1] * stride, yaw, f[3] * stride * swing, f[4] * stride, f[5] * 0.45, f[6] * stride, level]
  })
  job.stance = { feet, shift: p.root.x * sway, back: -p.root.z * stride, drop: -p.root.y * 0.5 + 0.008 }
  job.joints = torso(hips, chest, eyes)
  const push = job.grasp
  job.grasp = (rig) => {
    const { hand, X, arm } = rig
    const shoulder = v().fromArray(X, 45)
    const wrist = p.wrists[0],
      elbow = p.elbows[0]
    const forward = (wrist.z - p.root.z) * (0.695 + 0.086 * Math.sin(offset))
    const reach = arm[0] + arm[1]
    const reply = (path.response ?? 0) * (0.74 + 0.26 * Math.cos(offset))
    const side = Math.max(0.213, wrist.x) + 0.013 + 0.089 * reply
    wrist.set(
      side,
      shoulder.y - reach * 0.966 + (wrist.y - 0.801) * 0.54 + 0.149 * reply,
      lerp(forward + 0.044, 0.283, reply),
    )
    const pole = [0.242 + (elbow.x - wrist.x), -0.18, -0.827 + (elbow.z - wrist.z)]
    relaxed(hand, shoulder, wrist, pole, lerp(0.25, 0.39, sway) - 0.128 * reply)
    push(rig)
  }
}

// One continuous reaction after the ninth putt drops. The camera cuts
// away to the ball while the golfer releases the right hand and takes
// the first step. Keep the club in the gloved left hand as they turn.
export function celebrate(time, floor) {
  const p = gesture('celebrate', time)
  const feet = [p.left, p.right]
  const lift = feet.map(([, , , pitch, heel]) =>
    Math.max(0, heel - 0.103 * Math.sin(Math.max(0, pitch)) - 0.009),
  )
  const low = Math.min(...lift)
  const job = {
    gripLocked: true,
    joints: torso(p.hips, p.chest, p.eyes),
    stance: {
      shift: p.root.x,
      back: -p.root.z,
      drop: -p.root.y - 0.017,
      feet,
      lift: lift.map((h) => h - low),
    },
    grasp({ X, arm, hand }) {
      const near = v().fromArray(X, 45)
      const far = v().fromArray(X, 75)
      const reach = (arm[0] + arm[1]) * 0.965
      const forearm = p.wrists[0].clone().sub(p.elbows[0]).normalize()
      const direct = p.wrists[0].clone().sub(p.shoulders).normalize().lerp(forearm, 0.34).normalize()
      const wrist = p.wrists[0].clone().sub(near).clampLength(0.158, reach).add(near)
      // Keep the putter clear of the green. Shorter golfers carry it
      // diagonally, with the head outside the swing of their knees.
      const length = 0.856
      const gripRadius = Math.hypot(0.082, 0.025)
      const hands = wrist.clone().addScaledVector(direct, gripRadius)
      const dir = p.dir.clone()
      const level = floor(hands.x + length * dir.x, hands.z + length * dir.z)
      const down = clamp(dir.y, (level + 0.075 - hands.y) / length, -0.23)
      const across = v(1, 0, 0).applyQuaternion(p.chest)
      dir
        .addScaledVector(across, 0.25)
        .setY(0)
        .setLength(Math.sqrt(1 - down * down))
      dir.y = down
      // The grip is sculpted in opposite frames for the two hands.
      // Keep the left palm on its mirrored basis as the wrist turns.
      const radial = direct.addScaledVector(dir, -direct.dot(dir)).normalize()
      const curl = radial.clone().cross(dir).normalize()
      const reachAxis = radial
        .clone()
        .multiplyScalar(Math.sqrt(1 - 0.536 ** 2))
        .addScaledVector(dir, 0.536)
      hands.copy(wrist).addScaledVector(reachAxis, gripRadius)
      const normal = curl.clone().multiplyScalar(0.082).addScaledVector(reachAxis, 0.025).normalize()
      const palm = reachAxis.clone().multiplyScalar(0.082).addScaledVector(curl, -0.025).normalize()
      const q = new Quaternion().setFromRotationMatrix(
        new Matrix4().makeBasis(palm, normal, v().crossVectors(palm, normal)),
      )
      const grip = curved(q, 1.12, 1.37, -1, 0.95)
      const pole = p.elbows[0].clone().sub(near.clone().lerp(wrist, 0.52)).addScaledVector(across, 0.066)
      hand(15, wrist.x, wrist.y, wrist.z, 1, grip, pole.toArray())
      job.handles = [new Matrix4().makeBasis(radial, curl, dir).setPosition(hands), null]
      job.club = { hands, dir, length }
      const fist = p.wrists[1].clone().sub(far).clampLength(0.177, reach).add(far)
      const bend = p.elbows[1].clone().sub(far.clone().lerp(fist, 0.5))
      bend.y -= 0.069
      const axis = fist.clone().sub(p.elbows[1]).normalize()
      const inner = across.addScaledVector(axis, -across.dot(axis)).normalize()
      const roll = new Quaternion().setFromRotationMatrix(
        new Matrix4().makeBasis(axis, inner, v().crossVectors(axis, inner)),
      )
      // The same finger-by-finger fit as the golf grip, wrapped inward
      // around an empty palm. Preserve the independently moving wrist.
      const u = axis.clone().multiplyScalar(0.082).addScaledVector(inner, 0.025).normalize()
      const normalFist = inner.clone().multiplyScalar(0.082).addScaledVector(axis, -0.025).normalize()
      const z = axis.clone().cross(inner)
      const w = Math.sqrt(1 - 0.436 ** 2)
      const x = u.clone().multiplyScalar(w).addScaledVector(z, -0.436)
      const downFist = u.clone().multiplyScalar(0.436).addScaledVector(z, w)
      job.handles[1] = new Matrix4()
        .makeBasis(x.multiplyScalar(0.88), normalFist.multiplyScalar(0.91), downFist)
        .setPosition(fist.clone().addScaledVector(u, 0.083))
      const curlFingers = smoothFist(time)
      hand(
        25,
        fist.x,
        fist.y,
        fist.z,
        1,
        curved(roll, curlFingers, 1.32 * curlFingers, -1, curlFingers),
        bend.toArray(),
      )
    },
    smile: 0.24 + 0.51 * soft(1.84, 2.62, time),
  }
  return job
}

function smoothFist(time) {
  return 0.44 + 0.69 * soft(1.6, 2.27, time) * (1 - soft(5.03, 5.89, time))
}
