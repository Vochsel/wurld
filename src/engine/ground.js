// The lie of the land. Measured heights are shaped by what's laid on them (greens, bunkers, tees, roads, creeks)
// at two scales, kept as textures, and drawn as one mesh that gets finer towards the viewer.
import * as THREE from 'three'
import { reader, field, chaikin, resample, fillPolygon } from './geo.js'
import { filmTerrain, terrainLevels } from './terrain-lod.js'
import { G, join, clamp, lerp, soft, fbm } from './shared.js'
import { drainage } from './drainage.js'
import { RAIN_RINGS } from './rain.js'
import { TURF, CLOSE_OBJECTS, CONTACT } from './turf.js'
import { sward, impressions } from './sward.js'
import { tiles } from './tiles.js'
import { wornRoad } from './masonry.js'

const D = 6,
  SD = 4 // how far out distances are worked out, and kept in the textures
// Small channels retain the surveyed waterline and a common toe. Where
// a high bank meets the channel, ease the climb into the surrounding
// ground. Paths, pads and playable areas keep their original grade.
export function sideBank(h, level, distance, offset, clearance) {
  const d = distance + offset
  if (d < 0) return level - 0.12 - 0.51 * soft(0, -0.85, d)
  const toe = level - 0.12 + d * 0.69
  const grade = lerp(toe, h, soft(0.42, 2.25, d))
  if (d <= 0.42 || h - level <= 2.8 || clearance <= 0.4) return grade
  const cut = soft(2.8, 4.45, h - level) * soft(0.4, 2.34, clearance) * soft(5.62, 4.25, d)
  const run = d - 0.74 * offset * soft(0.42, 1, d)
  const cap = level - 0.12 + 0.69 * run + (run - 0.42) * (0.62 + 0.045 * run)
  return grade - Math.max(0, grade - cap) * cut
}

