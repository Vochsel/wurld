// Small sedges root in the mud below the waterline. Low glossy runners
// emerge from crevices, drape over the retaining stones and turn down.
import * as THREE from 'three'
import { clamp, dice, G, join, NOISE, soft, vnoise, WIND } from '../shared.js'
import { holdDetail } from '../film-path.js'

const V = (...p) => new THREE.Vector3(...p)
const C = (h) => new THREE.Color(h)
const circle = 2 * Math.PI

function plantGeometry() {
  const p = [],
    color = [],
    uv = [],
    faces = []
  const node = (v, c, x, k, t) => {
    const id = p.length / 3
    p.push(v.x, v.y, v.z)
    color.push(c.r * k, c.g * k, c.b * k)
    uv.push(x, t)
    return id
  }
  const strip = (a, b) => faces.push(a, a + 1, b, b, a + 1, b + 1)
  const stem = (a, b, w, c) => {
    const u = V(b.z - a.z, 0, a.x - b.x)
      .normalize()
      .multiplyScalar(w)
    const first = node(a.clone().sub(u), c, -1, 0.59, 0)
    node(a.clone().add(u), c, 1, 0.61, 0)
    node(b.clone().sub(u), c, -1, 0.85, 1)
    node(b.clone().add(u), c, 1, 0.87, 1)
    strip(first, first + 2)
  }
  const geometry = () => {
    const g = new THREE.BufferGeometry()
    for (const [key, array, n] of [
      ['position', p, 3],
      ['color', color, 3],
      ['uv', uv, 2],
    ])
      g.setAttribute(key, new THREE.Float32BufferAttribute(array, n))
    g.setIndex(faces)
    g.computeVertexNormals()
    return g
  }
  return { node, strip, stem, geometry }
}

// The clump grows from a rhizome rather than a central point. The strap
// leaves near the rim fold down and the inner spears reach up.
function sedge(fine) {
  const { node, strip, geometry } = plantGeometry()
  const count = fine ? 26 : 13,
    steps = fine ? 6 : 3
  const base = C('#304821'),
    fresh = C('#69853f'),
    spent = C('#977243')
  for (let i = 0; i < count; i++) {
    const r = dice(341117 + i * 1159)
    const a = i * 2.396 + 0.481 * r()
    const u = V(Math.cos(a), 0, Math.sin(a)),
      side = V(-u.z, 0, u.x)
    const turn = (r() - 0.5) * 0.87
    const radius = Math.sqrt(r())
    const root = u.clone().multiplyScalar(0.32 * radius)
    const h = (0.75 + 0.46 * r()) * (1.14 - 0.28 * radius)
    const tuck = radius * (0.097 + 0.67 * r())
    const width = (0.009 + 0.021 * r()) * (fine ? 1.13 : 1.78)
    const tint = base.clone().lerp(fresh, r())
    if (i % 9 === 6) tint.lerp(spent, 0.65)
    const twist = (r() - 0.5) * 2.22,
      flex = r() * 1.42
    let prev
    for (let j = 0; j <= steps; j++) {
      const t = j / steps
      const point = root
        .clone()
        .addScaledVector(u, 0.083 * t + 1.02 * tuck * t * t)
        .addScaledVector(side, turn * t * t)
      point.y = -0.081 + t * h - (0.34 + 0.52 * flex) * tuck * t ** 3.48
      const out = width * (0.82 + 0.23 * Math.sin(t * 3.05) - 0.73 * t ** 3.2)
      const axis = side
        .clone()
        .multiplyScalar(Math.cos(t * twist))
        .addScaledVector(u, Math.sin(t * twist))
      const shade = (0.18 + 0.82 * t) * (0.74 + 0.29 * radius)
      const id = node(point.clone().addScaledVector(axis, -out), tint, -1, shade * 0.81, t)
      node(point.clone().addScaledVector(axis, out), tint, 1, shade * 1.13, t)
      if (j) strip(prev, id)
      prev = id
    }
  }
  return geometry()
}

