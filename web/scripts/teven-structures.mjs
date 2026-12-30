// WSM1. All numbers little-endian. One independently compressed stream
// per scene layer so the viewer can load an isolated structure or bank.
import { deflateSync } from 'node:zlib'
import { BufferGeometry, Color, Matrix3, Matrix4, MeshStandardMaterial, Vector3 } from 'three'

const VERTEX = 22, INSTANCE = 52
const clamp = x => Math.min(1, Math.max(0, x))
const pigment = x => Math.round(255 * Math.sqrt(clamp(finite(x))))

function finite(value) {
  if (!Number.isFinite(value)) throw new Error('Non-finite structure attribute')
  return value
}

function label(text) {
  const bytes = Buffer.from(text)
  if (!bytes.length || bytes.length > 255) throw new Error('Invalid structure name ' + text)
  return Buffer.concat([Buffer.from([bytes.length]), bytes])
}

function count(n) {
  const bytes = Buffer.alloc(4)
  bytes.writeUInt32LE(n)
  return bytes
}

function placements(mesh, colours = mesh.instanceColor) {
  const n = mesh.isInstancedMesh ? mesh.count : 0
  const bytes = Buffer.alloc(n * INSTANCE)
  const gain = new Color(1, 1, 1)
  if (!n) return { bytes, gain }
  const matrix = new Matrix4()
  const tint = new Color()
  // Some planted beds use tints brighter than white on dark blades.
  // Transfer their common gain into the prototype before quantisation.
  if (colours) {
    for (let i = 0; i < n; i++) {
      tint.fromBufferAttribute(colours, i)
      gain.r = Math.max(gain.r, tint.r)
      gain.g = Math.max(gain.g, tint.g)
      gain.b = Math.max(gain.b, tint.b)
    }
  }
  for (let i = 0; i < n; i++) {
    let off = i * INSTANCE
    mesh.getMatrixAt(i, matrix)
    matrix.premultiply(mesh.matrixWorld)
    for (const x of [0, 4, 8, 12]) {
      for (let j = 0; j < 3; j++) off = bytes.writeFloatLE(finite(matrix.elements[x + j]), off)
    }
    if (colours) tint.fromBufferAttribute(colours, i)
    bytes[off] = pigment(tint.r / gain.r)
    bytes[off + 1] = pigment(tint.g / gain.g)
    bytes[off + 2] = pigment(tint.b / gain.b)
  }
  return { bytes, gain }
}

// The car shader assigns finishes by face slot, with per-car paint on
// the bodywork alone. Convert those slots to ordinary instanced parts.
// Driver and passenger slots above 9 are masked for parked vehicles.
const vehicleFinishes = [
  ['paint', 0.197, 0.26, 1, 1, 1],
  ['glass', 0.12, 0, 0.075, 0.10, 0.115],
  ['tyre', 0.95, 0.05, 0.03, 0.03, 0.03],
  ['headlamp', 0.30, 0.05, 0.90, 0.90, 0.84],
  ['taillight', 0.30, 0.05, 0.55, 0.03, 0.03],
  ['trim', 0.24, 0.78, 0.17, 0.175, 0.18],
  ['enamel', 0.30, 0.05, 0.93, 0.92, 0.87],
  ['rim', 0.24, 0.78, 0.38, 0.39, 0.41],
  ['seal', 0.44, 0.05, 0.012, 0.014, 0.016],
  ['cabin', 0.71, 0.05, 0.067, 0.052, 0.041],
]

function* vehicleParts(mesh) {
  const { slot, paint, position, normal } = mesh.geometry.attributes
  const groups = vehicleFinishes.map(() => [])
  for (let i = 0; i < position.count; i += 3) groups[slot.getX(i)]?.push(i, i + 1, i + 2)
  const unpainted = placements(mesh)
  for (const [i, indices] of groups.entries()) {
    if (!indices.length) continue
    const [name, roughness, metalness, r, g, b] = vehicleFinishes[i]
    const material = new MeshStandardMaterial({ name, roughness, metalness, color: new Color(r, g, b) })
    const part = new BufferGeometry().setAttribute('position', position).setAttribute('normal', normal)
    part.setIndex(indices)
    yield encode(mesh, material, part, 0, indices.length, i === 0 ? placements(mesh, paint) : unpainted)
  }
}

