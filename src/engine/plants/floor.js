// Ground flora and debris live in small deterministic cells around the eye.
// A cell has its own seed. Foliage is identical if the visitor walks away and
// comes back. These plants are sparse enough to pay for actual folded leaves.
import * as THREE from 'three'
import { clamp, dice, join, NOISE, soft, vnoise, WIND } from '../shared.js'

const Y = new THREE.Vector3(0, 1, 0)
const V = (x, y, z) => new THREE.Vector3(x, y, z)
const C = (c) => new THREE.Color(c)
const white = C(0xffffff)
const axes = (a) => [V(Math.cos(a), 0, Math.sin(a)), V(-Math.sin(a), 0, Math.cos(a))]

function surface() {
  const position = [],
    tint = [],
    uv = [],
    index = []
  return {
    add(p, c, x = 0, t = 0, k = 1) {
      const i = position.length / 3
      position.push(p.x, p.y, p.z)
      tint.push(c.r * k, c.g * k, c.b * k)
      uv.push(x, t)
      return i
    },
    tri(...a) {
      index.push(...a)
    },
    stem(a, b, w, c) {
      const [x, z] = axes(1.7 * a.z + 0.41 * b.x)
      for (const axis of [x, z]) {
        const i = this.add(a.clone().addScaledVector(axis, -w), c, 0, 0, 0.47)
        this.add(a.clone().addScaledVector(axis, w), c, 0, 0, 0.56)
        this.add(b.clone().addScaledVector(axis, -0.61 * w), c)
        this.add(b.clone().addScaledVector(axis, 0.61 * w), c)
        this.tri(i, i + 2, i + 1, i + 1, i + 2, i + 3)
      }
    },
    done() {
      const g = new THREE.BufferGeometry()
      for (const [k, a, w] of [
        ['position', position, 3],
        ['color', tint, 3],
        ['uv', uv, 2],
      ])
        g.setAttribute(k, new THREE.Float32BufferAttribute(a, w))
      g.setIndex(index)
      g.computeVertexNormals()
      return g
    },
  }
}

export function fallenLeaf(fine = false) {
  const m = surface()
  // Arched midrib with upturned edges and a curled, asymmetric tip.
  let last
  for (let j = 0; j <= 9; j++) {
    const t = j / 9,
      r = Math.sin(t * Math.PI) ** (fine ? 0.79 : 0.55)
    const width = (0.001 + 0.52 * r) * (1 + 0.31 * (t - 0.5)) * (j === 7 ? 0.81 : 1)
    const row = []
    for (const k of [-1, 0, 1]) {
      const x = t - 0.5
      const z = width * k + 0.12 * Math.sin(t * 4.7)
      const v = 0.035 * r + 0.15 * t ** 6 + 0.028 * Math.sin(t * 6.88)
      const y = v + width * (0.084 * Math.abs(k) + 0.208 * k * (t - 0.43))
      const a = m.add(V(x, y, z), white, k, t, (0.69 + 0.36 * t) * (k ? 1 : 0.77))
      row.push(a)
      if (last && k > -1) m.tri(last[k], last[k + 1], a - 1, a - 1, last[k + 1], a)
    }
    last = row
  }
  m.stem(V(-0.583, 0.004, -0.032), V(-0.473, 0.002, 0.004), 0.0047, C('#a2a197'))
  const g = m.done()
  g.scale(1, 1, fine ? 0.165 : 0.391)
  return g
}

