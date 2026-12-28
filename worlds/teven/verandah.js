// Fixed joinery stays visible from the tee. Small fittings live in a
// separate batch. Dimensions are in metres above the clubhouse datum.
// The finished deck is at 0.14 m.
import * as THREE from 'three'
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js'
import { dice } from '../../src/engine/shared.js'

const iron = '#292a28',
  nickel = '#a09c92',
  oak = '#88603d',
  cream = '#e0d9c9'
const tau = Math.PI * 2

export function mapping(g, values) {
  const p = g.attributes.position,
    uv = g.attributes.uv,
    n = g.attributes.normal
  const coords = new Float32Array(4 * p.count)
  for (let i = 0; i < p.count; i++)
    coords.set(
      values(p.getX(i), p.getY(i), p.getZ(i), uv.getX(i), uv.getY(i), n.getX(i), n.getY(i), n.getZ(i)),
      4 * i,
    )
  g.setAttribute('exposure', new THREE.BufferAttribute(coords, 4))
  return g
}

export function timber(B, g, tint, pitch = 0, wet = 0, upright = false) {
  B.put(
    'boards',
    mapping(g, (x, y, z, u, v, nx, ny) => {
      if (Math.abs(ny) > 0.55) return [x, z, pitch, wet]
      if (upright) return [y, x + z, pitch, wet]
      return [Math.abs(nx) > 0.55 ? z : x, y, pitch, wet]
    }),
    tint,
  )
}

function turned(profile, n) {
  const g = new THREE.LatheGeometry(
    profile.map((p) => new THREE.Vector2(...p)),
    n,
  )
  // The end normal of LatheGeometry can retain the length of the last
  // profile segment. The end grain and rim use different UV projections.
  g.normalizeNormals()
  return g
}

// Darker joints interrupt the highlights between oak staves. Use one lathe
// per barrel, sharing the profile and varying the colour of each stave.
export function barrel(B, r, x, y, z, height, top) {
  const radius = height * 0.31
  const g = turned(
    [
      [0.91, 0],
      [0.9, 0.067],
      [0.97, 0.25],
      [1, 0.5],
      [0.97, 0.75],
      [0.903, 0.94],
      [0.9, 1],
    ],
    24,
  )
  const p = g.attributes.position,
    uv = g.attributes.uv
  const planks = g.toNonIndexed(),
    colours = [],
    coords = [],
    col = new THREE.Color()
  // Each column of triangles shares a longitudinal stave.
  for (let i = 0; i < g.index.count; i++) {
    if (i % 36 === 0) col.set('#795335').multiplyScalar(0.69 + 0.55 * r())
    const j = g.index.getX(i)
    const shade = 0.78 + 0.19 * uv.getY(j)
    colours.push(col.r * shade, col.g * shade, col.b * shade)
    coords.push(p.getY(j) * height, uv.getX(j) * 24 * 0.083, 0.083, 0.3)
  }
  planks.setAttribute('color', new THREE.Float32BufferAttribute(colours, 3))
  planks.setAttribute('exposure', new THREE.Float32BufferAttribute(coords, 4))
  B.put('boards', planks.scale(radius, height, radius).translate(x, y, z), '#fff')
  for (const [v, d] of [
    [0.051, 0.92],
    [0.235, 0.984],
    [0.766, 0.984],
    [0.942, 0.922],
  ]) {
    B.tube('metal', iron, x, y + height * v - 0.017, z, radius * d, 0.034, radius * d, 24)
  }
  const t = top ? 0.435 : radius * 0.919
  const cap = turned(
    [
      [0, -0.023],
      [t - 0.008, -0.023],
      [t, -0.015],
      [t, 0.012],
      [t - 0.008, 0.018],
      [0, 0.018],
    ],
    32,
  )
  timber(B, cap.translate(x, y + height, z), top ? '#986d4a' : '#483526', 0.114, 0.27)
}

function stool(B, x, z, a, padded) {
  B.at(x, 0, z, a, () => {
    for (const s of [-1, 1])
      for (const f of [-1, 1]) {
        B.beam('metal', iron, [s * 0.158, 0.017, f * 0.158], [s * 0.117, 0.621, f * 0.117], 0.022)
        B.tube('plain', '#191917', s * 0.158, 0, f * 0.158, 0.016, 0.03, 0.016, 8)
      }
    B.put(
      'metal',
      new THREE.TorusGeometry(0.199, 0.009, 5, 16).rotateX(Math.PI / 2).translate(0, 0.208, 0),
      nickel,
    )
    B.tube('metal', iron, 0, 0.581, 0, 0.168, 0.025, 0.172, 20)
    const seat = turned(
      [
        [0, 0.591],
        [0.169, 0.591],
        [0.185, 0.61],
        [0.183, 0.636],
        [0.169, 0.645],
        [0, 0.645],
      ],
      24,
    )
    if (padded) B.put('plain', seat, '#504937')
    else timber(B, seat, '#805638', 0.09)
  })
}

function drink(B, x, y, z, coffee) {
  if (coffee) {
    B.put(
      'plain',
      turned(
        [
          [0, 0.001],
          [0.051, 0.001],
          [0.082, 0.008],
          [0.082, 0.011],
          [0.04, 0.008],
          [0, 0.008],
        ],
        18,
      ).translate(x, y, z),
      cream,
    )
    const cup = turned(
      [
        [0, 0.009],
        [0.026, 0.009],
        [0.035, 0.022],
        [0.044, 0.041],
        [0.048, 0.073],
        [0.046, 0.076],
        [0.043, 0.076],
        [0.042, 0.057],
      ],
      16,
    )
    B.put('plain', cup.translate(x, y, z), cream)
    B.tube('plain', '#9c6d44', x, y + 0.065, z, 0.043, 0.002, 0.043, 18)
    B.tube('plain', '#eee0c1', x, y + 0.067, z, 0.021, 0.001, 0.021, 14)
    B.beam('metal', nickel, [x - 0.064, y + 0.011, z - 0.042], [x - 0.055, y + 0.011, z + 0.07], 0.006, 0.002)
    B.put(
      'metal',
      new THREE.SphereGeometry(0.011, 8, 5)
        .scale(0.89, 0.266, 1.466)
        .translate(x - 0.064, y + 0.013, z - 0.044),
      nickel,
    )
    B.put('plain', new THREE.TorusGeometry(0.024, 0.005, 5, 12).translate(x + 0.047, y + 0.05, z), cream)
  } else {
    B.tube('plain', '#9b642e', x, y, z, 0.035, 0.126, 0.041, 16)
    B.tube('plain', '#dfd6bd', x, y + 0.125, z, 0.041, 0.014, 0.042, 16)
    B.tube('metal', nickel, x, y, z, 0.037, 0.009, 0.037, 16)
  }
}

