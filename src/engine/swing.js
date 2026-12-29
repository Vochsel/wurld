// Right-handed golfer, metres. +X is the line of play, +Z faces the ball.
// Sample body, hands and shaft on one clock so the head strikes the ball
// between adjacent frames even if the viewer skips over the impact frame.
import { Matrix4, Quaternion, Vector3 } from 'three'
import { solveArm } from '../kit/life/arms.js'
import { curved } from '../kit/film/handling.js'
import { clamp, lerp, soft } from './shared.js'

import { IMPACT } from './ball.js'
import { recorded, body } from './players/mocap.js'

export * from './ball.js'
export { recorded as swing }
const V = (...a) => new Vector3(...a)

// The optically measured vector between the wrists defines which side
// each hand is on, including the release when the right hand rolls over
// the left. Palm +X follows the metacarpals and +Y curls into the handle.
const halfGrip = 0.042,
  palmLength = 0.082,
  pad = 0.025
const handRadius = Math.hypot(palmLength, pad)
function wrap(h, dir, across, centre, arm) {
  const axis = V().subVectors(centre, h.shoulder).normalize()
  if (arm) axis.lerp(arm, 0.37).normalize()
  axis.lerp(h.flex, 0.23).normalize()
  const n = across.clone().multiplyScalar(-h.side)
  // Retain space for the radius and ulna even on nearly straight arms.
  const cosine = clamp(axis.dot(dir), 0.358, 0.712)
  const front = V().crossVectors(dir, across).normalize()
  const horizontal = Math.max(0.49, axis.dot(n))
  const vertical = -0.087 + 0.83 * axis.dot(front)
  axis
    .copy(n)
    .multiplyScalar(horizontal)
    .addScaledVector(front, vertical)
    .setLength(Math.sqrt(1 - cosine * cosine))
    .addScaledVector(dir, cosine)
  const v = V().crossVectors(dir, axis).normalize().multiplyScalar(-h.side)
  const palm = axis.clone().multiplyScalar(palmLength).addScaledVector(v, -pad).divideScalar(handRadius)
  const normal = v.clone().multiplyScalar(palmLength).addScaledVector(axis, pad).divideScalar(handRadius)
  const q = new Quaternion().setFromRotationMatrix(
    new Matrix4().makeBasis(palm, normal, V().crossVectors(palm, normal)),
  )
  const wrist = centre.clone().addScaledVector(axis, -handRadius)
  const outward = axis.clone().addScaledVector(dir, -axis.dot(dir)).normalize()
  return { wrist, q, frame: new Matrix4().makeBasis(outward, v, dir).setPosition(centre) }
}

function playhead(t, putt, take, length) {
  const { hands, dir } = recorded(t, putt, take)
  return hands.addScaledVector(dir, length)
}

