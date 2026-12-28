import * as THREE from 'three'
import { bankEdge, HOUSE, landing, landingEdge, landingMargin, site } from './terrace.js'
import { builder } from '../../src/engine/build.js'
import { facing, stones } from '../../src/engine/masonry.js'
import { fracture } from '../../src/engine/stone.js'
import { dice, fbm, soft } from '../../src/engine/shared.js'
import { barrel, fan, furnish, joinery, mapping } from './verandah.js'
import { shadeRooms } from './room.js'
import { crest } from './crest.js'
import { glazing } from './glazing.js'

const trim = '#282926',
  galvanised = '#b5b7b4'
const stone = ['#837a73', '#877f75', '#a1978c', '#927b64', '#817367', '#938f89', '#82878a', '#a58d6d']
const front = 5.17,
  soffit = 3.31
export const patrons = () =>
  [
    [-7.8, 7.45, 1.06],
    [-6.9, 7.9, -1.91],
    [-1.16, 7.6, 0.86],
    [-0.32, 8.2, -2.05],
    [3.02, 5.744, 3.1],
  ].map(([u, v, yaw]) => {
    const [x, z] = site(u, v)
    return [x, HOUSE.y + 0.14, z, yaw + HOUSE.a]
  })

function rail(B, a, b, h = 1.05) {
  const span = Math.hypot(b[0] - a[0], b[2] - a[2]),
    n = Math.ceil(span / 0.118)
  for (let i = 0; i <= n; i++) {
    const t = i / n,
      p = a.map((x, j) => x + (b[j] - x) * t)
    B.beam('metal', trim, p, [p[0], p[1] + h, p[2]], i % 10 === 0 ? 0.031 : 0.014)
  }
  for (const k of [0.072, h])
    B.beam('metal', trim, [a[0], a[1] + k, a[2]], [b[0], b[1] + k, b[2]], 0.042, 0.034)
}

function stair(B, x) {
  // Eight risers from the paved apron to the deck. The pale anti-slip
  // strips and short post-and-rail returns are visible beside the screens.
  for (let j = 0; j < 8; j++) {
    const z = 9.02 + j * 0.31,
      y = 0.14 - (j + 1) * 0.18
    B.box('plain', '#57524d', x - 0.906, -1.62, z, x + 0.906, y, z + 0.31)
    B.box('metal', '#d1d1cb', x - 0.91, y - 0.02, z + 0.255, x + 0.91, y + 0.003, z + 0.318)
  }
  B.box('bitumen', '#605e59', x - 0.93, -1.44, 11.18, x + 0.93, -1.276, 12.45)
  for (const sign of [-1, 1]) {
    const u = x + sign * 0.863
    for (const j of [0, 3, 7]) {
      const z = 9.171 + 0.31 * j,
        y = 0.14 - (j + 1) * 0.18
      B.tube('metal', trim, u, y, z, 0.053, 0.019)
      B.tube('metal', trim, u, y, z, 0.021, 1.008)
    }
    B.beam('metal', trim, [u, 1.057, 9.015], [u, -0.301, 11.354], 0.042)
    B.beam('metal', trim, [u, -0.301, 11.354], [u, -0.301, 11.709], 0.042)
    B.beam('metal', trim, [u, 0.14, 9.015], [u, 1.057, 9.015], 0.04)
  }
}