function diningChair(B, x, z, a) {
  B.at(x, 0, z, a, () => {
    const seat = new RoundedBoxGeometry(0.429, 0.042, 0.394, 1, 0.02)
    B.put('plain', seat.translate(0, 0.448, 0), '#413d35')
    for (const s of [-1, 1]) {
      const loop = [
        [0.204, 0.007, 0.197],
        [0.173, 0.394, 0.167],
        [0.181, 0.395, -0.165],
        [0.209, 0.007, -0.19],
      ]
      const path = new THREE.CatmullRomCurve3(loop.map(([u, y, v]) => new THREE.Vector3(s * u, y, v)))
      B.put('metal', new THREE.TubeGeometry(path, 12, 0.013, 6), iron)
      B.beam('metal', iron, [s * 0.182, 0.411, -0.17], [s * 0.207, 0.806, -0.233], 0.021)
    }
    // Curved slats follow the sweep of the chair back.
    for (let j = 0; j < 4; j++) {
      const y = 0.571 + j * 0.061
      const slat = new THREE.BoxGeometry(0.451, 0.047, 0.026, 10)
      const p = slat.attributes.position
      for (let i = 0; i < p.count; i++) {
        p.setZ(i, p.getZ(i) + p.getX(i) ** 2 - 0.226 - j * 0.005)
      }
      slat.computeVertexNormals()
      B.put('plain', slat.translate(0, y, 0), '#292a27')
    }
  })
}

function tables(B, r) {
  // On the open deck the low table is clear of the through route to
  // the steps, with two seats looking straight out across the green.
  B.at(-10.032, 0.14, 7.37, -0.09, () => {
    B.tube('metal', iron, 0, 0.003, 0, 0.319, 0.024, 0.318, 24)
    B.tube('metal', iron, 0, 0.024, 0, 0.059, 0.69, 0.052, 16)
    B.tube('metal', iron, 0, 0.7, 0, 0.272, 0.017, 0.272, 20)
    const top = turned(
      [
        [0, 0.711],
        [0.514, 0.711],
        [0.524, 0.722],
        [0.524, 0.745],
        [0.516, 0.753],
        [0, 0.753],
      ],
      36,
    )
    timber(B, top, '#845938', 0.139)
    for (let i = 0; i < 4; i++) {
      const a = (i * Math.PI) / 2 + 0.64
      diningChair(B, 0.713 * Math.sin(a), 0.717 * Math.cos(a), a + Math.PI + r() * 0.18 - 0.09)
    }
    drink(B, 0.243, 0.753, 0.193, true)
    drink(B, -0.293, 0.753, 0.178, true)
    B.box('plain', '#e4dac7', -0.171, 0.753, -0.342, 0.026, 0.754, -0.042)
    B.box('plain', '#3e4a32', -0.173, 0.754, -0.346, 0.035, 0.756, -0.279)
    for (let i = 0; i < 9; i++)
      B.box('plain', '#8b7f69', -0.154, 0.754, -0.079 - 0.019 * i, 0.002, 0.755, -0.077 - 0.019 * i)
  })
  B.at(-5.551, 0.14, 7.604, 0.11, () => {
    barrel(B, r, 0, 0, 0, 0.974, true)
    stool(B, -0.704, -0.21, r() * tau, false)
    stool(B, 0.679, -0.126, r() * tau, false)
    drink(B, 0.19, 0.992, 0.065, true)
    drink(B, -0.21, 0.992, -0.016, false)
    B.box('plain', cream, -0.101, 0.992, -0.291, 0.032, 0.994, -0.12)
  })
  B.at(-2.071, 0.14, 7.513, -0.18, () => {
    barrel(B, r, 0, 0, 0, 0.974, true)
    stool(B, -0.65, 0.205, r() * tau, true)
    drink(B, 0.116, 0.992, 0.207, false)
  })
  for (const x of [-8.697, -7.578, -5.021, -4.221, -2.82, -0.216, 0.566]) {
    B.at(x, 0.14, 5.786 + 0.14 * r(), r() * tau, () => stool(B, 0, 0, 0, true))
  }
}

function bottles(B, r) {
  const glass = ['#17291d', '#6c451c', '#556342', '#402519', '#232d28']
  const labels = ['#dfd0ac', '#ae8661', '#302b27', '#bdbbaf', '#6e2620']
  // Group the bottles into short runs of the same vintage with a few gaps.
  for (let row = 0; row < 4; row++) {
    const y = 1.108 + row * 0.394
    for (let u = -9.462; u < 0.871; u += 0.299 + r() * 0.49) {
      const style = Math.floor(r() * 5),
        label = labels[Math.floor(r() * 5)]
      const n = 1 + Math.floor(r() * 4),
        base = 0.033 + r() * 0.012
      const h = 0.218 + 0.109 * r(),
        shoulder = style % 2 ? 0.684 : 0.546
      const g = turned(
        [
          [base, 0],
          [base, shoulder * h],
          [0.84 * base, (shoulder + 0.061) * h],
          [0.39 * base, (shoulder + 0.138) * h],
          [0.39 * base, 0.947 * h],
        ],
        8,
      )
      // The bottle fills the label, and the foil covers the open neck.
      // Leave those hidden faces out of both the colour and shadow passes.
      const radius = base + 0.001
      const band = new THREE.CylinderGeometry(radius, radius, h * 0.286, 8, 1, true)
      const border = new THREE.CylinderGeometry(radius + 0.0006, radius + 0.0006, h * 0.013, 8, 1, true)
      const stamp = new THREE.CircleGeometry(base * 0.49, 8).scale(1, style % 2 ? 0.21 : 0.32, 1)
      stamp.rotateZ((style - 2) * 0.095)
      const ink = label === labels[2] || label === labels[4] ? '#e1c882' : style % 2 ? '#422018' : '#213425'
      for (let i = 0; i < n; i++) {
        const x = u + i * 0.096,
          z = 2.227 + r() * 0.083
        B.put('metal', g.clone().translate(x, y, z), glass[style])
        B.put('plain', band.clone().translate(x, y + 0.32 * h, z), label)
        for (const line of [0.202, 0.432]) B.put('plain', border.clone().translate(x, y + line * h, z), ink)
        B.put('plain', stamp.clone().translate(x, y + h * 0.347, z + radius + 0.0005), ink)
        B.put(
          'plain',
          stamp
            .clone()
            .scale(0.63, 0.38, 1)
            .translate(x, y + h * 0.266, z + radius + 0.0005),
          ink,
        )
        B.tube(
          'metal',
          style % 2 ? iron : '#ac8252',
          x,
          y + h * 0.929,
          z,
          base * 0.42,
          0.077 * h,
          base * 0.42,
          8,
        )
      }
    }
  }
}

function barTop(B) {
  // A reeded timber front with a recessed kick and a honed worktop.
  B.box('wood', '#3c2d22', -9.48, 0.14, 2.66, 1.214, 1.2, 3.49)
  for (let j = 0; j < 122; j++) {
    const x = -9.47 + j * 0.0878
    timber(B, new THREE.BoxGeometry(0.071, 0.87, 0.042).translate(x + 0.036, 0.736, 3.507), oak, 0, 0, true)
  }
  B.put(
    'plain',
    new RoundedBoxGeometry(10.815, 0.055, 0.987, 2, 0.006).translate(-4.1525, 1.2085, 3.1235),
    '#8a8073',
  )
  B.box('metal', '#9f7f54', -9.48, 1.147, 3.485, 1.235, 1.178, 3.56)
  for (const x of [-8.536, -5.91, -2.82, 0.87]) {
    B.tube('metal', '#8a6b37', x, 0.344, 3.655, 0.022, 0.116)
    B.beam('metal', '#8a6b37', [x, 0.382, 3.505], [x, 0.382, 3.655], 0.025)
  }
  B.beam('metal', '#997748', [-8.641, 0.442, 3.655], [0.968, 0.442, 3.655], 0.045)
}

