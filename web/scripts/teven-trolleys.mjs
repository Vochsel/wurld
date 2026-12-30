// Import the course's two-wheel rental and three-wheel push trolleys.
// Import one detailed prototype per part. The Rust renderer controls
// view-dependent detail. The chassis and wheels share one support plane.
import { BufferGeometry, Color, Group, InstancedMesh, Matrix4, MeshStandardMaterial, Vector3 } from 'three'
import { wheelBase } from '../../legacy/src/engine/players/company.js'
import { trolley } from '../../legacy/src/engine/players/trolley.js'

// Match survey_grade's one-metre cell centres inside the detailed ring.
// hf_mesh fans each quad from the north-west corner to the south-east.
function turf(height, x, z) {
  const i = Math.floor(x - 0.5) + 0.5, j = Math.floor(z - 0.5) + 0.5
  const u = x - i, v = z - j
  const nw = Math.fround(height(i, j)), se = Math.fround(height(i + 1, j + 1))
  const outer = Math.fround(u > v ? height(i + 1, j) : height(i, j + 1))
  return nw * (1 - Math.max(u, v)) + se * Math.min(u, v) + outer * Math.abs(u - v)
}

// The shader's fourth finish component selects fixed colour, dyed
// canvas or contrasting piping. Keep bare metal and tyres undyed.
function trim(dye) {
  if (dye.g > 0.28) return new Color(0.025, 0.041, 0.065)
  return dye.g > dye.r * 1.7 ? new Color(0.46, 0.285, 0.116) : new Color(0.433, 0.06, 0.031)
}

// WSM1 has one material and one instance tint per prototype. Split
// indexed parts by finish and dye, sharing the original vertex arrays.
// The writer remaps only the vertices actually used by each part.
function addParts(root, source, copies) {
  if (!copies.length) return
  const { position, normal, color, finish } = source.attributes
  const parts = new Map()
  for (let i = 0; i < source.index.count; i += 3) {
    const a = source.index.getX(i)
    const roughness = finish.getX(a), metalness = finish.getY(a)
    const kind = finish.getZ(a), dye = finish.getW(a)
    const key = [roughness, metalness, kind, dye].join('/')
    if (!parts.has(key)) parts.set(key, { roughness, metalness, kind, dye, faces: [] })
    parts.get(key).faces.push(a, source.index.getX(i + 1), source.index.getX(i + 2))
  }
  for (const { roughness, metalness, kind, dye, faces } of parts.values()) {
    const part = new BufferGeometry().setIndex(faces)
    part.setAttribute('position', position).setAttribute('normal', normal).setAttribute('color', color)
    const material = new MeshStandardMaterial({ name: 'trolley', roughness, metalness, vertexColors: true })
    if (kind === 7) material.color.setRGB(0.79, 0.806, 0.91) // rental quilt
    const mesh = new InstancedMesh(part, material, copies.length)
    for (const [i, copy] of copies.entries()) {
      mesh.setMatrixAt(i, copy.matrix)
      if (dye) mesh.setColorAt(i, dye > 1.5 ? copy.trim : new Color().lerp(copy.colour, dye))
    }
    root.add(mesh)
  }
}

export function generateTrolleys({ trolleySites, ground }) {
  if (!trolleySites?.length) throw new Error('No parked trolleys in the Teven survey')
  const root = new Group()
  const models = trolley(geometry => geometry)
  const floor = (x, z) => turf(ground.height, x, z)
  const scale = new Vector3(1, 1, 1)
  for (const pull of [false, true]) {
    const { buggy, wheels } = models.level(0, pull)
    const bags = [], rollers = []
    for (const site of trolleySites) {
      if (site.pull !== pull) continue
      const { x, z, yaw } = site
      const { base, rotation } = wheelBase(x, z, yaw, floor)
      const matrix = new Matrix4().compose(new Vector3(x, base, z), rotation, scale)
      const colour = new Color(site.colour)
      bags.push({ matrix, colour, trim: trim(colour) })
      if (wheels) {
        for (const hub of models.offsets) {
          const local = new Matrix4().makeScale(hub.y, hub.y, hub.y).setPosition(hub)
          rollers.push({ matrix: local.premultiply(matrix) })
        }
      }
    }
    addParts(root, buggy, bags)
    if (wheels) addParts(root, wheels, rollers)
  }
  return root
}
