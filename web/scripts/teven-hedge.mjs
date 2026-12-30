// WSM1 keeps the shape of each planted row, but cannot carry the Three.js
// hedge shader. Retain the closed surface under the leaves. That surface
// carries the shaded colour even when the leaves are too small to draw.
import {
  BufferGeometry, Color, Float32BufferAttribute, InstancedMesh, Matrix4,
  MeshStandardMaterial, Quaternion, Vector3,
} from 'three'

const up = new Vector3(0, 1, 0)

// A single shoot, with six spreading leaves and two younger leaves above.
// The crease down a midrib lets the two halves pick up different sky light.
function shoot() {
  const positions = [], colours = [], indices = []
  const add = (x, y, z, shade) => {
    positions.push(x, y, z)
    colours.push(shade, shade, shade)
  }
  for (let i = 0; i < 8; i++) {
    const k = positions.length / 3
    const a = i * 2.4, x = Math.cos(a), z = Math.sin(a)
    const length = .149 - .008 * i, half = .041 - .0017 * i
    const base = .002 * i - .019, end = .034 + .011 * i
    add(0, base, 0, .39)
    add(x * length * .48 + z * half, end * .79, z * length * .48 - x * half, .92)
    add(x * length * .48, end * .79 + .012, z * length * .48, 1)
    add(x * length * .48 - z * half, end * .79, z * length * .48 + x * half, .85)
    add(x * length, end, z * length, 1.21)
    for (const [u, v] of [[1, 2], [2, 3]]) {
      indices.push(k, k + v, k + u, k + u, k + v, k + 4)
    }
  }
  const g = new BufferGeometry()
  g.setAttribute('position', new Float32BufferAttribute(positions, 3))
  g.setAttribute('color', new Float32BufferAttribute(colours, 3))
  g.setIndex(indices)
  g.computeVertexNormals()
  return g
}

// The builder batches all the planted rows as unindexed triangles in
// survey coordinates. The nursery shade cloth uses the very same material.
// Distinguish it from the clipped hedges and the yellowing field rows by dye.
export function dressHedge(mesh, height, rand, vnoise) {
  const g = mesh.geometry
  if (g.index) throw Error('Expected unindexed hedge triangles')
  const { position, normal, color } = g.attributes
  const backing = color.clone()
  const matrices = [], tints = []
  const p = new Vector3(), a = new Vector3(), b = new Vector3(), c = new Vector3()
  const ab = new Vector3(), ac = new Vector3(), face = new Vector3()
  const rotation = new Quaternion(), twist = new Quaternion(), scale = new Vector3()
  const dye = new Color()
  for (let i = 0; i < position.count; i += 3) {
    dye.fromBufferAttribute(color, i)
    const growing = dye.g > 1.5 * dye.b
    const density = dye.g > dye.r ? 23 : 10
    for (let j = i; j < i + 3; j++) {
      p.fromBufferAttribute(position, j)
      // The same survey coordinate gets the same pigment on either side
      // of a triangle boundary. The outside of a clipped row is darker.
      const sun = Math.max(0, normal.getY(j))
      const bud = vnoise(p.x * 3.7 + p.y * 5.1, p.z * 4.6 + p.y * 3.1)
      const patch = vnoise(p.x * .87, p.z * .87 - p.y * .56)
      const gain = growing ? (.23 + .29 * sun) * (.5 + bud + .52 * patch) : .67 + .46 * bud
      backing.setXYZ(j, dye.r * gain, dye.g * gain, dye.b * gain)
    }
    if (!growing) continue
    a.fromBufferAttribute(position, i)
    b.fromBufferAttribute(position, i + 1)
    c.fromBufferAttribute(position, i + 2)
    face.crossVectors(ab.subVectors(b, a), ac.subVectors(c, a))
    const area = .5 * face.length()
    face.normalize()
    if (face.y < -.45) continue
    // Stochastic rounding by area gives a uniform density on both the
    // narrow top strips and taller, more widely spaced side triangles.
    const count = Math.floor(area * density + rand())
    rotation.setFromUnitVectors(up, face)
    for (let k = 0; k < count; k++) {
      const s = Math.sqrt(rand()), v = s * rand()
      p.copy(a).addScaledVector(ab, s - v).addScaledVector(ac, v)
      if (p.y < height(p.x, p.z) + .06) continue
      const size = .73 + .58 * rand()
      scale.set(size, size * (.75 + .56 * rand()), size)
      twist.setFromAxisAngle(up, 2 * Math.PI * rand()).premultiply(rotation)
      // The longest leaf is 15 cm. Quantising just the basis to 1/512
      // moves a tip by less than half a millimetre and saves nearly a
      // megabyte in WSM1. Keep its surface contact at survey precision.
      const basis = new Matrix4().compose(p, twist, scale)
      for (let j = 0; j < 12; j++) basis.elements[j] = Math.round(basis.elements[j] * 512) / 512
      matrices.push(basis)
      const warmth = rand() - .5
      const value = (.46 + .61 * rand()) * (.86 + .27 * Math.max(0, face.y))
      tints.push(new Color(dye.r * (1 + .35 * warmth), dye.g, dye.b * (1 - .39 * warmth)).multiplyScalar(value))
    }
  }
  g.setAttribute('color', backing)
  const material = new MeshStandardMaterial({ name: 'hedgeTips', vertexColors: true, roughness: .92 })
  material.userData.subsurface = .12
  const tips = new InstancedMesh(shoot(), material, matrices.length)
  for (let i = 0; i < matrices.length; i++) {
    tips.setMatrixAt(i, matrices[i])
    tips.setColorAt(i, tints[i])
  }
  return tips
}