function counter(B) {
  // A pair of tap towers and a recessed steel drip tray.
  for (const x of [-3.04, -2.71]) {
    B.tube('metal', nickel, x, 1.235, 3.057, 0.067, 0.028)
    B.tube('metal', nickel, x, 1.254, 3.057, 0.041, 0.344)
    for (const y of [1.271, 1.522, 1.591]) B.tube('metal', '#a4773c', x, y, 3.057, 0.044, 0.009, 0.044, 16)
    B.beam('metal', nickel, [x, 1.56, 3.057], [x, 1.56, 2.901], 0.042)
    B.tube('metal', nickel, x, 1.493, 2.904, 0.014, 0.073)
    B.tube('wood', iron, x, 1.577, 2.934, 0.014, 0.114, 0.021)
    B.put(
      'metal',
      new THREE.CylinderGeometry(0.053, 0.053, 0.026, 18).rotateX(Math.PI / 2).translate(x, 1.57, 3.105),
      '#b58a53',
    )
    // Two enamel badges with a brass bead around the edge.
    const dark = x < -3
    B.put(
      'plain',
      new THREE.CircleGeometry(0.047, 20).translate(x, 1.57, 3.119),
      dark ? '#1d372e' : '#eee3c4',
    )
    B.put('metal', new THREE.TorusGeometry(0.043, 0.0018, 5, 20).translate(x, 1.57, 3.12), '#ca9f6a')
    for (const j of [-1, 0, 1]) {
      const w = j ? 0.016 : 0.026
      B.box(
        'plain',
        dark ? cream : '#582a16',
        x - w,
        1.566 + j * 0.012,
        3.12,
        x + w,
        1.572 + j * 0.012,
        3.121,
      )
    }
  }
  B.box('metal', iron, -3.24, 1.235, 2.78, -2.51, 1.244, 2.983)
  for (let j = 0; j < 20; j++) {
    const x = -3.22 + j * 0.036
    B.box('metal', nickel, x, 1.242, 2.795, x + 0.014, 1.247, 2.972)
  }
  // A compact two-group espresso machine. The fluted back, warming tray
  // and vented sides face customers while the handles face the barista.
  B.put('metal', new RoundedBoxGeometry(0.791, 0.383, 0.433, 1, 0.058).translate(-8.154, 1.461, 3.094), iron)
  B.put(
    'metal',
    new RoundedBoxGeometry(0.818, 0.069, 0.547, 1, 0.034).translate(-8.154, 1.655, 3.052),
    nickel,
  )
  B.box('metal', nickel, -8.56, 1.24, 2.69, -7.75, 1.28, 3.328)
  for (let j = 0; j < 31; j++) {
    const u = -8.491 + j * 0.022
    B.box('metal', j % 2 ? '#696a69' : '#5c5953', u, 1.312, 3.301, u + 0.009, 1.586, 3.314)
  }
  for (const u of [-8.537, -7.765]) {
    for (let j = 0; j < 6; j++) {
      B.box('metal', '#141414', u - 0.012, 1.438 + j * 0.018, 2.969, u + 0.009, 1.446 + j * 0.018, 3.226)
    }
    B.tube('metal', nickel, u, 1.683, 2.801, 0.006, 0.08)
    B.tube('metal', nickel, u, 1.683, 3.274, 0.006, 0.08)
    B.beam('metal', nickel, [u, 1.764, 2.801], [u, 1.764, 3.274], 0.013)
  }
  B.beam('metal', nickel, [-8.537, 1.764, 3.274], [-7.765, 1.764, 3.274], 0.013)
  for (let j = 0; j < 5; j++)
    for (let k = 0; k < (j % 3 ? 2 : 1); k++) {
      const x = -8.453 + 0.149 * j
      B.tube('plain', cream, x, 1.69 + k * 0.058, 3.074, 0.05, 0.062, 0.035, 12)
      B.put(
        'plain',
        new THREE.TorusGeometry(0.018, 0.004, 4, 9).translate(x + 0.048, 1.72 + k * 0.058, 3.074),
        cream,
      )
    }
  for (const x of [-8.35, -7.96]) {
    B.tube('metal', nickel, x, 1.524, 2.821, 0.049, 0.076)
    B.beam('plain', iron, [x, 1.554, 2.821], [x + 0.05, 1.56, 2.64], 0.034)
    for (let i = 0; i < 5; i++)
      B.box('metal', nickel, x - 0.081 + 0.035 * i, 1.596, 2.776, x - 0.056 + 0.035 * i, 1.627, 2.784)
  }
  B.put('metal', new RoundedBoxGeometry(0.198, 0.35, 0.304, 1, 0.028).translate(-7.553, 1.41, 3.018), iron)
  const hopper = turned(
    [
      [0.027, 0],
      [0.087, 0.097],
      [0.099, 0.215],
      [0.101, 0.244],
      [0, 0.244],
    ],
    16,
  )
  B.put('metal', hopper.translate(-7.553, 1.577, 3.041), '#443328')
  B.tube('metal', iron, -7.553, 1.803, 3.041, 0.105, 0.022)
  // Small objects break up the uninterrupted length of the bar top.
  for (const u of [-6.747, -1.758]) {
    B.put('plain', new RoundedBoxGeometry(0.391, 0.011, 0.262, 1, 0.005).translate(u, 1.241, 3.282), iron)
    for (let j = 0; j < 3; j++) {
      const x = u - 0.124 + j * 0.121
      const glass = turned(
        [
          [0, 0],
          [0.037, 0],
          [0.042, 0.132],
          [0.039, 0.132],
          [0.031, 0.009],
          [0, 0.009],
        ],
        12,
      )
      B.put('metal', glass.translate(x, 1.247, 3.274), '#918c81')
      B.tube('metal', nickel, x, 1.247, 3.274, 0.038, 0.013, 0.038, 12)
      B.put(
        'metal',
        new THREE.TorusGeometry(0.041, 0.002, 4, 16).rotateX(Math.PI / 2).translate(x, 1.379, 3.274),
        '#d2cfc1',
      )
    }
  }
  for (const u of [-5.987, -0.705]) {
    B.box('wood', '#574939', u - 0.072, 1.237, 3.302, u + 0.072, 1.271, 3.408)
    B.put(
      'plain',
      new THREE.BoxGeometry(0.132, 0.202, 0.004).rotateX(-0.12).translate(u, 1.369, 3.349),
      cream,
    )
    B.put(
      'plain',
      new THREE.BoxGeometry(0.098, 0.044, 0.004).rotateX(-0.12).translate(u, 1.42, 3.346),
      '#364f36',
    )
    for (let i = 0; i < 4; i++) {
      const y = 1.311 + i * 0.018
      B.box('plain', '#765637', u - 0.049, y, 3.364 - i * 0.002, u + 0.043, y + 0.003, 3.367 - i * 0.002)
    }
  }
  drink(B, -4.627, 1.236, 3.339, true)
  drink(B, 0.365, 1.236, 3.274, false)
}

