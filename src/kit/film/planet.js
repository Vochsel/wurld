// Spherical ray intersections above 500 m MODIS and VIIRS rasters, then
// orthographic Sentinel-2 and WorldDEM tiles. Distances below are km.
// The colour textures and this final compositing pass are display-referred.
export const planetSurface = /* glsl */ `
  precision highp sampler3D;
  varying vec3 vDir;
  uniform sampler2D dayMap, geoMap, cloudMap;
  uniform sampler2D regional, area, district, detail, terrain, aerialMap;
  uniform sampler3D weather;
  uniform vec3 sun, centre, east;
  uniform vec2 eyeKm, surveyCentre;
  uniform vec4 surveyAxes;
  uniform float detailSpan;
  uniform vec4 region;
  uniform float t, high, localMix, px, dusk, reach, surveyed, roads;
  const float R = 6371.;
  const vec3 Y = vec3(.27,.62,.11);

  vec2 sphere(vec3 p) {
    return vec2(atan(-p.z,p.x)*.159154943,asin(clamp(p.y,-1.,1.))*.318309886)+.5;
  }
  vec4 globe(sampler2D image, vec2 uv) {
    // Longitude wraps at the date line, but its differential must not.
    vec2 dx=dFdx(uv),dy=dFdy(uv);
    dx.x-=floor(dx.x+.5);
    dy.x-=floor(dy.x+.5);
    return textureGrad(image,uv,dx,dy);
  }
  float sq(float x) { return x*x; }
  float edge(vec2 xy, float size) {
    vec2 a=abs(xy)/size;
    return 1.-smoothstep(.31,.461,max(a.x,a.y));
  }
  float alt(vec2 xy) {
    return 3.6*sq(textureLod(terrain,xy/81.92+.5,0.).g);
  }
  float depthNoise(vec3 p) {
    vec3 n=texture(weather,p).rgb;
    return dot(n,vec3(.28,.2,.52))-.47;
  }
  float rand(vec2 p) {
    vec3 q=fract(p.xyx*vec3(.1031,.103,.0973));
    q+=dot(q,q.yzx+33.33);
    return fract((q.x+q.y)*q.z);
  }
  vec3 colourGrade(vec3 c) {
    c=mix(vec3(dot(c,Y)),c,1.14);
    return pow(max(c,vec3(.001)),vec3(.91,.93,.935));
  }

  // Two distinct altitudes. Sample an actual layer of cloud cover at its
  // intersection with the viewing ray and at the displaced sun intercept.
  vec3 shell(vec3 p,vec3 dir,float h) {
    float d=dot(p,dir);
    float dh=h/R;
    float travel=(2.+dh)*dh/(sqrt(d*d+dh*(2.+dh))+max(.01,d));
    return normalize(p+dir*travel);
  }
  float condensate(vec3 p, float blur) {
    vec2 uv=sphere(p);
    float v=globe(cloudMap,uv).r;
    float resolved=1.-smoothstep(366.,2840.,high*R);
    float coarse=depthNoise(p*51.3);
    float filaments=depthNoise(p*160.7+vec3(.01,.14,.38));
    float fine=0.;
    if(resolved>.0) {
      vec3 coord=p*426.3;
      vec3 flow=texture(weather,coord*.381).rgb-.5;
      fine=depthNoise(coord+.56*flow)+.56*depthNoise(coord*3.09+flow)
          +.32*depthNoise(coord*7.68+.2);
    }
    // Restore cell-scale structure as the satellite cloud deck fills the
    // lens. Erosion is stationary in world space at all distances.
    float cloudiness=smoothstep(.03,.44,v);
    v+=((.211+.49*resolved)*coarse+.237*filaments+.85*resolved*fine)
       *(.17+.83*cloudiness)*(1.-.69*blur);
    return smoothstep(.084+resolved*.13,.827-resolved*.07,v);
  }
  vec3 atmosphere(vec3 col,vec3 p,vec3 v,float nl,float day,float nightGlow,float facing) {
    float elevation=high*R;
    float bank=smoothstep(42.,214.,elevation);
    float solar=smoothstep(-.18,.37,nl);
    float rim=pow(1.-facing,2.78);
    if(bank>.0) {
      vec3 cloud=shell(p,v,6.8);
      float deck=condensate(cloud,0.);
      float highCloud=condensate(shell(p,v,11.3),.52);
      float shadow=condensate(shell(p,sun,6.8),.57);
      float edgeLight=condensate(normalize(cloud+sun*.00148),.34);
      float light=clamp(.65+.4*nl+.53*(deck-edgeLight)-.36*shadow,.05,1.);
      vec3 vapour=mix(vec3(.582,.666,.781),vec3(1.03,1.02,1.),light);
      float duskRim=exp(-sq((nl-.025)*6.9));
      vapour*=mix(vec3(.048,.073,.14),vec3(1.),solar);
      vapour+=vec3(.329,.151,.053)*duskRim;
      vapour*=1.-.062*(1.-edgeLight)*solar;
      vapour+=vec3(.294,.149,.057)*nightGlow*(1.-day);
      col*=1.-bank*.37*shadow*day;
      float veil=clamp(.845*deck+.18*highCloud,0.,.992);
      col=mix(col,vapour,bank*veil);
    }
    // Short blue atmospheric path at nadir and progressively longer at
    // grazing incidence. A warm strip along the true dawn/dusk boundary.
    float air=(.033+.09*smoothstep(3.,410.,elevation))*(1.+4.1*rim);
    vec3 scatter=mix(vec3(.061,.121,.272),vec3(.225,.52,.921),solar);
    col=col*(1.-air*.394)+air*scatter;
    col+=vec3(.47,.185,.056)*(.068+rim)*exp(-sq((nl-.036)*7.8));
    return mix(col,vec3(.626,.832,1.),solar*rim*.62);
  }

  vec3 seaColour(vec3 src, vec3 p,vec3 v,float depth,float near,float shore,float sunUp) {
    // Sediment and shelf scattering, retaining the photographed reefs.
    float bathy=smoothstep(.53,.993,depth);
    float glint=clamp(dot(normalize(v+sun),p),0.,1.);
    float swells=depthNoise(p*12.5);
    float fine=depthNoise(p*124.+t*.0012);
    float bright=clamp((src.g+src.b-.1)*.8,.0,.52);
    vec3 water=mix(vec3(.015,.058,.139),vec3(.021,.209,.307),.68*bathy);
    water+=vec3(.021,.067,.105)*bright+vec3(.008,.024,.036)*(swells+fine);
    water=mix(water,src,.32);
    vec3 coast=src*vec3(.52,.93,.96)+vec3(.013,.072,.113);
    coast+=vec3(.007,.101,.071)*(1.-smoothstep(.016,.728,abs(shore)));
    water=mix(water,coast,near);
    float facing=clamp(dot(v,p),0.,1.);
    float fresnel=.022+.8*pow(1.-facing,4.);
    // Broad rough-water highlight, with a brighter core and wind structure.
    float spec=pow(glint,49.)*.102+pow(glint,380.)*.52+pow(glint,1050.)*.205;
    spec*=clamp(1.+1.26*fine+.83*swells,.23,1.55);
    return water+vec3(.15,.32,.52)*fresnel+vec3(1.,.923,.767)*spec*sunUp;
  }

  vec3 lamps(vec2 xy, float radiance,float urban,vec3 src,float water,float amount) {
    // VIIRS provides the distribution. At block scale resolve individual
    // concentrations using reflectance, local contrast and street coverage.
    float city=smoothstep(.014,.72,radiance);
    float luma=dot(src,Y);
    float grey=1.-smoothstep(.027,.152,abs(src.g-src.r)+abs(src.g-src.b));
    float roof=smoothstep(.17,.635,luma)*(.48+.52*grey);
    float light=pow(max(.0,radiance),1.16);
    // Fixed ground coordinates prevent windows sliding across roofs as
    // the zoom changes. Widen each footprint until it merges into the
    // measured district radiance, preserving the light under minification.
    vec2 cell=mat2(.937,.349,-.349,.937)*xy/.023;
    float point=rand(floor(cell));
    vec2 sub=fract(cell)-.5;
    sub+=.32*vec2(point-.5,rand(floor(cell)+12.)-.5);
    float spread=1.+min(5.,px*px*33000.);
    float bulb=exp(-dot(sub,sub)*17./spread)/spread;
    float resolved=1.-smoothstep(.006,.023,px);
    float pools=mix(.062,smoothstep(.42,.91,point)*bulb,resolved);
    float lit=city*(.038+roof*(.42+1.44*pools))*(.64+.36*urban);
    float distanceAttenuation=smoothstep(.045,1.7,px);
    float intensity=mix(light*(.4+.88*distanceAttenuation),lit,amount);
    intensity*=1.-.21*amount*(1.-smoothstep(.0016,.008,px));
    float led=smoothstep(.4,.91,roof+.047*point*resolved);
    vec3 colour=mix(vec3(1.,.641,.304),vec3(.789,.864,1.),led*.89);
    return (colour*intensity+vec3(.077,.054,.038)*city*amount)*(1.-water*.99);
  }

  vec3 shadeEarth(vec3 ray) {
    vec3 v=-ray;
    // Solve analytically. Even a fine globe mesh has chord errors of
    // hundreds of metres. Use the stable root and a double-precision
    // tangent-plane origin to preserve sub-pixel road alignment on descent.
    float b=dot(cameraPosition,v);
    float h=high*(2.+high);
    float dist=h/(b+sqrt(max(0.,b*b-h)));
    vec3 p=normalize(cameraPosition+dist*ray);
    float facing=clamp(dot(v,p),.001,1.);
    float nl=dot(p,sun);
    float day=smoothstep(-.115,.155,nl);
    vec3 north=cross(centre,east);
    vec2 viewSlope=vec2(dot(v,east),dot(v,north));
    vec2 localKm=eyeKm-dist*R*viewSlope;
    float radius=length(localKm);
    vec2 xy=vec2(dot(surveyAxes.xy,localKm),dot(surveyAxes.zw,localKm))+
      surveyCentre*sqrt(max(.0,1.-dot(localKm,localKm)/(R*R)));
    float station=localMix*surveyed*smoothstep(.75,.95,dot(centre,p));
    // Compare the real surface footprint of a screen pixel with a
    // texel of the global raster. Bring in the matching regional MODIS
    // and VIIRS layers before the coastline magnifies into soft blocks.
    // The view can change both resolution and map size during a flight.
    float globalKm=40030./float(textureSize(dayMap,0).x);
    float level=(1.-smoothstep(.24,.94,px/globalKm))*(1.-smoothstep(2350.,12400.,high*R));
    float regionalMix=edge(xy,1228.8)*station*level;
    float areaMix=edge(xy,262.144)*station*(1.-smoothstep(156.,432.,high*R));
    float districtMix=edge(xy,81.92)*station*(1.-smoothstep(37.,136.,high*R));
    float closeMix=edge(xy,detailSpan)*station*(1.-smoothstep(10.,35.,high*R));

    vec2 uv=sphere(p);
    vec3 geo=globe(geoMap,uv).rgb;
    vec3 albedo=globe(dayMap,uv).rgb;
    float lights=geo.g;
    float relief=1.;
    float shore=0.;
    float avenue=0.;
    float sea=0.;
    if(regionalMix>.0){
      vec4 tile=texture(regional,xy/1228.8+.5,-.37);
      albedo=mix(albedo,tile.rgb,regionalMix);
      lights=mix(lights,clamp((tile.a*255.-128.)/127.,.0,1.),regionalMix);
    }
    float blue=smoothstep(.011,.092,albedo.b-albedo.r);
    float deep=1.-smoothstep(.79,.967,geo.b);
    sea=max(blue,deep);
    if(areaMix>.0) {
      vec4 image=texture(area,xy/262.144+.5);
      float ocean=clamp((image.a*255.-128.)/127.,0.,1.);
      // Sun glitter varies between overpasses. Let bathymetry drive the
      // colour of offshore water all the way to the inshore survey.
      albedo=mix(albedo,image.rgb,areaMix*(1.-.81*ocean*deep));
      sea=mix(sea,ocean,areaMix);
    }
    if(districtMix>.0) {
      // Relief parallax relative to the altitude of the hotel (important
      // in the foothills). Iterate at a fixed mip so a ridge cannot shimmer.
      float datum=alt(surveyCentre);
      vec2 slope=viewSlope/max(.45,dot(v,centre));
      vec2 base=xy;
      for(int i=0;i<3;i++) xy=base+slope*((alt(xy)-datum)*districtMix);
      vec2 loc=xy/81.92+.5;
      vec3 height=texture(terrain,loc).rgb;
      vec4 strips=texture(district,loc);
      if(closeMix>.0) strips=mix(strips,texture(detail,xy/detailSpan+.5),closeMix);
      vec3 photo=strips.rgb;
      avenue=roads*districtMix*clamp((strips.a*255.-128.)/127.,.0,1.);
      // Match exposure between MODIS, surface reflectance, and the survey.
      photo*=mix(vec3(1.02,1.044,1.032),vec3(.93,.94,.954),region.z);
      albedo=mix(albedo,photo,districtMix);
      shore=(height.b-.502)*3.4;
      float lake=smoothstep(.18,.8,height.r);
      float waterBlue=smoothstep(.027,.137,photo.b-photo.r);
      lake=mix(lake,max(lake*(1.-smoothstep(.17,.51,photo.r)),waterBlue),closeMix*.68);
      sea=mix(sea,lake,districtMix);
      float off=max(.053,px*.83);
      vec2 dx=vec2(off,0.);
      vec2 grad=vec2(alt(xy+dx)-alt(xy-dx),alt(xy+dx.yx)-alt(xy-dx.yx))/(off*2.);
      vec3 N=normalize(centre-east*grad.x-north*grad.y);
      relief+=districtMix*clamp((dot(N,sun)-nl)*.61,-.42,.36);
    } else {
      float stepX=.5/8192.;
      vec2 delta=vec2(stepX,0.);
      vec2 gradient=vec2(globe(geoMap,uv+delta).r-globe(geoMap,uv-delta).r,
                          globe(geoMap,uv+2.*delta.yx).r-globe(geoMap,uv-2.*delta.yx).r);
      vec3 tangent=normalize(cross(vec3(0.,1.,0.),p));
      vec3 normal=normalize(p-1.39*(tangent*gradient.x+cross(p,tangent)*gradient.y));
      relief+=clamp(.54*(dot(normal,sun)-nl),-.22,.27)*(1.-smoothstep(.0,.47,regionalMix));
    }
    vec3 surface=colourGrade(albedo);
    vec3 water=seaColour(albedo,p,v,geo.b,districtMix,shore,day);
    vec3 colour=mix(surface*relief,water,sea);
    vec3 sunTint=mix(vec3(1.),vec3(1.36,.824,.531),.87*exp(-sq((nl-.09)*4.5)));
    vec3 light=sunTint*(.511+.677*sqrt(max(.0,nl)));
    vec3 shadow=vec3(.081,.108,.198);
    colour*=mix(shadow,light,day);
    float town=smoothstep(.0,.36,lights);
    colour+=vec3(.006,.012,.033)*(1.-day);
    float dark=1.-smoothstep(-.189,.074,nl);
    colour+=lamps(xy,lights,region.x,albedo,sea,.85*areaMix+.15*districtMix)*dark*(1.-.31*districtMix);
    // Bridges remain lit across the unlit water. Colour varies across
    // neighbouring districts and brightness follows the actual radiance.
    float led=texture(weather,vec3(xy*.39,.68)).b;
    vec3 source=mix(vec3(1.,.561,.17),vec3(.728,.875,1.),.78*smoothstep(.47,.782,led));
    float traffic=texture(weather,vec3(xy*2.59,.32)).r;
    float dots=1.+(1.-smoothstep(.018,.06,px))*(1.9*(traffic-.48)+.69*(rand(floor(xy/.018))-.5));
    float gain=mix(.31,.72,smoothstep(.003,.047,px));
    colour+=source*dark*pow(avenue,1.04)*gain*(.16+.95*town)*max(.32,dots);
    colour=atmosphere(colour,p,v,nl,day,town,facing);
    // The last kilometre resolves down to surveyed individual streets,
    // roof footprints and trees at the correct compass bearing.
    if(high<.0032){
      float blend=(1.-smoothstep(2.3,8.5,high*R))*(1.-smoothstep(.34,max(.42,.89*reach),radius));
      vec3 city=texture(aerialMap,localKm/4.096+.5).rgb;
      float rough=dot(albedo,Y)-.32;
      city*=1.+rough*(.41-.33*dusk);
      city+=mix(vec3(.027,.047,.071),vec3(.007,.009,.017),dusk);
      float up=smoothstep(.93,3.22,high*R);
      // Let the city-wide bloom resolve into individual lamps before
      // the ground renderer takes over, keeping the same pools of light.
      city+=dusk*vec3(.292,.171,.084)*smoothstep(.21,.62,dot(city,Y))*(.34+.66*up);
      city=mix(city,vec3(.018,.029,.063)+.768*city,dusk*(1.-up));
      float preserve=(1.-sea*.72)*mix(.855-.144*up,.985-.153*up,dusk);
      colour=mix(colour,city,blend*preserve);
    }
    colour=min(colour,vec3(.805))+.19*(1.-exp(-max(vec3(0.),colour-.805)/.19));
    return colour;
  }`

export const planet = planetSurface + /* glsl */ `
  void main() {
    gl_FragColor=vec4(shadeEarth(normalize(vDir)),1.);
  }`
