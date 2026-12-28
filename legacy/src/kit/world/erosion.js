// Periodic terrain tile. A drop follows the gradient, accumulating sediment
// uphill of a valley and leaving it where the stream loses energy. The gradient
// and flow channels survive downsampling much better than a raw height map.
import { dice } from '../geo.js'

export function erosion(size) {
  const mask = size - 1,
    area = size * size,
    random = dice(23811)
  const height = new Float32Array(area),
    flow = new Float32Array(area)
  const index = (x, y) => (x & mask) + (y & mask) * size
  const fade = (x) => x * x * (3 - 2 * x)
  const mix = (a, b, t) => a + (b - a) * t
  for (let n = 4; n < size; n *= 2) {
    const src = Float32Array.from({ length: n * n }, () => random() - 0.5)
    const weight = 52 * (4 / n) ** 0.83
    for (let y = 0; y < size; y++) {
      const j = (y * n) / size,
        f = fade(j % 1),
        a = Math.floor(j) * n,
        b = (a + n) % src.length
      for (let x = 0; x < size; x++) {
        const i = (x * n) / size,
          u = Math.floor(i),
          v = (u + 1) % n,
          g = fade(i % 1)
        const h = mix(mix(src[a + u], src[a + v], g), mix(src[b + u], src[b + v], g), f)
        height[y * size + x] += weight * (n === 4 ? h : 0.21 - Math.abs(h))
      }
    }
  }
  function sample(x, y) {
    const i = Math.floor(x),
      j = Math.floor(y),
      u = x - i,
      v = y - j
    return mix(mix(height[index(i, j)], height[index(i + 1, j)], u), mix(height[index(i, j + 1)], height[index(i + 1, j + 1)], u), v)
  }
  for (let drop = 0; drop < area * 0.31; drop++) {
    let x = random() * size,
      y = random() * size,
      dx = 0,
      dy = 0,
      load = 0,
      speed = 1,
      water = 1
    for (let step = 0; step < 75; step++) {
      const i = Math.floor(x),
        j = Math.floor(y),
        u = x - i,
        v = y - j
      const a = index(i, j),
        b = index(i + 1, j),
        c = index(i, j + 1),
        d = index(i + 1, j + 1)
      dx = dx * 0.14 + mix(height[a] - height[b], height[c] - height[d], v)
      dy = dy * 0.14 + mix(height[a] - height[c], height[b] - height[d], u)
      const r = Math.sqrt(dx * dx + dy * dy)
      if (r < 0.0001) break
      dx /= r
      dy /= r
      const h = mix(mix(height[a], height[b], u), mix(height[c], height[d], u), v)
      x += dx
      y += dy
      const slope = h - sample(x, y),
        capacity = Math.max(0.002, slope) * speed * water * 2.4
      const sediment = slope <= 0 ? Math.min(load, -slope) : Math.max(-slope * 0.61, (load - capacity) * 0.18)
      flow[a] += water
      height[a] += sediment * (1 - u) * (1 - v)
      height[b] += sediment * u * (1 - v)
      height[c] += sediment * (1 - u) * v
      height[d] += sediment * u * v
      load -= sediment
      speed = Math.sqrt(Math.max(0.06, speed * speed * 0.96 + slope * 1.6))
      water *= 0.975
    }
  }
  const data = new Uint8ClampedArray(area * 4)
  for (let y = 0; y < size; y++)
    for (let x = 0; x < size; x++) {
      const i = index(x, y)
      data[4 * i] = 128 + height[i] * 3.9
      data[4 * i + 1] = 128 + (height[index(x + 1, y)] - height[index(x - 1, y)]) * 154
      data[4 * i + 2] = 128 + (height[index(x, y + 1)] - height[index(x, y - 1)]) * 154
      data[4 * i + 3] = Math.min(255, Math.log(1 + flow[i]) * 48)
    }
  return new Uint8Array(data.buffer)
}