function shell(B, panes) {
  const { L, D } = HOUSE
  B.box('block', '#736c62', -13, -3.4, -D, 13, 0.093, 8.928)
  B.box('metal', '#493a30', -13, 0.016, -D, 13, 0.104, 9.016)
  const floor = new THREE.BoxGeometry(26, 0.04, 9.031 + D).translate(0, 0.12, (9.031 - D) / 2)
  B.put(
    'tile',
    mapping(floor, (x, y, z) => [x + 0.078, z + 0.11, 0, Math.max(0, -x / 13)]),
    '#888783',
  )
  const mat = new THREE.BoxGeometry(9.268, 0.009, 5.855).translate(6.104, 0.1445, 5.2685)
  B.put(
    'carpet',
    mapping(mat, (x, y, z) => [x, z, 0, 0]),
    '#363533',
  )
  B.box('plain', '#675c4b', -L, 0.14, -D, L, soffit, -D + 0.32)
  for (const sign of [-1, 1]) {
    const x = sign * (L - 0.17)
    B.box('plain', '#928b77', x - 0.17, 0.14, -D, x + 0.17, soffit, 5.061)
    // Screened louvres along both short walls.
    for (const z of sign > 0 ? [-2.63] : [-2.63, 1.92]) {
      const u = sign * (L + 0.044)
      B.box('plain', '#302f29', u - 0.046, 1.34, z - 1.21, u + 0.046, 2.71, z + 1.21)
      for (let j = 0; j < 12; j++) {
        const y = 1.375 + j * 0.113
        B.box('metal', '#817f74', u - 0.098, y, z - 1.19, u + 0.098, y + 0.042, z + 1.19)
      }
    }
  }

  // From the ninth, the far left is an open dining terrace. The counter
  // serves both the terrace and the enclosed bar immediately to its right.
  B.box('plain', '#aa977e', -L, 0.14, 4.823, -9.53, soffit, front)
  B.box('plain', '#aa977e', -9.53, 2.684, 4.823, -3.52, soffit, front)
  for (const x of [-9.53, -3.52]) {
    B.box('wood', '#49301c', x - 0.076, 0.14, 4.886, x + 0.076, 2.76, 5.208)
    B.box('metal', trim, x - 0.046, 0.14, 5.19, x + 0.046, 2.795, 5.257)
  }
  B.box('metal', trim, -9.58, 2.612, 4.84, -3.488, 2.737, 5.244)
  B.box('metal', '#463a2c', -9.56, 2.725, 5.21, -3.44, 2.762, 5.367)
  B.box('luminaire', '#efc887', -9.33, 2.604, 4.966, -3.682, 2.616, 5.013)
  B.box('plain', '#8e816e', 11.15, 0.14, 4.803, L, soffit, front)

  // Continuous glass along the outer edge, with doors on the side
  // landings. The front panes have a low sill above the stone plinth.
  const left = -3.52,
    right = 11.159,
    z = 8.897
  B.box('metal', trim, left, 0.14, z - 0.058, right, 0.174, z + 0.078)
  B.box('metal', trim, left, 3.15, z - 0.083, right, soffit, z + 0.079)
  for (let i = 0; i < 9; i++) {
    const x = left + i * 1.631
    if (i !== 0 && i !== 3 && i !== 7)
      B.box('metal', trim, x - 0.026, 0.164, z - 0.043, x + 0.026, 3.162, z + 0.013)
    panes.push([x + 0.012, 0.163, x + 1.619, 3.16, z])
  }
  for (const side of [-1, 1]) {
    const x = side < 0 ? left : right
    B.box('metal', trim, x - 0.06, 0.14, front, x + 0.06, 0.174, z)
    B.box('metal', trim, x - 0.067, 3.136, front, x + 0.067, soffit, z)
    for (const v of [front, 5.935, 7.156, z]) {
      B.box('metal', trim, x - 0.049, 0.14, v - 0.044, x + 0.049, 3.168, v + 0.044)
    }
    // Slide the door clear of the path into each room.
    for (const [a, b] of [
      [front, 5.935],
      [7.156, z],
    ]) {
      panes.push([a, 0.161, b, 3.151, x, side])
    }
    B.box('metal', trim, x - 0.065, 0.156, 7.156, x + 0.065, 3.146, 7.207)
    for (const f of [-1, 1]) {
      const u = x + f * 0.129
      B.tube('metal', galvanised, u, 0.914, 7.181, 0.018, 0.719)
      for (const y of [1.015, 1.518]) B.beam('metal', galvanised, [x, y, 7.181], [u, y, 7.181], 0.019)
    }
  }

  // Back bar. A slatted timber partition ends short of the window so
  // visitors can walk directly from the bar to the pro shop.
  B.box('wood', '#412b1c', -10.684, 0.14, 1.924, 1.29, soffit, 2.071)
  B.box('wood', '#553722', -10.68, 0.14, 2.068, 1.278, 0.978, 2.448)
  for (let j = 0; j < 4; j++) {
    const y = 1.054 + j * 0.394
    B.box('wood', '#845b38', -9.708, y, 2.062, 1.274, y + 0.054, 2.45)
    B.box('luminaire', '#c99b60', -9.674, y - 0.014, 2.383, 1.244, y, 2.425)
  }
  for (const x of [-9.69, -7.48, -5.31, -3.14, -0.96, 1.22])
    B.box('wood', '#654229', x - 0.029, 0.949, 2.067, x + 0.03, 2.743, 2.451)
  B.box('wood', '#704929', -9.712, 2.69, 2.046, 1.277, 2.79, 2.508)
  B.box('wood', '#46311f', 1.278, 0.14, -D, 1.44, soffit, 4.426)
  for (let j = 0; j < 18; j++) {
    const v = 4.386 + j * 0.104
    B.box('wood', '#825632', 1.259, 0.14, v, 1.461, soffit, v + 0.039)
  }
  B.box('wood', '#402b1c', 1.441, 0.14, 1.612, 11.957, soffit, 1.806)
  B.box('metal', trim, 1.469, 0.141, 1.786, 11.967, 0.223, 1.878)
}

