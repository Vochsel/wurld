// A local surface simulation. The velocity field transports a damped
// linear shallow-water wave and flecks of foam downstream. The domain
// follows the camera in whole texels, retaining the overlapping state.
import * as THREE from 'three'
import { FullScreenQuad } from 'three/examples/jsm/postprocessing/Pass.js'
import { G, NOISE } from '../shared.js'

// Curl of a bicubic scalar field. Perturb only moving water in the lee
// of obstacles. Sample it on two alternating downstream paths so a turn
// in the current cannot stretch it indefinitely. Surface detail follows
// exactly the same path as the simulated foam and gravity waves.
export const EDDIES = /* glsl */ `
vec2 curlNoise(vec2 p){
  vec2 ij=floor(p),f=fract(p);
  vec2 w=f*f*(3.-2.*f);
  vec2 dw=6.*f*(1.-f);
  float a=h12(ij),b=h12(ij+vec2(1.,0.)),c=h12(ij+vec2(0.,1.)),d=h12(ij+1.);
  return vec2(dw.y*mix(c-a,d-b,w.x),-dw.x*mix(b-a,d-c,w.y));
}
vec2 surfaceCurrent(vec2 p,vec4 bed,float time){
  vec2 mean=bed.xy;
  float t=fract(time*.53),u=fract(t+.5);
  vec2 here=p*3.88, advance=mean*7.32;
  vec2 spin=mix(curlNoise(here-advance*(t-.5)),curlNoise(here-advance*(u-.5)),abs(2.*t-1.));
  float speed=length(mean);
  float gain=bed.w*smoothstep(.018,.116,bed.z)*smoothstep(.0,.114,speed);
  return mean+spin*(.099+.34*speed)*gain;
}
`

const evolve = /* glsl */ `
varying vec2 vUv;
uniform vec2 uOffset,uDrift,uAdvection;
uniform vec3 uDomain, uWind;
uniform float uStep,uClock,uResolution,uTime;
uniform sampler2D tLast,tBed;
uniform vec4 uSplash;
${NOISE}
${EDDIES}
float flux(vec2 uv, vec4 here){
  vec4 other=texture2D(tLast,uv);
  // Harmonic depth on the face. A dry neighbour reflects the wave.
  float d=2.*here.w*other.w/(.00001+here.w+other.w);
  return d*(other.r-here.r);
}
void main(){
  vec4 bed=texture2D(tBed,vUv);
  float depth=clamp(bed.z,0.,.84);
  if(depth<.012){gl_FragColor=vec4(0.);return;}
  float cell=uDomain.z/uResolution;
  vec2 p=(vUv-.5)*uDomain.z+uDomain.xy;
  vec2 drift=surfaceCurrent(p,bed,uClock);
  float speed=length(drift);
  vec2 src=vUv+uOffset-uStep*drift/uDomain.z;
  vec4 last=texture2D(tLast,src);
  // Do not repeat the old edge into newly exposed cells after scrolling.
  if(any(greaterThan(abs(src-.5),vec2(.5))))last=vec4(0.);
  vec2 dx=vec2(1./uResolution,0.);
  float lap=flux(src+dx,last)+flux(src-dx,last)+flux(src+dx.yx,last)+flux(src-dx.yx,last);
  float fall=bed.a, speed2=speed*speed;
  float drag=.96+3.7*(1.-smoothstep(.019,.16,depth));
  // Wind ruffles open pools. Eddies generated at the leading edge of a
  // boulder shed short crests and transport bubbles with the current.
  vec2 vx=(texture2D(tBed,vUv+dx).xy-texture2D(tBed,vUv-dx).xy)*(.5/cell);
  vec2 vz=(texture2D(tBed,vUv+dx.yx).xy-texture2D(tBed,vUv-dx.yx).xy)*(.5/cell);
  float shear=min(3.,length(vec2(vx.x-vz.y,vz.x+vx.y)));
  vec2 jitter=h22(floor(p*6.7));
  float shed=sin(uClock*(6.+jitter.y*10.)+6.283*jitter.x);
  // Sample the integrated wind at this substep. A restart can rewind
  // half a second to seed the patch even on the first frame of a still.
  vec2 gust=.18*(uDrift+uAdvection*(uClock-uTime));
  float wind=(vnoise((p-gust)*3.2)-.5)*.19*uWind.z;
  float source=wind+fall*shed*(.081+.87*speed+.65*shear*speed)*smoothstep(0.,.09,speed);
  // A crest and surrounding drawdown displace equal volumes in open
  // water. A plain Gaussian adds water permanently with successive taps.
  vec2 delta=p-uSplash.xy;
  float r2=dot(delta,delta)/.034;
  float impulse=(1.-r2)*exp(-r2)*uSplash.z;
  float v=last.g*exp(-uStep*drag)+uStep*(lap*9.81/(cell*cell)+source-2.1*last.r)+impulse;
  float h=last.r+uStep*v;
  float breaking=fall*(speed2*1.19+shear*speed*.71)+abs(lap)*51.;
  float fleck=smoothstep(.36,.83,vnoise(p*12.1+uClock*2.1));
  float foam=last.b*exp(-uStep*1.38)+smoothstep(.073,.62,breaking)*fleck*uStep*2.1;
  foam+=abs(impulse)*.31;
  vec2 dist=min(vUv,1.-vUv);
  float edge=smoothstep(.002,.061,min(dist.x,dist.y));
  float damping=mix(.83,1.,edge)*smoothstep(.008,.039,depth);
  gl_FragColor=vec4(clamp(h,-.045,.045)*damping,clamp(v,-.64,.64)*damping,min(1.,foam)*damping,depth);
}`

