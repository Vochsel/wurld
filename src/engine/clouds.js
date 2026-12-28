import { VALLEY_CLOUD } from './valley-cloud.js'

// Vapour, ice and lighting in world metres. The sun map, reflection probe
// and camera all query this same field. The camera gets the finest erosion.
export const CLOUDS = /* glsl */ `
uniform sampler2D uWeatherMap;
uniform vec2 uFront;
// The advancing edge is thicker on the upwind side of the valley.
// Reverse the gradient at its trailing edge. It vanishes smoothly in
// the dry interval and under a full deck.
float bankAt(vec2 p){
  float b=uCloudLayer.z;
  if(uFront.x<0.||b<=0.||b>=1.)return b;
  float axis=dot(p,vec2(.8,.6))*.000613;
  return clamp(b+(uFront.x<48.?-1.:1.)*axis/(1.+abs(axis))*1.58*b*(1.-b),0.,1.);
}
// Intersections with the two shells. Writing the discriminant in terms
// of height above the eye retains precision near the cloud base.
vec2 layerSpan(float eye,float y){
  float a=uCloudLayer.x-eye, b=a+uCloudLayer.y;
  float r=eR+eye, c=y*r, top=c*c+b*(2.*r+b);
  if(top<=0.)return vec2(0.);
  float near=max(0.,-c-sqrt(top)), far=-c+sqrt(top);
  float base=c*c+a*(2.*r+a);
  if(a>0.){
    if(y<0.)return vec2(0.);
    near=-c+sqrt(base);
  }else if(y<0.&&base>0.)far=-c-sqrt(base);
  return vec2(near,min(57000.,far));
}

// Adjacent rays sample different distances. Implicit texture gradients
// would blur their outlines. Set the filter from the actual ray width.
float vapour(vec3 p,float scale,float width) {
  return textureLod(uVapour,p*scale,log2(max(1.,width*scale*48.))).g;
}
float cloudAt(vec3 p,bool fine,float width){
  float h=(p.y-uCloudLayer.x)/uCloudLayer.y;
  if(h<=0.||h>=1.)return 0.;
  vec2 q=p.xz-uDrift;
  vec4 system=textureLod(uWeatherMap,q/64000.+vec2(297.,287.)/512.,0.);
  float c=smoothstep(.651-uCover*.48,.839-uCover*.48,system.r);
  float bank=bankAt(p.xz);
  if(c<=0.&&bank<=0.)return 0.;

  // Broad, almost level condensation base. Tops of taller cells spread
  // downwind. In a rain band, ragged scud hangs under the continuous deck.
  vec3 v=vec3(q.x,p.y,q.y)-h*vec3(210.,0.,153.);
  vec3 billow=textureLod(uVapour,v*vec3(.000315,.000394,.000315),0.).rgb;
  float b=billow.r*.68+billow.g*.32;
  float lift=.091*smoothstep(.39,.79,system.g)*(1.-bank);
  float top=.035+.435*c+.43*system.g+.066*billow.b+lift;
  float low=.018+.046*system.a+.018*billow.b+bank*(.103-.17*b);
  float base=smoothstep(0.,.057,h-low);
  float rolls=1.-smoothstep(.27*top,top,h);
  float plume=(.072*billow.b+.043*system.g-.046)*(1.-bank);
  float cumulus=(.97*b+.023+.18*billow.b)*rolls-.833+.497*c+plume;
  float drift=.24+.48*b+.27*system.b+.15*system.a;
  float stratus=drift*smoothstep(.005,.33,h+.18*(b-.5))*(1.-smoothstep(.42,.91,h))-1.037+bank*.74;
  float d=max(cumulus,stratus)*base-.157*(1.-base);
  if(d<=-.045)return 0.;

  // Erode the boundary at several scales, retaining broad, well defined
  // lobes inside it. The smallest cells rise slowly through the larger ones.
  v+=vec3(103.,89.,108.)*(billow-.5);
  float cut=vapour(v+250.,.00119,width);
  d-=(.565-cut)*.478*(1.-d);
  if(fine&&d>-.035){
    v.y-=uTime*1.19;
    float erosion=.59*vapour(v.yzx,.00298,width)+.28*vapour(v,.00671,width)
      +.13*vapour(v.zxy,.0149,width);
    d-=(.549-erosion)*.348*(1.-d);
  }else d-=.025;
  return smoothstep(0.,.226,d);
}
// Integrate optical depth toward the sun. The short steps next to the
// sample resolve small caps casting shadows on their neighbours.
float lightDepth(vec3 p,vec3 sun){
  float optical=0.;
  for(int i=0;i<5;i++){
    float k=float(i)+.5;
    float d=30.*k*k+5.;
    optical+=cloudAt(p+sun*d,false,11.+d*.049)*k;
  }
  return optical*.822;
}
vec4 clouds(vec3 eye,vec3 d,vec3 sun,vec3 sky,float j,int steps,float pixel,float limit){
  vec2 interval=layerSpan(eye.y,d.y);
  float t0=interval.x,t1=min(interval.y,limit);
  if(t0>=t1||uCover<=0.)return vec4(0.,0.,0.,1.);
  t1=min(t1,t0+14200.);
  float st=(t1-t0)/float(steps),T=1.,mu=clamp(dot(d,sun),-1.,1.);
  vec3 sum=vec3(0.);
  float depth=0.;
  vec3 lit=uCloudSun;
  vec3 amb=air(vec3(0.,1.,0.))*1.57+air(normalize(vec3(-sun.x,.29,-sun.z)))*.53;
  float ph=mie(mu,.66)*.69+mie(mu,-.24)*.31;
  float multi=mie(mu,.31);
  for(int i=0;i<steps;i++){
    float dist=t0+(float(i)+j)*st;
    vec3 p=eye+d*dist;
    p.y+=dot(d.xz,d.xz)*dist*dist/(2.*eR);
    float q=cloudAt(p,true,dist*pixel);
    if(q>.002){
      float o=lightDepth(p,sun);
      // Forward scattering produces the silver edge. Subsequent bounces
      // lose their preferred direction and penetrate the shaded interior.
      float L=3.14*ph*exp(-o)+.87*multi*exp(-o*.347)+.044*exp(-o*.084);
      float h=(p.y-uCloudLayer.x)/uCloudLayer.y;
      float powder=.68+.32*smoothstep(.021,.63,q);
      vec3 col=lit*L*powder+amb*(.123+.48*h);
      float bank=bankAt(p.xz);
      if(bank>.001){
        vec2 cell=textureLod(uWeatherMap,(p.xz-uDrift)/64000.+vec2(297.,287.)/512.,0.).ba;
        float thickness=clamp(.84*cell.x+.57*cell.y-.183,0.,1.);
        vec3 tint=mix(vec3(.647,.813,.99),vec3(.84,.905,.965),smoothstep(.74,.98,bank));
        vec3 diffuse=tint*dot(lit,vec3(.017,.039,.008));
        float blanket=smoothstep(.72,.98,bank);
        diffuse*=.538+.456*blanket;
        float weight=mix(thickness,smoothstep(.131,.912,thickness),.91*blanket);
        float subsurface=.026+.81*pow(1.-weight,2.)+1.02*h+.72*exp(-.317*o)+.057*(1.-q);
        float glare=.52*smoothstep(.47,.98,mu);
        float relief=clamp(1.+.56*(subsurface-.93),.72,1.16);
        subsurface*=mix(1.,relief*(.839+glare),blanket);
        col=mix(col,diffuse*(subsurface+.084*blanket)+amb*.015,smoothstep(.12,.578,bank));
      }
      float x=exp(-q*st*.0123);
      sum+=T*(1.-x)*col;
      depth+=T*(1.-x)*dist;
      T*=x;
      if(T<.005)break;
    }
  }
  float reach=depth/max(.0001,1.-T);
  float bank=bankAt(eye.xz+d.xz*reach);
  float light=exp(-reach*.000051*(1.+uHaze*.38)*(1.-.57*bank))*(1.-smoothstep(35000.,57000.,reach));
  float horizon=.71+1.13*smoothstep(.72,.98,bank);
  vec3 haze=mix(sky,vec3(.824,.911,.975)*dot(lit,vec3(.022,.047,.011))*horizon,smoothstep(.1,.624,bank));
  vec3 scatter=mix(haze*(1.-T),sum,light);
  // Long, nearly horizontal paths pick up light from openings around
  // the lower deck. A thicker bank crossing overhead shades the base.
  if(bank>.72){
    float gap=1.-smoothstep(.103,.369,d.y);
    float across=smoothstep(.16,.884,mu);
    vec2 streak=(eye.xz+d.xz*min(8600.,reach)-uDrift)/64000.;
    vec2 field=textureLod(uWeatherMap,streak+vec2(.58,.56),0.).gb;
    float mass=.38*field.x+.62*field.y;
    float silver=gap*(.25+1.01*across)*(.36+mass);
    // Below a full layer the thicker base darkens before opening out
    // to the brighter light seen between rain curtains at the horizon.
    float low=smoothstep(.105,.307,d.y)*(1.-smoothstep(.38,.72,d.y));
    float shade=.691+.716*smoothstep(.328,.642,mass);
    float under=.14+.469*across;
    shade*=1.-low*under+.17*smoothstep(.44,.74,d.y);
    silver*=1.+.69*(1.-low);
    scatter*=mix(vec3(1.),vec3(.935,.987,1.107)*(shade+silver),smoothstep(.72,.993,bank));
  }
  return vec4(scatter,T);
}

// The ice layer occupies a much larger shell than the local cloud bank.
// Warp its filaments in their own wind frame before projecting them.
vec3 highClouds(vec3 eye,vec3 sky,vec3 d,vec3 sun){
  if(d.y<=0.||uCloudLayer.w<=0.)return sky;
  float bank=smoothstep(.18,.69,bankAt(eye.xz+d.xz*3200.));
  sky=mix(sky,sky*vec3(1.31,.72,.492),bank*smoothstep(.13,.491,d.y));
  float alt=max(.01,1.-eye.y/8600.);
  float v=alt/sqrt(d.y*d.y+.0029*alt);
  vec2 p=mat2(.819,-.574,.574,.819)*(d.xz*v+eye.xz*.000116-uDrift*.00025);
  float field=fbm3(p*vec2(1.09,.86)+.67);
  float eddy=fbm3(p*vec2(1.58,1.71)+4.1);
  p.y+=.195*eddy+.103*field;
  float ice=fbm3(p*vec2(4.6,9.21)+vec2(.8*eddy,0.));
  float streak=fbm3(p*vec2(9.9,42.)+vec2(field,.67*ice));
  float silk=fbm3(p*vec2(21.,98.)+vec2(.1*streak,field));
  float a=smoothstep(.448,.735,ice*.337+streak*.247+silk*.145+field*.271);
  a*=.087*exp(-v*.118)*smoothstep(.035,.16,d.y)*uCloudLayer.w*smoothstep(.4,.716,field);
  vec3 c=uIceSun*(.213+.33*pow(max(0.,dot(d,sun)),5.));
  return mix(sky,sky*.72+c,a);
}

vec3 solarDisc(vec3 d,vec3 sun){
  float a=clamp(dot(d,sun),0.,1.);
  if(a<.972)return vec3(0.);
  float core=smoothstep(.999984,.999994,a)*260.;
  return uDiscSun*(1.-smoothstep(.36,.82,uCloudLayer.z))*(core+.87*pow(a,19600.)+.071*pow(a,489.));
}

// For a mirror or a window that cannot read the main camera's volume.
vec3 wholeSky(vec3 eye,vec3 d,vec3 sun,float j,int steps){
  vec3 sky=highClouds(eye,air(d),d,sun);
  vec4 k=clouds(eye,d,sun,sky,j,steps,.003,57000.);
  return (sky+solarDisc(d,sun))*k.a+k.rgb;
}
`

