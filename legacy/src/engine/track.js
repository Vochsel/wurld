import * as THREE from 'three'
import { clamp, lerp, soft } from './shared.js'

export const point = (x, y, z) => new THREE.Vector3(x, y, z)
export function above(W, x, offset, z) {
  return point(x, W.floor(x, z) + offset, z)
}
export function shot(W, x, y, z, X, Y, Z, fov = 42) {
  return { eye: above(W, x, y, z), aim: above(W, X, Y, Z), fov }
}

// Construct one editable rail from the measured samples. Correct clearance
// before computing arc length, so terrain detail does not shake the camera.
export function rail(W, samples, end, { speed = 11, clearance = 4.5, fov = 43, finish = 1 } = {}) {
  const source = samples.map((v) => point(...v))
  const forward = end.clone().sub(source[0]).setY(0).normalize()
  // Leave enough room for a flagstick at the end of the approach.
  const pullback = Math.max(0, 13 - end.clone().sub(source.at(-1)).dot(forward))
  source.forEach((p, i) => p.addScaledVector(forward, -pullback * soft(0, 0.98, i / (source.length - 1))))
  const path = new THREE.CatmullRomCurve3(source)
  const points = path.getSpacedPoints(120)
  const near = W.trees.list.filter(([x, , z]) => Math.abs(x) < 430 && Math.abs(z) < 430)
  const floor = points.map((p) => {
    let y = W.floor(p.x, p.z) + clearance
    for (const [x, h, z, height, , width] of near) {
      if (h + height + 1 < y) continue
      const r = height * width * 0.54 + 1.5
      const d = (x - p.x) ** 2 + (z - p.z) ** 2
      if (d < r * r) y = Math.max(y, h + height * (0.61 + 0.53 * Math.sqrt(1 - d / (r * r))) + 1.5)
    }
    return y
  })
  const step = path.getLength() / 120
  for (let i = 0; i < points.length; i++) {
    let y = points[i].y
    for (let j = 0; j < floor.length; j++) {
      // A rounded envelope limits vertical acceleration on approach to a tree.
      const d = (i - j) * step
      y = Math.max(y, floor[j] - 0.32 * (Math.sqrt(d * d + 144) - 12))
    }
    points[i].y = y
  }
  const curve = new THREE.CatmullRomCurve3(points)
  const length = curve.getLength()
  const duration = clamp(length / speed + 2.5, 11, 28)
  return {
    duration,
    frame(t) {
      const u = clamp(t)
      const progress = lerp(u, soft(0, 1, u), 0.39)
      const eye = curve.getPointAt(progress)
      const horizon = curve.getPointAt(Math.min(1, progress + 36 / length))
      // Look through turns, then settle on the pin or other landmark.
      const aim = horizon.clone().addScaledVector(forward, Math.max(0, 36 - (1 - progress) * length))
      const pitch = lerp(0.186, 0.249, soft(5, 18, eye.y - W.floor(eye.x, eye.z)))
      aim.y = lerp(eye.y - 36 * pitch, Math.max(horizon.y - 7, aim.y - 10), 0.22)
      aim.lerp(end, soft(0.51, 0.99, u) * finish)
      return { eye, aim, fov: lerp(fov, fov - 4, soft(0.7, 1, u)) }
    },
  }
}
