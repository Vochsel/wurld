// A static diffuse sky visibility field for a species and growth seed.
// Voxelise projected leaf area, then integrate extinction over a set of
// rays towards the sky. A gap between branches can admit light even in
// the middle of the crown. Direct light still uses the moving shadows.
import { sprig } from './twig.js'

const areas = new Map()
function leafArea(code) {
  if (areas.has(code)) return areas.get(code)
  let area = 0
  for (const { base, blade, tip } of sprig(code).leaves) {
    const width = (blade[0][0].distanceTo(blade[0][2]) + blade[1][0].distanceTo(blade[1][2])) * 0.5
    area += 0.792 * width * base.distanceTo(tip)
  }
  areas.set(code, area)
  return area
}

const directions = Array.from({ length: 12 }, (_, i) => {
  // Project a golden-angle disc onto the hemisphere. Rays are distributed
  // by projected solid angle, giving the zenith more weight.
  const angle = i * 2.39996323,
    r = Math.sqrt((i + 0.5) / 12)
  return [Math.cos(angle) * r, Math.sqrt(1 - r * r), Math.sin(angle) * r]
})

export function skylight(shoots) {
  const sky = new Float32Array(shoots.length)
  if (!shoots.length) return sky
  let x0 = Infinity,
    y0 = Infinity,
    z0 = Infinity,
    x1 = -Infinity,
    y1 = -Infinity,
    z1 = -Infinity
  for (const {
    centre: { x, y, z },
  } of shoots) {
    x0 = Math.min(x, x0)
    y0 = Math.min(y, y0)
    z0 = Math.min(z, z0)
    x1 = Math.max(x, x1)
    y1 = Math.max(y, y1)
    z1 = Math.max(z, z1)
  }
  const n = 28,
    side = n * n,
    k = (n - 3) / Math.max(0.51, x1 - x0, y1 - y0, z1 - z0)
  const optical = new Float32Array(side * n)
  for (const { centre, code, axes } of shoots) {
    const u = 1 + (centre.x - x0) * k,
      v = 1 + (centre.y - y0) * k,
      w = 1 + (centre.z - z0) * k
    const x = Math.floor(u),
      y = Math.floor(v),
      z = Math.floor(w)
    const i = x + y * n + z * side
    const cover = leafArea(code) * axes[0].length() * axes[1].length() * k * k
    // Half of randomly oriented leaf area is presented to a ray.
    // Allow a little skylight through a single layer of healthy leaves.
    const amount = cover * 0.418
    for (let c = 0; c <= 1; c++)
      for (let b = 0; b <= 1; b++)
        for (let a = 0; a <= 1; a++) {
          const weight = (a ? u - x : 1 + x - u) * (b ? v - y : 1 + y - v) * (c ? w - z : 1 + z - w)
          optical[i + a + b * n + c * side] += weight * amount
        }
  }
  for (let i = 0; i < shoots.length; i++) {
    const { centre } = shoots[i]
    const x = 1.5 + (centre.x - x0) * k,
      y = 1.5 + (centre.y - y0) * k,
      z = 1.5 + (centre.z - z0) * k
    let light = 0
    for (const [a, b, c] of directions) {
      let depth = 0
      for (
        let u = x + a, v = y + b, w = z + c;
        u > 0 && w > 0 && u < n && w < n && v < n;
        u += a, v += b, w += c
      ) {
        depth += optical[(u | 0) + n * (v | 0) + side * (w | 0)]
        if (depth > 5.5) break
      }
      light += Math.exp(-depth)
    }
    sky[i] = light / directions.length
  }
  return sky
}
