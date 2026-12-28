// Elongated, broken fissures wrap around the vascular axis. The larger
// patches of peeling bark and lichen are sampled in 3D across forks.
export const barkFragment = /* glsl */ `
uniform highp sampler3D uMineral;
uniform float uBarkStyle;
varying vec3 vTreeP;

vec2 fissure(vec2 p) {
  vec2 root=floor(p), f=fract(p);
  vec2 best=vec2(6.);
  for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
    vec2 d=vec2(x,y);
    vec2 q=d-f+.13+.74*h22(root+d);
    float l=dot(q,q);
    if(l<best.x)best=vec2(l,best.x);
    else best.y=min(l,best.y);
  }
  return vec2(sqrt(best.y)-sqrt(best.x),sqrt(best.x));
}
vec4 rind(vec3 p,vec2 uv,vec3 c){
  vec3 q=p*.041;
  vec2 silk=texture(uMineral,q).rg;
  vec2 peel=texture(uMineral,p*vec3(.171,.089,.166)).rg;
  vec2 fine=texture(uMineral,p*.789).rg;
  vec2 dust=texture(uMineral,p*3.73).rg;
  vec2 dotty=texture(uMineral,p*7.14).rg;
  vec2 warp=uv;
  warp.x+=.039*vnoise(uv*vec2(8.1,3.1))+.009*peel.g+.004*fine.g;
  warp.y+=.064*vnoise(uv*vec2(4.7,6.1))+.015*peel.r;
  // A wandering run of fibres breaks up the polygon boundaries.
  float fibrous=vnoise(warp*vec2(49.1,7.13))+.47*vnoise(warp*vec2(133.,19.));
  warp.x+=.016*(fibrous-.71);
  vec2 f=fissure(warp*vec2(24.1,6.9));
  float grainLine=vnoise(warp*vec2(91.,8.4));
  float fineCrack=smoothstep(.685,.866,.56*grainLine+.44*grainLine*grainLine+.21*fine.r);
  float grain=vnoise(warp*vec2(137.,39.));
  float crack=f.x+.103*(grain+fine.x-1.)+.071*(fibrous-.6);
  float skin=smoothstep(.4,.59,.51*silk.g+.29*peel.g+.16*fine.g+.08*dust.g);
  float open=mix(.118,.036,uBarkStyle);
  float groove=(1.-smoothstep(.004,open,crack))*smoothstep(.31,.62,.65*fine.g+.35*peel.r);
  float ridge=.58*vnoise(warp*vec2(47.,8.3))+.42*vnoise(warp*vec2(74.,20.2));
  float knurl=ridge+.41*(1.-f.y)+.35*(grain-.5);
  float light=1.-smoothstep(.017,.073,length(fwidth(p)));
  float scale=(1.-.86*uBarkStyle)*light;
  float h=.016*(peel.g-.5)+.005*(fine.r-.5)+.0014*(dust.r-.5);
  h+=.008*(knurl-.54)*scale-.0047*groove*scale-.0021*fineCrack*scale+.0021*grainLine*scale;
  // Pale exfoliating bark on gums, dark lichens in protected crevices.
  vec3 gum=mix(vec3(.174,.116,.077),vec3(.50,.47,.368),skin);
  vec3 base=c*mix(vec3(.58,.59,.64),vec3(1.17,1.22,1.29),skin);
  base=mix(base,gum,smoothstep(.64,.97,uBarkStyle)*.93);
  float chips=.51*peel.r+.24*fine.g+.18*dust.g+.07*dotty.r;
  float lichen=smoothstep(.56,.635,chips);
  float moss=smoothstep(.48,.58,1.-chips+.14*silk.r-.15)*(1.-uBarkStyle);
  base=mix(base,vec3(.202,.205,.154)*(1.15-chips*.43),lichen*(.66-.54*uBarkStyle));
  base=mix(base,vec3(.019,.031,.009),moss*.47);
  base*=max(.18,1.+.56*(dust.x-.5)+.72*(fine.r-.5)+.48*(peel.g-.5)+.48*(dotty.g-.5));
  float patches=smoothstep(.57,.714,.26*peel.r+.21*dust.r+.44*fine.g+.19*silk.r);
  base=mix(base,vec3(.18,.19,.138)*(1.-.61*dotty.g),patches*(1.-uBarkStyle)*.81);
  base*=1.+(.23*(knurl-.54)+.29*(grain-.5)-.39*groove-.28*fineCrack+.19*(fibrous-.7))*scale;
  return vec4(base,h*light);
}`
export const barkBump = /* glsl */ `
  vec3 dpX=dFdx(-vViewPosition),dpY=dFdy(-vViewPosition);
  vec3 a=cross(dpY,normal),b=cross(normal,dpX);
  float det=dot(dpX,a);
  vec3 slope=a*dFdx(bk)+b*dFdy(bk);
  vec3 grad=sign(det)*slope/max(1.e-10,abs(det));
  normal=normalize(normal-grad*.89/(1.+.36*length(grad)));
`
