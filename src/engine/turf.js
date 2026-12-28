// This is sampled both by the terrain and by each standing tuft. The same
// root always sees the same irrigation, stress, traffic and mowing direction.
// World units are metres. No field here depends on frame number or eye height.
export const TURF = /* glsl */ `
precision highp sampler2DArray;
uniform sampler2DArray uSward;
uniform sampler2D uRootSoil;
uniform vec3 uRootOrigin;
uniform vec3 uOpening;
uniform float uWet;
uniform vec3 uMarkOrigin;
vec2 pressure(vec2 p){
  vec2 uv=(p-uMarkOrigin.xy)*uMarkOrigin.z;
  float r=length(uv);
  if(uMarkOrigin.z==0.||r>=.49)return vec2(0.);
  vec2 d=textureLod(uSward,vec3(uv+.5,3.),0.).rg;
  return (d*255.-128.)/127.*(1.-smoothstep(.37,.49,r));
}
float rootShadow(vec2 p){
  vec2 uv=(p-uRootOrigin.xy)*uRootOrigin.z+.5;
  float r=length((p-cameraPosition.xz)*uRootOrigin.z);
  return textureLod(uRootSoil,uv,0.).r*(1.-smoothstep(.23,.34,r));
}
vec4 maintenance(vec2 p) {
  return max(abs(p.x),abs(p.y))<383.?textureLod(uSward,vec3(p/768.+.5,0.),0.):vec4(.5,.5,0.,1.);
}
vec4 fibres(vec2 p){
  #ifdef W_BLADE
    return textureLod(uSward,vec3(p,1.),0.);
  #else
    return texture(uSward,vec3(p,1.));
  #endif
}
vec3 uncut(float large,float medium,float lawn) {
  float sun=smoothstep(.24,.76,.55*large+.45*medium);
  vec3 pasture=mix(vec3(.038,.072,.019),vec3(.136,.141,.047),sun);
  pasture=mix(pasture,vec3(.193,.165,.079),smoothstep(.61,.86,medium)*.65);
  vec3 rough=mix(vec3(.032,.059,.016),vec3(.075,.113,.024),sun);
  return mix(pasture,rough,lawn);
}
vec3 fairway(float large,float medium) {
  return mix(vec3(.043,.081,.017),vec3(.108,.151,.033),smoothstep(.133,.868,large*.58+medium*.42));
}
vec3 teeGrass(float medium) {
  return mix(vec3(.042,.074,.015),vec3(.096,.138,.027),medium);
}
vec3 putting(float large,float medium) {
  return mix(vec3(.057,.092,.026),vec3(.116,.154,.054),medium*.65+large*.35);
}
// A bunker boundary includes its turf lip. Sand slumps clear of steep
// faces. Keep the trimmed grass on that shoulder right down to the edge.
float sandEdge(float d,float up){
  return d+.181+.728*smoothstep(-.051,.287,1.-up);
}
struct Turf {
  float broad, middle, strength, dry, wear, thatch, fold, tuft, speck, stripe, lane, direction;
  float fill, tear, stand, moisture;
  vec3 tone;
};
// Below a few millimetres of water the cut ends and thatch are still
// exposed. Reconstruct that boundary in world space on both the blades
// and the soil. Filter the continuous depths before thresholding.
struct Runoff { float pool,stream,damp; vec2 direction; };
Runoff pooled(vec2 p,Turf field,float green,float cut,float tee,float paved,float rain,float up){
  if(uWet<=.52||max(abs(p.x),abs(p.y))>=379.)return Runoff(0.,0.,0.,vec2(0.));
  vec2 warp=.97*(vec2(field.fold,field.middle)-.5)+.49*(vec2(field.tuft,field.stand)-.5);
  // Each half of the course has a shared one-cell border on both axes.
  vec2 q=p+warp;
  vec2 side=step(vec2(0.),q);
  vec2 uv=(q+383.-382.*side)/384.;
  vec4 cell=textureLod(uSward,vec3(uv,4.+side.x+2.*side.y),0.);
  vec2 water=cell.rg*vec2(127.5,255.)*smoothstep(.52,.98,uWet);
  float shower=smoothstep(.0,.61,rain);
  // Water sitting in a depression survives the end of the shower.
  // The moving sheet is fed by rain and dies back much more quickly.
  float head=water.x*(.61+.343*shower);
  float relief=.7*(field.fold-.5)+.53*(field.stand-.5)+.52*(field.tuft-.5)+.39*(field.speck-.5);
  float height=mix(mix(76.,54.,cut),43.,green)+22.*tee;
  float sill=mix(height,20.,paved)*(1.+.84*relief);
  float pool=smoothstep(-13.,16.,head-sill);
  float rill=smoothstep(51.,91.,water.y*shower-47.*relief)*mix(.49,1.,max(cut,paved))*(1.-max(.74*tee,.38*green));
  float wet=smoothstep(.23,1.,(water.x+water.y*.27)/sill);
  pool*=1.-smoothstep(.00058,.0036,1.-up);
  rill*=1.-smoothstep(.004,.018,1.-up);
  return Runoff(pool,rill,wet,(cell.ba*255.-128.)/127.);
}
// When looking down a wet bank the stems show through the tops.
// The same view of a flatter swath catches the sheen of the sky.
vec3 wetBank(float grade,float fair,float green,float tee,float rain){
  float soaked=smoothstep(.52,.96,uWet)*smoothstep(.086,.574,rain);
  float bank=smoothstep(.15,.294,-grade)*fair*(1.-max(green,tee));
  return mix(vec3(1.),vec3(.714,.63,.376),soaked*bank);
}

Turf growing(vec2 p,vec4 mo,float fair,float teeDistance,float green,float path,float road,float water,float trunk,vec2 toEye,float rain) {
  Turf s;
  // Irregular patches from centimetres to field scale. Rotating and
  // offsetting each octave prevents the scales lining up at the origin.
  vec4 land=fibres(p*.00347);
  vec4 grass=fibres(mat2(.788,-.616,.616,.788)*p*.01987+.097*(land.rg-.5)+.271);
  vec4 tuft=fibres(mat2(.976,.216,-.216,.976)*p*.1384+.047*(grass.gb-.5)+.597);
  vec4 tip=fibres(mat2(.401,-.916,.916,.401)*p*.763+.089*(tuft.rg-.5)+.519);
  float lawn=mo.b;
  // The mower has a sharp edge. Wear and compaction spread past that
  // line and into the apron as players enter and leave the tee.
  float tee=1.-smoothstep(-1.35,2.39,teeDistance+.62*(grass.a-.5)+.41*(tuft.g-.5));
  float cut=max(tee,fair);
  float managed=max(cut,green);
  s.broad=land.r*.76+land.a*.24;
  s.middle=grass.r*.55+grass.g*.26+land.g*.19;
  s.tuft=.62*tuft.a+.38*tip.r;
  s.fold=tuft.r*.72+grass.a*.28;
  // Roots connected by stolons make patches of similarly tall, similarly
  // aged shoots. This pattern also survives when the geometry fades away.
  s.stand=smoothstep(.29,.70,.36*tip.a+.23*tip.r+.22*tuft.g+.19*tuft.a);
  s.speck=tip.b;
  vec2 dir=normalize(mo.rg*2.-1.+1e-4), side=vec2(-dir.y,dir.x);
  // One run of the mower can extend through several survey cells. Avoid
  // bending stripes into streaks where neighbouring areas face away.
  float heading=smoothstep(.932,.995,length(mo.rg*2.-1.));
  float run=dot(p,side)+.96*(land.r-.5)+.61*(land.g-.5)
    +.184*(grass.r-.5)+.095*(grass.a-.5)+.046*(tuft.r-.5);
  float lane=run/2.29;
  float tri=abs(fract(lane*.5)*2.-1.);
  #ifdef W_BLADE
    float aaL=.052;
  #else
    float aaL=max(fwidth(lane)*1.09,.052);
  #endif
  s.stripe=heading*(smoothstep(.5-aaL,.5+aaL,tri)*2.-1.)*(1.-smoothstep(.24,.94,aaL));
  s.lane=heading*(1.-smoothstep(.005,.036+aaL*.14,abs(tri-.50)))*(1.-smoothstep(.07,.27,aaL));
  s.direction=clamp(dot(toEye,dir),-1.,1.);
  // Mixed sun and shade, dry fringes, mossy margins, and traffic near paths.
  float moist=1.-smoothstep(.2,3.,water);
  float disturbed=1.-smoothstep(.045,.52,min(path,road)+.25*(tuft.g-.5));
  float v=.43*land.g+.22*grass.a+.23*tuft.g+.12*tip.g;
  float hot=.32*land.a+.25*grass.b+.24*tuft.r+.19*tip.r;
  float stress=smoothstep(.538,.798,v+.23*(hot-.5)+.08*(1.-lawn)-.11*moist);
  float injury=smoothstep(.58,.79,hot+.41*(v-.5)+.091*(tip.b-.5));
  s.dry=clamp(stress*.81+.46*injury+.38*disturbed,0.,1.)
    *(1.-.21*lawn-.19*cut-.47*green)*(1.-.44*uWet);
  s.strength=clamp(.52+.65*(grass.g-.5)+.88*(tuft.g-.5)+.69*(tip.r-.5)+.17*moist-.35*s.dry,0.,1.);
  // Water reaching the root varies with the stream corridor, irrigation
  // and variations in the soil. Break up the edges of individual throws.
  vec2 bed=p+8.7*(land.ra-.5)+3.4*(grass.ga-.5);
  vec2 supply=textureLod(uSward,vec3(bed/768.+.5,3.),0.).ba;
  float retained=.609*supply.x+.435*supply.y+.071;
  float pore=.57*(land.g-.5)+.23*(land.a-.5)+.19*(grass.r-.5)+.12*(grass.g-.5);
  s.moisture=smoothstep(.11,.92,retained+pore+.18*moist);
  // The alternating bend wears out first in shorter, less vigorous grass.
  float comb=smoothstep(.34,.78,.53*grass.r+.29*land.g+.18*tuft.a);
  s.stripe*=mix(.432,.938,comb)*(1.-.30*fair);
  s.lane*=.477+.19*comb;
  // Random offset per mowing pass, but keep the bite aligned with the cut.
  vec2 along=vec2(dot(p,dir),dot(p,side));
  vec2 scar=along/9.+.31*(land.ga-.5);
  #ifdef W_BLADE
    vec4 club=textureLod(uSward,vec3(scar,2.),0.);
  #else
    vec4 club=texture(uSward,vec3(scar,2.));
  #endif
  float beaten=(tee*(.368+.209*grass.r)+fair*.468*smoothstep(.49,.73,grass.g+.29*(land.b-.5)))*(1.-green);
  s.fill=beaten*club.a;
  s.tear=beaten*club.b;
  float bare=smoothstep(.552,.84,.24*grass.b+.33*tuft.b+.43*tip.a+.22*disturbed+.13*injury);
  float gap=bare*(.095+.32*(1.-managed)+.35*disturbed);
  float bite=beaten*(1.34*club.r+club.g*.32)*(.72+.53*tip.b);
  s.wear=clamp(gap+bite+.61*disturbed+.7*(1.-trunk),0.,1.)*(1.-.91*green);
  s.thatch=clamp(.32*bare+.41*injury+.33*club.g*beaten+.29*disturbed+.37*(1.-trunk),0.,1.);
  // A pass is easiest to see when looking along the grain and nearly
  // disappears from the side. A few traces of the earlier cut survive it.
  float nap=s.stripe*(.13+.87*s.direction)*(.31+.68*grass.r+.49*land.g+.32*tuft.a);
  vec3 fw=fairway(s.broad,s.middle)*(1.+(.036+.066*grass.g+.023*land.r+.006*uWet)*nap-.074*s.lane);
  // The gangs on the surrounds lay the longer grass further over, so
  // the alternating passes light up more than the low fairway cut.
  vec3 surround=uncut(s.broad,s.middle,lawn);
  surround*=1.+lawn*((.052+.072*uWet)*nap-.071*s.lane);
  s.tone=mix(surround,fw,mix(.32*lawn,1.,fair));
  s.tone=mix(s.tone,teeGrass(s.middle)*(1.+.05*nap),tee);
  s.tone=mix(s.tone,putting(s.broad,s.middle),green);
  // Chlorophyll varies independently of illumination. Straw is warmer
  // and less saturated than the waxy, healthy leaf surface.
  float wild=(1.-green*.64)*(1.-cut*.4);
  s.tone*=mix(vec3(1.),vec3(.82,.946,.98),smoothstep(.5,.83,s.strength)*wild);
  float crop=(1.-green)*(1.-cut);
  s.tone*=mix(vec3(1.),mix(vec3(.904,.89,.86),vec3(1.12,1.092,.96),s.stand),crop);
  s.tone=mix(s.tone,vec3(.147,.133,.046),.42*s.dry);
  s.tone=mix(s.tone,vec3(.179,.125,.04),s.thatch*.36*wild);
  s.tone*=1.+(.18*(grass.a-.5)+.28*(tuft.a-.5)+.34*(tip.g-.5)+.31*(tip.b-.5))*wild;
  // A thin lawn shows the warmth of the thatch. Vigorous patches
  // retain deeper blue-green tones between the broader mower bands.
  float growth=smoothstep(.18,.82,.38*land.g+.32*grass.g+.21*tuft.a+.09*tip.r);
  vec3 leaf=mix(vec3(.844,.947,.797),vec3(.545,.771,.798),growth);
  vec3 fresh=mix(mix(vec3(1.),vec3(.788,.913,.78),lawn),leaf,cut);
  fresh=mix(fresh,vec3(.976,.971,.997),green);
  float settled=1.-.81*smoothstep(.47,.96,uWet)*smoothstep(.15,.67,rain);
  s.tone*=mix(vec3(1.),fresh,settled);
  s.tone*=1.+(.202*(grass.b-.5)+.184*(tuft.r-.5)+.086*(tip.r-.5))*managed*(1.-.56*green);
  // Keep the short turf less saturated on dry ridges. The long strips
  // by creeks stay a cooler green and recover first. Scuffing exposes
  // the pale base of the leaves on the less vigorous patches.
  float straw=smoothstep(.37,.79,.54*land.a+.23*grass.r+.15*tuft.a+.08*tip.a+.1*injury);
  float worn=straw*(1.-s.moisture)*(.57+.36*s.dry);
  float weight=lawn*(1.-.87*green)*(1.-.54*tee)*(1.-.64*uWet);
  vec3 growthTone=mix(vec3(1.239,.994,.902),vec3(.734,.858,1.043),s.moisture);
  vec3 mat=s.tone*growthTone;
  mat=mix(mat,vec3(.131,.124,.057),.51*worn);
  mat*=1.+.201*(land.r-.5)+.136*(land.a-.5)-.052*straw;
  mat*=mix(vec3(1.),vec3(.914,1.,1.03),1.-cut);
  s.tone=mix(s.tone,mat,weight);
  // Moist roots retain a little colour after the shower. Active rain
  // darkens the leaf film further, especially on the compacted tee.
  float film=smoothstep(.06,.53,rain);
  vec3 damp=mix(vec3(.813,.88,.757),vec3(.883,.913,.73),fair);
  damp=mix(damp,vec3(.837,.891,.697),tee);
  vec3 wetLeaf=mix(vec3(.79,.823,.74),vec3(.852,.935,.637),fair);
  damp*=mix(vec3(1.),mix(wetLeaf,vec3(.495,.69,.638),tee),film);
  damp=mix(damp,vec3(.958,1.01,.921),green);
  // Closely mown blades lie flat and present more of their wet upper
  // surface. Leave the more heavily scuffed tee boxes alone.
  damp*=1.+film*mix(.021+.224*fair*(1.-tee),.066,green);
  // Taller, open swards show more shaded sides between soaked blades.
  damp*=mix(vec3(1.),vec3(1.014,1.027,.69),film*crop);
  s.tone*=mix(vec3(1.),damp,uWet);
  return s;
}
`

