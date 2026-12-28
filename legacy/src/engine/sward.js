// Local management and seamless, band-limited fields for turf. We bake
// the octaves once so even a dense near patch can afford the same patterns
// as the distant ground. Layers share a sampler and a complete mip chain.
import * as THREE from 'three'
import { clamp, dice, lerp } from './shared.js'

// Adjacent surveyed plots can share a run of edges. Remove those internal
// seams before smoothing the mower's path. Follow the original boundary at
// corner-only contacts, switching rings only across a shared edge.
export function mowingContours(polygons) {
  const edges = new Map()
  for (const line of polygons) {
    const a = line.filter((p, i) => String(p) !== String(line[(i + 1) % line.length]))
    if (a.length < 3) continue
    const signed = a.reduce((area, [x, z], k) => {
      const [u, v] = a[(k + 1) % a.length]
      return area + x * v - z * u
    }, 0)
    if (signed < 0) a.reverse()
    const ring = a.map((p) => ({ p }))
    for (const [i, edge] of ring.entries()) {
      edge.next = ring[(i + 1) % ring.length]
      const p = edge.p,
        q = edge.next.p
      // Duplicate faces are ambiguous. Preserve those outlines untouched.
      if (edges.has(p + '>' + q)) return polygons
      const reverse = edges.get(q + '>' + p)
      if (reverse) {
        reverse.shared = edge
        edge.shared = reverse
      }
      edges.set(p + '>' + q, edge)
    }
  }
  const outlines = []
  for (const start of edges.values()) {
    if (start.shared || start.used) continue
    const contour = []
    let edge = start
    do {
      edge.used = true
      contour.push(edge.p)
      edge = edge.next
      while (edge.shared) edge = edge.shared.next
    } while (!edge.used)
    if (contour.length >= 3) outlines.push(contour)
  }
  return outlines
}

function octave(size, rand) {
  const cells = Float32Array.from({ length: size * size }, () => rand() - 0.5)
  const value = (x, z) => cells[((z + size) % size) * size + ((x + size) % size)]
  return (u, v) => {
    u *= size
    v *= size
    const x = Math.floor(u),
      z = Math.floor(v)
    let a = u - x,
      b = v - z
    a *= a * (3 - 2 * a)
    b *= b * (3 - 2 * b)
    return lerp(lerp(value(x, z), value(x + 1, z), a), lerp(value(x, z + 1), value(x + 1, z + 1), a), b)
  }
}

export function grainField(n, seed) {
  const noise = dice(seed)
  const [warp, broad, rain, tuft, a, b, stem] = [6, 7, 11, 19, 39, 81, 162].map((k) => octave(k, noise))
  const out = new Uint8Array(n * n * 4)
  const byte = (v) => Math.round(255 * clamp(0.5 + v))
  for (let j = 0, m = 0; j < n; j++)
    for (let i = 0; i < n; i++, m += 4) {
      const u = (i + 0.5) / n,
        v = (j + 0.5) / n
      const s = u + 0.067 * warp(u, v) + 0.024 * rain(u, v)
      const t = v + 0.073 * broad(u, v) + 0.022 * warp(v, u)
      const x = s + 0.011 * tuft(s, t),
        y = t + 0.015 * tuft(t, s)
      const p = a(x, y),
        q = b(x, y),
        r = stem(u, v)
      out[m] = byte(0.69 * broad(s, t) + 0.39 * tuft(x, y) + 0.24 * p + 0.16 * q + 0.08 * r)
      out[m + 1] = byte(0.67 * rain(t, s) + 0.36 * tuft(y, x) + 0.28 * b(y, x) + 0.14 * stem(s, t))
      out[m + 2] = byte(0.61 * p + 0.42 * q + 0.38 * r + 0.32 * (noise() - 0.5))
      out[m + 3] = byte(0.7 * tuft(t, u) + 0.38 * a(v, s) + 0.3 * b(v, u) + 0.26 * stem(t, v))
    }
  return out
}