function runner() {
  const { node, strip, stem, geometry } = plantGeometry()
  const r = dice(6111),
    yellow = C('#76954e'),
    deep = C('#263c1c'),
    cane = C('#605423')
  for (let i = 0; i < 4; i++) {
    const a = (i - 1.5) * 0.64 + (r() - 0.5) * 0.39
    const axis = V(Math.sin(a), 0, Math.cos(a))
    const side = V(axis.z, 0, -axis.x)
    const drop = 0.112 + 0.235 * r()
    const run = 0.133 + r() * 0.121
    let last = V(0, -0.047, -0.048)
    const nodes = 9 + Math.floor(3 * r())
    for (let j = 0; j <= nodes; j++) {
      const t = j / nodes
      const pt = axis.clone().multiplyScalar(run * (1 - (1 - t) ** 2.2))
      pt.addScaledVector(side, 0.018 * Math.sin(10 * t + a))
      pt.y = 0.021 + 0.054 * Math.sin(Math.PI * t) - drop * t ** 2.6
      stem(last, pt, 0.0023, cane)
      last = pt
      if (j === 0) continue
      const sign = j % 2 === 1 ? -1 : 1
      const stalk = pt.clone().addScaledVector(side, sign * 0.021)
      stalk.y += 0.021
      stem(pt, stalk, 0.0016, cane)
      const reach = side
        .clone()
        .multiplyScalar(sign * (0.48 + 0.54 * r()))
        .addScaledVector(axis, 0.74 * r())
      reach.y = (r() - 0.39) * 1.17 - 0.48 * t
      reach.normalize()
      const wing = V(reach.z, 0, -reach.x).normalize()
      wing.y = r() * 0.78 - 0.39
      const size = 0.033 + r() * 0.042
      const leaf = deep.clone().lerp(yellow, 0.077 + 0.793 * r())
      const wide = 0.78 + 0.38 * r()
      let prev
      for (let k = 0; k <= 6; k++) {
        const v = k / 6,
          span = size * wide * [0.052, 0.391, 0.464, 0.409, 0.31, 0.186, 0.011][k]
        const p = stalk.clone().addScaledVector(reach, v * size)
        p.y += size * (0.134 * Math.sin(Math.PI * v) - 0.09 * v * v)
        const id = node(p.clone().addScaledVector(wing, -span), leaf, -1, 0.49 + 0.31 * v, v)
        node(p.clone().add(V(0, -span * 0.18, 0)), leaf, 0, 0.64 + 0.31 * v, v)
        node(p.clone().addScaledVector(wing, span), leaf, 1, 0.72 + 0.31 * v, v)
        if (k) {
          strip(prev, id)
          strip(prev + 1, id + 1)
        }
        prev = id
      }
    }
  }
  return geometry()
}

