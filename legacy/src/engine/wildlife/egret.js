import * as THREE from 'three'
import { join, lerp, soft } from '../shared.js'

// A great egret in travelling posture. Metres, +Z along the bill. Four
// joints per wing let the wrist fold on the upstroke while the primaries
// lag behind it. The two birds can share the bind mesh and material.
const joints = [
  [0.029, 0.019, 0.047, 0.021], // shoulder
  [0.164, 0.023, 0.037, 0.067], // elbow
  [0.327, 0.032, 0.132, 0.074], // carpus
  [0.487, 0.016, 0.058, 0.098], // outer primaries
]
const tau = Math.PI * 2
const plumage = new THREE.Color('#f2f1e9')
const feet = new THREE.Color('#33352d')
const bill = new THREE.Color('#dfa128')
const pupil = new THREE.Color('#1a170f')

export function egretGeometry() {
  const xyz = [],
    colours = [],
    triangles = [],
    bones = [],
    weights = []
  function point(x, y, z, tint, value, wing = false) {
    xyz.push(x, y, z)
    colours.push(tint.r * value, tint.g * value, tint.b * value)
    let a = 0,
      b = 0,
      w = 0
    if (wing) {
      const side = x < 0 ? joints.length : 0
      for (const [i, [u, , , width]] of joints.entries()) {
        if (Math.abs(x) < u - width) break
        a = i ? i + side : 0
        b = 1 + i + side
        w = soft(u - width, u + width, Math.abs(x))
      }
    }
    bones.push(a, b, 0, 0)
    weights.push(1 - w, w, 0, 0)
  }
  // Join the most recent two rings or strips.
  function bridge(n, closed = true, reverse = false) {
    const start = xyz.length / 3 - 2 * n
    for (let j = 0; j < n - (closed ? 0 : 1); j++) {
      const a = start + j,
        b = start + ((j + 1) % n)
      if (reverse) triangles.push(a, a + n, b, b, a + n, b + n)
      else triangles.push(a, b, a + n, b, b + n, a + n)
    }
  }
  // Elliptical rings normal to a curved centreline. The neck doubles
  // back on itself below the head, leaving the bill nearly horizontal.
  function rounded(sections) {
    const samples = [sections[0]]
    for (let i = 1; i < sections.length; i++) {
      for (const t of [0.25, 0.75]) samples.push(sections[i].map((v, j) => lerp(sections[i - 1][j], v, t)))
    }
    return [...samples, sections.at(-1)]
  }
  function loft(sections, colour = plumage, sides = 12) {
    for (const [i, [x, y, z, width, height = width, shade = 1]] of sections.entries()) {
      const prev = sections[Math.max(0, i - 1)]
      const next = sections[Math.min(i + 1, sections.length - 1)]
      const angle = Math.atan2(next[1] - prev[1], next[2] - prev[2])
      for (let j = 0; j < sides; j++) {
        const a = (tau * j) / sides
        const v = height * Math.sin(a)
        point(
          x + width * Math.cos(a),
          y + v * Math.cos(angle),
          z - v * Math.sin(angle),
          colour,
          shade * (0.926 + 0.074 * Math.sin(a)),
        )
      }
      if (i) bridge(sides)
    }
  }
  loft([
    [0, 0.012, -0.181, 0.004],
    [0, 0.007, -0.141, 0.026, 0.024],
    [0, 0.005, -0.091, 0.044, 0.042],
    [0, 0, -0.016, 0.06, 0.057],
    [0, 0, 0.058, 0.057, 0.062],
    [0, -0.012, 0.094, 0.044, 0.046],
    [0, -0.022, 0.113, 0.019, 0.023],
    [0, -0.022, 0.12, 0.001],
  ])
  loft(
    rounded([
      [0, -0.012, 0.054, 0.039],
      [0, -0.035, 0.099, 0.035],
      [0, -0.036, 0.132, 0.031],
      [0, -0.025, 0.154, 0.024],
      [0, -0.005, 0.162, 0.019],
      [0, 0.014, 0.136, 0.017],
      [0, 0.034, 0.119, 0.017],
      [0, 0.051, 0.136, 0.018],
      [0, 0.062, 0.163, 0.022],
      [0, 0.062, 0.2, 0.016],
    ]),
  )
  loft([
    [0, 0.06, 0.126, 0.005],
    [0, 0.063, 0.158, 0.023, 0.024],
    [0, 0.063, 0.181, 0.024, 0.024],
    [0, 0.063, 0.206, 0.016],
    [0, 0.062, 0.222, 0.005],
  ])
  loft(
    [
      [0, 0.06, 0.184, 0.015, 0.012, 0.56],
      [0, 0.061, 0.215, 0.011, 0.012],
      [0, 0.061, 0.248, 0.009, 0.01],
      [0, 0.06, 0.289, 0.005, 0.006],
      [0, 0.058, 0.32, 0.002, 0.003, 0.82],
      [0, 0.055, 0.337, 0.0001, 0.0003, 0.19],
    ],
    bill,
    8,
  )

  for (const side of [-1, 1]) {
    const eye = (x, r, colour) =>
      loft(
        [
          [x * side, 0.067, 0.19 - r, 0.0001],
          [x * side, 0.067, 0.19, r],
          [x * side, 0.067, 0.19 + r, 0.0001],
        ],
        colour,
        8,
      )
    eye(0.021, 0.006, bill)
    eye(0.024, 0.0038, pupil)
    const x = side * 0.014
    loft(
      [
        [x, -0.021, -0.055, 0.015],
        [x, -0.028, -0.126, 0.008],
        [x, -0.033, -0.16, 0.004],
      ],
      plumage,
      8,
    )
    loft(
      [
        [x, -0.03, -0.128, 0.0058],
        [x, -0.044, -0.262, 0.0047],
        [x, -0.046, -0.272, 0.0075],
        [x, -0.047, -0.282, 0.0052],
        [x, -0.067, -0.469, 0.0048],
        [x, -0.07, -0.493, 0.0068],
      ],
      feet,
      7,
    )
    for (let j = -1; j <= 1; j++) {
      loft(
        [
          [x, -0.069, -0.486, 0.0049],
          [x + 0.007 * j, -0.077, -0.514, 0.0035],
          [x + 0.012 * j, -0.081, -0.568 + 0.014 * Math.abs(j), 0.0011],
        ],
        feet,
        5,
      )
    }
  }

  // Individual flight feathers with a cambered vane, narrow raised shaft
  // and a tapered end. Overlap the secondaries and separate the outer tips.
  function feather(side, x0, y0, z0, x1, y1, z1, halfWidth, finger = 0, wing = true) {
    const dx = x1 - x0,
      dz = z1 - z0,
      length = Math.hypot(dx, dz)
    const strip = [
      [0, 0.41],
      [0.34, 0.82],
      [0.69, 1 - 0.147 * finger],
      [0.88, 0.91 - 0.47 * finger],
      [0.975, 0.57 - 0.36 * finger],
      [1, 0.068],
    ]
    for (const [i, [u, radius]] of strip.entries()) {
      for (const edge of [-1, 0, 1]) {
        const w = halfWidth * edge * radius
        const x = x0 + dx * u - (dz * w) / length
        const z = z0 + dz * u + (dx * w) / length
        const y = y0 + (y1 - y0) * u + 0.009 * Math.sin(Math.PI * u) + w * 0.164 - Math.abs(w) * 0.145
        point(side * x, y, z, plumage, (0.72 + 0.245 * u) * (1 - 0.1 * Math.abs(edge) + 0.04 * edge), wing)
      }
      if (i) bridge(3, false, side < 0)
    }
  }
  for (let j = -4; j <= 4; j++) {
    const a = j / 4
    feather(1, a * 0.009, 0.007, -0.109, a * 0.048, -0.007, -0.239 + 0.013 * a * a, 0.012, 0, false)
  }
  for (const side of [1, -1]) {
    // The coverts form a continuous, rounded leading edge.
    const profiles = [
      [0.022, 0.017, 0.082, -0.113, 0.039],
      [0.079, 0.021, 0.083, -0.124, 0.031],
      [0.15, 0.023, 0.091, -0.121, 0.024],
      [0.215, 0.024, 0.112, -0.102, 0.02],
      [0.272, 0.029, 0.136, -0.081, 0.017],
      [0.331, 0.034, 0.149, -0.047, 0.016],
      [0.388, 0.029, 0.138, -0.039, 0.015],
      [0.444, 0.023, 0.123, -0.002, 0.01],
      [0.485, 0.019, 0.097, 0.046, 0.005],
      [0.507, 0.014, 0.076, 0.068, 0.002],
    ]
    for (const [i, [x, y, front, back, thickness]] of rounded(profiles).entries()) {
      for (let j = 0; j < 12; j++) {
        const a = (tau * j) / 12,
          u = (1 - Math.cos(a)) * 0.5
        point(
          side * x,
          y + Math.sin(a) * thickness - 0.022 * u * u,
          front + (back - front) * u,
          plumage,
          0.96 - 0.21 * u,
          true,
        )
      }
      if (i) bridge(12, true, side > 0)
    }
    for (let j = 0; j < 16; j++) {
      const k = j / 15
      feather(
        side,
        0.047 + k * 0.266,
        0.015 + 0.011 * k,
        0.008 + k * 0.073,
        0.049 + k * 0.329,
        -0.035 + 0.009 * k,
        -0.198 + 0.041 * k - 0.009 * Math.sin(Math.PI * k),
        0.018,
      )
    }
    const tips = [
      [0.405, -0.168],
      [0.449, -0.171],
      [0.493, -0.169],
      [0.538, -0.165],
      [0.583, -0.149],
      [0.626, -0.128],
      [0.669, -0.091],
      [0.696, -0.049],
      [0.7, -0.006],
      [0.658, 0.038],
    ]
    for (const [j, [x, z]] of tips.entries()) {
      const k = j / (tips.length - 1),
        finger = soft(0.48, 1, k)
      feather(
        side,
        0.313 + 0.143 * k,
        0.028 - 0.012 * k,
        0.06 + 0.038 * k,
        x,
        -0.028 + 0.027 * finger + 0.0015 * Math.sin(j * 2.81),
        z,
        0.028 - 0.005 * finger,
        finger,
      )
    }
  }
  const geometry = new THREE.BufferGeometry()
  geometry.setAttribute('position', new THREE.Float32BufferAttribute(xyz, 3))
  geometry.setAttribute('color', new THREE.Float32BufferAttribute(colours, 3))
  geometry.setAttribute('skinIndex', new THREE.Uint16BufferAttribute(bones, 4))
  geometry.setAttribute('skinWeight', new THREE.Float32BufferAttribute(weights, 4))
  geometry.setIndex(triangles)
  geometry.computeVertexNormals()
  return geometry
}

