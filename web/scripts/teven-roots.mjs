// The shared root flare ends 62 cm below the origin in model space.
// A spreading buttress can still break out of a steep bank. Continue
// just the exposed edge to the actual grade, keeping the tree reusable.
import { BufferGeometry, Float32BufferAttribute, Matrix4, Mesh, MeshStandardMaterial, Vector3 } from 'three'

export function closeRoots(trees, forms, rims, height) {
  // Same one-metre cell centres and NW-SE triangle fan as the inner
  // ground mesh. Cache the handful of cells shared by neighbouring toes.
  const samples = new Map()
  function read(i, j) {
    const key = i + 1024 * j
    if (!samples.has(key)) samples.set(key, Math.fround(height(i + 0.5, j + 0.5)))
    return samples.get(key)
  }
  function grade(x, z) {
    const i = Math.floor(x - 0.5), j = Math.floor(z - 0.5)
    const u = x - 0.5 - i, v = z - 0.5 - j
    const corner = u > v ? read(i + 1, j) : read(i, j + 1)
    return read(i, j) * (1 - Math.max(u, v)) + read(i + 1, j + 1) * Math.min(u, v) + corner * Math.abs(u - v)
  }
  const points = []
  function edge(a, b) {
    // The grade is linear between each grid or diagonal crossing.
    // Check these too, since a long edge can bridge a hollow.
    let low = Math.min(grade(a.x, a.z), grade(b.x, b.z))
    function cross(s, t) {
      for (let k = Math.floor(Math.min(s, t)) + 1; k < Math.max(s, t); k++) {
        const f = (k - s) / (t - s)
        low = Math.min(low, grade(a.x + f * (b.x - a.x), a.z + f * (b.z - a.z)))
      }
    }
    cross(a.x - 0.5, b.x - 0.5)
    cross(a.z - 0.5, b.z - 0.5)
    cross(a.x - a.z, b.x - b.z)
    if (low > a.y - 0.003) return
    const floor = low - 0.055
    points.push(a.x, a.y, a.z, b.x, b.y, b.z, a.x, floor, a.z,
      a.x, floor, a.z, b.x, b.y, b.z, b.x, floor, b.z)
  }
  for (const [x, y, z, h, turn, w, , layer] of trees) {
    if (Math.max(Math.abs(x), Math.abs(z)) > 267) continue
    const { stock } = forms[layer]
    const { kind, form, height } = forms[stock ?? layer]
    const rim = rims.get(kind + '/' + form)
    if (!rim) continue
    const scale = Math.fround(Math.fround(h) / Math.fround(height))
    const width = Math.fround(w) * scale
    const at = new Matrix4().makeRotationY(Math.fround(turn)).scale(new Vector3(width, scale, width))
      .setPosition(Math.fround(x), Math.fround(y), Math.fround(z))
    const world = rim.map(p => p.clone().applyMatrix4(at))
    for (let i = 0; i < world.length; i++) edge(world[i], world[(i + 1) % world.length])
  }
  const g = new BufferGeometry().setAttribute('position', new Float32BufferAttribute(points, 3))
  return new Mesh(g, new MeshStandardMaterial({ name: 'buriedRoot', color: 0x221a12, roughness: 0.98 }))
}
