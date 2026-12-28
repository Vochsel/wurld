// Things people make: walls, fences, bridges, flags. Parts are batched by material, and every surface is worked out in the shader.
import * as THREE from 'three'
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import { riverstone, wornRoad } from './masonry.js'
import { fracture, rockShader, geologicalNoise } from './stone.js'
import { join, dice } from './shared.js'
import { flagsticks } from './flag.js'
import { holdDetail } from './film-path.js'

// height: relief in metres at u (along the face), v (up it). tint: what the relief does to the colour.
const FACE = {
  riverstone,
  wornRoad,
  hedge: {
    rough: 0.89,
    deep: 1,
    glsl: `float hgt(vec2 q, vec3 p) {
       return .026*fbm3(p.xz*8.6+p.y*10.)+.011*vnoise(p.xy*42.+p.z*17.);
    }`,
    tint: `float m=fbm3(p.xz*5.5+p.y*4.9), detail=vnoise(p.xy*25.+p.z*17.);
      c*=mix(.36,1.32,smoothstep(.24,.77,m*.7+detail*.3));
      c*=mix(vec3(.59,.71,.67),vec3(1.),smoothstep(-.25,.9,wn.y));`,
  },
  stone: {
    rough: 0.94,
    deep: 1,
    glsl: `
      // Courses of split sandstone. Stagger the joints and break the
      // bedding planes before computing the surface normal.
      vec2 masonry(vec2 q){
        q += vec2(.056,.019)*(vec2(fbm3(q*4.2),fbm3(q*6.1+41.))-.5);
        float row=q.y/.298+.11*vnoise(q*vec2(.81,1.2));
        float span=.4+.39*h12(vec2(floor(row),27.));
        vec2 cell=vec2(q.x/span+h12(vec2(floor(row),2.))*.89,row);
        vec2 f=abs(fract(cell)-.5);
        vec2 edge=vec2(span,.298)*(.5-f);
        float d=min(edge.x,edge.y)-.58*max(.0,.064-edge.x-edge.y);
        return vec2(d,h12(floor(cell)+9.));
      }
      float hgt(vec2 q,vec3 p){
        vec2 m=masonry(q);
        float h=smoothstep(.003,.037,m.x);
        return h*(.019+.014*m.y)+.011*fbm3(q*6.)+.003*vnoise(q*81.);
      }`,
    tint: `vec2 m=masonry(q);
      float f=fbm3(q*5.+vec2(0.,m.y));
      vec3 rock=c*mix(vec3(.64,.69,.78),vec3(1.19,1.08,.98),m.y);
      rock*=.68+.6*f+.09*vnoise(q*117.);
      c=mix(c*.39,rock,smoothstep(.002,.017,m.x));
      c*=mix(.78,1.,smoothstep(.015,.046,m.x));`,
  },
  block: {
    rough: 0.89,
    deep: 1,
    glsl: `uniform highp sampler3D uStone;
      vec2 inclusions(vec3 p,float scale){return texture(uStone,p*(scale/64.)).rg;}
      float hgt(vec2 q,vec3 p){
        vec2 clay=inclusions(p,11.37),flake=inclusions(p,42.18);
        float seam=1.-smoothstep(.007,.088,abs(clay.r+.21*flake.g-.59));
        return .010*clay.g+.0053*flake.g+.0027*inclusions(p,118.51).r-.0034*seam;
      }`,
    tint: `vec2 grain=inclusions(p,33.17),pit=inclusions(p,158.1),fleck=inclusions(p,479.);
      vec2 iron=inclusions(p*vec3(1.,2.75,1.),7.4);
      float chips=.28*grain.g+.38*iron.g+.22*pit.r+.12*fleck.g;
      float shadow=smoothstep(.39,.71,chips);
      float seam=1.-smoothstep(.012,.068,abs(.21*grain.r+iron.r+.073*pit.g-.63));
      vec3 mineral=mix(vec3(.74,.79,.88),vec3(1.19,1.131,1.04),shadow);
      c*=mineral*(.73+.23*fleck.r+.33*pit.g+.27*(grain.r-.5))*(1.-.23*seam);
      float stain=smoothstep(.51,.67,.36*iron.g+.21*pit.g+.43*inclusions(p*vec3(1.,.219,1.),12.).g);
      c*=mix(vec3(1.),vec3(.84,.69,.54),stain*.59);
      c*=1.-.38*smoothstep(.68,.82,.44*pit.r+.56*fleck.r);`,
  },
  barkchips: {
    rough: 0.98,
    deep: 1,
    glsl: `float hgt(vec2 q,vec3 p){
      return .008*fbm3(q*53.)+.012*vnoise(q*vec2(38.,134.))+.009*vnoise(q.yx*vec2(21.,144.));
    }`,
    tint: `c*=.44+.91*fbm3(p.xz*26.)+.83*(vnoise(q*259.)-.42);
      c*=mix(.55,1.3,smoothstep(.007,.02,h));`,
  },
  bitumen: {
    rough: 0.96,
    deep: 1,
    glsl: 'float hgt(vec2 q,vec3 p){return .0016*vnoise(q*114.)+.0025*fbm3(q*8.);}',
    tint: 'c*=.74+.25*fbm3(q*3.2)+.26*vnoise(q*117.);',
  },
  rock: {
    rough: 0.88,
    deep: 1,
    glsl: 'float hgt(vec2 q,vec3 p){ return .05*fbm3(p.xz*5.+p.y*3.)+.02*fbm3(p.xy*17.+p.z*9.); }',
    tint: 'c*=.55+.9*fbm3(p.xz*4.+p.y*5.); c=mix(c,vec3(.09,.1,.045),smoothstep(.55,.72,fbm3(p.xz*2.1+p.y))*smoothstep(.2,.8,wn.y)*.7);',
  },
  wood: {
    rough: 0.8,
    deep: 1,
    glsl: 'float hgt(vec2 q,vec3 p){ return .0018*fbm3(vec2(q.x*2.,q.y*70.))+.001*vnoise(q*vec2(3.,160.)); }',
    tint: 'c*=.68+.62*fbm3(vec2(q.x*1.6,q.y*48.));',
  },
  decking: {
    rough: 0.75,
    deep: 1,
    glsl: `float hgt(vec2 q,vec3 p){
      float joint=abs(fract(q.x/.133)-.5);
      return .005*min(1.,joint*26.)+.0019*fbm3(q*vec2(94.,3.2));
    }`,
    tint: 'float k=floor(q.x/.133+.5); c*=(.73+.38*h12(vec2(k)))*(.74+.58*fbm3(q*vec2(80.,2.4)))*mix(.42,1.,smoothstep(0.,.005,h));',
  },
  // Coordinates in the cut timber, before rotating or batching a structure.
  // x follows the grain, y crosses it. z is the board pitch (0 for a
  // single piece) and w the fraction exposed to rain.
  boards: {
    rough: 0.61,
    exposure: true,
    glsl: 'float hgt(vec2 q,vec3 p){return 0.;}',
    tint: `vec2 t=vExposure.xy;
      float w=max(.001,vExposure.z), row=floor(t.y/w), band=fract(t.y/w);
      float edge=w*min(band,1.-band);
      float px=max(.0003,fwidth(t.y));
      float seam=1.-smoothstep(.001,.002+.55*px,edge);
      seam*=step(.03,w)*min(1.,.005/px);
      float seed=h12(vec2(row*step(.03,w),17.4));
      t+=vec2(seed*25.,seed*.71);
      t.y+=.009*vnoise(t*vec2(1.3,9.))+.015*vnoise(t*vec2(.61,3.9));
      float ring=vnoise(t*vec2(.81,74.));
      float fibre=vnoise(t*vec2(7.6,349.));
      float fine=1.-smoothstep(.002,.025,px);
      float rays=cos(38.*ring+251.*t.y)*fine;
      float growth=.084*rays+.35*(ring-.5)+.49*(fibre-.5)*fine;
      c*=mix(vec3(.76,.74,.69),vec3(1.15,1.22,1.27),seed);
      c*=(1.+growth)*(1.-.83*seam)*(1.-.23*uWet*vExposure.w);
      h=.00092*growth-.0019*seam;`,
    roughness: 'roughnessFactor*=1.-.49*uWet*vExposure.w;',
    bump: `vec3 du=dFdx(vViewPosition),dv=dFdy(vViewPosition);
      vec3 a=cross(dv,normal),b=cross(normal,du);
      float det=dot(du,a);
      normal=normalize(normal+sign(det)*(a*dFdx(h)+b*dFdy(h))/max(.0000001,abs(det)));`,
  },
  carpet: {
    rough: 0.948,
    exposure: true,
    glsl: 'float hgt(vec2 q,vec3 p){return 0.;}',
    tint: `vec2 weave=vExposure.xy*vec2(181.,294.);
      vec2 foot=max(fwidth(weave),.001);
      vec2 visible=1.-smoothstep(.22,1.08,foot);
      float warp=cos(6.28318*weave.x)*visible.x;
      float weft=cos(6.28318*weave.y+3.14159*floor(weave.x))*visible.y;
      float fleck=vnoise(weave*.574);
      c*=(.81+.35*fleck+.28*warp+.18*weft+.10*(fbm3(q*19.)-.5));`,
  },
  tile: {
    rough: 0.39,
    exposure: true,
    glsl: 'float hgt(vec2 q,vec3 p){return 0.;}',
    tint: `vec2 t=vExposure.xy/.6;
      vec2 edge=.5-abs(fract(t)-.5);
      float px=max(.0002,length(fwidth(t)));
      float grout=(1.-smoothstep(.0007,.003+.34*px,min(edge.x,edge.y)))*min(1.,.015/px);
      float stone=fbm3(t*7.)+.19*vnoise(t*174.);
      c*=(.81+.171*stone+.19*h12(floor(t)))*(1.-.57*grout);
      c*=1.-.24*uWet*vExposure.w;`,
    roughness: 'roughnessFactor*=1.-.62*uWet*vExposure.w;',
  },
  luminaire: {
    rough: 0.49,
    glsl: 'float hgt(vec2 q,vec3 p){return 0.;}',
    tint: '',
    light:
      'totalEmissiveRadiance+=diffuseColor.rgb*(.69+uLit*2.551+.79*smoothstep(.4,.72,uCloudy)+.18*uWet);',
  },
  screen: {
    rough: 0.71,
    deep: 0,
    glsl: 'float hgt(vec2 q,vec3 p){return 0.;}',
    tint: 'c*=.91+.16*fbm3(q*vec2(16.,1.3));',
  },
  pv: {
    rough: 0.23,
    metal: 0.29,
    exposure: true,
    glsl: 'float hgt(vec2 q,vec3 p){return 0.;}',
    tint: `vec2 t=vExposure.xy*vec2(6.,12.);
      vec2 rim=abs(fract(t)-.5);
      float pixel=max(.002,length(fwidth(t)));
      float edge=max(max(rim.x,rim.y),.5*(rim.x+rim.y)+.035);
      float seam=smoothstep(.494-.37*pixel,.50+.37*pixel,edge)*min(1.,.065/pixel);
      float wire=1.-smoothstep(.003,.018+pixel,abs(fract(t.x*3.)-.5));
      c*=.73+.56*h12(floor(t));
      c+=vec3(.14,.15,.17)*seam+vec3(.043)*wire*min(1.,.037/pixel);`,
    rain: 0.3,
  },
  plain: {
    rough: 0.72,
    deep: 0,
    glsl: 'float hgt(vec2 q,vec3 p){ return 0.; }',
    tint: 'c*=.93+.14*fbm3(q*2.3);',
  },
  metal: { rough: 0.42, deep: 0, metal: 0.7, glsl: 'float hgt(vec2 q,vec3 p){ return 0.; }', tint: '' },
  roof: {
    rough: 0.5,
    deep: 1,
    metal: 0.25,
    glsl: 'float hgt(vec2 q,vec3 p){ return .03*smoothstep(.42,.5,abs(fract(q.x/.4)-.5)); }',
    tint: '',
  },
  glass: { rough: 0.06, deep: 0, metal: 0, glsl: 'float hgt(vec2 q,vec3 p){ return 0.; }', tint: '' },
}
const lit = { value: 0 }
export const surfaces = Object.fromEntries(
  Object.entries(FACE).map(([k, f]) => {
    const m = new THREE.MeshStandardMaterial({
      vertexColors: true,
      roughness: f.rough,
      metalness: f.metal || 0,
      defines: { STANDARD: '' },
    })
    if (k === 'glass') {
      m.envMapIntensity = 1.25
      m.transparent = true
      m.opacity = 0.56
      m.depthWrite = true
    }
    if (k === 'screen') {
      m.transparent = true
      m.opacity = 0.57
      m.depthWrite = true
      m.side = THREE.DoubleSide
      m.forceSinglePass = true
    }
    return [
      k,
      join(
        m,
        {
          uniforms: {
            uLit: lit,
            ...(k === 'block' || f.stone ? { uStone: { value: geologicalNoise } } : {}),
          },
          vpars:
            'varying vec3 vWp, vWn;' + (f.exposure ? 'attribute vec4 exposure; varying vec4 vExposure;' : ''),
          vertex:
            'vec3 transformed=position; vWp=(modelMatrix*vec4(position,1.)).xyz; vWn=mat3(modelMatrix)*normal;' +
            (f.exposure ? 'vExposure=exposure;' : ''),
          rough: f.roughness || (f.rain ? 'roughnessFactor*=1.-uWet*' + f.rain + ';' : ''),
          fpars: `varying vec3 vWp, vWn; uniform float uLit, uWet; ${f.exposure ? 'varying vec4 vExposure;' : ''} ${f.glsl}
      vec2 faceUV(vec3 p,vec3 n){ if(abs(n.y)>.7) return p.xz; vec2 t=normalize(vec2(-n.z,n.x)); return vec2(dot(p.xz,t),p.y); }`,
          tint: `vec3 wn=normalize(vWn), p=vWp; vec2 q=faceUV(p,wn); float h=hgt(q,p); { vec3 c=diffuseColor.rgb; ${f.tint} diffuseColor.rgb=c; }`,
          bump: f.deep
            ? `{ float e=max(.004,length(fwidth(vWp))*.7); vec3 T=abs(wn.y)>.7?vec3(1.,0.,0.):normalize(vec3(-wn.z,0.,wn.x)), B=abs(wn.y)>.7?vec3(0.,0.,1.):vec3(0.,1.,0.); float hx=hgt(faceUV(p+T*e,wn),p+T*e)-h, hy=hgt(faceUV(p+B*e,wn),p+B*e)-h; normal=normalize((viewMatrix*vec4(normalize(wn*sign(dot(normal,(viewMatrix*vec4(wn,0.)).xyz))-(T*hx+B*hy)/e),0.)).xyz); }`
            : f.bump,
          lights:
            k === 'glass'
              ? 'reflectedLight.directDiffuse+=uLit*vec3(1.6,.95,.45)*(.5+.5*vnoise(p.xz*.9+p.y*.7));'
              : f.light,
        },
        'built-' + k,
      ),
    ]
  }),
)
export const lamps = (v) => {
  lit.value = v
}