export function egretMaterial() {
  return join(
    new THREE.MeshStandardMaterial({
      vertexColors: true,
      roughness: 0.91,
      side: THREE.DoubleSide,
      defines: { STANDARD: '', MOVING: '' },
    }),
    {
      lights: `
    #if NUM_DIR_LIGHTS > 0
      // Overlapping feathers still transmit warm light where one vane
      // casts a shadow on another. Keep the sky and ridge attenuation.
      vec3 through=directionalLights[0].color;
      #if defined(USE_SHADOWMAP) && NUM_DIR_LIGHT_SHADOWS > 0
        through*=cloudShade(wPos)*hillShade(wPos);
      #endif
      float down=.038+.238*saturate(-dot(geometryNormal,directLight.direction));
      reflectedLight.directDiffuse+=mix(sunLight,through,.46)*RECIPROCAL_PI*down*diffuseColor.rgb*vec3(1.,.915,.814);
    #endif
  `,
    },
    'egret',
  )
}

export function egret(geometry, material, index) {
  const bird = new THREE.SkinnedMesh(geometry, material)
  const root = new THREE.Bone(),
    bones = [root]
  bird.add(root)
  for (const side of [1, -1]) {
    let last = root
    const at = new THREE.Vector3()
    for (const [x, y, z] of joints) {
      const bone = new THREE.Bone()
      bone.position.set(x * side, y, z).sub(at)
      at.set(x * side, y, z)
      last.add(bone)
      bones.push(bone)
      last = bone
    }
  }
  bird.bind(new THREE.Skeleton(bones))
  bird.boundingSphere = new THREE.Sphere(new THREE.Vector3(), 0.88)
  bird.castShadow = bird.receiveShadow = true
  bird.scale.setScalar(index ? 0.964 : 1)
  bird.name = 'Great egret'
  function flap(time) {
    const t = time + index * 2.307
    const beat = tau * ((index ? 2.038 : 1.935) * t + 0.047 * Math.sin(1.47 * t))
    const rise = Math.cos(beat),
      high = Math.sin(beat)
    const glide = soft(0.52, 0.953, Math.cos(0.816 * t + 0.27 * Math.sin(0.79 * t) + 2.61))
    const drive = 1 - 0.973 * glide
    root.position.y = -0.016 * high * drive
    root.rotation.x = (0.021 * rise + 0.009 * high) * drive
    for (const side of [1, -1]) {
      const i = side > 0 ? 1 : 1 + joints.length
      const fold = drive * soft(-0.1, 1, rise)
      // The arm lifts first. The wrist folds and sweeps aft to reduce
      // drag on the return stroke. The tips flex as the load reverses.
      const lift = 0.156 + (0.032 + 0.788 * high) * drive + 0.028 * side * Math.sin(2.81 * t)
      bones[i].rotation.set(-0.057 - 0.095 * rise * drive, side * 0.054 * fold, side * lift, 'ZXY')
      bones[i + 1].rotation.set(
        0.025,
        -0.126 * side * fold,
        side * (0.146 * Math.sin(beat - 1.07) * drive - 0.03),
        'ZYX',
      )
      bones[i + 2].rotation.set(
        -0.166 * rise * drive,
        0.228 * side * fold,
        side * (-0.205 * glide - 0.042 - (0.472 * rise + 0.151 * high) * drive - 0.213 * fold),
        'ZXY',
      )
      bones[i + 3].rotation.set(
        -0.052 * fold,
        side * 0.054 * fold,
        side * (-0.087 - 0.213 * Math.cos(beat - 0.662) * drive),
        'ZXY',
      )
    }
  }
  return { bird, flap }
}
