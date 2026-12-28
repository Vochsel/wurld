// Water is drawn after the opaque world and before haze, temporal resolve
// and the lens. The mirror uses the same shadow maps as the main camera.
import * as THREE from 'three'
import { G, NOISE, CLOUDSHADE } from './shared.js'
import { RAIN_RINGS } from './rain.js'
import { DEPTH, RAY_SHADOW } from './post.js'
import { mirrorPass, visibleReach } from './water/reflection.js'
import { surfaceGeometry } from './water/surface.js'
import { leafDrift } from './water/drift.js'
import { EDDIES, wavePatch } from './water/waves.js'
import { OPTICS } from './water/optics.js'
import { BED, bedPass } from './water/bed.js'
import { RINGLETS, splash } from './water/splash.js'

const waveSampling = /* glsl */ `
uniform vec3 uDomain;
uniform float uWaves,uWaveLead;
uniform sampler2D tCurrent, tWaves;
varying vec2 vChannel;
varying vec3 vW;
float waveHeight(vec2 q){
  vec2 state=texture2D(tWaves,q).rg;
  return state.r+uWaveLead*state.g;
}
vec2 localUV(vec2 p){ return (p-uDomain.xy)/uDomain.z+.5; }
float window(vec2 uv){
  vec2 a=abs(uv-.5);
  return uWaves*(1.-smoothstep(.36,.485,max(a.x,a.y)));
}
`
const vertex = /* glsl */ `
${waveSampling}
varying float vDatum;
void main(){
  vChannel=uv;
  vW=position;
  vDatum=position.y;
  vec2 p=localUV(position.xz);
  vW.y+=window(p)*waveHeight(p);
  gl_Position=projectionMatrix*viewMatrix*vec4(vW,1.);
  // Keep the film of water in front of the bed when skimming below
  // the eye camera's 12 cm near distance.
  gl_Position.z=max(gl_Position.z,-gl_Position.w+.000001);
}`
const fragment = /* glsl */ `
uniform sampler2D tColour,tPano,uCeil,tMirror,tMirrorZ;
uniform vec2 uRes,uDrift;
uniform vec3 uSun,uSunCol,uWind;
uniform float uTime,uCeilSpan,uCloudy,uFrame,uReflectWeight,uWet;
uniform mat4 uProj,uReflect,uReflectInv;
uniform vec4 uPlane;
varying float vDatum;
${DEPTH}
${NOISE}
${EDDIES}
${CLOUDSHADE}
${RAY_SHADOW}
${waveSampling}
${RINGLETS}
${RAIN_RINGS}

vec3 pano(vec3 d,float l){
  return textureLod(tPano,vec2(atan(d.z,d.x)*.15915494+.5,asin(clamp(d.y,-1.,1.))*.31830989+.5),l).rgb;
}

// Four directional wavelets. Short gravity and capillary waves travel
// at different phase speeds. Filter each band by projected pixel width.
vec2 ripples(vec2 p,float px,float t,vec4 k,vec4 ax,vec4 az,vec4 phase){
  vec4 omega=sqrt(9.81*k+.000073*k*k*k);
  vec4 slope=cos(k*(p.x*ax+p.y*az)-omega*t+phase)*(1.-smoothstep(.96,4.4,k*px));
  return vec2(dot(slope,ax),dot(slope,az));
}
vec2 detail(vec2 p,float px,float t){
  // Keep the phase of travelling waves in a fixed wind frame. Spinning
  // this frame as a gust veers would sweep crests across the whole valley.
  const vec2 along=vec2(.8,.6),across=vec2(-.6,.8);
  vec2 q=vec2(dot(p,along),dot(p,across));
  q+=.043*vec2(vnoise(p*2.67+t*.17),vnoise(p*3.18-t*.22));
  vec2 s=ripples(q,px,t,vec4(18.27,24.38,31.1,45.6),
    vec4(.914,.537,.82,.992),vec4(.406,-.844,-.572,.126),vec4(1.,4.,.6,5.));
  s+=.68*ripples(q,px,t,vec4(52.4,69.5,81.2,101.3),
    vec4(.436,.952,.304,.658),vec4(.9,-.306,-.953,.753),vec4(.8,3.5,.9,1.3));
  s+=.47*ripples(q,px,t,vec4(119.,164.,207.,275.),
    vec4(.58,.88,.836,-.13),vec4(-.814,.475,-.549,.992),vec4(3.8,.3,1.9,3.3));
  return s.x*along+s.y*across;
}

float inFrame(vec2 q){
  vec2 v=min(q,1.-q);
  return smoothstep(.003,.073,min(v.x,v.y));
}
${OPTICS}
${BED}

vec2 projectMirror(vec3 p){
  vec4 q=uReflect*vec4(p,1.);
  return q.xy/max(.000001,q.w)*.5+.5;
}
// The virtual camera sees reflected trees, banks and the far side of the
// bridge even when they are above or behind the eye camera's frustum.
vec4 reflected(vec3 r,vec3 sky,float rough,float distanceToEye){
  vec2 base=projectMirror(vW);
  float inside=inFrame(base);
  if(inside<=0.)return vec4(0.);
  float z=texture2D(tMirrorZ,base).r;
  vec4 q=uReflectInv*vec4(vec3(base,z)*2.-1.,1.);
  float reach=z>.99999?75.:clamp(length(q.xyz/q.w-vW),.06,150.);
  vec2 at=projectMirror(vW+r*reach);
  float depth=texture2D(tMirrorZ,at).r;
  if(depth<.99999){
    // Correct for parallax near a reflected obstacle. A small ridge on
    // the surface bends the view of a tree more than a rock at its foot.
    vec4 hit=uReflectInv*vec4(vec3(at,depth)*2.-1.,1.);
    float span=clamp(length(hit.xyz/hit.w-vW),.05,120.);
    at=mix(at,projectMirror(vW+r*span),.64);
    reach=span;
  }
  float lod=clamp(.11+rough*1.32+smoothstep(11.,85.,distanceToEye)*1.6,0.,3.);
  vec4 reflected=textureLod(tMirror,at,lod);
  vec3 colour=reflected.rgb+sky*(1.-reflected.a);
  colour=mix(colour,sky,reflected.a*(1.-exp(-reach*.00092)));
  return vec4(colour,inside*inFrame(at));
}

// Beyond the mirror's reach, march in view space and bisect a potential
// crossing before sampling. Reject rays that hit the bottom of the creek.
vec4 trace(vec3 dir,vec3 origin){
  vec3 v=(viewMatrix*vec4(dir,0.)).xyz;
  float t=.063,prev=0.;
  for(int i=0;i<33;i++) {
    vec3 q=origin+v*t;
    if(q.z>-.05)break;
    vec4 cp=uProj*vec4(q,1.);
    vec2 s=cp.xy/cp.w*.5+.5;
    if(inFrame(s)==0.)break;
    float z=texture2D(tDepth,s).x;
    float delta=-q.z-lin(z);
    if(delta>0.&&delta<max(.22,t*.31)&&z<1.){
      float a=prev,b=t;
      for(int j=0;j<5;j++){
        float m=(a+b)*.5;
        vec3 test=origin+v*m;
        vec4 u=uProj*vec4(test,1.);
        s=u.xy/u.w*.5+.5;
        float d=lin(texture2D(tDepth,s).x);
        if(d>-test.z)a=m;else b=m;
      }
      return vec4(texture2D(tColour,s).rgb,inFrame(s));
    }
    prev=t;
    t=t*1.205+.086;
  }
  return vec4(0.);
}
void main(){
  vec2 p=vW.xz,uv=gl_FragCoord.xy/uRes;
  vec3 view=vW-cameraPosition;
  float L=length(view);
  view/=L;
  vec3 vp=(viewMatrix*vec4(vW,1.)).xyz;
  vec4 bed=texture2D(tCurrent,vChannel);
  vec2 flow=surfaceCurrent(p,bed,uTime);
  float speed=length(flow),wake=bed.w;
  vec2 patchUV=localUV(p);
  float mask=window(patchUV);
  vec4 wave=texture2D(tWaves,patchUV);
  vec2 dx=vec2(1./float(textureSize(tWaves,0).x),0.);
  vec2 tilt=vec2(waveHeight(patchUV+dx)-waveHeight(patchUV-dx),
                 waveHeight(patchUV+dx.yx)-waveHeight(patchUV-dx.yx));
  tilt*=mask/(2.*dx.x*uDomain.z);

  // Two staggered intervals of advection keep crests moving downstream
  // without stretching indefinitely where velocity changes across a rock.
  float time=mod(uTime,4096.);
  float a=fract(time*.471),b=fract(a+.5),wt=abs(2.*a-1.);
  vec2 p0=p-(a-.5)*flow*2.12, p1=p-(b-.5)*flow*2.12;
  vec2 screen=vec2(length(dFdx(p)),length(dFdy(p)));
  float px=max(.00001,sqrt(screen.x*screen.y));
  tilt+=mask*ringlets(p,flow,px,bed.z);
  if(uRain>0.||uFront.x>=0.)tilt+=rainRings(p,flow,px);
  float gust=vnoise((p-uDrift*.08)*.43);
  float energy=(.35+gust)*(.0032+.009*uWind.z+.0053*speed+.022*wake);
  vec2 ripple=mix(detail(p0,px,time),detail(p1,px,time),wt);
  vec2 gravity=vec2(vnoise(p*.91+time*.28),vnoise(p*1.17-time*.37))-.5;
  tilt+=energy*ripple+.025*gravity*(.59+speed);
  // Measure the channel's grade on the undisplaced strip. Differentiating
  // vW here would add a second, faceted copy of the simulated slopes.
  vec3 datum=vec3(p.x,vDatum,p.y);
  vec3 face=normalize(cross(dFdx(datum),dFdy(datum)));
  if(face.y<0.)face=-face;
  float surface=-vp.z;
  float behind=max(0.,lin(texture2D(tDepth,uv).x)-surface)*L/surface;
  float column=behind*max(.025,-dot(view,face));
  // Surface tension curves the last few millimetres up against rock.
  // Convert the depth gradient from screen pixels back to metres.
  mat2 screenToXZ=mat2(dFdx(p),dFdy(p));
  mat2 xzToScreen=abs(determinant(screenToXZ))>1e-12?inverse(screenToXZ):mat2(0.);
  float edge=min(.046,column);
  vec2 slope=vec2(dFdx(edge),dFdy(edge))*xzToScreen;
  tilt-=slope*(.154*exp(-edge*172.)/max(.09,length(slope)));
  vec3 n=normalize(face-vec3(tilt.x,0.,tilt.y));
  float incidence=clamp(dot(-view,n),0.,1.);
  float fresnel=reflectance(incidence);
  vec3 r=reflect(view,n);
  r.y=max(r.y,.002);
  r=normalize(r);

  // Perspective refraction into the current. Probe the bed along Snell's
  // ray and reject foreground geometry before applying optical depth.
  vec3 refracted=refract(view,n,eta);
  mat2 xzToChannel=mat2(dFdx(vChannel),dFdy(vChannel))*xzToScreen;
  vec2 advance=xzToChannel*refracted.xz/max(.34,-dot(refracted,face));
  float path;
  vec3 localBed;
  float coverage=bedTrace(refracted,path,localBed);
  vec3 bottom=localBed;
  float d=path;
  vec3 substratePoint=vW+refracted*path;
  if(coverage<.999){
    float reach=columnAlong(advance,bed.z,vW.y-vDatum);
    float guess=mix(min(column,reach),reach,smoothstep(.084,.46,column));
    mat3 axes=mat3(viewMatrix);
    vec4 sampleBed=substrate(vp,axes*refracted,axes*face,guess,uv);
    // Retract the ray towards the entry pixel at the edge of the image.
    // Blending the two colours here would duplicate rock silhouettes.
    vec2 at=mix(uv,sampleBed.xy,sampleBed.w);
    vec3 object=viewAt(at,texture2D(tDepth,at).x);
    if(dot(object-vp,axes*face)>-.001){
      at=uv;
      object=viewAt(uv,texture2D(tDepth,uv).x);
    }
    substratePoint=mix((uInvView*vec4(object,1.)).xyz,substratePoint,coverage);
    bottom=mix(texture2D(tColour,at).rgb,localBed,coverage);
    d=mix(sampleBed.z,path,coverage);
  }
  vec3 hit=vW+refracted*d;
  float stone=stoneAt(substratePoint);
  float depth=max(.001,-d*dot(refracted,face));
  float lit=hillShade(vW)*cloudShade(vW)*sunRay(vW,h22(gl_FragCoord.xy+uFrame)*1.7-.85);
  vec3 ambient=pano(vec3(0.,1.,0.),7.);
  vec3 direct=uSunCol*max(.0,uSun.y)*lit;
  float silt=clamp(.081+.65*uWet+.19*vnoise(p*.57)+.37*wake,0.,1.);
  vec3 body=mix(vec3(.0068,.012,.0096),vec3(.017,.0141,.0065),silt)*(direct*.27+ambient*.67);
  // More suspended sediment after rain. Long paths lose both the warm
  // light from the silt and the short wavelengths absorbed by tannins.
  vec3 extinction=mix(vec3(2.54,1.86,2.47),vec3(4.,3.27,5.36),silt);
  vec3 transmit=exp(-extinction*(d+.31*depth));
  vec3 floorColour=texture2D(tColour,uv).rgb;
  // A stone under water loses the hard air-to-rock specular lobe that
  // the opaque pass gives it. Retain highlights at the wetting line.
  float bright=max(bottom.r,max(bottom.g,bottom.b));
  bottom/=1.+smoothstep(.001,.042,depth)*stone*bright*1.8;
  if(px<.052&&d<1.6){
    vec3 under=refract(-uSun,face,eta);
    vec2 source=hit.xz-under.xz*(depth/max(.46,-under.y));
    float focus=mix(caustic(source+p0-p,px,time,depth,energy),
                    caustic(source+p1-p,px,time,depth,energy),wt);
    vec3 deposits=mix(vec3(1.),gravel(hit.xz,px),smoothstep(.051,.19,depth)*(1.-stone));
    bottom*=deposits*mix(1.,focus,.79*lit*(1.-silt));
  }
  vec3 through=bottom*transmit+body*(1.-transmit);

  vec3 sky=pano(r,.48+wake*1.31);
  vec3 reflection=sky;
  float error=abs(dot(uPlane,vec4(vW,1.)));
  float planar=uReflectWeight*(1.-smoothstep(.055,.61,error));
  if(planar>.0001){
    vec4 local=reflected(r,sky,wake,L);
    planar*=local.a;
    reflection=local.rgb;
  }
  if(planar<.999){
    vec4 far=trace(r,vp);
    vec3 reflectedSky=sky*mix(.25,.96,smoothstep(.01,.24,r.y));
    reflection=mix(mix(reflectedSky,far.rgb,far.a),reflection,planar);
  }
  vec3 colour=mix(through,reflection,fresnel);
  vec3 h=normalize(uSun-view);
  float rough=.009+.014*uWind.z+.021*wake+.028*smoothstep(9.,46.,L);
  float nh=max(dot(n,h),0.);
  float alpha2=rough*rough;
  float denom=1.+(alpha2-1.)*nh*nh;
  float D=alpha2/(3.14159*denom*denom);
  float F=reflectance(max(dot(h,-view),0.));
  colour+=uSunCol*min(7.,F*D/max(.15,4.*incidence))*lit;

  // Aerated flecks accumulate in wakes. Keep deep, slow pools mirror-like.
  float white=mix(wake*speed*.13,wave.b,mask);
  float flecks=mix(vnoise(p0*29.),vnoise(p1*29.),wt);
  float foam=smoothstep(.064,.62,white)*smoothstep(.34,.83,flecks+white*.42);
  float wash=smoothstep(.006,.124,white+.064*wake*speed);
  float beads=mix(bubbles(p0,px),bubbles(p1,px),wt);
  foam+=wash*beads*smoothstep(.28,.68,flecks)*(1.-foam);
  colour=mix(colour,(direct+ambient*2.2)*.16,foam*.83);
  float wet=1.-smoothstep(.0001,.011,column);
  colour=mix(colour,floorColour*.55,wet);
  gl_FragColor=vec4(min(colour,vec3(55.)),1.);
}
`