// Several sizes of scars with a blunt mouth and a torn end. This sheet
// covers 9 m of a tee, with most damage in the centre of practice clusters.
export function divotField(n, seed) {
  const rand = dice(seed)
  const out = new Uint8Array(n * n * 4)
  for (let i = 0; i < 103; i++) {
    const x0 = rand() * n,
      y0 = rand() * n
    const count = 1 + Math.floor(rand() ** 4 * 9)
    for (let j = 0; j < count; j++) {
      const x = x0 + (rand() - 0.5) * n * 0.068,
        y = y0 + (rand() - 0.5) * n * 0.047
      const length = ((0.055 + 0.115 * rand()) * n) / 9
      const width = length * (0.26 + 0.29 * rand())
      const lean = rand() * 0.5 - 0.25,
        age = rand(),
        fine = rand()
      for (let z = Math.floor(y - width - length * 0.29 - 2); z <= y + width + length * 0.29 + 2; z++)
        for (let s = Math.floor(x - length * 0.6 - 2); s <= x + length * 0.6 + 2; s++) {
          const t = (s - x) / length + 0.5
          const w = (z - y + (x - s) * lean) / width
          const f = Math.min(t, 1 - t, 0.5 - Math.abs(w) * (0.67 + 0.61 * t))
          const edge = clamp(0.35 + f * 4.5 + 0.53 * (rand() - 0.5))
          if (!edge) continue
          const m = (((z + n) % n) * n + ((s + n) % n)) * 4
          const opacity = edge * (0.29 + 0.71 * age)
          out[m] = Math.max(out[m], 255 * opacity)
          out[m + 1] = Math.max(out[m + 1], 255 * edge * (1 - age))
          out[m + 2] = Math.max(out[m + 2], 255 * opacity * clamp(4 * t) * (1 - clamp(4 * t - 3)))
          out[m + 3] = Math.max(out[m + 3], 255 * opacity * fine)
        }
    }
  }
  return out
}

// The contact texture has two spare channels. Store a broad creek-side
// moisture gradient in B and the irregular overlap of sprinkler throws in A.
// They are sampled in survey space, independently of the moving footprint.
function irrigation(pixels, plan, n, seed) {
  const r = dice(seed)
  const unit = 768 / n
  function cover(x, z, radius, amount, channel) {
    const i0 = Math.max(0, Math.floor((384 + x - radius) / unit))
    const i1 = Math.min(n, Math.ceil((384 + x + radius) / unit))
    const j0 = Math.max(0, Math.floor((384 + z - radius) / unit))
    const j1 = Math.min(n, Math.ceil((384 + z + radius) / unit))
    for (let j = j0; j < j1; j++)
      for (let i = i0; i < i1; i++) {
        const u = (i + 0.5) * unit - 384 - x
        const v = (j + 0.5) * unit - 384 - z
        const d = (u * u + v * v) / (radius * radius)
        if (d >= 1) continue
        const k = 4 * (i + j * n) + channel
        pixels[k] = Math.max(pixels[k], Math.round(255 * amount * (1 - d) * (1 - d)))
      }
  }
  for (const { l: line } of plan.creeks ?? []) {
    for (let k = 1; k < line.length; k++) {
      const [x, z] = line[k - 1]
      const dx = line[k][0] - x,
        dz = line[k][1] - z
      const m = Math.max(1, Math.ceil(Math.hypot(dx, dz) / 10))
      for (let i = k > 1 ? 1 : 0; i <= m; i++) cover(x + (dx * i) / m, z + (dz * i) / m, 87, 1, 2)
    }
  }
  // A second routing often targets another cup on the same green.
  const greens = []
  for (const hole of plan.holes ?? []) {
    if (!hole.pin || !hole.tee || greens.some(([x, z]) => Math.hypot(hole.pin[0] - x, hole.pin[1] - z) < 8))
      continue
    greens.push(hole.pin)
    const [x, z] = hole.tee
    const dx = hole.pin[0] - x,
      dz = hole.pin[1] - z
    const length = Math.hypot(dx, dz)
    for (let d = 5 + 8 * r(); d < length; d += 17 + 12 * r()) {
      const side = (r() - 0.5) * 21
      cover(
        x + (dx * d - dz * side) / length,
        z + (dz * d + dx * side) / length,
        23 + 13 * r(),
        0.61 + 0.39 * r(),
        3,
      )
    }
  }
}