function scatter(ground, stone, plantings, seed, margins) {
  const { height, dist } = ground
  const patches = []
  const safe = (x, z) =>
    dist.path(x, z) > 0.68 && dist.road(x, z) > 0.92 && dist.green(x, z) > 0.46 && dist.fairway(x, z) > 0.2
  const up = V(0, 1, 0),
    rotation = new THREE.Quaternion()
  const plant = (p, yaw, size, tint, vine = false) => {
    rotation.setFromAxisAngle(up, yaw)
    const matrix = new THREE.Matrix4().compose(p, rotation, size)
    patches.push({ at: p, matrix, tint, vine, width: size.x })
  }
  // Emergent leaves. Stretch the root down to the actual bottom and
  // limit the exposed spread so the centre of the channel stays clear.
  function clump(p, level, r, h, mass = false) {
    const y = height(p.x, p.z)
    const depth = level - y
    if (depth < -0.173 || depth > (mass ? 0.526 : 0.327) || !safe(p.x, p.z)) return
    p.y = y
    const w = h * (0.93 + 0.52 * r())
    const tint = C('#a7ce8b')
      .lerp(C('#ffebc1'), r())
      .multiplyScalar(mass ? 1.35 : 1)
    plant(p, r() * circle, V(w, h + 1.12 * Math.max(0, depth), w), tint)
  }
  const stepSeed = (x, z) => seed ^ Math.imul(Math.floor(x * 1357), 0x63d92a5b) ^ Math.floor(z * 1564)
  for (const [x, level, z, h] of margins) clump(V(x, 0, z), level, dice(stepSeed(x, z)), h, true)
  for (const { objects, meshes } of stone.userData.batches) {
    const cut = meshes[0].geometry.userData.cut
    for (const { at, level, transform, radius } of objects) {
      const r = dice(stepSeed(at.x, at.z))
      if (!cut) {
        if (r() > 0.24 || Math.abs(level - at.y) > 0.31) continue
        const rush = vnoise(at.x * 0.367 + 42, at.z * 0.367)
        if (rush < 0.49) continue
        for (let i = 0, n = 2 + Math.floor(r() * 6); i < n; i++) {
          const angle = r() * circle,
            range = radius * (0.49 + 1.41 * r())
          clump(
            V(at.x + Math.cos(angle) * range, 0, at.z + Math.sin(angle) * range),
            level,
            r,
            0.14 + 0.26 * r(),
          )
        }
        continue
      }
      // Pick the side that faces the creek. The bank can turn sharply
      // even within a single group of stones.
      const e = transform.elements
      const across = V(e[8], 0, e[10]).normalize()
      const sample = (k) => height(at.x + across.x * k, at.z + across.z * k)
      const side = sample(0.78) < sample(-0.78) ? 1 : -1
      across.multiplyScalar(side)
      const lush = vnoise(0.54 * at.x + 13, 0.54 * at.z)
      if (r() < 0.091 + 0.42 * lush ** 1.34) {
        const end = V((r() < 0.5 ? 1 : -1) * (0.44 + 0.406 * r()), 0.733, 0.815 * side).applyMatrix4(
          transform,
        )
        if (safe(end.x, end.z)) {
          const size = 0.62 + 0.45 * r()
          plant(
            end,
            Math.atan2(across.x, across.z) + (r() - 0.5) * 0.65,
            V(size, size, size),
            C('#c5d591').lerp(C('#d5efce'), r()),
            true,
          )
        }
      }
      if (at.y > level + 0.36 || lush < 0.39) continue
      for (let i = 0, n = 2 + Math.floor(11 * lush); i < n; i++) {
        const point = V(1.91 * (r() - 0.5), 0.35, side)
          .applyMatrix4(transform)
          .addScaledVector(across, 0.02 + 0.235 * r())
        clump(point, level, r, 0.104 + (0.068 + 0.128 * lush) * r())
      }
    }
  }
  // Short stems fill the soil between tufts. Start at their measured
  // shelf elevation, which can be higher than the underlying terrain.
  for (const [x, y, z, h] of plantings) {
    if (dist.water(x, z) > 1.68) continue
    const r = dice(stepSeed(x, z))
    const patch = vnoise(x * 1.035, z * 1.035)
    if (patch < 0.38) continue
    for (let i = 0, n = 4 + Math.floor(8 * patch); i < n; i++) {
      const a = r() * circle,
        spread = 0.066 + r() * 0.261
      const px = x + Math.cos(a) * spread,
        pz = z + Math.sin(a) * spread
      if (!safe(px, pz)) continue
      const size = Math.min(0.264, h * (0.16 + r() * 0.36))
      const w = size * (1.01 + 0.28 * r())
      plant(V(px, y - 0.039, pz), r() * circle, V(w, size, w), C('#b1cc73').lerp(C('#ffefcf'), r()))
    }
  }
  return patches
}

