// A counter-height pour, in the server's own space. Keep both grip points
// fixed on the objects as the shoulder, wrist and bottle turn together.
import { Euler, Matrix4, Quaternion, Vector3 } from 'three'

const smooth = (a, b, v) => {
  const k = Math.min(1, Math.max(0, (v - a) / (b - a)))
  return k * k * (3 - 2 * k)
}
const bend = (pitch, turn, roll) => new Quaternion().setFromEuler(new Euler(pitch, turn, roll))
const forwards = new Vector3(0, 0, 1)

function grip(angle, left = false) {
  const s = Math.sin(angle),
    c = Math.cos(angle),
    dir = left ? -1 : 1
  const normal = new Vector3(c * dir, -s * dir, 0)
  const along = new Vector3(s * dir, c * dir, 0)
  const palm = new Quaternion().setFromRotationMatrix(new Matrix4().makeBasis(forwards, normal, along))
  const flex = left ? 1.06 : 0.68
  return [
    palm,
    bend(0, -dir * 0.49, 0.43),
    bend(0, dir * 0.21, 0.53),
    bend(0, 0, flex),
    bend(0, 0, 1.08),
    bend(0, 0, flex),
    bend(0, 0, 1.15),
  ]
}
const stem = grip(0, true)

export function pour(t, scale) {
  const phase = (t + 2.4) % 6
  const lift = smooth(0.49, 1.82, phase) * (1 - smooth(4.33, 5.7, phase))
  const tip = smooth(0.91, 2.28, phase) * (1 - smooth(3.89, 5.32, phase))
  const angle = 0.032 + 1.871 * tip
  const s = Math.sin(angle),
    c = Math.cos(angle)
  // Base of the stem, the bottle's mouth and a point on its heel.
  const glass = [0.092 + 0.056 * (1 - lift), 1.048 + 0.018 * lift, 0.378 - 0.061 * (1 - lift)]
  const neck = [-0.186 + 0.238 * tip, 1.396 + 0.097 * lift - 0.151 * tip, glass[2]]
  const base = [neck[0] - 0.301 * s, neck[1] - 0.301 * c, neck[2]]
  const R = [base[0] + 0.094 * s - 0.042 * c, base[1] + 0.094 * c + 0.042 * s, base[2] - 0.086 * scale]
  const L = [glass[0] + 0.026, glass[1] + 0.071, glass[2] - 0.086 * scale]
  const hold = [
    { name: 'wine_bottle', at: base, roll: -angle, size: 1 / scale },
    { name: 'empty', at: glass, size: 1 / scale },
  ]
  const wine = (at, r, h, roll = 0) =>
    hold.push({ name: 'rod', a: '#841f33|bottle', at, roll, size: [r / scale, h / scale, r / scale] })
  const fill = smooth(2.11, 4.1, phase)
  const height = 0.045 * fill
  // Follow the curvature of the bowl as the level rises.
  if (height > 0.0005) {
    const layers = 16,
      dy = height / layers
    for (let i = 0; i < layers; i++) {
      const offset = (i + 0.5) * dy
      const radius = 0.0149 + 0.0225 * Math.sqrt(Math.max(0, 1 - (1 - Math.min(1, offset / 0.036)) ** 2))
      wine([glass[0], glass[1] + 0.098 + offset, glass[2]], radius, dy + 0.0001)
    }
  }
  const flow = smooth(0.96, 1, tip)
  if (flow > 0.015) {
    const [x, y, z] = neck
    const dx = glass[0] - x,
      dy = glass[1] + 0.1 + height - y
    // Follow a ballistic jet from the bottle lip to the moving fill
    // surface. The accelerating stream narrows as it falls.
    const vy = -0.174 - flow * 0.045
    const travel = (vy + Math.sqrt(vy * vy - 19.62 * dy)) / 9.81
    const vx = dx / travel
    const steps = 12
    let px = x,
      py = y
    for (let j = 1; j <= steps; j++) {
      const age = (travel * j) / steps
      const ax = x + vx * age
      const ay = y + age * (vy - 4.905 * age)
      const taper = Math.sqrt(Math.hypot(vx, vy) / Math.hypot(vx, vy - 9.81 * age))
      const pulse = 1 + 0.046 * Math.sin((t - age) * 32.51)
      wine(
        [(px + ax) / 2, (py + ay) / 2, z],
        0.00465 * flow * pulse * taper,
        Math.hypot(ax - px, ay - py),
        Math.atan2(px - ax, ay - py),
      )
      px = ax
      py = ay
    }
  }
  return { L, R, hold, grips: { 15: stem, 25: grip(angle) }, nod: 0.427 + 0.11 * lift, look: 0.161 - 0.11 * tip, bow: 0.049 }
}