export function sward(plan, seed = 1, n = 384, dynamic = false, runoff = null) {
  const layer = n * n * 4
  const layers = runoff ? 4 + runoff.length / layer : dynamic ? 4 : 3
  const data = new Uint8Array(layer * layers)
  for (let j = 0, k = 0; j < n; j++)
    for (let i = 0; i < n; i++, k += 4) {
      const x = ((i + 0.5) / n - 0.5) * 768,
        z = ((j + 0.5) / n - 0.5) * 768
      const d = plan.mow(x, z)
      data[k] = Math.round(127.5 + 127 * d[0])
      data[k + 1] = Math.round(127.5 + 127 * d[1])
      data[k + 2] = 255 * clamp(plan.lawn(x, z))
      data[k + 3] = 255 * (1 - clamp(plan.shade?.(x, z) ?? 0))
    }
  data.set(grainField(n, seed + 79215), layer)
  data.set(divotField(n, seed + 153), 2 * layer)
  if (layers >= 4) irrigation(data.subarray(3 * layer, 4 * layer), plan, n, seed + 1266)
  if (runoff) data.set(runoff, 4 * layer)
  const tx = new THREE.DataArrayTexture(data, n, n, layers)
  tx.wrapS = tx.wrapT = THREE.RepeatWrapping
  tx.magFilter = THREE.LinearFilter
  tx.minFilter = THREE.LinearMipmapLinearFilter
  tx.generateMipmaps = true
  tx.needsUpdate = true
  return tx
}
// Closed leaves below the visible blades. A projected leaf has a darker
// sheath, a crease and an older cut end. Rasterise along the dominant axis
// of the midrib so the cost follows the area of the leaf. Depth wins on
// crossings, including where a long stolon wraps round to the next tile.
// RGB is sRGB albedo, A is relative height for the normal field and AO.
export function clippingField(n, seed) {
  const field = new Uint8ClampedArray(n * n * 4)
  const r = dice(seed)
  const scale = n / 1024
  const flows = octave(25, r)
  for (let i = 0; i < field.length; i += 4) {
    const age = r()
    field[i] = 31 + 22 * age
    field[i + 1] = 47 + 21 * age
    field[i + 2] = 17 + 9 * age
    field[i + 3] = 15 + 18 * age
  }
  const wrap = (p) => ((p % n) + n) % n
  const count = 22600
  for (let i = 0; i < count; i++) {
    const u = r(),
      v = r()
    const wave = flows(u, v),
      density = flows(v, u)
    const stem = i < 1700
    const direction = wave * 7.29 + r() * 4.27
    const sprays = stem ? 1 : 2 + Math.floor(2.19 * r() + 0.5 + density)
    for (let j = 0; j < sprays; j++) {
      const a = direction + j * 2.4 + 0.54 * (r() - 0.5)
      const x = Math.cos(a),
        y = Math.sin(a)
      const horizontal = Math.abs(x) > Math.abs(y)
      const major = horizontal ? x : y
      const slope = (horizontal ? y : x) / major
      const start = (horizontal ? u : v) * n + (r() - 0.5) * 4 * scale
      const offset = (horizontal ? v : u) * n + (r() - 0.5) * 5 * scale
      const length = major * scale * (stem ? 37 + r() * 41 : 5.7 + 14.4 * r())
      const width = (scale * (0.89 + r() * 1.43)) / Math.abs(major)
      const curl = length * (r() - 0.5) * (stem ? 0.27 : 0.51)
      const dry = r() < (stem ? 0.495 : 0.065)
      const bright = 0.8 + r() * 0.32
      const shade = (r() - 0.5) * 24
      const red = (dry ? 182 : 122 + shade) * bright
      const green = (dry ? 148 : 154 - 0.37 * shade) * bright
      const blue = (dry ? 76 : 69 + 0.42 * shade) * bright
      const height = stem ? 47 + r() * 46 : 113 + 121 * r()
      const end = r()
      const first = Math.ceil(Math.min(start, start + length))
      const last = Math.floor(Math.max(start, start + length))
      for (let q = first; q <= last; q++) {
        const t = (q - start) / length
        const centre = offset + slope * (q - start) + curl * 4 * t * (1 - t)
        const radius = width * (stem ? 1 : 1 - 0.25 * t - end * 0.44 * t * t * t)
        const stop = Math.floor(centre + radius + 0.5)
        const row = wrap(q)
        for (let line = Math.ceil(centre - radius - 0.5); line <= stop; line++) {
          const h = wrap(line)
          const index = 4 * (horizontal ? h * n + row : row * n + h)
          const d = Math.abs(line - centre)
          const alpha = clamp(radius + 0.5 - d)
          const rib = 1 - clamp((d * 0.88) / scale)
          const edge = d / radius
          const high = height * (0.47 + 0.46 * t + 0.14 * rib - 0.057 * edge)
          if (high <= field[index + 3]) continue
          const face = (0.68 + 0.36 * t + 0.12 * rib + 0.083 * (line > centre ? 1 : -1) + r() * 0.129) * alpha
          field[index] = field[index] * (1 - alpha) + red * face
          field[index + 1] = field[index + 1] * (1 - alpha) + green * face
          field[index + 2] = field[index + 2] * (1 - alpha) + blue * face
          field[index + 3] += alpha * (high - field[index + 3])
        }
      }
    }
  }
  return field
}

