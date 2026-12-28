// The air: a clear-sky atmosphere worked out from first principles (Rayleigh, Mie and ozone), with
// marched cumulus in it. The same function lights the ground, fills the background and shows in the water.
import * as THREE from 'three'
import { FullScreenQuad } from 'three/examples/jsm/postprocessing/Pass.js'
import { noise } from '../kit/clouds.js'
import { skyLight } from './sky-light.js'
import { cloudMap } from './cloud-map.js'
import { CLOUDS } from './clouds.js'
import { cloudShadow } from './cloud-shadow.js'
import { G, NOISE, soft } from './shared.js'

export const SUN_POWER = 20
const R = 6371e3,
  TOP = 6471e3,
  BR = [5.802e-6, 13.558e-6, 33.1e-6],
  BO = [0.65e-6, 1.881e-6, 0.085e-6]
// sunlight that makes it down to the ground, as a colour
export function sunColour(y, haze, out = new THREE.Color(), height = 60) {
  const c = Math.max(y, -0.04),
    N = 40,
    r = R + height
  const len = -r * c + Math.sqrt(r * r * c * c - r * r + TOP * TOP),
    st = len / N
  let a = 0,
    b = 0,
    o = 0
  for (let i = 0; i < N; i++) {
    const t = (i + 0.5) * st,
      h = Math.sqrt(r * r + t * t + 2 * r * t * c) - R
    a += Math.exp(-h / 8000) * st
    b += Math.exp(-h / 1200) * st
    o += Math.max(0, 1 - Math.abs(h - 25000) / 15000) * st
  }
  const f = (i) =>
    SUN_POWER *
    Math.exp(-(BR[i] * a + 4.4e-6 * haze * b + BO[i] * o)) *
    Math.min(1, Math.max(0, (y + 0.03) / 0.04))
  return out.setRGB(f(0), f(1), f(2))
}
export const SKY = /* glsl */ `
precision highp sampler3D;
uniform sampler3D uVapour; uniform float uHaze, uCover, uSunPow;
uniform vec2 uDrift;
uniform vec4 uCloudLayer;
uniform vec3 uCloudSun,uIceSun,uDiscSun;
const float eR=6371e3, eT=6471e3; const vec3 bR=vec3(5.802e-6,13.558e-6,33.1e-6), bO=vec3(.65e-6,1.881e-6,.085e-6);
vec3 thin(float h){ return vec3(exp(-h/8000.),exp(-h/1200.),max(0.,1.-abs(h-25000.)/15000.)); }
float shell(float r,float c){ return -r*c+sqrt(max(0.,r*r*c*c-r*r+eT*eT)); }
vec3 passed(vec3 d){ return exp(-(bR*d.x+4.4e-6*uHaze*d.y+bO*d.z)); }
vec3 sunAt(float r,float c){
  float L=shell(r,c),last=0.;
  vec3 d=vec3(0.);
  for(int i=1;i<=9;i++){
    float f=float(i)/9.,end=f*f*L,t=(end+last)*.5;
    d+=thin(max(0.,sqrt(r*r+t*t+2.*r*t*c)-eR))*(end-last);
    last=end;
  }
  return passed(d)*smoothstep(-.045,.0,c+sqrt(max(0.,1.-eR*eR/(r*r))));
}
float mie(float c,float g){ float k=1.+g*g-2.*g*c; return .0796*(1.-g*g)/(k*sqrt(k)); }
vec3 integrateSky(vec3 d,vec3 sun){
  d.y=max(d.y,.0005); d=normalize(d); float r0=eR+120., L=shell(r0,d.y), mu=dot(d,sun); vec3 sum=vec3(0.), od=vec3(0.);
  float pr=.0597*(1.+mu*mu), pm=mie(mu,.76)*.85+mie(mu,.2)*.15, last=0.;
  for(int i=0;i<18;i++){ float f=(float(i)+1.)/18.; f=f*f*f; float t=f*L, st=t-last, m=(t+last)*.5; last=t; float r=sqrt(r0*r0+m*m+2.*r0*m*d.y), h=r-eR; vec3 q=thin(h);
    od+=q*st; float c=(r0*sun.y+m*mu)/r; vec3 T=passed(od), S=sunAt(r,c); vec3 k=bR*q.x, km=vec3(4e-6*uHaze*q.y);
    // light that has bounced around already: what keeps a real horizon pale
    vec3 again=S*(.036+.05*exp(-h/6000.));
    sum+=T*(S*(k*pr+km*pm)+again*(k+km))*st; }
  // Keep the path along the horizon bright while retaining blue
  // overhead. Rayleigh scattering dominates away from the solar aureole.
  float blue=smoothstep(.019,.323,d.y)*(1.-smoothstep(.80,.996,mu));
  vec3 low=mix(vec3(.81,.931,1.058),vec3(.689,.871,1.179),smoothstep(.046,.38,sun.y));
  return sum*uSunPow*mix(low,vec3(.418,.729,1.09),blue); }
uniform sampler2D uClearSky;
vec3 air(vec3 d){
  float a=atan(d.z,d.x+1.e-8)*.159154943+.5;
  float t=sqrt(asin(clamp(d.y,0.,1.))*.63661977);
  return textureLod(uClearSky,vec2(a,t),0.).rgb;
}
${CLOUDS}
`
export function sky(rd, quality = 'auto') {
  const U = {
    uHaze: { value: 1.05 },
    uCover: { value: 0.452 },
    uVapour: { value: noise() },
    uSunPow: { value: SUN_POWER },
  }
  U.uCloudSun = { value: new THREE.Color() }
  U.uIceSun = { value: new THREE.Color() }
  U.uDiscSun = { value: new THREE.Color() }
  U.uFront = { value: new THREE.Vector2() }
  U.uWeatherMap = { value: cloudMap() }
  U.uCloudLayer = { value: new THREE.Vector4(1350, 1620, 0, 0.64) }
  // Molecular scattering depends on sunlight and haze, independent of the
  // moving water vapour. Integrate it once per lighting change. The angular
  // grid puts more samples near the horizon where extinction rises rapidly.
  const air = new THREE.WebGLRenderTarget(640, 144, { type: THREE.HalfFloatType, depthBuffer: false })
  air.texture.wrapS = THREE.RepeatWrapping
  const atmosphere = new FullScreenQuad(
    new THREE.ShaderMaterial({
      uniforms: { ...U, ...G },
      depthTest: false,
      depthWrite: false,
      vertexShader: 'varying vec2 vUv; void main(){ vUv=uv; gl_Position=vec4(position.xy,0.,1.); }',
      fragmentShader: `varying vec2 vUv; uniform vec3 uSun,uWind; uniform float uTime; ${NOISE}${SKY}
      void main(){
        float a=(vUv.x-.5)*6.283185307, e=vUv.y*vUv.y*1.570796327;
        vec3 d=vec3(cos(a)*cos(e),sin(e),sin(a)*cos(e));
        gl_FragColor=vec4(integrateSky(d,uSun),1.);
      }`,
    }),
  )
  U.uClearSky = { value: air.texture }
  const shadow = cloudShadow(rd, SKY, U)
  const direct = U.uDiscSun.value
  const probe = skyLight(rd, NOISE + SKY, U, direct, quality)
  function weather(scene, state) {
    U.uCloudLayer.value.set(state.base, state.depth, state.deck, state.cirrus)
    G.uDeck.value = state.deck
    U.uFront.value.set(state.front, state.rate)
    G.uSunCol.value.copy(direct).multiplyScalar(Math.exp(-5.5 * state.deck ** 2))
    // Diffuse light takes over as the sun disappears. The bright ambient
    // field within steady rain needs less compensation than broken cover.
    const diffuse = 1 + 4.66 * soft(0.176, 0.63, state.deck) - 2.22 * soft(0.639, 0.956, state.deck)
    scene.environmentIntensity =
      (0.791 + 0.14 * (1 - Math.max(0, G.uSun.value.y)) + 0.15 * state.wet) * diffuse
    probe.update(scene, state.key, G.uTime.value)
  }
  return {
    uniforms: U,
    pano: probe.pano,
    shadow,
    weather,
    update(scene, terrain, state) {
      const y = G.uSun.value.y
      U.uCover.value = state.cloud
      U.uHaze.value = state.haze
      sunColour(y, state.haze, direct)
      sunColour(y, state.haze, U.uCloudSun.value, state.base + 620)
      sunColour(y, state.haze, U.uIceSun.value, 8500)
      const old = rd.getRenderTarget()
      rd.setRenderTarget(air)
      atmosphere.render(rd)
      rd.setRenderTarget(old)
      probe.reset()
      weather(scene, state)
      shadow.refresh(terrain)
    },
  }
}
// where the sun is: degrees above the horizon and round from north, for a place and a moment
export function sunAt(date, lat, lng) {
  const D = Math.PI / 180,
    d = date / 864e5 + 2440587.5 - 2451545,
    g = (357.529 + 0.98560028 * d) * D,
    l = (280.459 + 0.98564736 * d + 1.915 * Math.sin(g) + 0.02 * Math.sin(2 * g)) * D,
    e = 23.439 * D
  const ra = Math.atan2(Math.cos(e) * Math.sin(l), Math.cos(l)),
    de = Math.asin(Math.sin(e) * Math.sin(l)),
    h = ((18.697374558 + 24.06570982441908 * d) * 15 + lng) * D - ra,
    f = lat * D
  const el = Math.asin(Math.sin(f) * Math.sin(de) + Math.cos(f) * Math.cos(de) * Math.cos(h)),
    az = Math.atan2(-Math.sin(h), Math.tan(de) * Math.cos(f) - Math.sin(f) * Math.cos(h))
  return new THREE.Vector3(Math.sin(az) * Math.cos(el), Math.sin(el), -Math.cos(az) * Math.cos(el))
}
