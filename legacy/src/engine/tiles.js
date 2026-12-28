// Close-up ground, grown rather than photographed: turf laid blade by blade, sand by the grain, fallen leaves one at a time.
// Each tile repeats without a seam. Alpha holds height, which also gives the bumps.
import * as THREE from 'three'
import { dice, clamp } from './shared.js'
import { clippingField } from './sward.js'

export function tiles(N = 1024, seed = 1) {
  const layers = [clippingField, sand, litter, aggregateField],
    A = new Uint8Array(N * N * 4 * layers.length),
    B = new Uint8Array(N * N * 4 * layers.length)
  const cv = () => {
    const c = document.createElement('canvas')
    c.width = c.height = N
    return c.getContext('2d', { willReadFrequently: true })
  }
  layers.forEach((make, q) => {
    const at = q * N * N * 4
    let strength = 0.934
    if (make === clippingField || make === aggregateField) {
      A.set(make(N, seed + 72 + q), at)
      if (make === aggregateField) strength = 0.72
    } else {
      const c = cv(),
        h = cv(),
        r = dice(q + 71)
      h.fillStyle = '#000'
      h.fillRect(0, 0, N, N)
      const wrap = (x, y, R, f) => {
        for (const a of [0, x < R ? N : x > N - R ? -N : null])
          if (a !== null)
            for (const b of [0, y < R ? N : y > N - R ? -N : null]) if (b !== null) f(x + a, y + b)
      }
      strength = make(c, h, r, N, wrap)
      const p = c.getImageData(0, 0, N, N).data,
        d = h.getImageData(0, 0, N, N).data
      A.set(p, at)
      for (let k = 0; k < d.length; k += 4) A[at + k + 3] = d[k]
    }
    const H = (i, j) => A[at + (((j + N) % N) * N + ((i + N) % N)) * 4 + 3]
    for (let j = 0, k = 0; j < N; j++)
      for (let i = 0; i < N; i++, k += 4) {
        B[at + k] = clamp(127.5 + (H(i - 1, j) - H(i + 1, j)) * strength, 0, 255)
        B[at + k + 1] = clamp(127.5 + (H(i, j - 1) - H(i, j + 1)) * strength, 0, 255)
        B[at + k + 3] = 255
      }
  })
  const tx = (d, srgb) => {
    const t = new THREE.DataArrayTexture(d, N, N, layers.length)
    t.colorSpace = srgb ? THREE.SRGBColorSpace : THREE.NoColorSpace
    t.wrapS = t.wrapT = THREE.RepeatWrapping
    t.magFilter = THREE.LinearFilter
    t.minFilter = THREE.LinearMipmapLinearFilter
    t.generateMipmaps = true
    t.anisotropy = 8
    t.needsUpdate = true
    return t
  }
  return { albedo: tx(A, true), normal: tx(B, false) }
}
const ink = (h, s, l) => `hsl(${h} ${s}% ${l}%)`
function sand(c, h, r, N, wrap) {
  c.fillStyle = ink(42, 34, 80)
  c.fillRect(0, 0, N, N)
  h.fillStyle = '#777'
  h.fillRect(0, 0, N, N)
  for (let i = 0; i < 260; i++) {
    const x = r() * N,
      y = r() * N,
      R = 30 + r() * 90,
      up = r() < 0.5
    wrap(x, y, R, (X, Y) => {
      for (const [g, a] of [
        [h, 0.09],
        [c, 0.03],
      ]) {
        const q = g.createRadialGradient(X, Y, 0, X, Y, R),
          v = up ? 255 : 0
        q.addColorStop(0, `rgba(${v},${v},${v},${a})`)
        q.addColorStop(1, `rgba(${v},${v},${v},0)`)
        g.fillStyle = q
        g.fillRect(X - R, Y - R, R * 2, R * 2)
      }
    })
  }
  for (let i = 0; i < 90000; i++) {
    const x = r() * N,
      y = r() * N,
      s = 0.7 + r() * 1.5,
      l = 62 + r() * 34,
      v = 90 + r() * 90
    c.fillStyle = r() < 0.05 ? ink(28, 30, 42) : ink(38 + r() * 10, 30, l)
    c.fillRect(x, y, s, s)
    h.fillStyle = `rgba(${v},${v},${v},.7)`
    h.fillRect(x, y, s, s)
  }
  return 1.1
}
function litter(c, h, r, N, wrap) {
  c.fillStyle = ink(24, 38, 9)
  c.fillRect(0, 0, N, N)
  for (let i = 0; i < 5200; i++) {
    const k = i / 5200,
      x = r() * N,
      y = r() * N,
      a = r() * 6.283,
      l = 9 + r() * 25,
      w = l * (0.14 + r() * 0.24),
      twig = r() < 0.12,
      hue = r() < 0.08 ? 60 + r() * 25 : 18 + r() * 20,
      v = 30 + k * 190 + r() * 30,
      col = ink(hue, 28 + r() * 26, 13 + k * 20 + r() * 13)
    wrap(x, y, 60, (X, Y) => {
      for (const [g, f] of [
        [c, col],
        [h, `rgb(${v},${v},${v})`],
      ]) {
        g.save()
        g.translate(X, Y)
        g.rotate(a)
        g.fillStyle = g.strokeStyle = f
        if (twig) {
          g.lineWidth = 1.5 + r() * 2
          g.beginPath()
          g.moveTo(-l, 0)
          g.quadraticCurveTo(0, 5, l, 0)
          g.stroke()
        } else {
          g.beginPath()
          g.moveTo(-l, 0)
          g.quadraticCurveTo(0, -w * 1.7, l, 0)
          g.quadraticCurveTo(0, w * 1.7, -l, 0)
          g.fill()
        }
        g.restore()
      }
    })
  }
  return 1
}
// Small irregular stone fragments embedded in a finer matrix. Truncate
// the corners of each rotated grain with two fracture planes. Both the
// height and colour use exactly the same facets, including at the seam.
export function aggregateField(n, seed) {
  const out = new Uint8ClampedArray(n * n * 4),
    r = dice(seed)
  for (let i = 0; i < out.length; i += 4) {
    const grit = r(),
      v = 66 + 69 * grit
    out[i] = v + 3
    out[i + 1] = v
    out[i + 2] = v - 4
    out[i + 3] = 36 + 58 * grit + 21 * r()
  }
  for (let k = 0; k < 53000; k++) {
    const x = r() * n,
      y = r() * n
    const radius = ((1.03 + 5.79 * r() ** 2.09) * n) / 1024
    const a = r() * Math.PI * 2,
      c = Math.cos(a) / radius,
      s = Math.sin(a) / radius
    const flat = 1 / (0.44 + 0.46 * r()),
      left = 0.69 + 0.47 * r(),
      right = 0.58 + 0.52 * r()
    const value = 65 + 83 * r() + 49 * r() ** 13,
      warm = 11 * r() - 2
    const top = 98 + 91 * r()
    const box = radius * 1.47 + 0.6
    for (let j = Math.floor(y - box); j < y + box; j++)
      for (let i = Math.floor(x - box); i < x + box; i++) {
        const dx = i + 0.5 - x,
          dy = j + 0.5 - y,
          u = dx * c - dy * s,
          v = (dx * s + dy * c) * flat
        const edge =
          1 -
          Math.max(
            Math.abs(u),
            Math.abs(v),
            (0.72 * u + 0.69 * v) / left,
            Math.abs(0.58 * u - 0.81 * v) / right,
          )
        if (edge <= 0) continue
        const at = 4 * (((j + n) % n) * n + ((i + n) % n))
        const height = top * (0.69 + 0.38 * Math.min(0.96, edge * 3)) + 0.27 * (out[at + 3] - 89)
        if (height < out[at + 3]) continue
        const brightness = value * (0.76 + 0.28 * Math.min(1, edge * 5)) + 0.29 * (out[at + 1] - 107)
        out[at] = brightness + warm
        out[at + 1] = brightness
        out[at + 2] = brightness - warm
        out[at + 3] = height
      }
  }
  return out
}
