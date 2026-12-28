// Wraparound polarisers. Construct in millimetres about the midpoint of
// the two eyes, then fit to each actor in the same bind frame as the cap.
import * as THREE from 'three'
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import { join } from '../shared.js'

const point = (x, y, z) => new THREE.Vector3(x, y, z)
const bend = (u) => Math.sign(u) * Math.abs(u) ** 0.73
function spectacles() {
  const parts = []
  function piece(g, dye, lens = false) {
    g.deleteAttribute('uv')
    const p = g.attributes.position
    const colours = [],
      material = []
    const tint = new THREE.Color(dye)
    for (let i = 0; i < p.count; i++) {
      const fade = lens ? 1 - 0.017 * p.getY(i) : 1
      colours.push(tint.r * fade, tint.g * fade, tint.b * fade)
      material.push(lens ? 1 : 0)
    }
    g.setAttribute('color', new THREE.Float32BufferAttribute(colours, 3))
    g.setAttribute('coating', new THREE.Float32BufferAttribute(material, 1))
    parts.push(g)
  }
  const tube = (v, n, r, c, loop = false) =>
    piece(new THREE.TubeGeometry(new THREE.CatmullRomCurve3(v, loop), n, r, 6, loop), c)
  const resin = 0x171818
  tube([point(-14, 8, 23), point(-6, 12, 24.4), point(6, 12, 24.4), point(14, 8, 23)], 10, 2.35, resin)
  for (const s of [-1, 1]) {
    const at = (a, k = 1) => {
      const v = k * bend(Math.sin(a)),
        u = k * bend(Math.cos(a))
      const x = 36 + 28.8 * u + v * (1 - 3 * u)
      const y = 18.6 * v + 2.1 * u - 0.84 * u * u - 1.39
      return point(s * x, y, 24.6 - 0.0054 * x * x + 0.092 * y - 0.0028 * y * y)
    }
    const xyz = [],
      indices = [],
      rim = [],
      segments = 40,
      rings = 6
    xyz.push(...at(0, 0).toArray())
    for (let j = 1; j <= rings; j++)
      for (let i = 0; i < segments; i++) {
        const p = at((2 * Math.PI * i) / segments, j / rings)
        const a = xyz.length / 3,
          b = i === segments - 1 ? a - i : a + 1
        xyz.push(...p.toArray())
        if (j === rings) rim.push(p)
        if (j === 1) indices.push(0, a, b)
        else indices.push(a - segments, a, b, b, b - segments, a - segments)
      }
    const g = new THREE.BufferGeometry()
    g.setAttribute('position', new THREE.Float32BufferAttribute(xyz, 3))
    g.setIndex(s > 0 ? indices : indices.reverse())
    g.computeVertexNormals()
    piece(g, 0x233438, true)
    tube(rim, 64, 1.79, resin, true)
    tube([at(Math.PI), point(9 * s, -2, 19), point(12 * s, -9, 14.4)], 7, 1.81, 0x453f31)
    // The thick section by each hinge thins out over the ear.
    const arm = [
      [62, 9, 4],
      [66, 8, -1],
      [69, 7, -13],
      [72, 6, -27],
      [76, 6, -52],
      [78, 7, -75],
      [77, 3, -93],
      [74, -9, -112],
    ].map(([x, y, z]) => point(x * s, y, z))
    const stem = new THREE.TubeGeometry(new THREE.CatmullRomCurve3(arm), 23, 2.53, 8)
    const p = stem.attributes.position
    for (let i = 0; i < p.count; i++) {
      const u = THREE.MathUtils.smoothstep(p.getZ(i), -56, -15)
      p.setY(i, p.getY(i) + (p.getY(i) - 7) * 0.89 * u)
    }
    stem.computeVertexNormals()
    piece(stem, resin)
    piece(new THREE.BoxGeometry(1.4, 2.43, 12).rotateY(-s * 0.197).translate(s * 71.1, 7, -13), 0x99978a)
  }
  const shape = mergeGeometries(parts)
  for (const g of parts) g.dispose()
  return shape
}

export function sunglasses(scene, limit) {
  const material = join(
    new THREE.MeshStandardMaterial({
      vertexColors: true,
      side: THREE.DoubleSide,
      defines: { STANDARD: '', MOVING: '' },
      metalness: 0.097,
      roughness: 0.35,
    }),
    {
      vpars: 'attribute float coating;varying float vCoat;',
      vertex: 'vec3 transformed=position;vCoat=coating;',
      fpars: 'varying float vCoat;',
      rough: 'roughnessFactor=mix(roughnessFactor,.12,vCoat);',
      metal: 'metalnessFactor=mix(metalnessFactor,.48,vCoat);',
    },
    'polariser',
  )
  const shades = new THREE.InstancedMesh(spectacles(), material, limit)
  shades.castShadow = shades.receiveShadow = true
  shades.frustumCulled = false
  shades.name = 'Sunglasses'
  scene.add(shades)
  const local = new THREE.Matrix4()
  return {
    begin() {
      shades.count = 0
    },
    wear(p, m, head, lod) {
      if (!m.cap || lod > 1 || !p.look.shades || shades.count >= limit) return
      const [rx, rz, , centre, base] = m.cap
      local
        .makeScale((0.001 * rx) / 92, (0.001 * rx) / 92, (0.001 * rz) / 116)
        .setPosition(0, 0.001 * (base - 32), 0.001 * (centre + rz * 0.713))
        .premultiply(head)
      shades.setMatrixAt(shades.count++, local)
    },
    end() {
      shades.instanceMatrix.needsUpdate = true
    },
  }
}