// Slow three-blade fan below the white lining of the open terrace.
export function fan(B) {
  B.tube('plain', cream, 0, 0.186, 0, 0.057, 0.042, 0.093, 18)
  B.tube('plain', cream, 0, 0.02, 0, 0.016, 0.193)
  B.put(
    'plain',
    turned(
      [
        [0, -0.053],
        [0.061, -0.049],
        [0.109, -0.021],
        [0.114, 0.043],
        [0.091, 0.067],
        [0, 0.07],
      ],
      24,
    ),
    cream,
  )
  for (let j = 0; j < 3; j++) {
    const blade = new THREE.BoxGeometry(0.613, 0.017, 0.14, 8, 1, 3)
    const p = blade.attributes.position
    for (let i = 0; i < p.count; i++) {
      const x = p.getX(i),
        z = p.getZ(i),
        t = 0.5 + x / 0.613
      p.setXYZ(
        i,
        x + 0.393,
        0.018 * t + p.getY(i) + (0.25 - 0.164 * t) * z,
        z * (0.73 + 0.31 * Math.sin(3.14 * t)) - 0.052 * t * t,
      )
    }
    blade.computeVertexNormals()
    B.put('plain', blade.rotateY((j * tau) / 3), cream)
  }
}

function apparel(B, r) {
  // Collared shirts on shaped hangers, arranged by colour near the back wall.
  for (const x of [8.63, 11.81]) {
    B.tube('metal', iron, x, 0.14, 4.09, 0.016, 1.75)
    B.beam('metal', iron, [x, 0.16, 3.81], [x, 0.16, 4.37], 0.033)
  }
  B.beam('metal', nickel, [8.56, 1.88, 4.09], [11.89, 1.88, 4.09], 0.028)
  const colours = ['#273545', '#787e7d', '#e4dbbf', '#477685', '#222930', '#708a82']
  for (let j = 0; j < 19; j++) {
    const x = 8.75 + 0.154 * j + 0.057 * r()
    const shade = colours[Math.floor(j * 0.308)]
    B.at(x, 1.84, 4.09, 1.045 + r() * 0.34, () => {
      B.put('metal', new THREE.TorusGeometry(0.034, 0.004, 4, 9).translate(0, 0.036, 0), nickel)
      for (const s of [-1, 1]) {
        B.beam('wood', oak, [0, 0.007, 0], [s * 0.218, -0.072, 0], 0.019)
        const sleeve = new THREE.CylinderGeometry(0.081, 0.067, 0.208, 10, 2)
        sleeve
          .scale(1, 1, 0.626)
          .rotateZ(s * 0.469)
          .translate(s * 0.215, -0.178, 0)
        B.put('plain', sleeve, shade)
        B.put(
          'plain',
          new THREE.CylinderGeometry(0.067, 0.068, 0.015, 10)
            .scale(1, 1, 0.626)
            .rotateZ(s * 0.469)
            .translate(s * 0.259, -0.266, 0),
          new THREE.Color(shade).multiplyScalar(0.79),
        )
      }
      const g = new THREE.CylinderGeometry(0.233, 0.215, 0.669, 16, 6)
      const p = g.attributes.position
      for (let i = 0; i < p.count; i++) {
        const u = p.getX(i),
          v = p.getY(i),
          z = p.getZ(i)
        const crease = Math.cos(u * 69 + j) * (0.47 - v)
        p.setXYZ(
          i,
          u * (0.912 + 0.078 * Math.cos(8 * v)),
          v - 0.382 - 0.013 * crease - 0.53 * Math.abs(u) * Math.max(0, 4 * v - 0.65),
          z * 0.202 + 0.013 * crease,
        )
      }
      g.computeVertexNormals()
      B.put('plain', g, shade)
      B.tube('plain', shade, 0, -0.074, 0, 0.078, 0.052, 0.059, 12)
      B.tube('plain', '#20211e', 0, -0.022, 0, 0.055, 0.002, 0.052, 12)
      B.box('plain', shade, -0.017, -0.206, 0.038, 0.016, -0.087, 0.052)
      for (const y of [-0.176, -0.129]) B.box('plain', cream, -0.003, y, 0.052, 0.004, y + 0.007, 0.054)
    })
  }
}

function folded(B, r) {
  const colours = ['#273545', '#787e7d', '#e4dbbf', '#477685', '#222930', '#708a82']
  // Folded stock on the display island.
  for (let i = 0; i < 6; i++)
    for (let j = 0; j < 2; j++) {
      const n = 2 + Math.floor(r() * 6)
      for (let k = 0; k < n; k++) {
        const x = 5.96 + i * 0.461 + 0.02 * r(),
          z = 1.71 + j * 0.44 + 0.023 * r(),
          y = 0.884 + k * 0.048
        const shade = colours[(i + j) % 6]
        const g = new RoundedBoxGeometry(0.328, 0.046, 0.369, 1, 0.022)
        B.put('plain', g.rotateY(r() * 0.066 - 0.033).translate(x + 0.164, y + 0.021, z), shade)
        if (k === n - 1) {
          B.tube('plain', shade, x + 0.164, y + 0.04, z - 0.094, 0.056, 0.022, 0.051)
          B.tube('plain', '#20211d', x + 0.164, y + 0.062, z - 0.094, 0.044, 0.001, 0.044)
          B.box('plain', shade, x + 0.152, y + 0.042, z - 0.05, x + 0.175, y + 0.048, z + 0.062)
        }
      }
    }
}

// Two display cabinets run towards the picture window, leaving a line of
// sight onto the ninth down the aisle. The right-hand case as seen from
// inside holds ball cartons. The other side carries fitting shafts.
const aisle = 7.0815,
  ballShelf = 0.589,
  graphite = '#1b1b1d'
function cases(B) {
  const maple = '#774829',
    stain = '#795032'
  const walnut = (x, y, z, w, h, l, stain = maple) => {
    const g = (
      y > 0.93 ? new RoundedBoxGeometry(w, h, l, 2, 0.005) : new THREE.BoxGeometry(w, h, l)
    ).translate(x, y, z)
    B.put(
      'boards',
      mapping(g, (u, v, t, a, b, nx, ny, nz) => {
        if (Math.abs(nz) > 0.5) return [u, v, 0, 0]
        return [t, Math.abs(ny) > 0.5 ? u : v, y > 0.93 ? 0 : h > 0.7 ? 0.177 : 0.233, 0]
      }),
      stain,
    )
  }
  for (const s of [-1, 1]) {
    const x = aisle + 0.909 * s
    B.box('plain', '#34291f', x - 0.252, 0.149, 5.965, x + 0.252, 0.237, 8.165)
    if (s > 0) walnut(x + 0.021, 0.966, 7.058, 0.615, 0.043, 2.39, stain)
    else walnut(x, 0.966, 7.058, 0.657, 0.043, 2.39, stain)
    walnut(x, 0.231, 7.058, 0.625, 0.038, 2.359)
    walnut(x + s * 0.29, 0.581, 7.058, 0.03, 0.73, 2.36, '#66442b')
    for (const v of [6.442, 7.648]) {
      const u = x + s * 0.311
      for (const y of [0.457, 0.706]) {
        B.box('metal', '#51402e', u - 0.011, y, v - 0.094, u + 0.011, y + 0.018, v + 0.094)
      }
    }
    for (const v of [5.905, 7.05, 8.21]) walnut(x, 0.581, v, 0.628, 0.73, 0.039)
  }
  B.box('plain', graphite, aisle + 0.68, 0.877, 5.949, aisle + 0.982, 0.944, 8.184)
  B.box('plain', graphite, aisle + 0.6, 0.251, 5.973, aisle + 0.98, 0.262, 8.147)
  walnut(aisle - 0.907, ballShelf - 0.014, 7.058, 0.621, 0.028, 2.341)
  for (const y of [0.25, ballShelf])
    B.box('plain', '#ae8863', 6.48, y, 5.923, 6.483, y + 0.002, 8.191)
}

