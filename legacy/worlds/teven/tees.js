// Teven's white markers are shallow domes with a dark centre. Use
// the same profile for the black tees, whose finish is estimated.
// The low plates beside the tees are visible in the flights, most clearly
// on the ninth. Their finish and the plain cast numerals are estimates.
import * as THREE from 'three'

const numbers = [
  [
    [-0.63, 0.61],
    [0, 1],
    [0, -1],
  ],
  [
    [-0.63, 0.55],
    [-0.49, 0.86],
    [0, 1],
    [0.48, 0.84],
    [0.6, 0.43],
    [0.42, 0.03],
    [-0.5, -0.8],
    [-0.59, -1],
    [0.64, -1],
  ],
  [
    [-0.61, 0.72],
    [-0.32, 0.95],
    [0.11, 1],
    [0.52, 0.81],
    [0.53, 0.41],
    [0.27, 0.1],
    [-0.13, 0.05],
    [0.34, -0.03],
    [0.6, -0.4],
    [0.47, -0.83],
    [0, -1],
    [-0.43, -0.89],
    [-0.65, -0.66],
  ],
  [
    [0.31, -1],
    [0.31, 1],
    [-0.71, -0.4],
    [0.68, -0.4],
  ],
  [
    [0.54, 1],
    [-0.44, 1],
    [-0.54, 0.13],
    [0.06, 0.28],
    [0.5, 0.1],
    [0.62, -0.38],
    [0.4, -0.84],
    [-0.04, -1],
    [-0.43, -0.89],
    [-0.62, -0.65],
  ],
  [
    [0.48, 0.91],
    [0.13, 1],
    [-0.32, 0.8],
    [-0.6, 0.2],
    [-0.59, -0.47],
    [-0.35, -0.88],
    [0.09, -1],
    [0.5, -0.81],
    [0.63, -0.37],
    [0.44, 0.06],
    [0, 0.19],
    [-0.38, 0.08],
    [-0.59, -0.21],
  ],
  [
    [-0.63, 1],
    [0.63, 1],
    [-0.32, -1],
  ],
  [
    [0, 0.068],
    [-0.41, 0.25],
    [-0.55, 0.61],
    [-0.36, 0.91],
    [0, 1],
    [0.36, 0.91],
    [0.55, 0.61],
    [0.41, 0.25],
    [0, 0.068],
    [-0.45, -0.12],
    [-0.62, -0.48],
    [-0.45, -0.86],
    [0, -1],
    [0.45, -0.86],
    [0.62, -0.48],
    [0.45, -0.12],
    [0, 0.068],
  ],
]
numbers.push(numbers[5].map(([x, y]) => [-x, -y]))

function plate(put, n) {
  put('plain', 0x342f29, [
    [0.179, -0.019],
    [0.179, 0.008],
    [0.175, 0.013],
    [0, 0.013],
  ])
  put('metal', 0x81755c, [
    [0.17, 0.0125],
    [0.169, 0.015],
    [0.162, 0.015],
    [0.161, 0.0125],
  ])
  put('metal', 0x796e53, [
    [0.151, 0.0125],
    [0.15, 0.014],
    [0.148, 0.014],
    [0.147, 0.0125],
  ])
  const points = numbers[n - 1].map(([x, y]) => new THREE.Vector3(x * 0.059, 0.014, -y * 0.059))
  const line = new THREE.CatmullRomCurve3(points, false, 'catmullrom', [1, 4, 7].includes(n) ? 0 : 0.48)
  const brass = 0xb19f7d
  put('metal', brass, new THREE.TubeGeometry(line, (points.length - 1) * 3, 0.0057, 7))
  if (n !== 8)
    for (const p of [points[0], points.at(-1)])
      put('metal', brass, new THREE.SphereGeometry(0.0057, 7, 5).translate(p.x, p.y, p.z))
  for (const sign of [-1, 1]) {
    put(
      'metal',
      0x938773,
      new THREE.CylinderGeometry(0.006, 0.0075, 0.004, 10).translate(sign * 0.121, 0.014, 0),
    )
  }
}

function marker(put, colour) {
  put('plain', colour, [
    [0.078, -0.006],
    [0.078, 0.009],
    [0.076, 0.013],
    [0.07, 0.021],
    [0.059, 0.031],
    [0.047, 0.038],
    [0.042, 0.039],
    [0.04, 0.038],
    [0.039, 0.034],
  ])
  put('metal', 0x766f5e, [
    [0.04, 0.034],
    [0.039, 0.039],
    [0.036, 0.04],
    [0.033, 0.038],
  ])
  put('plain', 0x383631, [
    [0.035, 0.037],
    [0.034, 0.039],
    [0, 0.039],
  ])
  put('metal', 0xb2a382, [
    [0.026, 0.038],
    [0.025, 0.04],
    [0.023, 0.04],
    [0.022, 0.038],
  ])
}

function seat(B, height, [tx, tz], [dx, dz], across) {
  const x = tx - dz * across,
    z = tz + dx * across
  const normal = new THREE.Vector3(
    height(x - 0.08, z) - height(x + 0.08, z),
    0.16,
    height(x, z - 0.08) - height(x, z + 0.08),
  ).normalize()
  const right = new THREE.Vector3(dx, 0, dz).cross(normal).normalize()
  const back = new THREE.Vector3().crossVectors(right, normal)
  const basis = new THREE.Matrix4().makeBasis(right, normal, back).setPosition(x, height(x, z), z)
  return (surface, colour, part) => {
    const g = part.isBufferGeometry
      ? part
      : new THREE.LatheGeometry(
          part.map((p) => new THREE.Vector2(...p)),
          32,
        )
    if (surface === 'plain') {
      // Allow the enamel to pick up earth along the outside edge.
      const p = g.attributes.position,
        tint = new THREE.BufferAttribute(new Float32Array(p.count * 3), 3)
      for (let i = 0; i < p.count; i++) {
        const age = Math.max(0, 1 - Math.max(0, p.getY(i)) / 0.024)
        const soil = age * (0.42 + 0.14 * Math.sin(x * 14 + p.getZ(i) * 156 + p.getX(i) * 62))
        tint.setXYZ(i, 1 - soil * 0.87, 1 - soil, 1 - soil * 1.18)
      }
      g.setAttribute('color', tint)
    }
    B.put(surface, g, colour, basis)
  }
}

export function tees(B, { height, dist }, holes) {
  for (const { tee, white, dir, n } of holes.slice(0, 9)) {
    // The fixed plate stays just outside the mapped tee. Both courses
    // play to the same pin, often from slightly different bearings.
    const fixed = [tee[0] + 1.2 * dir[0], tee[1] + 1.2 * dir[1]]
    plate(seat(B, height, fixed, dir, 3.11), n)
    for (const sign of [-1, 1]) {
      // The line of play is off centre on some pads, particularly the
      // second. Bring each black marker just inside the cut independently.
      let span = 2.3
      while (
        span > 0.56 &&
        dist.tee(fixed[0] - sign * span * dir[1], fixed[1] + sign * span * dir[0]) > -0.27
      )
        span -= 0.05
      marker(seat(B, height, fixed, dir, sign * span), white ? 0x212222 : 0xeae9e3)
      if (white) marker(seat(B, height, white.tee, white.dir, sign * white.span), 0xeae9e3)
    }
  }
}
