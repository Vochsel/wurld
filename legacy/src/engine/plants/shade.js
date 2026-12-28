// Low frequency contact and sky occlusion underneath each crown. This survives
// changes of LOD and blockers just outside the camera or the shadow cascades.
// R is diffuse sky visibility. G measures how enclosed the trunk is. B is
// contact at roots and low shrubs. Alpha stores inverted height above soil
// in fifths of a metre for occlusion tests.
import * as THREE from 'three'

function fillCover(data, trees, n, span) {
  const k = n / span
  for (const [x, , z, h, , width] of trees) {
    const u = (x + span * 0.5) * k - 0.5,
      v = (z + span * 0.5) * k - 0.5
    const radius = Math.max(1.4, h * 0.76 * width) * k
    if (u < -radius || v < -radius || u > n + radius || v > n + radius) continue
    const a = Math.max(0, Math.floor(u - radius)),
      b = Math.min(n - 1, Math.ceil(u + radius))
    const c = Math.max(0, Math.floor(v - radius)),
      d = Math.min(n - 1, Math.ceil(v + radius))
    const root = 1 / ((0.45 + 0.1 * h) * k) ** 2
    for (let j = c; j <= d; j++)
      for (let i = a; i <= b; i++) {
        const q = (j * n + i) * 4,
          r = (i - u) ** 2 + (j - v) ** 2
        const w = Math.max(0, 1 - r / (radius * radius))
        if (w === 0) continue
        data[q] *= 1 - 0.42 * w * w
        data[q + 3] = Math.min(data[q + 3], Math.max(0, 255 - 5 * h * Math.min(1, 2.4 * w * w)))
        data[q + 1] *= 1 - 0.27 * w
        data[q + 2] *= 1 - 0.77 * Math.max(0, 1 - r * root) ** 2
      }
  }
}
// Two scales share one sampler on machines with 16 fragment texture units.
export function coverMap(trees, n = 1344) {
  const data = new Uint8Array(n * n * 8).fill(255)
  fillCover(data.subarray(0, n * n * 4), trees, n, 768)
  fillCover(data.subarray(n * n * 4), trees, n, 5200)
  const map = new THREE.DataArrayTexture(data, n, n, 2)
  map.generateMipmaps = true
  map.magFilter = THREE.LinearFilter
  map.minFilter = THREE.LinearMipmapLinearFilter
  map.needsUpdate = true
  return map
}