export function waters(ground, sky, common, { quality = 'auto', film = false, seed = 1, maxSize = 8192, prepare } = {}) {
  const scene = new THREE.Scene()
  const { current, parts, samples, paths } = surfaceGeometry(ground, maxSize, seed)
  const uniforms = {
    ...G,
    ...common,
    uFront: sky.uniforms.uFront,
    tPano: { value: sky.pano },
    tCurrent: { value: current },
  }
  const mirror = mirrorPass(uniforms, quality, film)
  const bed = bedPass(ground, uniforms, quality)
  const mt = new THREE.ShaderMaterial({
    uniforms,
    vertexShader: vertex,
    fragmentShader: fragment,
    side: THREE.DoubleSide,
    defines: { BED_PROBES: quality === 'smooth' ? 2 : 3, BED_STEPS: quality === 'high' ? 9 : 6 },
  })
  for (const g of parts) scene.add(new THREE.Mesh(g, mt))
  const waterBeds = [...scene.children]
  const spray = splash(uniforms, waterBeds)
  const waves = wavePatch(uniforms, quality, spray.launch)
  const drift = leafDrift(paths, uniforms, waveSampling)
  if (paths.length) scene.add(drift.mesh)
  if (parts.length) scene.add(spray.mesh)
  const dir = new THREE.Vector3()
  const ray = new THREE.Raycaster()
  function ripple(cam, x, y, floor, listener) {
    if (!waves.active) return false
    ray.setFromCamera({ x, y }, cam)
    ray.far = 20
    const hit = ray.intersectObjects(waterBeds, false)[0]
    if (!hit) return false
    const p = hit.point
    const top = floor(p.x, p.z)
    if (ground.height(p.x, p.z) > p.y - 0.035 || (top > p.y - 0.035 && cam.position.y >= top - 0.05))
      return false
    if (Math.max(Math.abs(p.x - waves.centre.x), Math.abs(p.z - waves.centre.y)) > waves.centre.z * 0.43)
      return false
    waves.disturb(p.x, p.z, 0.58)
    listener?.splash(p.x, p.y, p.z)
    return true
  }
  scene.userData = {
    waves,
    mirror,
    bed,
    uniforms,
    ripple,
    drift,
    spray,
    prepare(rd, opaque, cam) {
      const reach = visibleReach(cam, samples)
      cam.getWorldDirection(dir)
      const dist = Math.min(7.9, (reach?.proximity || 0) + 3.8)
      const x = cam.position.x + dir.x * dist,
        z = cam.position.z + dir.z * dist
      const alpha = rd.getClearAlpha()
      // Alpha distinguishes sky from a black reflected object and a dry
      // texel from a current. The main canvas is normally cleared opaque.
      rd.setClearAlpha(0)
      try {
        drift.mesh.visible = false
        spray.mesh.visible = false
        waves.update(rd, scene, x, z, G.uTime.value, !!reach && reach.proximity < 22)
        spray.update(G.uTime.value)
        if (reach && reach.proximity < 32) drift.move(G.uTime.value, cam)
        bed.render(rd, opaque, cam, reach, dir)
        mirror.render(rd, opaque, cam, reach, prepare)
      } finally {
        rd.setClearAlpha(alpha)
      }
    },
  }
  return scene
}
