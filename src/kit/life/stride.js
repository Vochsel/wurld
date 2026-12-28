// Fit the two Rocketbox walking cycles to a smooth route. The animation
// provides the knee, ankle and toe motion. The route owns each footprint.
// Everything here can be sampled backwards or between shutter exposures.
import { Quaternion, Vector3 } from 'three'
import { clearance } from './footing.js'

const up = new Vector3(0, 1, 0)
export const leftMidstance = (female) => (female ? 0.446 : 0.914)
const heelDown = 0.776

// Count half cycles without wrapping. Successive integers mark the
// left and right heel touching the path, even when the pace varies.
export function footstepPhase(step, female) {
  return step / Math.PI - 2 * (leftMidstance(female) + heelDown - 1)
}
function fade(a, b, t) {
  const u = Math.min(1, Math.max(0, (t - a) / (b - a)))
  return u * u * (3 - 2 * u)
}

export function walkOnGround(m, X, W, moveFoot, step, size, width, ground, footfall, tracks) {
  const targets = []
  let lower = 0
  for (const [i, sole] of m.soles.entries()) {
    const { b } = sole
    const j = b + 2, a = j * 3
    // Times when the ankle passes under the hips in the two recordings.
    const mid = m.move.leftMidstance + 0.5 * i
    const f = step / (Math.PI * 2) - mid
    const phase = f - Math.floor(f + 0.42)
    const cycle = phase < 0 ? 1 + phase : phase
    const load = fade(-0.344, -0.217, phase) * fade(0.431, 0.297, phase)
    const swing = fade(0.285, 0.405, cycle) * fade(heelDown, 0.64, cycle)
    const side = i ? -1 : 1
    const anchor = footfall(phase, side * 0.079 * width)
    const x = X[a], z = X[a + 2]
    const u = x * width + (anchor.x - x * width) * load
    const v = z * width + (anchor.z - z * width) * load
    // Use the local plane on a bank. The step-edge rule used for stairs
    // would lift both shoes on an uninterrupted uphill stretch.
    const h = ground(u, v)
    const dx = (ground(u + 0.08, v) - ground(u - 0.08, v)) / 0.16
    const dz = (ground(u, v + 0.14) - ground(u, v - 0.14)) / 0.28
    const slope = new Quaternion().setFromUnitVectors(up, new Vector3(-dx, 1, -dz).normalize())
    const real = new Quaternion().fromArray(W, 4 * j).multiply(sole.ankle.clone().invert()).normalize()
    const yaw = new Quaternion().setFromAxisAngle(up, anchor.yaw)
    const landing = real.clone().premultiply(yaw).premultiply(slope)
    real.slerp(landing, load)
    real.clone().multiply(sole.ankle).toArray(W, j * 4)
    moveFoot(b, x, X[a + 1], z, 0, true)

    // During heel strike the heel stays fixed. As weight transfers
    // onto the toes the heel lifts and the ankle moves forwards.
    const pitch = up.clone().applyQuaternion(real).z
    const pivot = -0.049 + 0.195 * fade(-0.129, 0.08, pitch)
    const point = new Vector3(0, -0.098, pivot)
    const level = new Quaternion().setFromAxisAngle(up, tracks?.[i]?.[7] ?? side * (m.move.leftMidstance > 0.5 ? -0.22 : -0.078))
    const contact = point.clone().applyQuaternion(level).applyQuaternion(yaw).applyQuaternion(slope)
    const offset = contact.sub(point.applyQuaternion(real))
    const tx = u / width + offset.x * load
    const tz = v / width + offset.z * load
    // Reuse the actual skinned tread. Preserve the recorded lift of
    // the free foot and give the toe clearance over the next patch.
    const gx = (width * dx) / size, gz = (width * dz) / size
    const gap = clearance(sole, X, W, -x * gx - z * gz, gx, gz)
    const lift = Math.max(0.032, gap) * swing
    const ty = X[a + 1] - gap + (h + 0.0028) / size + lift + (gx * offset.x + gz * offset.z) * load
    const span = (m.shin[0] + m.shin[1]) * 0.996
    const reach = Math.sqrt(Math.max(0.01, span ** 2 - (tx - X[3 * b]) ** 2 - (tz - X[3 * b + 2]) ** 2))
    lower = Math.max(lower, X[3 * b + 1] - ty - reach)
    targets.push([b, tx, ty, tz])
  }
  // Settle pelvis once for both targets before solving either knee.
  for (let j = 1; j < X.length; j += 3) X[j] -= lower
  for (const [b, x, y, z] of targets) moveFoot(b, x, y, z, 1, true)
}
