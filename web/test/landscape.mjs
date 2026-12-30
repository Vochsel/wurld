// CPU checks for the real-time landscape. No WebGL context needed.
import assert from 'node:assert/strict'
import { BufferGeometry, Float32BufferAttribute, Matrix4, Vector3 } from 'three'
import { dressHedge } from '../scripts/teven-hedge.mjs'
import { closeRoots } from '../scripts/teven-roots.mjs'
import { hillLight, shadowProfile, sunOptions } from '../src/explore/lighting.js'
import { standCapacity } from '../src/explore/forest.js'

for (const quality of ['smooth', 'auto', 'high']) {
  for (const maxTextureSize of [2048, 4096, 8192, 16384]) {
    const { sizes, place, reach } = sunOptions({ capabilities: { maxTextureSize } }, quality, false)
    for (const [i, radius] of [...reach, place].entries()) {
      const side = sizes[i]
      assert.ok(side * (i === 1 ? 2 : 1) <= maxTextureSize)
      const { bias, normalBias, penumbra } = shadowProfile(radius, side, 1099, i)
      const texel = 2 * radius / side
      // Optical width of the same projected 20 m tree across cascades.
      assert.ok(Math.abs(20 * penumbra * texel / 1099 - .12) < 1e-6)
      assert.ok(-bias * 1099 < 1.5 * texel && normalBias < texel && bias < 0)
    }
  }
}

// One 80 m ridge on a 10 m grid, then the same map seen with the light
// reversed. The illumination floor at 100 m is 80 - 100/2 = 30 m.
const n = 61
const height = new Float32Array(n * n)
const at = (x, z) => height[(30 + z) * n + 30 + x]
for (const [x, z] of [[1, 0], [0, 1], [-1, 0], [0, -1], [1, -1], [-1, -1], [1, 1], [-1, 1]]) {
  const sweep = hillLight(n, 610, (a, b) => x * a + z * b === 0 ? 80 : 0)
  sweep({ x, z, y: .5 }, height)
  assert.ok(height.every(Number.isFinite))
  assert.ok(Math.abs(at(-10 * x, -10 * z) - 30) < 1e-5)
  assert.ok(at(10 * x, 10 * z) < 0)
  sweep({ x: -x, z: -z, y: .5 }, height)
  assert.ok(at(-10 * x, -10 * z) < 0)
  assert.ok(Math.abs(at(10 * x, 10 * z) - 30) < 1e-5)
  sweep({ x: 0, z: 0, y: 1 }, height)
  assert.ok(height.every(v => v < 0))
}

const horizon = hillLight(n, 610, (x, z) => x === 0 ? 90 : 0)
for (const z of [-.52, .52, -.99, .99]) {
  horizon({ x: 1, z, y: .5 }, height)
  assert.ok(height.every(Number.isFinite))
  assert.ok(Math.abs(at(-12, 0) - 30) < .001)
}

// Neither the sign of a world coordinate nor a species boundary should
// leave the renderer with too few slots to draw a visible stand.
const trees = Array.from({ length: 1001 }, (_, i) =>
  [(i * 137 % 2101) - 1050, 0, (i * 197 % 1753) - 870, 0, 0, 0, 0, i % 4])
for (const radius of [72, 220, 480]) {
  const cap = standCapacity(trees, 5, radius)
  for (let i = 0; i < 100; i++) {
    const [x, , z] = trees[i]
    const count = new Uint32Array(5)
    for (const t of trees) if (Math.hypot(t[0] - x, t[2] - z) <= radius) count[t[7]]++
    assert.ok(count.every((total, k) => total <= cap[k]))
  }
}
// The long edge lies over a hollow even though both tips are buried.
const rim = [[-1.5, 0.5], [1.5, 0.5], [0, 1.5]].map(([x, z]) => new Vector3(x, -0.62, z))
const roots = height => closeRoots([[0, -0.05, 0, 1, 0, 1, 0, 1]],
  [{ kind: 'fig', form: 1, height: 1 }, { stock: 0 }], new Map([['fig/1', rim]]), height).geometry.attributes.position
assert.equal(roots(() => 0).count, 0)
const underside = roots((x, z) => x === 0.5 && z === 0.5 ? -1 : 0)
assert.ok(underside.count >= 6)
assert.ok(Math.abs(underside.getY(0) + 0.67) < 1e-6)
assert.ok(underside.getY(2) < -1.05)

// Clipped row, dry row, shade cloth and a green face below the grade.
// Use identical two-square-metre triangles and a fixed sequence of samples.
{
  const g = new BufferGeometry()
  const positions = [], colours = []
  for (const [x, pigment] of [[0, [.06, .14, .03]], [3, [.12, .09, .03]],
    [6, [.034, .03, .028]], [9, [.06, .14, .03]]]) {
    positions.push(x, 1, 0, x, 1, 2, x + 2, 1, 0)
    colours.push(...pigment, ...pigment, ...pigment)
  }
  g.setAttribute('position', new Float32BufferAttribute(positions, 3))
  g.setAttribute('color', new Float32BufferAttribute(colours, 3))
  g.computeVertexNormals()
  const tips = dressHedge({ geometry: g }, x => x > 8 ? 1 : 0, () => .5, () => .5)
  assert.equal(tips.count, 46 + 20)
  assert.ok(g.attributes.color.getY(0) < colours[1])
  const pose = new Matrix4()
  for (let i = 0; i < tips.count; i++) {
    tips.getMatrixAt(i, pose)
    const { x, y, z } = new Vector3().setFromMatrixPosition(pose)
    assert.equal(y, 1)
    assert.ok(x >= 0 && x < 6 && (x % 3) + z < 2 && z > 0)
    assert.ok(pose.determinant() > 0)
  }
  // Each blade emerges from inside the closed row and faces out.
  const { normal, position } = tips.geometry.attributes
  for (let i = 0; i < normal.count; i++) assert.ok(normal.getY(i) > 0)
  for (let i = 0; i < position.count; i += 5) {
    assert.ok(position.getY(i) < 0 && position.getY(i + 4) > 0)
  }
}

console.log('Landscape light, shadow extents, forest capacity, roots and hedges passed')
