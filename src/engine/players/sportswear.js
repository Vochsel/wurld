// The last, upper, laces and cuff use separate charts on the same skin.
// Material colours are linear. Filter the perforations, seams and ribbing
// before they are too fine for the lens. See figures/footwear.py.
export const footwear = /* glsl */ `
vec3 performanceShoe(vec2 chart, float player, float pixel, float weave, float speck) {
  float zone=floor(chart.x*16.);
  vec2 uv=vec2((fract(chart.x*16.)-.01)/.98,chart.y);
  float visible=1.-smoothstep(.0009,.0039,pixel);
  float fine=1.-smoothstep(.00038,.00164,pixel);
  vec3 milk=vec3(.61,.615,.586);
  vec3 foam=vec3(.664,.656,.615);
  vec3 ink=vec3(.016,.023,.039);
  vec3 piping=vec3(.122,.207,.188);
  if(player==2.)piping=vec3(.373,.188,.114);
  if(player==3.)piping=vec3(.265,.34,.458);
  if(player==4.)piping=vec3(.298,.218,.144);
  if(player==5.)piping=vec3(.467,.637,.629);
  if(player==6.)piping=vec3(.14,.221,.382);
  bool navy=player==3.||player==5.;
  bool leather=player==1.||player==4.||player==6.;
  vec3 upper=navy?vec3(.037,.063,.119):milk;
  vec3 counter=leather?mix(ink,piping,.46):mix(upper,piping,.39);
  vec3 rubber=player==4.?vec3(.138,.064,.023):ink;
  float seam=1.-smoothstep(.008,.038,min(uv.y,1.-uv.y));
  float thread=.5+.5*sin(uv.x*212.);
  vec3 material=upper;
  if(zone<.5) {
    float notch=smoothstep(.28,.44,abs(fract(uv.y*19.+uv.x*.53)-.5));
    material=rubber*(.59+.47*notch*visible);
  } else if(zone<1.5){
    float ridge=sin(uv.x*23.+3.*uv.y);
    material=foam*(.89+.077*ridge*visible-.17*pow(uv.x,8.));
    material=mix(material,counter,.73*smoothstep(.77,.81,uv.x)*(1.-smoothstep(.11,.31,uv.y)));
  } else if(zone<2.5){
    material=navy?ink:foam*.571;
  } else if(zone<3.5){
    // Breathable vamp with offset rows of perforations.
    vec2 g=uv*vec2(25.,46.);
    g.x+=.5*mod(floor(g.y),2.);
    float vent=1.-smoothstep(.092,.212,length(fract(g)-.5));
    float open=smoothstep(.37,.57,uv.y)*(1.-smoothstep(.72,.85,uv.y));
    material*=1.-(.45*vent*visible+.078)*open;
    material*=.91+(leather?.076:.156)*weave;
  } else if(zone<4.5) {
    material=mix(upper,foam*.741,smoothstep(.43,.872,uv.y));
    material=mix(material,foam,.62*(1.-smoothstep(.012,.049,abs(uv.y-.868))));
  } else if(zone<5.5) {
    material*=.94-.43*seam*visible+.073*thread*fine;
  } else if(zone<6.5) {
    material*=.675;
  } else if(zone<7.5){
    float hole=length(vec2(uv.x-.34,(fract(uv.y*7.8-.43)-.5)*1.34));
    material*=1.-.803*(1.-smoothstep(.12,.202,hole))*visible;
  } else if(zone<8.5){
    float strip=wardrobeLine(uv.y-.284-.113*uv.x,.116,.032+pixel*11.);
    float quarterPanel=smoothstep(.11,.39,uv.y)*(1.-smoothstep(.74,.85,uv.y));
    material=mix(upper*.965, counter, quarterPanel*.132+.079);
    material=mix(material,piping,strip*.372);
    material*=1.-.139*seam*visible;
  } else if(zone<9.5){
    material=(navy?counter*1.479:milk)*(.91+.1*sin(uv.x*129.)*fine);
  } else if(zone<10.5){
    material=mix(counter,ink,.47);
  } else if(zone<11.5){
    float rib=sin(uv.x*425.)*fine;
    float fold=smoothstep(.71,.737,uv.y)*(1.-smoothstep(.739,.761,uv.y));
    float welt=1.-smoothstep(.009,.022,abs(uv.y-.91));
    material=milk*(.712+.106*rib-.264*fold);
    material=mix(material, counter, .79*welt);
  } else {
    float edge=smoothstep(.5,.9,uv.y);
    material=mix(upper,counter,.22+.62*edge);
  }
  return material*max(.47,1.+.33*weave+.147*speck);
}
`