export function wavePatch(uniforms, quality, launch) {
  const n = quality === 'high' ? 416 : quality === 'smooth' ? 192 : 320
  const spacing = quality === 'high' ? 0.069 : quality === 'smooth' ? 0.123 : 0.086
  const span = n * spacing
  // Maximum wave speed is sqrt(.84*g). Keep c*dt/dx below 1/sqrt(2).
  const dt = 1 / 64
  const target = () => new THREE.WebGLRenderTarget(n, n, { type: THREE.HalfFloatType, depthBuffer: false })
  const states = [target(), target()],
    bed = target()
  const centre = new THREE.Vector3(0, 0, span)
  const patch = {
    uDomain: { value: centre },
    uResolution: { value: n },
    tLast: { value: states[0].texture },
    uOffset: { value: new THREE.Vector2() },
    uStep: { value: dt },
    uClock: { value: 0 },
    tBed: { value: bed.texture },
    uWind: G.uWind,
    uDrift: G.uDrift,
    uAdvection: G.uAdvection,
    uTime: G.uTime,
    uSplash: { value: new THREE.Vector4(0, 0, 0, 0) },
  }
  uniforms.uDomain = patch.uDomain
  uniforms.tWaves = { value: states[0].texture }
  uniforms.uWaves = { value: 0 }
  uniforms.uWaveLead = { value: 0 }
  const step = new FullScreenQuad(
    new THREE.ShaderMaterial({
      uniforms: patch,
      depthWrite: false,
      depthTest: false,
      vertexShader: 'varying vec2 vUv; void main(){vUv=uv;gl_Position=vec4(position.xy,0.,1.);}',
      fragmentShader: evolve,
    }),
  )
  // Render just the hydraulic channels as a plan view. Coordinates on
  // adjacent triangles interpolate identically in the water shader.
  const material = new THREE.ShaderMaterial({
    side: THREE.DoubleSide,
    uniforms: { uDomain: patch.uDomain, tCurrent: uniforms.tCurrent },
    depthTest: false,
    depthWrite: false,
    vertexShader: `varying vec2 vChannel; uniform vec3 uDomain;
      void main(){ vChannel=uv; gl_Position=vec4((position.xz-uDomain.xy)*2./uDomain.z,0.,1.); }`,
    fragmentShader: `varying vec2 vChannel; uniform sampler2D tCurrent;
      void main(){vec4 water=texture2D(tCurrent,vChannel); if(water.z<.005)discard;gl_FragColor=water;}`,
  })
  const cam = new THREE.OrthographicCamera(-span * 0.5, span * 0.5, span * 0.5, -span * 0.5, 0.1, 20000)
  cam.up.set(0, 0, -1)
  let last = -Infinity,
    index = 0,
    steps = 0
  const pending = []
  const snap = (v) => Math.round(v / spacing / 32) * spacing * 32
  return {
    spacing,
    states,
    bed,
    centre,
    get active() {
      return uniforms.uWaves.value > 0
    },
    get steps() {
      return steps
    },
    // Input positions are world X,Z and an initial vertical velocity.
    disturb(x, z, power = 0.36) {
      pending.push([x, z, THREE.MathUtils.clamp(power, -0.6, 0.6)])
    },
    update(rd, scene, x, z, seconds, active) {
      if (!active) {
        uniforms.uWaves.value = 0
        pending.length = 0
        return
      }
      uniforms.uWaves.value = 1
      const restart =
        seconds < last - 0.001 ||
        seconds - last > 0.24 ||
        Math.abs(x - centre.x) > span * 0.64 ||
        Math.abs(z - centre.y) > span * 0.64
      const X = snap(x),
        Z = snap(z)
      const offset = patch.uOffset.value
      if (!restart && seconds - last < dt - 1e-6) {
        uniforms.uWaveLead.value = seconds - last
        return
      }
      if (restart || X !== centre.x || Z !== centre.y) {
        offset.set((X - centre.x) / span, (Z - centre.y) / span)
        centre.set(X, Z, span)
        cam.position.set(X, 10000, Z)
        cam.lookAt(X, 0, Z)
        const old = scene.overrideMaterial
        scene.overrideMaterial = material
        rd.setRenderTarget(bed)
        rd.clear()
        rd.render(scene, cam)
        scene.overrideMaterial = old
      }
      if (restart) {
        last = seconds - 32 * dt
        offset.set(0, 0)
        rd.setRenderTarget(states[index])
        rd.clear()
      }
      // Use regular time steps for both recording and interactive frames.
      while (seconds - last >= dt - 1e-6) {
        last += dt
        patch.uClock.value = last
        const impulse = pending.shift()
        if (impulse) {
          patch.uSplash.value.set(...impulse, 0)
          launch?.(...impulse, last)
        } else patch.uSplash.value.z = 0
        patch.tLast.value = states[index].texture
        index ^= 1
        rd.setRenderTarget(states[index])
        step.render(rd)
        offset.set(0, 0)
        steps++
      }
      uniforms.tWaves.value = states[index].texture
      uniforms.uWaveLead.value = seconds - last
    },
  }
}
