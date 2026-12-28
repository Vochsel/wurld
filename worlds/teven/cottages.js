// The residence above the ninth and a second, more distant roof. The hill
// obscures their rear elevations. Keep the mapped axes and building pads.
import * as THREE from 'three'
import { timber } from './verandah.js'

const trim = '#655143',
  reveal = '#34251d',
  cream = '#beaf93'

function hipped(B, w, d, rise, tint) {
  const base = 3.01,
    ridge = base + rise,
    run = w - 0.89 * d
  const corner = [
    [-w, base, -d],
    [w, base, -d],
    [w, base, d],
    [-w, base, d],
    [-run, ridge, 0],
    [run, ridge, 0],
  ]
  const g = new THREE.BufferGeometry()
  const index = [3, 2, 5, 3, 5, 4, 1, 0, 4, 1, 4, 5, 2, 1, 5, 0, 3, 4]
  g.setAttribute(
    'position',
    new THREE.Float32BufferAttribute(
      index.flatMap((i) => corner[i]),
      3,
    ),
  )
  g.computeVertexNormals()
  B.put('plain', g, tint)
  const cap = new THREE.Color(tint).multiplyScalar(1.42)
  for (const [a, b] of [
    [3, 4],
    [2, 5],
    [0, 4],
    [1, 5],
    [4, 5],
  ])
    B.beam('metal', cap, corner[a], corner[b], 0.14, 0.081)
  B.box('plain', '#706351', -w, 2.826, -d, w, base, d)
  for (let i = 0; i < 4; i++) {
    const a = corner[i],
      b = corner[(i + 1) % 4]
    B.beam('metal', cap, [a[0], 2.948, a[2]], [b[0], 2.948, b[2]], 0.122, 0.144)
  }
  for (const sign of [-1, 1]) {
    for (let u = -w + 0.158; u < w; u += 0.286) {
      const f = Math.min(1, (w - Math.abs(u)) / (w - run))
      B.beam('metal', cap, [u, base, sign * d], [u, base + rise * f, sign * d * (1 - f)], 0.019, 0.027)
    }
    for (let v = -d + 0.148; v < d; v += 0.286) {
      const f = 1 - Math.abs(v) / d
      B.beam(
        'metal',
        cap,
        [sign * w, base, v],
        [sign * (w - f * (w - run)), base + rise * f, v],
        0.019,
        0.027,
      )
    }
  }
}

function windowBay(B, x, z, width, slats) {
  const a = x - width * 0.5,
    b = x + width * 0.5
  B.box('wood', reveal, a, 0.789, z, b, 2.533, z + 0.067)
  B.box('glass', '#242622', a + 0.068, 0.848, z + 0.069, b - 0.068, 2.473, z + 0.081)
  B.box('wood', trim, a - 0.07, 0.771, z, b + 0.07, 0.852, z + 0.176)
  B.box('wood', trim, a - 0.04, 2.451, z, b + 0.04, 2.536, z + 0.15)
  for (const u of [a, x, b]) B.box('wood', trim, u - 0.044, 0.812, z + 0.069, u + 0.044, 2.502, z + 0.136)
  if (!slats) return
  for (let i = 0; i < 14; i++) {
    const y = 0.938 + i * 0.107
    B.box('wood', i % 3 ? '#5d3625' : '#512e22', a + 0.039, y, z + 0.083, b - 0.039, y + 0.061, z + 0.127)
  }
}

function porch(B) {
  B.box('wood', '#37261b', -9, 0.34, 0.82, -1.047, 2.834, 1.017)
  B.box('plain', '#2a2824', -8.68, 0.43, 1.017, -1.145, 2.643, 1.036)
  B.box('wood', trim, -9, 0.212, 0.844, -1, 0.312, 5.2)
  timber(B, new THREE.BoxGeometry(8, 0.043, 4.194).translate(-5, 0.331, 3.113), '#765638', 0.119, 0.43)
  for (const x of [-8.937, -6.302, -3.67, -1.035]) {
    B.box('wood', cream, x - 0.065, -1.39, 4.89, x + 0.065, 2.851, 5.03)
    B.box('wood', trim, x - 0.091, 0.37, 4.856, x + 0.091, 0.509, 5.068)
    B.beam('wood', '#4d3827', [x, 2.185, 4.96], [x, 2.807, 4.24], 0.091)
    if (x > -1.1) continue
    B.beam('wood', trim, [x, 1.321, 4.954], [x + 2.64, 1.321, 4.954], 0.095, 0.082)
    B.beam('wood', trim, [x, 0.439, 4.954], [x + 2.64, 0.439, 4.954], 0.056)
    for (let i = 1; i < 18; i++)
      B.tube('metal', '#292721', x + i * 0.146, 0.442, 4.954, 0.009, 0.892, 0.009, 6)
  }
  B.box('wood', '#66472e', -8.65, 0.362, 2.482, -5.986, 0.621, 3.302)
  B.box('plain', '#857659', -8.65, 0.62, 2.555, -5.986, 0.779, 3.271)
  B.box('plain', '#685d46', -8.65, 0.627, 2.41, -5.986, 1.231, 2.624)
  B.tube('wood', trim, -4.21, 0.349, 3.382, 0.134, 0.673)
  B.tube('wood', '#836248', -4.21, 1.019, 3.382, 0.653, 0.067, 0.653, 20)
}

export function houses(B, height) {
  for (const [x, z, a, w, d, walls, roof] of [
    [-134, 46, 1.35, 9, 5, '#c29978', '#39475c'],
    [-174, 20, 0.03, 6.4, 6.4, '#ab9e87', '#565d5d'],
  ])
    B.at(x, height(x, z), z, a, () => {
      const main = w === 9
      B.box('block', '#6e665d', -w, -1.5, -d, w, 0.317, main ? 1 : d)
      B.box('plain', walls, -w, 0.306, -d, w, 2.868, main ? 1 : d)
      if (main) {
        B.box('block', '#625950', -1.07, -1.5, 0.977, w, 0.343, d)
        B.box('plain', walls, -1.07, 0.318, 1, w, 2.85, d)
        porch(B)
        for (const [u, width] of [
          [0.367, 1.389],
          [2.485, 1.945],
          [7.239, 1.777],
        ])
          windowBay(B, u, d, width, true)
        B.box('wood', trim, -1.131, 0.259, d, w, 0.416, d + 0.078)
      } else {
        for (const u of [-4, -1.32, 1.32, 4]) windowBay(B, u, d, 1.59, false)
      }
      for (const sign of [-1, 1]) {
        B.at(sign * w, 0, 0, (sign * Math.PI) / 2, () => {
          // The left wall stops at the recessed porch.
          const offset = main && sign === -1 ? -1.91 : 0
          windowBay(B, offset + 1.676, 0, 1.68, true)
          windowBay(B, offset - 1.678, 0, 1.48, false)
        })
        for (const v of [-d, d]) {
          B.tube('metal', '#7f7769', sign * (w - 0.173), -0.44, v + Math.sign(v) * 0.124, 0.057, 3.34)
        }
      }
      B.at(0, 0, -d, Math.PI, () => {
        for (let i = -2; i <= 2; i++) windowBay(B, i * w * 0.376, 0, 1.436, false)
      })
      hipped(B, w + 0.715, d + 0.693, main ? 1.817 : 2.13, roof)
    })
}
