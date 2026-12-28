// The pool is a thin, opaque mesh with a solid deck just below it. Render
// the submerged portion of the same skinned bodies into a separate view
// and transmit that image through the moving water surface.
import * as THREE from 'three'
import { cadence } from '../life/strokes.js'

const count = 56
const fragment = /* glsl */ `
  uniform sampler2D submerged;
  uniform vec2 surfaceSize;
  uniform int sources;
  uniform vec4 disturbance[${count}];

  float sprayNoise(vec2 p) {
    vec3 t=fract(vec3(p.xyx)*vec3(.1031,.1030,.0973));
    t+=dot(t,t.yzx+33.33);
    return fract((t.x+t.y)*t.z);
  }
  float froth(vec2 p) {
    vec2 cell=floor(p);
    vec2 f=fract(p);
    f=f*f*(3.-2.*f);
    return mix(mix(sprayNoise(cell),sprayNoise(cell+vec2(1,0)),f.x),
               mix(sprayNoise(cell+vec2(0,1)),sprayNoise(cell+vec2(1,1)),f.x),f.y);
  }
  vec3 wavesAt(vec2 p, float t) {
    float footprint=max(.0001,length(fwidth(p)));
    float scale=1.-smoothstep(.009,.10,footprint);
    vec2 wind=vec2(cos(p.y*14.+t*3.9)+sin(p.x*9.-t*2.9),sin(p.x*15.+t*3.2));
    p+=wind*.017;
    vec3 total=vec3(0.);
    for(int i=0;i<${count};i++) {
      if(i>=sources) break;
      vec4 wave=disturbance[i];
      vec2 r=p-wave.xy;
      float r2=dot(r,r);
      if(r2>1.44) continue;
      float d=sqrt(r2+.00002);

      float edge=exp(-3.24*d)*wave.w;
      float theta=34.*(d-.67*wave.z);
      float crest=sin(theta+4.*r.x+2.*r.y)*.7+.3*sin(1.78*theta+1.);
      total.xy+=r/d*(crest*.329+.064)*edge*scale;
      total.z+=edge*(.62+.79*smoothstep(.32,.92,crest))*(1.-smoothstep(.17,.62,d));
    }
    // Break up the wake in moving patches. Resolve the tiniest bubbles
    // to their mean coverage once they are smaller than a screen pixel.
    if (total.z>.004) {
      vec2 q=p+wind*.029+total.xy*.056;
      float patchiness=froth(q*9.3+wind*.3);
      float beads=froth(q*59.8+vec2(-t*.47,t*.83));
      float large=smoothstep(.25,.81,patchiness+.21*beads);
      float foam=mix(.48,large,scale)*mix(.52,smoothstep(.23,.76,beads),1.-smoothstep(.002,.022,footprint));
      total.z*=.13+1.72*foam;
    }
    return total;
  }
`