// Offline camera checks need exactly the same graded surface as the
// player. Stop before generating the canvas textures and display mesh.
export function gradeTerrain(geo, plan) {
  const near = reader(geo.parts.near),
    far = reader(geo.parts.far),
    canopy = reader(geo.parts.canopy)
  const edge = near.span / 2
  const raw = (x, z) => {
    const e = Math.max(Math.abs(x), Math.abs(z)),
      k = soft(edge - 90, edge - 8, e)
    return k >= 1 ? far.cubic(x, z) : k <= 0 ? near.cubic(x, z) : lerp(near.cubic(x, z), far.cubic(x, z), k)
  }
  // ---- ways with a height of their own
  const along = (l, step, f) => {
    const p = resample(chaikin(l, 2, false), step)
    return { l: p, v: f(p) }
  }
  const smooth = (v, n) => {
    for (; n--;) v = v.map((x, i) => (v[Math.max(0, i - 1)] + x * 2 + v[Math.min(v.length - 1, i + 1)]) / 4)
    return v
  }
  const roads = plan.roads.map((r) => ({
    ...r,
    ...along(r.l, 5, (p) =>
      smooth(
        p.map(([x, z]) => raw(x, z) + (r.lift || 0.1)),
        12,
      ),
    ),
  }))
  const paths = plan.paths.map((r) => ({
    ...r,
    ...along(r.l, 3, (p) =>
      smooth(
        p.map(([x, z]) => (r.grade ? r.grade(x, z, raw(x, z)) : raw(x, z) + (r.lift ?? 0.05))),
        4,
      ),
    ),
  }))
  const creeks = plan.creeks.map((r) => ({
    ...r,
    ...along(r.l, 4, (p) => {
      // water only runs downhill: the lowest ground so far, eased
      const v = p.map(([x, z]) => {
        let m = raw(x, z)
        for (let a = 0; a < 8; a++)
          m = Math.min(m, raw(x + Math.cos(a * 0.785) * r.w * 1.2, z + Math.sin(a * 0.785) * r.w * 1.2))
        return m - r.sink
      })
      const flip = v[0] < v.at(-1)
      if (flip) v.reverse()
      let lo = Infinity
      for (let i = 0; i < v.length; i++) v[i] = lo = Math.min(lo, v[i])
      if (flip) v.reverse()
      return smooth(v, 10)
    }),
  }))
  for (const p of plan.ponds) {
    let best = 1e9
    for (const c of creeks)
      if (c.main)
        c.l.forEach((q, i) => {
          const d = Math.hypot(q[0] - p.at[0], q[1] - p.at[1])
          if (d < best) {
            best = d
            p.level = c.v[i]
          }
        })
  }
  const greens = plan.greens.map((g) => ({ ...g, base: raw(...g.at) }))
  const tees = plan.tees.map((t) => {
    let s = 0
    for (const p of t.l) s += raw(...p)
    return { ...t, base: Math.max(s / t.l.length, raw(...t.at)) + (t.lift ?? 0.3) }
  })
  const closest = (L, x, z) => {
    let b = L[0],
      d = 1e9
    for (const g of L) {
      const q = (g.at[0] - x) ** 2 + (g.at[1] - z) ** 2
      if (q < d) {
        d = q
        b = g
      }
    }
    return b
  }

  function tier(span, n) {
    const A = (l) => field(span, n, D).areas(l.map((p) => p.l)),
      s = span / n,
      o = -span / 2 + s / 2
    const green = A(greens),
      fairway = A(plan.fairways),
      bunker = A(plan.bunkers),
      tee = A(tees),
      mulch = A(plan.beds),
      pond = A(plan.ponds),
      pad = A(plan.pads),
      paved = A([
        ...plan.pads.filter((q) => q.paved),
        ...paths.filter((r) => r.footprint).map((r) => ({ l: r.footprint })),
      ]),
      parked = A(plan.pads.filter((q) => q.park))
    const road = field(span, n, D).lines(roads),
      path = field(span, n, D).lines(paths),
      creek = field(span, n, D + 6).lines(creeks.filter((c) => c.main)),
      burn = field(span, n, D).lines(creeks.filter((c) => !c.main))
    const lawnMask = plan.lawnArea && fillPolygon(new Uint8Array(n * n), plan.lawnArea, span, n)
    const H = near.raster(span, n),
      maskBytes = new Uint8Array(n * n * 8),
      a = maskBytes.subarray(0, n * n * 4),
      b = maskBytes.subarray(n * n * 4),
      enc = (d) => clamp(127.5 - (d / SD) * 127.5, 0, 255)
    for (let j = 0, k = 0; j < n; j++)
      for (let i = 0; i < n; i++, k++) {
        const x = o + i * s,
          z = o + j * s
        let h = Math.max(Math.abs(x), Math.abs(z)) < edge - 90 ? H[k] : raw(x, z)
        const lawn = Math.min(fairway[k], green[k], tee[k]),
          field_ = lawnMask ? lawnMask[k] : plan.lawn(x, z)
        // rolling ground a course is shaped with
        if (field_ > 0)
          h +=
            field_ *
            (0.55 * (fbm(x * 0.045 + 3, z * 0.045, 2) - 0.5) + 0.22 * (fbm(x * 0.13, z * 0.13 + 9, 2) - 0.5))
        if (road.d[k] < D) h = lerp(h, road.v[k] - 0.02 * Math.max(0, road.d[k]), soft(4.5, 0.2, road.d[k]))
        if (path.d[k] < 2.2) h = lerp(h, path.v[k], soft(2.2, 0.1, path.d[k]))
        if (green[k] < D) {
          const g = closest(greens, x, z),
            u = (x - g.at[0]) * g.dir[0] + (z - g.at[1]) * g.dir[1]
          h = lerp(h, g.base + g.lift + g.shape(u, x, z), soft(6, 0.4, green[k]))
        }
        if (tee[k] < 2.4) h = lerp(h, closest(tees, x, z).base, soft(2.4, 0.15, tee[k]))
        if (pad[k] < D) {
          const p = closest(plan.pads, x, z)
          h = lerp(
            h,
            p.surface?.(x, z) ?? p.y ?? (p.y = raw(...p.at) + (p.lift || 0)),
            soft(p.ease || 3, 0.1, pad[k]),
          )
        }
        if (plan.grade) h = plan.grade(x, z, h)
        if (bunker[k] < 2.5) {
          const q = bunker[k] + (fbm(x * 0.5, z * 0.5, 2) - 0.5) * 0.35
          h +=
            q < 0
              ? -0.12 - 0.85 * soft(0, -2.4, q) + 0.05 * Math.sin(x * 1.3 + z) * soft(-0.5, -2, q)
              : 0.16 * Math.exp(-((q / 0.8) ** 2)) - 0.28 * soft(0.35, 0, q)
        }
        if (mulch[k] < 1.5) h += 0.22 * soft(0.6, -2.2, mulch[k])
        // creeks: a bed, then a bank up to whatever the ground is doing
        if (creek.d[k] < D + 6) {
          const d = Math.max(
              creek.d[k] + (fbm(x * 0.16, z * 0.16, 3) - 0.5) * 3.2,
              1.2 - lawn + (lawn > 3 ? -99 : 0),
            ),
            L = creek.v[k]
          h =
            d < 0
              ? L - 0.15 - 0.95 * soft(0, -3, d)
              : lerp(L - 0.15 + d * 0.62, Math.max(h, L + 0.45), soft(0.4, 5.5, d))
        }
        if (burn.d[k] < D) {
          const offset = (fbm(x * 0.6, z * 0.6, 2) - 0.5) * 0.7
          const clear = Math.min(lawn, pad[k], paved[k], path.d[k], road.d[k], bunker[k])
          h = sideBank(h, burn.v[k], burn.d[k], offset, clear)
        }
        if (pond[k] < D) {
          const p = plan.ponds[0],
            d = pond[k]
          h =
            d < 0
              ? Math.min(h, p.level - 0.15 - 1.3 * soft(0, -4, d))
              : lerp(p.level - 0.15 + d * 0.5, h, soft(0.5, 5, d))
        }
        H[k] = h
        const wet = Math.min(creek.d[k], burn.d[k] + 0.3, pond[k])
        if (burn.d[k] < 1.1) {
          green[k] = Math.max(green[k], 1.1 - burn.d[k])
          fairway[k] = Math.max(fairway[k], 1.1 - burn.d[k])
        }
        const c = k * 4
        a[c] = enc(green[k])
        a[c + 1] = enc(fairway[k])
        a[c + 2] = enc(bunker[k])
        a[c + 3] = enc(tee[k])
        b[c] = enc(Math.max(Math.min(path.d[k], paved[k]), 0.6 - burn.d[k]))
        b[c + 1] = enc(Math.min(road.d[k], parked[k]))
        b[c + 2] = enc(mulch[k])
        b[c + 3] = enc(wet)
      }
    // A continuous mowing pass can span several source polygons. Apply
    // that outline only to the material. Elevation and distance queries
    // used for placing trees, actors and structures retain the input map.
    let original
    if (plan.mown) {
      const mown = A(plan.mown)
      original = new Uint8Array(n * n)
      for (let k = 0; k < mown.length; k++) {
        original[k] = a[4 * k + 1]
        a[4 * k + 1] = enc(Math.max(mown[k], burn.d[k] < 1.1 ? 1.1 - burn.d[k] : -D))
      }
    }
    const height = new THREE.DataTexture(H, n, n, THREE.RedFormat, THREE.FloatType)
    height.magFilter = height.minFilter = THREE.LinearFilter
    height.needsUpdate = true
    // Two slices share one sampler to stay below WebGL2's 16 fragment texture units.
    const masks = new THREE.DataArrayTexture(maskBytes, n, n, 2)
    masks.minFilter = THREE.LinearMipmapLinearFilter
    masks.magFilter = THREE.LinearFilter
    masks.generateMipmaps = true
    masks.anisotropy = 4
    masks.needsUpdate = true
    return { span, n, H, a, b, original, read: reader({ data: H, shape: [n], span }), height, masks }
  }
  const play = tier(768, 2048),
    mid = tier(1600, 1024)
  const height = (x, z) => {
    const e = Math.max(Math.abs(x), Math.abs(z))
    return e < 376 ? play.read.linear(x, z) : e < 780 ? mid.read.linear(x, z) : far.cubic(x, z)
  }
  const mask =
    (t, mown = false) =>
    (x, z) => {
      const T = Math.max(Math.abs(x), Math.abs(z)) < 380 ? play : mid
      const i = clamp(Math.floor((x / T.span + 0.5) * T.n), 0, T.n - 1)
      const j = clamp(Math.floor((z / T.span + 0.5) * T.n), 0, T.n - 1)
      const k = j * T.n + i
      const value = t === 1 && T.original && !mown ? T.original[k] : (t < 4 ? T.a : T.b)[k * 4 + (t % 4)]
      return ((127.5 - value) / 127.5) * SD
    }
  const dist = Object.fromEntries(
    ['green', 'fairway', 'bunker', 'tee', 'path', 'road', 'bed', 'water'].map((k, i) => [k, mask(i)]),
  )
  return {
    far, canopy, play, mid,
    surface: { height, dist, mown: mask(1, true), raw, creeks, roads, paths, greens, tees },
  }
}

