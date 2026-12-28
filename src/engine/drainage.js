// The bed includes the graded course and compacted paths. Simulate a short
// burst on saturated ground once, before shading. Weather then controls how
// much of this local storage is exposed above the thatch. All units are m.
import { clamp, fbm, vnoise } from './shared.js'

// A conservative finite volume step. Use a common water surface for the
// four fluxes and a separate destination buffer so neither sweep order
// nor an odd/even neighbour pairing imprints tracks on a hillside.
export function settle(bed, water, n, rounds = 22, flux = null) {
  const length = n * n
  const delta = new Float32Array(length)
  for (let r = 0; r < rounds; r++) {
    delta.fill(0)
    for (let k = 0; k < length; k++) {
      const d = water[k]
      if (d <= 0.00001) continue
      const y = bed[k] + d
      const w = k % n
      const left = w > 0 ? Math.max(0, y - bed[k - 1] - water[k - 1]) : 0
      const right = w + 1 < n ? Math.max(0, y - bed[k + 1] - water[k + 1]) : 0
      const up = k >= n ? Math.max(0, y - bed[k - n] - water[k - n]) : 0
      const down = k < length - n ? Math.max(0, y - bed[k + n] - water[k + n]) : 0
      const flow = left + right + up + down
      if (!flow) continue
      // A cell cannot shed more than its own volume, or overshoot a
      // common level with all four neighbours in one step.
      const amount = Math.min(0.197, (0.83 * d) / flow)
      // Integrated outflow and its signed components. These diagnostics
      // drive films and ripple advection. They never add water to a cell.
      if (flux) {
        flux.total[k] += flow * amount
        flux.x[k] += (right - left) * amount
        flux.z[k] += (down - up) * amount
      }
      delta[k] -= flow * amount
      if (left) delta[k - 1] += left * amount
      if (right) delta[k + 1] += right * amount
      if (up) delta[k - n] += up * amount
      if (down) delta[k + n] += down * amount
    }
    for (let k = 0; k < length; k++) water[k] += delta[k]
  }
  return water
}

export function discharge(n) {
  return { total: new Float32Array(n * n), x: new Float32Array(n * n), z: new Float32Array(n * n) }
}

// Four quadrants in the same array as the turf. A one-cell overlap on
// either side of each seam gives hardware filtering across both axes.
// It replaces the unused outermost cells where the survey tapers out.
export function packRunoff(water, flux, n) {
  const size = n / 2
  const bytes = new Uint8Array(n * n * 4)
  const q = flux.total
  let k = 0
  for (let tile = 0; tile < 4; tile++) {
    const x0 = 1 + (tile & 1) * (size - 2),
      z0 = 1 + (tile >> 1) * (size - 2)
    for (let z = z0; z < z0 + size; z++)
      for (let x = x0; x < x0 + size; x++) {
        const i = z * n + x
        // Mark converging streams by excess discharge above the local
        // sheet. Depth is in half-mm steps, signed flow in [-127,127].
        const sheet =
          x < 3 || x >= n - 3 || z < 3 || z >= n - 3
            ? q[i]
            : 0.25 * (q[i - 3] + q[i + 3] + q[i - 3 * n] + q[i + 3 * n])
        const norm = 127 / Math.max(0.00001, q[i])
        bytes[k++] = Math.round(Math.min(255, 2000 * water[i]))
        bytes[k++] = Math.round(Math.min(255, 1000 * Math.max(0, q[i] - 0.91 * sheet)))
        bytes[k++] = 128 + Math.round(norm * flux.x[i])
        bytes[k++] = 128 + Math.round(norm * flux.z[i])
      }
  }
  return bytes
}

export function drainage(play, size = 384) {
  const n = size * 2
  const { span, a, b, read } = play
  const bed = new Float32Array(n * n),
    storage = new Float32Array(n * n)
  const cell = span / n
  const stride = play.n / n
  for (let z = 0, k = 0; z < n; z++)
    for (let x = 0; x < n; x++, k++) {
      const px = (x + 0.5) * cell - span / 2,
        pz = (z + 0.5) * cell - span / 2
      const m = (Math.floor((z + 0.5) * stride) * play.n + Math.floor((x + 0.5) * stride)) * 4
      const paving = clamp((Math.max(b[m], b[m + 1]) - 115) / 24)
      const green = clamp((a[m] - 105) / 38)
      const sand = clamp((a[m + 2] - 118) / 22)
      const river = clamp((b[m + 3] - 124) / 24)
      // Small (millimetres) bed variation on levelled surfaces. Ponding
      // follows survey contours on the approaches, even across mowing seams.
      const pore = fbm(0.239 * px + 13, 0.239 * pz - 28, 2) - 0.5
      const relief = vnoise(0.53 * px + 0.31 * pz, 0.31 * px - 0.53 * pz + 31) - 0.5
      bed[k] =
        read.linear(px, pz) + (0.044 * pore + 0.028 * relief) * (1 - Math.max(0.68 * green, 0.51 * paving))
      storage[k] = (0.01 + 0.004 * pore + 0.009 * paving - 0.004 * green) * (1 - 0.86 * sand) * (1 - river)
    }
  const flux = discharge(n)
  settle(bed, storage, n, 22, flux)
  return packRunoff(storage, flux, n)
}