// Contact patches are small relative to the 768 m survey. Keep a short
// history in metres and redraw a local, world-aligned patch near the camera.
// The signed red and green components point along the pressed grass. Use
// the strongest load at each point, so a stationary foot never sinks.
export function impressions(map, span = 10) {
  const { width: n, data, depth } = map.image
  if (depth < 4) throw new Error('The sward needs a contact layer')
  // The terrain already uses all 16 samplers on many GPUs. Reuse the
  // fourth slice and upload just this slice after initialisation.
  const pixels = data.subarray(12 * n * n, 16 * n * n)
  const weight = new Uint8Array(n * n)
  let uploaded = false
  map.onUpdate = () => {
    uploaded = true
  }
  const origin = new THREE.Vector3()
  const history = [],
    pending = []
  const density = n / span
  let last = -Infinity
  function press(x, z, width, length, yaw, strength) {
    if (strength > 0 && width > 0 && length > 0) pending.push(x, z, width, length, yaw, clamp(strength))
  }
  function stamp(x, z, width, length, yaw, power) {
    const u = (x - origin.x) * density + (n - 1) * 0.5
    const v = (z - origin.y) * density + (n - 1) * 0.5
    const a = 2 / (width * density + 1.2)
    const b = 2 / (length * density + 1.2)
    const radius = 1 / Math.min(a, b)
    const c = Math.cos(yaw),
      s = Math.sin(yaw)
    const x0 = Math.max(0, Math.ceil(u - radius)),
      x1 = Math.min(n - 1, Math.floor(u + radius))
    const y0 = Math.max(0, Math.ceil(v - radius)),
      y1 = Math.min(n - 1, Math.floor(v + radius))
    for (let j = y0; j <= y1; j++)
      for (let i = x0; i <= x1; i++) {
        const across = ((i - u) * c - (j - v) * s) * a
        const along = ((i - u) * s + (j - v) * c) * b
        const opacity = clamp((1 - across * across - along * along) * 1.93)
        const amount = Math.round(127 * opacity * power)
        const k = j * n + i
        if (amount <= weight[k]) continue
        weight[k] = amount
        pixels[k * 4] = 128 + Math.round(s * amount)
        pixels[k * 4 + 1] = 128 + Math.round(c * amount)
      }
  }
  function update(eye, clock) {
    // Reset on a seek or a camera cut, including a cut at a frozen time.
    const x = Math.round(eye.x * 2) * 0.5,
      z = Math.round(eye.z * 2) * 0.5
    const jump = Math.max(Math.abs(x - origin.x), Math.abs(z - origin.y))
    if (last > clock || clock - last > 0.237 || jump > span * 0.35) history.length = 0
    const near = []
    const radius2 = (span * 0.54) ** 2
    for (let k = 0; k < pending.length; k += 6) {
      if ((pending[k] - x) ** 2 + (pending[k + 1] - z) ** 2 > radius2) continue
      for (let j = k; j < k + 6; j++) near.push(pending[j])
    }
    pending.length = 0
    const prev = history.at(-1)
    if (
      prev &&
      prev.time === clock &&
      jump === 0 &&
      near.length === prev.data.length &&
      near.every((v, i) => v === prev.data[i])
    )
      return
    if (prev && prev.time === clock) history.pop()
    // Keep the moving wheel track continuous without storing every sample
    // from a high-frequency display or multiple passes of the same still.
    if (near.length && history.length >= 2 && clock - history.at(-2).time < 1 / 30) history.pop()
    if (near.length) history.push({ time: clock, data: near })
    last = clock
    while (history.length && clock - history[0].time > 1.18) history.shift()
    if (!history.length) {
      origin.z = 0
      return
    }
    origin.set(x, z, 1 / span)
    weight.fill(0)
    // B and A hold the permanent full-course moisture field.
    for (let k = 0; k < pixels.length; k += 4) pixels[k] = pixels[k + 1] = 128
    for (const { time, data } of history) {
      const amount = Math.exp(-3.88 * (clock - time))
      for (let i = 0; i < data.length; i += 6) {
        stamp(data[i], data[i + 1], data[i + 2], data[i + 3], data[i + 4], data[i + 5] * amount)
      }
    }
    if (uploaded) map.addLayerUpdate(3)
    map.needsUpdate = true
  }
  return { map, origin, press, update }
}
