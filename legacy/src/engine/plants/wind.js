// A continuous displacement field keeps both ends of every joint together.
// In particular the base of the detailed shoot follows the very same motion
// as the branch bearing it, including during the change of representation.
export const treeBend = /* glsl */ `
vec3 treeBend(vec3 p,float soil) {
  float y=max(0.,p.y-soil);
  float along=dot(p.xz,uWind.xy);
  float phase=along*.064+y*.122;
  float wave=sin(uTime*1.06-phase);
  float gusting=gust(p.xz);
  float bow=y*(.018*gusting+uWind.z*(.006*wave+.0027*sin(uTime*2.43-phase*2.2)));
  float tip=uWind.z*.018*smoothstep(1.,4.7,y);
  vec3 ripple=sin(vec3(4.1,3.45,2.97)*uTime+vec3(p.z,p.x,p.y)*1.28+phase);
  return vec3(uWind.x*bow,0.,uWind.y*bow)+ripple*tip;
}`