export function waterplants(ground, stone, plantings, seed, margins = []) {
  const patches = scatter(ground, stone, plantings, seed, margins)
  const group = new THREE.Group()
  const growth = {
    vpars: NOISE + WIND + 'varying vec2 vMark;',
    vertex: `vec3 transformed=position;
      vMark=uv;
      vec3 root=instanceMatrix[3].xyz;
      vec2 wind=vec2(dot(uWind.xy,normalize(instanceMatrix[0].xz)),dot(uWind.xy,normalize(instanceMatrix[2].xz)));
      float flex=clamp(position.y,.0,1.2);
      transformed.xz+=wind*gust(root.xz)*flex*flex*.121;
      transformed.x+=.088*position.z*sin(root.z*8.64+position.y*6.7+position.z*8.);
      transformed.z+=.074*position.x*cos(root.x*17.6+position.y*5.13+position.x*9.52);`,
  }
  const depth = join(
    new THREE.MeshDepthMaterial({ depthPacking: THREE.RGBADepthPacking, side: THREE.DoubleSide }),
    growth,
    'shore-foliage-shadow',
  )
  const material = join(
    new THREE.MeshStandardMaterial({
      side: THREE.DoubleSide,
      vertexColors: true,
      roughness: 0.749,
      defines: { STANDARD: '', W_LEAF: '' },
    }),
    {
      ...growth,
      fpars: NOISE + 'uniform float uWet; varying vec2 vMark;',
      tint: `float vein=1.-smoothstep(.02,.163,abs(vMark.x));
      float side=abs(vMark.x);
      float detail=1.-smoothstep(.39,1.81,fwidth(vMark.x));
      float ribs=1.-smoothstep(.02,.124,abs(fract(vMark.y*5.1-side*1.12)-.5));
      float highlights=.37*vein+.16*ribs+.16*smoothstep(.78,.94,side);
      float speck=vnoise(vMark*vec2(13.,76.))-.5;
      diffuseColor.rgb*=1.+detail*(highlights+.49*speck)-.123*uWet;
      vec3 wLeaf=diffuseColor.rgb*vec3(1.02,1.31,.94);`,
      rough: 'roughnessFactor-=.34*uWet;',
      bump: 'normal=normalize(vNormal); if(dot(normal,vViewPosition)<0.)normal=-normal;',
      ao: `reflectedLight.directSpecular*=.123;
      reflectedLight.indirectDiffuse*=.86;
      reflectedLight.indirectSpecular*=.137;`,
    },
    'shore-foliage',
  )
  const mesh = [sedge(true), sedge(false), runner()].map((g, i) => {
    const obj = new THREE.InstancedMesh(g, material, patches.length)
    obj.customDepthMaterial = depth
    obj.frustumCulled = false
    obj.instanceMatrix.setUsage(THREE.DynamicDrawUsage)
    obj.castShadow = i !== 1
    obj.receiveShadow = true
    group.add(obj)
    return obj
  })
  const m = new THREE.Matrix4(),
    scale = V(),
    frustum = new THREE.Frustum(),
    sphere = new THREE.Sphere()
  const distanceLimit = (vine, projected) =>
    vine ? Math.min(31, projected / 35) : Math.min(57, projected / 5.4)
  const resolution = (vine, d, projected) => (vine ? 2 : d < Math.min(135, (projected / 36) ** 2) ? 0 : 1)
  group.userData.prepareFilm = (poses) =>
    holdDetail(
      patches,
      poses,
      ({ vine, width }, d, focal) => {
        const projected = focal * width
        return d > distanceLimit(vine, projected) ** 2 ? -1 : resolution(vine, d, projected)
      },
      G.uViewportHeight.value,
    )
  group.userData.update = (cam) => {
    frustum.setFromProjectionMatrix(m.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse))
    const focal = clamp(0.5 * G.uViewportHeight.value * cam.projectionMatrix.elements[5], 425, 1660)
    for (const b of mesh) b.count = 0
    for (const { at, matrix, tint, vine, width, held } of patches) {
      if (held === -1) continue
      const d = at.distanceToSquared(cam.position)
      const projected = focal * width
      const range = distanceLimit(vine, projected)
      if (held == null && d > range * range) continue
      sphere.set(at, 1.15)
      if (!frustum.intersectsSphere(sphere)) continue
      const b = mesh[held ?? resolution(vine, d, projected)]
      const fade = held == null ? 1 - soft(0.65, 1, d / (range * range)) : 1
      b.setColorAt(b.count, tint)
      b.setMatrixAt(b.count++, m.copy(matrix).scale(scale.setScalar(Math.max(0.002, fade))))
    }
    for (const b of mesh) {
      b.visible = b.count > 0
      if (!b.visible) continue
      for (const attr of [b.instanceMatrix, b.instanceColor]) {
        attr.clearUpdateRanges()
        attr.addUpdateRange(0, b.count * attr.itemSize)
        attr.needsUpdate = true
      }
    }
  }
  return group
}
