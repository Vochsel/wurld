// Linear leaf reflectance. The shoot texture carries pigment, the branch
// tint carries the age of the growth and a whole tree shares a warm or
// cool cast. Keep the live geometry, small prints and atlas in agreement.
const reflect = [2.86, 2.51, 8.37]
const cool = [0.804, 0.837, 1.049],
  warm = [1.296, 1.134, 0.951]
export function leafTint(out, t) {
  return out.setRGB(
    reflect[0] * (cool[0] + (warm[0] - cool[0]) * t),
    reflect[1] * (cool[1] + (warm[1] - cool[1]) * t),
    reflect[2] * (cool[2] + (warm[2] - cool[2]) * t),
  )
}
export const pigment = /* glsl */ `
const vec3 leafReflectance=vec3(${reflect});
vec3 castOfTree(float hue){
  return mix(vec3(${cool}),vec3(${warm}),hue);
}
`

// Resolve normals in the axes of a print. Its V coordinate runs down the
// texture. The painted normal sheet, like the shoot, has Y towards the tip.
export const perforatedSurface = /* glsl */ `
vec3 shootNormal(vec3 n,vec3 point,vec2 uv,vec2 packedXY){
  vec3 dx=dFdx(point),dy=dFdy(point);
  vec2 du=dFdx(uv),dv=dFdy(uv);
  vec3 bx=dx*dv.y-dy*du.y,by=dx*dv.x-dy*du.x;
  float area=du.x*dv.y-du.y*dv.x;
  float scale=sign(area)*inversesqrt(max(max(dot(bx,bx),dot(by,by)),1.e-22));
  vec2 q=packedXY*2.-1.;
  return normalize(n+scale*(q.x*bx+q.y*by)*.87);
}
`

// Rain light arrives through the gaps above a crown. The irradiance
// measured in the open would otherwise light every side of every leaf
// like an unobstructed lawn, including those under dense foliage.
export const shelteredLight = /* glsl */ `
  float cover=smoothstep(.19,.68,uDeck);
  vec3 bounce=reflectedLight.indirectDiffuse;
  float energy=dot(bounce,vec3(.23,.66,.11));
  float shelter=.281+.182*(1.-smoothstep(.045,.24,energy));
  vec3 wet=bounce*vec3(1.,.96,1.15)*shelter;
  float brightness=dot(wet,vec3(.23,.66,.11));
  wet=mix(wet,vec3(brightness),.137);
  reflectedLight.indirectDiffuse=mix(bounce,wet,cover);
  reflectedLight.indirectSpecular*=1.-.64*cover;
`

// Skylight incident on the reverse face diffuses through the leaf.
// The solar component is evaluated separately in the shared sun shader.
export const throughSky = /* glsl */ `
  #if defined(USE_ENVMAP) && defined(ENVMAP_TYPE_CUBE_UV)
    reflectedLight.indirectDiffuse+=wLeaf*getIBLIrradiance(-geometryNormal)*(.59*RECIPROCAL_PI);
  #endif
  ${shelteredLight}
`