// Folded sheet with narrow raised seams. Keep the profile in the roof axes,
// including the slight fall into a channel beneath the fascia.
function roof(B) {
  const edge = 13.83,
    back = -6.39,
    lip = 10.291
  // Painted tongue-and-groove lining continues under the eave.
  B.box('plain', '#d4cdbd', -edge, soffit, back, edge, soffit + 0.089, lip)
  const n = 176,
    step = (2 * edge) / n
  for (let i = 0; i < n; i++) {
    const u = -edge + step * i
    B.box('plain', '#867e6e', u, soffit - 0.0016, back, u + 0.0038, soffit + 0.001, lip)
  }
  B.box('plain', '#a7a69e', -edge, soffit + 0.078, back, edge, 3.756, lip)
  B.box('metal', '#888884', -edge + 0.12, 3.747, back + 0.09, edge - 0.12, 3.774, lip - 0.09)
  for (let i = 0; i < 79; i++) {
    const x = -13.482 + i * 0.3457
    B.beam('metal', '#babec0', [x, 3.779, back + 0.104], [x, 3.779, lip - 0.146], 0.028, 0.034)
  }
  const width = 2 * edge
  for (const [x, z, a, length] of [
    [0, lip, 0, width],
    [0, back, Math.PI, width],
    [edge, (lip + back) / 2, Math.PI / 2, lip - back],
    [-edge, (lip + back) / 2, -Math.PI / 2, lip - back],
  ]) {
    B.at(x, 0, z, a, () => {
      const l = length * 0.5
      B.box('metal', '#767974', -l, 3.308, -0.061, l, 3.419, 0.049)
      B.box('plain', '#c4c4bc', -l, 3.417, -0.025, l, 3.739, 0.104)
      B.box('metal', '#777972', -l, 3.716, -0.055, l, 3.79, 0.092)
      B.box('metal', '#c4c4bb', -l - 0.116, 3.789, -0.109, l + 0.116, 3.832, 0.122)
      B.box('plain', '#d4d3cc', -l - 0.116, 3.75, 0.109, l + 0.116, 3.818, 0.123)
      for (let i = 1; i < length / 3.59; i++) {
        const x = -l + 3.59 * i
        B.box('metal', '#a1a19b', x - 0.006, 3.424, 0.103, x + 0.006, 3.715, 0.107)
      }
    })
  }

  // First-hole flyover shows a bank of aluminium-framed cells. Stand the
  // panels clear of the roof so the gap is visible in a shallow view.
  for (const start of [-11.833, -4.067, 3.718]) {
    const z0 = -5.226,
      n = 5,
      rows = 2
    for (let j = 0; j < rows; j++) {
      const v = z0 + j * 1.973
      for (const dz of [0.363, 1.583])
        B.box('metal', '#424342', start, 3.782, v + dz, start + n * 1.126, 3.889, v + dz + 0.05)
      for (let i = 0; i < n; i++) {
        const u = start + i * 1.126
        B.box('metal', galvanised, u, 3.888, v, u + 1.103, 3.935, v + 1.946)
        const panel = new THREE.PlaneGeometry(1.062, 1.903)
          .rotateX(-Math.PI / 2)
          .translate(u + 0.551, 3.94, v + 0.972)
        B.put(
          'pv',
          mapping(panel, (x, y, z, u, v) => [u, v, 1, 1]),
          '#181c29',
        )
      }
    }
  }
  for (const [x, z, h] of [
    [-4.897, -4.94, 0.664],
    [2.216, -4.941, 0.777],
  ]) {
    B.box('metal', galvanised, x - 0.314, 3.791, z - 0.303, x + 0.314, 3.848, z + 0.303)
    B.tube('metal', galvanised, x, 3.824, z, 0.184, h, 0.137, 20)
    B.tube('metal', '#363535', x, 3.81 + h, z, 0.16, 0.082, 0.16, 20)
    B.tube('metal', galvanised, x, 3.889 + h, z, 0.25, 0.114, 0.224, 24)
    B.tube('metal', galvanised, x, 4 + h, z, 0.224, 0.034, 0.033, 24)
  }
  B.tube('metal', galvanised, -0.386, 3.775, -0.976, 0.027, 1.38)
  B.beam('metal', galvanised, [-0.386, 5.15, -1.513], [-0.386, 5.15, -0.497], 0.031)
  for (let j = 0; j < 7; j++) {
    const v = -1.489 + j * 0.158
    B.beam('metal', galvanised, [-0.663, 5.15, v], [-0.109, 5.15, v], 0.014)
  }
}

function frontage(B) {
  const pitch = 4.893
  for (const x of [-11.153, -7.302, -3.52, 1.373, 7.897, 11.159]) {
    B.tube('metal', trim, x, 0.138, 8.86, 0.045, soffit - 0.138, 0.045, 18)
    B.box('metal', trim, x - 0.072, 0.144, 8.758, x + 0.072, 0.162, 8.949)
    B.box('metal', trim, x - 0.079, 3.173, 8.68, x + 0.079, soffit, 9.031)
  }
  B.box('metal', trim, -11.224, 3.193, 8.709, 11.235, soffit, 9.15)
  // Blinds retracted into the dark headboxes under the eave.
  for (let i = 0; i < 3; i++) {
    const x = -3.52 + pitch * i
    B.box('metal', '#363937', x + 0.021, 3.107, 8.972, x + pitch - 0.021, 3.197, 9.123)
  }
  for (const x of [-10.946, 0.74, 10.986]) {
    B.box('metal', '#b4b5ae', x - 0.044, 3.21, 9.163, x + 0.044, 3.33, 9.351)
    B.put(
      'metal',
      new THREE.BoxGeometry(0.242, 0.126, 0.064).rotateX(0.56).translate(x, 3.172, 9.32),
      galvanised,
    )
    B.put(
      'luminaire',
      new THREE.PlaneGeometry(0.212, 0.094).rotateX(0.56).translate(x, 3.152, 9.35),
      '#dfd9c9',
    )
  }
}

// Frameless glass on stainless-steel spigots below the open dining bays.
function guard(B, panes) {
  for (let j = 0; j < 5; j++) {
    const x = -11.159 + j * 1.528
    panes.push([x + 0.007, 0.198, x + 1.521, 1.198, 8.979])
    B.box('metal', '#749386', x + 0.007, 1.193, 8.974, x + 1.521, 1.2, 8.985)
    for (const u of [x + 0.231, x + 1.297]) {
      B.tube('metal', galvanised, u, 0.14, 8.979, 0.041, 0.011)
      B.tube('metal', '#777774', u, 0.148, 8.979, 0.029, 0.142)
    }
  }
  for (const x of [-10.936, -7.147, -3.691])
    B.tube('metal', galvanised, x, 0.142, 9.015, 0.005, 3.068, 0.005, 6)
}