export function immersion(rd, cam, scene, keep, night) {
  const rt = keep(new THREE.WebGLRenderTarget(1, 1, { depthBuffer: true, samples: 2 }))
  const sub = new THREE.Scene()
  const clear = new THREE.Color()
  const uniforms = {
    submerged: { value: rt.texture },
    sources: { value: 0 },
    surfaceSize: { value: new THREE.Vector2() },
    disturbance: { value: Array.from({ length: count }, () => new THREE.Vector4()) },
  }
  const drops = new THREE.InstancedMesh(
    keep(new THREE.SphereGeometry(1, 5, 4)),
    keep(
      new THREE.MeshStandardMaterial({
        color: 0x9cdae5,
        roughness: 0.115,
        transparent: true,
        opacity: 0.77,
        depthWrite: false,
      }),
    ),
    256,
  )
  keep(drops)
  drops.frustumCulled = false
  drops.visible = false
  drops.instanceMatrix.setUsage(THREE.DynamicDrawUsage)
  scene.add(drops)
  const drop = new THREE.Object3D(),
    point = new THREE.Vector3()
  const add = (x, z, phase, amt) => {
    const n = uniforms.sources.value
    if (amt < 0.01 || n >= count) return
    uniforms.disturbance.value[n].set(x, z, phase, amt)
    uniforms.sources.value++
  }
  let bodies = 0
  return {
    register(list, body, map, pose) {
      // Both passes read exactly the same instance indices and bone texture.
      const mt = keep(
        new THREE.ShaderMaterial({
          uniforms: { ...body, bodyMap: { value: map }, night },
          side: THREE.DoubleSide,
          vertexShader:
            pose +
            /* glsl */ `
          varying vec2 tex;
          varying vec3 N, point;
          varying float depth;
          void main() {
            vec4 water=row(105);
            if(water.y<.015) {gl_Position=vec4(2.,2.,2.,1.); return;}
            vec3 p=position, n=normal;
            pose(p,n);
            depth=water.x-p.y;
            N=n;
            point=p;
            tex=uv;
            // Snell's law for apparent depth seen from above water.
            float ct=max(.015,normalize(cameraPosition-p).y);
            float fraction=ct/sqrt(.777+ct*ct);
            p.y=water.x-depth*fraction;
            gl_Position=projectionMatrix*viewMatrix*vec4(p,1.);
          }`,
          fragmentShader: /* glsl */ `
          uniform sampler2D bodyMap;
          uniform float clock,night;
          varying vec2 tex;
          varying vec3 N,point;
          varying float depth;
          void main() {
            if(depth<-.013) discard;
            vec4 ink=texture2D(bodyMap,tex);
            vec3 n=normalize(N);
            float d=max(.0,depth);
            float caustic=.5+.5*sin(76.*point.x+sin(21.*point.z-clock)*4.+clock*2.3);
            float key=.44+.7*max(.0,dot(n,normalize(vec3(-.43,1.,.33))));
            vec3 skin=ink.rgb*key*(.855+.31*caustic);
            vec3 trans=exp(-d*vec3(3.17,1.61,1.12));
            vec3 filtered=mix(vec3(.017,.268,.32),skin,trans);
            filtered*=mix(vec3(1.),vec3(.25,.37,.61),night);
            float alpha=exp(-d*1.67)*.94;
            gl_FragColor=vec4(filtered*alpha,alpha);
          }`,
        }),
      )
      for (const { g } of list) {
        const mesh = new THREE.Mesh(g, mt)
        mesh.frustumCulled = false
        sub.add(mesh)
      }
    },
    surface(sh) {
      Object.assign(sh.uniforms, uniforms)
      sh.fragmentShader =
        fragment +
        sh.fragmentShader
          .replace(
            'vec2 wave = chop(vW.xz, tide*.62);',
            `
          vec3 wake=wavesAt(vW.xz, tide);
          vec2 wave=chop(vW.xz, tide*.62)+wake.xy*1.72;`,
          )
          .replace(
            '#include <opaque_fragment>',
            /* glsl */ `
          if(sources>0) {
            vec2 uv=gl_FragCoord.xy/surfaceSize;
            vec2 refraction=(mat3(viewMatrix)*vec3(wave.x,0.,wave.y)).xy;
            refraction*=vec2(1.,1.65)*min(.0028,.049/max(.6,length(vViewPosition)));
            vec4 body=texture2D(submerged,uv+refraction);
            outgoingLight=outgoingLight*(1.-body.a*.915)+body.rgb*(.93+.19*lit);
            float spray=1.-exp(-max(.0,wake.z)*.96);
            outgoingLight=mix(outgoingLight,vec3(.826,.987,1.)*(1.-.62*night),spray);
          }
          #include <opaque_fragment>`,
          )
    },
    begin() {
      uniforms.sources.value = bodies = drops.count = 0
      drops.visible = false
    },
    wake(state, X, M, y, yaw, amount, seed) {
      if (state.dip < 0.01) return
      bodies++
      const { cycles, active, style } = state
      const strength = amount * state.dip
      const a = Math.sin(yaw),
        b = Math.cos(yaw)
      const joint = (j) => point.fromArray(X, j * 3).applyMatrix4(M)
      const hip = joint(0)
      add(hip.x, hip.z, cycles * 2, 0.34 * strength)
      if (active > 0.08) {
        add(hip.x - a * 0.72, hip.z - b * 0.72, cycles * 2 + 0.25, 0.49 * active * strength)
        add(hip.x - a * 1.23, hip.z - b * 1.23, cycles * 2 + 0.5, 0.37 * active * strength)
        add(hip.x - a * 1.74, hip.z - b * 1.74, cycles * 2 + 0.73, 0.19 * active * strength)
        add(hip.x - a * 2.25, hip.z - b * 2.25, cycles * 2 + 0.96, 0.07 * active * strength)
      }
      for (const sign of [-1, 1]) {
        const phase = cycles + (sign < 0 && style !== 'breast' ? 0.5 : 0)
        const hand = joint(sign > 0 ? 17 : 27)
        const hit = Math.exp(-Math.abs(hand.y - y) * 5.6)
        add(hand.x, hand.z, phase * 2.5, hit * strength * (0.24 + 1.17 * active))
        const foot = joint(sign > 0 ? 9 : 13)
        add(foot.x, foot.z, phase * 5, Math.exp(-Math.abs(foot.y - y) * 5) * strength * 1.14)
        if (active < 0.66 || !['crawl', 'back'].includes(style)) continue
        // Short ballistic arcs from the recovering wrist and the flutter
        // kick. Evaluate from stroke age so seeking cannot leave old spray.
        for (const beat of [0.01, 0.62]) {
          const elapsed = ((phase - beat + 1) % 1) / cadence[style]
          if (elapsed > 0.28) continue
          const fwd = (beat < 0.5 ? 1.056 : -0.034) - elapsed * 0.81
          const flank = sign * (style === 'back' ? -1 : 1) * (beat < 0.5 ? 0.201 : 0.304)
          const x = M.elements[12] + M.elements[4] * X[1]
          const z = M.elements[14] + M.elements[6] * X[1]
          for (let j = 0; j < 11 && drops.count < drops.instanceMatrix.count; j++) {
            const q = j * 2.407 + seed + sign
            const vy = 0.64 + 0.68 * (0.5 + 0.5 * Math.sin(q * 3.3))
            const h = elapsed * (vy - 4.905 * elapsed)
            if (h <= 0) continue
            const r = 0.034 + elapsed * (0.65 + 0.38 * Math.cos(q * 1.53))
            drop.position.set(x + a * fwd + b * flank + r * Math.sin(q), y + h, z + b * fwd - a * flank + r * Math.cos(q))
            const sz = (0.0052 + 0.0067 * (0.5 + 0.5 * Math.cos(j * 5.1))) * active
            drop.scale.set(sz, sz * (1 + Math.abs(vy - 9.81 * elapsed) * 0.65), sz)
            drop.updateMatrix()
            drops.setMatrixAt(drops.count++, drop.matrix)
          }
        }
      }
    },
    render(width, height, limit = 2560) {
      drops.visible = drops.count > 0
      if (drops.visible) drops.instanceMatrix.needsUpdate = true
      if (!bodies || !sub.children.length) {
        uniforms.sources.value = 0
        return
      }
      uniforms.surfaceSize.value.set(width, height)
      const reduction = Math.min(1, limit / Math.max(width, height))
      rt.setSize(Math.max(1, Math.round(width * reduction)), Math.max(1, Math.round(height * reduction)))
      const previous = rd.getRenderTarget(),
        alpha = rd.getClearAlpha()
      rd.getClearColor(clear)
      rd.setRenderTarget(rt)
      rd.setClearColor(0, 0)
      rd.clear()
      rd.render(sub, cam)
      rd.setRenderTarget(previous)
      rd.setClearColor(clear, alpha)
    },
  }
}
