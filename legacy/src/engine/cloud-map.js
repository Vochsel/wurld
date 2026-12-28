import * as THREE from 'three'
import { dice, lerp } from './shared.js'

// A 64 km weather field shared by the volume and the sun map. Warp the
// coordinates before adding the smallest cells. This breaks up the grid of
// the broad systems without repeating the same cluster every few kilometres.
const size = 512
function grid(random, n) {
  const samples = Float32Array.from({ length: n * n }, random)
  return (x, z) => {
    const X = (x - Math.floor(x)) * n,
      Z = (z - Math.floor(z)) * n
    const i = Math.floor(X),
      j = Math.floor(Z),
      row = j * n,
      next = ((j + 1) % n) * n,
      right = (i + 1) % n
    let a = X - i,
      b = Z - j
    a *= a * (3 - 2 * a)
    b *= b * (3 - 2 * b)
    return lerp(
      lerp(samples[row + i], samples[row + right], a),
      lerp(samples[next + i], samples[next + right], a),
      b,
    )
  }
}

export function cloudMap(seed = 151) {
  const random = dice(seed)
  const [low, mid, small, fine, eddy, lift] = [9, 28, 57, 137, 79, 23].map((n) => grid(random, n))
  const data = new Uint8Array(size * size * 4)
  for (let j = 0, k = 0; j < size; j++)
    for (let i = 0; i < size; i++) {
      const x = (i + 0.5) / size,
        z = (j + 0.5) / size
      const u = x + 0.008 * (eddy(x, z) - 0.5),
        v = z + 0.007 * (eddy(z, x) - 0.5)
      const a = low(u, v),
        b = mid(u, v),
        c = small(u, v),
        d = fine(x, z)
      data[k++] = 255 * (0.258 * a + 0.343 * b + 0.251 * c + 0.148 * d) // moisture
      data[k++] = 255 * (0.66 * lift(u, v) + 0.34 * c) // vertical development
      data[k++] = 255 * (0.41 * a + 0.34 * b + 0.25 * d) // depth of stratus
      data[k++] = 255 * eddy(u, v) // scud
    }
  const map = new THREE.DataTexture(data, size, size)
  map.wrapS = map.wrapT = THREE.RepeatWrapping
  map.minFilter = map.magFilter = THREE.LinearFilter
  map.needsUpdate = true
  return map
}