// The ninth-side steps turn onto the glazed shop door. Black vertical
// cladding wraps under the shallow steel awning beside the return wall.
function entrance(B) {
  B.at(12.411, 0, 2.721, Math.PI / 2, () => {
    B.box('plain', '#51463d', -2.41, -0.242, -0.052, 2.41, 3.292, 0.018)
    facing(B, {
      width: 4.805,
      height: 3.441,
      profile: (x, t) => -0.138 + 3.441 * t,
      depth: 0.086,
      offset: 0.029,
      seed: 531,
      palette: stone,
      size: 0.306,
    })
    B.at(-0.532, 1.895, 0.149, 0, () => crest(B, 0.513))
  })
  B.box('wood', '#362f28', 11.131, 0.161, 4.927, 12.414, 3.292, 5.207)
  for (let i = 0; i < 13; i++) {
    const u = 11.149 + i * 0.098
    B.box('metal', trim, u, 0.164, 5.157, u + 0.094, 3.297, 5.218)
  }
  B.box('metal', trim, 11.155, 0.178, 5.173, 11.256, 3.251, 5.926)
  for (let i = 0; i < 7; i++) {
    const v = 5.194 + i * 0.099
    B.box('plain', '#34322d', 11.246, 0.185, v, 11.267, 3.24, v + 0.095)
  }
  B.box('metal', trim, 11.166, 2.399, 5.179, 12.82, 2.483, 7.478)
  for (const z of [5.191, 7.458]) B.box('metal', trim, 11.177, 2.437, z, 12.822, 2.518, z + 0.027)
  for (const y of [2.391, 2.784]) {
    B.tube('metal', trim, 11.372, y, 5.491, 0.071, 0.04, 0.071, 16)
    B.tube('luminaire', '#ffc882', 11.372, y - 0.007, 5.491, 0.053, 0.009, 0.053, 16)
  }
  B.tube('metal', trim, 11.372, 2.821, 5.491, 0.007, 0.489)
  B.tube('metal', trim, 12.465, 0.152, 0.166, 0.046, 3.171)
}

// Fine drooping leaves on the grass trees by the entrance and under the
// glass. The central spear rises clear of a skirt of older, browning leaves.
function grassTree(B, seed, x, y, z, size, flower) {
  const r = dice(seed),
    p = [],
    k = [],
    idx = [],
    tone = new THREE.Color()
  B.tube('wood', '#493326', x, y - 0.08, z, size * 0.102, size * 0.662 + 0.08, size * 0.117, 15)
  if (flower) {
    B.beam('wood', '#604631', [x, y + 0.561 * size, z], [x - 0.119, y + 1.637 * size, z], 0.033)
    B.beam('wood', '#684628', [x - 0.119, y + 1.637 * size, z], [x - 0.188, y + 2.39 * size, z], 0.048)
  }
  const n = Math.round(size * 344)
  for (let i = 0; i < n; i++) {
    const angle = i * 2.39996 + 0.144 * r(),
      a = Math.cos(angle),
      b = Math.sin(angle)
    const bend = Math.sqrt(i / n),
      length = 0.782 + 0.526 * r(),
      width = 0.006 + 0.006 * r()
    const bright = 0.62 + 0.56 * r()
    const tint = tone.set(i > n * 0.929 ? '#826544' : i % 3 ? '#5d7e60' : '#6d8f80').multiplyScalar(bright)
    let u = 0.028 + 0.055 * bend,
      h = 0.673 - 0.04 * r()
    for (let j = 0; j <= 7; j++) {
      const t = j / 7,
        f = width * (1 - t * t * 0.949)
      const turn = bend * (0.466 + 2.73 * t)
      if (j) {
        u += (length * Math.sin(turn)) / 7
        h += (length * Math.cos(turn)) / 7
      }
      const base = p.length / 3
      for (const s of [-1, 1]) {
        p.push(x + size * (u * a + s * f * b), y + size * h, z + size * (u * b - s * f * a))
        const g = (0.338 + 0.66 * t) * (0.67 + 0.33 * h)
        k.push(tint.r * g, tint.g * g, tint.b * g)
      }
      if (j)
        idx.push(
          base - 2,
          base,
          base + 1,
          base + 1,
          base - 1,
          base - 2,
          base + 1,
          base,
          base - 2,
          base - 2,
          base - 1,
          base + 1,
        )
    }
  }
  const g = new THREE.BufferGeometry()
  g.setAttribute('position', new THREE.Float32BufferAttribute(p, 3))
  g.setAttribute('color', new THREE.Float32BufferAttribute(k, 3))
  g.setIndex(idx)
  const leaves = g.toNonIndexed()
  leaves.computeVertexNormals()
  B.put('plain', leaves, '#fff')
}