// gathers parts and hands back one mesh a material
export function builder() {
  const parts = {},
    col = new THREE.Color(),
    M = new THREE.Matrix4(),
    stack = [new THREE.Matrix4()]
  const put = (surface, g, colour, m) => {
    g = g.index ? g.toNonIndexed() : g
    for (const k of Object.keys(g.attributes))
      if (!['position', 'normal', 'color', 'exposure'].includes(k)) g.deleteAttribute(k)
    if (m) g.applyMatrix4(m)
    g.applyMatrix4(stack.at(-1))
    col.set(colour)
    const n = g.attributes.position.count,
      c = new Float32Array(n * 3)
    for (let i = 0; i < n; i++) col.toArray(c, i * 3)
    const tint = g.getAttribute('color')
    if (tint)
      for (let i = 0; i < n; i++) {
        c[i * 3] *= tint.getX(i)
        c[i * 3 + 1] *= tint.getY(i)
        c[i * 3 + 2] *= tint.getZ(i)
      }
    g.setAttribute('color', new THREE.BufferAttribute(c, 3))
    ;(parts[surface] ||= []).push(g)
  }
  const B = {
    put,
    // everything until the end of f is measured from here. a turns it about the vertical
    at(x, y, z, a, f) {
      stack.push(
        stack
          .at(-1)
          .clone()
          .multiply(
            M.compose(
              new THREE.Vector3(x, y, z),
              new THREE.Quaternion().setFromAxisAngle(THREE.Object3D.DEFAULT_UP, a),
              new THREE.Vector3(1, 1, 1),
            ),
          ),
      )
      f()
      stack.pop()
    },
    // a box by its corners
    box(surface, colour, x0, y0, z0, x1, y1, z1) {
      put(
        surface,
        new THREE.BoxGeometry(x1 - x0, y1 - y0, z1 - z0).translate(
          (x0 + x1) / 2,
          (y0 + y1) / 2,
          (z0 + z1) / 2,
        ),
        colour,
      )
    },
    // a beam from a to b, w wide and h deep
    beam(surface, colour, a, b, w, h = w) {
      const A = new THREE.Vector3(...a),
        D = new THREE.Vector3(...b).sub(A),
        L = D.length(),
        g = new THREE.BoxGeometry(L, h, w).translate(L / 2, 0, 0)
      D.normalize()
      const y = Math.atan2(-D.z, D.x),
        t = Math.asin(D.y)
      g.applyMatrix4(new THREE.Matrix4().makeRotationZ(t))
      g.applyMatrix4(new THREE.Matrix4().makeRotationY(y))
      put(surface, g.translate(...a), colour)
    },
    tube(surface, colour, x, y, z, r, h, r2 = r, n = 12) {
      put(surface, new THREE.CylinderGeometry(r2, r, h, n).translate(x, y + h / 2, z), colour)
    },
    slab(surface, colour, shape, depth) {
      put(
        surface,
        new THREE.ExtrudeGeometry(shape, { depth, bevelEnabled: false, curveSegments: 14 }).translate(
          0,
          0,
          -depth / 2,
        ),
        colour,
      )
    },
    done() {
      const g = new THREE.Group()
      for (const [k, l] of Object.entries(parts)) {
        const m = new THREE.Mesh(mergeGeometries(l), surfaces[k])
        m.castShadow = k !== 'glass' && k !== 'screen'
        m.receiveShadow = true
        if (k === 'screen') m.renderOrder = 2
        g.add(m)
      }
      return g
    },
  }
  return B
}
// points every step metres along a line, each with its heading
export function pace(l, step, from = 0) {
  if (!Number.isFinite(step) || step <= 0) throw new RangeError('Expected positive spacing')
  const o = []
  let d = from
  for (let i = 1, s = 0; i < l.length; i++) {
    const [ax, az] = l[i - 1],
      [bx, bz] = l[i],
      L = Math.hypot(bx - ax, bz - az)
    if (!L) continue
    while (d <= s + L) {
      const k = (d - s) / L
      o.push({ x: ax + (bx - ax) * k, z: az + (bz - az) * k, dx: (bx - ax) / L, dz: (bz - az) / L })
      d += step
    }
    s += L
  }
  return o
}
// post and rail beside a line, following the ground
export function fence(
  B,
  ground,
  l,
  side,
  { step = 2.4, colour = '#2a231c', skip = () => false, h = 1.15 } = {},
) {
  let was = null
  for (const p of pace(l, step)) {
    const x = p.x - p.dz * side,
      z = p.z + p.dx * side,
      y = ground.height(x, z)
    if (skip(x, z)) {
      was = null
      continue
    }
    B.box('wood', colour, x - 0.06, y - 0.2, z - 0.06, x + 0.06, y + h + 0.06, z + 0.06)
    if (was)
      for (const k of [0.36, 0.7, 1])
        B.beam('wood', colour, [was[0], was[1] + h * k, was[2]], [x, y + h * k, z], 0.04, 0.11)
    was = [x, y, z]
  }
}
// Water-worn basalt. Fracture planes cut an ellipsoid. Keep the corners
// slightly rounded, and add wetness relative to the local water level.
export function rocks(list, colour = '#795e48') {
  const material = join(new THREE.MeshStandardMaterial({ roughness: 0.89 }), rockShader, 'stones')
  const r = dice(8),
    v = new THREE.Vector3(),
    matrix = new THREE.Matrix4()
  const q = new THREE.Quaternion(),
    angle = new THREE.Euler(),
    group = new THREE.Group()
  const parts = new Map()
  for (const item of list) {
    const cut = item[6] != null
    const type = (cut ? 4 : 0) + Math.floor(r() * 4)
    const key = type
    if (!parts.has(key)) parts.set(key, { entries: [], type, cut })
    parts.get(key).entries.push(item)
  }
  const base = new THREE.Color(colour),
    dark = new THREE.Color('#423e37'),
    sample = new THREE.Color()
  const batches = []
  for (const { entries, type, cut } of parts.values()) {
    const objects = entries.map(([x, y, z, s, level = -100, yaw = 0, opt]) => {
      const a = opt?.pitch ?? (r() - 0.5) * 1.04,
        b = opt?.bank ?? (r() - 0.5) * 0.82
      const dims = opt?.size ?? [s * (0.73 + r() * 0.97), s * (0.43 + r() * 0.69), s * (0.59 + r() * 0.69)]
      const at = new THREE.Vector3(x, y, z)
      const transform = new THREE.Matrix4().compose(
        at,
        q.setFromEuler(angle.set(a, yaw + (r() - 0.5) * (cut ? 0.077 : 1.69), b, 'YXZ')),
        v.set(...dims),
      )
      if (opt?.tint) sample.set(opt.tint)
      else
        sample
          .copy(base)
          .lerp(dark, r() ** 1.18)
          .multiplyScalar(0.53 + r() * 1.29)
      return { at, transform, level, colour: sample.clone(), radius: Math.max(...dims) }
    })
    const meshes = [cut ? 8 : 5, 2, 0].map((detail, i) => {
      const g = fracture(type, cut, detail)
      g.setAttribute(
        'bankLevel',
        new THREE.InstancedBufferAttribute(new Float32Array(entries.length), 1).setUsage(
          THREE.DynamicDrawUsage,
        ),
      )
      const obj = new THREE.InstancedMesh(g, material, entries.length)
      obj.castShadow = obj.receiveShadow = true
      obj.frustumCulled = false
      obj.instanceMatrix.setUsage(THREE.DynamicDrawUsage)
      group.add(obj)
      return obj
    })
    batches.push({ objects, meshes })
  }
  group.userData.batches = batches
  const sphere = new THREE.Sphere(),
    fr = new THREE.Frustum()
  const resolution = (rock, d) => {
    const scale = rock.radius + 0.135
    if (d > Math.min(380 ** 2, (scale * 653) ** 2)) return -1
    return d < (scale * 32) ** 2 ? 0 : d < (scale * 110) ** 2 ? 1 : 2
  }
  group.userData.prepareFilm = (poses) => {
    for (const { objects } of batches) holdDetail(objects, poses, resolution)
  }
  group.userData.update = (cam) => {
    fr.setFromProjectionMatrix(matrix.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse))
    for (const { objects, meshes } of batches) {
      for (const b of meshes) b.count = 0
      for (const rock of objects) {
        const level = rock.held ?? resolution(rock, cam.position.distanceToSquared(rock.at))
        if (level < 0) continue
        sphere.set(rock.at, rock.radius + 3.6)
        if (!fr.intersectsSphere(sphere)) continue
        const b = meshes[level]
        b.geometry.attributes.bankLevel.setX(b.count, rock.level)
        b.setColorAt(b.count, rock.colour)
        b.setMatrixAt(b.count++, rock.transform)
      }
      for (const b of meshes) {
        b.visible = !!b.count
        if (b.count)
          for (const a of [b.instanceMatrix, b.instanceColor, b.geometry.attributes.bankLevel]) {
            a.clearUpdateRanges()
            a.addUpdateRange(0, b.count * a.itemSize)
            a.needsUpdate = true
          }
      }
    }
  }
  return group
}
// A 108 mm cutting tool leaves a vertical section of turf and sand above
// the top of the liner. Only that cut edge follows the slope of the green.
export function cupGeometry(x, y, z, height) {
  const profile = [
    [0.0551, -0.0018, 0x48511c],
    [0.0543, 0.001, 0x617130],
    [0.0538, 0.0003, 0x646730],
    [0.0539, -0.0036, 0x675230],
    [0.054, -0.006, 0x805932],
    [0.054, -0.02, 0x594129],
    [0.054, -0.029, 0x3c2e20],
    [0.054, -0.029, 0xc6c1af],
    [0.0522, -0.029, 0xebe9db],
    [0.0514, -0.0304, 0xdeddd2],
    [0.0514, -0.04, 0xb0aba3],
    [0.0514, -0.098, 0x686864],
    [0.049, -0.116, 0x4e4c48],
    [0.0465, -0.118, 0x484746],
    [0.016, -0.118, 0x3f3e3b],
    [0.014, -0.116, 0x45443e],
    [0.014, -0.104, 0x535350],
    [0.0128, -0.103, 0x676562],
    [0.0099, -0.103, 0x565652],
    [0.0097, -0.11, 0x1e1c19],
    [0.006, -0.113, 0x151411],
  ]
  const N = 72,
    position = [],
    colour = [],
    uv = [],
    index = []
  const random = dice(Math.floor(x * 137 + z * 575))
  const c = new THREE.Color()
  for (let i = 0; i < N; i++) {
    const a = (i * 2 * Math.PI) / N,
      dx = Math.sin(a),
      dz = Math.cos(a)
    const rim = height(x + dx * 0.054, z + dz * 0.054) - y
    let offset = (random() - 0.5) * 0.00061
    for (let j = 0; j < profile.length; j++) {
      const [r, d, col] = profile[j]
      const fade = Math.max(0, 1 + d / 0.029)
      const radius = r + offset * fade
      const py = d + fade * (rim + 0.001 * (random() - 0.5))
      position.push(radius * dx, py, radius * dz)
      c.setHex(col).multiplyScalar(j < 7 ? 0.67 + 0.62 * random() : 0.95 + 0.06 * random())
      colour.push(c.r, c.g, c.b)
      uv.push(radius * dx, radius * dz)
      if (j && j !== 7) {
        const m = i * profile.length + j,
          n = ((i + 1) % N) * profile.length + j
        index.push(m - 1, n - 1, m, m, n - 1, n)
      }
    }
  }
  const geometry = new THREE.BufferGeometry()
  geometry.setAttribute('position', new THREE.Float32BufferAttribute(position, 3))
  geometry.setAttribute('color', new THREE.Float32BufferAttribute(colour, 3))
  geometry.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2))
  geometry.setIndex(index)
  geometry.computeVertexNormals()
  return geometry
}

