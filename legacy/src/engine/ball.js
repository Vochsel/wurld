// Ball and camera share the instant of impact. Keep their path independent
// of any character rig or recording so a survey flight loads neither.
import { clamp, lerp } from './shared.js'

export const IMPACT = 3.25
export const radius = 0.0214
export const teeHeight = 0.0376
export const teedCentre = teeHeight + radius
export const puttLength = 2.4
export const puttDuration = 2.1

export function ballFlight(seconds, distance, chip = false) {
  // A lofted pitch trades carry for running room. Horizontal deceleration
  // follows quadratic drag. Backspin pushes the apex beyond half carry.
  const apex = distance * (chip ? 0.198 : 0.128)
  const duration = Math.sqrt((8 * apex) / 9.81) * (chip ? 1.04 : 1.18)
  const t = clamp(seconds / duration)
  const drag = chip ? 0.195 : 0.794
  const carry = distance * (chip ? 0.827 : 0.945)
  const forward = (carry * Math.log1p(drag * t)) / Math.log1p(drag)
  const climb = 4 * apex * t * (1 - t) * (0.88 + 0.24 * t)
  const ground = Math.max(0, seconds - duration)
  const interval = chip ? 0.316 : 0.504
  const bounce = (time, span) => Math.max(0, 4.905 * time * (span - time))
  const up = climb + bounce(ground, interval) + bounce(ground - interval, interval * 0.472)
  const coast = clamp(ground / (chip ? 1.71 : 2.135))
  const run = forward + (distance - carry) * (1 - (1 - coast) ** 2)
  return { run, up, carry, duration, interval }
}

// Share the carry and ground contact times with the picture editor.
export function shotDistance(hole, chip) {
  return chip ? chip - 0.8 : Math.min(hole.long * (hole.par === 3 ? 0.96 : 0.72), 210)
}

// The last few centimetres are visible at almost life size. At this
// speed the ball rolls around the cut edge until the normal force
// reaches zero, then falls between the flagstick and the liner.
const rim = puttLength - 0.054
const cupDepth = 0.118
const edgeSpeed = 0.324
const gravity = 9.81
// Rolling kinetic energy includes the rotation of the sphere (I = 2mr²/5).
const k = 10 / 7
const releaseAngle = Math.acos((edgeSpeed ** 2 / (gravity * radius) + k) / (1 + k))
const speedAt = (angle) => Math.sqrt(edgeSpeed ** 2 + k * gravity * radius * (1 - Math.cos(angle)))
const releaseSpeed = speedAt(releaseAngle)
const forward = releaseSpeed * Math.cos(releaseAngle)
const downward = releaseSpeed * Math.sin(releaseAngle)
const releaseDrop = radius * (1 - Math.cos(releaseAngle))
// Integrate dt = r dθ / v around the lip once. Work back from the
// sound of the ball meeting the plastic, independent of the frame rate.
const edgeTime =
  ((radius * releaseAngle) / 6) * (1 / edgeSpeed + 4 / speedAt(releaseAngle / 2) + 1 / releaseSpeed)
const airTime = (Math.sqrt(downward ** 2 + 2 * gravity * (cupDepth - releaseDrop)) - downward) / gravity
const rollTime = puttDuration - airTime - edgeTime

function puttMotion(t) {
  if (t <= rollTime) {
    const u = clamp(t / rollTime)
    const run = rim * u + (rim - edgeSpeed * rollTime) * u * (1 - u)
    return { run, drop: 0, spin: run / radius }
  }
  // Interpolate the short arc with the entry and exit angular velocities.
  const u = clamp((t - rollTime) / edgeTime)
  const angle =
    releaseAngle * u * u * (3 - 2 * u) +
    ((edgeTime * u * (1 - u)) / radius) * (edgeSpeed * (1 - u) - releaseSpeed * u)
  const fall = clamp(t - rollTime - edgeTime, 0, airTime)
  const run = Math.min(puttLength - 0.02986, rim + radius * Math.sin(angle) + forward * fall)
  const rebound = Math.max(0, t - puttDuration)
  const bounce = 0.5 * gravity * rebound * Math.max(0, 0.099 - rebound)
  const drop = radius * (1 - Math.cos(angle)) + downward * fall + 0.5 * gravity * fall ** 2 - bounce
  return { run, drop, spin: (rim + releaseSpeed * fall) / radius + angle }
}

// One track for the ball and everyone watching it. The landing point is
// terrain-relative so a drive uphill peaks above the actual playing line.
export function trajectory(seconds, hole, chip, putt, x, z, dx, dz, floor) {
  if (putt) {
    const { run, drop, spin } = puttMotion(seconds)
    x += dx * run
    z += dz * run
    return { x, y: floor(x, z) + radius - drop, z, run, spin, visible: seconds < puttDuration + 0.56 }
  }
  const far = shotDistance(hole, chip)
  const { run, up, carry } = ballFlight(seconds, far, Boolean(chip))
  const base = floor(x, z) + (chip ? radius : teedCentre)
  const landing = floor(x + dx * carry, z + dz * carry) + radius
  x += dx * run
  z += dz * run
  const turf = floor(x, z) + radius
  const height = run < carry ? Math.max(turf, lerp(base, landing, run / carry) + up) : turf + up
  return { x, y: height, z, run, visible: true }
}
