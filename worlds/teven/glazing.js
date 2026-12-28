// The terrace glazing looks east over the ninth. Keep a low-resolution
// strip of the surveyed terrain and planted crowns in angular coordinates.
// It stores reflectance, not baked light. Sample the current sky in the
// gaps and intersect the soffit and light fittings in the window shader.
import * as THREE from 'three'
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js'
import { join, dice, G, NOISE } from '../../src/engine/shared.js'
import { SKY } from '../../src/engine/sky.js'
import { HOUSE, local, site } from './terrace.js'

function valley({ ground, trees, settings }) {
  const w = settings.quality === 'high' ? 1536 : 768,
    h = w / 4
  const data = new Uint8Array(w * h * 4),
    zBuffer = new Float32Array(w * h).fill(Infinity)
  const r = dice(1927),
    [ox, oz] = site(0, 8.897),
    eye = HOUSE.y + 1.53
  const { horizonHeight, dist } = ground
  const lawn = [58, 77, 24],
    sand = [179, 148, 115],
    road = [57, 54, 52],
    wood = [28, 42, 14]
  const draw = (i, j, d, c, f) => {
    const k = i + j * w
    if (zBuffer[k] < d) return
    zBuffer[k] = d
    for (let a = 0; a < 3; a++) data[k * 4 + a] = Math.min(255, c[a] * f)
    data[k * 4 + 3] = 255
  }
  for (let i = 0; i < w; i++) {
    const a = ((i + 0.5) * Math.PI) / w - Math.PI / 2 + HOUSE.a
    const ux = Math.sin(a),
      uz = Math.cos(a)
    let j = 0
    for (let d = 5; d < 1700; d = d * 1.046 + 0.24) {
      const x = ox + d * ux,
        z = oz + d * uz
      const high = Math.min(h, Math.round(h * (0.5 + Math.atan2(horizonHeight(x, z) - eye, d) / 0.76)))
      if (high <= j) continue
      const c =
        d < 240 && dist.bunker(x, z) < 0
          ? sand
          : d < 360 && dist.road(x, z) < 0
            ? road
            : d < 235
              ? lawn
              : wood
      const light = (0.83 + 0.28 * r()) * (d > 340 ? 0.89 : 1)
      while (j < high) draw(i, j++, d, c, light)
    }
  }
  // Keep gaps through the crown where a reflected patch of sky can
  // shine through. Depth comparisons hide crowns behind the ridge.
  for (const [x, y, z, size, , spread] of trees.list) {
    const [u, v] = local(x, z)
    const d = Math.hypot(u, v - 8.897)
    if (v <= 8.897 || size < 1.6 || d > 940 || d < 6) continue
    const X = w * (0.5 + Math.atan2(u, v - 8.897) / Math.PI)
    const Y = h * (0.5 + Math.atan2(y + 0.69 * size - eye, d) / 0.76)
    const scale = (0.315 * size * w) / (d * Math.PI)
    const samples = scale > 3 ? 17 : 6
    for (let k = 0; k < samples; k++) {
      const rim = k >= 6
      const angle = 2.4 * k + r() * 0.46
      const offset = scale * (rim ? 0.59 + 0.27 * r() : 0.49 * r())
      const x = X + offset * spread * Math.cos(angle),
        y = Y + offset * Math.sin(angle)
      const extent = scale * (rim ? 0.13 + 0.23 * r() : 0.32 + 0.29 * r())
      const a = extent * spread,
        b = extent * (0.67 + 0.61 * r())
      const bright = 0.56 + 0.52 * r() + (0.45 * (y - Y)) / scale
      for (let j = Math.max(0, Math.floor(y - b)); j <= Math.min(h - 1, y + b); j++)
        for (let i = Math.max(0, Math.floor(x - a)); i <= Math.min(w - 1, x + a); i++) {
          const t = (j - y) / b,
            edge = (i - x) ** 2 / (a * a) + t * t
          if (edge < 0.38 + 0.87 * r()) draw(i, j, d, wood, bright * (1 + 0.46 * t) * (0.68 + 0.64 * r()))
        }
    }
  }
  const map = new THREE.DataTexture(data, w, h)
  map.magFilter = THREE.LinearFilter
  map.minFilter = THREE.LinearMipmapLinearFilter
  map.generateMipmaps = map.needsUpdate = true
  return map
}