export function strokePose(t, putt, offset, ballHeight, take) {
  // In the first Mixamo drive, takeaway, transition and strike are at
  // samples 135, 177 and 195 (60 Hz). Borrow 12 frames from setup for
  // a 54-frame backswing. Leave the 18-frame downswing and release at
  // capture speed. Apply the same time to the rig and its grip solver.
  if (take === 'drive') {
    const seconds = t - IMPACT
    t += 0.2 * soft(-2.04, -1.2, seconds) * (1 - soft(-1.2, -0.3, seconds))
  }
  const path = recorded(t, putt, take)
  const { dir, chest, elbows, chip, wrists } = path
  const requested = dir.clone()
  const roll = V().subVectors(wrists[0], wrists[1])
  // On the chip the two Mixamo hand joints can line up along the
  // shaft. Use the separation between the elbows as a wider baseline.
  if (chip || path.mixamo) roll.addScaledVector(elbows[0].clone().sub(elbows[1]), 0.68)
  roll.addScaledVector(dir, -dir.dot(roll)).normalize()
  const job = {
    ...body(path, t),
    gripLocked: true,
    grasp({ X, W, arm, hand }) {
      const hands = path.hands.clone(),
        dir = requested.clone()
      const reach = (arm[0] + arm[1]) * 0.978
      // A fully folded elbow has a lower reach limit, too. Leave room
      // for forearm rotation as the hands pass the lead shoulder.
      const fold = path.mixamo ? Math.hypot(arm[0] - arm[1], (arm[0] + arm[1]) * 0.323) : 0
      const holds = [1, -1].map((side, i) => {
        const bone = side === 1 ? 15 : 25
        const shoulder = V().fromArray(X, bone * 3)
        const neutral = V(0.35 * side, -0.54, -0.79).applyQuaternion(chest)
        const pole = elbows[i]
          .clone()
          .sub(shoulder.clone().lerp(wrists[i], 0.48))
          .addScaledVector(neutral, path.mixamo ? 0.136 : 0.044)
          .toArray()
        const address = (1 - soft(0.12, 0.369, Math.abs(hands.x))) * (1 - soft(0.92, 1.18, hands.y))
        pole[0] += 0.037 * side * address
        pole[2] += 0.043 * address * (chip || putt ? 1 : soft(0.075, 0.32, Math.abs(t - IMPACT)))
        // Give the trail elbow room outside the ear. Shorter upper arms
        // sweep closer to the cheek at the end of the follow-through.
        if (side < 0 && !putt && !chip) {
          const high = soft(1.35, 1.71, hands.y) * soft(0.02, 0.3, path.root.x + 0.12)
          pole[0] += 0.091 * high
          pole[2] -= 0.102 * high
        }
        const flex = hands
          .clone()
          .addScaledVector(dir, -halfGrip * side)
          .sub(wrists[i])
          .normalize()
        return { side, bone, pole, flex, shoulder }
      })
      const fitting = clamp((0.55 - arm[0] - arm[1]) / 0.067)
      const [forward, height] = path.mixamo
        ? putt
          ? [0.309, 0.822]
          : chip
            ? [0.416, 0.832]
            : [0.638, 0.843]
        : putt
          ? [0.337, 0.87]
          : chip
            ? [0.47, 0.881]
            : [0.617, 0.869]
      const length = Math.hypot(forward, height + 0.079 * fitting - ballHeight)
      const tip = hands.clone().addScaledVector(dir, length)
      const hit = playhead(IMPACT, putt, take, length)
      const address = playhead(path.mixamo ? 2.1 : -4, putt, take, length)
      const strike = 1 - soft(0.1, chip ? 0.62 : putt ? 0.92 : 0.43, Math.abs(t - IMPACT))
      const goal = tip.sub(address.lerp(hit, strike))
      let anchor =
        (1 - soft(putt ? 0.37 : 0.17, putt ? 0.52 : 0.67, Math.abs(goal.x))) *
        (1 - soft(0.06, 0.41, goal.y)) *
        (1 - soft(0.97, 1.26, hands.y))
      // Address the ball with the sole just off the grass. The low point
      // of the swing is behind a teed ball, with a rising face at contact.
      const addressDrop = putt || chip ? 0 : 0.02 * (1 - strike)
      goal.y = Math.max(0, goal.y) + ballHeight + (path.hover || 0) - addressDrop
      goal.x -= (putt ? 0.009 : chip ? 0.019 : 0.018) * (1 - strike)
      goal.z += offset
      if (path.mixamo) {
        // Without a tracked club, a small error at the knuckles can
        // drive the inferred head through the turf. Fit the bottom arc
        // through the ball. Let go smoothly above the grass.
        const uncorrectedY = goal.y
        const signed = t - IMPACT
        const active =
          soft(putt ? -1.23 : -1.08, putt ? -0.56 : -0.69, signed) *
          (1 - soft(putt ? 1.82 : 0.74, putt ? 4.42 : 1.23, signed))
        const swingX = goal.x
        goal.x = lerp(-0.062 + Math.min(0.032, goal.x * 0.32), swingX, active)
        const low = 1 - soft(0.24, putt ? 0.88 : 0.96, Math.abs(goal.x))
        const round = (putt ? 0.32 : 0.415) * goal.x * goal.x
        goal.y = lerp(
          goal.y,
          ballHeight + round + (path.hover || 0) - (putt || chip ? 0 : (1 - active) * 0.018),
          low,
        )
        goal.z = lerp(goal.z, offset - round * (putt ? 0.39 : 0.67), low)
        anchor =
          (1 - soft(0.17, 0.53, uncorrectedY)) *
          (1 - soft(0.74, 1.31, Math.abs(goal.x))) *
          (1 - soft(1.04, 1.42, hands.y))
        // The first drive has no club markers. Its inferred head cuts
        // across the swing plane as the wrists turn over. Fit an arc
        // through the ball and blend back to the captured shaft above
        // the waist. The arms extend into a wider arc on the exit.
        if (take === 'drive' && Math.abs(signed) < 0.097) {
          const out = signed > 0
          const radius = out ? 1.676 : 1.22
          const distance = out
            ? 22.1 * signed - 0.216 * Math.expm1(-signed / 0.016)
            : signed * (35.6 + 13 * signed)
          const angle = distance / radius
          const x = radius * Math.sin(angle)
          const lift = radius * (1 - Math.cos(angle))
          const fit = 1 - soft(0.036, out ? 0.097 : 0.094, Math.abs(signed))
          goal.set(
            x,
            ballHeight + lift * (out ? 0.704 : 0.715) + 0.035 * x,
            offset - lift * (out ? 0.399 : 0.758),
          )
          anchor = fit
        }
      }
      const radius = length
      const across = roll.clone(),
        centre = V(),
        axis = V(),
        toward = V()
      function target(h, arm) {
        centre.copy(hands).addScaledVector(dir, -halfGrip * h.side)
        return wrap(h, dir, across, centre, arm)
      }
      // Intersect two wrist reach limits with a rigid strike sphere.
      // Only near the ground is the tip constrained by the new ball lie.
      const straighten =
        path.mixamo && !putt
          ? (take === 'full' ? 0.166 : 0.455) * soft(1.83, 2.77, t) * (1 - soft(3.31, 3.69, t))
          : 0
      for (let i = 0; i < 5; i++)
        for (const h of holds) {
          const { wrist } = target(h)
          const gap = wrist.sub(h.shoulder).length()
          if (gap > reach) hands.addScaledVector(wrist, reach / gap - 1)
          else if (gap < fold) hands.addScaledVector(wrist, fold / gap - 1)
          else if (straighten && h.side > 0 && gap < reach * 0.964)
            hands.addScaledVector(wrist, straighten * ((reach * 0.964) / gap - 1))
        }
      const free = hands.clone()
      if (anchor > 0) {
        toward.subVectors(hands, goal).setLength(radius)
        hands.copy(goal).add(toward)
      }
      for (let i = 0; anchor > 0 && i < 8; i++) {
        for (const h of holds) {
          const { wrist } = target(h)
          const gap = wrist.sub(h.shoulder).length()
          const extend = h.side > 0 && (path.mixamo || (!putt && !chip))
          const taut = path.mixamo ? (putt ? 0.927 : 0.98) : 0.967
          const desired =
            gap < reach && extend ? lerp(gap, reach * taut, anchor * (path.mixamo ? 0.18 : 0.59)) : reach
          if (gap > reach || extend) {
            // Solve for both distances directly on the contact sphere.
            // An axial projection alone can stall near full extension.
            toward.subVectors(hands, goal).setLength(radius)
            axis.copy(toward).sub(wrist)
            const d = axis.length()
            axis.normalize()
            const cap = clamp((d * d + radius * radius - desired * desired) / (2 * d), -radius, radius)
            const along = toward.dot(axis)
            if (along < cap || extend) {
              toward
                .addScaledVector(axis, -along)
                .setLength(Math.sqrt(Math.max(0, radius * radius - cap * cap)))
              toward.addScaledVector(axis, cap)
              hands.copy(toward.add(goal))
            }
          }
        }
        dir.subVectors(goal, hands).normalize()
        across.copy(roll).applyQuaternion(new Quaternion().setFromUnitVectors(requested, dir))
      }
      hands.lerp(free, 1 - anchor)
      dir.lerp(requested, 1 - anchor).normalize()
      across.copy(roll).applyQuaternion(new Quaternion().setFromUnitVectors(requested, dir))
      job.handles = []
      for (const h of holds) {
        let { wrist, q, frame } = target(h)
        if (W)
          for (let i = 0; i < 2; i++) {
            solveArm(X, W, h.bone, arm, wrist.x, wrist.y, wrist.z, 1, h.pole, true)
            const elbow = V().fromArray(X, (h.bone + 1) * 3)
            const forearm = V()
              .fromArray(X, (h.bone + 2) * 3)
              .sub(elbow)
              .normalize()
            ;({ wrist, q, frame } = target(h, forearm))
          }
        job.handles.push(frame)
        hand(h.bone, wrist.x, wrist.y, wrist.z, 1, curved(q, 1.1, 1.29, -h.side, 1.01), h.pole)
      }
      job.club = { hands, dir, length, roll: across, take: path.take }
    },
  }
  return job
}