// Small broad-leaved mounds between the taller grasses in front of
// the plinth. Model the creases so side light catches one half of a leaf.
function underplanting(B, ground) {
  const r = dice(4271),
    positions = [],
    colours = [],
    triangles = []
  const add = (x, y, z, tone, k) => {
    positions.push(x, y, z)
    colours.push(tone.r * k, tone.g * k, tone.b * k)
  }
  for (const left of [-10.45, -8.21, -7.15, -5.86, -4.16, -2.14, 0.83, 2.12, 4.96, 6.91, 8.91, 10.17]) {
    const size = 0.762 + 0.386 * r(),
      sage = r() > 0.46
    for (let j = 0; j < 5; j++) {
      const u = left + 0.46 * (r() - 0.5),
        v = 10.269 + 0.32 * (r() - 0.5)
      const start = ground.height(...site(u, v)) - HOUSE.y - 0.017
      for (let i = 0; i < 13; i++) {
        const angle = i * 2.4 + r(),
          x = Math.cos(angle),
          z = Math.sin(angle)
        const breadth = (0.016 + 0.016 * r()) * size
        const length = (0.054 + 0.162 * r()) * size,
          height = (0.16 + 0.131 * r()) * size
        const tone = new THREE.Color(sage ? '#697943' : '#8b9836').multiplyScalar(0.48 + 0.6 * r())
        const k = positions.length / 3
        const face = (a, b, c) => triangles.push(a, b, c, c, b, a)
        add(u, start, v, tone, 0.26)
        for (const t of [0.42, 0.757, 0.931]) {
          const a = positions.length / 3
          const dist = length * t * t,
            rise = height * t * (1.421 - 0.427 * t) - length * 0.47 * t * t * t
          for (const s of [-1, 0, 1]) {
            const width = s * breadth * Math.sin(t * Math.PI)
            add(
              u + x * dist - z * width,
              start + rise - (s === 0 ? 0.007 : 0),
              v + z * dist + x * width,
              tone,
              0.47 + 0.51 * t,
            )
          }
          for (let m = a; m < a + 2; m++) {
            if (a === k + 1) face(k, m, m + 1)
            else {
              face(m - 3, m, m + 1)
              face(m + 1, m - 2, m - 3)
            }
          }
        }
        add(u + x * length, start + height - length * 0.47, v + z * length, tone, 1.16)
        face(k + 7, k + 10, k + 8)
        face(k + 8, k + 10, k + 9)
      }
    }
  }
  const g = new THREE.BufferGeometry()
  g.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3))
  g.setAttribute('color', new THREE.Float32BufferAttribute(colours, 3))
  g.setIndex(triangles)
  const leaves = g.toNonIndexed()
  leaves.computeVertexNormals()
  B.put('plain', leaves, '#fff')
}

export function clubhouse(B, W) {
  const panes = [],
    fitting = builder(),
    wrap = builder()
  const place = (b, f) => b.at(HOUSE.x, HOUSE.y, HOUSE.z, HOUSE.a, () => f(b))
  place(B, (b) => {
    guard(b, panes)
    for (const sign of [-1, 1]) {
      stair(b, sign * 12.08)
      rail(b, [sign * 12.93, 0.14, 4.95], [sign * 12.93, 0.14, 9.02], 0.95)
    }
  })
  place(fitting, (b) => {
    furnish(b)
    underplanting(b, W.ground)
    for (const [seed, x, z, h, flower] of [
      [622, -1.393, 9.868, 1.044, true],
      [235, 13.929, 4.979, 1.431, false],
    ]) {
      grassTree(b, seed, x, W.ground.height(...site(x, z)) - HOUSE.y, z, h, flower)
    }
  })
  place(wrap, (b) => {
    shell(b, panes)
    joinery(b)
    roof(b)
    frontage(b)
    entrance(b)
    facing(b, {
      width: 22.336,
      height: 1.356,
      profile: (x, t) => -1.332 + 1.356 * t,
      depth: 0.061,
      offset: 8.932,
      seed: 3981,
      palette: stone,
      size: 0.31,
    })
  })
  const small = fitting.done(),
    walls = wrap.done()
  const air = builder()
  fan(air)
  const rotor = air.done(),
    [x, z] = site(-8.313, 7.165)
  rotor.position.set(x, HOUSE.y + 3.082, z)
  const detail = shadeRooms(walls, small, rotor)
  small.add(rotor)
  W.scene.add(small, walls)
  const where = new THREE.Vector3(HOUSE.x, HOUSE.y + 1.5, HOUSE.z)
  W.tick.push(() => {
    detail.value = soft(106, 78, W.cam.position.distanceTo(where))
    small.visible = detail.value > 0
    if (small.visible) rotor.rotation.y = HOUSE.a + 3.36 * W.time
  })
  glazing(W, panes)
  return gardens(B, W)
}

// Long, upright pieces of quarried sandstone, battered towards the bank.
// Use the same broken edges as the bridge, with the long axis vertical.
// The colour follows the damp foot, sheltered joints and mineral veins.
function ledge(B, r, w, bottom, top, depth, detail = 1) {
  const lean = 0.064 + 0.117 * r(),
    tilt = 0.089 * (r() - 0.5),
    slant = 0.238 * (r() - 0.5),
    dark = 0.29 + 0.36 * r(),
    seed = Math.floor(98641 * r())
  const geo = fracture(seed, true, detail)
  const pos = geo.getAttribute('position')
  const colour = new Float32Array(pos.count * 3)
  const h = top - bottom
  for (let j = 0; j < pos.count; j++) {
    const x = -pos.getY(j) / 0.837,
      y = 0.5 + 0.5 * pos.getX(j),
      z = pos.getZ(j)
    const u = x * w * 0.519
    const face = fbm(u * 3.83 + seed, y * h * 2.67 + z * 0.34, 3)
    const lip = soft(0.83, 1, y)
    pos.setXYZ(
      j,
      u + (y - 0.5) * tilt,
      bottom + h * y + lip * (x * slant + 0.117 * (face - 0.5)),
      (z + 1) * 0.5 * depth - 0.403 + lean * (1 - y) * h + 0.136 * (face - 0.5),
    )
    const edge = soft(0.71, 1, Math.abs(x)) * soft(1.12, 0.64, z)
    const stain = soft(0.33, 0.71, face + 0.13 * (0.5 - y))
    const wash = soft(0.19, 0.56, y + 0.23 * (face - 0.5))
    const k = (0.56 + 0.48 * wash) * (1 - dark * edge) * (1 - 0.34 * stain)
    colour.set([k, k * (0.97 - 0.093 * stain), k * (0.84 + 0.19 * wash - 0.126 * stain)], j * 3)
  }
  geo.setAttribute('color', new THREE.BufferAttribute(colour, 3))
  geo.computeVertexNormals()
  const tone = new THREE.Color('#b19676')
    .lerp(new THREE.Color('#835b3c'), r())
    .multiplyScalar(0.72 + 0.66 * r())
  B.put('block', geo, tone)
}