// March one ray per 2×2 footprint containing sky. Behind a leaf, use
// only rays that also saw sky. This keeps canopy silhouettes full size.
export const CLOUD_VIEW = /* glsl */ `
uniform vec3 uEyeAt,uSun;
uniform vec2 uRes;
uniform float uFrame,uAtlas;
uniform mat4 uProj;
${VALLEY_CLOUD}
void main(){
  vec2 p=floor(gl_FragCoord.xy)*2.;
  vec2 uv=(p+.5)/uRes, step=1./uRes;
  float z=max(max(texture2D(tDepth,uv).x,texture2D(tDepth,uv+step).x),
    max(texture2D(tDepth,uv+vec2(step.x,0.)).x,texture2D(tDepth,uv+vec2(0.,step.y)).x));
  if(z<1.&&((uEyeAt.y<uCloudLayer.x&&uScud.w<=0.)||uAtlas>0.)){
    gl_FragColor=vec4(0.,0.,0.,-1.);
    return;
  }
  vec3 ray=normalize(viewAt((p+1.)/uRes,1.));
  vec3 d=mat3(uInvView)*ray;
  float limit=z<1.?lin(z)/max(.001,-ray.z):57000.;
  // Shuffle the axial sample separately from projection and foliage tests.
  float j=coverageSample(gl_FragCoord.yx+vec2(59.,4.),uFrame);
  float pixel=2./(uRes.y*uProj[1][1]);
  gl_FragColor=clouds(uEyeAt,d,uSun,air(d),j,CLOUD_STEPS,pixel,limit);
  if(uScud.w>0.){
    vec4 veil=valleyCloud(uEyeAt,d,uSun,j,pixel,limit);
    gl_FragColor=gl_FragColor*veil.a+vec4(veil.rgb,0.);
  }
}
`

