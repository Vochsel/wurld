// What every material in a world shares: time, wind, the sun, and shadows.
// Shadows come from two places: three cascades around the viewer, and a map of
// how high the hills' shadow reaches, which also cuts the light shafts in mist.
import * as THREE from 'three'
import { grain } from '../kit/world/grain.js'

const blank = new THREE.DataTexture(new Float32Array([-1e4]), 1, 1, THREE.RedFormat, THREE.FloatType)
blank.needsUpdate = true
export const G = {
  uTime: { value: 0 },
  uForestLight: { value: blank },
  uCastRange: { value: 115 },
  uShadowEye: { value: new THREE.Vector3() },
  uShadowOffset: { value: new THREE.Vector2() },
  uWideBlend: { value: new THREE.Vector2(350, 440) },
  uMovingSpace: { value: new THREE.Vector4(1, 1, 0, 0) },
  uForestMatrix: { value: new THREE.Matrix4() },
  uViewportHeight: { value: 720 },
  uFrame: { value: 0 },
  uActorPass: { value: 0 },
  uWind: { value: new THREE.Vector3(0.8, 0.6, 0.35) }, // direction x, z and strength
  uDrift: { value: new THREE.Vector2() }, // integrated wind at cloud level, metres
  uAdvection: { value: new THREE.Vector2() }, // instantaneous velocity in metres per second
  uRain: { value: 0 },
  uSun: { value: new THREE.Vector3(0.4, 0.5, 0.3).normalize() },
  uSunCol: { value: new THREE.Color(1, 1, 1) },
  uCeil: { value: blank },
  uCeilSpan: { value: 0 },
  uCloudy: { value: 0.35 },
  uDeck: { value: 0 },
  uCloudOffset: { value: new THREE.Vector2() },
  uWet: { value: 0 },
}