function landscapeTee(B, ground, trees, plants) {
  const r = dice(629)
  const H = (u, v) => ground.height(...site(u, v))
  const plant = (u, v, h) => {
    const [x, z] = site(u, v)
    if (ground.dist.path(x, z) < 0.24 || ground.dist.green(x, z) < 0.34 || ground.dist.tee(x, z) < 0.29)
      return
    plants.push([x, H(u, v), z, h, 0.87 + 0.45 * r(), r() * 6.28, r() > 0.36 ? '#ffefcd' : '#b7d395'])
  }
  for (let i = 0; i < 55; i++) {
    const u = -39 + r() * 32
    plant(u, bankEdge(u) + 0.58 + 0.27 * r(), 0.22 + r() * 0.32)
  }
  for (let i = 0; i < 88; i++) {
    const u = -46 + r() * 31,
      v = -26.11 - r() * 5 + Math.min(0, (u + 24) * 0.53)
    plant(u, v, 0.3 + r() * 0.49)
    if (i % 3 === 0) trees.add('shrub', ...site(u, v), 0.61 + r() * 0.96, 1.21, r())
  }
  // A second line of boulders above the small practice green.
  for (let u = -29; u < 2; ) {
    const w = 0.56 + 0.74 * r()
    const v = -25.64 + 0.42 * Math.cos(0.31 * u) + Math.min(0, (u + 22) * 0.53)
    const slope = 0.11 * Math.sin(0.31 * u) - (u < -22 ? 0.46 : 0)
    const h = H(u, v + 0.4)
    B.at(u, 0, v, slope, () => ledge(B, r, w + 0.033, h - 0.77, h + 0.74 + r() * 0.49, 0.8))
    u += w
  }
  // The upper ledge cuts into a second planted bank. Tufts spilling down
  // over the tops interrupt the cut edge of the upright ochre blocks.
  const edge = dice(714)
  for (let i = 0; i < 54; i++) {
    const u = -21.8 + i * 0.455 + 0.34 * edge()
    const v = -26.29 + 0.42 * Math.cos(0.31 * u) - edge() * 0.71
    if (Math.sin(0.84 * u) + 1.3 * edge() < 0.36) continue
    const [x, z] = site(u, v)
    if (ground.dist.path(x, z) < 0.51 || ground.dist.green(x, z) < 1) continue
    plants.push([
      x,
      H(u, v),
      z,
      0.47 + 0.51 * edge(),
      1.22 + 0.39 * edge(),
      edge() * 6.28,
      edge() < 0.35 ? '#efddac' : '#cce6b6',
    ])
  }
  for (let i = 0; i < 5; i++) {
    const u = -21 + i * 2.45,
      v = -18.72 + Math.sin(i * 1.9) * 2.2,
      h = H(u, v)
    B.tube('metal', '#33312d', u, h + 0.012, v, 0.046, 0.009)
    B.tube('plain', '#eeeae3', u, h + 0.014, v, 0.009, 0.545)
    B.tube('plain', '#242e1b', u, h + 0.56, v, 0.053, 0.044)
  }
  for (let i = 0; i < 75; i++) {
    const u = -48 + 27 * r(),
      v = (u + 28) * 0.29 - 1.69 + 3.24 * r()
    plant(u, v, 0.43 + r() * 0.5)
  }
}