export function makeGround(geo, plan, seed = 1, quality = 'high', film = false) {
  const { far, canopy, play, mid, surface } = gradeTerrain(geo, plan)
  const { height } = surface

  // ---- what covers the wider country: canopy height, and which way the mower went
  // Height and forest cover share a sampler. Keeping both in metres
  // leaves room for root contact on devices with 16 texture units.
  const cw = reader(geo.parts.cover)
  const mow = sward(plan, seed, 384, quality !== 'smooth', drainage(play))
  const N = far.n,
    terrain = new Float32Array(N * N * 2)
  for (let j = 0; j < N; j++)
    for (let i = 0; i < N; i++) {
      const x = ((i + 0.5) / N - 0.5) * far.span,
        z = ((j + 0.5) / N - 0.5) * far.span
      const k = j * N + i
      terrain[2 * k] = geo.parts.far.data[k] * (geo.parts.far.scale ?? 1)
      terrain[2 * k + 1] = canopy.linear(x, z)
    }
  const farH = new THREE.DataTexture(terrain, N, N, THREE.RGFormat, THREE.FloatType)
  farH.magFilter = farH.minFilter = THREE.LinearFilter
  farH.needsUpdate = true
  const T = tiles(1024, seed)
  const uniforms = {
    uRootSoil: { value: null },
    uRootOrigin: { value: null },
    uCanopy: { value: null },
    uPlay: { value: play.height },
    uMid: { value: mid.height },
    uFar: { value: farH },
    uPlayMasks: { value: play.masks },
    uMidMasks: { value: mid.masks },
    uFarSpan: { value: far.span },
    uSward: { value: mow },
    uTiles: { value: T.albedo },
    uBumps: { value: T.normal },
    uEye: { value: new THREE.Vector3() },
    uLift: { value: 0 },
  }
  // An opening smaller than a survey cell belongs to the visible surface.
  // Omit the nearest one from both the bed and its blades. This leaves the
  // height sampler continuous for feet, walking and rolling a ball up to it.
  const openings = []
  uniforms.uBallContact = { value: new THREE.Vector4(0, 0, 0, 0) }
  uniforms.uTeeContact = { value: new THREE.Vector4(0, 0, 0, 0) }
  uniforms.uTeeAxis = { value: new THREE.Vector3(0, 1, 0) }
  uniforms.uPinContact = { value: new THREE.Vector4(0, 0, 0, 0) }
  uniforms.uOpening = { value: new THREE.Vector3() }
  const open = (x, z, radius) => openings.push(new THREE.Vector3(x, z, radius))
  const marks = quality === 'smooth' ? null : impressions(mow)
  uniforms.uMarkOrigin = { value: marks?.origin ?? new THREE.Vector3() }

  // ---- the mesh: square patches, each blending into the next size up before it meets it
  const Q = quality === 'high' ? 32 : quality === 'smooth' ? 18 : 24,
    grid = new THREE.InstancedBufferGeometry(),
    P = [],
    I = []
  for (let j = 0; j <= Q; j++) for (let i = 0; i <= Q; i++) P.push(i / Q, 0, j / Q)
  for (let j = 0; j < Q; j++)
    for (let i = 0; i < Q; i++) {
      const a = j * (Q + 1) + i,
        b = a + 1,
        c = a + Q + 1,
        d = c + 1
      I.push(a, c, b, b, c, d)
    }
  grid.setAttribute('position', new THREE.Float32BufferAttribute(P, 3))
  grid.setIndex(I)
  const K = 2.7
  function patches(capacity) {
    const patch = new THREE.InstancedBufferAttribute(new Float32Array(capacity * 4), 4)
    patch.setUsage(THREE.DynamicDrawUsage)
    grid.setAttribute('patchAt', patch)
    return patch
  }
  let patch = patches(1500)
  let fixed = null
  const vpars =
    GROUND +
    `attribute vec4 patchAt;
    varying vec3 vW;
    vec3 lay(vec2 u){
      vec2 p=patchAt.xy+u*patchAt.z;
      float merge;
      if(patchAt.w<0.){
        float d=length(vec3(p.x-uEye.x,uEye.y,p.y-uEye.z));
        merge=smoothstep(${(K * 1.62).toFixed(3)}*patchAt.z,${(K * 1.98).toFixed(3)}*patchAt.z,d);
      }else{
        int edge=int(patchAt.w);
        bool joinX=(u.x==0.&&(edge&1)!=0)||(u.x==1.&&(edge&2)!=0);
        bool joinZ=(u.y==0.&&(edge&4)!=0)||(u.y==1.&&(edge&8)!=0);
        merge=joinX||joinZ?1.:0.;
      }
      vec2 g=round(u*${Q}.);
      p-=mod(g,2.)*merge*patchAt.z/${Q}.;
      return vec3(p.x,groundAt(p),p.y);
    }`
  const material = join(
    new THREE.MeshStandardMaterial({ roughness: 1 }),
    {
      uniforms,
      vpars: 'uniform vec3 uEye;\n' + vpars,
      normal: 'vec3 laid=lay(position.xz); vW=laid; vec3 objectNormal=vec3(0.,1.,0.);',
      vertex: 'vec3 transformed=laid;',
      fpars: GROUND + SURFACE + CLOSE_OBJECTS,
      albedo: `
      Surface sf=surface(vW);
      vec2 delta=vW.xz-uOpening.xy;
      if(dot(delta,delta)<uOpening.z*uOpening.z)discard;
      diffuseColor.rgb=sf.c;`,
      rough: 'roughnessFactor=sf.r;',
      bump: 'normal=normalize((viewMatrix*vec4(sf.n,0.)).xyz);',
      ao:
        `#if NUM_DIR_LIGHTS > 0
          float against=max(0.,-dot(geometryViewDir,directLight.direction));
          reflectedLight.directDiffuse+=sunLight*diffuseColor.rgb*sf.scatter*RECIPROCAL_PI*
            vec3(1.08,1.,.52)*against*against*against;
        #endif
        reflectedLight.indirectDiffuse*=sf.ao;
        reflectedLight.indirectSpecular*=sf.ao*sf.spec*sf.sky;
        reflectedLight.directSpecular*=sf.spec;` + CONTACT,
    },
    'ground',
  )
  const mesh = new THREE.Mesh(grid, material)
  if (film)
    mesh.userData.prepareFilm = (poses) => {
      fixed = filmTerrain(poses, height, far.span)
      if (fixed && fixed.length > patch.count) {
        grid.dispose()
        patch = patches(fixed.length)
      }
    }
  mesh.frustumCulled = false
  mesh.receiveShadow = true
  mesh.castShadow = true
  mesh.customDepthMaterial = new THREE.ShaderMaterial({
    uniforms,
    vertexShader:
      'uniform vec3 uEye;\n' +
      vpars +
      'void main(){ gl_Position=projectionMatrix*viewMatrix*vec4(lay(position.xz),1.); }',
    fragmentShader: '#include <packing>\nvoid main(){ gl_FragColor=packDepthToRGBA(gl_FragCoord.z); }',
    side: THREE.DoubleSide,
  })
  const box = new THREE.Box3(),
    fr = new THREE.Frustum(),
    pv = new THREE.Matrix4()
  function update(cam) {
    const e = uniforms.uEye.value
    e.set(
      cam.position.x,
      clamp(cam.position.y - height(cam.position.x, cam.position.z), 0, 230),
      cam.position.z,
    )
    marks?.update(cam.position, G.uTime.value)
    let closestOpening = 38 ** 2
    const opening = uniforms.uOpening.value.set(0, 0, 0)
    for (const o of openings) {
      const d = (o.x - e.x) ** 2 + (o.y - e.z) ** 2
      if (d < closestOpening) {
        opening.copy(o)
        closestOpening = d
      }
    }
    if (opening.z > 0)
      uniforms.uPinContact.value.set(opening.x, height(opening.x, opening.y), opening.y, 0.0086)
    else uniforms.uPinContact.value.w = 0
    fr.setFromProjectionMatrix(pv.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse))
    let n = 0
    const visit = (x, z, S, level, edges = -1) => {
      box.min.set(x, -6, z)
      box.max.set(x + S, 200, z + S)
      if (!fr.intersectsBox(box)) return
      if (level) {
        const dx = Math.max(x - e.x, 0, e.x - x - S)
        const dz = Math.max(z - e.z, 0, e.z - z - S)
        if (Math.hypot(dx, dz, e.y) < K * S) {
          const h = S / 2
          visit(x, z, h, level - 1)
          visit(x + h, z, h, level - 1)
          visit(x, z + h, h, level - 1)
          visit(x + h, z + h, h, level - 1)
          return
        }
      }
      if (n < patch.count) patch.setXYZW(n++, x, z, S, edges)
    }
    if (fixed) {
      for (const tile of fixed) visit(tile.x, tile.z, tile.size, 0, tile.edges)
    } else visit(-far.span / 2, -far.span / 2, far.span, terrainLevels)
    grid.instanceCount = n
    patch.clearUpdateRanges()
    patch.addUpdateRange(0, n * 4)
    patch.needsUpdate = true
  }
  // how high the hills' shadow reaches, over the whole valley
  const CN = 384,
    CS = 3600,
    ceil = new Float32Array(CN * CN),
    ceilMap = new THREE.DataTexture(ceil, CN, CN, THREE.RedFormat, THREE.FloatType)
  ceilMap.magFilter = ceilMap.minFilter = THREE.LinearFilter
  const TN = 400,
    top = new Float32Array(TN * TN),
    TS = 7200
  for (let j = 0; j < TN; j++)
    for (let i = 0; i < TN; i++) {
      const x = ((i + 0.5) / TN - 0.5) * TS,
        z = ((j + 0.5) / TN - 0.5) * TS
      top[j * TN + i] = far.linear(x, z) + canopy.linear(x, z) * 0.75
    }
  const topAt = reader({ data: top, shape: [TN], span: TS }).linear
  function shadeHills() {
    const s = G.uSun.value,
      l = Math.hypot(s.x, s.z) || 1e-6,
      ux = s.x / l,
      uz = s.z / l,
      up = Math.max(0.012, s.y / l)
    for (let j = 0; j < CN; j++)
      for (let i = 0; i < CN; i++) {
        const x = ((i + 0.5) / CN - 0.5) * CS,
          z = ((j + 0.5) / CN - 0.5) * CS
        let m = -1e3
        for (let t = 45; t < 2400 && t * up < 190; t *= 1.13)
          m = Math.max(m, topAt(x + ux * t, z + uz * t) - t * up)
        ceil[j * CN + i] = m
      }
    ceilMap.needsUpdate = true
    G.uCeilSpan.value = CS
    return ceilMap
  }
  return {
    ...surface,
    horizonHeight: (x, z) => (Math.max(Math.abs(x), Math.abs(z)) < 760 ? height(x, z) : far.linear(x, z)),
    canopy: canopy.linear,
    cover: cw.linear,
    uniforms,
    mesh,
    update,
    open,
    press: marks?.press,
    shadeHills,
    ponds: plan.ponds,
    plan,
  }
}
// heights as a shader sees them
export const GROUND = /* glsl */ `
uniform sampler2D uPlay, uMid, uFar; uniform float uFarSpan;
float groundAt(vec2 p){ float e=max(abs(p.x),abs(p.y)); if(e<379.) return texture2D(uPlay,p/768.+.5).r; float m=texture2D(uMid,p/1600.+.5).r; if(e<760.) return m; return mix(m,texture2D(uFar,p/uFarSpan+.5).r,smoothstep(760.,795.,e)); }
`
const SURFACE = /* glsl */ `
precision highp sampler2DArray;
uniform sampler2DArray uPlayMasks, uMidMasks; uniform sampler2DArray uTiles, uBumps; uniform vec3 uEye; varying vec3 vW;
${TURF}
${RAIN_RINGS}
${wornRoad.glsl}
uniform sampler2DArray uCanopy;
uniform float uDeck;
struct Surface { vec3 c, n, sky; float r, ao, spec, scatter; };
// Trace only the exposed water. The real crown heights and the survey
// give a low, dark reflected treeline at grazing angles. The ray cone
// widens with distance and smooths the skyline in wind and rain.
vec3 wetSky(vec3 w,vec3 normal,float slope){
  vec3 ray=reflect(normalize(w-cameraPosition),normal);
  float shade=0.,d=2.97;
  for(int i=0;i<13;i++){
    vec3 q=w+ray*d;
    float e=max(abs(q.x),abs(q.z));
    bool near=e<378.;
    vec2 uv=near?q.xz/768.+.5:q.xz/5200.+.5;
    vec4 crown=1.-textureLod(uCanopy,vec3(uv,near?0.:1.),near?log2(1.+.056*d):1.);
    float base=near?textureLod(uPlay,uv,0.).r:e<777.?textureLod(uMid,q.xz/1600.+.5,0.).r:textureLod(uFar,q.xz/uFarSpan+.5,0.).r;
    float cone=.13+d*slope;
    float y=q.y-base+.16;
    float solid=smoothstep(-cone,cone,-y);
    if(crown.r>.045){
      // The canopy field has a rounded top, a narrower contact mark
      // under the trunk and a dark core where crowns overlap. Leave
      // open air beneath an isolated crown in the mirrored silhouette.
      vec2 branch=(q.xz+q.y*vec2(.57,-.82))*.036;
      vec2 leaf=textureLod(uSward,vec3(branch,1.),log2(1.+cone*1.8)).ra;
      float tuft=dot(leaf-.5,vec2(.6,.4));
      float cover=crown.r+.108*tuft;
      float h=51.*crown.a*smoothstep(.049,.258,cover);
      float stem=max(smoothstep(.12,.42,crown.b),smoothstep(.398,.44,crown.r));
      float apron=.39*(1.-smoothstep(.36,.59,crown.r));
      float top=smoothstep(-cone,cone,h*(.96+.33*tuft)-y);
      float bottom=smoothstep(-cone,cone,y-h*(apron-.38*tuft));
      float leaves=mix(.72,.96,smoothstep(.06,.37,cover))+.21*tuft;
      solid=max(solid,top*max(stem,bottom*min(1.,leaves)));
    }
    shade=max(shade,solid*(1.-.21*smoothstep(94.,615.,d)));
    // Beyond the detailed tree line, step across whole stands.
    d*=d<106.?1.485:1.96;
    if(shade>.948||q.y-w.y>105.)break;
  }
  // Undo the compensation for diffuse light in the shared sky probe.
  vec3 air=1./(1.+vec3(.397,0.,-.284)*smoothstep(.12,.68,uDeck));
  return air*mix(vec3(1.),vec3(.071,.102,.081),shade);
}
// Advect two offset phases, hiding the restart at the trough of each
// envelope. Water follows the local gradient while a fine wind crosses
// the quiet centres of pools. Filter before the ripples become subpixel.
vec2 wetRipple(vec2 p,vec2 flow,float px){
  if(px>.11)return vec2(0.);
  vec2 drift=.34*flow+.041*uWind.xy*uWind.z;
  vec2 t=fract(vec2(.0,.5)+uTime*.57);
  float lod=log2(max(1.,px*161.));
  vec2 a=textureLod(uSward,vec3(.42*(p-drift*t.x),1.),lod).ga;
  vec2 b=textureLod(uSward,vec3(.42*(p-drift*t.y)+.452,1.),lod).ga;
  float strength=(.032+.085*length(flow))*(1.-smoothstep(.03,.11,px));
  return (mix(a,b,abs(2.*t.x-1.))-.5)*strength;
}
// Compute derivatives before branching. Each pixel now fetches only the
// strata it can see, while retaining the correct mip across a boundary.
vec2 planeX,planeY;
const mat2 turn=mat2(.829,-.559,.559,.829);
vec4 tile(vec2 p,float k,float layer,float blend){
  vec2 a=planeX/k,b=planeY/k;
  vec4 x=textureGrad(uTiles,vec3(p/k,layer),a,b);
  vec4 y=textureGrad(uTiles,vec3((turn*p*.61+.37)/k,layer),turn*a*.61,turn*b*.61);
  return mix(x,y,blend);
}
vec2 bump(vec2 p,float k,float layer,float blend){
  vec2 a=planeX/k,b=planeY/k;
  vec2 x=textureGrad(uBumps,vec3(p/k,layer),a,b).xy*2.-1.;
  vec2 y=textureGrad(uBumps,vec3((turn*p*.61+.37)/k,layer),turn*a*.61,turn*b*.61).xy*2.-1.;
  return mix(x,y*turn,blend);
}
float in_(float v){ return (.5-v)*8.; } // metres from the edge, below zero inside
float cut(float d,float aa){ return 1.-smoothstep(-aa,aa,d); }
float swath(float d,float radius,float footprint){
  float f=radius+footprint;
  return (1.-smoothstep(max(0.,radius-footprint),f,abs(d)))*min(1.,1.44*radius/f);
}
// Convert screen-space height differences to a local surface slope. The
// same calculation handles a rip in the turf and a rut above a bunker.
vec2 slopeAt(vec2 p,float f){
  vec2 u=dFdx(p),v=dFdy(p);
  float det=u.x*v.y-u.y*v.x;
  vec2 q=vec2(v.y,-v.x)*dFdx(f)+vec2(-u.y,u.x)*dFdy(f);
  return q*sign(det)/max(1.e-11,abs(det));
}
Surface surface(vec3 w){
  Surface s; vec2 p=w.xz; float far=length(cameraPosition-w), e=max(abs(p.x),abs(p.y)); bool fine=e<379.; vec2 uv=fine?p/768.+.5:p/1600.+.5;
  vec4 a=fine?texture(uPlayMasks,vec3(uv,0.)):texture(uMidMasks,vec3(uv,0.)), b=fine?texture(uPlayMasks,vec3(uv,1.)):texture(uMidMasks,vec3(uv,1.)); if(e>780.){ a=vec4(0.); b=vec4(0.); }
  vec4 land=texture2D(uFar,p/uFarSpan+.5), mo=maintenance(p);
  float st=fine?.375:e<760.?1.6:18.8; vec3 n=normalize(vec3(groundAt(p-vec2(st,0.))-groundAt(p+vec2(st,0.)),2.*st,groundAt(p-vec2(0.,st))-groundAt(p+vec2(0.,st))));
  float px=max(fwidth(p.x)+fwidth(p.y),.004), aa=max(.02,px*.6), tex=1.-smoothstep(12.,75.,far), mix2=smoothstep(.35,.65,vnoise(p*.23));

  float rag=(vnoise(p*3.1)-.5)*.16+(vnoise(p*11.)-.5)*.07*tex;
  float dg=in_(a.r)+rag*.5, df=in_(a.g)+rag, dt=in_(a.a), dp=in_(b.r)+rag*.5, dr=in_(b.g)+rag, dm=in_(b.b)+rag, dw=in_(b.a)+rag*2.;
  // ---- turf
  // Preserve world scale within each cut. On close-mown turf, use short
  // clippings below the standing blades. Blend the samples at the edge
  // rather than stretching UVs across the boundary.
  float trim=1.-smoothstep(-.04,.29,min(dt,min(df,dg-1.)));
  float clipped=1.-smoothstep(-.09,.12,dg);
  planeX=dFdx(p);
  planeY=dFdy(p);
  vec4 t1=vec4(0.,0.,0.,.5);
  vec2 b1=vec2(0.);
  if(far<33.){
    if(trim<1.){
      t1=tile(p,.936,0.,mix2);
      b1=bump(p,.936,0.,mix2);
    }
    if(trim>0.&&clipped<1.){
      t1=mix(t1,tile(p,.481,0.,mix2),trim);
      b1=mix(b1,bump(p,.481,0.,mix2),trim);
    }
    if(clipped>0.){
      t1=mix(t1,tile(p,.19,0.,mix2),clipped);
      b1=mix(b1,bump(p,.19,0.,mix2),clipped);
    }
  }
  float blade=mix(.5,t1.a,1.-smoothstep(5.,30.,far));
  float lawn=mo.b;

  vec2 dir=normalize(mo.rg*2.-1.+1e-4),side=vec2(-dir.y,dir.x),vd=normalize(cameraPosition.xz-p+1e-3);
  float kf=cut(df,aa+.05),kt=cut(dt,aa+.019);
  float kc=cut(dg-.89,aa+.13), kg=cut(dg,aa+.052+smoothstep(15.,86.,far)*.28);
  // Sample contact and skylight at the root itself. Interpolating from
  // a coarse tile lets dark patches slide over roots as the grid changes.
  vec3 visibility=mix(texture(uCanopy,vec3(p/768.+.5,0.)).rgb,
    texture(uCanopy,vec3(p/5200.+.5,1.)).rgb,smoothstep(349.,383.,e));
  float root=rootShadow(p);
  float open=visibility.b*(1.-.78*root);
  float rain=rainfall(p);
  Turf field=growing(p,mo,kf,dt,kg,dp,dr,dw,open,vd,rain);
  float big=field.broad,midn=field.middle,small=field.tuft;
  vec2 bed=p+vec2(.47*midn+1.31*big,.89*big-.56*midn);
  planeX=dFdx(bed);
  planeY=dFdy(bed);
  float stipple=tile(bed,26.,0.,.39).a;
  vec2 folds=bump(bed,7.,0.,mix2);
  planeX=dFdx(p);
  planeY=dFdy(p);
  vec3 c=field.tone;
  float ruff=.91,spec=.5;
  vec3 tn=vec3(b1*mix(.71,.469,trim)*(1.-smoothstep(7.,33.,far)),1.);
  // Narrow finishing passes around the cut, with the outside tyre
  // flattening the slope at the mouth of each pass.
  float centre=in_(a.g)+.35*rag;
  float rimAA=max(.035,.61*fwidth(centre));
  vec2 outward=slopeAt(p,in_(a.g));
  outward/=max(.51,length(outward));
  float edge=swath(centre+.57,.51,rimAA+.051);
  float fringe=swath(centre-.69,.58,rimAA+.125);
  float furrow=swath(centre-.103,.074,rimAA);
  float fringeLight=dot(vec2(-outward.y,outward.x),vd);
  float footprint=(1.-smoothstep(.32,1.23,rimAA))*smoothstep(.87,1.49,dg)*(1.-kt)*lawn;
  c*=1.+footprint*(fringe*(-.029+.042*fringeLight)-edge*(.021+.046*fringeLight)-.156*furrow);
  tn.xy+=outward*.079*(furrow-.33*fringe)*footprint;
  vec3 apron=mix(fairway(big,midn),vec3(.029,.068,.017),.82)*(1.+.023*field.stripe);
  c=mix(c,apron,kc*(1.-kg));
  float lane2=dot(p,dir)/.57, lane3=dot(p,side)/.57;
  float chk=sin(lane2*3.14159+.41*field.fold)*(1.-smoothstep(.15,.6,fwidth(lane2)))*.51+
    cos(lane3*3.14159+.27*field.tuft)*(1.-smoothstep(.15,.6,fwidth(lane3)))*.49;
  c*=1.+.042*chk*(.38+.62*field.direction)*kg;
  // Ball marks are small scattered dents. The surrounding growth heals
  // first. Only a few pale flecks are visible across a whole green.
  float mark=smoothstep(.785,.936,field.speck*.76+field.tuft*.24)*kg;
  c=mix(c,vec3(.129,.097,.044),mark*.52);
  tn.xy+=.0013*clamp(slopeAt(p,mark),vec2(-58.),vec2(58.));
  tn.xy*=mix(1.,.62,kg); ruff=mix(ruff,.856,kg);
  // Low stubble between living blades and a shallow recess of exposed
  // thatch, sand and volcanic soil where the club has lifted the sod.
  vec4 earth=vec4(.38);
  vec2 soilBump=vec2(0.);
  if(root>.0||field.wear>.015||field.thatch>.025||dw<1.48){
    earth=tile(p,.81,3.,mix2);
    soilBump=bump(p,.81,3.,mix2);
  }
  // Preserve the broader colour as the leaf texture descends the mip
  // chain. Normalise the sRGB blade field by its mean in linear space.
  vec3 fibre=clamp(t1.rgb*vec3(5.43,3.66,19.3),vec3(.19),vec3(1.77));
  c*=mix(.73,1.29,blade)*(.917+.166*small);
  c*=mix(vec3(1.),fibre,(.56-.184*kg)*(1.-smoothstep(5.,26.,far)));
  float surface=clamp(field.wear*(.61+.57*field.speck+.24*earth.a),0.,1.)*(1.-smoothstep(72.,209.,far));
  vec3 soil=mix(vec3(.048,.031,.016),vec3(.161,.114,.052),earth.a);
  float fill=smoothstep(.061,.36,field.fill+.143*(field.tuft-.5));
  vec3 plug=mix(soil*(.69+.55*earth.a),vec3(.326,.307,.255)*(.67+.61*blade),fill);
  c=mix(c,plug,smoothstep(.14,.638,surface));
  c*=1.-.17*surface-.23*smoothstep(.11,.41,surface)*(1.-smoothstep(.4,.91,surface));
  tn.xy+=soilBump*(surface*.49+.73*field.thatch);
  tn.xy+=.0081*clamp(slopeAt(p,field.tear),vec2(-34.),vec2(34.));
  float collar=swath(dg-1.33,.206,.121+aa);
  c*=1.-.086*collar-.143*swath(dg-.053,.062,.021+aa);
  float outer=centre+.162*(midn-.5)+.044*(small-.5);
  float roll=swath(outer-.54,.098,.041+rimAA)+.73*swath(outer-1.45,.099,.043+rimAA);
  // The finishing pass around a curved edge catches light differently
  // to the cut alongside it. The inner wheel is more heavily loaded.
  float bite=swath(outer+.79,.72,rimAA+.118);
  float turn=swath(outer-1.93,.71,rimAA+.21);
  float nap=field.direction*field.stripe;
  float lift=.36+.37*field.stand+.59*midn;
  c*=1.+footprint*lift*((bite*(.079*fringeLight-.067*nap)-.077*turn*fringeLight)-.136*roll);
  // The curved clean-up pass follows the outside of each cut. Moist
  // stems lie darker on one side and show their silvery backs on the other.
  float moisture=.29+.44*field.moisture+.39*midn;
  float halfCut=swath(outer-1.39,1.26,.19+rimAA);
  float headland=swath(outer+1.09,1.13,.16+rimAA);
  c*=1.+footprint*moisture*(halfCut*(.018-.167*fringeLight)+headland*(.119*fringeLight-.028));
  float skirt=swath(dg-1.69,.77,aa+.204);
  float drop=swath(dg-.041,.194,aa+.056);
  c*=1.-moisture*(.075*skirt+.119*drop);
  // A low early sun picks up dew concentrated around wetter roots.
  float dew=(1.-smoothstep(.18,.67,uSun.y))*smoothstep(-.1,.21,uSun.x)*lawn*field.moisture*
    (1.-uWet)*(.61+.39*field.stand);
  c*=1.+lawn*(1.-kg)*(1.-smoothstep(.16,.58,uSun.y))*vec3(.362,.268,.176);
  c=mix(c,c*vec3(1.053,1.104,1.194),dew);
  ruff*=1.-.21*dew;
  // The clump normals outlive individual blades. Distinct lengths and
  // broken contours along the grain of the rough remain visible aloft.
  float course=(1.-.72*kf)*(1.-.84*kg);
  // On the short cut, groups of sheaths are visible well beyond the
  // distance at which a blade can fill a pixel. Use a second scale of the
  // clipped-leaf relief, retaining its anisotropic pixel footprint.
  if(far<26.){
    vec4 tips=tile(p,1.51,0.,.19+.62*mix2);
    float pile=(tips.a-.48)*2.31+1.4*(blade-.48)+.57*(tips.g-.269);
    float detail=smoothstep(.57,1.85,far)*(1.-smoothstep(9.,26.,far));
    c*=1.+clamp(pile,-.49,.69)*detail*(1.-.68*surface)*(1.-.59*kg)*(.71+.29*uWet);
  }
  tn.xy+=folds*(.17+.43*course)*smoothstep(2.,15.,far)*(1.-smoothstep(.1,.49,px));
  c*=1.+(.533+.294*course-.27*kg)*(stipple-.49)*smoothstep(2.,13.,far);
  tn.xy+=vec2(field.fold-.5,small-.5)*(.13+.21*course)*(1.-smoothstep(.1,.72,px));
  tn.xy+=dir*(field.stripe*.029*kf+field.lane*.018*trim)*(1.-kg)*(1.-edge);
  c*=1.-.12*field.thatch;
  // The bottom of a stand receives less diffuse light than the tips.
  // Let the effective area approach full cover as the tips become subpixel.
  float depth=mix(.33,.24,trim)*(1.-.36*kg)*(1.-surface);
  c*=1.-depth*(1.-smoothstep(.81,7.4-kg*4.9,far));
  float top=smoothstep(.04,.57,dot(n,normalize(cameraPosition-w)));
  c*=1.-uWet*(.12+.17*rain)*top*trim*(1.-.79*kg);
  vec2 compression=pressure(p);
  c*=1.-(.18+.13*uWet)*length(compression)*(1.-surface);
  tn.xy+=.22*compression;
  float grass=1.;
  // ---- forest: its floor when you're in it, its roof from far away
  float wood=smoothstep(3.,7.,land.g)*(1.-smoothstep(0.,.35,lawn)); float wide=smoothstep(520.,900.,max(length(p),e));
  float floor_=max(wood,max((1.-mo.a)*.85,(1.-visibility.b)*1.41)*(1.-max(.18*kf,max(kg,kt)))); floor_*=smoothstep(.28,.6,floor_+(midn-.5)*.6);
  if(floor_>0.&&wide<1.){
    vec4 t2=tile(p,2.3,2.,mix2);
    c=mix(c,mix(vec3(.023,.033,.013),t2.rgb*vec3(.17,.24,.2),.68),floor_*(1.-wide)); tn=mix(tn,vec3(bump(p,2.3,2.,mix2)*.9*tex,1.),floor_*(1.-wide));
  }
  if(wood*wide>0.){
    float cr=vnoise(p*.13)*.55+vnoise(p*.29+3.)*.45; vec3 roof=mix(vec3(.012,.027,.009),vec3(.047,.086,.027),smoothstep(.2,.8,cr))*(.75+.5*big); c=mix(c,roof,wood*wide); n=normalize(n+vec3(vnoise(p*.19)-.5,0.,vnoise(p*.19+9.)-.5)*1.3*wood*wide);
  }
  // ---- sand, mulch, paths, road, wet edges
  float rawSand=sandEdge(in_(a.b),n.y);
  float db=rawSand+rag*.6;
  float ks=cut(db+.028*(field.speck-.5),aa);
  float rakePx=fwidth(dot(p,side)),lipPx=fwidth(rawSand);
  vec2 lipAcross=slopeAt(p,in_(a.b));
  if(ks>0.){
    // A broad rake pass contains many fine tines. The last finishing pass
    // follows the bunker lip. Fine channels break up in damp compact sand.
    vec4 q=tile(p,.67,1.,mix2);
    float raw=rawSand;
    float along=dot(p,dir),across=dot(p,side);
    float pass=(across+.081*vnoise(p*.37)+.107*sin(.467*along)+.005*field.fold)/.461;
    float tines=pass*20.+.115*(small-.5)+.024*(q.b-.5);
    float fringeTines=(raw+.017*field.fold)/.024;
    float centre=smoothstep(.36,1.23,-raw+.32*midn-.13);
    float finished=smoothstep(.061,.32,-db);
    float rake=sin(6.283185*tines)*(1.-smoothstep(.19,.68,rakePx*43.38));
    float border=sin(6.283185*fringeTines)*(1.-smoothstep(.19,.71,lipPx/.024));
    float pitted=smoothstep(.583,.833,.57*small+.29*field.speck+.14*stipple);
    float depth=finished*tex*mix(.23,1.,smoothstep(.28,.62,small+.42*(midn-.5)))*(1.-.91*pitted);
    float groove=mix(border,rake,centre)*depth;
    float lane=exp(-pow(abs(fract(pass)-.5)/.055,2.))*centre*depth*(1.-smoothstep(.04,.33,rakePx/.461));
    vec3 sd=vec3(.47,.436,.364)*(.64+.62*q.a)*(.74+.51*midn);
    sd*=mix(vec3(.65,.58,.49),vec3(1.),smoothstep(.04,.63,-db+.091*(small-.5)));
    sd*=.76+.41*q.g+.24*(small-.5)-.142*lane+.067*groove+.18*(field.speck-.5);
    sd*=1.-.17*pitted-.25*uWet*(.225+.34*q.a);
    float silt=smoothstep(.061,.33,.36+db+.094*(field.stand-.5));
    sd=mix(sd,vec3(.135,.082,.043)*(.41+q.r),silt*.71);
    c=mix(c,sd,ks);
    vec2 grain=bump(p,.67,1.,mix2)*tex*.86;
    grain+=mix(lipAcross,side,centre)*groove*.156+dir*.035*lane;
    tn=mix(tn,vec3(grain,1.),ks);
    ruff=mix(ruff,.962,ks);
    grass*=1.-ks;
  }
  float lip=smoothstep(-.04,.05,db)*(1.-smoothstep(.05,.56,db));
  c*=1.-.49*lip*(1.-ks);
  c*=1.-.56*smoothstep(.031,.197,1.-n.y)*(1.-smoothstep(.12,.93,db))*(1.-ks);
  // Open bark beds with a shallow cut edge. Rain darkens the hollows
  // and bleached slivers collect on top of the coarser wood chips.
  float km=cut(dm+.041*(field.speck-.5),aa)*smoothstep(-.09,.34,dp)*smoothstep(.03,.23,min(dt,dg));
  if(dm<.24+aa){
    vec4 q=tile(p,1.78,2.,mix2);
    vec4 layers=tile(p,6.93,2.,1.-mix2);
    float scuff=.37*big+.24*midn+.22*layers.a+.17*vnoise(p*1.51);
    float grey=smoothstep(.23,.69,scuff+.39*(layers.g-.45)+.12*(q.r-.52));
    vec3 mu=mix(vec3(.061,.027,.014),vec3(.163,.123,.095),grey);
    float fleck=.41+.69*q.a+.51*(layers.a-.48)+.70*q.g+.39*(field.speck-.45);
    mu*=clamp(fleck,.32,2.1)*(.81+.39*midn)*(.95-uWet*.4);
    mu+=vec3(.074,.064,.045)*smoothstep(.57,.91,.61*layers.g+.39*q.a);
    mu*=.68+.32*smoothstep(.0,.3+aa,-dm);
    c=mix(c,mu,km);
    c*=1.-.48*swath(dm-.04,.061,aa)*smoothstep(0.,.42,dp);
    vec2 litter=bump(p,1.78,2.,mix2)*tex+.56*bump(p,6.93,2.,1.-mix2);
    tn=mix(tn,vec3(litter,1.),km);
    ruff=mix(ruff,.94,km);
    grass*=1.-km;
  }
  // Match the broken bitumen on bridge decks. Stones collect along the
  // margins, tyres polish narrow lanes, water stays in shallow hollows.
  float kp=cut(dp+.043*(field.speck-.5),aa),kr=cut(dr+.077*(field.speck-.5),aa);
  float paved=max(kp,kr);
  if(paved>0.){
    vec4 q=tile(p,1.13,3.,mix2);
    float wash=.48*small+.38*vnoise(p*3.63)+.14*field.speck;
    float worn=swath(dp+.592+.16*(midn-.5),.103,.148+aa);
    worn=mix(worn,swath(abs(dr+3.)-.95,.208,.28+aa),kr);
    float margin=mix(dp,dr,kr)+.197*(wash-.5);
    float edge=smoothstep(-.331,.024,margin);
    float cracks=0.;
    if(px<.022)cracks=crack(p)*(1.-smoothstep(.004,.022,px));
    float pool=uWet*smoothstep(.47,.76,.52*wash+.37*midn+.11*q.a+.093*worn);
    vec3 co=vec3(.08,.079,.079)*(.68+.76*q.a)*(.69+.54*midn)*(.55+.91*wash+.39*(q.r-.166));
    co=mix(co,vec3(.061,.036,.017)*(.33+1.59*q.a),edge*smoothstep(.32,.7,wash));
    co*=1.-.31*edge-.117*worn-.62*cracks;
    co*=1.-.27*uWet-.28*pool;
    vec2 grit=bump(p,1.13,3.,mix2)*tex*(.45+.36*edge-.26*pool);
    c=mix(c,co,paved);
    tn=mix(tn,vec3(grit,1.),paved);
    ruff=mix(ruff,.912-.141*worn-.47*pool,paved);
    spec=mix(spec,.783+.21*pool,paved);
    grass*=1.-paved;
  }
  float verge=dr+.51*(small-.5)+.177*(field.speck-.5);
  float shoulder=smoothstep(0.,.1,dr)*(1.-smoothstep(.18,.72,verge));
  c=mix(c,vec3(.153,.113,.074)*(.49+earth.a+.25*blade),shoulder*.63);
  // Washed gravel protrudes through the fine sediment. Lower down the
  // bank a damp band extends past the intersection with the water.
  float mud=(1.-smoothstep(.3,1.47,dw))*(1.-max(kg,kf)*.9);
  if(dw<1.48){
    vec4 q=tile(p,1.91,3.,mix2);
    float bank=(1.-smoothstep(.51,1.12,dw+rag+.15*(midn-.5)))*(1.-max(kg,kf))*(1.-kp);
    float deposit=max(mud,bank);
    float wash=1.-smoothstep(.216,.914,dw+.38*(field.stand-.5)+.19*(earth.a-.42));
    float chip=smoothstep(.46,.71,q.a+.16*(field.tuft-.5));
    vec3 silt=mix(vec3(.017,.011,.007),vec3(.092,.057,.024),earth.a);
    vec3 gravel=mix(vec3(.011,.009,.008),vec3(.083,.068,.048),smoothstep(.047,.36,q.g));
    silt=mix(silt,gravel,chip)*(.3+1.46*q.a)*(.73+.55*field.fold);
    silt*=1.-wash*(.62-.123*chip);
    c=mix(c,silt,deposit);
    tn.xy+=deposit*(soilBump*.68+bump(p,1.91,3.,mix2)*.84);
    ruff=mix(ruff,.816-.198*wash+.084*chip,deposit);
    spec=mix(spec,.394+.137*wash,deposit);
    grass*=1.-deposit;
  }
  // The steep faces reveal red volcanic soil. Use the two vertical
  // projections of the stone grain so it retains scale on a cut bank.
  float bare=(1.-smoothstep(.51,.78,n.y+.26*(field.fold-.5)+.21*(field.stand-.5)))*(1.-wood)*(1.-paved)*(1.-ks);
  vec2 rise=vec2(dFdx(w.y),dFdy(w.y));
  if(bare>.001) {
    vec4 x=textureGrad(uTiles,vec3(w.zy*.64,3.),vec2(planeX.y,rise.x)*.64,vec2(planeY.y,rise.y)*.64);
    vec4 z=textureGrad(uTiles,vec3(w.xy*.64,3.),vec2(planeX.x,rise.x)*.64,vec2(planeY.x,rise.y)*.64);
    float rock=mix(z.a,x.a,smoothstep(.15,.79,abs(n.x)));
    vec2 axis=vec2(.56,-.81);
    vec2 uv=(p+w.y*axis)*.087;
    vec4 fleck=textureGrad(uSward,vec3(uv,1.),(planeX+rise.x*axis)*.087,(planeY+rise.y*axis)*.087);
    float run=.53*field.fold+.29*midn+.18*fleck.g;
    float stain=smoothstep(.35,.71,run+.27*(rock-.5));
    vec3 face=mix(vec3(.037,.019,.009),vec3(.12,.068,.043),stain)*(.37+1.19*rock);
    float moss=smoothstep(.31,.67,.49*fleck.r+.23*fleck.a+.28*midn-.27*(run-.5)+.13*uWet);
    vec3 growth=mix(vec3(.013,.026,.006),vec3(.071,.096,.026),fleck.g)*(.47+.96*fleck.b);
    face=mix(face,growth,moss);
    c=mix(c,face,bare*(1.-mud));
  }
  // Weathered loam in the narrow gaps between roots. This extends
  // slightly into the grass so the junction is never a sharp line.
  float print=smoothstep(.12,.71,root+.19*(earth.a-.5)+.17*(field.tuft-.5));
  c=mix(c,soil*vec3(.64,.59,.66)*(.4+1.3*earth.a),print);
  c*=mix(.56,1.,visibility.b)*(1.-.68*root);
  s.c=c; tn.xy*=1.-smoothstep(49.,151.,far); vec3 tx=normalize(vec3(n.y,-n.x,0.)), tz=cross(tx,n); s.n=normalize(n*tn.z+tx*tn.x+tz*tn.y); s.r=mix(ruff,ruff*(.7+.086*grass),uWet);
  s.ao=mix(mix(.72,1.,blade),1.,1.-grass)*mix(1.,.42,max(wood*(1.-wide),(1.-mo.a)*.8)); s.ao*=mix(.28,1.,visibility.r)*mix(.25,1.,open); s.spec=mix(spec,mix(.129,.086,kg)+.021*uWet,grass*(1.-surface*.52));
  // At a low sun, blades on a slope transmit warm light through their
  // tips even when the mat is nearly edge-on. Match the live shoots
  // as their geometry merges into the clipped leaves.
  s.scatter=.142*grass*(1.-.72*kg)*(1.-.72*top)*(1.-min(1.,floor_))*
    (1.-.52*uWet)*(1.-.45*trim);
  s.sky=vec3(1.);
  if(uWet>.52&&fine&&dw>0.){
    // The shiny undersides of flattened blades catch the sky on
    // alternating cuts. From above, more of the dark stems show
    // through the wet mat between passes.
    float nap=.5+.5*field.stripe*field.direction;
    float grade=dot(n.xz,vd);
    float down=smoothstep(.061,.211,-grade);
    float hillside=smoothstep(.053,.216,grade)+.63*down;
    float soaked=grass*lawn*(1.-max(kg,kt))*smoothstep(.52,.96,uWet);
    float swept=soaked*hillside*(1.-.72*kf);
    s.c*=wetBank(grade,kf*grass,kg,kt,rain);
    s.spec+=.197*swept*nap;
    s.spec+=.093*soaked*kf*(1.-top)*nap*(1.-down);
    s.r*=1.-.227*swept*nap;
    Runoff runoff=pooled(p,field,kg,max(kf,kt),kt,paved,rain,n.y);
    // On close-cut, saturated turf a shallow continuous film forms
    // below the tops of the blades before distinct pools appear.
    // Broaden its reflection along the short fairway and green cuts.
    float sheen=(.26+.74*runoff.damp)*smoothstep(.67,.96,uWet)
      *grass*max(.58*kf,kg)*(1.-.8*surface)*(1.-.58*top);
    s.spec+=.211*sheen;
    s.r*=1.-.341*sheen;
    float stream=runoff.stream;
    float exposed=1.-max(max(km,ks*.93),max(print,wood));
    float film=max(runoff.pool,.73*stream)*exposed;
    s.c*=1.-.121*runoff.damp*exposed*(1.-.93*kg);
    if(film>.001){
      vec2 flow=runoff.direction*stream;
      vec2 eddy=vec2(field.stand-.5,field.tuft-.5)*.029;
      vec2 tilt=rainRings(p,flow,px)+wetRipple(p,flow,px)+eddy*(.44+rain)+n.xz*stream*.5;
      vec3 normal=normalize(vec3(tilt.x,1.,tilt.y));
      s.sky=mix(s.sky,wetSky(w,normal,.031+.029*rain+.027*stream),film);
      s.c*=1.-film*(.251+.455*paved);
      s.n=normalize(mix(s.n,normal,film));
      s.spec=mix(s.spec,.388+.216*paved,film);
      s.r=mix(s.r,.128+.063*rain+.059*field.tuft,film);
      s.ao=mix(s.ao,.36+.64*open,film);
    }
  }
  return s;
}
`
