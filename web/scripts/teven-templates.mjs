// Run through forestPass alongside the placement survey. Shared twig
// geometry and each form are separate zlib streams, so a graph can load
// just one tree. The corresponding reader is plant/template.rs.
import { deflateSync } from 'node:zlib'
import { Matrix4, Vector3 } from 'three'
import { KINDS, grow } from '../../legacy/src/engine/plants/grow.js'
import { templates, twigGeometry } from '../../legacy/src/engine/plants/twig.js'

// The fan and bangalow carry a transparent leaf print over a curved
// three-column grid. Trace the blades in that grid's UV coordinates so
// they cast real slotted shadows without needing the browser's atlas.
function palmFronds(kind, g) {
  const fan = kind === 'fan'
  const rows = fan ? 3 : 10
  const { position, aux } = g.attributes
  const leaves = [], faces = []
  for (let i = 0; i < position.count; i++) {
    if (aux.getZ(i) !== 1) continue
    const point = (u, v) => {
      const y = Math.min(1, Math.max(0, v)) * (rows - 1)
      const j = Math.min(rows - 2, Math.floor(y))
      const at = (row) => {
        const k = i + row * 3 + 1
        return new Vector3().fromBufferAttribute(position, k)
          .lerp(new Vector3().fromBufferAttribute(position, k + Math.sign(u)), Math.min(1, Math.abs(u)))
      }
      return at(j).lerp(at(j + 1), y - j)
    }
    const blade = (x, y, u, v, width) => {
      const start = leaves.length
      for (const [t, w] of [[0, 0.35], [0.5, 1], [1, 0.04]]) {
        const a = x + (u - x) * t, b = y + (v - y) * t
        for (const sign of [-1, 1]) {
          const p = point(a + sign * (v - y) * width * w, b - sign * (u - x) * width * w * 0.5)
          const k = i + 1 + 3 * Math.round(Math.min(1, Math.max(0, b)) * (rows - 1))
          leaves.push({ p, k })
        }
      }
      for (const a of [start, start + 2]) faces.push(a, a + 1, a + 2, a + 2, a + 1, a + 3)
    }
    if (fan) {
      // The painted petiole connects the stalk to the middle of the fan.
      blade(0, 0, 0, 0.5, 0.072)
      for (let j = 0; j < 46; j++) {
        const angle = (j / 45 - 0.5) * 4.9
        blade(0, 0.48, 0.91 * Math.sin(angle), 0.48 + 0.46 * Math.cos(angle), 0.061)
      }
    } else {
      for (let j = 0; j < 62; j++) {
        const t = 0.04 + j * 0.0145
        const length = Math.pow(Math.sin(Math.min(1, 0.22 + j * 0.95 / 62) * Math.PI), 0.62)
        for (const side of [-1, 1]) blade(0, t, side * (0.048 + 0.82 * length), t + 0.068 * length, 0.024)
      }
      for (let j = 0; j < rows - 1; j++) blade(0, j / (rows - 1), 0, (j + 1) / (rows - 1), 0.2)
    }
    i += rows * 3 - 1
  }
  return { leaves, faces }
}

function short(buffer, offset, x) {
  if (!Number.isFinite(x)) throw new Error('Invalid tree coordinate')
  buffer.writeInt16LE(Math.round(x), offset)
}
const colour = (x) => Math.round(255 * Math.sqrt(Math.min(1, Math.max(0, x))))

