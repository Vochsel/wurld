// Cross-sections of clipped and low, rounded planting. Follow a path and
// sample the ground across the bed to keep both banks planted on a slope.
import * as THREE from 'three'
import { resample } from '../geo.js'
import { dice, vnoise } from '../shared.js'

const rectangle = [
  [-0.81, -0.16],
  [-0.97, 0.19],
  [-1, 0.53],
  [-0.96, 0.88],
  [-0.8, 0.983],
  [-0.41, 0.99],
  [0.01, 1],
  [0.41, 0.98],
  [0.81, 0.982],
  [0.96, 0.89],
  [1, 0.53],
  [0.94, 0.23],
  [0.81, -0.16],
]
const rounded = [
  [-0.71, -0.25],
  [-1, 0.18],
  [-0.88, 0.53],
  [-0.52, 0.86],
  [0, 1],
  [0.52, 0.86],
  [0.88, 0.53],
  [1, 0.18],
  [0.71, -0.25],
]
export function plantedRow(
  ground,
  path,
  { width = 1.4, height = 1.8, seed = 90, clipped = false, spacing = 0.41 } = {},
) {
  const p = [],
    tri = [],
    points = resample(path, spacing)
  const shape = clipped ? rectangle : rounded
  const stride = shape.length
  const r = dice(seed)
  for (let i = 0; i < points.length; i++) {
    const [x, z] = points[i],
      [a, b] = points[Math.max(0, i - 1)],
      [A, B] = points[Math.min(points.length - 1, i + 1)]
    const d = Math.hypot(A - a, B - b) || 1
    const base = ground.height(x, z)
    const end = i === 0 || i === points.length - 1
    const rise = height * (1 + (vnoise(x * 0.47 + 68, z * 0.47) - 0.5) * (clipped ? 0.09 : 0.37))
    for (const [side, h] of shape) {
      const w = side * 0.5 * width * (end ? 0.018 : 0.94 + r() * 0.12)
      const u = x - ((B - b) * w) / d,
        v = z + ((A - a) * w) / d
      const y = h < 0 ? ground.height(u, v) - 0.26 : base + h * rise + 0.015 + (r() - 0.5) * 0.117
      p.push(u, y, v)
    }
    if (i)
      for (let j = 0; j < stride - 1; j++) {
        const a = (i - 1) * stride + j
        tri.push(a, a + 1, a + stride, a + 1, a + stride + 1, a + stride)
      }
  }
  const g = new THREE.BufferGeometry()
  g.setAttribute('position', new THREE.Float32BufferAttribute(p, 3))
  g.setIndex(tri)
  g.computeVertexNormals()
  return g
}