export const NOISE = /* glsl */ `
#ifndef W_NOISE
#define W_NOISE
float h11(float p){ p=fract(p*.1031); p*=p+33.33; p*=p+p; return fract(p); }
float h12(vec2 p){ vec3 q=fract(vec3(p.xyx)*.1031); q+=dot(q,q.yzx+33.33); return fract((q.x+q.y)*q.z); }
vec2 h22(vec2 p){ vec3 q=fract(vec3(p.xyx)*vec3(.1031,.1030,.0973)); q+=dot(q,q.yzx+33.33); return fract((q.xx+q.yz)*q.zy); }
float vnoise(vec2 p){ vec2 i=floor(p),f=fract(p); f=f*f*f*(f*(f*6.-15.)+10.);
  return mix(mix(h12(i),h12(i+vec2(1,0)),f.x),mix(h12(i+vec2(0,1)),h12(i+vec2(1,1)),f.x),f.y); }
float fbm(vec2 p){ float s=0.,a=.5; mat2 m=mat2(.8,.6,-.6,.8); for(int i=0;i<5;i++){ s+=a*vnoise(p); p=m*p*2.03+17.1; a*=.5; } return s; }
float fbm3(vec2 p){ float s=0.,a=.5; mat2 m=mat2(.8,.6,-.6,.8); for(int i=0;i<3;i++){ s+=a*vnoise(p); p=m*p*2.03+17.1; a*=.5; } return s/.875; }
// A low-discrepancy temporal sequence per pixel. Randomise the starting
// phase independently of the shadow and projection jitter so the alpha
// tests cannot turn thin foliage into a diagonal screen-door pattern.
float coverageSample(vec2 pixel,float frame){
  uvec2 xy=uvec2(floor(pixel));
  uint n=xy.x*1664525u+xy.y*1013904223u;
  n^=n>>16u;n*=2246822519u;n^=n>>13u;n*=3266489917u;n^=n>>16u;
  return fract(float(n)*2.3283064e-10+fract(frame*.618033989));
}
float ign(vec2 p){ return fract(52.9829189*fract(dot(floor(p),vec2(.06711056,.00583715)))); }
#endif
`
// How everything bends: long gusts that travel over the ground, plus a shiver.
export const WIND = /* glsl */ `
uniform float uTime; uniform vec3 uWind; uniform vec2 uDrift;
float gust(vec2 p){ vec2 q=p*.021-uDrift*.024; return (vnoise(q)*.7+vnoise(q*3.1+5.)*.3)*uWind.z; }
`
export const CLOUDSHADE = /* glsl */ `
#ifndef W_CLOUDSHADE
#define W_CLOUDSHADE
uniform vec2 uCloudOffset;
float cloudShade(vec3 p){
  if(uCloudy<=.01||uCeilSpan<=0.)return 1.;
  vec2 q=p.xz-uSun.xz*p.y/max(.043,uSun.y)-uCloudOffset;
  vec2 uv=q/12288.+.5;
  float direct=texture2D(uCeil,uv).g;
  float softLight=texture2D(uCeil,uv+vec2(.0027,.002)).g+texture2D(uCeil,uv-vec2(.0027,.002)).g;
  float shade=1.-(.67*direct+.165*softLight);
  return 1.-mix(.48,.965,smoothstep(.20,.65,uCloudy))*shade;
}
float hillShade(vec3 p){
  if(uCeilSpan<=0.)return 1.;
  vec2 q=p.xz/uCeilSpan;
  float c=texture2D(uCeil,q+.5).r;
  return mix(smoothstep(-4.,6.,p.y-c),1.,smoothstep(.46,.5,max(abs(q.x),abs(q.y))));
}
#endif
`
// One set of shadow boundaries for the soil, foliage, water and mist.
export const SHADOW_COVER = /* glsl */ `
uniform float uCastRange;
uniform vec3 uShadowEye;
uniform vec2 uWideBlend;
uniform vec4 uMovingSpace;
uniform sampler2D uForestLight;
uniform mat4 uForestMatrix;
float shadowInside(vec3 c){
  vec3 a=abs(c-.5)*2.;
  return 1.-smoothstep(.86,.98,max(max(a.x,a.y),a.z));
}
vec3 shadowWeights(vec3 wp,vec3 a,vec3 b,vec3 c){
  // The moving middle cascade occupies the lower half of its map.
  b.y*=2.;
  // The moving maps only draw detailed casters close to the eye.
  float local=1.-smoothstep(.46,.848,distance(wp,uShadowEye)/uCastRange);
  // The sun's projected square can cover kilometres of flat ground at
  // dawn. The detailed casters in it occupy a disc around the course.
  // Hand over to the valley map before the first missing stand of trees.
  float wide=1.-smoothstep(uWideBlend.x,uWideBlend.y,length(wp.xz));
  return vec3(shadowInside(a)*local,shadowInside(b)*local,shadowInside(c)*wide);
}
float movingShadow(sampler2D map,vec3 c,vec2 jitter){
  // The upper half holds only moving casters across the playing area.
  c.xy=c.xy*uMovingSpace.xy+uMovingSpace.zw;
  float k=shadowInside(c);
  if(k<=0.)return 1.;
  vec2 uv=vec2(c.x,.5+.5*c.y)+jitter/vec2(textureSize(map,0));
  float gap=(c.z-unpackRGBAToDepth(texture2D(map,uv)))*1099.;
  // A narrow wing tens of metres overhead only covers part of the sun.
  return 1.-k*step(0.,gap)*(1.-.56*smoothstep(9.,39.,gap));
}
float woodBlocker(vec3 q,vec2 offset){
  float d=texture2D(uForestLight,q.xy+offset).r;
  // A ray through an empty texel is clear, even beyond the far plane.
  return d<=0.?0.:smoothstep(.63,3.5,(d+q.z-1.)*8195.);
}
`
const SUN = /* glsl */ `
#ifdef W_LEAF
uniform float uDeck;
#endif
#ifdef USE_SHADOWMAP
#if NUM_DIR_LIGHT_SHADOWS > 0
uniform float uFrame, uTime, uCeilSpan, uCloudy; uniform vec3 uSun, uWind; uniform sampler2D uCeil;
${NOISE}${CLOUDSHADE}
float discShadow(sampler2D map, vec2 size, vec3 c, float radius, float turn){
  float centre=unpackRGBAToDepth(texture2D(map,c.xy));
  // Include the centre in the blocker search for close contact, but only
  // average rotated taps. A fixed tap projects visible squares of sunlight
  // through a high crown even after temporal accumulation.
  float b=max(0.,c.z-centre), n=1.-step(c.z,centre);
  for(int i=0;i<4;i++){
    float a=turn+float(i)*2.39996, r=.75+float(i)*.82;
    float d=unpackRGBAToDepth(texture2D(map,c.xy+vec2(cos(a),sin(a))*r/size));
    b+=max(0.,c.z-d); n+=1.-step(c.z,d);
  }
  if(n==0.) return 1.;
  float s=0.;
  vec2 tx=clamp(b/n*radius,.78,5.4)/size;
  for(int i=0;i<8;i++){
    float a=turn+float(i)*2.39996, r=sqrt((float(i)+.5)/8.);
    s+=texture2DCompare(map,c.xy+vec2(cos(a),sin(a))*r*tx,c.z);
  }
  return s/8.;
}
${SHADOW_COVER}
float woodShadow(vec3 point,float seed) {
  vec3 q=(uForestMatrix*vec4(point,1.)).xyz*.5+.5;
  if(min(q.x,q.y)<=.001||max(q.x,q.y)>=.999)return 1.;
  vec2 p=vec2(cos(seed),sin(seed))/vec2(textureSize(uForestLight,0));
  float s=0.;
  for(int i=0;i<4;i++){
    s+=woodBlocker(q,p*(.24+.24*float(i)));
    p=mat2(-.7374,.67549,-.67549,-.7374)*p;
  }
  return 1.-.242*s;
}
#ifdef W_CROWN
uniform mat4 uCanopyLights[3];
#endif
float sunlight(vec3 wp){
  float far=hillShade(wp)*cloudShade(wp); if(far<.004) return 0.;
  float turn=6.2832*fract(ign(gl_FragCoord.xy)+uFrame*.61803);
  #if NUM_DIR_LIGHT_SHADOWS > 2
  vec3 a=vDirectionalShadowCoord[0].xyz, b=vDirectionalShadowCoord[1].xyz, c=vDirectionalShadowCoord[2].xyz;
  #ifdef W_CROWN
    a=(uCanopyLights[0]*vec4(wp,1.)).xyz;
    b=(uCanopyLights[1]*vec4(wp,1.)).xyz;
    c=(uCanopyLights[2]*vec4(wp,1.)).xyz;
  #endif
  a.z+=directionalLightShadows[0].shadowBias; b.z+=directionalLightShadows[1].shadowBias; c.z+=directionalLightShadows[2].shadowBias;
  vec3 weights=shadowWeights(wp,a,b,c);
  float ka=weights.x,kb=weights.y,kc=weights.z,s=1.;
  if(kc<1.&&kb<1.)s=woodShadow(wp,turn);
  if(kc>0. && max(ka,kb)<1.){
    float wide=discShadow(directionalShadowMap[2],directionalLightShadows[2].shadowMapSize,c,34.,turn);
    if(wide>0.)wide=min(wide,movingShadow(directionalShadowMap[1],c,.57*vec2(cos(turn),sin(turn))));
    s=mix(s,wide,kc);
  }
  if(kb>0. && ka<1.) s=mix(s,discShadow(directionalShadowMap[1],directionalLightShadows[1].shadowMapSize,b,70.,turn),kb);
  if(ka>0.) s=mix(s,discShadow(directionalShadowMap[0],directionalLightShadows[0].shadowMapSize,a,295.,turn),ka);
  return s*far;
  #else
  return far;
  #endif
}
#endif
#endif
`
const chunk = THREE.ShaderChunk
if (!chunk.wurld) {
  chunk.wurld = '1'
  chunk.common += grain
  chunk.shadowmap_pars_fragment += SUN
  // one sun, however many cascades
  chunk.lights_fragment_begin = chunk.lights_fragment_begin.replace(
    /#if \( NUM_DIR_LIGHTS > 0 \) && defined\( RE_Direct \)[\s\S]*?#pragma unroll_loop_end\s*#endif/,
    `#if ( NUM_DIR_LIGHTS > 0 ) && defined( RE_Direct )
      vec3 wPos = ( vec4( geometryPosition, 1. ) - vec4( viewMatrix[ 3 ].xyz, 0. ) ).xyz * mat3( viewMatrix );
      #ifdef W_CROWN
        wPos=canopyPoint;
      #endif
      float sunVis = 1.;
      getDirectionalLightInfo( directionalLights[ 0 ], directLight );
      #if defined( USE_SHADOWMAP ) && NUM_DIR_LIGHT_SHADOWS > 0
        if ( receiveShadow ) sunVis = sunlight( wPos );
      #endif
      vec3 sunLight = directLight.color * sunVis;
      directLight.color = sunLight;
      RE_Direct( directLight, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
      #ifdef W_LEAF
        // light through a leaf, seen from its dark side
        { vec3 L = directLight.direction; float through = saturate( - dot( geometryNormal, L ) * .7 + .3 ) * ( .45 + 1.3 * pow( saturate( - dot( geometryViewDir, L ) ), 3. ) );
          reflectedLight.directDiffuse += sunLight * through * wLeaf * RECIPROCAL_PI; }
      #endif
    #endif`,
  )
}