// The oblique balcony pass in the overview film shows flagstones set
// individually in turf, with a steel edge between the turf and the bed.
function apron(B, H, plants) {
  const r = dice(792)
  const width = 22.26,
    depth = 0.829
  const slabs = stones(width, depth, { size: 0.843, seed: 287 })
  for (const poly of slabs) {
    const [cx, cy] = poly.reduce(([u, v], [x, y]) => [u + x / poly.length, v + y / poly.length], [0, 0])
    const outline = []
    for (let i = 0; i < poly.length; i++) {
      const [x, y] = poly[i],
        [u, v] = poly[(i + 1) % poly.length]
      for (const t of [0.056 + 0.297 * r(), 0.587 + 0.362 * r()]) {
        const dx = x + t * (u - x) - cx,
          dy = y + t * (v - y) - cy
        outline.push(new THREE.Vector2(dx * (0.607 + r() * 0.247), dy * (0.564 + r() * 0.379)))
      }
    }
    const g = new THREE.ExtrudeGeometry(new THREE.Shape(outline), {
      depth: 0.054,
      bevelEnabled: true,
      bevelSegments: 1,
      bevelThickness: 0.008,
      bevelSize: 0.011,
    })
      .rotateX(-Math.PI / 2)
      .rotateY(0.109 * Math.sin(13.9 * cx))
    const u = cx - width / 2,
      v = 11.73 - cy + 0.181 * (r() - 0.5)
    const p = g.getAttribute('position')
    for (let i = 0; i < p.count; i++) {
      const x = u + p.getX(i),
        z = v + p.getZ(i)
      p.setXYZ(i, x, H(x, z) + p.getY(i) - 0.047 + 0.007 * Math.sin(34 * x + 23 * z), z)
    }
    g.computeVertexNormals()
    B.put('block', g, new THREE.Color('#90877e').multiplyScalar(0.66 + r() * 0.49))
  }
  for (let j = 0; j < 34; j++) {
    const x = -11.16 + (22.32 * j) / 34,
      x1 = x + 22.32 / 34
    B.beam('metal', '#524538', [x, H(x, 10.73), 10.73], [x1, H(x1, 10.73), 10.73], 0.029, 0.134)
  }
  // Low, irregular groups of rushes. Gaps between the clumps expose
  // both the mulch and the base of the pale masonry.
  const tuft = (u, v, h, w, tone) => {
    const [x, z] = site(u, v)
    plants.push([x, H(u, v), z, h, w, r() * 6.28, tone])
  }
  for (let j = 0; j < 36; j++) {
    const u = -10.69 + j * 0.584,
      v = 9.93 + 0.31 * (r() - 0.5)
    if (Math.abs(u + 5) < 1.47 || Math.abs(u - 6.35) < 1.59) continue
    const tall = Math.abs(u) < 4.86 || u < -8.74
    tuft(u, v, (tall ? 0.543 : 0.316) + r() * 0.277, 1.04 + 0.46 * r(), tall ? '#cddabb' : '#f3e7c5')
  }
  for (const centre of [-9.1, -6.8, -5.9, -4.21, 5.3, 6.82, 8.28, 9.91]) {
    for (let i = 0; i < 4; i++)
      tuft(centre + r() * 0.342 - 0.18, 10.24 + r() * 0.176, 0.098 + r() * 0.108, 1.36, '#f8ef79')
  }
  const low = dice(257)
  for (let i = 0; i < 45; i++) {
    const u = -10.83 + 0.483 * i
    if (Math.min(Math.abs(u + 4.99), Math.abs(u - 6.14)) < 0.45 || low() < 0.22) continue
    tuft(u + 0.206 * low(), 9.35 + 0.331 * low(), 0.196 + 0.323 * low(), 1.13 + 0.38 * low(), '#fff3c7')
  }
  for (const u of [-4.99, 6.14]) {
    const v = 9.618,
      h = H(u, v)
    B.tube('metal', trim, u, h, v, 0.043, 0.421, 0.043, 10)
    B.tube('luminaire', '#e8ce8d', u, h + 0.424, v, 0.037, 0.064, 0.037, 10)
    B.tube('metal', trim, u, h + 0.484, v, 0.057, 0.019, 0.043, 10)
  }
  for (const s of [-1, 1]) {
    B.box(
      'metal',
      trim,
      s * 10.213 - 0.139,
      H(s * 10.213, 9.91) - 0.061,
      9.728,
      s * 10.213 + 0.139,
      H(s * 10.213, 9.91) + 0.02,
      10.092,
    )
    for (let j = 0; j < 15; j++) {
      const x = s * (13.46 + 0.54 * r()),
        z = 7.94 + 0.278 * j
      tuft(x, z, 0.253 + 0.264 * r(), 1.23, '#d5e8ba')
    }
  }
}

// The stepped flank beside the clubhouse is faced in stone. Carry the
// rail round the same corners and let the coping overhang the joints.
function teeWall(B) {
  const path = landingEdge()
  const y = landing.height + landing.coping
  const r = dice(601)
  for (let i = 1; i < path.length; i++) {
    const [u, v] = path[i - 1],
      [x, z] = path[i]
    const length = Math.hypot(x - u, z - v)
    const half = length / 2
    B.at((x + u) / 2, 0, (z + v) / 2, Math.atan2(v - z, x - u), () => {
      B.box('stone', '#756858', -half - 0.32, 21.62, -0.35, half + 0.32, y - 0.075, 0.32)
      // The return behind the tee meets the long wall squarely. End
      // its facing at that wall so the outside corner stays closed.
      const start = i === 3 ? -half + 0.32 : -half - 0.32
      const finish = i === 2 || i === 4 ? half - 0.32 : half + 0.32
      const depth = i === 1 ? 2.27 : 3.94
      B.at((start + finish) / 2, 0, 0, 0, () => {
        facing(B, {
          width: finish - start,
          height: depth,
          profile: (_, t) => y - 0.073 - depth * (1 - t),
          offset: 0.324,
          depth: 0.083,
          size: 0.359,
          seed: 307 + i,
          palette: stone,
        })
      })
      const width = 0.894
      const span = length + (i % 2 ? width : -width)
      const count = Math.ceil(span / 0.91)
      for (let j = 0; j < count; j++) {
        const a = span * (j / count - 0.5)
        const colour = new THREE.Color('#9b8a73').multiplyScalar(0.78 + 0.31 * r())
        B.box('block', colour, a + 0.004, y - 0.106, -width / 2, a + span / count - 0.004, y, width / 2)
      }
      rail(B, [-half, y, 0], [half, y, 0], landing.rail)
      const bars = Math.ceil(length / 0.118)
      for (let j = 0; j < bars; j += 10) {
        const a = -half + (length * j) / bars
        B.box('metal', trim, a - 0.051, y - 0.004, -0.051, a + 0.051, y + 0.012, 0.051)
      }
    })
  }
}

