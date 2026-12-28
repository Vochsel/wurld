// Damp ledges accumulate fallen leaves and small stones. Short runners of
// pennywort-like foliage grow out of the cracks. Sample the high-detail
// bank triangles themselves so a leaf can actually rest on a sloping rock.
import * as THREE from 'three'
import { dice, join, soft, vnoise } from '../shared.js'
import { fracture } from '../stone.js'
import { fallenLeaf } from '../plants/floor.js'
import { cameraSegments } from '../film-path.js'

const up = new THREE.Vector3(0, 1, 0)
const V = (...v) => new THREE.Vector3(...v)
const C = (colour) => new THREE.Color(colour)
const TAU = Math.PI * 2

// Radial ribs and the cleft at the stem give the edge its scalloped shape.
// The first two stems are brown blades caught in the clump.
export function runners() {
  const pos = [],
    col = [],
    idx = []
  const r = dice(57452)
  const add = (p, c, k) => {
    const id = pos.length / 3
    pos.push(p.x, p.y, p.z)
    col.push(c.r * k, c.g * k, c.b * k)
    return id
  }
  const tri = (a, b, c) => idx.push(a, b, c)
  for (let i = 0; i < 13; i++) {
    const a = i * 2.39996 + r() * 0.52
    const axis = V(Math.cos(a), 0, Math.sin(a)),
      across = V(-axis.z, 0, axis.x)
    const root = axis.clone().multiplyScalar(r() * 0.011)
    root.y = -0.014
    const dry = i < 2
    const stalk = dry ? C('#987030') : C('#657532')
    const far = 0.009 + r() * 0.046
    const rise = 0.035 + r() * 0.046
    const tip = V()
    let last
    for (let j = 0; j <= 3; j++) {
      const t = j / 3
      const w = (dry ? 0.0016 : 0.00137) * (1 - 0.23 * t)
      tip.copy(root).addScaledVector(axis, far * t * t)
      tip.y += rise * t * (dry ? 1.83 - 1.32 * t : 1.21 - 0.21 * t)
      const left = add(tip.clone().addScaledVector(across, -w), stalk, 0.21 + 0.72 * t)
      add(tip.clone().addScaledVector(across, w), stalk, 0.28 + 0.72 * t)
      add(tip.clone().addScaledVector(axis, -w), stalk, 0.22 + 0.64 * t)
      add(tip.clone().addScaledVector(axis, w), stalk, 0.29 + 0.64 * t)
      if (j)
        for (const k of [0, 2]) {
          tri(last + k, last + k + 1, left + k)
          tri(left + k, last + k + 1, left + k + 1)
        }
      last = left
    }
    if (dry) continue
    const tint = C('#314218').lerp(C('#78873c'), r() ** 1.73)
    const radius = 0.007 + r() * 0.012
    const tilt = (r() - 0.47) * 0.85,
      roll = (r() - 0.5) * 0.96
    const centre = add(tip, tint, 0.69)
    const edges = 20
    for (let j = 0; j <= edges; j++) {
      const angle = (j / edges - 0.5) * 5.77
      const x = Math.cos(angle),
        z = Math.sin(angle)
      const span = radius * (0.94 + 0.16 * x + 0.096 * (j % 2) + r() * 0.084)
      const p = tip
        .clone()
        .addScaledVector(axis, span * x)
        .addScaledVector(across, span * z * 0.91)
      p.y += span * (0.14 + tilt * x + roll * z + 0.11 * (j % 2))
      const vertex = add(p, tint, 0.93 + 0.17 * x + 0.17 * (j % 2))
      if (j) tri(centre, vertex, vertex - 1)
    }
  }
  const g = new THREE.BufferGeometry()
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3))
  g.setAttribute('color', new THREE.Float32BufferAttribute(col, 3))
  g.setIndex(idx)
  g.computeVertexNormals()
  return g
}