// Any three.js material, joined to the shared light and wind. hooks are pieces of GLSL, by place.
export function join(m, hooks = {}, key = '') {
  if (m.userData.joined) return m
  m.userData.joined = true
  const before = m.onBeforeCompile
  m.onBeforeCompile = function (sh, rd) {
    before?.call(this, sh, rd)
    Object.assign(sh.uniforms, G, hooks.uniforms)
    // The main colour target is floating point. Mark independently
    // animated objects above the normal alpha range of transparent
    // surfaces. Preserve ordinary coverage in water and probe renders.
    if (m.defines?.MOVING != null && !m.transparent) {
      sh.fragmentShader =
        'uniform float uActorPass;\n' +
        sh.fragmentShader.replace(
          '#include <opaque_fragment>',
          '#include <opaque_fragment>\ngl_FragColor.a+=uActorPass;',
        )
    }
    if (hooks.vpars) sh.vertexShader = hooks.vpars + '\n' + sh.vertexShader
    if (hooks.normal) sh.vertexShader = sh.vertexShader.replace('#include <beginnormal_vertex>', hooks.normal)
    if (hooks.vertex) sh.vertexShader = sh.vertexShader.replace('#include <begin_vertex>', hooks.vertex)
    if (hooks.fpars)
      sh.fragmentShader = sh.fragmentShader.replace(
        '#include <shadowmap_pars_fragment>',
        '#include <shadowmap_pars_fragment>\n' + hooks.fpars,
      )
    for (const [k, at] of [
      ['albedo', 'map_fragment'],
      ['tint', 'color_fragment'],
      ['rough', 'roughnessmap_fragment'],
      ['metal', 'metalnessmap_fragment'],
      ['bump', 'normal_fragment_maps'],
      ['lights', 'lights_fragment_begin'],
      ['ao', 'aomap_fragment'],
      ['clip', 'alphatest_fragment'],
    ])
      if (hooks[k])
        sh.fragmentShader = sh.fragmentShader.replace(`#include <${at}>`, `#include <${at}>\n${hooks[k]}`)
  }
  const was = m.customProgramCacheKey?.bind(m)
  m.customProgramCacheKey = () => 'w' + key + (key ? '' : was?.() || '') + (before?.toString().length || 0)
  return m
}
// Older pieces add things to a scene as they load. This stands in for that scene and joins each one up.
export function adopt(scene) {
  const g = new THREE.Group(),
    add = g.add.bind(g)
  g.add = (...a) => {
    for (const o of a)
      o.traverse((x) => {
        for (const m of [].concat(x.material || [])) if (m.isMeshStandardMaterial) join(m)
      })
    return add(...a)
  }
  scene.add(g)
  return g
}

