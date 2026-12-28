// Rows 106 and 107 lie between the per-player appearance parameters and
// the first extra forearm frame. Measure relative joint axes after posing.
// Every exposure is independent, including a seek or a shadow-only render.
export function tension(m, data, offset) {
  const axis = (a, i, b, j) => {
    a = offset + 12 * a + i
    b = offset + 12 * b + j
    return data[a] * data[b] + data[a + 4] * data[b + 4] + data[a + 8] * data[b + 8]
  }
  const scale = 1 / Math.max(0.0001, axis(0, 1, 0, 1))
  const dst = offset + 4 * 106
  data[dst] = axis(0, 2, 3, 1) * scale
  data[dst + 1] = axis(0, 0, 3, 1) * scale
  data[dst + 2] = axis(0, 0, 3, 2) * scale
  data[dst + 3] = m.rest[0].t[1] > 0.91 ? 1 : 0
  for (const [i, arm] of [15, 25].entries()) {
    const thigh = i === 0 ? 6 : 10
    data[dst + 4 + i] = 0.704 * ((i === 0 ? 1 : -1) * axis(3, 1, arm, 0) - axis(3, 1, arm, 1)) * scale
    data[dst + 6 + i] = axis(thigh, 2, thigh + 1, 1) * scale
  }
}

// A ridge has a round long side and a sharper valley where the cloth
// doubles back. Return the displacement and its slope in the same pass.
// Unlike a clock-driven noise field the folds stay attached to the pivot.
export const drape = /* glsl */ `
#ifdef TAILORED
vec2 foldLine(float d, float w) {
  float r=clamp(d/w,-6.,6.);
  vec2 v=vec2(r,(r+1.42)*1.4);
  vec2 bell=exp(-v*v)*vec2(1.,-.716);
  return vec2(bell.x+bell.y,-2.*dot(bell,v*vec2(1.,1.4))/w);
}
void gatherFabric(inout vec3 p,inout vec3 n,vec4 ribs,vec4 limbs,float seed) {
  bool front=p.z>.014;
  float side=p.x>=0.?1.:-1.;
  float x=abs(p.x);
  float flex=side>0.?limbs.x:limbs.y;
  float phase=seed*9.79;
  float patchId=floor(uv.x*16.);
  if(part<.5&&patchId<2.){
    float waist=mix(.991,1.029,ribs.w);
    float pit=mix(1.308,1.256,ribs.w);
    float h=p.y-waist;
    float loose=smoothstep(.028,.067,h)*(1.-smoothstep(pit-.067,pit,p.y));
    vec2 radial=normalize(vec2(p.x*.74,p.z-.013));
    float compression=dot(radial,vec2(ribs.y,ribs.x));
    float bias=.47*side*ribs.z;
    float pull=side*ribs.y+.68*flex;
    float across=abs(radial.x);
    float dy=h+.012*compression+.013*pull+.014*sin(radial.x*4.+phase)+.017*radial.y;
    float roll=.31*radial.y-bias;
    float slope=roll*p.x+.021*radial.x;
    float bunched=clamp(.51+.61*compression-.273*pull,0.,1.);
    float gather=.704+.063*across;
    float opening=smoothstep(.01,.103,x);
    // Three diagonal folds move up the side as its shoulder rises.
    vec2 valleys=foldLine(dy-.085-.44*slope,.0123)*(.0091+.0044*bunched);
    valleys+=foldLine(dy-.14+.211*slope-.038*radial.y,.0162)*(.0061+.0026*bunched);
    valleys+=foldLine(dy-.171-.681*slope+.008*sin(phase+radial.y*7.),.01)*.00491;
    vec2 ridge=valleys*loose*gather*clamp(.53+.641*bunched,.396,1.19);
    // The upper panels pull diagonally towards the moving armhole.
    float strut=p.y-pit+.035+(x-.138)*(.55*side*ribs.z-.34)-.041*flex;
    float panel=smoothstep(.035,.128,x)*(1.-smoothstep(.155,.181,x));
    panel*=smoothstep(pit-.158,pit-.046,p.y)*(1.-smoothstep(pit+.014,pit+.094,p.y));
    ridge+=panel*(.0054*foldLine(strut,.014)+.0036*foldLine(strut-.037,.009));
    // Keep both edges of each seam coincident, even where the cut
    // changes from a stitched-in placket to two separate collar leaves.
    float seam=abs(fract(uv.x*16.)-.5);
    float sweep=1.-smoothstep(.333,.478,seam)*smoothstep(pit-.061,pit,p.y);
    ridge*=sweep*mix(1.,opening,smoothstep(pit-.075,pit,p.y));
    p.xz+=radial*ridge.x;
    vec3 gradient=vec3(roll*.59,1.,.28*radial.x);
    n=normalize(n-(gradient-n*dot(n,gradient))*ridge.y*.816);
  }else if(part<.5&&(patchId==2.||patchId==3.)){
    // Compression at the inside of the sleeve stops above the ribbing.
    float u=(fract(uv.x*16.)-.01)/.98*6.283185;
    float angle=patchId==3.?-u:u;
    float sleeve=uv.y;
    float strength=smoothstep(.011,.209,sleeve)*(1.-smoothstep(.558,.758,sleeve));
    float fold=sleeve-.319-.098*cos(angle+.92*flex)-.097*flex;
    vec2 ridge=.0031*foldLine(fold,.047)+.00254*foldLine(fold-.116-.068*sin(angle-.3),.046);
    ridge*=strength*(.93+.43*flex);
    p+=n*ridge.x;
    vec3 axis=vec3(.718*side,-.696,0.);
    n=normalize(n-(axis-dot(axis,n)*n)*ridge.y*3.11);
  }else if(part>2.5&&part<3.5&&p.y<.636&&p.y>.292&&uv.y>.015) {
    float bend=smoothstep(.01,.812,abs(side>0.?limbs.z:limbs.w));
    float y=p.y-.5;
    float rear=1.-smoothstep(-.047,.051,p.z+mix(-.013,.032,ribs.w));
    float line=y+.015*bend+.043*sin(x*11.56+phase);
    float stretch=smoothstep(.012,.076,uv.y)*(1.-smoothstep(.085,.13,abs(y)));
    vec2 ridge=.00786*foldLine(line-.034,.0131)+.00487*foldLine(line+.022,.0137);
    ridge*=stretch*rear*bend;
    p.z-=ridge.x;
    n=normalize(n-vec3(.152*side,1.,0.)*ridge.y*.73);
  }
}
#endif
`