function scatter(ground, rocks, seed) {
  const r = dice(seed)
  const items = []
  const normal = V(),
    a = V(),
    b = V(),
    c = V(),
    q = new THREE.Quaternion(),
    spin = new THREE.Quaternion()
  const place = (type, at, size, tint, range) => {
    q.setFromUnitVectors(up, normal).multiply(spin.setFromAxisAngle(up, r() * TAU))
    items.push({ type, at, tint, range, transform: new THREE.Matrix4().compose(at, q, size) })
  }
  const { height } = ground
  for (const { rock, vertices } of rocks) {
    const { at, transform, level, radius } = rock
    const abundance = vnoise(at.x * 1.57, at.z * 1.57)
    const width = Math.min(radius, 0.52)

    // Rounded gravel at the foot of the bank. Keep the centre below the
    // surface of the mud so half-buried stones remain grounded on a slope.
    const deposits = Math.floor((2 + 11 * abundance) * (0.38 + r()))
    for (let j = 0; j < deposits; j++) {
      const theta = r() * TAU,
        reach = width * (0.52 + 1.17 * r())
      const x = at.x + Math.cos(theta) * reach,
        z = at.z + Math.sin(theta) * reach
      const y = height(x, z)
      if (y > level + 0.105 || y < level - 0.285) continue
      normal
        .set(height(x - 0.03, z) - height(x + 0.03, z), 0.06, height(x, z - 0.03) - height(x, z + 0.03))
        .normalize()
      const size = 0.012 + 0.076 * r() ** 2
      const position = V(x, y, z).addScaledVector(normal, size * (0.16 + r() * 0.47))
      const tint = C('#3f3a36').lerp(C('#b49264'), r() ** 1.8)
      if (y < level + 0.038) tint.multiplyScalar(0.44 + 0.19 * r())
      place(0, position, V(size, size * (0.34 + 0.5 * r()), size * (0.53 + 0.47 * r())), tint, 6 + size * 126)
    }

    const count = Math.ceil((1 + width * 6.7) * (0.53 + abundance))
    for (let j = 0; j < count; j++)
      for (let attempt = 0; attempt < 18; attempt++) {
        const i = 3 * Math.floor((r() * vertices.count) / 3)
        a.fromBufferAttribute(vertices, i).applyMatrix4(transform)
        b.fromBufferAttribute(vertices, i + 1)
          .applyMatrix4(transform)
          .sub(a)
        c.fromBufferAttribute(vertices, i + 2)
          .applyMatrix4(transform)
          .sub(a)
        normal.crossVectors(b, c).normalize()
        if (normal.y < 0.24) continue
        const u = r()
        const point = a
          .clone()
          .addScaledVector(b, u)
          .addScaledVector(c, (1 - u) * r())
        const above = point.y - level
        if (above < -0.029 || above > 0.213 || point.y < height(point.x, point.z) - 0.008) continue
        const range = Math.min(14, (radius + 0.135) * 29)
        if (abundance > 0.38 && above < 0.127 && r() < 0.26) {
          normal.lerp(up, 0.59).normalize()
          const size = 0.53 + 0.68 * r()
          const tint = C('#a4b15e').lerp(C('#e5f2ab'), r())
          place(2, point, V(size, size, size), tint, range)
        } else if (normal.y > 0.74) {
          const length = Math.min(radius * 0.69, 0.038 + 0.061 * r())
          const tint = C('#57371f').lerp(C(r() < 0.38 ? '#78733d' : '#ae7736'), r() * 0.79)
          point.addScaledVector(normal, 0.0006)
          place(1, point, V(length, length * 0.86, length * (0.48 + 0.81 * r())), tint, range * 0.81)
        } else continue
        break
      }
  }
  return items
}

