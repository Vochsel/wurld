// Four families of broadleaf shoots, each with three natural variants.
// Palm fronds share this sheet with the colour and normal prints.
import * as THREE from 'three'
import { templates, printSprig } from './twig.js'
import { dice } from '../shared.js'

export const SPRAY = { broad: 0, glossy: 1, fine: 2, gum: 3, frond: 4, fan: 5, feather: 6, tuft: 7 }
const N = 512
export function leafSheet() {
  const cv = () => {
      const c = document.createElement('canvas')
      c.width = N * 4
      c.height = N * 4
      return c.getContext('2d', { willReadFrequently: true })
    },
    c = cv(),
    n = cv(),
    r = dice(9)
  const leaf = (x, y, a, l, w, col, o = {}) => {
    // each half of the leaf tips its own way from the midrib
    const tilt = o.tilt ?? (r() - 0.5) * 0.9,
      ca = Math.cos(a),
      sa = Math.sin(a)
    for (const s of [-1, 1]) {
      const path = (g) => {
        g.beginPath()
        g.moveTo(0, 0)
        g.bezierCurveTo(l * 0.25, s * w * (o.base ?? 1), l * 0.7, s * w * 0.9, l, 0)
        g.quadraticCurveTo(l * 0.5, w * 0.06, 0, 0)
        g.fill()
      }
      const nx = -sa * s * 0.42 + ca * tilt,
        ny = ca * s * 0.42 + sa * tilt
      for (const [g, f] of [
        [c, `hsl(${col[0]} ${col[1]}% ${col[2] * (s > 0 ? 1.07 : 0.93)}%)`],
        [n, `rgb(${127 + nx * 120},${127 - ny * 120},${o.thick ?? 150})`],
      ]) {
        g.save()
        g.translate(x, y)
        g.rotate(a)
        g.fillStyle = g.strokeStyle = f
        g.lineWidth = 0.6
        path(g)
        g.restore()
      }
    }
    c.save()
    c.translate(x, y)
    c.rotate(a)
    c.strokeStyle = `hsla(${col[0] - 6} ${col[1] * 0.7}% ${col[2] * 1.5}% / .5)`
    c.lineWidth = Math.max(0.7, w * 0.09)
    c.beginPath()
    c.moveTo(0, 0)
    c.lineTo(l * 0.92, 0)
    c.stroke()
    c.restore()
  }
  const twig = (x, y, X, Y, w, f = '#4a3a26') => {
    for (const [g, k] of [
      [c, f],
      [n, 'rgb(127,127,20)'],
    ]) {
      g.strokeStyle = k
      g.lineWidth = w
      g.lineCap = 'round'
      g.beginPath()
      g.moveTo(x, y)
      g.quadraticCurveTo((x + X) / 2 + (r() - 0.5) * 14, (y + Y) / 2 + (r() - 0.5) * 14, X, Y)
      g.stroke()
    }
  }
  const cell = (k, f) => {
    for (const g of [c, n]) {
      g.save()
      g.beginPath()
      g.rect((k % 4) * N + 3, Math.floor(k / 4) * N + 3, N - 6, N - 6)
      g.clip()
      g.translate((k % 4) * N + N / 2, Math.floor(k / 4) * N + N / 2)
    }
    f()
    c.restore()
    n.restore()
  }
  for (const code of templates) cell(code, () => printSprig(c, n, code, N))
  // a palm frond, from the bottom edge to the top
  const frond = (hue, light, leafy, w, droop) => () => {
    const at = (k) => [Math.sin(k * 2.1) * 16, N * 0.47 - k * N * 0.93]
    for (let i = 0; i < leafy; i++) {
      const k = 0.1 + (i / leafy) * 0.9,
        [x, y] = at(k),
        l = N * 0.4 * Math.sin(Math.min(1, 0.22 + k * 0.95) * Math.PI) ** 0.62 + 10
      for (const s of [-1, 1])
        leaf(
          x,
          y,
          -Math.PI / 2 + s * (1.12 - k * 0.62 + droop + (r() - 0.5) * 0.09),
          l,
          w,
          [hue + r() * 14, 42, light * (0.75 + r() * 0.5)],
          { tilt: s * 0.25, base: 0.8 },
        )
    }
    for (let i = 0; i < 12; i++) twig(...at(i / 12), ...at((i + 1) / 12), 6 - i * 0.4, '#6d7a34')
  }
  cell(4, frond(86, 27, 62, 6.5, 0))
  cell(6, frond(80, 30, 90, 3.6, 0.1))
  cell(5, () => {
    const m = 46
    for (let i = 0; i < m; i++) {
      const a = -Math.PI / 2 + ((i - (m - 1) / 2) / m) * 4.9,
        l = N * 0.45 * (0.9 + r() * 0.12)
      leaf(0, N * 0.02, a, l, 11, [82 + r() * 12, 38, 27 * (0.78 + r() * 0.45)], {
        base: 0.7,
        tilt: (i % 2 ? 1 : -1) * 0.3,
      })
    }
    twig(0, N * 0.02, 0, N * 0.5, 8, '#7b7a35')
  })
  cell(7, () => {
    for (let i = 0; i < 150; i++) {
      const x = (r() - 0.5) * N * 0.34,
        a = -Math.PI / 2 + (x / N) * 2.6 + (r() - 0.5) * 0.7
      leaf(x, N * 0.48, a, N * (0.4 + r() * 0.5), 5 + r() * 3.5, [76 + r() * 24, 44, 17 + r() * 21], {
        base: 1,
      })
    }
  })
  // spread colour under the cut-out edge so far-off leaves don't grow pale rims
  const W = N * 4,
    H = N * 4,
    a = c.getImageData(0, 0, W, H),
    b = n.getImageData(0, 0, W, H),
    A = a.data,
    B = b.data
  for (let k = 0; k < 16; k++) {
    const X = (k % 4) * N,
      Y = Math.floor(k / 4) * N
    let s = [0, 0, 0],
      t = 0
    for (let j = 0; j < N; j += 3)
      for (let i = 0; i < N; i += 3) {
        const q = ((Y + j) * W + X + i) * 4
        if (A[q + 3] > 128) {
          s[0] += A[q]
          s[1] += A[q + 1]
          s[2] += A[q + 2]
          t++
        }
      }
    for (let j = 0; j < N; j++)
      for (let i = 0; i < N; i++) {
        const q = ((Y + j) * W + X + i) * 4,
          al = A[q + 3] / 255
        if (al < 0.98) {
          for (let e = 0; e < 3; e++) A[q + e] = A[q + e] * al + (s[e] / t) * (1 - al)
          B[q] = B[q] * al + 127 * (1 - al)
          B[q + 1] = B[q + 1] * al + 127 * (1 - al)
          B[q + 2] = B[q + 2] * al + 130 * (1 - al)
        }
        B[q + 3] = 255
      }
  }
  const tx = (d, srgb) => {
    const t = new THREE.DataTexture(new Uint8Array(d.buffer), W, H)
    t.flipY = false
    t.colorSpace = srgb ? THREE.SRGBColorSpace : THREE.NoColorSpace
    t.magFilter = THREE.LinearFilter
    t.minFilter = THREE.LinearMipmapLinearFilter
    t.generateMipmaps = true
    t.anisotropy = 4
    t.needsUpdate = true
    return t
  }
  return { map: tx(A, true), bumps: tx(B, false) }
}
// where a spray sits on the sheet. v runs up the picture
export const cellUV = (k, u, v) => [
  ((k % 4) + 0.01 + u * 0.98) / 4,
  (Math.floor(k / 4) + 0.01 + (1 - v) * 0.98) / 4,
]
