// Very close shoots are drawn as instanced, folded leaf blades and twigs.
// Select by the actual shoot position, not distance to the trunk. A nearby
// overhanging branch of an otherwise distant tree still gets detail.
import * as THREE from 'three'
import { NOISE, WIND, join, clamp } from '../shared.js'
import { treeBend } from './wind.js'
import { leafTint, throughSky } from './pigment.js'
import { templates, twigGeometry } from './twig.js'

export function closeLeaves(group, { range = 7.2, budget = 380 } = {}) {
  const eye = new THREE.Vector3()
  const settings = { uLeafEye: { value: eye }, uLeafRange: { value: 0 }, uLeafMask: { value: null } }
  const material = join(
    new THREE.MeshStandardMaterial({
      vertexColors: true,
      roughness: 0.64,
      side: THREE.DoubleSide,
      envMapIntensity: 0.79,
      defines: { STANDARD: '', W_LEAF: '' },
    }),
    {
      uniforms: settings,
      vpars: `${NOISE}${WIND}${treeBend}
      attribute vec4 tissue;
      attribute vec4 foliage;
      attribute vec3 anchor;
      uniform vec3 uLeafEye;
      varying vec4 vTissue;
      varying vec2 vCanopy;
      varying float vRange;`,
      // Leaves pivot around their own petioles. Move the normal with the
      // surface so the brighter reverse face follows the flex of the leaf.
      normal: `
      vec3 root=instanceMatrix[3].xyz;
      vec3 centre=root+instanceMatrix[1].xyz*.49;
      float phase=foliage.x*6.2832;
      float gusting=gust(root.xz);
      float tremor=sin(uTime*(7.13+tissue.w*4.82)+phase+tissue.w*17.29);
      float flex=(.168*uWind.z+.13*gusting)*tremor*tissue.y;
      vec3 span=position-anchor;
      float reach=length(span);
      vec3 objectNormal=normalize(normal-span*(1.69*flex/max(reach,.0001)));`,
      vertex: `
      vec3 transformed=position+normal*reach*flex;
      float flutter=sin(3.3*uTime+phase+position.y*2.45);
      float shift=(.018*uWind.z+gusting*.067)*flutter*position.y+.004*uWind.z*sin(11.*uTime+position.x*7.1+phase)*position.y;
      transformed.z+=shift;
      transformed.x+=gusting*.065*position.y;
      mat3 axes=mat3(instanceMatrix);
      transformed+=inverse(axes)*treeBend(root+axes*position,foliage.z);
      vTissue=tissue;
      vCanopy=foliage.yz;
      vRange=foliage.w>0.?distance(uLeafEye,centre)/foliage.w:0.;`,
      fpars: `uniform float uLeafRange, uWet;
      varying vec4 vTissue;
      varying vec2 vCanopy;
      varying float vRange;`,
      // Transmission must use both the individual leaf pigment and the
      // branch colour, available after Three applies the vertex colours.
      tint: `
      float blend=smoothstep(.708*uLeafRange,uLeafRange,vRange);
      if(coverageSample(gl_FragCoord.xy,uFrame)>=1.-blend)discard;
      float depth=vCanopy.x;
      float tissue=vTissue.b;
      float leaf=step(.06,tissue);
      float along=vTissue.g, x=vTissue.r, id=vTissue.a;
      vec2 uv=vTissue.rg;
      vec2 pixel=fwidth(uv);
      float sharp=1.-smoothstep(.022,.18,pixel.y);
      float midrib=1.-smoothstep(.016,.047+pixel.x*.37,abs(x));
      float fib=abs(x)*mix(.65,1.19,along);
      float channel=along*(6.8+id*4.)-fib+.14*vnoise(uv*5.71+id);
      float line=abs(fract(channel)-.5);
      float veins=(1.-smoothstep(.023,.115+pixel.y*1.6,line))*sharp;
      float mesh=abs(fract(5.7*fib+channel*1.39+.23*vnoise(uv*31.7+id))-.5);
      float minor=(1.-smoothstep(.021,.182,mesh))*(1.-smoothstep(.02,.09,pixel.x));
      float wax=vnoise(uv*vec2(9.3,29.1)+id*46.75);
      float fleck=vnoise(uv*vec2(42.,174.)-id*73.13);
      float stain=smoothstep(.47,.74,vnoise(uv*vec2(2.4,7.31)+id*33.13)+.29*(wax-.5));
      float lesion=smoothstep(.782,.932,wax+.18*(fleck-.5))*stain*sharp;
      float fray=smoothstep(.583,1.,abs(x)+.28*(wax-.5)+.12*(along-.4));
      float russet=stain*fray*(.31+.69*smoothstep(.56,.71,id));
      diffuseColor.rgb*=mix(.76,1.,leaf);
      diffuseColor.rgb*=1.+(.15*(wax-.5)+.18*(fleck-.5)*sharp+.487*midrib+.185*veins+.104*minor-.062*x*x)*leaf;
      diffuseColor.rgb*=mix(vec3(.92,.99,.96),vec3(1.19,1.09,.86),along);
      diffuseColor.rgb=mix(diffuseColor.rgb,vec3(.16,.084,.012),russet*.69*leaf);
      diffuseColor.rgb*=1.-.53*lesion*leaf;
      float rain=smoothstep(.21,.81,uWet)*sharp*leaf;
      float dew=smoothstep(.696,.932,.82*wax+.18*fleck)*rain;
      diffuseColor.rgb*=1.-.13*rain;
      vec3 wLeaf=diffuseColor.rgb*vec3(1.,1.12,.64)*tissue*(.65+.79*depth);`,
      rough:
        'roughnessFactor=max(.127,mix(.88,.255+tissue*.394-.093*uWet,leaf)+.093*wax+.12*russet-.26*dew);',
      bump: `// A surface gradient keeps the fine veins in the leaf's own frame.
      vec3 dpX=dFdx(-vViewPosition), dpY=dFdy(-vViewPosition);
      vec3 a=cross(dpY,normal), b=cross(normal,dpX);
      float det=dot(dpX,a);
      float height=leaf*sharp*(.000147*midrib+.000067*veins+.000021*minor+.000084*wax+.000493*dew);
      vec3 grad=sign(det)*(a*dFdx(height)+b*dFdy(height))/max(1.e-11,abs(det));
      normal=normalize(normal-grad/(1.+1.4*length(grad)));
      if(dot(normal,vViewPosition)<0.)normal=-normal;`,
      ao: `
      reflectedLight.indirectDiffuse*=.218+depth*.786;
      reflectedLight.directDiffuse*=mix(.68,1.,depth);
      reflectedLight.indirectSpecular*=(.034+depth*depth*(.147+.082*uWet));
      reflectedLight.directSpecular*=depth*mix(.14,.397+.23*uWet,leaf);
      ${throughSky}`,
    },
    'twig',
  )
  const batches = []
  const nearest = Math.round(budget * 0.074)
  for (const code of templates)
    for (const detailed of [false, true]) {
      const geo = twigGeometry(code, detailed)
      const limit = detailed ? nearest : budget
      const data = new THREE.InstancedBufferAttribute(new Float32Array(limit * 4), 4)
      geo.setAttribute('foliage', data.setUsage(THREE.DynamicDrawUsage))
      const m = new THREE.InstancedMesh(geo, material, limit)
      m.instanceMatrix.setUsage(THREE.DynamicDrawUsage)
      m.frustumCulled = false
      m.receiveShadow = true
      // Matching prints already cast the shadow. Do not double the density.
      m.count = 0
      m.visible = false
      batches[code + (detailed ? 16 : 0)] = m
      group.add(m)
    }
  const candidates = []
  const from = new THREE.Matrix4(),
    m = new THREE.Matrix4(),
    color = new THREE.Color()
  const aim = new THREE.Sphere()
  let frustum,
    count = 0,
    maxDist = 0,
    drawn = 0,
    reflected = false,
    liveRange = 0
  function begin(cam, fr, zoom) {
    eye.copy(cam.position)
    frustum = fr
    maxDist = range * clamp(zoom, 0.7, 1.72)
    count = 0
    for (const b of batches) if (b) b.count = 0
  }
  function consider(t, q) {
    const sprigs = q.full.userData.sprigs
    if (!sprigs?.length) return
    const scale = t[3] / q.tall,
      width = scale * t[5]
    const factor = clamp(Math.sqrt(width), 0.58, 1.09)
    const max = maxDist * factor
    const X = eye.x - t[0],
      Y = eye.y - t[1],
      Z = eye.z - t[2]
    const ext = q.r * Math.max(scale, width) + max
    if (X * X + (Y - q.mid * scale) ** 2 + Z * Z > ext * ext) return
    // Inverse plant transform once per tree. Avoid allocating matrices
    // for the many branches facing away or beyond the switch range.
    const c = Math.cos(t[4]),
      s = Math.sin(t[4])
    const localX = (c * X - s * Z) / width,
      localZ = (c * Z + s * X) / width
    const maxSq = max * max
    for (let i = 0; i < sprigs.length; i++) {
      const shoot = sprigs[i]
      const { x, y, z } = shoot.centre
      const dx = x - localX,
        dz = z - localZ,
        dy = y * scale - Y
      const d = (dx * dx + dz * dz) * width * width + dy * dy
      if (d > maxSq) continue
      aim.center.set((c * x + s * z) * width + t[0], y * scale + t[1], (c * z - s * x) * width + t[2])
      // The shoot extends half a unit from the centre in both axes.
      // Allow for folding, crown motion and movement between queries.
      aim.radius = 0.87 * shoot.axes[1].length() * Math.max(scale, width) + 0.24 + 0.019 * t[3]
      if (!frustum.intersectsSphere(aim)) continue
      const a = candidates[count] ?? (candidates[count] = {})
      count++
      a.distance = Math.sqrt(d) / factor
      a.t = t
      a.shoot = shoot
      a.index = i
      a.scale = scale
      a.factor = factor
      // A bipinnate shoot carries several thousand tiny leaflets. Bound
      // vertex work as well as shoot count in dense mixed canopies.
      a.cost = shoot.code % 4 === 2 ? 3.76 : 1
    }
  }
  function finish(lock, kinds) {
    candidates.length = count
    let limit = maxDist
    candidates.sort((a, b) => a.distance - b.distance)
    let cost = 0
    for (const a of candidates) {
      cost += a.cost
      if (cost > budget) {
        limit = a.distance
        break
      }
    }
    liveRange = settings.uLeafRange.value = lock ? 1 : limit
    let bytes = 0
    drawn = cost = 0
    for (const entry of candidates) {
      const { t, shoot, scale, factor, distance } = entry
      if (distance >= limit) break
      const { axes, root, tone, aux, code } = shoot
      if (lock) {
        const item = lock.get(t)
        if (!item.shoots) {
          item.shoots = bytes + 1
          bytes += kinds[t[7]].full.userData.sprigs.length
        }
      }
      const b = batches[code + (cost < nearest && distance < maxDist * 0.439 ? 16 : 0)]
      from
        .makeRotationY(t[4])
        .scale(aim.center.set(scale * t[5], scale, scale * t[5]))
        .setPosition(t[0], t[1], t[2])
      m.makeBasis(...axes)
        .setPosition(root)
        .premultiply(from)
      b.setMatrixAt(b.count, m)
      leafTint(color, t[6])
      b.setColorAt(b.count, color.multiply(tone))
      b.geometry.attributes.foliage.setXYZW(b.count++, aux[3], aux[1], t[1], lock ? 0 : factor)
      cost += entry.cost
      drawn++
    }
    if (bytes) {
      // Each selected stem replaces one spray on one particular tree.
      // Store the sparse rows contiguously, with one byte per shoot.
      const width = 2048,
        height = Math.ceil(bytes / width)
      const mask = new Uint8Array(width * height)
      for (let i = 0; i < drawn; i++) {
        const { t, index } = candidates[i]
        mask[lock.get(t).shoots - 1 + index] = 255
      }
      const texture = new THREE.DataTexture(mask, width, height, THREE.RedFormat)
      texture.needsUpdate = true
      settings.uLeafMask.value = texture
    }
    for (const b of batches)
      if (b) {
        b.visible = b.count > 0
        b.frustumCulled = !!lock
        if (lock && b.visible) {
          b.computeBoundingSphere()
          b.boundingSphere.radius += 1.2
        }
        if (b.visible)
          for (const a of [b.instanceMatrix, b.instanceColor, b.geometry.attributes.foliage]) {
            a.clearUpdateRanges()
            a.addUpdateRange(0, b.count * a.itemSize)
            a.needsUpdate = true
          }
      }
  }
  // Hold the closest real leaves along the take as well as the limbs.
  // Reuse the ordinary frustum and cost tests to avoid tessellating a
  // whole tree when a passing camera only sees one overhanging branch.
  function prepareFilm(poses, lock, kinds, aspect) {
    settings.uLeafMask.value?.dispose()
    settings.uLeafMask.value = null
    if (!lock) return
    const camera = new THREE.PerspectiveCamera(45, aspect, 0.04, 14000)
    const fr = new THREE.Frustum(),
      pv = new THREE.Matrix4()
    const selected = new Map()
    const near = Array.from(lock.values()).filter((q) => q.full)
    for (const { eye, aim, fov } of poses) {
      camera.position.copy(eye)
      if (aim) camera.lookAt(aim)
      camera.fov = fov
      camera.updateProjectionMatrix()
      camera.updateMatrixWorld()
      fr.setFromProjectionMatrix(pv.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse))
      begin(camera, fr, (0.9 * camera.projectionMatrix.elements[5]) / 2.2)
      for (const { tree, sphere } of near) if (fr.intersectsSphere(sphere)) consider(tree, kinds[tree[7]])
      for (let i = 0; i < count; i++) {
        const a = candidates[i]
        let picks = selected.get(a.t)
        if (!picks) selected.set(a.t, (picks = new Map()))
        const distance = a.distance / maxDist
        const old = picks.get(a.index)
        if (!old || distance < old.distance) picks.set(a.index, { ...a, distance })
      }
    }
    candidates.length = 0
    for (const picks of selected.values()) for (const a of picks.values()) candidates.push(a)
    maxDist = 1
    count = candidates.length
    finish(lock, kinds)
  }
  function reflect(enabled) {
    if (reflected === enabled) return
    reflected = enabled
    // The mirror sees a different frustum from below the water. Its
    // lower-resolution image needs complete prints, including branches
    // behind the eye. The live shoot list belongs to the eye alone.
    settings.uLeafRange.value = enabled ? 0 : liveRange
    for (const b of batches) if (b) b.visible = !enabled && b.count > 0
  }
  return {
    settings,
    begin,
    consider,
    finish,
    prepareFilm,
    reflect,
    get drawn() {
      return drawn
    },
  }
}
