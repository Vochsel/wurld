// A point on the ground near a buttress sees very little sky. Stamp the
// actual cross sections of the wood into a local field shared by the soil
// and blades. Each successive ring reaches a wider patch of ground but
// occludes a smaller fraction of the receiving hemisphere.
import * as THREE from 'three'

export function rootField(n = 864, span = 48) {
  const pixels = new Uint8Array(n * n),
    scale = n / span
  const texture = new THREE.DataTexture(pixels, n, n, THREE.RedFormat)
  texture.minFilter = texture.magFilter = THREE.LinearFilter
  const origin = new THREE.Vector3(0, 0, 1 / span)
  let x = Infinity,
    z = Infinity

  // A line of overlapping footprints traces a ridge smoothly, including
  // sharp inward folds. Cache the falloff for different stamp sizes.
  const stamps = new Map()
  function brush(width) {
    const w = Math.min(24, Math.max(2, Math.round(width * scale)))
    if (!stamps.has(w)) {
      const samples = []
      for (let i = -w; i <= w; i++)
        for (let j = -w; j <= w; j++) {
          const r = (i * i + j * j) / (w * w)
          if (r < 1) samples.push([i, j, (1 - r) ** 2])
        }
      stamps.set(w, { samples, w })
    }
    return stamps.get(w)
  }
  function ring(section, tree, size, spread, light) {
    const [X, , Z, , angle, width] = tree
    const k = size * width * scale
    const a = Math.cos(angle) * k,
      b = Math.sin(angle) * k
    const u = (X - x) * scale + 0.5 * n - 0.5,
      v = (Z - z) * scale + 0.5 * n - 0.5
    const { samples, w } = brush(spread)
    const strength = Math.round(255 * light)
    let i, j
    for (let h = 0; h <= section.length; h++) {
      const p = section[h % section.length]
      const t = u + a * p.x + b * p.z,
        s = v + a * p.z - b * p.x
      if (h) {
        const m = Math.ceil(Math.hypot(t - i, s - j) / (0.62 * w))
        for (let q = 0; q < m; q++) {
          const cx = Math.round(i + ((t - i) * q) / m),
            cy = Math.round(j + ((s - j) * q) / m)
          if (cx < -w || cx >= n + w || cy < -w || cy >= n + w) continue
          for (const [dx, dy, opacity] of samples) {
            const px = cx + dx,
              py = cy + dy
            if (px < 0 || px >= n || py < 0 || py >= n) continue
            const id = py * n + px
            pixels[id] = Math.max(pixels[id], strength * opacity)
          }
        }
      }
      i = t
      j = s
    }
  }
  function update(pos, near, kinds) {
    // Snap by a whole number of texels and keep an unchanged interior
    // around the eye when a neighbouring patch is first requested.
    const step = span / 4
    if (Math.max(Math.abs(pos.x - x), Math.abs(pos.z - z)) < step * 0.61) return
    x = Math.round(pos.x / step) * step
    z = Math.round(pos.z / step) * step
    origin.set(x, z, 1 / span)
    pixels.fill(0)
    for (const t of near(x, z, span * 0.5 + 12)) {
      if (Math.max(Math.abs(t[0] - x), Math.abs(t[2] - z)) > span * 0.5 + 0.23 * t[3] * t[5] + 1) continue
      const form = kinds[t[7]]
      const slice = form.full.userData.slice
      if (!slice) continue
      const k = t[3] / form.tall
      const scale = Math.min(1.18, Math.max(0.52, Math.sqrt(k * t[5])))
      ring(slice(0.05 / k), t, k, 0.21 * scale, 0.94)
      ring(slice((0.05 + 0.082 * scale) / k), t, k, 0.47 * scale, 0.52)
      ring(slice((0.05 + 0.34 * scale) / k), t, k, 1.01 * scale, 0.25)
    }
    texture.needsUpdate = true
  }
  return { texture, origin, update }
}