function whiteClover(seed, bloom) {
  const m = surface(),
    rand = dice(seed)
  const base = C('#244512')
  const stems = 6 + Math.floor(rand() * 7)
  for (let i = 0; i < stems; i++) {
    const angle = i * 2.39996
    const [dir] = axes(angle)
    const at = dir.clone().multiplyScalar(rand() * 0.42)
    const top = at.clone().addScaledVector(dir, 0.05 + 0.14 * rand())
    top.y = 0.33 + rand() * 0.368
    m.stem(at, top, 0.0045, C('#5c7626'))
    const tint = base.clone().lerp(C('#668234'), rand())
    const size = 0.087 + rand() * 0.074
    for (let j = -1; j <= 1; j++) {
      const [u, v] = axes(angle + j * 2.132)
      u.y = rand() * 0.42 - 0.14
      const tilt = rand() * 0.48 - 0.22
      let prev
      for (let k = 0; k <= 4; k++) {
        const t = k / 4,
          w = [0.044, 0.35, 0.467, 0.438, 0.199][k]
        const ids = []
        for (const h of [-1, 0, 1]) {
          const p = top
            .clone()
            .addScaledVector(u, size * (t - (k === 4 && !h ? 0.097 : 0)))
            .addScaledVector(v, size * h * w)
          p.y += size * (Math.abs(h) * w * 0.372 + h * tilt * w + 0.125 * Math.sin(t * Math.PI))
          const n = m.add(p, tint, h, t, (k === 2 ? 1.42 : 1) * (0.62 + 0.41 * t))
          ids.push(n)
          if (h > -1 && prev) m.tri(prev[h], prev[h + 1], n - 1, n - 1, prev[h + 1], n)
        }
        prev = ids
      }
    }
  }
  if (bloom) {
    const top = V(0, 0.66, 0.12)
    m.stem(V(0.031, -0.05, 0), top, 0.006, C('#627e27'))
    for (let j = 0; j < 17; j++) {
      const [u, v] = axes(j * 2.39996)
      const y = (j / 17) * 1.28 - 0.36
      const k = top
        .clone()
        .addScaledVector(u, 0.048 * Math.sqrt(1 - y * y))
        .addScaledVector(Y, y * 0.052)
      const tint = C('#d6d3b0').lerp(C('#a17454'), (1 - y) * 0.41)
      const i = m.add(top, tint, 0, 0, 0.38)
      m.add(k.clone().addScaledVector(v, 0.019), tint)
      m.add(k.clone().addScaledVector(v, -0.019), tint)
      m.add(k.clone().addScaledVector(Y, 0.03), tint)
      m.tri(i, i + 1, i + 3, i, i + 3, i + 2, i + 1, i + 2, i + 3)
    }
  }
  return m.done()
}

function seedHeads() {
  // A single bent culm. Alternate the rows of spikelets around its axis,
  // narrowing at the ends and leaving a fine awn beyond each grain.
  const m = surface(),
    r = dice(7881)
  const a = V(0, 0, 0),
    b = V(0.016, 0.44, 0.01),
    c = V(0.102, 0.758, 0.012),
    d = V(0.192, 0.969, 0.01)
  m.stem(a, b, 0.0047, C('#70853b'))
  m.stem(b, c, 0.0039, C('#a39649'))
  m.stem(c, d, 0.0027, C('#baa865'))
  const axis = d.clone().sub(c).normalize()
  for (let i = 0; i < 14; i++) {
    const t = i / 14
    const [u, v] = axes(i * 2.89)
    const w = 0.58 + 0.45 * Math.sin(Math.PI * t)
    const root = c.clone().lerp(d, t)
    const bulge = root
      .clone()
      .addScaledVector(u, 0.012 * w)
      .addScaledVector(axis, 0.023 * w)
    const tip = bulge
      .clone()
      .addScaledVector(axis, 0.019 * w)
      .addScaledVector(u, 0.004)
    const n = m.add(root, C('#806036'))
    const sun = C('#ceb885').lerp(C('#a4743e'), r() * 0.66)
    m.add(bulge.clone().addScaledVector(v, 0.007 * w), sun)
    m.add(bulge.clone().addScaledVector(v, -0.007 * w), sun, 0, 0, 0.73)
    m.add(bulge.clone().addScaledVector(u, 0.007 * w), C('#dec498'))
    m.add(tip, C('#d7c990'))
    m.add(
      tip
        .clone()
        .addScaledVector(axis, 0.019 + 0.033 * r())
        .addScaledVector(u, 0.009),
      C('#d2bf89'),
    )
    m.tri(n, n + 1, n + 3, n, n + 3, n + 2, n + 2, n + 3, n + 4, n + 3, n + 1, n + 4, n + 3, n + 5, n + 4)
  }
  return m.done()
}

