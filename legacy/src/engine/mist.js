import { CLOUDSHADE } from './shared.js'

// Shadowed in-scattering along the actual path through valley fog and
// precipitation. Integrate closer intervals around the observer, where
// the local cascades and forest canopy resolve separate strips of light.
export const MIST = /* glsl */ `
uniform sampler2D uCeil,tPano,uFarH;
uniform vec3 uEyeAt,uSun,uSunCol;
uniform vec2 uRes,uDrift;
uniform float uFrame,uCeilSpan,uCloudy,uMist,uMistTop,uMistDense,uGroundY,uFarSpan;
uniform vec4 uCloudLayer;
${CLOUDSHADE}
vec3 probe(vec3 d,float l){
  return textureLod(tPano,vec2(atan(d.z,d.x)*.15915494+.5,asin(clamp(d.y,-1.,1.))*.31830989+.5),l).rgb;
}
void main(){
  vec2 uv=(floor(gl_FragCoord.xy)*2.+.5)/uRes;
  float z=texture2D(tDepth,uv).x;
  vec3 d=mat3(uInvView)*viewAt(uv,z);
  float L=length(d);
  d/=L;
  if(z>=1.)L=9000.;
  float M=min(L,1900.);
  if(z>=1.&&uEyeAt.y<uCloudLayer.x)
    M=min(M,(uCloudLayer.x-uEyeAt.y)/max(.0001,d.y));
  float mu=dot(d,uSun),g=.686;
  float ph=.0796*(1.-g*g)/pow(1.+g*g-2.*g*mu,1.5)*.725+.0796*.34;
  ph*=1.-.27*smoothstep(.23,.65,uMist);
  vec3 amb=probe(normalize(vec3(d.x,.12,d.z)),6.)*.32+probe(vec3(0.,1.,0.),7.)*.68;
  // As the disk disappears, falling drops still scatter the brightest
  // part of the lower deck into the sight line facing the light.
  float silver=smoothstep(.78,.993,uCloudLayer.z)*smoothstep(.39,.79,mu);
  amb*=1.+silver*vec3(.34,.29,.19);
  float j=coverageSample(gl_FragCoord.xy,uFrame),T=1.;
  vec3 S=vec3(0.);
  bool rain=uRain>0.||uFront.x>=0.;
  for(int i=0;i<20;i++){
    float f=float(i)*.05;
    float st=(f+.025)*.1*M,t=f*f*M+j*st;
    vec3 p=uEyeAt+d*t;
    float h=p.y-uGroundY;
    float low=0.;
    float q=.000026*exp(-max(h,0.)/260.);
    if(h<110.){
      float floorY=textureLod(uFarH,p.xz/uFarSpan+.5,0.).r;
      float lift=clamp((floorY-uGroundY)*.43,-6.,19.);
      low=exp(-max(h-lift,0.)/uMistTop);
      vec2 layer=p.xz-uDrift*.164;
      float ribbon=vnoise(layer*.0047);
      float w=vnoise(layer*.013+p.y*.021+.725*ribbon)*.42
        +vnoise(layer*.037+p.y*.047-uDrift*.0007)*.21+.37*ribbon;
      q+=uMistDense*uMist*low*smoothstep(.221,.779,w+low*.12)*(1.98+1.51*smoothstep(.24,.65,uMist));
    }
    if(rain){
      // Streaks slant along the same wind as the near droplets.
      vec2 at=p.xz+p.y*vec2(.32,.24);
      float fall=rainfall(at)*(1.-smoothstep(.83,1.12,p.y/uCloudLayer.x));
      vec2 band=(at-uDrift)*.00361;
      float w=.63*vnoise(band)+.37*vnoise(band*4.17+12.);
      // A sheet of rain catches more skylight looking towards the sun.
      // The ridge stays veiled above the much shallower ground fog.
      float forward=smoothstep(.36,.9,mu);
      float ridge=smoothstep(107.,252.,t)*smoothstep(-20.,14.,h)*(1.-smoothstep(75.,168.,h));
      float sheet=.000126+.000836*smoothstep(.236,.647,w);
      sheet*=.248+.752*smoothstep(61.,239.,t);
      q+=fall*(sheet*(1.-.893*smoothstep(270.,622.,t))*(.65+.68*forward)
             +ridge*(.000142+.00244*forward)*(1.-.45*smoothstep(17.,68.,h)));
    }
    float x=exp(-q*st);
    float occlusion=(low>.022&&t<660.&&uMist>.045)?sunRay(p,vec2(j-.5,fract(j*7.1)-.5)):1.;
    vec3 lit=uSunCol*ph*hillShade(p)*cloudShade(p)*occlusion+amb*mix(vec3(.57,.677,.76),vec3(.92,.87,.76),uCloudLayer.z);
    S+=T*(1.-x)*lit;
    T*=x;
  }
  if(z<1.){
    float x=exp(-max(0.,L-43.)*.000061);
    vec3 far=probe(normalize(vec3(d.x,max(d.y,.015)+.02,d.z)),4.);
    S+=T*(1.-x)*mix(far,amb,.48)*vec3(.45,.647,.87);
    T*=x;
  }
  gl_FragColor=vec4(min(S,vec3(40.)),T);
}
`
