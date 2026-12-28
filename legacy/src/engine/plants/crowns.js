import { shelteredLight } from './pigment.js'

// Distant tree views retain colour, coverage, octahedral normal, diffuse
// sky visibility and signed depth. The empty atlas is transparent black,
// so dividing by coverage also works for partially covered mip texels.
export const storeSurface = /* glsl */ `
vec2 packDirection(vec3 n){
  n/=dot(abs(n),vec3(1.));
  vec2 v=n.xz;
  if(n.y<0.)v=(1.-abs(v.yx))*mix(vec2(-1.),vec2(1.),step(0.,v));
  return v*.5+.5;
}
vec4 storeSurface(vec3 normal,float openness){
  // The orthographic eye is three crown radii from its centre. Near and
  // far enclose six radii. The frontmost surface is positive in local Z.
  float relief=clamp(2.-3.*gl_FragCoord.z,0.,1.);
  return vec4(packDirection(normal),openness,relief);
}`
export const viewMath = /* glsl */ `
vec3 capsuleTurn(vec3 p,float a){
  float c=cos(a),s=sin(a);
  return vec3(c*p.x+s*p.z,p.y,c*p.z-s*p.x);
}
varying vec3 vOff,vEyeT;
varying float vFar,vHue;
flat varying vec4 vLay;
#if W_FILM
flat varying vec3 vAnchor;
#endif
`
export const crownVertex = /* glsl */ `
vec3 S=uSize[int(iHow.w+.5)];
float k=iAt.w/S.z;
vec3 mid=iAt.xyz+vec3(0.,S.y*k,0.);
vec3 ey=cameraPosition-mid;
float reach=screenRange(2.*S.x*k*max(1.,iHow.y),iAt.w,uMid);
vFar=distance(cameraPosition,iAt.xyz+vec3(0.,iAt.w*.4,0.))*uMid/reach;
vec3 f=normalize(ey);
vec3 rt=normalize(vec3(f.z,0.,-f.x)+vec3(.0000001,0.,0.)),up=cross(f,rt);
float rad=S.x*k;
vec3 o=(rt*position.x*max(1.,iHow.y)+up*position.y*max(1.,mix(1.,iHow.y,abs(f.y))))*rad;
vec3 transformed=mid+o;
#if W_FILM
// Use the same conservative terrain mask throughout the take.
vAnchor=vec3(0.);
if(uHold){
  vFar=uMid;
  if(iHeld>.5)transformed=vec3(0.,-9999.,0.);
  else if(distance(mid,uFilmEye.xyz)>uFilmEye.w)
    vAnchor=capsuleTurn(uFilmEye.xyz-mid,-iHow.x)/vec3(iHow.y,1.,iHow.y);
}else
#endif
if(vFar<uMid*.86||obscured(mid+vec3(0.,rad,0.),rad*max(1.,iHow.y)))transformed=vec3(0.,-9999.,0.);
vec3 stretch=vec3(iHow.y,1.,iHow.y);
vOff=capsuleTurn(o,-iHow.x)/(stretch*rad);
vEyeT=capsuleTurn(f,-iHow.x)/stretch;
vLay=vec4(iHow.w,iHow.x,rad,iHow.y);
vHue=iHow.z;
`
export const crownFunctions = /* glsl */ `
precision highp sampler2DArray;
uniform sampler2DArray uSeen,uFacing;
uniform float uMid,uViews,uSizePx;
uniform mat4 projectionMatrix;
vec3 unpackDirection(vec2 enc) {
  vec2 v=enc*2.-1.;
  vec3 n=vec3(v.x,1.-abs(v.x)-abs(v.y),v.y);
  n.xz-=clamp(-n.y,0.,1.)*mix(vec2(-1.),vec2(1.),n.xz);
  return normalize(n);
}
// Narrow the crossfade around each switch. The relief reprojects a
// neighbouring view first, so the trunk no longer splits into two images.
vec3 selectView(vec3 f,vec2 jitter,out vec2 cell){
  #if W_FILM
  if(dot(vAnchor,vAnchor)>0.){
    f=normalize(vAnchor);
    jitter=vec2(.5);
  }
  #endif
  vec2 o=(octaAt(f)*.5+.5)*(uViews-1.);
  cell=clamp(floor(o)+step(jitter,smoothstep(.24,.76,fract(o))),0.,uViews-1.);
  return octaDir(cell/(uViews-1.)*2.-1.);
}
`
export const crownPixel = /* glsl */ `
// Work out the filter footprint before any sample is rejected. On
// adjacent views of a sparse treetop it can change by whole mip levels.
vec3 stepX=dFdx(vOff),stepY=dFdy(vOff);
float footprint=max(length(stepX),length(stepY))*uSizePx*.5;
float dz=coverageSample(gl_FragCoord.xy,uFrame);
if(dz<1.-smoothstep(uMid*.88,uMid,vFar))discard;
vec3 f=normalize(vEyeT);
float lod=clamp(log2(max(.001,footprint))-.98,0.,4.25);
// Use separate phases for elevation, azimuth and holes in the foliage.
// Giving every tree its own phase keeps the farther ones visible through
// slits between the leaves at the front of a stand.
float rnd=fract(dz+vHue*.71+vLay.x*.3819);
vec2 cell;
// Give each axis a well-spaced sequence. A harmonic of the alpha
// sample advanced by only .034 per exposure and left a neighbouring
// view dominant for several whole frames when crossing a cell.
vec2 phase=h22(floor(gl_FragCoord.xy)+vec2(87.1*vHue,12.9*vLay.x));
vec2 jitter=fract(phase+uFrame*vec2(.754877666,.569840296));
vec3 d=selectView(f,jitter,cell);
vec3 axis=normalize(vec3(d.z,0.,-d.x)),up=cross(d,axis);
float denom=max(.64,dot(d,f));
vec3 flatPoint=vOff-f*(dot(vOff,d)/denom);
vec2 plane=vec2(dot(flatPoint,axis),dot(flatPoint,up))*.5+.5;
// Leave space for the bilinear footprint in the coarser mip without
// a one-frame jump in the border every time LOD crosses an integer.
float margin=exp2(lod)*1.01/uSizePx;
if(min(plane.x,plane.y)<margin||max(plane.x,plane.y)>1.-margin)discard;
vec3 uv=vec3((cell+plane)/uViews,vLay.x);
vec4 col=textureLod(uSeen,uv,lod);
if(col.a<.011)discard;
vec4 detail=textureLod(uFacing,uv,lod);
float relief=detail.a/max(.001,col.a)-.5;
vec2 shift=vec2(dot(f,axis),dot(f,up))*relief/denom;
if(lod<2.83){
  vec2 corrected=clamp(plane+shift*.87,vec2(margin),vec2(1.-margin));
  vec3 sampleAt=vec3((cell+corrected)/uViews,vLay.x);
  vec4 colour2=textureLod(uSeen,sampleAt,lod);
  // Parallax is reliable inside a branch. Blending with a missing
  // neighbour would instead turn one sprig into two solid outlines.
  float confidence=smoothstep(.13,.8,col.a)*smoothstep(.015,.3,colour2.a)*(1.-smoothstep(1.6,2.83,lod));
  col=mix(col,colour2,confidence);
  detail=mix(detail,textureLod(uFacing,sampleAt,lod),confidence);
}
// Coverage in the atlas measures the area occupied by the shoots. A
// stochastic test integrates fine gaps even when several share a pixel.
float area=col.a*(1.+(1.-col.a)*.29);
if(area<rnd)discard;
detail/=max(.001,col.a);
diffuseColor.rgb=pow(max(vec3(0.),col.rgb/col.a),vec3(2.));
diffuseColor.rgb*=castOfTree(vHue);
float ao=clamp(detail.b,.105,1.);
float elevation=clamp(2.*detail.a-1.,-.98,.98);
vec3 point=flatPoint+f*(elevation/denom);
vec3 q=unpackDirection(detail.rg);
vec3 radial=normalize(point+vec3(0.,.096,0.));
q=normalize(q+radial*.4+vec3(0.,.077,0.));
vec3 crownNormal=capsuleTurn(q/vec3(vLay.w,1.,vLay.w),vLay.y);
crownNormal=normalize(crownNormal);
vec3 offset=capsuleTurn((point-vOff)*vec3(vLay.w,1.,vLay.w),vLay.y)*vLay.z;
vec3 original=cameraPosition-vViewPosition*mat3(viewMatrix);
vec3 canopyPoint=original+offset;
// Writing depth disables early rejection on tile-based GPUs. Only the
// highest setting needs full per-pixel relief in the depth buffer.
#if W_WRITE_DEPTH
vec4 clip=projectionMatrix*vec4(mat3(viewMatrix)*offset-vViewPosition,1.);
gl_FragDepth=clamp(clip.z/clip.w*.5+.5,0.,1.);
#endif
float reachSun=dot(capsuleTurn(radial,vLay.y),uSun);
float exposure=smoothstep(-.83,.71,reachSun);
float outer=mix(.48,1.,ao)*mix(.49,1.07,exposure);
float skyOpen=mix(.42,1.,smoothstep(-.74,.52,radial.y))*mix(.22,1.,ao);
vec3 wLeaf=diffuseColor.rgb*vec3(.92,1.08,.67)*(.31+.41*ao);
`
export const crownLight = /* glsl */ `
reflectedLight.indirectDiffuse*=1.12*skyOpen;
reflectedLight.indirectSpecular*=.046*skyOpen;
reflectedLight.directDiffuse*=outer;
reflectedLight.directSpecular*=.084*outer;
${shelteredLight}
`