// A ball, tee and flagstick are narrower than some of the directional
// shadow texels. Intersect the ray to the sun in world space, including the
// solar penumbra and the finite area represented by the current pixel.
export const CLOSE_OBJECTS = /* glsl */ `
uniform vec4 uBallContact, uPinContact, uTeeContact;
uniform vec3 uTeeAxis;
`

export const CONTACT = /* glsl */ `
#if NUM_DIR_LIGHTS > 0 && NUM_DIR_LIGHT_SHADOWS > 0 && defined(USE_SHADOWMAP)
  {
  vec3 deltaBall=uBallContact.xyz-wPos;
  vec3 deltaPin=uPinContact.xyz-wPos;
  float dBall=dot(deltaBall,deltaBall);
  float dPin=dot(deltaPin,deltaPin);
  float footprint=length(fwidth(wPos))*.398;
  float sunlightMask=1., openSky=1.;
  if(uBallContact.w>0. && dBall<1.8){
    float ray=dot(deltaBall,uSun);
    float separation=length(deltaBall-uSun*ray);
    float spread=.00067+min(footprint,.023)+.00472*max(0.,ray);
    float r=uBallContact.w;
    float fade=smoothstep(-.002,.006,ray)*(1.-smoothstep(.42,1.73,dBall));
    sunlightMask*=1.-(1.-smoothstep(r-spread,r+spread,separation))*fade;
    // Fraction of the diffuse sky hemisphere occupied by a sphere.
    float inv=1./sqrt(max(dBall,r*r));
    openSky*=1.-min(.868,r*r*inv*inv*clamp(deltaBall.y*inv,0.,1.));
  }
  if(uTeeContact.w>0.){
    vec3 base=uTeeContact.xyz-wPos;
    float d=dot(base,base);
    if(d<.31){
      // Project the tapered peg onto the plane normal to the sun.
      // The shaft can flex briefly as the club sweeps past.
      vec3 axis=uTeeAxis-uSun*dot(uTeeAxis,uSun);
      float h=clamp(-dot(base,axis)/max(.00001,dot(axis,axis)),0.,uTeeContact.w);
      vec3 P=base+uTeeAxis*h;
      float t=dot(P,uSun);
      float edge=length(P-uSun*t);
      float size=.00325+.0028*smoothstep(.029,.038,h);
      float width=.00045+min(.024,footprint)+.00472*max(0.,t);
      float shadow=(1.-smoothstep(size-width,size+width,edge))*min(1.,size/width);
      sunlightMask*=1.-shadow*smoothstep(-.002,.0025,t);
      openSky*=1.-.88/(1.+d*20900.);
    }
  }
  if(uPinContact.w>0. && dPin<77.){
    float along=dot(deltaPin.xz,uSun.xz)/max(.0001,dot(uSun.xz,uSun.xz));
    float side=length(deltaPin.xz-uSun.xz*along);
    float level=uSun.y*along-deltaPin.y;
    float width=.00076+min(.036,footprint)+.00472*max(0.,along);
    float mask=smoothstep(0.,.017,along)*(1.-smoothstep(2.12,2.16,level))*
                 (1.-smoothstep(43.,76.,dPin));
    float pinShade=1.-smoothstep(uPinContact.w-width,uPinContact.w+width,side);
    sunlightMask*=1.-pinShade*min(1.,uPinContact.w/width)*mask;
  }
  reflectedLight.directDiffuse*=sunlightMask;
  reflectedLight.directSpecular*=sunlightMask;
  reflectedLight.indirectDiffuse*=openSky;
  reflectedLight.indirectSpecular*=openSky;
  }
#endif
`