const reflection = `
  varying vec3 vPane, vWorld, vOut;
  uniform sampler2D uLandscape, uSky;
  uniform vec3 uSunCol;
  uniform vec2 uAxis;
  uniform float uWet;
  vec3 skyLight(vec3 d,float lod){
    return textureLod(uSky,vec2(atan(d.z,d.x)*.15915494+.5,asin(clamp(d.y,-1.,1.))*.31830989+.5),lod).rgb;
  }
  vec3 outside(vec3 v,vec3 worldDir) {
    vec2 polar=vec2(.5+atan(v.x+.007*vPane.x,abs(v.z))/PI,.5+asin(clamp(v.y,-1.,1.))/.76);
    vec4 land=textureLod(uLandscape,polar,.46);
    vec3 ambient=textureLod(uSky,vec2(.5,1.),6.).rgb;
    vec3 daylight=.082*max(.0,uSun.y)*uSunCol+.81*ambient;
    // Reflection rays grazing the green travel through a longer veil
    // of damp air than those ending on the lawn below the window.
    vec3 air=skyLight(worldDir,1.02);
    float distanceFade=smoothstep(-.294,.031,v.y)*(.095+.15*uWet);
    // Sky texels are transparent black, so the mip-filtered terrain is
    // already weighted by coverage at the edge of a reflected branch.
    vec3 view=air+(land.rgb*daylight-air*land.a)*(1.-distanceFade);
    // Test against the real overhang in metres. The reflection of its
    // underside meets the glass at a different height as the viewer moves.
    if(v.y>.001) {
      vec2 hit=vPane.xz+v.xz*(3.31-vPane.y)/v.y;
      float shade=1.-smoothstep(9.86,9.94,hit.y);
      if(abs(hit.x)<13.86)view=mix(view,vec3(.13,.106,.077)*daylight,shade);
    }
    return view;
  }
  vec3 insideShop(vec3 v) {
    vec3 glow=vec3(.052,.037,.021)*textureLod(uSky,vec2(.5,1.),5.).rgb;
    vec3 light=vec3(1.,.47,.123);
    // A row of recessed downlights over the displays. Test the actual
    // projected ray to keep the reflected disc elliptical at grazing angles.
    if(v.y>.018){
      vec2 hit=vPane.xz+(3.286-vPane.y)*v.xz/v.y;
      vec2 q=mod(hit-vec2(4.294,6.06),vec2(2.288,2.26))-vec2(1.144,1.13);
      if(hit.x>1.5&&hit.x<11.2&&hit.y>1.8&&hit.y<8.87){
        float d=length(q);
        glow+=light*(42.*(1.-smoothstep(.031,.056,d))+1.37*exp(-113.*d*d));
      }
    }
    if(v.z<-.02){
      vec2 back=vPane.xy+v.xy*(2.081-vPane.z)/v.z;
      float dy=abs(abs(back.y-1.794)-.143);
      float dx=abs(back.x-5.415);
      glow+=light*(16.*(1.-smoothstep(.002,.024,dy))+.74*exp(-231.*dy*dy))*(1.-smoothstep(.141,.207,dx));
    }
    return glow*(.88+.33*smoothstep(.43,.72,uCloudy)+.12*uWet);
  }

`

