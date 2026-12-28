// Every tree in the place. Near ones are whole; further ones are pictures of themselves taken from 36 sides,
// which still catch the sun properly because each picture remembers which way its leaves face.
import * as THREE from 'three'
import { G, NOISE, WIND, join, dice, clamp, lerp } from '../shared.js'
import { storeSurface, viewMath, crownVertex, crownFunctions, crownPixel, crownLight } from './crowns.js'
import { HABIT, KINDS, grow } from './grow.js'
import { woodlight } from './woodlight.js'
import { coverMap } from './shade.js'
import {
  shadowInView,
  crownBounds,
  crownEnvelope,
  crownBudget,
  crownRange,
  canopyForTake,
  reachGLSL,
} from './culling.js'
import { rootField } from './contact.js'
import { geologicalNoise } from '../stone.js'
import { barkFragment, barkBump } from './bark.js'
import { treeBend } from './wind.js'
import { horizon, horizonTest } from './horizon.js'
import { closeLeaves } from './foliage.js'
import { leafSheet } from './leaves.js'
import { pigment, perforatedSurface, throughSky } from './pigment.js'

const F = 6,
  FORMS = 2
const OCTA = /* glsl */ `
vec3 octaDir(vec2 c){ vec2 p=vec2(c.x+c.y,c.x-c.y)*.5; return normalize(vec3(p.x,1.-abs(p.x)-abs(p.y),p.y)); }
vec2 octaAt(vec3 d){ d.y=max(d.y,.001); vec2 p=d.xz/(abs(d.x)+d.y+abs(d.z)); return vec2(p.x+p.y,p.x-p.y); }
`
const BARK = /* glsl */ `float barkAt(vec2 u){ vec2 p=u*vec2(26.,3.8); p.x+=vnoise(p*.52)*2.;
  float ribs=vnoise(p)*.6+vnoise(p*vec2(2.7,2.3))*.4;
  return smoothstep(.12,.84,ribs)*.76+.24*vnoise(p*8.1); }`
