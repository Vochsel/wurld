// Channel coordinates run along the surveyed stream and across its banks.
// Build a metric 2D field once, then sample it on the water and in the wave
// simulation. Heights and sizes are in metres. Velocities are in m/s.
import { clamp, lerp, soft, vnoise } from '../shared.js'

// Section flux is constant through the channel. The stream function runs
// from 0 at one bank to 1 at the other. Its rotated gradient is divergence
// free. Solve div(grad(psi)/conductance) = 0, favouring deep, open cells
// and making the interior of an obstruction nearly equipotential.
export function streamFunction(depth, width, length, dx, ds, iterations = 32, metric) {
  const n = length * width
  const psi = new Float32Array(n)
  const conductance = new Float32Array(n)
  const inv = new Float32Array(n)
  for (let i = 0; i < n; i += width) {
    let sum = 0
    for (let x = 0; x < width; x++) {
      const q = Math.pow(Math.max(0.00012, depth[i + x]), 1.48)
      conductance[i + x] = q
      psi[i + x] = sum + q * 0.5
      sum += q
    }
    for (let x = 1; x < width - 1; x++) psi[i + x] /= sum
    psi[i] = 0
    psi[i + width - 1] = 1
  }
  // Use the same face coefficient on each side of a cell boundary.
  const east = new Float32Array(n),
    south = new Float32Array(n)
  const aspect = (dx / ds) ** 2
  for (let i = 0; i < n; i++) {
    if (i % width < width - 1) {
      const arc = metric ? (metric[i] + metric[i + 1]) * 0.5 : 1
      east[i] = arc / (conductance[i] + conductance[i + 1])
    }
    if (i + width < n) {
      const arc = metric ? (metric[i] + metric[i + width]) * 0.5 : 1
      south[i] = aspect / (arc * (conductance[i] + conductance[i + width]))
    }
  }
  for (let i = width + 1; i < n - width - 1; i++) {
    inv[i] = 1 / (east[i - 1] + east[i] + south[i - width] + south[i])
  }
  // Successive over-relaxation, preserving the inlet and outlet profiles.
  for (let pass = 0; pass < iterations; pass++) {
    for (let j = width; j < n - width; j += width)
      for (let i = j + 1; i < j + width - 1; i++) {
        const s =
          psi[i - 1] * east[i - 1] +
          psi[i + 1] * east[i] +
          psi[i - width] * south[i - width] +
          psi[i + width] * south[i]
        psi[i] = clamp(psi[i] + 1.52 * (s * inv[i] - psi[i]))
      }
  }
  return psi
}

// Record rock obstructions from the fitted instance matrices. Widths vary
// with the waterline. A rock above the water is invisible to the solver.
export function wetRocks(stones) {
  const out = []
  for (const { objects } of stones.userData.batches) {
    for (const { transform, level } of objects) {
      const mat = transform.elements
      const v = Math.hypot(mat[1], mat[5] * 0.82, mat[9])
      const y = mat[13] - level
      if (y > v || y < -v - 0.1) continue
      const edge = Math.sqrt(Math.max(0.09, 1 - (y / v) ** 2))
      const a = Math.hypot(mat[0], mat[8], mat[4] * 0.81)
      const b = Math.hypot(mat[2], mat[10], mat[6] * 0.81)
      out.push([mat[12], mat[14], a * edge, b * edge, y + v])
    }
  }
  return out
}

function stonesByCell(rocks) {
  const grid = new Map()
  for (const rock of rocks) {
    const [x, z, a, b] = rock
    for (let j = Math.floor((z - b - 0.25) / 4); j <= Math.floor((z + b + 0.25) / 4); j++) {
      for (let i = Math.floor((x - a - 0.25) / 4); i <= Math.floor((x + a + 0.25) / 4); i++) {
        const id = i + j * 65536
        if (!grid.has(id)) grid.set(id, [])
        grid.get(id).push(rock)
      }
    }
  }
  return grid
}