function encode(g, kind, flower = false) {
  const { position, normal, aux, tissue, tint, color } = g.attributes
  const pigments = tint ?? color
  const shoots = g.userData.sprigs ?? []
  const palm = kind === 'fan' || kind === 'bangalow'
  const { leaves, faces } = palm ? palmFronds(kind, g) : { leaves: [], faces: [] }
  // Drop only the four corners of a billboard. Each one has a matching
  // full 3D shoot or a frond surface above. Retain every other triangle.
  const remap = new Int32Array(position.count)
  let count = 0
  for (let i = 0; i < position.count; i++) remap[i] = aux?.getZ(i) === 1 ? -1 : count++
  if (!palm && !flower && position.count - count !== 4 * shoots.length) throw new Error('Missing shoot geometry')
  const index = g.index.array
  let n = 0
  for (const i of index) if (remap[i] >= 0) n++
  const vertices = count + leaves.length
  const indices = n + faces.length
  const data = Buffer.alloc(12 + 13 * vertices + 4 * indices + 23 * shoots.length)
  data.writeUInt32LE(vertices)
  data.writeUInt32LE(indices, 4)
  data.writeUInt32LE(shoots.length, 8)
  // Positions in mm, or 1/16384 of a shoot. Store like quantities
  // together and delta-code the triangle stream before compression.
  const unit = kind === 'sprig' ? 16384 : 1000
  function vertex(j, i, p) {
    const type = flower ? 2 : tissue ? (tissue.getZ(i) > 0 ? 1 : 3) : aux.getZ(i) >= 2 ? 2 : aux.getZ(i) > 0 ? 1 : 0
    const flex = flower ? 0.94 : tissue ? tissue.getY(i) : aux.getX(i)
    for (let a = 0; a < 3; a++) {
      const component = p ? p.getComponent(a) : position.array[i * 3 + a]
      short(data, 12 + j * 6 + a * 2, component * unit)
      data.writeInt8(Math.round(normal.array[i * 3 + a] * 127), 12 + 6 * vertices + j * 3 + a)
      const pigment = pigments.array[i * 3 + a] * (palm && p ? [0.34, 0.53, 0.35][a] : 1)
      data[12 + 9 * vertices + j * 3 + a] = colour(pigment)
    }
    data[12 + 12 * vertices + j] = (type << 6) | Math.round(31.5 * Math.min(2, Math.max(0, flex)))
  }
  for (let i = 0; i < remap.length; i++) if (remap[i] >= 0) vertex(remap[i], i)
  for (let i = 0; i < leaves.length; i++) vertex(i + count, leaves[i].k, leaves[i].p)
  let at = 12 + 13 * vertices, prev = 0
  function emit(i) {
    data.writeInt32LE(i - prev, at)
    prev = i
    at += 4
  }
  for (const i of index) if (remap[i] >= 0) emit(remap[i])
  for (const i of faces) emit(count + i)
  for (const { root, axes, code, tone, aux } of shoots) {
    data[at++] = code
    // X and Y store width and length. Z is the oriented normal, as
    // long as Y. The instance stays in the tree's own coordinate system.
    for (const v of [root, axes[0], axes[1]]) {
      for (const f of v.toArray()) {
        short(data, at, f * (v === root ? 1000 : 8192))
        at += 2
      }
    }
    for (const f of tone.toArray()) data[at++] = colour(f)
    data[at++] = Math.round(255 * aux[1])
  }
  if (at !== data.length || indices % 3 !== 0) throw new Error('Invalid template dimensions')
  return deflateSync(data, { level: 9 })
}

// A raceme is one instanced shoot. Use the middle version with the full
// corollas, anthers and stalks, but just the ribs of the companion leaves.
// The GPU already thins an instanced shoot according to its projected size.
function flowering({ kind, form, bloom }, add) {
  const code = 4
  if (templates.includes(code)) throw new Error('Flower shoot slot reused')
  const heads = bloom.children.find(c => c.isLOD).levels.find(l => l.distance === 24)?.object
  if (!heads?.count || !heads.instanceColor) throw new Error('Missing instanced flower heads')
  const stems = bloom.geometry
  if (stems.index.count !== 12 * heads.count) throw new Error('Flower stems do not match heads')
  const transform = new Matrix4()
  // Undo the WTR1 leaf reflectance multiplier. These linear tints already
  // include exposure, and petals transmit 17% rather than the leaf's 31%.
  const filter = new Vector3(2.86, 2.51, 8.37).multiplyScalar(0.83 / 0.69)
  stems.userData.sprigs = Array.from({ length: heads.count }, (_, i) => {
    heads.getMatrixAt(i, transform)
    const root = new Vector3().setFromMatrixPosition(transform)
    const axes = [0, 1].map(j => new Vector3().setFromMatrixColumn(transform, j))
    const tone = new Vector3().fromBufferAttribute(heads.instanceColor, i).divide(filter)
    return { root, axes, code, tone, aux: [0, 1] }
  })
  add('sprig/' + code, heads.geometry, true)
  add(kind + '/' + form, stems, true)
}

export function generateTemplates(forms = [], rims = new Map()) {
  const parts = [Buffer.from('WTR1')]
  function add(key, g, flower = false) {
    const data = encode(g, key.split('/')[0], flower)
    const header = Buffer.alloc(5 + key.length)
    header[0] = key.length
    header.write(key, 1)
    header.writeUInt32LE(data.length, key.length + 1)
    parts.push(header, data)
    g.dispose()
  }
  for (const code of templates) add('sprig/' + code, twigGeometry(code))
  for (const kind of KINDS) for (const form of [1, 2]) {
    const key = kind + '/' + form, tree = grow(kind, form)
    if (tree.userData.slice) {
      // The builder's lowest ring, quantised exactly like WTR1 positions.
      const mm = value => Math.round(Math.fround(value) * 1000) / 1000
      const rim = tree.userData.slice(-1).map(p => p.set(mm(p.x), mm(p.y), mm(p.z)))
      rims.set(key, rim)
    }
    add(key, tree)
  }
  for (const form of forms) if (form.bloom) flowering(form, add)
  return Buffer.concat(parts)
}
