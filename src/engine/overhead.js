// A hanging conductor follows a catenary in the vertical plane of its
// supports. The measured sag is relative to the chord at half-span.
import * as THREE from 'three'
import { join } from './shared.js'
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js'

export function catenary(a, b, sag) {
  const d = b.clone().sub(a)
  const length = Math.hypot(d.x, d.z)
  if (!(sag > 0 && length > 0)) return (t) => a.clone().lerp(b, t)
  const offset = (k) => Math.asinh(d.y / (2 * k * Math.sinh((0.5 * length) / k)))
  let low = length / 64,
    high = (length * length) / (4 * sag) + length + (Math.abs(d.y) * length) / sag
  for (let i = 0; i < 38; i++) {
    const k = 0.5 * (low + high)
    const drop = 2 * k * Math.cosh(offset(k)) * Math.sinh((0.25 * length) / k) ** 2
    if (drop > sag) low = k
    else high = k
  }
  const k = (low + high) * 0.5
  const start = offset(k) - (0.5 * length) / k
  return (t) => {
    const p = a.clone().lerp(b, t)
    p.y = a.y + k * (Math.cosh(start + (length * t) / k) - Math.cosh(start))
    return p
  }
}

function pole(B, ground, x, z, top, yaw) {
  const y = ground.height(x, z)
  const iron = '#686961',
    wood = '#706151'
  B.at(x, top, z, yaw, () => {
    const L = top - y
    B.tube('wood', wood, 0, -L - 0.27, 0, 0.203, L + 0.33, 0.112, 16)
    B.tube('wood', '#504334', 0, -L - 0.09, 0, 0.209, 0.74, 0.194, 16)
    for (const [v, wide] of [
      [0, 0.88],
      [-1.12, 0.59],
    ]) {
      const level = v - 0.286
      B.box('wood', '#766856', -wide, level - 0.075, -0.199, wide, level + 0.055, -0.096)
      for (const sign of [-1, 1]) {
        B.beam('metal', iron, [0, level - 0.619, -0.149], [sign * wide * 0.83, level, -0.149], 0.04, 0.033)
      }
      B.tube('metal', iron, 0, level - 0.62, 0, 0.135, 0.043, 0.135, 16)
      for (const u of v === 0 ? [-0.304, 0.304] : [-0.346]) {
        B.tube('metal', iron, u, level - 0.105, -0.151, 0.023, 0.371)
        for (let i = 0; i < 4; i++)
          B.tube('metal', '#504638', u, v - 0.186 + i * 0.04, -0.151, 0.072, 0.036, 0.036)
        B.tube('metal', '#454034', u, v - 0.032, -0.151, 0.047, 0.054)
      }
    }
    B.box('metal', iron, -0.11, -1.427, -0.299, 0.11, -0.26, -0.24)
    for (const v of [-0.286, -0.9, -1.403]) {
      B.tube('metal', iron, 0, v - 0.02, 0, 0.139, 0.045)
      B.box('metal', '#4c4a45', -0.035, v - 0.037, -0.314, 0.035, v + 0.037, 0.15)
    }
  })
}

// Each span is a single mesh. Preserve sub-pixel coverage across the sky
// without forcing the wire to look a whole pixel thick on a remote ridge.
export function powerSpan(B, ground, { from, to, sag = 2, radius = 0.0076 }) {
  const A = new THREE.Vector3(...from),
    Z = new THREE.Vector3(...to)
  const f = Z.clone().sub(A).setY(0).normalize()
  const right = new THREE.Vector3(f.z, 0, -f.x)
  const yaw = Math.atan2(f.x, f.z)
  for (const pt of [A, Z]) pole(B, ground, pt.x, pt.z, pt.y, yaw)
  const wires = []
  const spans = []
  const point = catenary(A, Z, sag)
  const steps = Math.max(12, Math.ceil(A.distanceTo(Z) / 1.84))
  for (const [dx, dy] of [
    [-0.304, 0],
    [0.304, 0],
    [-0.346, -1.12],
  ]) {
    const shift = right.clone().multiplyScalar(dx).addScaledVector(f, -0.151)
    shift.y = dy
    const points = Array.from({ length: steps + 1 }, (_, i) => point(i / steps).add(shift))
    const path = new THREE.CatmullRomCurve3(points)
    spans.push(path.getSpacedPoints(steps))
    wires.push(new THREE.TubeGeometry(path, steps, radius, 8))
  }
  const geometry = mergeGeometries(wires)
  const material = join(
    new THREE.MeshStandardMaterial({ color: 0x373939, roughness: 0.68, metalness: 0.38 }),
    {
      uniforms: { uWireRadius: { value: radius } },
      vpars: 'uniform float uViewportHeight,uWireRadius; varying float vArea;',
      vertex: `
      float depth=-(modelViewMatrix*vec4(position,1.)).z;
      float radius=clamp(depth/(max(1.,uViewportHeight)*projectionMatrix[1][1]),uWireRadius,.12);
      vec3 transformed=position+normal*(radius-uWireRadius);
      vArea=uWireRadius/radius;
    `,
      fpars: 'varying float vArea;',
      clip: `
      if(vArea<1.&&coverageSample(gl_FragCoord.xy+vec2(35.,79.),uFrame)>vArea)discard;
    `,
    },
    'wire',
  )
  const mesh = new THREE.Mesh(geometry, material)
  mesh.userData.conductors = { radius, spans }
  mesh.name = 'Overhead wires'
  mesh.receiveShadow = true
  return mesh
}
