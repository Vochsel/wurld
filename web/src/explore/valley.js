// Continue the clipped leaves with groups of shoots at successive scales.
// The band limit is a pixel footprint in metres, so a telephoto view keeps
// detail. The two coarse layers are fixed to elevation and world position.
// Use the same filtered texture and local tangent frame as the nearer turf.
export const fieldRelief = /* glsl */ `
  float pasture = grass*(1.-trim)*(1.-wood)*(1.-.85*lawn);
  float turf = grass*(1.-.74*kg)*(1.-.38*trim)*(1.-floor_);
  float area = max(length(planeX),length(planeY));
  float tufts = 1.-smoothstep(.18,1.7,area);
  tn.xy *= tufts;
  if(turf>.001 || pasture>.001) {
    vec2 rise=vec2(dot(-n.xz,planeX),dot(-n.xz,planeY))/max(n.y,.42);
    vec2 axis=vec2(.38,1.22);
    vec2 stubble=p+axis*w.y;
    vec4 fieldBand=textureGrad(uSward,vec3(stubble*.0031,1.),
      (planeX+axis*rise.x)*.0031,(planeY+axis*rise.y)*.0031);
    mat2 rot=mat2(.619,.785,-.785,.619);
    vec2 contour=rot*(p+vec2(1.46,-.52)*w.y);
    vec2 scale=vec2(.0116,.026);
    vec4 tuftsBand=textureGrad(uSward,vec3(contour*scale+.16*fieldBand.rb,1.),
      (rot*(planeX+vec2(1.46,-.52)*rise.x))*scale,
      (rot*(planeY+vec2(1.46,-.52)*rise.y))*scale);
    vec2 stands=tuftsBand.gr-.5;
    vec2 folds=fieldBand.ag-.5;
    float fieldTint=(.57*stands.x+.29*stands.y+.14*folds.x);
    float vigour=smoothstep(.22,.78,.41*fieldBand.r+.31*fieldBand.b+.28*big
      +.25*fieldTint-.26*dot(n.xz,vec2(.61,-.79)));
    float straw=smoothstep(.37,.78,.45*fieldBand.a+.32*tuftsBand.a+.23*midn-.24*(vigour-.5));
    vec3 summer=mix(vec3(.147,.107,.049),vec3(.045,.097,.023),vigour);
    c=mix(c,mix(summer,vec3(.191,.153,.076),.53*straw),.56*pasture*(1.-.61*uWet));
    c*=1.+turf*(.66*fieldTint+.27*folds.y+.36*(tuftsBand.b-.5));
    tn.xy+=turf*(.25*stands*(1.-smoothstep(.85,3.5,area))+.29*folds);
    // Dark pockets at the foot of ridges, scattered dry grass on crests.
    c*=1.+pasture*(.63*folds.x+.17*fieldTint+.33*straw-.14);
  }
`

// Moisture follows low land. A thin suspended layer also catches side
// light above the floor of the valley. Heights refer to the survey, so a
// climb reveals the folds in the terrain without fog following the camera.
export const hangingMist = /* glsl */ `
      float basin=exp(-max(0.,h-lift*1.65)/36.);
      float bank=smoothstep(.29,.73,ribbon*.74+w*.26+.06*low);
      q+=basin*bank*(.000086+.00028*min(.55,uMist))
        *(.32+.68*(1.-smoothstep(.15,.64,uSun.y)))*smoothstep(35.,265.,t);
`
