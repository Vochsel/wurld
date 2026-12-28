// Reads a baked place (tools/bake-geo.py). x is east, z is south, y is up, all in metres from its centre.
import { clamp, lerp } from './shared.js'

const TYPES = { int16: Int16Array, uint8: Uint8Array, float32: Float32Array }
export async function loadGeo(id) {
  const base = `${import.meta.env.BASE_URL}worlds/${id}/`
  async function fetchPart(name, kind) {
    const response = await fetch(base + name)
    if (!response.ok) throw new Error('Missing world survey ' + base + name)
    return response[kind]()
  }
  const [g, b] = await Promise.all([fetchPart('geo.json', 'json'), fetchPart('geo.bin', 'arrayBuffer')])
  return unpackSurvey(g, b)
}

// Share the grid offsets and encodings with offline camera checks.
export function unpackSurvey(g, b) {
  for (const [name, part] of Object.entries(g.parts)) {
    if (!TYPES[part.type]) throw new Error('Unknown grid encoding for ' + name)
    part.data = new TYPES[part.type](
      b,
      part.at,
      part.shape.reduce((a, c) => a * c, 1),
    )
    part.name = name
  }
  return indexSurvey(g)
}
export function indexSurvey(g) {
  g.find = (f) => g.features.filter(f)
  g.is = (k, v) => g.features.filter((f) => (v ? f.t[k] === v : k in f.t))
  return g
}
// bilinear and smooth-cubic reads of a square grid of cell centres
export function reader({ data, shape: [n], span, scale = 1 }) {
  const at = (i, j) => data[clamp(j, 0, n - 1) * n + clamp(i, 0, n - 1)] * scale
  const linear = (x, z) => {
    const u = ((x + span / 2) / span) * n - 0.5,
      v = ((z + span / 2) / span) * n - 0.5,
      i = Math.floor(u),
      j = Math.floor(v),
      f = u - i,
      g = v - j
    return lerp(lerp(at(i, j), at(i + 1, j), f), lerp(at(i, j + 1), at(i + 1, j + 1), f), g)
  }
  const w = (t) => [
    (1 - t) ** 3 / 6,
    (3 * t ** 3 - 6 * t * t + 4) / 6,
    (-3 * t ** 3 + 3 * t * t + 3 * t + 1) / 6,
    t ** 3 / 6,
  ]
  const cubic = (x, z) => {
    const u = ((x + span / 2) / span) * n - 0.5,
      v = ((z + span / 2) / span) * n - 0.5,
      i = Math.floor(u),
      j = Math.floor(v),
      a = w(u - i),
      b = w(v - j)
    let s = 0
    for (let q = 0; q < 4; q++) for (let p = 0; p < 4; p++) s += a[p] * b[q] * at(i + p - 1, j + q - 1)
    return s
  }
  // A regular output grid only needs one set of cubic weights per axis.
  // Filter rows first to avoid doing sixteen source reads per output pixel.
  function raster(width, size) {
    const offset = new Int32Array(size * 4),
      weights = new Float64Array(size * 4)
    const rows = new Float32Array(n * size)
    for (let i = 0; i < size; i++) {
      const u = ((((i + 0.5) / size - 0.5) * width) / span) * n + (n - 1) / 2
      const m = Math.floor(u)
      weights.set(w(u - m), i * 4)
      for (let k = 0; k < 4; k++) offset[i * 4 + k] = clamp(m + k - 1, 0, n - 1)
    }
    for (let j = 0; j < n; j++)
      for (let i = 0; i < size; i++) {
        let sum = 0
        for (let k = 4 * i; k < 4 * i + 4; k++) sum += weights[k] * data[j * n + offset[k]]
        rows[j * size + i] = sum * scale
      }
    const grid = new Float32Array(size * size)
    for (let j = 0; j < size; j++)
      for (let k = 4 * j; k < 4 * j + 4; k++) {
        const row = offset[k] * size,
          weight = weights[k]
        for (let i = 0; i < size; i++) grid[j * size + i] += weight * rows[row + i]
      }
    return grid
  }
  return { linear, cubic, raster, span, n }
}
// rounds the corners of an outline
export function chaikin(l, times = 2, closed = true) {
  for (; times--;) {
    const o = []
    const n = l.length - (closed && l[0][0] === l.at(-1)[0] && l[0][1] === l.at(-1)[1] ? 1 : 0)
    if (!closed) o.push(l[0])
    for (let i = 0; i < (closed ? n : n - 1); i++) {
      const a = l[i],
        b = l[(i + 1) % n]
      o.push(
        [a[0] * 0.75 + b[0] * 0.25, a[1] * 0.75 + b[1] * 0.25],
        [a[0] * 0.25 + b[0] * 0.75, a[1] * 0.25 + b[1] * 0.75],
      )
    }
    if (!closed) o.push(l.at(-1))
    l = o
  }
  return l
}
export function resample(l, step) {
  if (!Number.isFinite(step) || step <= 0) throw new RangeError('Expected positive spacing')
  if (!l.length) return []
  const o = [l[0].slice()]
  let left = step
  for (let i = 1; i < l.length; i++) {
    let [x, z] = l[i - 1]
    const [X, Z] = l[i]
    let d = Math.hypot(X - x, Z - z)
    while (d >= left && d > 0) {
      x += ((X - x) * left) / d
      z += ((Z - z) * left) / d
      o.push([x, z])
      d = Math.hypot(X - x, Z - z)
      left = step
    }
    left -= d
  }
  const [x, z] = l.at(-1),
    [a, b] = o.at(-1)
  if (Math.hypot(a - x, b - z) > 1e-8) o.push([x, z])
  else o[o.length - 1] = [x, z]
  return o
}
export const inside = (l, x, z) => {
  let c = false
  for (let i = 0, j = l.length - 1; i < l.length; j = i++)
    if (
      l[i][1] > z !== l[j][1] > z &&
      x < ((l[j][0] - l[i][0]) * (z - l[i][1])) / (l[j][1] - l[i][1]) + l[i][0]
    )
      c = !c
  return c
}
export const centre = (l) => {
  let x = 0,
    z = 0
  for (const p of l) {
    x += p[0]
    z += p[1]
  }
  return [x / l.length, z / l.length]
}

