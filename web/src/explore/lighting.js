// The two following cascades keep their texel size for the entire flight.
// Zoom or altitude can change the footprint, never the shadow raster. The
// centre of the course stays cached, including during camera cuts.
export function sunOptions(renderer, quality, film) {
  const compact = quality === 'smooth'
  const high = quality === 'high'
  const limit = renderer.capabilities.maxTextureSize
  // The second map also carries the animated casters in its upper half.
  const sizes = compact ? [1536, 1536, 2560] : high ? [2560, 3072, 5120] : [2048, 2048, 4096]
  return {
    film,
    place: 490,
    reach: [30, 144],
    sizes: sizes.map((n, i) => Math.min(n, limit >> Number(i === 1))),
    interval: compact ? 1 / 24 : high ? 1 / 120 : 1 / 60,
  }
}

// Bias and penumbra slope have to change together. A metre of separation
// widens the penumbra by the same amount on each map, including in mist.
export function shadowProfile(radius, resolution, depth, i) {
  const texel = (2 * radius) / resolution
  return {
    bias: -[1.04, 1.16, 1.24][i] * texel / depth,
    normalBias: [0.36, 0.39, 0.32][i] * texel,
    // The solar disc plus a small allowance for diffuse atmospheric light.
    penumbra: (0.006 * depth) / texel,
  }
}

// A shadow is below the highest up-sun obstruction, after subtracting
// the rise of the light ray. Sweep from the sun-facing boundary. Each
// row propagates the peaks from the preceding row shifted by the slope
// across it. Work per sun change is linear in the survey area, even at
// dawn. Keep this independent of camera location and clip planes.
export function hillLight(size, span, sample) {
  const cell = span / size
  const terrain = new Float32Array(size * size)
  const peaks = new Float32Array(terrain.length)
  for (let z = 0; z < size; z++) {
    for (let x = 0; x < size; x++) {
      terrain[z * size + x] = sample((x + .5) * cell - span / 2, (z + .5) * cell - span / 2)
    }
  }
  return (sun, ceiling) => {
    const across = Math.abs(sun.x) > Math.abs(sun.z)
    const major = across ? sun.x : sun.z
    const minor = across ? sun.z : sun.x
    const stride = across ? size : 1
    const step = (across ? 1 : size) * (major < 0 ? 1 : -1)
    const first = major < 0 ? 0 : -(size - 1) * step
    const slope = minor / Math.max(1e-6, Math.abs(major))
    const run = cell * Math.hypot(1, slope)
    const rise = Math.max(.012 * run, cell * sun.y / Math.max(1e-6, Math.abs(major)))
    // Local meshes already shadow the ground. Start beyond the first
    // few cells to avoid self-shadow on a coarse slope near the camera.
    const lag = Math.max(1, Math.ceil(39 / run))
    const offset = Math.floor(lag * slope)
    const fraction = lag * slope - offset
    const neighbour = Math.sign(slope) * stride
    const weight = Math.abs(slope)
    for (let row = 0; row < size; row++) {
      let p = first + row * step
      for (let j = 0; j < size; j++, p += stride) {
        const prev = p - step
        const inside = row > 0 && j + slope >= 0 && j + slope <= size - 1
        const ridge = inside ? peaks[prev] * (1 - weight) + peaks[prev + neighbour] * weight - rise : -1e3
        peaks[p] = Math.max(terrain[p], ridge)
        if (row < lag || j + offset < 0 || j + offset + fraction > size - 1) {
          ceiling[p] = -1e3
        } else {
          const q = p - lag * step + stride * offset
          const edge = fraction ? peaks[q] * (1 - fraction) + peaks[q + stride] * fraction : peaks[q]
          ceiling[p] = Math.max(-1e3, edge - lag * rise)
        }
      }
    }
  }
}