export function glazing(W, panes) {
  const map = { value: null }
  const material = join(
    new THREE.MeshStandardMaterial({
      side: THREE.DoubleSide,
      transparent: true,
      forceSinglePass: true,
      roughness: 0.102,
      color: '#101b18',
      depthWrite: true,
    }),
    {
      uniforms: {
        uLandscape: map,
        uSky: { value: W.air.pano },
        uAxis: { value: new THREE.Vector2(Math.cos(HOUSE.a), Math.sin(HOUSE.a)) },
      },
      vpars: 'varying vec3 vPane, vWorld, vOut;',
      vertex:
        'vec3 transformed=position; vPane=position; vOut=mat3(modelMatrix)*normal; vWorld=(modelMatrix*vec4(position,1.)).xyz;',
      fpars: reflection,
      rough: `float smudge=fbm3(vec2(vPane.x+vPane.z,vPane.y)*vec2(3.3,1.1));
      float tracks=vnoise(vec2(vPane.x+vPane.z,vPane.y)*vec2(126.,2.7));
      roughnessFactor+=.036*smudge+.047*uWet*tracks;`,
      ao: `vec3 dir=normalize(vWorld-cameraPosition);
      float incidence=dot(dir,vOut);
      // Small deviations in the glass bow each reflected tree line
      // independently. Keep transmitted scenery optically clear.
      float u=vPane.x+vPane.z;
      float bow=sin((u+3.52-8.897)*3.852);
      vec3 paneNormal=normalize(vOut+vec3(vOut.z*.002*bow,.0013*(smudge-.5),-vOut.x*.002*bow));
      vec3 refl=reflect(dir,paneNormal);
      vec3 localDir=vec3(dot(refl.xz,vec2(uAxis.x,-uAxis.y)),refl.y,dot(refl.xz,uAxis.yx));
      float f=(incidence>0.?.064:.161)+.81*pow(1.-min(1.,abs(incidence)),5.);
      diffuseColor.a=(incidence>0.?.021:.195)+.77*f+.032*smudge;
      vec3 image=incidence>0.?insideShop(localDir):outside(localDir,refl);
      reflectedLight.indirectSpecular=image*f/diffuseColor.a;
      reflectedLight.directSpecular*=.72/diffuseColor.a;`,
    },
    'verandah-glass',
  )
  const g = mergeGeometries(
    panes.map(([a, b, c, d, z, side]) =>
      side
        ? new THREE.PlaneGeometry(c - a, d - b)
            .rotateY((side * Math.PI) / 2)
            .translate(z, (b + d) / 2, (a + c) / 2)
        : new THREE.PlaneGeometry(c - a, d - b).translate((a + c) / 2, (b + d) / 2, z),
    ),
  )
  const glass = new THREE.Mesh(g, material)
  glass.rotation.y = HOUSE.a
  glass.position.set(HOUSE.x, HOUSE.y, HOUSE.z)
  glass.receiveShadow = true
  glass.renderOrder = 1
  // The outdoor renderer normally fills empty sky pixels after the opaque
  // pass. Under the roof give the windows an actual sky to composite
  // against. Leave terrain depth intact for the distance haze, occlusion
  // and lens focus, so the valley stays clear right to the horizon.
  const sky = new THREE.Mesh(
    new THREE.PlaneGeometry(2, 2),
    new THREE.ShaderMaterial({
      depthWrite: true,
      uniforms: { ...G, ...W.air.uniforms },
      vertexShader: `varying vec3 ray;
      void main(){
        vec4 farPoint=projectionMatrix*vec4(0.,0.,-1840.,1.);
        gl_Position=vec4(position.xy,farPoint.z/farPoint.w,1.);
        ray=(inverse(projectionMatrix)*gl_Position).xyz*mat3(viewMatrix);
      }`,
      fragmentShader: `varying vec3 ray; uniform vec3 uSun,uWind; uniform float uTime,uFrame;
      ${NOISE}${SKY}
      void main(){
        vec3 d=normalize(ray);
        float sampleAt=coverageSample(gl_FragCoord.yx+vec2(59.,4.),uFrame);
        gl_FragColor=vec4(wholeSky(cameraPosition,d,uSun,sampleAt,30),1.);
      }`,
    }),
  )
  sky.renderOrder = 10
  sky.frustumCulled = false
  W.scene.add(glass, sky)
  W.tick.push(() => {
    // All placements are known by the first simulation frame.
    if (!map.value) map.value = valley(W)
    const p = W.cam.position,
      [u, v] = local(p.x, p.z)
    sky.visible = Math.abs(u) < 14.12 && v < 9.08 && v > 1.32 && p.y < HOUSE.y + 3.4
    material.depthWrite = !sky.visible
    glass.renderOrder = v < 8.897 ? 3 : 1
  })
}
