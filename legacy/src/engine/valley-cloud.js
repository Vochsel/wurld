// A broken lower cloud bank on a misty morning. Shares the sky texture,
// light direction, world-space wind and depth buffer with the main deck.
// The optional layer is localised, so it can part above the valley floor.
export const VALLEY_CLOUD = /* glsl */ `
uniform vec4 uScud; // horizontal drift origin, coverage, optical scale
const float baseY=162., summitY=413.;
float wetAir(vec3 pt, bool details, float footprint) {
  float h=(pt.y-baseY)/(summitY-baseY);
  if(h<=0. || h>=1.)return 0.;
  vec2 q=pt.xz-uScud.xy-uDrift*.46;
  vec3 p=vec3(q.x-47.*h,pt.y*1.42,q.y+14.*h);
  vec3 broad=textureLod(uVapour,p*.000863,0.).rgb;
  vec3 boil=textureLod(uVapour,p*.002163+vec3(.16,.02,.868),0.).rgb;
  float cap=.185+.586*broad.b+.346*boil.r;
  float low=.027+.105*broad.g+.083*boil.g;
  float rim=smoothstep(0.,.137,h-low)*(1.-smoothstep(cap*.34,cap,h));
  float water=dot(broad,vec3(.37,.093,.54))+dot(boil,vec3(.26,.074,.19));
  float w=.82*(water-.846+uScud.z)-.39*(1.-rim);
  if(w<-.113) return 0.;
  if(details){
    p+=49.*(boil-.5);
    p.y-=uTime*.65;
    float eddy= .58*vapour(p,.0067,footprint)+.27*vapour(p.yzx,.0173,footprint)
                 +.15*vapour(p.zxy,.0461,footprint);
    w+=.327*(eddy-.512);
  }
  return rim*smoothstep(-.048,.17,w);
}
vec4 valleyCloud(vec3 eye, vec3 d, vec3 sun, float j, float pixel, float end) {
  float y=abs(d.y)<.00001?.00001:d.y;
  vec2 range=(vec2(baseY,summitY)-eye.y)/y;
  float a=max(0.,min(range.x,range.y)), b=min(max(range.x,range.y),min(end,2680.));
  if(b<=a)return vec4(0.,0.,0.,1.);
  float mu=clamp(dot(d,sun),-1.,1.);
  float edge=1.26*mie(mu,.692)+.62*mie(mu,-.23);
  vec3 lit=uCloudSun*vec3(1.,.981,.964);
  vec3 diffuse=air(vec3(0.,1.,0.))*1.07+air(normalize(vec3(-sun.x,.35,-sun.z)))*.293;
  float dt=(b-a)/float(CLOUD_STEPS);
  vec3 sum=vec3(0.);
  float through=1.;
  for(int i=0;i<CLOUD_STEPS;i++){
    float t=a+(float(i)+j)*dt;
    vec3 p=eye+d*t;
    float density=wetAir(p,true,t*pixel);
    if(density<.0004)continue;
    float optical=0.;
    for(int k=0;k<4;k++) {
      float s=float(k)+.5;
      optical+=s*wetAir(p+sun*(s*s*13.+2.),false,0.);
    }
    float height=smoothstep(baseY,summitY,p.y);
    float path=optical*uScud.w*.85;
    float scatter=edge*exp(-path)+.079*exp(-.357*path)+.034*exp(-.086*path);
    vec3 colour=lit*scatter*(.68+.32*smoothstep(.0,.42,density))+diffuse*(.24+.39*height);
    float fog=exp(-.00031*t);
    colour=mix(air(vec3(d.x,.16,d.z)),colour,fog);
    float transmit=exp(-density*dt*.041*uScud.w);
    sum+=through*(1.-transmit)*colour;
    through*=transmit;
    if(through<.003)break;
  }
  return vec4(sum,through);
}
`