function encode(mesh, material, geometry, start, end, instances) {
  const name = material.name || mesh.name || material.type
  const plant = material.defines?.W_LEAF !== undefined || ['rush', 'sedge', 'vine'].includes(name)
  const scatter = material.userData.subsurface ?? (plant ? 0.38 : 0)
  const { position, normal, color, flex } = geometry.attributes
  const base = instances.gain.clone()
  if (material.color) base.multiply(material.color)
  const p = new Vector3(), n = new Vector3(), c = new Color()
  const normalMatrix = new Matrix3().getNormalMatrix(mesh.matrixWorld)
  const mirrored = !mesh.isInstancedMesh && mesh.matrixWorld.determinant() < 0
  const vertices = Buffer.allocUnsafe(Math.min(end - start, position.count) * VERTEX)
  const indices = Buffer.allocUnsafe((end - start) * 4)
  // The builders return non-indexed triangle soup. Weld only identical
  // packed vertices, preserving hard normals, colour seams and flex.
  const packed = new Map()
  const remap = geometry.index && new Uint32Array(position.count)
  let size = 0
  function vertex(i) {
    if (remap?.[i]) return remap[i] - 1
    p.fromBufferAttribute(position, i)
    n.fromBufferAttribute(normal, i)
    const bend = flex ? flex.getX(i) : plant ? Math.pow(clamp(p.y), 2) : 0
    if (mesh.isInstancedMesh) n.normalize()
    else {
      p.applyMatrix4(mesh.matrixWorld)
      n.applyNormalMatrix(normalMatrix)
    }
    if (!n.lengthSq()) n.set(0, 1, 0)
    c.copy(base)
    if (color) c.fromBufferAttribute(color, i).multiply(base)
    const offset = size * VERTEX
    vertices.writeFloatLE(finite(p.x), offset)
    vertices.writeFloatLE(finite(p.y), offset + 4)
    vertices.writeFloatLE(finite(p.z), offset + 8)
    vertices.writeInt16LE(Math.round(32767 * finite(n.x)), offset + 12)
    vertices.writeInt16LE(Math.round(32767 * finite(n.y)), offset + 14)
    vertices.writeInt16LE(Math.round(32767 * finite(n.z)), offset + 16)
    vertices[offset + 18] = pigment(c.r)
    vertices[offset + 19] = pigment(c.g)
    vertices[offset + 20] = pigment(c.b)
    vertices[offset + 21] = Math.round(255 * clamp(finite(bend)))
    const key = vertices.toString('latin1', offset, offset + VERTEX)
    let index = packed.get(key)
    if (index === undefined) {
      index = size++
      packed.set(key, index)
    }
    if (remap) remap[i] = index + 1
    return index
  }
  for (let i = start; i < end; i++) {
    const k = i - start
    const dst = mirrored && k % 3 ? k + (k % 3 === 1 ? 1 : -1) : k
    indices.writeUInt32LE(vertex(geometry.index ? geometry.index.getX(i) : i), dst * 4)
  }
  const header = Buffer.alloc(24)
  header.writeFloatLE(finite(material.roughness ?? 1), 0)
  header.writeFloatLE(finite(material.metalness ?? 0), 4)
  header.writeFloatLE(finite(scatter), 8)
  header.writeUInt32LE(size, 12)
  header.writeUInt32LE((end - start) / 3, 16)
  header.writeUInt32LE(instances.bytes.length / INSTANCE, 20)
  return [label(name), header, vertices.subarray(0, size * VERTEX), indices, instances.bytes]
}

function layer(objects) {
  const parts = []
  let total = 0
  function add(mesh) {
    if (!mesh.isMesh || (mesh.isInstancedMesh && mesh.count === 0)) return
    let g = mesh.geometry
    if (mesh.isInstancedMesh && g.attributes.paint && g.attributes.slot) {
      for (const buffers of vehicleParts(mesh)) {
        parts.push(...buffers)
        total++
      }
      return
    }
    if (!g.attributes.normal) {
      g = g.clone()
      g.computeVertexNormals()
    }
    const instances = placements(mesh)
    const limit = g.index?.count ?? g.attributes.position.count
    const multi = Array.isArray(mesh.material)
    const groups = multi ? g.groups : [{ start: 0, count: limit }]
    for (const group of groups) {
      const material = multi ? mesh.material[group.materialIndex] : mesh.material
      const start = Math.max(group.start, g.drawRange.start)
      const end = Math.min(limit, group.start + group.count, g.drawRange.start + g.drawRange.count)
      if (start >= end || !material?.visible) continue
      if ((end - start) % 3) throw new Error('Incomplete structure triangle in ' + mesh.name)
      parts.push(...encode(mesh, material, g, start, end, instances))
      total++
    }
  }
  for (const root of Array.isArray(objects) ? objects : [objects]) {
    root.updateWorldMatrix(true, true)
    root.traverseVisible(add)
  }
  return deflateSync(Buffer.concat([count(total), ...parts]))
}

export function generateStructures(layers) {
  const output = [Buffer.from('WSM1')]
  for (const [name, roots] of Object.entries(layers)) {
    const data = layer(roots)
    output.push(label(name), count(data.length), data)
  }
  return Buffer.concat(output)
}
