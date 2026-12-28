// Water is a dielectric. Resolve the opaque hit through a layer of water
// before mixing it with the reflected image. Distances here are metres.
export const OPTICS = /* glsl */ `
const float eta=.7502;
float reflectance(float cosI){
  float cosT=sqrt(1.-eta*eta*(1.-cosI*cosI));
  vec2 a=vec2(eta*cosI,eta*cosT), b=vec2(cosT,cosI);
  vec2 r=(a-b)/(a+b);
  return .5*dot(r,r);
}

// The hydraulic field extends under the banks even where the camera
// cannot see the bed. Follow the refracted ray in channel coordinates to
// locate nearby changes of depth, including submerged shoulders of rocks.
float columnAlong(vec2 advance,float start,float rise){
  float a=max(.007,start+rise);
  float probe=a;
  for(int i=0;i<2;i++){
    float target=texture2D(tCurrent,vChannel+advance*probe).z+rise;
    probe=mix(probe,clamp(target,.005,a*1.68+.039),.53);
  }
  return probe;
}

// Trace the refracted ray in camera space. At a probe the depth buffer
// gives the offset along the eye ray. Project this offset on the channel
// normal to estimate the next intersection. Suppress samples above water,
// outside the viewport, and on opposite sides of an occluding boulder.
// xy holds a valid source pixel, z the optical path, w its confidence.
vec4 substrate(vec3 origin,vec3 ray,vec3 up,float depth,vec2 uv){
  float down=max(.34,-dot(ray,up));
  float span=clamp(depth/down,.008,4.);
  vec4 best=vec4(uv,span,0.);
  float t=span;
  float visible=1.;
  for(int i=0;i<BED_PROBES;i++){
    vec3 p=origin+ray*t;
    vec4 clip=uProj*vec4(p,1.);
    if(clip.w<=.001)break;
    vec2 q=clip.xy/clip.w*.5+.5;
    visible=min(visible,inFrame(q));
    if(visible==0.)break;
    float z=lin(texture2D(tDepth,q).r);
    float dt=(z+p.z)*dot(p,up)/(p.z*down);
    float at=t+dt;
    float weight=visible*smoothstep(.001,.027,at)*(1.-smoothstep(.009,.14,abs(dt)));
    if(weight>best.w)best=vec4(q,at,weight);
    if(abs(dt)<.003||at<0.)break;
    t=clamp(t+.81*dt,.006,span*1.46+.17);
  }
  best.z=mix(span,best.z,best.w);
  return best;
}

// A little aerated water catches light in the lee of stones. Render
// individual pinhead bubbles close up and integrate them as they shrink.
float bubbles(vec2 p,float px){
  vec2 cell=p*71.;
  vec2 k=h22(floor(cell));
  vec2 xy=fract(cell)-.5-(k-.5)*.58;
  float radius=.044+.136*k.x*k.x;
  float aa=.022+px*31.;
  float edge=1.-smoothstep(radius-aa,radius+aa,length(xy));
  float mean=3.14159*radius*radius;
  return mix(edge,mean,smoothstep(.0009,.0057,px));
}

// Irregular patches of rounded alluvial gravel over the dark silt. Sample
// at the underwater hit so the ripple distortion moves over fixed stones.
vec3 gravel(vec2 p,float px){
  vec2 q=p*13.8;
  q+=.31*vec2(vnoise(q*.57),vnoise(q*.63+13.));
  vec2 cell=floor(q),f=fract(q);
  float nearest=4.;
  vec2 seed=vec2(0.),local=vec2(0.);
  for(int i=0;i<4;i++){
    vec2 corner=vec2(i%2,i/2);
    vec2 k=h22(cell+corner);
    vec2 d=f-corner-(k-.5)*.66;
    float r=dot(d,d);
    if(r<nearest){nearest=r;local=d;seed=k;}
  }
  float coarse=vnoise(p*2.4);
  float grain=vnoise(p*91.7);
  vec2 axis=normalize(vec2(seed.x-.53,.18+.62*seed.y));
  vec2 at=vec2(dot(local,axis),dot(local,vec2(-axis.y,axis.x)));
  at.x*=.69+.27*seed.y;
  float d=length(at)-(.13+.25*seed.x+.12*(grain-.5));
  float w=.021+min(.49,px*10.);
  float shadow=1.-smoothstep(.038-w,.085+w,d);
  float edge=1.-smoothstep(-w,w,d);
  float face=dot(local,uSun.xz)+.22*(grain-.42)-.16*dot(at,at);
  vec3 tint=mix(vec3(.59,.65,.72),vec3(1.81,1.72,1.48),seed.y*seed.y);
  vec3 pebble=tint*clamp(1.14+2.07*face,.37,1.73);
  vec3 deposit=mix(vec3(1.-.57*shadow),pebble,edge);
  return mix(vec3(1.),deposit,smoothstep(.28,.78,coarse)*(1.-smoothstep(.011,.052,px)));
}

// Approximate focusing of refracted sunlight by the curvature of a band
// of surface waves. The determinant is the change of illuminated area
// from the surface to the bottom. Bound it at folds and soften in silt.
float caustic(vec2 p,float px,float t,float depth,float energy){
  vec2 q=vec2(dot(p,uWind.xy),dot(p,vec2(-uWind.y,uWind.x)));
  q+=.044*vec2(vnoise(p*2.67+t*.17),vnoise(p*3.18-t*.22));
  vec4 k=vec4(52.4,69.5,81.2,101.3);
  vec4 ax=vec4(.436,.952,.304,.658),az=vec4(.9,-.306,-.953,.753);
  vec4 theta=k*(q.x*ax+q.y*az)-sqrt(9.81*k+.000073*k*k*k)*t+vec4(.8,3.5,.9,1.3);
  vec4 curve=-sin(theta)*k*(1.-smoothstep(1.05,3.74,k*px));
  float power=energy*.68*depth*(1.-eta*uSun.y/sqrt(1.-eta*eta*(1.-uSun.y*uSun.y)));
  float xx=dot(ax*ax,curve)*power, zz=dot(az*az,curve)*power;
  float xz=dot(ax*az,curve)*power;
  return 1./max(.27,abs((1.+xx)*(1.+zz)-xz*xz));
}
`