// Signed distances to outlines (below zero inside) and to lines, on an n x n grid.
export function field(span, n, D) {
  const s = span / n,
    o = -span / 2 + s / 2,
    out = new Float32Array(n * n).fill(D)
  const near = (a, b, hit, reach = D) => {
    const i0 = clamp(Math.floor((Math.min(a[0], b[0]) - reach - o) / s), 0, n),
      i1 = clamp(Math.ceil((Math.max(a[0], b[0]) + reach - o) / s) + 1, 0, n),
      j0 = clamp(Math.floor((Math.min(a[1], b[1]) - reach - o) / s), 0, n),
      j1 = clamp(Math.ceil((Math.max(a[1], b[1]) + reach - o) / s) + 1, 0, n)
    const dx = b[0] - a[0],
      dz = b[1] - a[1],
      L = dx * dx + dz * dz || 1e-9
    for (let j = j0; j < j1; j++)
      for (let i = i0; i < i1; i++) {
        const x = o + i * s - a[0],
          z = o + j * s - a[1],
          t = clamp((x * dx + z * dz) / L),
          d = Math.hypot(x - dx * t, z - dz * t)
        if (d < reach) hit(j * n + i, d, t)
      }
  }
  return {
    out,
    areas(list) {
      const inn = new Uint8Array(n * n)
      for (const l of list) {
        const m = l.length
        for (let i = 0; i < m; i++)
          near(l[i], l[(i + 1) % m], (k, d) => {
            if (d < out[k]) out[k] = d
          })
        fillPolygon(inn, l, span, n)
      }
      for (let k = 0; k < out.length; k++) if (inn[k]) out[k] = -out[k]
      return out
    },
    // lines: [{ l: points, w: half width, v: a value at each point }]. Distances are from the edge; value is carried out sideways
    lines(list) {
      const val = new Float32Array(n * n)
      for (const { l, w, v } of list)
        for (let i = 1; i < l.length; i++)
          near(
            l[i - 1],
            l[i],
            (k, d, t) => {
              if (d - w < out[k]) {
                out[k] = d - w
                if (v) val[k] = lerp(v[i - 1], v[i], t)
              }
            },
            D + w,
          )
      return { d: out, v: val }
    },
  }
}

// Scan conversion at cell centres, using the same even/odd rule as inside().
export function fillPolygon(inn, l, span, n) {
  const s = span / n,
    o = -span / 2 + s / 2,
    m = l.length
  let z0 = Infinity,
    z1 = -Infinity
  for (const p of l) {
    z0 = Math.min(z0, p[1])
    z1 = Math.max(z1, p[1])
  }
  for (let j = clamp(Math.ceil((z0 - o) / s), 0, n); j < clamp(Math.ceil((z1 - o) / s), 0, n); j++) {
    const z = o + j * s,
      X = []
    for (let i = 0; i < m; i++) {
      const a = l[i],
        b = l[(i + 1) % m]
      if (a[1] > z !== b[1] > z) X.push(a[0] + ((z - a[1]) * (b[0] - a[0])) / (b[1] - a[1]))
    }
    X.sort((a, b) => a - b)
    for (let q = 0; q + 1 < X.length; q += 2)
      for (
        let i = clamp(Math.ceil((X[q] - o) / s), 0, n);
        i < clamp(Math.ceil((X[q + 1] - o) / s), 0, n);
        i++
      )
        inn[j * n + i] = 1
  }
  return inn
}