// Texture coordinates on the two trouser halves are continuous all
// the way from the hem to the waistband. Distance along the leg is in m.
export const tailoring = /* glsl */ `
float sewing(float d,float width,float pixel) {
  float w=min(pixel,.05);
  return wardrobeLine(d,width,w)*min(1.,width/max(.00001,w));
}
vec3 twillColour(float value) {
  vec3 ink=vec3(.008,.017,.036);
  vec3 slate=vec3(.045,.059,.072);
  vec3 taupe=vec3(.196,.164,.118);
  vec3 stone=vec3(.497,.455,.366);
  vec3 bone=vec3(.726,.712,.657);
  vec3 cloth=mix(ink,slate,smoothstep(.774,.912,value));
  cloth=mix(cloth,taupe,smoothstep(.934,1.039,value));
  cloth=mix(cloth,stone,smoothstep(1.048,1.16,value));
  return mix(cloth,bone,smoothstep(1.206,1.31,value));
}
vec3 gabardine(vec3 base,vec2 uv,float pixel,float weave,vec4 nap) {
  float selvedge=abs(uv.x-.5)*.618;
  float side=sewing(selvedge,.00139,pixel);
  float stitch=sewing(selvedge-.0039,.00056,pixel);
  float hem=sewing(uv.y-.0187,.00073,pixel);
  float edge=sewing(uv.y-.00135,.00063,pixel);
  float dart=sewing((1.-uv.x)*.47,.00122,pixel);
  float rear=sewing(uv.x*.47,.00162,pixel);
  float rib=sin((uv.x*363.+uv.y*733.)*6.283)*.058;
  rib*=1.-smoothstep(.00018,.00072,pixel);
  float dash=.66+.34*sin(uv.x*1369.+uv.y*1944.);
  float thread=(hem+stitch)*dash;
  float facing=smoothstep(.918,.924,uv.y);
  return base*(1.+rib+weave*.462+.122*nap.g+.065*nap.r)
           *(1.-.344*side-.162*thread+.081*edge-.238*dart-.245*rear-.63*facing);
}
vec3 hardware(vec3 cloth,vec2 chart,float pixel,float weave) {
  float zone=floor(chart.x*16.);
  vec2 uv=vec2((fract(chart.x*16.)-.01)/.98,chart.y);
  float along=uv.x;
  float across=uv.y;
  float stretch=zone==2.?.017:zone==1.?.01:.013;
  float slit=(across-.525)*stretch;
  bool welt=zone==2.;
  float shut=smoothstep(.0,.042,along)*(1.-smoothstep(.956,1.,along));
  float crease=sewing(slit,welt?.00141:.00116,pixel);
  float seam=sewing(abs(slit)-.0041,.00065,pixel);
  float band=sewing(abs(slit)-.0034,.0025,pixel);
  float thread=.51+.49*sin(uv.x*311.);
  float bartack=sewing((abs(along-.5)-.478)*.143,.00128,pixel)*band;
  float relief=1.-.179*seam*thread-.195*bartack-.296*slit*23.;
  relief*=1.-crease*shut*(zone==1.?.404:.85);
  return cloth*(1.+.44*weave)*relief;
}
vec3 beltLeather(float value,float player,vec2 uv,float pixel,float weave) {
  vec3 navy=vec3(.012,.020,.036);
  vec3 hide=vec3(.091,.047,.026);
  vec3 canvas=vec3(.508,.494,.439);
  vec3 paint=mix(navy,hide,smoothstep(.96,1.092,value));
  if (player==1.||player==4.) paint=navy;
  if ((player==2.||player==5.)&&value<.94) paint=canvas;
  float line=abs(uv.y-.5)*.065;
  float stitch=sewing(line-.0131,.00059,pixel)*smoothstep(.09,.36,fract(uv.x*224.));
  float braided=1.-smoothstep(.00065,.00235,pixel);
  float pitch=uv.x*753.;
  float yarn=sin(pitch+sign(sin(uv.y*13.1))*uv.y*39.);
  if (player==1.||player==2.||player==4.) {
    float leather=1.-smoothstep(.045,.057,abs(uv.x-.5));
    vec3 body=paint*(.78+.38*braided*yarn+.27*weave)-.003;
    body+=.016*braided*smoothstep(.66,.98,yarn);
    body*=1.-sewing(line-.014,.00128,pixel)*.36;
    paint=mix(body,paint*.641,leather);
    stitch*=leather;
  }
  float punch=length(vec2((fract((uv.x-.509)*37.)-.5)*.025,line));
  paint*=1.-.8*sewing(punch,.0015,pixel)*smoothstep(.511,.524,uv.x)*(1.-smoothstep(.69,.73,uv.x));
  return paint*(1.+weave*.717+.446*stitch);
}
`