export const CLOUD_FILTER = /* glsl */ `
uniform sampler2D tCloud;
uniform float uAtlas,uFarSpan;
// Looking down beyond the finite survey, aerial perspective takes
// over. Extend only broad colours of ground, air and cloud shadow.
vec3 distantAir(vec3 d,vec3 sky){
  if(d.y>=0.||uEyeAt.y<145.)return sky;
  float range=min(42000.,uEyeAt.y/(-d.y));
  vec2 at=uEyeAt.xz+range*d.xz;
  vec4 cover=textureLod(uWeatherMap,(at-uDrift)/64000.+vec2(297.,287.)/512.,0.);
  float shade=1.-.49*smoothstep(.665-.48*uCover,.798-.48*uCover,cover.r);
  vec3 land=vec3(.018,.024,.009)*uCloudSun*(.17+.71*shade)*smoothstep(-.028,.58,uSun.y);
  vec3 airlight=mix(air(normalize(vec3(d.x,.256,d.z)))*vec3(.64,.73,.835),sky*vec3(.242,.307,.371),.62);
  float w=fbm3(at*.00154-uDrift*.000059);
  float scatter=1.-exp(-range*(.000036+.000069*w)*(1.+.56*uCloudLayer.z));
  vec3 far=mix(land*(.57+.88*w),airlight,scatter);
  return mix(sky,far,smoothstep(145.,940.,uEyeAt.y)*(1.-smoothstep(5300.,32000.,range)));
}
vec4 cloudPixel(){
  vec2 uv=gl_FragCoord.xy*.5-.5;
  ivec2 centre=ivec2(floor(uv+.5)),last=textureSize(tCloud,0)-1;
  float weight=0.;
  vec4 sum=vec4(0.);
  for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
    ivec2 at=centre+ivec2(x,y);
    vec4 s=texelFetch(tCloud,clamp(at,ivec2(0),last),0);
    vec2 delta=uv-vec2(at);
    float k=max(0.,1.-.66*dot(delta,delta));
    float w=s.a<0.?0.:k*k;
    sum+=s*w;
    weight+=w;
  }
  return sum/max(.001,weight);
}
`
