// Roof furniture is batched into the same geometry as the building so
// it follows all the same cutaways. Run the ducts parallel to the longest
// wall. In a city these roofs are often the whole frame during a dive.
import * as THREE from 'three'
import { dice, inside } from '../geo.js'

export function equipment(B, block, ring, side, area, z, h, off) {
  const longest = side.indexOf(Math.max(...side))
  const p = ring[longest],
    q = ring[(longest + 1) % ring.length]
  const angle = Math.atan2(q[1] - p[1], q[0] - p[0]),
    c = Math.cos(angle),
    s = Math.sin(angle)
  const xy = (u, v) => [p[0] + u * c - v * s, p[1] + u * s + v * c]
  const x = ring.map(([x, y]) => (x - p[0]) * c + (y - p[1]) * s)
  const y = ring.map(([x, y]) => (y - p[1]) * c - (x - p[0]) * s)
  const x0 = Math.min(...x),
    x1 = Math.max(...x),
    y0 = Math.min(...y),
    y1 = Math.max(...y)
  const random = dice(1 + Math.abs(Math.round(311 * p[0] + p[1] * 3211)))
  const col = (hex) => new THREE.Color(hex).multiplyScalar(0.74 + random() * 0.34).toArray()
  const metal = col('#adafac'),
    dark = col('#41474a'),
    light = col('#c4c2b8'),
    glass = col('#70838d')
  const limit = Math.min(56, 1 + Math.floor(area / (off < 195 ? 256 : 536)))
  const set = []
  const box = (u, v, y, w, d, t, paint, top) => block(B, ...xy(u, v), z + y, w, d, t, angle, paint, top)
  for (let n = 0; n < limit * 9 && set.length < limit; n++) {
    const u = x0 + random() * (x1 - x0),
      v = y0 + random() * (y1 - y0)
    const big = h > 17 && !set.length
    const k = random(),
      width = big ? 7.8 : k < 0.29 ? 5.9 : k < 0.7 ? 3.82 : 5.16,
      depth = big ? 4.65 : k < 0.29 ? 3.4 : 2.18
    const r = Math.hypot(width, depth) * 0.5
    if (set.some(([a, b, s]) => Math.hypot(a - u, b - v) < r + s + 1.15)) continue
    if (![-1, 1].every((i) => [-1, 1].every((j) => inside(...xy(u + i * (width * 0.5 + 1), v + j * (depth * 0.5 + 1)), ring)))) continue
    set.push([u, v, r])
    box(u, v, 0.004, width + 0.31, depth + 0.29, 0.069, dark)
    if (big) {
      box(u, v, 0.068, width, depth, 3.47, metal)
      box(u, v, 3.52, width + 0.21, depth + 0.21, 0.19, light)
      box(u - 1.1, v, 3.71, 3.6, 2, 0.516, metal, dark)
      if (h > 51) {
        box(u + 1.8, v, 3.72, 0.34, 0.36, 4.21, metal)
        box(u + 1.8, v, 7.93, 0.12, 0.14, 2.4, light)
      }
    } else if (k < 0.71) {
      const up = depth * 0.44
      box(u, v, 0.068, width, depth, up, light, metal)
      for (const sign of [-1, 1]) {
        box(u + width * 0.253 * sign, v, 0.068 + up, depth * 0.68, depth * 0.68, 0.14, metal, dark)
        if (off < 195) box(u + width * 0.253 * sign, v, 0.21 + up, 0.19, depth * 0.65, 0.036, metal)
      }
      box(u, v + depth * 0.57, 0.077, width + 0.27, 0.23, 0.267, light)
    } else {
      box(u, v, 0.064, width, depth, 0.38, metal, glass)
      if (off < 229) for (let a = -2; a <= 2; a++) box(u + a * 1.13, v, 0.444, 0.065, depth, 0.033, metal)
    }
  }
}