export function flags(list, colour = '#f6f5ed', ground) {
  const g = new THREE.Group()
  const stick = flagsticks(colour)
  const hole = join(
    new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.85 }),
    {
      vpars: 'varying vec3 vCup;',
      vertex: 'vec3 transformed=position;vCup=position;',
      fpars: 'varying vec3 vCup;',
      albedo: `
      if(vCup.y>-.028){
        float dirt=vnoise(vec2(1.91*vCup.x-vCup.z,vCup.y)*1412.);
        diffuseColor.rgb*=.45+1.31*dirt;
      }else if(vCup.y<-.117){
        float a=atan(vCup.x,vCup.z);
        vec2 d=vec2(length(vCup.xz)-.031,(fract(a*1.27324+.5)-.5)*.02435);
        diffuseColor.rgb*=.027+.973*smoothstep(.006,.007,length(d));
      }`,
      ao: `float light=.19+.81*smoothstep(-.08,.0,vCup.y);
        reflectedLight.indirectDiffuse*=light;
        reflectedLight.directDiffuse*=light;
        reflectedLight.directSpecular*=.33*light;
        reflectedLight.indirectSpecular*=.15*light;`,
    },
    'hole',
  )
  for (const [x, y, z] of list) {
    g.add(...stick(x, y, z))
    if (ground) {
      ground.open(x, z, 0.054)
      const h = new THREE.Mesh(cupGeometry(x, y, z, ground.height), hole)
      h.position.set(x, y, z)
      h.receiveShadow = true
      g.add(h)
    }
  }
  return g
}