// ---- dice and curves
export const dice = (s) => () => {
  s |= 0
  s = (s + 0x6d2b79f5) | 0
  let t = Math.imul(s ^ (s >>> 15), 1 | s)
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296
}
export const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x)),
  lerp = (a, b, k) => a + (b - a) * k,
  soft = (a, b, x) => {
    const t = clamp((x - a) / (b - a))
    return t * t * (3 - 2 * t)
  }
const hash = (x, y) => {
  let h = (Math.imul(x, 374761393) + Math.imul(y, 668265263)) | 0
  h = Math.imul(h ^ (h >>> 13), 1274126177)
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296
}
export const vnoise = (x, y) => {
  const i = Math.floor(x),
    j = Math.floor(y)
  let u = x - i,
    v = y - j
  u = u * u * (3 - 2 * u)
  v = v * v * (3 - 2 * v)
  return lerp(lerp(hash(i, j), hash(i + 1, j), u), lerp(hash(i, j + 1), hash(i + 1, j + 1), u), v)
}
export const fbm = (x, y, n = 4) => {
  let s = 0,
    a = 0.5,
    t = 0
  for (let i = 0; i < n; i++) {
    s += a * vnoise(x, y)
    t += a
    a *= 0.5
    const X = x * 1.62 - y * 1.21 + 13.1
    y = x * 1.21 + y * 1.62 + 7.7
    x = X
  }
  return s / t
}