// Cartons face the aisle. The lid overhangs both ends of the base by
// a millimetre. Keep the foil marks on the lid as a stack is restocked.
function carton(B, tone, ink, edge, style) {
  B.box('plain', '#151411', -0.255, 0, -0.081, -0.001, 0.006, 0.081)
  B.box('plain', tone, -0.256, 0.005, -0.082, 0, 0.055, 0.082)
  B.box('plain', edge, -0.063, 0.005, -0.0825, -0.047, 0.0547, 0.0825)
  B.box('plain', ink, -0.043, 0.025, -0.0828, -0.013, 0.029, -0.082)
  B.box('plain', ink, -0.043, 0.035, -0.0828, -0.022, 0.037, -0.082)
  const print = (g, y, z, tint) => B.put('plain', g.rotateY(Math.PI/2).translate(0.0008, y, z), tint)
  if (style % 2) {
    print(new THREE.CircleGeometry(0.009, 10), 0.033, 0.049, ink)
    print(new THREE.PlaneGeometry(0.084, 0.002), 0.021, -0.011, edge)
  } else {
    for (const s of [-1,1])
      print(new THREE.PlaneGeometry(0.004, 0.021).rotateZ(s * 0.63), 0.032, 0.047, ink)
    print(new THREE.PlaneGeometry(0.003, 0.016).rotateZ(-0.63), 0.034, 0.034, ink)
  }
  print(new THREE.PlaneGeometry(0.039, 0.004), 0.036, 0.006, ink)
  print(new THREE.PlaneGeometry(0.025, 0.004), 0.036, -0.031, ink)
  print(new THREE.PlaneGeometry(0.046, 0.002), 0.028, -0.001, ink)
}

function packs(B, r) {
  const colours = [
    ['#282734', '#d1afa0', '#767579'],
    ['#172544', '#cda86f', '#252f41'],
    ['#265956', '#f2dcc1', '#557461'],
    ['#a1ab95', '#443c34', '#44494b'],
    ['#dae0b7', '#383b2c', '#908755'],
    ['#e0caa4', '#504239', '#968362'],
  ]
  for (const y of [0.25, ballShelf]) {
    for (let i=0; i<12; i++) {
      const family = y === ballShelf ? [2,2,3,0,1,1,0,0,1,2,3,4][i] : [0,1,2,4,3,0,5,5,4,1,5,1][i]
      const z = 6.031 + 0.178*i + (i>=6 ? 0.075 : 0)
      const count = y === ballShelf ? [3,5,4,2,3,5,4,4,2,2,3,4][i] : 2 + Math.floor(4*r())
      const front = 6.452 - r() * 0.021
      for (let k=0;k<count;k++) {
        B.at(front + (r()-0.5)*0.016, y + k*0.055, z + (r()-0.5)*0.005, (r()-0.5)*0.031, ()=>{
          carton(B, ...colours[family], family)
        })
      }
      // Small, inked paper price stickers behind the lip, one per stack.
      B.at(6.468, y+0.0009, z+(r()-.5)*0.016, (r()-.5)*.14, ()=>{
        B.box('plain','#bea68a',-.007,0,-.017,.007,.0005,.017)
        for(const [u,w] of [[-.004,.011],[.002,.02]])
          B.box('plain','#543f31',u,.0005,-w/2,u+.002,.001,w/2)
      })
    }
  }
}

// Flare a hollow-backed iron from the hosel towards its rounded toe.
// The rolled lip catches the sky above a recessed channel in the back.
function wedge(B, tint) {
  const blade = [
    [.012, -.004, -.018], [.023,.012,-.014], [.036,.02,-.011],
    [.054,.026,-.016], [.084,.029,-.028], [.101,.024,-.032],
    [.112,.016,-.029], [.117,.003,-.021], [.118,-.007,-.008],
  ]
  const section = [
    [0,.002,tint],[.04,-.005,tint],[.29,-.013,tint],[.47,-.011,'#736453'],
    [.53,-.008,'#211e1d'],[.67,-.007,'#393734'],[.78,-.015,'#a6a19c'],
    [.94,-.014,'#b9b4af'],[1,-.006,nickel],[.98,.004,nickel],[.91,.009,tint],[.09,.009,tint],
  ]
  const positions=[], colours=[], indices=[], n=section.length
  const col=new THREE.Color()
  for(let i=0;i<blade.length;i++) {
    const [x, top, bottom] = blade[i]
    for(let j=0;j<n;j++) {
      const [fraction,z,tone] = section[j]
      positions.push(x,bottom+(top-bottom)*fraction,z*Math.min(1,.24+19*(top-bottom)))
      col.set(tone).toArray(colours,colours.length)
      if(!i) continue
      const a=(i-1)*n+j,b=(i-1)*n+(j+1)%n
      indices.push(a,b,a+n,b,b+n,a+n)
    }
  }
  const g=new THREE.BufferGeometry()
  g.setAttribute('position',new THREE.Float32BufferAttribute(positions,3))
  g.setAttribute('color',new THREE.Float32BufferAttribute(colours,3))
  g.setIndex(indices)
  g.computeVertexNormals()
  B.put('metal',g.rotateX(.18),'#fff')
  const neck=new THREE.CatmullRomCurve3([
    new THREE.Vector3(0,-.037,0),new THREE.Vector3(.011,-.016,0),new THREE.Vector3(.029,.001,0)
  ])
  B.put('metal',new THREE.TubeGeometry(neck,5,.007,8),nickel)
}

// The short demo set by the window rests in a folding rack. The heads
// fan out over the aisle, with a longer iron above the wedges.
function shortSet(B,r) {
  for(const [x,y,z,angle] of [
    [6.598, .682, 8.423, .023],
    [6.531, .572, 8.454, .61],
    [6.51, .549, 8.36, -.31],
    [6.493, .489, 8.455, .21],
    [6.422, .456, 8.375, .19],
    [6.408, .397, 8.466, .55],
    [6.376, .622, 8.36, .82],
  ]) {
    const heel = new THREE.Vector3(x,y-.033,z)
    const foot = new THREE.Vector3(6.327 + r()*.083,.167,z)
    const grip = foot.clone().lerp(heel,.39)
    B.beam('plain',graphite,foot.toArray(),grip.toArray(),.021)
    B.beam('metal','#706350',grip.toArray(),heel.toArray(),.011)
    B.at(x,y,z,angle,()=>wedge(B,r()<.53?'#97754f':'#706e68'))
  }
  B.box('plain', graphite, 6.219, .144, 8.292, 6.458, .18, 8.519)
  B.box('plain', graphite, 6.219, .346, 8.292, 6.514, .365, 8.519)
  for(const s of [-1,1]){
    B.beam('metal',iron,[6.251,.164,8.416+s*.081],[6.251,.347,8.416+s*.081],.016)
    B.beam('metal',iron,[6.502,.356,8.363],[6.659,.144,7.964+s*.149],.011)
  }
}