// A potential flow rejoins immediately behind a rock. Carry the blocked
// streamline a short distance down its lee and let the two shear layers
// mix it out. Work on psi *before* taking its curl so the two banks
// retain the same flux. This is the mean wake, without vortex shedding.
function wakes(psi, depth, obstruction, width, length, dx, ds, sign) {
  const fade = Math.exp(-ds / Math.max(0.57, 4 * dx))
  const spread = Math.min(0.23, (0.014 * ds) / (dx * dx))
  const mix = (v, i) => fade * (v[i] + spread * (v[i - 1] + v[i + 1] - 2 * v[i]))
  let deficit = new Float32Array(width),
    memory = new Float32Array(width)
  let weight = new Float32Array(width),
    target = new Float32Array(width)
  for (let j = 0; j < length; j++) {
    const row = (sign > 0 ? j : length - j - 1) * width
    for (let f = 1; f < width - 1; f++) {
      const i = row + f,
        block = obstruction[i]
      const a = (weight[f] = mix(deficit, f) * (1 - block) + block)
      const b = (target[f] = mix(memory, f) * (1 - block) + block * psi[i])
      if (depth[i] > 0.033 && a > 0.001) {
        const beta = (0.56 + 0.57 * a) * soft(0.033, 0.22, depth[i])
        psi[i] = clamp(psi[i] + beta * (b - a * psi[i]))
      }
      obstruction[i] = a
    }
    ;[deficit, weight] = [weight, deficit]
    ;[memory, target] = [target, memory]
  }
}

