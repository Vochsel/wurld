// Directional changes in diffuse light and in reflected cloud banks have to
// follow the weather too. Keep the probes immediately either side of the
// simulation time. Recording, rewinding or dropping a frame selects exactly
// the same pair. The sky seen by the camera still marches the current volume.
import * as THREE from 'three'
import { FullScreenQuad } from 'three/examples/jsm/postprocessing/Pass.js'
import { weatherAt } from './conditions.js'
import { G, soft } from './shared.js'

const vertexShader = 'varying vec2 vUv; void main(){ vUv=uv; gl_Position=vec4(position.xy,0.,1.); }'

export function skyLight(rd, sky, common, direct, quality) {
  const n = quality === 'high' ? 1024 : 512
  const target = (mips = false) => {
    const t = new THREE.WebGLRenderTarget(n, n / 2, {
      type: THREE.HalfFloatType,
      depthBuffer: false,
      generateMipmaps: mips,
      minFilter: mips ? THREE.LinearMipmapLinearFilter : THREE.LinearFilter,
    })
    t.texture.wrapS = THREE.RepeatWrapping
    t.texture.mapping = THREE.EquirectangularReflectionMapping
    return t
  }
  const pano = target(true)
  const pm = new THREE.PMREMGenerator(rd)
  const probes = [0, 1].map(() => ({ pano: target(), env: null }))
  const u = {
    ...common,
    uSun: G.uSun,
    uGround: { value: new THREE.Color(0.06, 0.085, 0.03) },
    uTime: { value: 0 },
    uFront: { value: new THREE.Vector2() },
    uCloudLayer: { value: new THREE.Vector4() },
    uDrift: { value: new THREE.Vector2() },
    uSunCol: { value: new THREE.Color() },
  }
  const view = new FullScreenQuad(
    new THREE.ShaderMaterial({
      uniforms: u,
      depthTest: false,
      depthWrite: false,
      vertexShader,
      fragmentShader: `
      varying vec2 vUv;
      uniform vec3 uSun,uSunCol,uGround;
      uniform float uTime;
      ${sky}
      void main(){
        float a=(vUv.x-.5)*6.2831853, e=(vUv.y-.5)*3.14159265;
        vec3 d=vec3(cos(a)*cos(e),sin(e),sin(a)*cos(e));
        vec3 g=uGround*(uSunCol*max(uSun.y,0.)*.7+air(vec3(0.,1.,0.))*2.6)*.318;
        if(d.y<-.035){gl_FragColor=vec4(g,1.);return;}
        vec3 c=highClouds(vec3(0.),air(d),d,uSun);
        vec4 k=clouds(vec3(0.),d,uSun,c,ign(gl_FragCoord.xy),44,.003,57000.);
        c=mix(g,c*k.a+k.rgb,smoothstep(-.035,.0,d.y));
        gl_FragColor=vec4(min(c,vec3(60.)),1.);
      }`,
    }),
  )
  const f = {
    a: { value: null },
    b: { value: null },
    amount: { value: 0 },
    balance: { value: new THREE.Color() },
  }
  const blend = new FullScreenQuad(
    new THREE.ShaderMaterial({
      uniforms: f,
      depthTest: false,
      depthWrite: false,
      vertexShader,
      fragmentShader: `
      varying vec2 vUv;
      uniform sampler2D a,b;
      uniform float amount;
      uniform vec3 balance;
      void main(){
        vec3 light=mix(texture2D(a,vUv).rgb,texture2D(b,vUv).rgb,amount);
        gl_FragColor=vec4(light*balance,1.);
      }`,
    }),
  )
  let env
  function sample(probe, key, seconds) {
    if (seconds === probe.seconds) return
    const state = weatherAt(key, seconds)
    u.uTime.value = seconds
    u.uFront.value.set(state.front, state.rate)
    u.uSunCol.value.copy(direct).multiplyScalar(Math.exp(-5.5 * state.deck ** 2))
    u.uCloudLayer.value.set(state.base, state.depth, state.deck, state.cirrus)
    u.uDrift.value.set(state.driftX, state.driftZ)
    rd.setRenderTarget(probe.pano)
    view.render(rd)
    probe.env = pm.fromEquirectangular(probe.pano.texture, probe.env)
    probe.seconds = seconds
  }
  function interpolate(dest, a, b) {
    f.a.value = a.texture
    f.b.value = b.texture
    rd.setRenderTarget(dest)
    blend.render(rd)
  }
  return {
    pano: pano.texture,
    reset() {
      for (const probe of probes) probe.seconds = undefined
    },
    update(scene, key, seconds) {
      const dt = key === 'passing' ? 6 : 12
      const i = Math.floor(seconds / dt),
        t0 = i * dt
      const a = probes[i & 1],
        b = probes[(i + 1) & 1]
      const old = rd.getRenderTarget()
      sample(a, key, t0)
      sample(b, key, t0 + dt)
      env ??= a.env.clone()
      f.amount.value = (seconds - t0) / dt
      f.balance.value.setRGB(1, 1, 1)
      interpolate(pano, a.pano, b.pano)
      // Compensate for the cool diffuse cast as the direct source
      // disappears. Keep the colour of the reflected sky in the water.
      const balance = soft(0.12, 0.68, common.uCloudLayer.value.z)
      f.balance.value.setRGB(1 + 0.397 * balance, 1, 1 - 0.284 * balance)
      interpolate(env, a.env, b.env)
      rd.setRenderTarget(old)
      scene.environment = env.texture
    },
  }
}