// The butts hang from the rubber strip. The tips sit in a shallow tray
// nearer the aisle. The contrasting panels wrap around the tapered grips.
function shafts(B, r) {
  const rubber = [graphite, '#193342', '#611e24', '#1c3728']
  const down = new THREE.Vector3(0,-1,0)
  for (let i=0;i<34;i++) {
    const slot = i%17
    const z = 5.983 + .064*slot + (i>=17 ? 1.144 : 0)
    const colour = rubber[Math.floor(r()*4)]
    const x = 7.834+r()*.082, top=.906+r()*.023
    const heel = 7.699+r()*.032, foot = z-slot*.009
    const direction = new THREE.Vector3(heel-x,.262-top,foot-z)
    const length = direction.length()
    const tilt = new THREE.Quaternion().setFromUnitVectors(down,direction.normalize())
    const piece = (surface, col, u, v, lo, hi, span=tau, start=0) => {
      const g=new THREE.CylinderGeometry(u,v,hi-lo,span<tau?6:10,1,span<tau,start,span)
      B.put(surface,g.translate(0,-(lo+hi)/2,0).applyQuaternion(tilt).translate(x,top,z),col)
    }
    const pale = [0,1,3,4].includes(i%7)
    const end = (pale ? .39 : .295) + .068*r()
    const panel = pale ? '#eee0c6' : '#766c54'
    const turn = 2.64+r()*.75
    piece('metal',colour,.009,.006,end-.009,length)
    piece('plain',colour,.02,.015,0,end)
    piece('plain',graphite,.0206,.0205,0,.019)
    piece('plain',panel,.0207,.0156,.015,end-.013,pale?2.47:.32,turn)
    piece('plain',colour,.0204,.0187,.015,end*.46,1.17,turn+.72)
    piece('plain',pale?colour:cream,.0187,.0162,end*.49,end*.91,.16,turn+.44)
    if(pale) {
      for(let j=0; j<7; j++){
        const u = .507+j*.053
        const radius=.0209-u*.005
        piece('plain',colour,radius,radius-.00009,end*u,end*(u+.016),j%3 ? .83 : .52,turn+.79)
      }
    }
    for (const k of [.052,.064,end-.011])
      piece('plain',panel,.021-.011*k,.021-.011*k,k,k+.004)
    piece('metal',nickel,.0092,.0089,end+.027,end+.051)
    B.tube('plain',graphite,heel,.26,foot,.014,.023,.011,7)
  }
}

function carryBag(B) {
  // A slim, padded stand bag leans into the side of the fitting rack.
  B.at(7.602,.14,7.824,0,()=>{
    const trim='#ac804d'
    const body=(g,tint)=>B.put('plain',g.rotateZ(-.107),tint)
    body(turned([[.058,.001],[.066,.01],[.066,.031],[.062,.048],[.057,.111],[.05,.361],[.059,.506],[.059,.536],[.054,.551],[.045,.554],[.044,.537],[.042,.472]],18),graphite)
    body(new RoundedBoxGeometry(.071,.231,.13,2,.029).rotateX(.04).translate(-.034,.159,-.017),iron)
    for (const h of [.021,.519,.552])
      body(new THREE.TorusGeometry(h>.54?.05:.061,.005,5,18).rotateX(Math.PI/2).translate(0,h,0), h>.54?iron:trim)
    for(const z of [-.031,.031])
      B.beam('metal',graphite,[.008,.424,z],[-.147,0,.051+z*3],.009)
    const strap = new THREE.CatmullRomCurve3([
      new THREE.Vector3(.003,.543,0),new THREE.Vector3(-.108,.409,.021),
      new THREE.Vector3(-.146,.232,.037),new THREE.Vector3(-.051,.133,.007)
    ])
    B.put('plain',new THREE.TubeGeometry(strap,14,.021,8),iron)
    B.put('plain',new THREE.TubeGeometry(strap,14,.015,8).translate(-.002,0,-.01),trim)
    B.put('metal',new THREE.TorusGeometry(.023,.004,5,12).translate(-.017,.524,-.004),nickel)
    for(const s of [-1,1]){
      const zip = new THREE.CatmullRomCurve3([
        new THREE.Vector3(-.016,.075,-.077),new THREE.Vector3(-.038,.213,-.076),
        new THREE.Vector3(-.006,.272,-.056),new THREE.Vector3(.019,.291,-.039)
      ])
      B.put('plain',new THREE.TubeGeometry(zip,11,.0027,5).translate(s*.005,0,0),s===1?'#433832':trim)
    }
  })
}

// Folded toward the middle, with a crinkled hem and a sewn badge on top.
function towels(B, r) {
  const layers = [
    [7.966,7.978,.314,.329,0,-.113], [7.951,7.984,.311,.32,1,.036],
    [7.87,7.964,.317,.326,2,.048], [7.965,7.545,.474,.398,0,.092],
    [7.956,7.56,.489,.379,1,-.089]
  ]
  for (const [cx,cz,w,d,layer,yaw] of layers) {
    const y = .995 + layer * .0128
    const phase = 6.28*r()
    const fold = (x,z) => .0036*Math.sin(42*x+15*z+phase)*Math.sin(31*z-10*x)
      + .008*Math.exp(-Math.pow(19*(x+.45*z-.04),2))
      + .004*Math.sin(z*22+phase)
    B.at(cx,y,cz,yaw,()=>{
      const g = new THREE.BoxGeometry(w,.017,d,15,1,15)
      const p=g.attributes.position, colours=[]
      for(let i=0;i<p.count;i++) {
        const x=p.getX(i),v=p.getY(i),z=p.getZ(i)
        const edge=Math.max(Math.abs(x/w),Math.abs(z/d))
        const kink=Math.sin(34*z-48*x+phase)
        const shade = edge>.47 ? .42+.17*kink : .96+.13*kink
        colours.push(shade,shade,shade)
        p.setXYZ(i,x+.003*kink,v+fold(x,z)*(layer?1:Math.max(0,v*118)),z+.003*Math.sin(39*x+16*z))
      }
      g.setAttribute('color',new THREE.Float32BufferAttribute(colours,3))
      g.computeVertexNormals()
      B.put('plain',g, layer===2?'#242324':'#141518')
      if(layer===2){
        const stitch=(points,width,tint)=>{
          const line=new THREE.CatmullRomCurve3(points.map(([x,z])=>new THREE.Vector3(x,.01+fold(x,z),z)))
          B.put('plain',new THREE.TubeGeometry(line,24,width,5),tint)
        }
        stitch(Array.from({length:25},(_,i)=>[.072*Math.cos(tau*i/24)-.021,.072*Math.sin(tau*i/24)]),.0024,cream)
        stitch([[-.086,-.002],[-.062,-.009],[-.014,.016],[.016,.012],[.03,-.016],[.011,-.028],[-.006,-.019],[.003,-.012]],.0033,cream)
        stitch([[-.077,.046],[-.042,.025],[-.026,.039],[-.038,.051],[-.057,.034],[-.028,-.041],[.033,-.026]],.0034,cream)
        const ring=new THREE.TorusGeometry(.021,.004,6,16).rotateX(1.57).translate(.116,.013+fold(.116,.087),.087)
        B.put('metal',ring,nickel)
      }
    })
  }
}

function displays(B) {
  const r=dice(2511)
  packs(B,r)
  shortSet(B,r)
  shafts(B,r)
  carryBag(B)
  towels(B,r)
}