function branch() {
  const m = surface(),
    r = dice(714)
  let a = V(-0.5, 0.04, 0.03)
  for (let i = 1; i <= 5; i++) {
    const b = V(-0.5 + i * 0.2, r() * 0.033, r() * 0.085)
    m.stem(a, b, 0.019 - i * 0.0027, white)
    if (i === 2 || i === 4) m.stem(b, b.clone().add(V(0.13, 0.015, i === 2 ? 0.121 : -0.108)), 0.007, white)
    a = b
  }
  return m.done()
}

function pebble() {
  const g = new THREE.IcosahedronGeometry(0.5, 0)
  const p = g.attributes.position
  const c = new Float32Array(3 * p.count)
  for (let i = 0; i < p.count; i++) {
    const x = p.getX(i),
      y = p.getY(i),
      z = p.getZ(i)
    // Break the regular outline but move all copies of a vertex together.
    const k = 1 + 0.19 * Math.sin(5 * x + 11 * y + 37 * z)
    p.setXYZ(i, k * x - 0.09 * z, Math.min(0.33, k * y), k * z + 0.15 * x)
    const v = 0.43 + 0.55 * (y + 0.5) + 0.18 * Math.sin(4 * x + 0.38)
    c.fill(v, 3 * i, 3 * i + 3)
  }
  g.setAttribute('color', new THREE.BufferAttribute(c, 3))
  g.scale(1, 0.53, 0.72)
  g.computeVertexNormals()
  return g
}

