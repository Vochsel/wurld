// From light to picture: contact shadow, mist with sun shafts in it, water laid over what's behind it,
// many slightly shifted frames averaged into one, glow, and a film curve.
import * as THREE from 'three'
import { FullScreenQuad } from 'three/examples/jsm/postprocessing/Pass.js'
import { display } from '../kit/world/display.js'
import { G, NOISE, SHADOW_COVER } from './shared.js'
import { infinityRadius, lens } from './lens.js'
import { CLOUD_VIEW, CLOUD_FILTER } from './clouds.js'
import { MIST } from './mist.js'
import { RAIN_BAND, rainPass } from './rain.js'
import { SKY } from './sky.js'

const VERT = 'varying vec2 vUv; void main(){ vUv=uv; gl_Position=vec4(position.xy,0.,1.); }'
export const DEPTH = /* glsl */ `
uniform sampler2D tDepth; uniform mat4 uInvProj, uInvView; uniform vec2 uNF;
float lin(float z){ return uNF.x*uNF.y/(uNF.y-z*(uNF.y-uNF.x)); }
vec3 viewAt(vec2 uv,float z){ vec4 p=uInvProj*vec4(vec3(uv,z)*2.-1.,1.); return p.xyz/p.w; }
`
// Air and water need direct lighting outside Three's mesh shader. Use the
// same cascades that were just rendered for the opaque scene.
export const RAY_SHADOW = /* glsl */ `
#include <packing>
uniform mat4 uLightMatrix[3]; uniform sampler2D uShadowNear,uShadowMid,uShadowWide;
${SHADOW_COVER}
float raySample(sampler2D map,vec3 q,vec2 jitter){
  return step(q.z,unpackRGBAToDepth(texture2D(map,q.xy+jitter/vec2(textureSize(map,0)))));
}
float sunRay(vec3 p,vec2 jitter){
  vec3 a=(uLightMatrix[0]*vec4(p,1.)).xyz;
  vec3 b=(uLightMatrix[1]*vec4(p,1.)).xyz;
  vec3 c=(uLightMatrix[2]*vec4(p,1.)).xyz;
  a.z-=.00004;b.z-=.00015;c.z-=.0007;
  vec3 k=shadowWeights(p,a,b,c);
  // One jittered sample at each active scale. The camera accumulates
  // the samples over time, including at the edges of tree shadows.
  float s=1.;
  if(max(max(k.x,k.y),k.z)<1.){
    vec3 q=(uForestMatrix*vec4(p,1.)).xyz*.5+.5;
    if(min(q.x,q.y)>.001&&max(q.x,q.y)<.999)
      s-=.968*woodBlocker(q,jitter/vec2(textureSize(uForestLight,0)));
  }
  if(k.z>0.&&max(k.x,k.y)<1.){
    float wide=raySample(uShadowWide,c,jitter);
    if(wide>0.)wide=movingShadow(uShadowMid,c,jitter);
    s=mix(s,wide,k.z);
  }
  if(k.y>0.&&k.x<1.)s=mix(s,raySample(uShadowMid,b,jitter),k.y);
  if(k.x>0.)s=mix(s,raySample(uShadowNear,a,jitter),k.x);
  return s;
}
`
export function picture(rd, sky, { sun, mist = 1, fstop = 2.1, quality = 'auto', film = false, roofs = [] } = {}) {
  const half = { type: THREE.HalfFloatType },
    C = {
      uScud: { value: new THREE.Vector4(0, 0, 0, 0) },
      uLightMatrix: { value: sun.lights.map((l) => l.shadow.matrix) },
      uShadowNear: { value: null },
      uShadowMid: { value: null },
      uShadowWide: { value: null },
      uInvProj: { value: new THREE.Matrix4() },
      uInvView: { value: new THREE.Matrix4() },
      uProj: { value: new THREE.Matrix4() },
      uNF: { value: new THREE.Vector2() },
      uRes: { value: new THREE.Vector2() },
      uEyeAt: { value: new THREE.Vector3() },
      tDepth: { value: null },
      tColour: { value: null },
    }
  const rt = (depth, o) => {
    const t = new THREE.WebGLRenderTarget(4, 4, { ...half, depthBuffer: depth, ...o })
    if (depth) t.depthTexture = new THREE.DepthTexture(4, 4, THREE.UnsignedIntType)
    return t
  }
  const solid = rt(true),
    full = rt(true),
    ao = rt(false, { type: THREE.UnsignedByteType }),
    fog = rt(false),
    cloud = rt(false),
    mixd = rt(false),
    past = [rt(false), rt(false)],
    glow = Array.from({ length: 6 }, () => rt(false)),
    out = rt(false, { type: THREE.UnsignedByteType })
  const pass = (frag, u = {}, o = {}) => {
    const m = new THREE.ShaderMaterial({
      uniforms: { ...G, ...C, ...u },
      vertexShader: VERT,
      fragmentShader: frag,
      depthTest: false,
      depthWrite: false,
      ...o,
    })
    return {
      u: m.uniforms,
      q: new FullScreenQuad(m),
      to(t) {
        rd.setRenderTarget(t)
        this.q.render(rd)
      },
    }
  }

  const copy = pass(
    `varying vec2 vUv; uniform sampler2D tColour, tDepth; void main(){ gl_FragColor=texture2D(tColour,vUv); gl_FragDepth=texture2D(tDepth,vUv).x; }`,
    {},
    { depthTest: true, depthWrite: true, depthFunc: THREE.AlwaysDepth },
  )
  const occlude =
    pass(`varying vec2 vUv; uniform vec2 uRes; uniform mat4 uProj; uniform float uFrame; ${DEPTH}${NOISE}
    void main(){ vec2 px=1./uRes, U=(floor(gl_FragCoord.xy)*2.+.5)*px; float z=texture2D(tDepth,U).x; if(z>=1.){ gl_FragColor=vec4(1.); return; } vec3 p=viewAt(U,z);
      vec3 r=viewAt(U+vec2(px.x,0.),texture2D(tDepth,U+vec2(px.x,0.)).x)-p, l=p-viewAt(U-vec2(px.x,0.),texture2D(tDepth,U-vec2(px.x,0.)).x), u=viewAt(U+vec2(0.,px.y),texture2D(tDepth,U+vec2(0.,px.y)).x)-p, d=p-viewAt(U-vec2(0.,px.y),texture2D(tDepth,U-vec2(0.,px.y)).x);
      vec3 n=normalize(cross(abs(r.z)<abs(l.z)?r:l,abs(u.z)<abs(d.z)?u:d)); float R=clamp(-p.z*.05,.35,3.2), k=uProj[1][1]*.5*R/-p.z, t0=ign(gl_FragCoord.xy)+uFrame*.618, s=0.;
      // The depth buffer uses nearest filtering. Reconstruct the view ray
      // through the actual sampled texel. A ray through the floating offset
      // instead produces false occlusion in rows across grazing surfaces.
      for(int a=0;a<4;a++){
        float an=(float(a)+fract(t0))*1.5707963;
        vec2 di=vec2(cos(an)*uRes.y/uRes.x,sin(an));
        float best=.12;
        for(int i=1;i<=5;i++){
          float f=(float(i)-fract(t0*7.3)*.8)/5.;
          vec2 offset=floor(di*k*f*f*uRes+.5);
          // Cancel coincident samples in pixel space, before unprojecting.
          // Subtracting two deep points loses precision at grazing angles.
          if(dot(offset,offset)<.5)continue;
          vec2 q=U+offset*px;
          vec3 v=viewAt(q,texture2D(tDepth,q).x)-p;
          float L=max(.0001,length(v));
          float visible=smoothstep(.0005,.003,L)*(1.-smoothstep(R*.51,R*1.13,L));
          best=max(best,dot(v,n)*visible/L);
        }
        s+=1.-best;
      }
      gl_FragColor=vec4(vec3(clamp(s/4./.88,0.,1.)),1.); }`)
  const mistU = {
    uMist: { value: mist },
    uMistTop: { value: 14 },
    uMistDense: { value: 0.0016 },
    uGroundY: { value: 5 },
    tPano: { value: sky.pano },
    uFarH: { value: null },
    uFarSpan: { value: 1 },
  }
  // Air between here and there. Far things take on the colour of the sky behind them; low ground holds morning mist.
  const haze = pass(`${DEPTH}${NOISE}${RAY_SHADOW}${RAIN_BAND}${MIST}`, { ...mistU, ...sky.uniforms })
  const atmosphere = pass(
    `uniform float uTime;
    ${DEPTH}${NOISE}${SKY}${CLOUD_VIEW}`,
    { ...sky.uniforms, uAtlas: { value: 0 } },
    { defines: { CLOUD_STEPS: quality === 'high' ? 88 : quality === 'smooth' ? 44 : 64 } },
  )
  const blend = pass(
    `precision highp sampler3D; varying vec2 vUv; uniform sampler2D tColour, tAO, tFog; uniform vec2 uRes; uniform vec3 uEyeAt, uSun, uWind; uniform vec4 uScud; uniform float uFrame, uTime; ${DEPTH}${NOISE}${SKY}${CLOUD_FILTER}
    void main(){ float z=texture2D(tDepth,vUv).x; vec3 c; vec3 d=normalize((uInvView*vec4(viewAt(vUv,1.),0.)).xyz);
      // the half-size fog and occlusion are read from neighbours at the same distance
      float L=lin(z), W=0., A=0.; vec4 F=vec4(0.);
      // Each half-res texel stores the result for the lower-left pixel
      // of a 2x2 tile. Read its centre, not a prefiltered mix across an edge.
      vec2 grid=(gl_FragCoord.xy-.5)*.5;
      for(int j=0;j<2;j++) for(int i=0;i<2;i++){
        vec2 p=floor(grid)+vec2(i,j);
        vec2 q=(p*2.+.5)/uRes, at=(p+.5)/ceil(uRes*.5);
        float w=1./(.0005+abs(lin(texture2D(tDepth,q).x)-L)/L);
        vec2 e=1.-abs(grid-p); w*=.005+e.x*e.y;
        W+=w; F+=texture2D(tFog,at)*w; A+=texture2D(tAO,at).r*w;
      }
      F/=W; A/=W;
      // A negative history depth identifies an animated surface.
      float depth=L;
      if(z>=1.) c=distantAir(d,highClouds(uEyeAt,air(d),d,uSun))+solarDisc(d,uSun);
      else {
        vec4 surface=texture2D(tColour,vUv);
        if(surface.a>1.5)depth=-L;
        c=surface.rgb;
        float l=dot(c,vec3(.3,.6,.1));
        c*=mix(vec3(1.),vec3(A)*mix(vec3(1.),1.+c/(l+.05)*.12*(1.-A),1.),.92-.42*smoothstep(.4,2.5,l));
      }
      if(z<1.&&L>2200.&&uAtlas==0.){
        vec2 hit=abs(uEyeAt.xz+d.xz*length(viewAt(vUv,z)));
        float horizon=smoothstep(.249,.472,length(hit)/uFarSpan);
        c=mix(c,distantAir(d,highClouds(uEyeAt,air(d),d,uSun)),horizon);
        F=mix(F,vec4(0.,0.,0.,1.),horizon);
      }
      if(z>=1.||((uEyeAt.y>=uCloudLayer.x||uScud.w>0.)&&uAtlas==0.)){
        vec4 k=cloudPixel();
        c=c*k.a+k.rgb;
      }
      gl_FragColor=vec4(min(c*F.a+F.rgb,vec3(80.)),depth); }`,
    {
      tAO: { value: ao.texture },
      tFog: { value: fog.texture },
      tCloud: { value: cloud.texture },
      uAtlas: atmosphere.u.uAtlas,
      uFarSpan: mistU.uFarSpan,
      ...sky.uniforms,
    },
  )
  const settle = pass(
    `varying vec2 vUv; uniform sampler2D tNow, tPast; uniform vec2 uRes; uniform mat4 uWas; uniform vec2 uJitter; uniform float uKeep,uFrozen; ${DEPTH}
    vec3 enc(vec3 c){ c/=1.+max(c.r,max(c.g,c.b)); return vec3(dot(c,vec3(.25,.5,.25)),dot(c,vec3(.5,0.,-.5)),dot(c,vec3(-.25,.5,-.25))); } vec3 dec(vec3 y){ vec3 c=vec3(y.x+y.y-y.z,y.x+y.z,y.x-y.y-y.z); return max(c,0.)/max(.002,1.-max(c.r,max(c.g,c.b))); }
    vec3 cubic(sampler2D t,vec2 uv){ vec2 p=uv*uRes-.5,f=fract(p),b=floor(p)+.5; vec2 w0=f*(-.5+f*(1.-.5*f)),w1=1.+f*f*(-2.5+1.5*f),w2=f*(.5+f*(2.-1.5*f)),w3=f*f*(-.5+.5*f),w=w1+w2,o=w2/w; vec2 a=(b-1.)/uRes,m=(b+o)/uRes,e=(b+2.)/uRes;
      vec3 s=texture2D(t,vec2(m.x,a.y)).rgb*w.x*w0.y+texture2D(t,vec2(a.x,m.y)).rgb*w0.x*w.y+texture2D(t,m).rgb*w.x*w.y+texture2D(t,vec2(e.x,m.y)).rgb*w3.x*w.y+texture2D(t,vec2(m.x,e.y)).rgb*w.x*w3.y; return max(s/(w.x*w0.y+w0.x*w.y+w.x*w.y+w3.x*w.y+w.x*w3.y),0.); }
    void main(){
      // With simulation time stopped there is no disocclusion to reject.
      // Integrate the complete footprint, even through bright slivers of sky.
      vec4 current=texture2D(tNow,vUv);
      if(uFrozen>.5&&uKeep>0.){
        vec3 a=texture2D(tPast,vUv).rgb;
        gl_FragColor=vec4(mix(current.rgb,a,uKeep),current.a);return;
      }
      vec2 px=1./uRes,at=vec2(0.);
      vec3 s1=vec3(0.),s2=vec3(0.),now=enc(current.rgb);
      float zz=1.,nearest=1.;
      for(int j=-1;j<=1;j++)for(int i=-1;i<=1;i++){
        vec2 o=vec2(i,j);
        vec4 tap=texture2D(tNow,vUv+o*px);
        vec3 c=enc(tap.rgb);
        s1+=c;
        s2+=c*c;
        nearest=min(nearest,tap.a);
        float z=texture2D(tDepth,vUv+o*px).x;
        if(z<zz){zz=z;at=o;}
      }
      vec3 m=s1/9., sd=sqrt(max(s2/9.-m*m,0.)); vec2 q=vUv+at*px; vec4 w=uInvView*vec4(viewAt(q,zz),1.); vec4 c=uWas*w; vec2 was=c.xy/c.w*.5+.5; vec2 mv=was-(q+uJitter); vec2 h=vUv+mv;
      if(uKeep<=0.||c.w<=0.||h.x<0.||h.y<0.||h.x>=1.||h.y>=1.){ gl_FragColor=vec4(dec(now),current.a); return; }
      vec3 p=enc(cubic(tPast,h)); vec3 e=sd*1.35+.002; vec3 k=p-m; float r=max(max(abs(k.x)/e.x,abs(k.y)/e.y),max(abs(k.z)/e.z,1.)); p=m+k/r; float mvp=length(mv*uRes);
      float weight=mix(1.-uKeep,.14,clamp(mvp/14.,0.,1.));
      float previous=texelFetch(tPast,ivec2(h*uRes),0).a;
      if(previous<0.||nearest<0.){
        // Reconstruct at the unjittered pixel centre for moving surfaces
        // and their silhouette. Static foliage retains its full history.
        vec3 stable=enc(texture2D(tNow,vUv-uJitter).rgb);
        now=mix(now,stable,.87);
        now=mix(now,m,.086*smoothstep(.025,.114,sd.x));
        if(previous<0.||current.a<0.){
          float mismatch=abs(abs(previous)-c.w)/max(.01,c.w);
          float reveal=previous*current.a<0.?1.:0.;
          float change=max(smoothstep(.008,.045,mismatch),smoothstep(.011,.106,length(p-now)));
          weight=mix(.23,.95,max(reveal,change));
        }
      }
      // Clip in luminance/chroma, then average in linear light so bright
      // slivers of sky retain their coverage behind stochastic leaves.
      // Bound the influence of solar and specular outliers.
      vec3 past=dec(p),fresh=dec(now);
      float a=min(1.,4./(1.+max(past.r,max(past.g,past.b))));
      float b=min(1.,4./(1.+max(fresh.r,max(fresh.g,fresh.b))));
      gl_FragColor=vec4(mix(past,fresh,weight*b/mix(a,b,weight)),current.a); }`,
    {
      tNow: { value: mixd.texture },
      tPast: { value: null },
      uWas: { value: new THREE.Matrix4() },
      uJitter: { value: new THREE.Vector2() },
      uKeep: { value: 0 },
      uFrozen: { value: 0 },
    },
  )
  const optics = pass(DEPTH + lens, {
    tNow: { value: null },
    uLens: { value: new THREE.Vector2() },
    uJitter: settle.u.uJitter,
  })
  let drops
  const down = pass(
    `varying vec2 vUv; uniform sampler2D tIn; uniform vec2 uPx; uniform float uFirst; void main(){ vec3 s=vec3(0.); float W=0.; for(int j=-1;j<=1;j++) for(int i=-1;i<=1;i++){ vec3 c=texture2D(tIn,vUv+vec2(i,j)*uPx).rgb; float w=(i==0?2.:1.)*(j==0?2.:1.); if(uFirst>.5) w/=1.+max(c.r,max(c.g,c.b)); s+=c*w; W+=w; } gl_FragColor=vec4(s/W,1.); }`,
    { tIn: { value: null }, uPx: { value: new THREE.Vector2() }, uFirst: { value: 0 } },
  )
  const up = pass(
    `varying vec2 vUv; uniform sampler2D tIn; uniform vec2 uPx; void main(){ vec3 s=vec3(0.); for(int j=-1;j<=1;j++) for(int i=-1;i<=1;i++) s+=texture2D(tIn,vUv+vec2(i,j)*uPx).rgb*(i==0?2.:1.)*(j==0?2.:1.); gl_FragColor=vec4(s/16.,1.); }`,
    { tIn: { value: null }, uPx: { value: new THREE.Vector2() } },
    { blending: THREE.AdditiveBlending, transparent: true },
  )
  const finish = pass(
    `varying vec2 vUv; uniform sampler2D tNow, tGlow; uniform vec2 uRes; uniform float uExposure, uFrame, uGrain, uSharp; ${NOISE}${display}
    void main(){ vec2 px=1./uRes; vec3 c=texture2D(tNow,vUv).rgb; vec3 b=(texture2D(tNow,vUv+vec2(px.x,0.)).rgb+texture2D(tNow,vUv-vec2(px.x,0.)).rgb+texture2D(tNow,vUv+vec2(0.,px.y)).rgb+texture2D(tNow,vUv-vec2(0.,px.y)).rgb)*.25; vec3 k=c-b; c=max(c+k*uSharp/(1.+6.*length(k)/(length(b)+.05)),0.);
      vec3 g=texture2D(tGlow,vUv).rgb/6.; c=mix(c,g,.025); vec2 e=(vUv-.5)*vec2(uRes.x/uRes.y,1.); c*=1.-.166*smoothstep(.3,1.3,length(e));
      c=displayColour(c,vec3(0.),0.,uExposure);
      // A gentle S-curve after the highlight roll-off. Cool greens in the shade.
      float Y=dot(c,vec3(.2126,.7152,.0722));
      c=mix(vec3(Y),c,1.055);
      c=mix(c,c*c*(3.-2.*c),.165);
      c+=vec3(.003,.008,.014)*(1.-smoothstep(.06,.48,Y));
       float n=h12(gl_FragCoord.xy+fract(uFrame*.713)*311.)+h12(gl_FragCoord.xy+fract(uFrame*.391)*173.+7.)-1.; gl_FragColor=vec4(c+n*uGrain*(.3+.7*(1.-abs(2.*c-1.)))+n/255.,1.); }`,
    {
      tNow: { value: null },
      tGlow: { value: glow[0].texture },
      uExposure: { value: 1 },
      uGrain: { value: 0.006 },
      uSharp: { value: 0.37 },
    },
  )
  const VP = new THREE.Matrix4(),
    was = new THREE.Matrix4()
  let W = 4,
    H = 4,
    k = 0,
    fresh = true,
    samples = 0
  const halton = (i, b) => {
    let f = 1,
      r = 0
    while (i > 0) {
      f /= b
      r += f * (i % b)
      i = Math.floor(i / b)
    }
    return r
  }
  return {
    mist: mistU,
    finish: finish.u,
    solid,
    common: C,
    get fresh() {
      return fresh
    },
    size(w, h) {
      W = w
      H = h
      for (const t of [solid, full, mixd, ...past, out]) t.setSize(w, h)
      for (const t of [ao, fog, cloud]) t.setSize(Math.ceil(w / 2), Math.ceil(h / 2))
      glow.forEach((t, i) => t.setSize(Math.max(2, w >> (i + 1)), Math.max(2, h >> (i + 1))))
      C.uRes.value.set(w, h)
      fresh = true
    },
    forget() {
      fresh = true
    },
    draw(scene, water, cam, { still = false, frozen = false, target = null } = {}) {
      // A frozen cut always starts at the same subpixel position. A
      // scripted still is independent of the shots rendered beforehand.
      G.uFrame.value = fresh && frozen ? 0 : (G.uFrame.value + 1) % 1024
      const f = (G.uFrame.value % 16) + 1
      cam.clearViewOffset()
      cam.updateMatrixWorld()
      VP.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse)
      // The current depth was sampled through a jittered lens. The history
      // lives on an unjittered raster. Subtract that subpixel displacement
      // from the motion vector or every static frame resamples the last one.
      const jx = halton(f, 2) - 0.5,
        jy = halton(f, 3) - 0.5
      settle.u.uJitter.value.set(jx / W, -jy / H)
      cam.setViewOffset(W, H, jx, jy, W, H)
      C.uProj.value.copy(cam.projectionMatrix)
      C.uInvProj.value.copy(cam.projectionMatrixInverse)
      C.uInvView.value.copy(cam.matrixWorld)
      C.uNF.value.set(cam.near, cam.far)
      C.uEyeAt.value.copy(cam.position)
      rd.setRenderTarget(solid)
      rd.clear()
      G.uActorPass.value = 1
      try {
        rd.render(scene, cam)
      } finally {
        G.uActorPass.value = 0
        sun.restoreCasters?.()
      }
      C.uShadowNear.value = sun.lights[0].shadow.map.texture
      C.uShadowMid.value = sun.lights[1].shadow.map.texture
      C.uShadowWide.value = sun.lights[2].shadow.map.texture
      C.tDepth.value = solid.depthTexture
      C.tColour.value = solid.texture
      const auto = rd.autoClear
      rd.autoClear = false
      let src = solid
      if (water?.children.length) {
        const sh = rd.shadowMap.autoUpdate
        rd.shadowMap.autoUpdate = false
        water.userData.prepare?.(rd, scene, cam)
        rd.setRenderTarget(full)
        rd.clear()
        copy.to(full)
        rd.render(water, cam)
        rd.shadowMap.autoUpdate = sh
        src = full
      }
      rd.autoClear = auto
      C.tDepth.value = src.depthTexture
      C.tColour.value = src.texture
      atmosphere.u.uAtlas.value = target ? 1 : 0
      occlude.to(ao)
      haze.to(fog)
      atmosphere.to(cloud)
      blend.to(mixd)
      // Begin a new view with an arithmetic mean, then bound the history
      // for animation. The first unfiltered frame no longer dominates a cut.
      samples = fresh ? 1 : Math.min(frozen ? 128 : 32, samples + 1)
      settle.u.uWas.value.copy(was)
      settle.u.uFrozen.value = frozen && still ? 1 : 0
      // Varying shutter sample counts must not switch the camera
      // between still and moving temporal filters in the same shot.
      const retain = film && !frozen ? .887 : still ? (frozen ? 1 : .963) : .9
      settle.u.uKeep.value = Math.min(1 - 1 / samples, retain)
      settle.u.tPast.value = past[k].texture
      k ^= 1
      settle.to(past[k])
      was.copy(VP)
      fresh = false
      let exposed = past[k]
      const radius = target ? 0 : infinityRadius(cam, H, fstop)
      const rain = !target && (G.uRain.value > 0.001 || sky.uniforms.uFront.value.x >= 0)
      if (radius > 0.45 || rain) {
        optics.u.uLens.value.set(cam.focus, radius > 0.45 ? radius : 0)
        optics.u.tNow.value = past[k].texture
        // The compositor has consumed this target and history stays sharp.
        optics.to(mixd)
        exposed = mixd
        if (rain) {
          // Draw after temporal accumulation. A rapidly falling drop has
          // no correspondence with the previous frame of the landscape.
          drops ??= rainPass(
            quality,
            { ...C, ...mistU, ...sky.uniforms, uJitter: settle.u.uJitter, uLens: optics.u.uLens },
            DEPTH,
            roofs,
          )
          drops(rd, cam)
        }
      }
      let from = exposed
      down.u.uFirst.value = 1
      for (const t of glow) {
        down.u.tIn.value = from.texture
        down.u.uPx.value.set(1 / from.width, 1 / from.height)
        down.to(t)
        from = t
        down.u.uFirst.value = 0
      }
      rd.autoClear = false
      for (let i = glow.length - 1; i > 0; i--) {
        up.u.tIn.value = glow[i].texture
        up.u.uPx.value.set(1 / glow[i].width, 1 / glow[i].height)
        up.to(glow[i - 1])
      }
      rd.autoClear = auto
      finish.u.tNow.value = exposed.texture
      finish.to(target)
      cam.clearViewOffset()
    },
  }
}