export function shoreline(ground, stone, seed) {
  const group = new THREE.Group()
  const span = 5,
    index = new Map(),
    cache = new Map()
  for (const { objects, meshes } of stone.userData.batches) {
    const vertices = meshes[0].geometry.attributes.position
    for (const rock of objects) {
      const { at, level, radius } = rock
      if (at.y - radius > level + 0.21 || at.y + radius < level - 0.2) continue
      const key = Math.floor(at.x / span) + 65536 * Math.floor(at.z / span)
      if (!index.has(key))
        index.set(key, {
          x: (Math.floor(at.x / span) + 0.5) * span,
          y: level,
          z: (Math.floor(at.z / span) + 0.5) * span,
          rocks: [],
        })
      index.get(key).rocks.push({ rock, vertices })
    }
  }
  const make = (geometry, n, opts, hooks, key) => {
    const mt = join(new THREE.MeshStandardMaterial(opts), hooks, key)
    const mesh = new THREE.InstancedMesh(geometry, mt, n)
    mesh.frustumCulled = false
    mesh.castShadow = mesh.receiveShadow = true
    mesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage)
    mesh.visible = false
    group.add(mesh)
    return mesh
  }
  const dull = {
    ao: `reflectedLight.indirectDiffuse*=.42;reflectedLight.directDiffuse*=.87;
    reflectedLight.directSpecular*=.091;reflectedLight.indirectSpecular*=.09;`,
  }
  const greens = { roughness: 0.66, side: THREE.DoubleSide, vertexColors: true }
  const draws = [
    make(fracture(814, false, 1), 1152, { roughness: 0.56 }, dull, 'shingle'),
    make(
      fallenLeaf(),
      386,
      greens,
      {
        ...dull,
        vpars: 'varying vec2 vRib;',
        vertex: 'vec3 transformed=position;vRib=uv;',
        fpars: 'varying vec2 vRib;',
        tint: `float ridge=1.-smoothstep(.01,.08+fwidth(vRib.x),abs(vRib.x));
        diffuseColor.rgb*=.54+.52*vnoise(vRib*vec2(5.,12.))+.34*ridge;`,
      },
      'snagged',
    ),
    make(runners(), 158, greens, dull, 'runners'),
  ]
  const temp = new THREE.Matrix4(),
    shrink = V()
  const upload = () => {
    for (const m of draws) {
      m.visible = m.count > 0
      if (m.visible)
        for (const attribute of [m.instanceMatrix, m.instanceColor]) {
          attribute.clearUpdateRanges()
          attribute.addUpdateRange(0, m.count * attribute.itemSize)
          attribute.needsUpdate = true
        }
    }
  }
  // The moving tile cache can fill an instance list in a different
  // order as the camera crosses a rock shelf. For a film, keep the
  // gravel, leaves and runners nearest to the whole path in place.
  let held = false
  group.userData.prepareFilm = (poses) => {
    const path = cameraSegments(poses)
    held = path.length > 0
    if (!held) return
    const selected = []
    for (const [key, tile] of index) {
      // 14 metres of visibility, half a tile diagonal and space for
      // the spill of the largest stones outside the originating tile.
      const close = path.filter((s) => s.distanceSq(tile.x, tile.y, tile.z) < 22 ** 2)
      if (!close.length) continue
      for (const item of scatter(ground, tile.rocks, seed ^ Math.imul(key, 29495))) {
        const { x, y, z } = item.at
        let d = Infinity
        for (const s of close) d = Math.min(d, s.distanceSq(x, y, z))
        if (d < item.range ** 2) selected.push({ item, priority: d / item.range ** 2 })
      }
    }
    for (const mesh of draws) mesh.count = 0
    selected.sort((a, b) => a.priority - b.priority)
    for (const { item } of selected) {
      const mesh = draws[item.type]
      if (mesh.count === mesh.instanceMatrix.count) continue
      mesh.setColorAt(mesh.count, item.tint)
      mesh.setMatrixAt(mesh.count++, item.transform)
    }
    upload()
  }
  const update = (cam) => {
    if (held) return
    const { x, y, z } = cam.position
    const a = Math.floor(x / span),
      b = Math.floor(z / span)
    for (const mesh of draws) mesh.count = 0
    for (const [key, tile] of cache)
      if (Math.abs(tile.x - a) > 4 || Math.abs(tile.z - b) > 4) cache.delete(key)
    for (let j = b - 3; j <= b + 3; j++)
      for (let i = a - 3; i <= a + 3; i++) {
        const key = i + j * 65536,
          tile = index.get(key)
        if (!tile || Math.abs(tile.y - y) > 18) continue
        if (!cache.has(key))
          cache.set(key, { x: i, z: j, items: scatter(ground, tile.rocks, seed ^ Math.imul(key, 29495)) })
        for (const { type, at, transform, range, tint } of cache.get(key).items) {
          const d = cam.position.distanceToSquared(at)
          const mesh = draws[type]
          if (d > range * range || mesh.count === mesh.instanceMatrix.count) continue
          const s = 1 - soft(0.58, 1, d / (range * range))
          if (s < 0.02) continue
          mesh.setColorAt(mesh.count, tint)
          mesh.setMatrixAt(mesh.count++, temp.copy(transform).scale(shrink.setScalar(s)))
        }
      }
    upload()
  }
  return { group, update }
}