export function groundFlora(ground, quality, seed = 1) {
  const group = new THREE.Group()
  group.name = 'Leaf litter, clover and seed heads'
  const radius = quality === 'smooth' ? 5 : quality === 'high' ? 11 : 8
  const step = 1.45
  const range = Math.ceil(radius / step) + 1
  const limit = quality === 'smooth' ? 1250 : 4500
  // A bed can have forty chips per square metre plus gravel, a verge
  // several clustered seed heads per plant. Cover the full high-quality
  // circle so the iteration order cannot evict a nearby object.
  const capacity =
    quality === 'high'
      ? [14600, 9600, 2450, 650, 8600, 2100, 26000]
      : [limit, limit, 1100, 470, 1200, 1550, limit]
  const geometries = [
    fallenLeaf(true),
    fallenLeaf(),
    whiteClover(547, false),
    whiteClover(357, true),
    seedHeads(),
    branch(),
    pebble(),
  ]
  const eye = new THREE.Vector3(1e9)
  const batches = geometries.map((geometry, type) => {
    const living = type >= 2 && type <= 4
    const sway = {
      vpars: NOISE + WIND + 'uniform vec3 uShadowEye;',
      vertex: `
        vec3 transformed=position;
        vec3 foot=instanceMatrix[3].xyz;
        float t=1.-smoothstep(${(radius * 0.72).toFixed(3)},${radius}.,distance(uShadowEye,foot));
        ${
          living
            ? `
          vec2 bend=uWind.xy*(.29*gust(foot.xz)+.032*uWind.z*sin(uTime*3.1+foot.x*2.7));
          vec3 a=instanceMatrix[0].xyz,b=instanceMatrix[2].xyz;
          vec2 local=vec2(dot(a.xz,bend)/dot(a,a),dot(b.xz,bend)/dot(b,b));
          transformed.xz+=local*length(instanceMatrix[1].xyz)*position.y*position.y;`
            : ''
        }
        transformed*=t;`,
    }
    const material = join(
      new THREE.MeshStandardMaterial({
        roughness: type < 2 ? 0.78 : 0.92,
        vertexColors: true,
        side: THREE.DoubleSide,
        defines: living ? { STANDARD: '', W_LEAF: '' } : { STANDARD: '' },
      }),
      {
        vpars: sway.vpars + 'varying vec2 vTissue; varying vec2 vScatter;',
        vertex: sway.vertex + 'vTissue=uv; vScatter=foot.xz;',
        fpars: 'varying vec2 vTissue; varying vec2 vScatter;',
        albedo:
          type < 2
            ? `
        float y=vTissue.y;
        float x=abs(vTissue.x);
        float tissue=vnoise(vTissue*vec2(3.63,8.15)+vScatter);
        float fold=1.-smoothstep(.015,.052+fwidth(x),x);
        float vascular=1.-smoothstep(.014,.12+fwidth(y),abs(fract(y*12.-x*.84+x*x*.43)-.5));
        diffuseColor.rgb*=.63+.48*tissue+.41*fold+.14*vascular;
        diffuseColor.rgb*=mix(vec3(.55,.39,.25),vec3(1.),smoothstep(.03,.39,tissue));
        diffuseColor.rgb*=1.-.31*smoothstep(.69,.98,x*tissue);`
            : type === 2 || type === 3
              ? `
        float chevron=abs(vTissue.y-.56+.16*abs(vTissue.x));
        diffuseColor.rgb*=1.+.31*(1.-smoothstep(.022,.073+fwidth(chevron),chevron));`
              : '',
        tint: living ? 'vec3 wLeaf=diffuseColor.rgb*vec3(.58,.64,.38);' : '',
        bump: 'if(normal.z<0.)normal=-normal;',
        ao: 'reflectedLight.indirectDiffuse*=.68; reflectedLight.directSpecular*=.12; reflectedLight.indirectSpecular*=.08;',
      },
      'litter' + type + '-' + radius,
    )
    const mesh = new THREE.InstancedMesh(geometry, material, capacity[type])
    mesh.count = 0
    mesh.receiveShadow = true
    mesh.castShadow = quality !== 'smooth'
    if (mesh.castShadow)
      mesh.customDepthMaterial = join(
        new THREE.MeshDepthMaterial({ depthPacking: THREE.RGBADepthPacking, side: THREE.DoubleSide }),
        sway,
        'litter-shadow' + Number(living) + '-' + radius,
      )
    mesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage)
    mesh.frustumCulled = false
    group.add(mesh)
    return mesh
  })
  const { height, dist } = ground
  const fairway = ground.mown ?? dist.fairway
  const cells = new Map()
  const q = new THREE.Quaternion(),
    rot = new THREE.Quaternion(),
    N = V(0, 1, 0),
    scale = V(1, 1, 1)
  const up = 0.083
  function cell(i, j) {
    const x0 = i * step,
      z0 = j * step,
      x = x0 + 0.5 * step,
      z = z0 + 0.5 * step
    const items = []
    if (dist.green(x, z) < -1.2 || dist.road(x, z) < -1.4 || dist.water(x, z) < -1.25) return items
    const r = dice(seed + Math.imul(i, 748691) + Math.imul(j, 6120391))
    const { data, width: n } = ground.uniforms.uCanopy.value.image
    const a = Math.max(Math.abs(x), Math.abs(z)) < 380 ? 0 : 1
    const span = a ? 5200 : 768
    const X = clamp(Math.floor((x / span + 0.5) * n), 0, n - 1),
      Z = clamp(Math.floor((z / span + 0.5) * n), 0, n - 1)
    const m = (n * n * a + Z * n + X) * 4
    const shade = 1 - data[m] / 255,
      root = 1 - data[m + 2] / 255
    const clump = vnoise(x * 0.69 + seed, z * 0.96)
    const bed = dist.bed(x, z) < 0.06
    const green = dist.green(x, z) < 0.66
    const cut = fairway(x, z)
    const trimmed = green || cut < 0.15 || dist.tee(x, z) < 0.18
    const edge = 1 - soft(0.03, 1.64, Math.min(dist.path(x, z), dist.road(x, z)))
    const shore = 1 - soft(0.21, 1.59, dist.water(x, z))
    const tree = clamp(shade * 2.17 + root + 0.25 * bed)
    const loose = clamp(tree * 0.96 + clump * 0.28 + shore * 0.38)
    const rough = (!trimmed || root > 0.195) && !bed
    function place(type, x, z, len, width, tint, tall) {
      if (
        dist.road(x, z) < -0.031 ||
        dist.water(x, z) < 0.27 ||
        dist.green(x, z) < 0.17 ||
        dist.bunker(x, z) < -0.08
      )
        return
      const path = dist.path(x, z)
      if (path < -0.135 && (type > 1 || r() > 0.12)) return
      const plant = type >= 2 && type <= 4
      if (plant && Math.min(dist.tee(x, z), fairway(x, z), path, dist.bed(x, z), dist.green(x, z) - 1) < 0.17)
        return
      const h = height(x, z)
      N.set(height(x - up, z) - height(x + up, z), 2 * up, height(x, z - up) - height(x, z + up)).normalize()
      if (N.y < 0.58) return
      q.setFromUnitVectors(Y, N)
      rot.setFromAxisAngle(Y, r() * 2 * Math.PI)
      q.multiply(rot)
      // Curl and folded margins keep the tips visible. The petiole should
      // be buried in the turf rather than balancing on a blade tip.
      const lift = plant
        ? -0.005
        : type === 6
          ? 0.019 * len
          : path < 0 || bed
            ? 0.001
            : type < 2
              ? 0.001 + (trimmed ? 0.002 : 0.008) * (1 - root) * (0.28 + 0.72 * r())
              : 0.003
      scale.set(len, tall ?? len * (plant ? 1 : 0.66 + 0.66 * r()), width)
      if (type < 2 && Math.min(fairway(x, z), dist.tee(x, z)) < 0.13) scale.y *= 0.43
      const mat = new THREE.Matrix4().compose(V(x, h + lift, z), q, scale)
      const color = tint.multiplyScalar((0.7 + r() * 0.53) * (1 - 0.43 * shade))
      items.push({ type, mat, color })
    }
    const dark = C('#392418'),
      light = C('#ac8247')
    const leaves =
      step *
      step *
      (trimmed
        ? 0.019 + tree * (0.69 + 13 * root + 3 * clump * clump)
        : tree * (6 + 26 * clump ** 2) + 0.057 + 2 * shore + edge * 0.37)
    for (let k = 0, n = Math.floor(leaves + r()); k < n; k++) {
      const X = x0 + step * r(),
        Z = z0 + step * r()
      const kind = r()
      const len = 0.036 + 0.119 * r() ** 1.21
      const tint = dark.clone().lerp(light, r() ** 2)
      if (r() < 0.08) tint.lerp(C('#819040'), 0.57)
      if (kind < 0.089) place(5, X, Z, len * 1.62, len * 1.47, dark.clone())
      else place(kind < 0.68 ? 0 : 1, X, Z, len, len * (0.64 + 0.77 * r()), tint)
    }
    if (rough) {
      const count = Math.floor(r() + step * step * (clump ** 3 * 5.1 + 0.23 * shore) * (1 - 0.89 * root))
      for (let k = 0; k < count; k++) {
        const d = 0.092 + 0.074 * r()
        const X = x0 + step * r(),
          Z = z0 + step * r()
        place(r() < 0.102 ? 3 : 2, X, Z, d, d * (0.67 + 0.77 * r()), white.clone())
      }
    }
    if (cut > -0.98 && !bed && !green) {
      // Loosely clustered escaped shoots. Some roots carry immature green
      // spikes, a few carry several dry heads on visibly different stalks.
      const edge = 1 - soft(0.47, 2.58, cut)
      const lawn = ground.plan.lawn(x, z) > 0.5
      const amount =
        (0.41 + clump * clump * (lawn ? 2.21 : 3.5) + shore * 0.37 + edge * 1.79) * (1 - 0.89 * root)
      for (let k = 0, n = Math.floor(r() + step * step * amount); k < n; k++) {
        const X = x0 + step * r(),
          Z = z0 + step * r()
        const reach = (0.057 + 0.091 * r() ** 1.67) * (lawn ? 1 : 2.31)
        const hue = C('#83a94e').lerp(C('#fffad7'), r() ** 0.66)
        const count = 1 + Math.floor(3.5 * r() ** 3)
        for (let l = 0; l < count; l++) {
          const d = reach * (1 - 0.12 * l + 0.16 * r())
          place(
            4,
            X + (r() - 0.5) * 0.053,
            Z + (r() - 0.5) * 0.053,
            d * (0.74 + 0.85 * r()),
            d * (0.65 + 0.91 * r()),
            hue.clone(),
            d,
          )
        }
      }
    }
    const grit = (edge * 1.09 + shore * 1.36 + bed * 0.48) * (0.32 + clump * clump * 14) + 0.31 * loose
    for (let k = 0, n = Math.floor(grit + r()); k < n; k++) {
      const X = x0 + step * r(),
        Z = z0 + step * r(),
        d = 0.009 + 0.058 * r() ** 2
      if (Math.min(dist.water(X, Z), dist.path(X, Z), dist.bed(X, Z), dist.road(X, Z)) > 1.02) continue
      if (Math.min(fairway(X, Z), dist.tee(X, Z)) < 0.12 && dist.path(X, Z) > 0.26) continue
      place(6, X, Z, d, d * (0.43 + 0.88 * r()), C('#413731').lerp(C('#b9a894'), r() ** 2))
    }
    if (dist.bed(x, z) < 1.21) {
      // A top layer of splintered bark sits across the finer mulch.
      const n = Math.floor(step * step * (12 + 28 * clump))
      for (let k = 0; k < n; k++) {
        const X = x0 + step * r(),
          Z = z0 + step * r(),
          d = 0.019 + 0.077 * r() ** 1.24
        if (dist.bed(X, Z) > 0.04) continue
        place(
          6,
          X,
          Z,
          d,
          d * (0.17 + 0.34 * r()),
          C('#2c1910').lerp(C('#955f35'), r() ** 2),
          d * (0.22 + 0.42 * r()),
        )
      }
    }
    return items
  }
  function update(cam, up) {
    const p = cam.position
    group.visible = up < radius * 1.55
    if (!group.visible || eye.distanceToSquared(p) < 0.24) return
    eye.copy(p)
    const ox = Math.floor(p.x / step),
      oz = Math.floor(p.z / step)
    for (const batch of batches) batch.count = 0
    for (const [key, c] of cells) {
      if (Math.abs(c.i - ox) > range + 1 || Math.abs(c.j - oz) > range + 1) cells.delete(key)
    }
    for (let j = oz - range; j <= oz + range; j++)
      for (let i = ox - range; i <= ox + range; i++) {
        if (((i + 0.5) * step - p.x) ** 2 + ((j + 0.5) * step - p.z) ** 2 > (radius + 2) ** 2) continue
        const key = i * 65536 + j
        if (!cells.has(key)) cells.set(key, { i, j, plants: cell(i, j) })
        for (const { type, mat, color } of cells.get(key).plants) {
          // Keep the half-metre band covered between CPU refreshes.
          const a = mat.elements
          if ((a[12] - p.x) ** 2 + (a[13] - p.y) ** 2 + (a[14] - p.z) ** 2 > (radius + 0.56) ** 2) continue
          const b = batches[type]
          if (b.count >= b.instanceMatrix.count) continue
          b.setMatrixAt(b.count, mat)
          b.setColorAt(b.count++, color)
        }
      }
    for (const b of batches) {
      b.visible = b.count > 0
      if (b.visible)
        for (const attr of [b.instanceMatrix, b.instanceColor]) {
          attr.clearUpdateRanges()
          attr.addUpdateRange(0, b.count * attr.itemSize)
          attr.needsUpdate = true
        }
    }
  }
  return { group, update }
}