export function forest(rd, ground, { near = 46, mid = 132, pixels: PX = 192, sun, film = false } = {}) {
  const { map, bumps } = leafSheet(),
    group = new THREE.Group(),
    kinds = []
  for (const k of KINDS)
    for (let f = 0; f < FORMS; f++) {
      const full = grow(k, f + 1, 0)
      const light = grow(k, f + 1, 1, full.userData.skylight)
      // Label the four corners of a spray with the same one-based
      // address. Close shoots replace all four corners together.
      if (film)
        full.userData.sprigs?.forEach(({ at }, i) => {
          for (let j = at; j < at + 4; j++) full.attributes.pivot.setW(j, i + 1)
        })
      kinds.push({ k, f, full, light, tall: HABIT[k].tall, ...crownEnvelope(full, light) })
    }
  const twigs = closeLeaves(
    group,
    near < 30 ? { range: 3.6, budget: 128 } : near > 49 ? { range: 8.45, budget: 612 } : undefined,
  )
  const layerOf = (k, f) => KINDS.indexOf(k) * FORMS + f

  // ---- portraits
  const L = kinds.length,
    target = () => {
      const t = new THREE.WebGLArrayRenderTarget(F * PX, F * PX, L, {
        generateMipmaps: true,
        minFilter: THREE.LinearMipmapLinearFilter,
        magFilter: THREE.LinearFilter,
      })
      t.texture.anisotropy = 4
      return t
    }
  const seen = target(),
    facing = target()
  // A render of just one cell would otherwise regenerate the whole array's
  // mip chain, 1,296 times. Allocate it once and build after the last cell.
  for (const t of [seen, facing]) {
    rd.initRenderTarget(t)
    t.texture.generateMipmaps = false
  }
  {
    const cam = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 100),
      sc = new THREE.Scene(),
      u = { map: { value: map }, bumps: { value: bumps }, uMode: { value: 0 } }
    const m = new THREE.ShaderMaterial({
      uniforms: u,
      side: THREE.DoubleSide,
      vertexShader:
        'attribute vec4 aux; attribute vec3 tint; varying vec2 vUv; varying vec3 vN,vT,vP; varying vec4 vA; void main(){ vUv=uv; vN=normal; vT=tint; vA=aux; vP=position; gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.); }',
      fragmentShader: `uniform sampler2D map,bumps; uniform float uMode; varying vec2 vUv; varying vec3 vN,vT,vP; varying vec4 vA; ${NOISE}${BARK}${storeSurface}${pigment}${perforatedSurface}
      void main(){ vec3 c; vec3 n=normalize(vN); if(vA.z>1.5)c=vT; else if(vA.z>.5){ vec4 t=texture2D(map,vUv); // Mip alpha measures area. Preserve small, sparse eucalyptus leaves
        // in the atlas by accepting that fraction of covered pixels.
        float stochastic=fract(ign(gl_FragCoord.xy)+vA.w*.87+dot(vUv,vec2(39.13,76.1)));
        if(t.a<.023+.939*stochastic)discard; vec4 b=texture2D(bumps,vUv); c=t.rgb*vT*leafReflectance; n=shootNormal(n,vP,vUv,b.xy); } else c=vT*(.5+.8*barkAt(vUv));
        gl_FragColor=uMode<.5?vec4(sqrt(c),1.):storeSurface(n,vA.y); }`,
    })
    const mesh = new THREE.Mesh(kinds[0].full, m)
    mesh.frustumCulled = false
    sc.add(mesh)
    const was = rd.getClearColor(new THREE.Color()),
      wa = rd.getClearAlpha(),
      sh = rd.shadowMap.autoUpdate
    rd.shadowMap.autoUpdate = false
    kinds.forEach((q, i) => {
      mesh.geometry = q.full
      Object.assign(cam, { left: -q.r, right: q.r, top: q.r, bottom: -q.r, near: 0.00001, far: q.r * 6 })
      cam.updateProjectionMatrix()
      for (const [t, mode] of [
        [seen, 0],
        [facing, 1],
      ]) {
        u.uMode.value = mode
        rd.setClearColor(0, 0)
        for (let y = 0; y < F; y++)
          for (let x = 0; x < F; x++) {
            const a = (x / (F - 1)) * 2 - 1,
              b = (y / (F - 1)) * 2 - 1,
              px = (a + b) / 2,
              pz = (a - b) / 2,
              d = new THREE.Vector3(px, 1 - Math.abs(px) - Math.abs(pz), pz).normalize()
            cam.position.copy(d).multiplyScalar(q.r * 3)
            cam.position.y += q.mid
            cam.up.set(0, 1, 0)
            cam.lookAt(0, q.mid, 0)
            cam.updateMatrixWorld()
            t.texture.generateMipmaps = i === kinds.length - 1 && x === F - 1 && y === F - 1
            t.viewport.set(x * PX, y * PX, PX, PX)
            t.scissor.copy(t.viewport)
            t.scissorTest = true
            rd.setRenderTarget(t, i)
            rd.clear()
            rd.render(sc, cam)
          }
      }
    })
    mesh.removeFromParent()
    m.dispose()
    rd.setRenderTarget(null)
    rd.setClearColor(was, wa)
    rd.shadowMap.autoUpdate = sh
  }

  // ---- where they stand: x, y, z, height; turn, width, colour, layer
  const T = [],
    defaultSeed = dice(931)
  const add = (k, x, z, h, w = 1, seed = defaultSeed()) => {
    const f = (seed * 7.13) % 1 < 0.5 ? 0 : 1
    T.push([x, ground.height(x, z) - 0.05, z, h, seed * 6.283, w, (seed * 3.7) % 1, layerOf(k, f)])
  }

  const foot = { uPlay: ground.uniforms.uPlay, uMidHeight: ground.uniforms.uMid }
  const vpars =
    reachGLSL +
    `uniform float uMid,uRadius; uniform bool uHold; varying float vEdge; uniform sampler2D uPlay,uMidHeight;
    attribute vec4 iAt, iHow; attribute vec4 pivot; uniform vec3 uLeafEye; varying float vSolid; varying vec3 vTreeP; attribute vec4 aux; attribute vec3 tint; varying vec4 vA; varying vec3 vT; varying vec2 vLeaf; varying float vFar, vHue; uniform float uTall; uniform highp sampler2DArray uCanopy; ${NOISE}${WIND}${treeBend}
    vec3 turned(vec3 p,float a){ float c=cos(a),s=sin(a); return vec3(c*p.x+s*p.z,p.y,c*p.z-s*p.x); }
    vec3 planted(vec3 p){ float k=iAt.w/uTall; p=turned(p,iHow.x)*k*vec3(iHow.y,1.,iHow.y); p+=iAt.xyz;
      // Low roots can span several metres of sloping soil. Sample the
      // same graded surface used for the feet of the trunks.
      float local=p.y-iAt.y;
      if(local<.81&&aux.z<.5){
        float edge=max(abs(p.x),abs(p.z));
        float ground=iAt.y+.05;
        if(edge<378.)ground=textureLod(uPlay,p.xz/768.+.5,0.).r;
        else if(edge<780.)ground=textureLod(uMidHeight,p.xz/1600.+.5,0.).r;
        // Follow the downhill slope all the way to the soil, even under
        // a metre-wide fig buttress. Let the uphill root bury itself
        // rather than reverse the winding by folding a ring through it.
        p.y+=min(.47,ground-iAt.y-.05)*(1.-smoothstep(.04,.81,local));
      }
      return p+treeBend(p,iAt.y); }`
  const bounds = {
    uDetail: { value: new THREE.Vector2() },
    uNear: { value: near },
    uMid: { value: mid },
    uHold: { value: false },
  }
  const cutout = (from, to) =>
    `float dz=coverageSample(gl_FragCoord.xy,uFrame); ${from ? `if(dz<1.-smoothstep(${from}*.88,${from},vFar)) discard;` : ''} ${to ? `if(dz>=1.-smoothstep(${to}*.88,${to},vEdge)) discard;` : ''}`
  const make = (q, full) => {
    const mt = join(
      new THREE.MeshStandardMaterial({
        roughness: 0.62,
        side: THREE.DoubleSide,
        defines: { STANDARD: '', W_LEAF: '' },
        envMapIntensity: 0.85,
      }),
      {
        uniforms: {
          ...foot,
          uRadius: { value: q.r },
          uBarkStyle: {
            value: q.k === 'gum' ? 1 : q.k === 'poinciana' ? 0.39 : q.k === 'fig' ? 0.49 : 0.136,
          },
          uMineral: { value: geologicalNoise },
          uCanopy: ground.uniforms.uCanopy,
          map2: { value: map },
          bumps: { value: bumps },
          uTall: { value: q.tall },
          ...bounds,
          ...twigs.settings,
        },
        vpars: vpars + (film ? 'uniform sampler2D uLeafMask;' : ''),
        normal: 'vec3 objectNormal=normalize(turned(normal,iHow.x)*vec3(1.,iHow.y,1.));',
        vertex: `vec3 transformed=planted(position); vA=aux; vT=tint; vTreeP=transformed;
          vSolid=9999.;
          if(pivot.w>.5){
            ${
              film
                ? `if(uHold){
              if(iHow.w>.5){
                int k=int(iHow.w+pivot.w)-2, width=textureSize(uLeafMask,0).x;
                if(texelFetch(uLeafMask,ivec2(k%width,k/width),0).r>.5)vSolid=0.;
              }
            }else`
                : ''
            }
            {
              float k=iAt.w/uTall;
              vec3 centre=turned(pivot.xyz,iHow.x)*k*vec3(iHow.y,1.,iHow.y)+iAt.xyz;
              vSolid=distance(uLeafEye,centre)/clamp(sqrt(k*iHow.y),.58,1.09);
            }
          }
          float cover=textureLod(uCanopy,vec3(transformed.xz/768.+.5,0.),1.).g;
          vA.y*=mix(.45+.55*cover,1.,smoothstep(.12,.85,position.y/uTall));
          // Dampen the very bottom of each exposed root under the wet
          // strip of bark where lichens and soil collect.
          if(vA.z<.5&&position.y<.43){
            float y=position.y*iAt.w/uTall-.05;
            float soil=1.-smoothstep(.008,.21,y);
            vT*=mix(vec3(1.),vec3(.34,.39,.29),soil);
            vA.y*=1.-.47*soil;
          }
          vT*=mix(vec3(.76,.83,.92),vec3(1.),smoothstep(.14,.92,position.y/uTall)); vLeaf=uv; vHue=iHow.z;
          float range=distance(cameraPosition,iAt.xyz+vec3(0.,iAt.w*.4,0.));
          vFar=range/clamp(.105*iAt.w,.38,1.);
          vEdge=${full ? 'vFar' : 'range*uMid/screenRange(2.*uRadius*iAt.w/uTall*max(1.,iHow.y),iAt.w,uMid)'};
          if(uHold){vFar=uMid;vEdge=0.;}`,
        fpars: `varying float vEdge; uniform sampler2D map2,bumps; uniform float uNear,uMid,uLeafRange,uWet; varying float vSolid; varying vec4 vA; varying vec3 vT; varying vec2 vLeaf; varying float vFar, vHue; ${barkFragment}${pigment}${perforatedSurface}`,
        albedo: `${full ? cutout('', 'uNear') : cutout('uNear', 'uMid')} vec3 wLeaf=vec3(0.); float bk=0.; vec3 leafDetail=vec3(.5);
        if(vA.z>1.5){
          diffuseColor.rgb=vT;
          if(vA.z<1.9){
            float sharp=1.-smoothstep(.06,.57,fwidth(vLeaf.x));
            float ridge=1.-smoothstep(.009,.114,abs(vLeaf.x));
            float striation=vnoise(vLeaf*vec2(21.,6.)+vA.w);
            float dry=smoothstep(.857,1.12,vLeaf.y+.082*striation-.091*vA.w);
            diffuseColor.rgb*=1.+sharp*(.38*ridge+.27*(striation-.5));
            diffuseColor.rgb=mix(diffuseColor.rgb,vec3(.113,.044,.009),.62*dry);
            leafDetail.x+=.093*sharp*sign(vLeaf.x)*(1.-ridge);
          } else if(vA.z>2.1){
            float curl=vnoise(vLeaf*vec2(5.,13.)+vA.w);
            float veins=abs(fract(vLeaf.x*(5.+2.3*vLeaf.y)+.31*curl)-.5);
            float specks=vnoise(vLeaf*vec2(11.,24.)+curl*.9);
            float detail=1.-smoothstep(.046,.21,max(fwidth(vLeaf.x),fwidth(vLeaf.y)));
            if(vA.z>2.4){
              float gold=1.-smoothstep(.46,.69,.69*specks+.31*curl+.41*pow(abs(vLeaf.x),4.));
              float lip=1.-smoothstep(.71,.94,vLeaf.y-.16*(curl-.5));
              diffuseColor.rgb=mix(diffuseColor.rgb,vec3(1.,.761,.348),.97*gold*lip);
            }
            float striae=1.-smoothstep(.041,.166,veins);
            diffuseColor.rgb*=1.+(.211*(curl-.5)-.173*striae+.238*(specks-.5))*detail;
          }
          wLeaf=diffuseColor.rgb*vec3(.82,.89,.67)*vA.y*.49;
        }
        else if(vA.z>.5){
          if(vSolid<uLeafRange&&dz<1.-smoothstep(.708*uLeafRange,uLeafRange,vSolid))discard;
          vec2 lf=vLeaf, gx=dFdx(vLeaf), gy=dFdy(vLeaf);
          vec4 t=textureGrad(map2,lf,gx,gy); vec2 X=gx*vec2(2048.), Y=gy*vec2(2048.); float mip=max(0.,.5*log2(max(dot(X,X),dot(Y,Y)))); float dith=fract(dz+vA.w*.949+vHue*.742);
          dith=fract(dith+dot(lf,vec2(27.3,49.78)));
          float threshold=mix(.49+.23*(dith-.5),.021+.937*dith,smoothstep(.5,3.81,mip));
          if(t.a<threshold) discard;
          diffuseColor.rgb=t.rgb*vT*leafReflectance*castOfTree(vHue);
          leafDetail=textureGrad(bumps,lf,gx,gy).rgb;
          wLeaf=diffuseColor.rgb*vec3(1.,1.12,.64)*leafDetail.b*(.65+.79*vA.y); }
        else {vec4 skin=rind(vTreeP,vLeaf,vT);bk=skin.a;diffuseColor.rgb=skin.rgb;}`,
        rough: 'roughnessFactor=vA.z>.5?.479+.15*leafDetail.b+.13*(1.-vA.y)-.089*uWet:.93;',
        bump: `if(vA.z>.5){
        normal=normalize(vNormal);
        normal=shootNormal(normal,-vViewPosition,vLeaf,leafDetail.xy);
        if(dot(normal,vViewPosition)<0.)normal=-normal;
      }else{${barkBump}}`,
        ao: `reflectedLight.indirectDiffuse*=vA.z>.5?.218+.786*vA.y:.84*vA.y;
        reflectedLight.indirectSpecular*=vA.y*vA.y*(.133+.081*uWet);
        reflectedLight.directDiffuse*=mix(vA.z>.5?.68:.26,1.,vA.y);
        reflectedLight.directSpecular*=vA.y*(.189+.17*uWet);
        ${throughSky}`,
      },
      'leaf' + (full ? 'F' : 'M'),
    )
    mt.defaultAttributeValues = { pivot: [0, 0, 0, 0] }
    return mt
  }
  const depth = (q) =>
    new THREE.ShaderMaterial({
      uniforms: { ...G, ...foot, map2: { value: map }, uTall: { value: q.tall } },
      side: THREE.DoubleSide,
      vertexShader:
        vpars +
        'void main(){ vA=aux; vLeaf=uv; gl_Position=projectionMatrix*viewMatrix*vec4(planted(position),1.); }',
      fragmentShader: `#include <packing>
    ${NOISE}
    uniform sampler2D map2;
    uniform vec2 uShadowOffset;
    varying vec4 vA;
    varying vec2 vLeaf;
    void main(){
      if(vA.z>.5&&vA.z<1.5){
        float cover=texture2D(map2,vLeaf).a;
        // Anchor coverage to the light-space raster. Shifting the map
        // under a moving camera must not open new holes in a still crown.
        float threshold=fract(ign(gl_FragCoord.xy+uShadowOffset)+dot(vLeaf,vec2(63.74,58.68))+vA.w*.77);
        if(cover<.035+.97*threshold)discard;
      }
      gl_FragColor=packDepthToRGBA(gl_FragCoord.z);
    }`,
    })
  const batch = (q, geo, mt, n, dyn = true) => {
    const g = new THREE.InstancedBufferGeometry()
    g.index = geo.index
    for (const [a, b] of Object.entries(geo.attributes)) g.setAttribute(a, b)
    const at = new THREE.InstancedBufferAttribute(new Float32Array(n * 4), 4),
      how = new THREE.InstancedBufferAttribute(new Float32Array(n * 4), 4)
    if (dyn) {
      at.setUsage(THREE.DynamicDrawUsage)
      how.setUsage(THREE.DynamicDrawUsage)
    }
    g.setAttribute('iAt', at)
    g.setAttribute('iHow', how)
    g.instanceCount = 0
    const m = new THREE.Mesh(g, mt)
    m.frustumCulled = false
    m.castShadow = m.receiveShadow = true
    m.customDepthMaterial = depth(q)
    group.add(m)
    return { m, g, at, how, n: 0, max: n }
  }
  const put = (b, t, tag = t[7]) => {
    if (b.n >= b.max) return
    b.at.setXYZW(b.n, t[0], t[1], t[2], t[3])
    b.how.setXYZW(b.n++, t[4], t[5], t[6], tag)
  }
  const send = (b) => {
    b.g.instanceCount = b.n
    b.m.visible = b.n > 0
    if (!b.n) return
    for (const a of [b.at, b.how]) {
      a.clearUpdateRanges()
      a.addUpdateRange(0, b.n * 4)
      a.needsUpdate = true
    }
  }
  let cells,
    far,
    held,
    lock = null,
    fixedRange = 1e6,
    worldLight,
    skyline,
    lots = [],
    still = [],
    mirrored = [],
    casters = [],
    lastAt = new THREE.Vector3(1e9)
  const filmEye = new THREE.Vector4(0, 0, 0, fixedRange)
  const CELL = 48,
    key = (x, z) => Math.floor(x / CELL) * 4096 + Math.floor(z / CELL)
  const roots = rootField()
  function* nearby(x, z, radius) {
    for (let i = Math.floor((x - radius) / CELL); i <= Math.floor((x + radius) / CELL); i++)
      for (let j = Math.floor((z - radius) / CELL); j <= Math.floor((z + radius) / CELL); j++) {
        const c = cells.get(i * 4096 + j)
        if (c) yield* c
      }
  }

  function plant() {
    ground.uniforms.uCanopy.value = coverMap(T)
    ground.uniforms.uRootSoil.value = roots.texture
    ground.uniforms.uRootOrigin.value = roots.origin
    cells = new Map()
    for (const t of T) {
      const k = key(t[0], t[2])
      let c = cells.get(k)
      if (!c) cells.set(k, (c = []))
      c.push(t)
    }
    const hide = new THREE.ShaderMaterial({
      vertexShader: 'void main(){gl_Position=vec4(2.,2.,2.,1.);}',
      fragmentShader: 'void main(){discard;}',
      side: THREE.DoubleSide,
    })
    // A film can span several cells of dense forest. A clipped list
    // would make a tree vanish as another enters the field of view.
    const capacity = kinds.map(() => 1)
    if (film) for (const t of T) capacity[t[7]]++
    const visibleLot = (q, i, original) => {
      const full = batch(q, q.full, original?.full.m.material ?? make(q, true), film ? capacity[i] : 220)
      const mid = batch(q, q.light, original?.mid.m.material ?? make(q, false), film ? capacity[i] : 900)
      full.m.castShadow = mid.m.castShadow = false
      return { full, mid }
    }
    // All passes share template vertices and materials. Separate instance
    // buffers avoid replacing a list still in use by a pending draw.
    lots = kinds.map((q, i) => visibleLot(q, i))
    mirrored = kinds.map((q, i) => visibleLot(q, i, lots[i]))
    casters = [0, 1].map((level) =>
      kinds.map((q, i) => ({
        full: level === 0 ? batch(q, q.full, hide, film ? capacity[i] : 240) : null,
        mid: batch(q, q.light, hide, film ? capacity[i] : 1100),
      })),
    )
    for (const b of casters.flat()) {
      if (b.full) b.full.m.receiveShadow = false
      b.mid.m.receiveShadow = false
    }
    // The wide map retains all survey trees across camera changes.
    const close = T.filter((t) => Math.hypot(t[0], t[2]) < sun.casterRadius)
    still = kinds.map((q, i) => {
      const L = close.filter((t) => t[7] === i),
        b = batch(q, q.light, hide, Math.max(1, L.length), false)
      for (const t of L) put(b, t)
      send(b)
      b.m.receiveShadow = false
      b.keep = L.length > 0
      return b
    })
    // the pictures
    const g = new THREE.InstancedBufferGeometry()
    g.setAttribute('position', new THREE.Float32BufferAttribute([-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], 3))
    g.setAttribute('normal', new THREE.Float32BufferAttribute([0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1], 3))
    g.setIndex([0, 1, 2, 0, 2, 3])
    g.setAttribute(
      'iAt',
      new THREE.InstancedBufferAttribute(Float32Array.from(T.flatMap((t) => t.slice(0, 4))), 4),
    )
    g.setAttribute(
      'iHow',
      new THREE.InstancedBufferAttribute(Float32Array.from(T.flatMap((t) => t.slice(4, 8))), 4),
    )
    g.instanceCount = T.length
    if (film) {
      held = new THREE.InstancedBufferAttribute(new Uint8Array(T.length), 1)
      g.setAttribute('iHeld', held.setUsage(THREE.DynamicDrawUsage))
    }
    const size = kinds.map((q) => new THREE.Vector3(q.r, q.mid, q.tall))
    const atlas = {
      uSeen: { value: seen.texture },
      uFacing: { value: facing.texture },
      uSize: { value: size },
      uViews: { value: F },
      uSizePx: { value: PX },
    }
    skyline = horizon(ground)
    const mt = join(
      new THREE.MeshStandardMaterial({
        roughness: 0.77,
        defines: {
          STANDARD: '',
          W_LEAF: '',
          W_CROWN: '',
          W_WRITE_DEPTH: PX > 209 ? 1 : 0,
          W_FILM: film ? 1 : 0,
        },
        envMapIntensity: 0.86,
      }),
      {
        uniforms: {
          ...atlas,
          ...skyline.uniforms,
          uFilmEye: { value: filmEye },
          uCanopyLights: { value: sun.lights.map((l) => l.shadow.matrix) },
          ...bounds,
        },
        vpars:
          `attribute vec4 iAt,iHow; uniform float uMid; uniform vec3 uSize[${L}];
          #if W_FILM
            attribute float iHeld;
            uniform bool uHold;
            uniform vec4 uFilmEye;
          #endif
          ` +
          reachGLSL +
          viewMath +
          horizonTest,
        normal: 'vec3 objectNormal=vec3(0.,1.,0.);',
        vertex: crownVertex,
        fpars: viewMath + OCTA + crownFunctions + pigment,
        albedo: crownPixel,
        bump: 'normal=normalize(mat3(viewMatrix)*crownNormal);',
        ao: crownLight,
      },
      'picture',
    )
    worldLight = woodlight(rd, g, atlas, OCTA, { resolution: PX < 160 ? 1536 : PX > 209 ? 3584 : 2560 })
    far = new THREE.Mesh(g, mt)
    far.frustumCulled = false
    far.receiveShadow = true
    group.add(far)
  }
  const fr = new THREE.Frustum(),
    reflectionFrustum = new THREE.Frustum(),
    pv = new THREE.Matrix4()
  const turnWas = new THREE.Quaternion(),
    shadowTrees = []
  let lastZoom = -1,
    lastSunHeight = -1,
    lastAspect = -1,
    treeCount = 0
  function reset(batches) {
    for (const b of batches) {
      if (b.full) b.full.n = 0
      b.mid.n = 0
    }
  }
  function upload(batches) {
    for (const b of batches) {
      if (b.full) send(b.full)
      send(b.mid)
    }
  }
  function show(batches, visible) {
    for (const b of batches) {
      if (b.full) b.full.m.visible = visible && b.full.n > 0
      b.mid.m.visible = visible && b.mid.n > 0
    }
  }
  function include(batches, item, cam) {
    const t = item.tree
    const x = t[0] - cam.position.x,
      y = t[1] + t[3] * 0.4 - cam.position.y,
      z = t[2] - cam.position.z
    const d = Math.sqrt(x * x + y * y + z * z) / item.scale
    if (d * item.scale > item.reach + 1.5) return
    const lot = batches[t[7]],
      limit = bounds.uNear.value
    if (d < limit + 1.5) {
      put(lot.full, t)
      if (batches === lots) twigs.consider(t, kinds[t[7]])
    }
    if (d > limit * 0.88 - 1.5) put(lot.mid, t)
  }
  function prepareFilm(poses) {
    if (!film) return
    lock = poses?.length
      ? canopyForTake(poses, nearby, kinds, { near, mid, pixels: PX, height: rd.domElement.height })
      : null
    bounds.uHold.value = !!lock
    twigs.prepareFilm(poses, lock, kinds, rd.domElement.width / rd.domElement.height)
    for (let i = 0; i < T.length; i++) held.array[i] = lock?.has(T[i]) ? 1 : 0
    if (lock) {
      skyline.prune(poses, T, kinds, held.array)
      const { center, radius } = new THREE.Sphere().setFromPoints(poses.map(({ eye }) => eye))
      // Below five degrees of angular displacement, keep a single
      // measured direction and use the depth relief for parallax.
      fixedRange = radius / Math.sin((5 * Math.PI) / 180)
      filmEye.set(center.x, center.y, center.z, fixedRange)
    }
    held.needsUpdate = true
    lastZoom = -1
  }
  function includeTake(batches, frustum) {
    for (const { tree, full, sphere, shoots } of lock.values()) {
      if (!frustum.intersectsSphere(sphere)) continue
      const lot = batches[tree[7]]
      // Mesh batches already identify their species. In the visible
      // pass, use iHow.w for this tree's row in the shoot mask.
      put(full ? lot.full : lot.mid, tree, batches === lots ? (shoots ?? 0) : 0)
    }
  }
  function update(cam, zoom = 1) {
    roots.update(cam.position, nearby, kinds)
    if (!lock) skyline.update(cam)
    G.uCastRange.value = mid * zoom
    G.uShadowEye.value.copy(cam.position)
    bounds.uNear.value = near * zoom
    bounds.uMid.value = mid * zoom
    const budget = crownBudget(
      PX,
      G.uViewportHeight.value * 0.5 * cam.projectionMatrix.elements[5],
      bounds.uMid.value,
    )
    if (
      !lock &&
      lastZoom === zoom &&
      lastSunHeight === G.uSun.value.y &&
      lastAspect === cam.aspect &&
      bounds.uDetail.value.x === budget.scale &&
      lastAt.distanceToSquared(cam.position) < (twigs.drawn ? 0.0025 : 0.035) &&
      Math.abs(turnWas.dot(cam.quaternion)) > 0.999974
    )
      return
    bounds.uDetail.value.set(budget.scale, budget.limit)
    lastZoom = zoom
    lastSunHeight = G.uSun.value.y
    lastAspect = cam.aspect
    lastAt.copy(cam.position)
    turnWas.copy(cam.quaternion)
    fr.setFromProjectionMatrix(pv.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse))
    if (!lock) twigs.begin(cam, fr, zoom)
    reset(lots)
    treeCount = 0
    const reach = bounds.uMid.value
    // The on-screen trees and the ones that cast into the two moving
    // cascades share this candidate set. Include tall off-camera crowns
    // whose long shadows reach into the shaded area at low sun.
    const shadowRadius = reach * 0.87 + Math.min(185, 39 / Math.max(0.08, G.uSun.value.y)) + 18
    const edge = Math.max(budget.limit + 2, shadowRadius)
    for (const t of nearby(cam.position.x, cam.position.z, edge)) {
      const x = t[0] - cam.position.x,
        y = t[1] + t[3] * 0.4 - cam.position.y,
        z = t[2] - cam.position.z
      const d2 = x * x + y * y + z * z
      if (d2 > edge * edge) continue
      const limit = crownRange(t[3], t[5], kinds[t[7]], budget, reach)
      if (d2 > Math.max(shadowRadius, limit + 2) ** 2) continue
      const item = shadowTrees[treeCount] ?? (shadowTrees[treeCount] = { sphere: new THREE.Sphere() })
      treeCount++
      item.tree = t
      item.scale = clamp(0.105 * t[3], 0.38, 1)
      item.reach = limit
      item.distance = Math.sqrt(d2)
      const sphere = crownBounds(item.sphere, t, kinds[t[7]])
      sphere.radius += 0.018 * item.distance
      if (!lock && fr.intersectsSphere(sphere)) include(lots, item, cam)
    }
    if (lock) includeTake(lots, fr)
    else twigs.finish()
    upload(lots)
  }
  function reflect(cam) {
    filmEye.w = 1e6
    twigs.reflect(true)
    show(lots, false)
    reflectionFrustum.setFromProjectionMatrix(
      pv.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse),
    )
    reset(mirrored)
    if (lock) includeTake(mirrored, reflectionFrustum)
    else
      for (let i = 0; i < treeCount; i++) {
        const item = shadowTrees[i]
        if (reflectionFrustum.intersectsSphere(item.sphere)) include(mirrored, item, cam)
      }
    upload(mirrored)
  }
  function cascade(index) {
    for (const b of still) b.m.visible = index === 2 && b.keep
    for (const pass of casters) show(pass, false)
    if (index === 2) return
    const light = sun.lights[index].shadow.getFrustum()
    const pass = casters[index],
      direction = G.uSun.value
    reset(pass)
    for (let i = 0; i < treeCount; i++) {
      const item = shadowTrees[i]
      const t = item.tree
      if (!light.intersectsSphere(item.sphere)) continue
      const cast = Math.min(185, (t[3] * 1.16 + 5) / Math.max(0.08, direction.y))
      if (item.distance > bounds.uMid.value * 0.867 + item.sphere.radius + cast) continue
      if (!shadowInView(fr, item.sphere, direction, cast)) continue
      const b = pass[t[7]]
      // Hold the same geometry in the fine shadow as in the camera for
      // the whole take, even where just its shadow is visible.
      const detailed =
        index === 0 && (lock ? lock.get(t)?.full : item.distance < bounds.uNear.value * 0.932 * item.scale)
      put(detailed ? b.full : b.mid, t)
    }
    upload(pass)
  }
  function after() {
    filmEye.w = fixedRange
    twigs.reflect(false)
    show(lots, true)
    show(mirrored, false)
    for (const pass of casters) show(pass, false)
    for (const b of still) b.m.visible = false
  }
  return {
    group,
    prepareFilm,
    add,
    plant,
    update,
    list: T,
    twigs,
    shade: () => worldLight.refresh(),
    cascade,
    reflect,
    after,
  }
}
// fills a place from its survey: measured crowns nearby, canopy height further out, and scrub along the edges
export function populate(f, geo, ground, plan, { reach = 2500, seed = 1 } = {}) {
  const r = dice(3 + seed),
    P = geo.parts.trees,
    d = P.data,
    { dist } = ground
  // Surface distances saturate at 4 m. A tree with a large crown needs
  // 3.6 m, plus a verge at the road. Clamp the requested road clearance,
  // otherwise even a canopy hundreds of metres from a road disappears.
  const taken = (x, z, gap) =>
    dist.road(x, z) < Math.min(4, gap + 0.5) ||
    Math.min(
      dist.fairway(x, z),
      dist.green(x, z),
      dist.tee(x, z),
      dist.bunker(x, z),
      dist.path(x, z),
      dist.bed(x, z),
    ) < gap
  let kept = 0
  for (let i = 0; i < d.length; i += 4) {
    const x = d[i] * P.scale,
      z = d[i + 1] * P.scale,
      h = d[i + 2] * P.scale,
      R = d[i + 3] * P.scale
    if (h < 2.2) continue
    if (
      Math.abs(x) < 380 &&
      Math.abs(z) < 380 &&
      (taken(x, z, Math.min(3.6, R * 0.6)) || dist.water(x, z) < 0.4 || plan.lawn(x, z) > 0.5)
    )
      continue
    const k =
      h < 4.5
        ? 'bush'
        : plan.kinds(
            x,
            z,
            h,
            r(),
            Math.abs(x) < 780 && Math.abs(z) < 780
              ? dist.water(x, z) + (dist.water(x, z) >= 3.9 ? 99 : 0)
              : 99,
          )
    f.add(k, x, z, h * (0.92 + r() * 0.2), k === 'bangalow' ? 1 : clamp((R * 2.35) / h, 0.75, 1.6), r())
    kept++
    if (h > 6 && r() < 0.5) {
      const a = r() * 6.28,
        q = R * (0.6 + r())
      const X = x + Math.cos(a) * q,
        Z = z + Math.sin(a) * q
      if (!taken(X, Z, 1.5) && dist.water(X, Z) > 0.3 && plan.lawn(X, Z) < 0.5)
        f.add('bush', X, Z, 1.8 + r() * 2.6, 0.8 + r() * 0.5, r())
    }
  }
  const E = P && geo.parts.near.span / 2,
    S = 11.5
  for (let z = -reach; z < reach; z += S)
    for (let x = -reach; x < reach; x += S) {
      const X = x + (r() - 0.5) * S * 0.95,
        Z = z + (r() - 0.5) * S * 0.95
      if (Math.max(Math.abs(X), Math.abs(Z)) < E) continue
      const h = ground.canopy(X, Z),
        t = r()
      if (h < 3.2 || t > h / 7) continue
      f.add(plan.kinds(X, Z, h, r(), 99), X, Z, h * (0.85 + r() * 0.5) + 1.5, 1.05 + r() * 0.45, r())
    }
  return kept
}
