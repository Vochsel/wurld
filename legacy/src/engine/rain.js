import * as THREE from 'three'
import { G, dice } from './shared.js'
import { shower } from './conditions.js'

// A translating band lets a shaft of rain reach the opposite ridge while
// the camera is still dry. Compact the passage across the wider survey.
export const RAIN_BAND = /* glsl */ `
uniform vec2 uFront;
uniform float uRain;
float rainfall(vec2 p) {
  if(uFront.x<0.)return uRain;
  float lag=dot(p,vec2(.8,.6))*${shower.delay};
  lag/=1.+abs(lag)*${shower.spread};
  float t=mod(uFront.x-lag,${shower.period}.);
  return smoothstep(${shower.onset}.,${shower.onset + shower.ramp}.,t)
    *(1.-smoothstep(${shower.end - shower.ramp}.,${shower.end}.,t))*uFront.y;
}
`

// Short circular capillary wave trains follow drop impacts in the moving
// creek. Filter at the projected wavelength instead of aliasing into sparkles.
export const RAIN_RINGS = /* glsl */ `
${RAIN_BAND}
vec2 rainRings(vec2 p,vec2 flow,float px){
  float amount=rainfall(p)*(1.-smoothstep(.005,.019,px));
  if(amount<.002)return vec2(0.);
  vec2 centre=floor(p*5.);
  vec2 tilt=vec2(0.);
  for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
    vec2 id=centre+vec2(x,y);
    float clock=uTime*1.89+h12(id+29.);
    vec2 seed=id+vec2(19.,61.)*mod(floor(clock),8192.);
    float ripple=smoothstep(-.073,.077,amount-h12(seed+31.));
    vec2 drop=(id+.1+.8*h22(seed))*.2;
    float age=fract(clock);
    vec2 delta=p-drop-flow*age*.084;
    float r=length(delta);
    float wave=r-age*.162;
    float ring=sin(253.*wave)*exp(-1470.*wave*wave);
    float fade=ripple*smoothstep(.0,.053,age)*(1.-age);
    tilt+=.123*ring*fade*delta/max(.003,r);
  }
  return tilt;
}
`

// Covered spaces are specified in the axes of a building. Keep the
// world centre and two orthogonal axes, with height at the roof surface.
export function roofData(roofs) {
  const data = []
  for (const {
    x,
    z,
    y,
    a = 0,
    bounds: [u0, v0, u1, v1],
  } of roofs) {
    const u = (u0 + u1) * 0.5,
      v = (v0 + v1) * 0.5,
      c = Math.cos(a),
      s = Math.sin(a)
    data.push(new THREE.Vector4(x + c * u + s * v, z - s * u + c * v, c, s))
    data.push(new THREE.Vector4((u1 - u0) * 0.5, (v1 - v0) * 0.5, y, 0))
  }
  return data
}