// The facing, sleeve binding, collar, placket and button rims have
// independent charts. All stitch widths below are physical measurements.
export const cotton = /* glsl */ `
float embroider(vec2 p,vec2 a,vec2 b,float radius,float pixel) {
  vec2 u=b-a;
  vec2 v=p-a;
  float t=clamp(dot(u,v)/dot(u,u),0.,1.);
  return sewing(length(v-u*t),radius,pixel);
}
float sprig(vec2 point,float pixel){
  vec2 p=point;
  float stem=embroider(p,vec2(-.007,-.0135),vec2(.0069,.0132),.00124,pixel);
  for(int i=0;i<3;++i){
    float t=float(i);
    vec2 a=vec2(-.0048+.00373*t,-.0093+.0072*t);
    stem=max(stem,embroider(p,a,a+vec2(-.004+.0005*t,.0098-.0012*t),.00155,pixel));
    stem=max(stem,embroider(p,a,a+vec2(.0118-.00133*t,.0031+.0004*t),.00158,pixel));
  }
  return stem;
}
vec3 jersey(vec3 dye,vec3 p,vec2 chart,float which,float pattern,float pixel,float weave,vec4 nap) {
  float zone=floor(chart.x*16.);
  vec2 uv=vec2((fract(chart.x*16.)-.01)/.98,chart.y);
  bool female=which==2.||which==5.;
  float neck=female?1.448:1.515;
  float pale=smoothstep(.114,.372,dot(dye,vec3(.224,.696,.08)));
  vec3 cream=vec3(.773,.748,.676);
  vec3 marine=vec3(.011,.024,.042);
  vec3 ink=mix(cream,marine,pale);
  vec3 tint=mix(dye,ink,.52);
  float fine=1.-smoothstep(.00043,.00156,pixel);
  float nearThread=1.-smoothstep(.0011,.0034,pixel);
  float seam=abs(uv.x-.5);
  bool arm=zone==2.||zone==3.;
  if(zone<3.5){
    float axis=p.y+(arm?abs(p.x)*-.162:.0);
    float grain=axis+.013*p.x+.004*sin(p.x*23.+p.y*7.)+.00084*nap.r;
    if(arm) grain=neck-.077-.184*uv.y+.0022*cos(6.283*uv.x);
    float printHeight=1.-smoothstep(neck-.079,neck-.042,p.y);
    float side=min(uv.x,1.-uv.x)*.57;
    float stitching=sewing(side-.0041,.00069,pixel);
    float edge=sewing(side,.0014,pixel);
    float stripe=0.;
    if(pattern==1.){
      float row=(fract(grain/.031)-.5)*.031;
      stripe=.234*sewing(row,.00091,pixel)+.156*sewing(row-.0031,.00052,pixel);
      stripe*=nearThread;
    }else if(pattern==2.){
      float rib=abs(abs(p.x)-.132)+.025*max(0.,1.2-p.y);
      if(!arm)dye*=1.-.12*smoothstep(.8,.896,2.*seam);
      if(!arm&&zone<.5)dye*=1.-.089*sewing(rib,.0019,pixel);
    }else if(pattern==3.){
      // Staggered leaf print on the two body panels and sleeve heads.
      vec2 h=vec2(uv.x*(arm?19.:27.),grain*52.);
      h.x+=.5*mod(floor(h.y),2.);
      vec2 bud=(fract(h)-.5)*.019;
      float shape=length(vec2(bud.x*.8+bud.y*.34,bud.x-bud.y*.51));
      stripe=.216*sewing(shape,.00114,pixel)*nearThread;
    }else if(pattern==4.){
      float row=(fract(grain/.056)-.5)*.056;
      stripe=.13*sewing(row,.0046,pixel)+.082*sewing(row-.0081,.00113,pixel);
    }else if(pattern==5.){
      if(!arm)dye*=.919+.115*smoothstep(1.082,1.299,p.y);
    }
    dye=mix(dye,tint,stripe*printHeight);
    dye*=1.-.247*edge-.124*stitching;
    if(arm) {
      float closeSeam=sewing(uv.y*.184-.0032,.00093,pixel);
      float joint=sewing(uv.y*.184-.0014,.00111,pixel);
      dye*=1.+.123*closeSeam-.32*joint;
      float cuff=smoothstep(.747,.764,uv.y);
      float rib=cos(uv.x*908.)*fine;
      vec3 base=dye*(.911+rib*.146);
      float tipped=(pattern==1.||pattern==2.||pattern==5.)?.728:.157;
      float welt=sewing((uv.y-.868)*.195,.00138,pixel);
      welt+=.62*sewing((uv.y-.894)*.195,.00063,pixel);
      dye=mix(dye,mix(base,ink,tipped*welt),cuff);
      dye*=1.-.45*smoothstep(.924,.974,uv.y);
    }else if(zone<.5){
      // Embroider the mark on the actual chest panel. Relief and thread
      // direction fade independently so the mark stays legible from the tee.
      vec2 location=vec2(female?.075:.085,neck-(female?.162:.168));
      vec2 offset=p.xy-location;
      if(abs(offset.x)<.026&&abs(offset.y)<.029){
        float badge=sprig(offset,pixel);
        float inset=sprig(offset+vec2(-.0009,.00086),pixel);
        vec3 silk=ink*(.898+.169*sin(offset.x*5761.+offset.y*969.)*fine);
        dye*=1.-.36*inset;
        dye=mix(dye,silk,.956*badge);
      }
    }else{
      float dart=p.y-neck+.124-.81*p.x*p.x;
      dye*=1.-.24*sewing(dart,.00079,pixel)*smoothstep(.113,.16,neck-p.y+.81*p.x*p.x);
    }
  } else if(zone==4.||zone==5.){
    float line=uv.y;
    float rib=sin(uv.x*1052.)*fine;
    float stitch=sewing((line-.929)*.065,.00062,pixel);
    float welt=sewing((line-.875)*.065,.00122,pixel);
    float piping=zone==4.?1.:.55;
    float contrast=pattern==6.?.0:pattern==3.?.09:.83;
    dye*=.826+.108*rib+.132*stitch;
    dye=mix(dye,ink,piping*contrast*welt);
    dye*=1.-.38*smoothstep(.986,.999,line);
  }else if(zone==7.){
    float w=(seam-.413)*.034;
    float lip=sewing(w,.00056,pixel)*(.81+.34*sin(p.y*2275.));
    dye*=.926-.213*lip-.506*smoothstep(.467,.5,seam);
    if(pattern==2.){
      float tooth=sewing(p.x,.0015,pixel);
      dye=mix(dye,marine,.559*sewing(p.x,.0036,pixel));
      dye=mix(dye,cream*(.56+.311*cos(p.y*2135.)*fine),tooth);
    }
  }else if(zone==8.){
    vec2 cap=uv*2.-1.;
    float r=length(cap);
    float holes=length(abs(cap)-vec2(.234));
    if(pattern==2.) return vec3(.309,.32,.331)*(.53+.42*uv.x);
    vec3 shell=mix(cream,mix(cream,marine,.973),.56*pale);
    float shine=sewing((r-.88)*.0056,.00051,pixel);
    shell*=.764+.244*uv.y+.26*shine;
    shell=mix(shell,dye,.79*sewing(holes*.0056,.00082,pixel));
    return shell;
  }else{
    dye*=.641;
  }
  return dye*(.976+.628*weave+.084*nap.a+.067*nap.r);
}
`
