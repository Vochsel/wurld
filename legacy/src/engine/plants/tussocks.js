// The rushes grow in fans. The inner blades stand tall, older outer
// blades twist and curl down. Keep their paths and the flowering stalks
// independent of the number of leaves and subdivisions rendered.
import * as THREE from 'three'
import { clamp, dice, G, join, lerp, NOISE, WIND } from '../shared.js'
import { holdDetail } from '../film-path.js'

const vector = (...p) => new THREE.Vector3(...p)
const color = (c) => new THREE.Color(c)
const middleBlades = 86
function tuft(count, steps) {
  const positions = [],
    normals = [],
    colors = [],
    blades = [],
    index = []
  const dull = color('#264520'),
    fresh = color('#708e47'),
    straw = color('#8d6239')
  const add = (p, n, c, k, edge, t, age, head) => {
    const id = positions.length / 3
    positions.push(p.x, p.y, p.z)
    normals.push(n.x, n.y, n.z)
    colors.push(c.r * k, c.g * k, c.b * k)
    blades.push(edge, t, age, head)
    return id
  }
  const strip = (i) => index.push(i - 2, i - 1, i, i, i - 1, i + 1)
  for (let slot = 0; slot < count; slot++) {
    // Sample the full middle tier at a coprime stride. Its first blades
    // alone leave out the highest seed head and most of the long leaves.
    const i = steps === 2 ? (slot * 55) % middleBlades : slot
    const r = dice(81127 + i * 731)
    const fan = i % 5,
      angle = fan * 1.257
    const radius = Math.sqrt(r())
    const flowering = i === 2 || i === 7 || i === 19 || i === 51
    const a = angle + (r() - 0.5) * 3.6
    const length = (flowering ? 0.98 + r() * 0.14 : 1.19 - 0.347 * radius) * (0.69 + 0.55 * r())
    const tilt = flowering ? 0.074 : 0.069 + 0.36 * radius + 0.22 * r()
    const bend = flowering ? 0.17 + 0.32 * r() : radius ** 1.37 * (1.02 + 1.99 * r()) + 0.26 * r()
    const curl = r() - 0.5,
      twist = (r() - 0.5) * 1.55,
      age = 0.51 * radius + 0.49 * r()
    const tint = dull.clone().lerp(fresh, r() * 0.94)
    if (flowering) tint.lerp(straw, 0.37 + r() * 0.41)
    const width = (flowering ? 0.00338 : 0.0033 + 0.0069 * r()) * (304 / count) ** 0.695
    const side = vector(-Math.sin(a), 0, Math.cos(a))
    const cross = vector(),
      dir = vector(),
      n = vector()
    const v = vector(
      Math.cos(a) * radius * 0.144 + 0.112 * Math.cos(angle),
      -0.113,
      Math.sin(a) * radius * 0.144 + 0.103 * Math.sin(angle),
    )
    const breakAt = flowering ? 1.9 : 0.54 + r() * 0.76
    const broken = breakAt > 1 ? 0 : 0.76 + r() * 0.57
    let previous, prevBack
    // Integrate the centre line in twelve equal increments for all LODs.
    for (let j = 0; j <= 12; j++) {
      const t = j / 12,
        arc = tilt + t ** 1.32 * bend + Math.max(0, t - breakAt) * broken
      const azimuth = a + curl * t
      dir.set(Math.sin(arc) * Math.cos(azimuth), Math.cos(arc), Math.sin(arc) * Math.sin(azimuth))
      if (j > 0) v.addScaledVector(dir, length / 12)
      if (j % (12 / steps)) continue
      cross.copy(side).applyAxisAngle(dir, curl * t * 2.42 + twist)
      n.crossVectors(dir, cross).normalize()
      if (n.y < 0) n.multiplyScalar(-1)
      n.y += 0.228
      n.normalize()
      const w = width * (flowering ? 0.95 - t * t * 0.28 : 1.04 - t ** (3.37 + broken))
      const shade = lerp(0.34, 1, t ** 1.27) * (0.71 + radius * 0.41)
      const id = positions.length / 3
      for (const sign of [-1, 1]) {
        const point = v.clone().addScaledVector(cross, sign * w)
        const N = n
          .clone()
          .addScaledVector(cross, 0.54 * sign)
          .normalize()
        add(point, N, tint, shade, sign, t, age, flowering ? 1 : 0)
      }
      if (j) index.push(previous, previous + 1, id, id, previous + 1, id + 1)
      previous = id
      if (flowering && steps > 2) {
        const back = add(v.clone().addScaledVector(n, -w), cross, tint, shade, -1, t, age, 1)
        add(v.clone().addScaledVector(n, w), cross, tint, shade, 1, t, age, 1)
        if (j) index.push(prevBack, prevBack + 1, back, back, prevBack + 1, back + 1)
        prevBack = back
      }
    }
    if (!flowering) continue
    // A spray of small ochre bracts, with crossed branches at the base.
    // Dry heads have a slightly longer, paler central spike.
    const ochre = straw.clone().lerp(color('#cdaf77'), r() * 0.78)
    const base = v.clone().addScaledVector(dir, -0.131)
    const branches = steps >= 6 ? 11 : steps > 2 ? 3 : 1
    for (let j = 0; j < branches; j++) {
      const a = j * 2.417
      const point = base.clone().addScaledVector(dir, 0.113 * r())
      const b = vector(Math.cos(a), 0, Math.sin(a))
      const spread = 0.015 + r() * 0.037,
        rise = 0.019 + r() * 0.071
      const w = (0.0049 + r() * 0.0029) * (steps < 6 ? 1.54 : 1)
      for (let k = 0; k <= 3; k++) {
        const axis = point
          .clone()
          .addScaledVector(b, (spread * k) / 3)
          .addScaledVector(dir, (rise * k) / 3)
        const side = vector(-Math.sin(a), 0.05, Math.cos(a)).multiplyScalar([0.18, 0.98, 0.67, 0.08][k] * w)
        const normal = b.clone().setY(0.73).normalize()
        const id = add(axis.clone().sub(side), normal, ochre, 0.44 + 0.19 * k, -1, k / 3, age, 2)
        add(axis.add(side), normal, ochre, 0.53 + 0.18 * k, 1, k / 3, age, 2)
        if (k) strip(id)
      }
    }
  }
  const g = new THREE.BufferGeometry()
  for (const [name, values] of Object.entries({
    position: positions,
    normal: normals,
    color: colors,
    blade: blades,
  }))
    g.setAttribute(name, new THREE.Float32BufferAttribute(values, name === 'blade' ? 4 : 3))
  g.setIndex(index)
  return g
}
const deformation = {
  vpars:
    NOISE +
    WIND +
    `
    attribute vec4 blade,habit;
    varying vec4 vBlade;
    varying vec2 vWear;`,
  vertex: `
    vec3 transformed=position;
    vec3 root=instanceMatrix[3].xyz;
    float ai=blade.z*8.43+habit.z*12.57;
    float f=max(0.,position.y),t=blade.y;
    float flex=f*f;
    // Instance yaw varies. Resolve the shared world wind in this fan's
    // local frame before the model transform, including its shadow pass.
    vec2 wind=vec2(dot(uWind.xy,normalize(instanceMatrix[0].xz)),dot(uWind.xy,normalize(instanceMatrix[2].xz)));
    vec2 breeze=wind*gust(root.xz)*.15;
    float spread=habit.x+.21*sin(ai);
    transformed.xz*=spread;
    transformed.xz+=flex*(breeze+habit.yz+.014*sin(2.6*uTime+root.z+ai));
    transformed.y*=1.34-.34*spread;
    if(blade.w>.5 && blade.z+habit.w<.955)transformed*=.19;
    vBlade=blade;
    vWear=vec2(f,smoothstep(.731,.833,blade.z+.24*habit.w));`,
}
function foliage() {
  return join(
    new THREE.MeshStandardMaterial({
      roughness: 0.87,
      vertexColors: true,
      side: THREE.DoubleSide,
      defines: { STANDARD: '', W_LEAF: '' },
    }),
    {
      ...deformation,
      fpars: NOISE + 'varying vec4 vBlade; varying vec2 vWear; uniform float uWet;',
      tint: `
      float x=vBlade.x,t=vBlade.y,age=vBlade.z,stalk=step(.51,vBlade.w);
      float close=1.-smoothstep(.37,1.9,fwidth(x));
      float vein=1.-smoothstep(.015,.194,abs(x));
      float edge=smoothstep(.66,.986,abs(x));
      float lines=.5+.5*cos(21.*x+age*42.);
      float freckles=vnoise(vec2(x*3.7,t*83.+age*249.));
      float desiccate=vWear.y*(1.-stalk);
      float tawny=max(desiccate*(.28+.72*t),smoothstep(.891,1.,t+.108*age-.119*(1.-desiccate))*.71);
      float spot=smoothstep(.76,.967,freckles)*close;
      diffuseColor.rgb=mix(diffuseColor.rgb,vec3(.197,.119,.042)*(.22+.78*t),tawny*(1.-stalk));
      diffuseColor.rgb*=1.+close*(.24*vein+.23*edge+.146*(lines-.5)+.148*(freckles-.5))-.39*spot;
      diffuseColor.rgb*=1.-uWet*.19;
      vec3 wLeaf=diffuseColor.rgb*vec3(1.14,1.31,.93)*smoothstep(.026,.62,vWear.x);`,
      rough: 'roughnessFactor-=uWet*.42;',
      bump: `
      normal=normalize(vNormal);
      if(dot(normal,vViewPosition)<0.) normal=-normal;`,
      ao: `
      float open=mix(.48,1.,smoothstep(.0,.72,vWear.x));
      reflectedLight.indirectDiffuse*=open;
      reflectedLight.directDiffuse*=.73*open+.29;
      reflectedLight.directSpecular*=(.076+.091*uWet)*open;
      reflectedLight.indirectSpecular*=(.114+.085*uWet)*open;`,
    },
    'rush',
  )
}
// [x, y, z, height, width factor, yaw, colour] per plant. Keep the meshes
// shared so a whole bank can be redrawn in three calls.
export function tussocks(list) {
  const group = new THREE.Group()
  const material = foliage()
  const depth = join(
    new THREE.MeshDepthMaterial({ depthPacking: THREE.RGBADepthPacking, side: THREE.DoubleSide }),
    deformation,
    'rush-shadow',
  )
  const m = new THREE.Matrix4(),
    v = new THREE.Vector3(),
    q = new THREE.Quaternion(),
    u = new THREE.Vector3(0, 1, 0)
  const entries = list.map(([x, y, z, height, aspect, angle, tint]) => {
    const at = new THREE.Vector3(x, y, z)
    const r = dice(Math.imul(Math.floor(x * 617), 0x77a2519b) ^ Math.floor(z * 1631))
    const habit = new THREE.Vector4(0.68 + 0.56 * r(), (r() - 0.5) * 0.44, (r() - 0.5) * 0.38, r())
    q.setFromAxisAngle(u, angle)
    return {
      at,
      matrix: m.compose(at, q, v.set(height * aspect, height, height * aspect)).clone(),
      tint: new THREE.Color(tint),
      height,
      habit,
    }
  })
  const mesh = [tuft(224, 12), tuft(middleBlades, 4), tuft(19, 2)].map((geo, i) => {
    geo.setAttribute(
      'habit',
      new THREE.InstancedBufferAttribute(new Float32Array(entries.length * 4), 4).setUsage(
        THREE.DynamicDrawUsage,
      ),
    )
    const obj = new THREE.InstancedMesh(geo, material, entries.length)
    obj.customDepthMaterial = depth
    obj.frustumCulled = false
    obj.instanceMatrix.setUsage(THREE.DynamicDrawUsage)
    obj.castShadow = i < 2
    obj.receiveShadow = true
    group.add(obj)
    return obj
  })
  const sphere = new THREE.Sphere(),
    frustum = new THREE.Frustum()
  const resolution = (entry, d, focal) => {
    if (d > 150 * 150) return -1
    const projected = entry.height * focal
    return d < Math.min(256, (projected / 61) ** 2) ? 0 : d < Math.min(2116, (projected / 17) ** 2) ? 1 : 2
  }
  group.userData.prepareFilm = (poses) => holdDetail(entries, poses, resolution, G.uViewportHeight.value)
  group.userData.update = (cam) => {
    frustum.setFromProjectionMatrix(m.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse))
    // Choose blade detail by projected height. An overview can pass
    // several large clumps where a long lens shows just one of them.
    const focal = clamp(0.5 * G.uViewportHeight.value * cam.projectionMatrix.elements[5], 425, 1660)
    for (const b of mesh) b.count = 0
    for (const entry of entries) {
      const level = entry.held ?? resolution(entry, entry.at.distanceToSquared(cam.position), focal)
      if (level < 0) continue
      sphere.set(entry.at, entry.height + 1.7)
      if (!frustum.intersectsSphere(sphere)) continue
      const b = mesh[level]
      entry.habit.toArray(b.geometry.attributes.habit.array, b.count * 4)
      b.setColorAt(b.count, entry.tint)
      b.setMatrixAt(b.count++, entry.matrix)
    }
    for (const b of mesh) {
      b.visible = !!b.count
      if (!b.count) continue
      for (const a of [b.instanceMatrix, b.instanceColor, b.geometry.attributes.habit]) {
        a.clearUpdateRanges()
        a.addUpdateRange(0, b.count * a.itemSize)
        a.needsUpdate = true
      }
    }
  }
  return group
}