// Streaks are projected shutter paths of falling world-space droplets.
// Three nested volumes wrap around the observer. Their feathered borders
// prevent a wall of drops appearing during travel or a turn of the camera.
const vertex = /* glsl */ `
attribute vec4 seed;
uniform vec2 uRes,uJitter,uDrift,uAdvection,uLens;
uniform vec3 uEyeAt,uSunCol;
uniform vec4 uCloudLayer;
uniform float uTime;
uniform sampler2D tPano,uFarH;
uniform float uFarSpan;
varying vec4 vPath;
varying vec4 vRain;
${RAIN_BAND}
#if ROOFS > 0
uniform vec4 uRoof[2*ROOFS];
float shelter(vec3 p,vec2 slope){
  float visible=1.;
  for(int i=0;i<ROOFS;i++){
    vec4 base=uRoof[i*2],box=uRoof[i*2+1];
    float above=box.z-p.y;
    if(above<0.)continue;
    mat2 axes=mat2(base.z,base.w,-base.w,base.z);
    vec2 q=axes*(p.xz-base.xy);
    // The room stays dry. Downwind of an open eave, trace back along
    // the actual droplet path to tell whether it struck the roof first.
    vec2 foot=abs(q)-box.xy;
    vec2 hit=abs(q-axes*slope*above)-box.xy;
    float outside=min(max(foot.x,foot.y),max(hit.x,hit.y));
    visible*=smoothstep(0.,.105,outside);
  }
  return visible;
}
#endif
void main(){
  float volume=float(gl_InstanceID%3);
  float span=13.+volume*12.;
  float size=seed.w*seed.w;
  float speed=4.8+3.86*size;
  float drag=.175+.135*seed.x;
  vec3 offset=vec3(uDrift.x*drag,-speed*uTime,uDrift.y*drag);
  vec3 cell=fract(seed.xyz+(offset-uEyeAt)/span+.5)-.5;
  vec3 d=cell*span;
  vec3 v=mat3(viewMatrix)*d;
  float L=-v.z;
  vec3 p=d+uEyeAt;
  float rate=rainfall(p.xz);
  vec2 wind=uAdvection*drag;
  float chance=fract(dot(seed.xyz,vec3(73.3,31.67,19.54)));
  vec3 edge=abs(cell);
  float fade=(1.-smoothstep(.349,.5,max(max(edge.x,edge.y),edge.z)))
    *smoothstep(.52,2.21,L)*smoothstep(-.06,.08,rate-chance)
    *(1.-smoothstep(.85,1.12,p.y/uCloudLayer.x));
  #if ROOFS > 0
    fade*=shelter(p,wind/speed);
  #endif
  if(fade<.001||rate<.001){
    gl_Position=vec4(2.,2.,2.,1.);
    return;
  }
  vec2 canopy=textureLod(uFarH,p.xz/uFarSpan+.5,0.).rg;
  fade*=1.-.64*smoothstep(3.,12.,canopy.y)*smoothstep(0.,5.,canopy.x+canopy.y-p.y);
  float focal=.5*projectionMatrix[1][1]*uRes.y;
  float pixel=focal/L;
  vec3 travel=mat3(viewMatrix)*vec3(wind.x,-speed,wind.y)*.0082;
  vec2 motion=(travel.xy+v.xy*travel.z/L)*pixel;
  float halfLength=max(.01,length(motion)*.5);
  vec2 along=motion/(2.*halfLength);
  float diameter=pixel*(.00077+.00191*size);
  float defocus=min(5.,uLens.y*abs(1.-uLens.x/L));
  float radius=length(vec2(.378+.39*diameter,.49*defocus));
  vec2 path=position.xy*vec2(radius*2.,halfLength+2.*radius);
  vec2 delta=along*path.y+vec2(-along.y,along.x)*path.x;
  vec4 clip=projectionMatrix*vec4(v,1.);
  clip.xy+=2.*(delta/uRes+uJitter)*clip.w;
  clip.z=0.;
  gl_Position=clip;
  vPath=vec4(path/radius,halfLength/radius,L);
  vec3 ambient=textureLod(tPano,vec2(.46,.79),6.).rgb;
  float opacity=.078*(.24+size)*min(1.5,diameter/radius);
  vRain=vec4(ambient*(.53+.41*seed.y)+uSunCol*.035,fade*opacity);
}
`
const fragment = /* glsl */ `
uniform vec2 uRes,uJitter;
varying vec4 vPath;
varying vec4 vRain;
void main(){
  float z=lin(texture2D(tDepth,gl_FragCoord.xy/uRes-uJitter).x);
  vec2 p=vec2(vPath.x,max(0.,abs(vPath.y)-vPath.z));
  float a=exp(-1.31*dot(p,p))*smoothstep(0.,.054,z-vPath.w);
  gl_FragColor=vec4(vRain.rgb,vRain.a*a);
}
`
export function rainPass(quality, uniforms, depth, roofs) {
  const count = quality === 'smooth' ? 24000 : quality === 'high' ? 69000 : 45000
  const random = dice(353040)
  const seeds = Float32Array.from({ length: 4 * count }, random)
  const geometry = new THREE.InstancedBufferGeometry()
  geometry.setAttribute(
    'position',
    new THREE.Float32BufferAttribute([-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], 3),
  )
  geometry.setIndex([0, 1, 2, 0, 2, 3])
  geometry.setAttribute('seed', new THREE.InstancedBufferAttribute(seeds, 4))
  geometry.instanceCount = count
  const material = new THREE.ShaderMaterial({
    uniforms: { ...G, ...uniforms, uRoof: { value: roofData(roofs) } },
    defines: { ROOFS: roofs.length },
    vertexShader: vertex,
    fragmentShader: depth + fragment,
    depthTest: false,
    depthWrite: false,
    transparent: true,
    side: THREE.DoubleSide,
    forceSinglePass: true,
  })
  const drops = new THREE.Mesh(geometry, material)
  drops.frustumCulled = false
  const scene = new THREE.Scene()
  scene.add(drops)
  return (rd, cam) => {
    const clear = rd.autoClear
    rd.autoClear = false
    rd.render(scene, cam)
    rd.autoClear = clear
  }
}