function gardens(B, { trees, ground }) {
  const plants = []
  const r = dice(271)
  const plant = (kind, u, v, h, w = 1) => trees.add(kind, ...site(u, v), h, w, r())
  const H = (u, v) => ground.height(...site(u, v))
  B.at(HOUSE.x, 0, HOUSE.z, HOUSE.a, () => {
    // Retaining stone steps down with the path. Keep the top rail level
    // across the landing and leave a way through at the side of the tee.
    teeWall(B)
    const railHeight = (u) => landing.height + landing.coping - 0.038 * Math.max(0, u + 14)
    for (let u = -15; u < 16; u += 1) {
      const top = railHeight(u) - 0.082
      const a = u === -15 ? landing.end - 0.447 : u
      B.box('stone', '#998368', a, 20.75, -7.81, u + 1, top, -6.26)
      B.box('block', '#968671', a + 0.005, top, -7.87, u + 0.994, top + 0.082, landing.back + 0.447)
    }
    const post = (u) => [u, railHeight(u), landing.back]
    rail(B, post(landing.end), post(-14), landing.rail)
    rail(B, post(-14), post(15), landing.rail)
    for (let j = 0; j < 57; j++) {
      const u = -16.3 + r() * 32
      plant('shrub', u, -8.05 - r() * 0.33, 0.35 + r() * 0.9)
    }
    landscapeTee(B, ground, trees, plants)
    apron(B, H, plants)
    // Rough sandstone slabs on the high side of the path.
    let u = -34
    while (u < 13) {
      const w = 0.48 + 0.62 * r(),
        v = bankEdge(u),
        v2 = bankEdge(u + w)
      const high = Math.max(H(u, v - 0.82), H(u + w, v2 - 0.83))
      const top = high + 0.016 + r() * 0.132,
        bottom = H(u, v + 0.49) - 0.5
      const depth = 0.585 + r() * 0.105
      B.at(u + w / 2, 0, (v + v2) / 2 + 0.12, Math.atan2(v - v2, w), () => {
        const l = Math.hypot(w, v - v2) * 0.49
        ledge(B, r, 2 * l, bottom, top, depth, u > -29 && u < -6 ? 5 : 1)
      })
      u += w
    }
    const staves = dice(390)
    for (const [x, v] of landing.barrels) {
      const h = H(x, v)
      barrel(B, staves, x, h, v, landing.barrelHeight, false)
    }
    // Shade trees along the driveway and accent palms by the terrace.
    for (const sign of [-1, 1]) {
      for (let j = 0; j < 46; j++) {
        const u = sign * (14.3 + r() * 6.5),
          v = -5 + r() * 15.9
        const [x, z] = site(u, v)
        if (ground.dist.tee(x, z) < 0.8 || ground.dist.path(x, z) < 1.3) continue
        const high = v < 3.48 ? 1.71 : 0.731
        const move = landingMargin(u, v) < 0.87
        plant(r() > 0.18 ? 'shrub' : 'bush', u, move ? 0.72 + (v + 5) * 0.4 : v, 0.32 + high * r(), 1.14)
      }
      plant('date', sign > 0 ? 16.849 : -15.7, sign > 0 ? 8.53 : 7.3, 6.1)
      plant('date', sign > 0 ? 19.321 : -18.42, sign > 0 ? -2.391 : 3.1, 5.27)
    }
    // Keep the upslope residence and the palms behind the roof visible
    // from the ninth; the shrubs below it follow the second rock ledge.
    const stand = dice(8912)
    for (let j = 0; j < 102; j++) {
      const u = -48 + stand() * 66,
        v = -36 + stand() * 11
      const [x, z] = site(u, v)
      if (
        ground.dist.green(x, z) > 0.96 &&
        ground.dist.path(x, z) > 1.2 &&
        ground.dist.road(x, z) > 1.4 &&
        ground.dist.tee(x, z) > 1.3 &&
        !(Math.abs(x + 134) < 6.7 && Math.abs(z - 46) < 10.4)
      ) {
        if (u > -18 && u < 7) plant('shrub', u, v, 0.47 + stand() * 0.92, 1.21)
        else {
          // The first-hole flyover crosses the downhill end of this bed.
          // Keep the shrubs here below the camera as it clears the terrace.
          const low = u < -36 || j % 7 !== 0
          plant(low ? 'bush' : 'rain', u, v, (low ? 1.4 : 7.3) + stand() * (low ? 2.5 : 6))
        }
      }
    }
    for (const [u, v, h] of [
      [-25, 2, 4.6],
      [-38, -4.1, 6.2],
      [-23, 6, 5.2],
      [16.5, -10, 7.3],
    ])
      plant('date', u, v, h)
    for (let i = 0; i < 57; i++) {
      const u = -61 + r() * 38,
        v = 0.6 + r() * 9.4
      const [x, z] = site(u, v)
      if (ground.dist.path(x, z) > 1 && ground.dist.tee(x, z) > 2 && ground.dist.fairway(x, z) > 2)
        plant('bush', u, v, 0.72 + r() * 1.25)
    }
  })
  return plants
}