// The sole flares towards the toe, behind a face rounded at the heel.
function ironHead(B, y, tint) {
  const face = new THREE.Shape()
    .moveTo(0.003, -0.025)
    .lineTo(0.018, 0.008)
    .quadraticCurveTo(0.026, 0.027, 0.058, 0.029)
    .lineTo(0.099, 0.029)
    .bezierCurveTo(0.124, 0.028, 0.124, -0.015, 0.107, -0.022)
    .lineTo(0.074, -0.024)
    .quadraticCurveTo(0.034, -0.014, 0.011, -0.029)
  face.closePath()
  const g = new THREE.ExtrudeGeometry(face, {
    depth: 0.014,
    curveSegments: 4,
    bevelSize: 0.002,
    bevelThickness: 0.002,
    bevelSegments: 1,
  })
  B.beam('metal', nickel, [0, y - 0.037, 0], [0.027, y, 0], 0.013)
  B.put('metal', g.rotateX(0.458).translate(0, y, -0.006), tint)
  B.put(
    'metal',
    new RoundedBoxGeometry(0.08, 0.011, 0.016, 1, 0.004).rotateX(0.458).translate(0.071, y + 0.019, -0.01),
    nickel,
  )
  for (let j = 0; j < 5; j++) {
    const v = -0.011 + 0.005 * j,
      z = -0.009 + 0.49 * v
    B.beam('metal', iron, [0.029, y + v, z], [0.106, y + v, z], 0.0012)
  }
}

// Sweep an oval sleeve over the heel of a wood. The two curved seams
// follow the piping of the panels all the way to the toe.
function headCover(B, size, trim, lean) {
  // Centre, cross-section axis in the bend, half width.
  const rings = [
    [0, 0, 0.029, 0, 0.029],
    [0, 0.018, 0.029, 0, 0.03],
    [0.002, 0.043, 0.025, 0, 0.026],
    [0.003, 0.086, 0.031, -0.002, 0.034],
    [0.01, 0.127, 0.04, -0.011, 0.041],
    [0.023, 0.155, 0.043, -0.023, 0.048],
    [0.044, 0.177, 0.029, -0.04, 0.055],
    [0.078, 0.191, 0.015, -0.047, 0.059],
    [0.107, 0.195, 0.007, -0.046, 0.055],
    [0.131, 0.196, 0.004, -0.038, 0.047],
    [0.144, 0.197, 0.001, -0.026, 0.031],
    [0.151, 0.197, 0.001, -0.011, 0.016],
    [0.152, 0.197, 0, 0, 0],
  ]
  const axis = new THREE.Vector3(0, 0, 1)
  const sample = ([x, y, u, v, w], angle) =>
    new THREE.Vector3(x + u * Math.cos(angle), y + v * Math.cos(angle), w * Math.sin(angle))
      .multiplyScalar(size)
      .applyAxisAngle(axis, lean)
  const geometry = new THREE.BufferGeometry(),
    positions = [],
    faces = [],
    n = 16
  for (let j = 0; j < rings.length; j++)
    for (let k = 0; k < n; k++) {
      sample(rings[j], (k * tau) / n).toArray(positions, positions.length)
      if (!j) continue
      const a = (j - 1) * n + k,
        b = (j - 1) * n + ((k + 1) % n)
      faces.push(a, a + n, b)
      if (j < rings.length - 1) faces.push(b, a + n, b + n)
    }
  geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3))
  geometry.setIndex(faces)
  geometry.computeVertexNormals()
  B.put('plain', geometry, '#1a1b1e')
  for (const a of [-1, 1]) {
    const line = new THREE.CatmullRomCurve3(rings.map((r) => sample(r, Math.PI + 0.804 * a)))
    B.put('plain', new THREE.TubeGeometry(line, 21, 0.0024 * size, 5), trim)
    // Contrasting stitched chevrons on the two side panels.
    for (const offset of [0, 0.44]) {
      const stitch = [
        sample(rings[5], a * (1.29 + offset)),
        sample(rings[7], a * (1.39 + offset)),
        sample(rings[9], a * (1.89 + offset)),
      ]
      B.put('plain', new THREE.TubeGeometry(new THREE.CatmullRomCurve3(stitch), 8, 0.0036 * size, 5), trim)
    }
  }
  for (const h of [0.008, 0.016])
    B.put(
      'plain',
      new THREE.TorusGeometry(0.029 * size, 0.002 * size, 4, 16)
        .rotateX(Math.PI / 2)
        .translate(0, h * size, 0)
        .rotateZ(lean),
      trim,
    )
}

function golfBag(B, r, body, trim) {
  B.tube('plain', iron, 0, 0.142, 0, 0.122, 0.074, 0.119, 16)
  B.tube('plain', body, 0, 0.217, 0, 0.111, 0.756, 0.127, 16)
  B.tube('plain', '#0f1012', 0, 0.958, 0, 0.128, 0.018, 0.124, 16)
  B.put(
    'plain',
    new THREE.TorusGeometry(0.12, 0.016, 6, 20).rotateX(Math.PI / 2).translate(0, 0.985, 0),
    body,
  )
  B.beam('plain', iron, [0, 0.987, -0.12], [0, 0.987, 0.12], 0.014, 0.019)
  for (const y of [0.252, 0.771, 0.985]) {
    B.put(
      'plain',
      new THREE.TorusGeometry(y > 0.9 ? 0.136 : 0.122, 0.007, 5, 16).rotateX(1.571).translate(0, y, 0),
      trim,
    )
  }
  const pocket = new RoundedBoxGeometry(0.171, 0.518, 0.119, 1, 0.052)
  B.put('plain', pocket.translate(0, 0.476, 0.116), trim)
  B.put('plain', new RoundedBoxGeometry(0.148, 0.293, 0.093, 1, 0.042).translate(0, 0.391, 0.149), body)
  for (const s of [-1, 1]) {
    const strap = new THREE.CatmullRomCurve3(
      [
        [0.103, 0.92, 0],
        [0.182, 0.765, -0.016],
        [0.229, 0.526, 0.023],
        [0.108, 0.333, 0],
      ].map(([x, y, z]) => new THREE.Vector3(s * x, y, z)),
    )
    B.put('plain', new THREE.TubeGeometry(strap, 8, 0.018, 5), s < 0 ? trim : iron)
  }
  for (let j = 0; j < 4; j++) {
    const x = j % 2 ? 0.056 : -0.048,
      z = j > 1 ? 0.063 : -0.056
    const y = (trim === cream ? [1.015, 1.074, 1.123, 1.09] : [1.066, 1.107, 1.014, 1.103])[j]
    B.tube('metal', '#564e44', x, 0.963, z, 0.007, y - 0.962, 0.006, 8)
    B.tube('plain',graphite,x,.976,z,.011,.024,.009,8)
    const angle = [3.82, trim === cream ? 0.46 : -2.498, 2.29, -1.04][j] + 0.86 * (r() - 0.5)
    B.at(x, y, z, angle, () => {
      if (j === 1) headCover(B, 1, trim === cream ? '#989188' : '#d4ba93', trim === cream ? 0.27 : -0.276)
      else if (j === 2 && trim === cream) headCover(B, 0.716, '#827761', -0.24)
      else if (j === 3) B.at(0,.02,0,0,()=>wedge(B,'#795938'))
      else ironHead(B, 0.02, '#8f8c88')
    })
  }
  for (const side of [-1, 1]) {
    const y = side < 0 ? 1.015 : 1.078
    B.at(0.031 * side, 0, 0.013, side * 1.74, () => {
      B.tube('metal', '#504133', 0, 0.968, 0, 0.006, y - 0.961, 0.005, 8)
      B.at(0,y+.027,0,0,()=>wedge(B,side < 0 ? '#62482f' : '#6e706e'))
    })
  }
}