export function channelField(c, ground, grid = stonesByCell(ground.waterRocks || []), maxSize = 8192) {
  const n = c.l.length
  const X = new Float32Array(n),
    Z = new Float32Array(n),
    S = new Float32Array(n)
  const sign = c.v[0] >= c.v[n - 1] ? 1 : -1
  // Keep the full cut bank inside the mesh in tight meanders.
  const half = c.w + (c.main ? 4.25 : 1.45)
  const width = Math.min(97, Math.ceil(half / (c.main ? 0.265 : 0.091)) * 2 + 1)
  for (let i = 0; i < n; i++) {
    const a = c.l[Math.max(i - 1, 0)],
      b = c.l[Math.min(i + 1, n - 1)]
    const k = 1 / Math.max(0.0001, Math.hypot(b[0] - a[0], b[1] - a[1]))
    X[i] = (b[0] - a[0]) * k
    Z[i] = (b[1] - a[1]) * k
    if (i) S[i] = S[i - 1] + Math.hypot(c.l[i][0] - a[0], c.l[i][1] - a[1])
  }
  const span = S[n - 1]
  const length = Math.min(maxSize, Math.max(3, Math.ceil(span / (c.main ? 0.34 : 0.115)) + 1))
  const dx = (half * 2) / (width - 1),
    ds = span / (length - 1)
  const depth = new Float32Array(length * width)
  const obstruction = new Float32Array(depth.length)
  const rows = []
  let section = 1
  for (let j = 0; j < length; j++) {
    const s = j * ds
    while (section < n - 1 && S[section] < s) section++
    const i = section - 1
    const L = Math.max(0.00001, S[section] - S[i]),
      t = clamp((s - S[i]) / L)
    const [a, b] = c.l[i],
      [A, B] = c.l[section]
    const x = lerp(a, A, t),
      z = lerp(b, B, t),
      y = lerp(c.v[i], c.v[section], t)
    const u = lerp(X[i], X[section], t),
      v = lerp(Z[i], Z[section], t),
      k = Math.hypot(u, v) || 1
    const slope = (c.v[section] - c.v[i]) / L
    const tx = u / k,
      tz = v / k
    rows.push({ x, y, z, tx, tz, slope, s })
    for (let f = 0; f < width; f++) {
      const across = f * dx - half,
        px = x - tz * across,
        pz = z + tx * across
      let d = y - ground.height(px, pz)
      if (d <= 0) continue
      const open = d
      const rocks = grid.get(Math.floor(px / 4) + Math.floor(pz / 4) * 65536)
      if (rocks)
        for (const [cx, cz, rx, rz, top] of rocks) {
          const dist = ((px - cx) / rx) ** 2 + ((pz - cz) / rz) ** 2
          if (dist < 1.72) d = Math.min(d, lerp(-top, d, soft(0.69, 1.72, dist)))
        }
      const index = j * width + f
      depth[index] = Math.max(0, d)
      obstruction[index] = soft(0.26, 0.97, (open - d) / Math.max(0.14, open))
    }
  }
  // On a bend two adjacent cross sections are closer on the inside bank.
  // The corresponding cell aspect applies both to the potential solve and
  // to the cross-stream derivative. Bound it where survey offsets fold.
  const metric = new Float32Array(depth.length)
  for (let j = 0; j < length; j++) {
    const a = rows[Math.max(0, j - 1)],
      b = rows[Math.min(length - 1, j + 1)]
    const curvature = (a.tx * b.tz - a.tz * b.tx) / Math.max(0.001, b.s - a.s)
    for (let f = 0; f < width; f++) metric[j * width + f] = clamp(1 - curvature * (f * dx - half), 0.38, 1.91)
  }
  const psi = streamFunction(depth, width, length, dx, ds, c.main ? 22 : 32, metric)
  wakes(psi, depth, obstruction, width, length, dx, ds, sign)
  const data = new Float32Array(depth.length * 4)
  // Use one discharge per reach. Absolute values are estimates unless the
  // recipe supplies a measured discharge in cubic metres per second.
  const discharge = c.discharge ?? (c.main ? c.w * 0.83 : c.w * 0.229)
  let upstream = new Float32Array(width)
  for (let m = 0; m < length; m++) {
    const j = sign > 0 ? m : length - 1 - m
    const { tx, tz, slope, x, z } = rows[j]
    const next = new Float32Array(width)
    for (let f = 1; f < width - 1; f++) {
      const i = j * width + f,
        d = depth[i]
      if (d < 0.002) continue
      const q = (discharge * sign) / Math.max(0.081, d)
      const along = (q * (psi[i + 1] - psi[i - 1])) / (2 * dx)
      const side =
        j > 0 && j < length - 1 ? (-q * (psi[i + width] - psi[i - width])) / (2 * ds * metric[i]) : 0
      const speed = Math.hypot(along, side)
      const brake = soft(0.008, 0.123, d) / Math.sqrt(1 + (speed * speed) / 2.1)
      const prev = i - width * sign
      const stone = m ? Math.max(0, d - depth[prev]) : 0
      const shear = Math.abs(depth[i - 1] - depth[i + 1]) * 0.5
      const shallow = soft(0.39, 0.03, d)
      const rapid = soft(0.009, 0.052, Math.abs(slope))
      const eddy = (0.66 * upstream[f] + 0.17 * (upstream[f - 1] + upstream[f + 1])) * Math.exp(-ds * 1.45)
      const trail = Math.max(eddy, soft(0.03, 0.29, stone + shear * 0.83))
      next[f] = trail
      const broken = clamp(
        (Math.max(trail, 0.85 * obstruction[i]) + 0.24 * shallow + 0.53 * rapid) *
          (0.51 + Math.min(speed, 1)) *
          (0.78 + 0.44 * vnoise(x + f * dx, z)),
      )
      data[i * 4] = (tx * along - tz * side) * brake
      data[i * 4 + 1] = (tz * along + tx * side) * brake
      data[i * 4 + 2] = Math.min(3, d)
      data[i * 4 + 3] = broken
    }
    upstream = next
  }
  return { c, rows, span, width, length, dx, ds, half, data }
}

export function flowFields(ground, maxSize = 8192) {
  const rocks = stonesByCell(ground.waterRocks || [])
  return ground.creeks.filter((c) => c.l.length > 1).map((c) => channelField(c, ground, rocks, maxSize))
}
