// A strip around each mapped channel. The hydraulic texture stores signed
// velocity, depth above the bed or stone, and a wake strength. It is separate
// from the camera-relative wave texture, which stores the dynamic state.
import * as THREE from 'three'
import { driftPaths } from './drift.js'
import { flowFields } from './flow.js'

export function surfaceGeometry(ground, size, seed) {
  const fields = flowFields(ground, Math.min(size, 8192))
  const samples = [],
    parts = []
  const width = fields.reduce((sum, f) => sum + f.width + 2, 2)
  const height = fields.reduce((n, f) => Math.max(n, f.length), 2)
  const data = new Float32Array(width * height * 4)
  let origin = 2
  function add(P, T, I) {
    const g = new THREE.BufferGeometry()
    g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3))
    g.setAttribute('uv', new THREE.Float32BufferAttribute(T, 2))
    g.setIndex(I)
    g.computeBoundingSphere()
    g.boundingSphere.radius += 0.068
    parts.push(g)
  }
  for (const { rows, c, width: w, length: n, dx, ds, half, data: src } of fields) {
    for (let j = 0; j < n; j++) {
      data.set(src.subarray(j * w * 4, (j + 1) * w * 4), (j * width + origin) * 4)
    }
    const freq = Math.max(1, Math.floor(2.34 / ds))
    for (let j = 0; j < n; j += freq) samples.push({ ...rows[j], width: c.w })

    // Bound each reach separately so the mirror and simulation see just
    // the active cells. Save the true lateral distance around each bend.
    const block = Math.max(6, Math.floor((c.main ? 92 : 40) / ds))
    const stride = c.main ? 2 : 1
    const ny = Math.max(1, Math.ceil((c.main ? 0.39 : 0.19) / ds))
    for (let a = 0; a < n - 1; a += block) {
      const b = Math.min(a + block, n - 1)
      const P = [],
        T = [],
        I = []
      const columns = Math.ceil((w - 1) / stride) + 1
      for (let j = a; ; j = Math.min(b, j + ny)) {
        const { x, z, y, tx, tz } = rows[j]
        for (let i = 0; i < columns; i++) {
          const f = Math.min(w - 1, i * stride),
            d = f * dx - half
          const id = P.length / 3
          P.push(x - tz * d, y, z + tx * d)
          T.push((origin + f + 0.5) / width, (j + 0.5) / height)
          if (j > a && i > 0) I.push(id - columns - 1, id - columns, id, id - columns - 1, id, id - 1)
        }
        if (j === b) break
      }
      add(P, T, I)
    }
    origin += w + 2
  }
  // The first texel is reserved for still water.
  for (let j = 0; j < height; j++) data[j * width * 4 + 2] = 1.2
  for (const p of ground.ponds) {
    const poly = p.l.map(([x, z]) => new THREE.Vector2(x, z))
    const tris = THREE.ShapeUtils.triangulateShape(poly, [])
    add(
      poly.flatMap((v) => [v.x, p.level + 0.004, v.y]),
      poly.flatMap(() => [0.5 / width, 0.5 / height]),
      tris.flat(),
    )
    for (const v of poly) samples.push({ x: v.x, z: v.y, y: p.level, tx: 0, tz: 0, slope: 0, width: 3 })
    samples.push({
      x: p.at[0],
      z: p.at[1],
      y: p.level,
      tx: 0,
      tz: 0,
      slope: 0,
      width: Math.sqrt(Math.abs(THREE.ShapeUtils.area(poly)) / Math.PI),
    })
  }
  const current = new THREE.DataTexture(data, width, height, THREE.RGBAFormat, THREE.FloatType)
  current.magFilter = current.minFilter = THREE.LinearFilter
  current.needsUpdate = true
  return { current, parts, samples, paths: driftPaths(fields, seed) }
}