function cap(B, x, y, z, a, tint) {
  B.at(x, y, z, a, () => {
    const crown = new THREE.SphereGeometry(0.109, 11, 4, 0, tau, 0, Math.PI / 2)
    crown.scale(0.92, 0.91, 1.055)
    B.put('plain', crown, tint)
    const brim = new THREE.CylinderGeometry(0.091, 0.091, 0.006, 12).scale(1, 1, 0.827)
    B.put('plain', brim.rotateX(0.085).translate(0, 0.007, 0.102), tint)
    B.tube('plain', iron, 0, 0.095, 0, 0.009, 0.006, 0.009, 6)
    B.put(
      'plain',
      new THREE.TorusGeometry(0.021, 0.0018, 3, 9).rotateX(-0.39).translate(0, 0.043, 0.104),
      cream,
    )
  })
}

const shelves = [0.49, 0.804, 1.118, 1.432, 1.746, 2.06, 2.374]
function proShop(B) {
  // Independent seeds keep the rest of the room fixed as stock changes.
  const r = dice(0xedcaed73)
  displays(B)
  B.at(-0.441, 0, -1.548, 0, () => apparel(B, r))
  for (const [u, v, a, c] of [
    [8.198, 8.571, 3.1, '#564533'],
    [8.568, 8.59, 2.88, cream],
    [9.616, 8.161, 0.55, cream],
    [3.851, 7.735, -0.82, '#a95644'],
  ]) {
    B.at(u, 0, v, a, () => golfBag(B, r, iron, c))
  }
  for (const z of [8.31, 8.498]) B.beam('metal', iron, [8.127, 0.874, 8.487], [7.683, 0.14, z], 0.011)
  // Checkout and counter display.
  B.box('metal', iron, 2.45, 1.058, 4.27, 2.71, 1.071, 4.46)
  B.tube('metal', iron, 2.58, 1.071, 4.387, 0.026, 0.174)
  B.put(
    'plain',
    new RoundedBoxGeometry(0.462, 0.301, 0.046, 1, 0.021).rotateX(0.14).translate(2.58, 1.318, 4.384),
    iron,
  )
  B.put(
    'plain',
    new THREE.BoxGeometry(0.297, 0.177, 0.03).rotateX(0.78).translate(3.417, 1.125, 4.57),
    '#414441',
  )
  // Slotted shelves set into the back of the shop.
  for (const y of shelves) {
    for (let i = 0; i < 10; i++) {
      const x = 1.732 + i * 0.589
      const colour = ['#d7cab2', '#436053', '#233a4a', '#302b23', '#929781'][Math.floor(r() * 5)]
      if (r() < 0.087) continue
      if (y === 1.746 || y === 2.06) {
        cap(B, x + 0.019, y + 0.018, 2.017, r() * 0.41 - 0.21, colour)
        cap(B, x + 0.255, y + 0.018, 2.042, r() * 0.36 - 0.18, colour)
        continue
      }
      const count = 1 + Math.floor(r() * 3.83)
      for (let j = 0; j < count; j++) {
        const z = 2.164 + 0.039 * r(),
          v = y + 0.019 + j * 0.061
        B.box('plain', colour, x, v, z - 0.308, x + 0.342, v + 0.056, z)
        B.box('plain', cream, x + 0.256, v + 0.019, z, x + 0.319, v + 0.039, z + 0.001)
      }
    }
  }
}

function palm(B, r, x, z) {
  B.tube('plain', '#554533', x, 0.14, z, 0.14, 0.4, 0.212, 20)
  B.tube('plain', '#7a624b', x, 0.51, z, 0.22, 0.037, 0.22, 20)
  B.tube('plain', '#271c12', x, 0.542, z, 0.196, 0.012, 0.196, 20)
  for (let j = 0; j < 29; j++) {
    const angle = j * 2.39996,
      spread = 0.25 + 0.42 * r()
    const height = 0.51 + 0.59 * r()
    const p = [],
      idx = []
    for (let i = 0; i < 9; i++) {
      const t = i / 8,
        rad = t * t * spread + 0.039,
        w = 0.046 * Math.sin(Math.PI * t) ** 0.66
      const y = 0.544 + height * (Math.sin(t * 2.17) - t * t * spread * 0.66)
      for (let s = -1; s <= 1; s++) {
        const dx = rad * Math.cos(angle) - s * w * Math.sin(angle)
        const dz = rad * Math.sin(angle) + s * w * Math.cos(angle)
        p.push(x + dx, y - 0.29 * w * Math.abs(s), z + dz)
      }
      if (i)
        for (let k = 0; k < 2; k++) {
          const a = 3 * i + k
          idx.push(a - 3, a - 2, a, a, a - 2, a + 1, a - 3, a, a - 2, a, a + 1, a - 2)
        }
    }
    const g = new THREE.BufferGeometry()
    g.setAttribute('position', new THREE.Float32BufferAttribute(p, 3))
    g.setIndex(idx)
    const leaf = g.toNonIndexed()
    leaf.computeVertexNormals()
    B.put('plain', leaf, j % 2 ? '#3e5523' : '#556632')
  }
}

export function furnish(B) {
  const r = dice(46)
  tables(B, r)
  B.at(0, 0, 1.643, 0, () => counter(B))
  bottles(B, r)
  B.at(-1.319, 0, 2.091, 0, () => folded(B, r))
  proShop(B)
  const leaves = dice(0x45a60d4b)
  for (const [x, z] of [
    [-11.91, 5.731],
    [10.519, 8.214],
    [1.073, 6.467],
  ])
    palm(B, leaves, x, z)
}

export function joinery(B) {
  B.at(0, 0, 1.643, 0, () => barTop(B))
  cases(B)
  timber(B, new THREE.BoxGeometry(2.99, 0.742, 1.014).translate(5.911, 0.511, 4.031), oak, 0.214)
  timber(B, new THREE.BoxGeometry(2.385, 0.858, 0.812).translate(3.063, 0.589, 4.402), oak, 0.13, 0, true)
  B.box('plain', '#403731', 1.811, 1.009, 3.944, 4.301, 1.059, 4.852)
  for (const y of shelves) {
    timber(B, new THREE.BoxGeometry(6.147, 0.036, 0.428).translate(4.583, y, 2.026), oak)
    if (y === 2.374 || y === 1.746 || y === 1.118)
      B.box('luminaire', '#cfa574', 1.561, y - 0.027, 2.184, 7.604, y - 0.018, 2.224)
  }
  for (let i = 0; i < 4; i++)
    for (let j = 0; j < 3; j++) {
      const x = 3.15 + i * 2.288,
        v = 2.67 + j * 2.26
      B.tube('metal', '#76736a', x, 3.295, v, 0.079, 0.023, 0.074, 16)
      B.tube('luminaire', '#ffcb84', x, 3.286, v, 0.051, 0.012, 0.051, 16)
    }
  for (const x of [-8.822, -6.537, -4.253, -1.966, 0.328]) {
    B.tube('metal', iron, x, 2.694, 4.786, 0.006, 0.654)
    const shade = turned(
      [
        [0.222, 0],
        [0.219, 0.023],
        [0.142, 0.153],
        [0.061, 0.196],
        [0.048, 0.231],
        [0, 0.231],
      ],
      20,
    )
    B.put('metal', shade.translate(x, 2.472, 4.786), '#826a43')
    B.tube('luminaire', '#ffd291', x, 2.467, 4.786, 0.195, 0.016, 0.182, 20)
  }
}
