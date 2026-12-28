import { frontage } from './blocks.js'
import { glazing } from './glazing.js'

// Gravel ballast, cap sheet seams and mineral staining at the drains.
const membrane = /* glsl */ `
  vec3 world=cameraPosition+(vec4(-vViewPosition,0.)*viewMatrix).xyz;
  vec2 uv=world.xz/vec2(5.18,3.15);
  float px=max(length(fwidth(uv)),.0001);
  vec2 edge=abs(fract(uv)-.5)*vec2(5.18,3.15);
  vec2 dd=vec2(2.59,1.575)-edge;
  float seams=(1.-smoothstep(.012,.034+px*2.,min(dd.x,dd.y)))*min(1.,.087/px);
  float patchColour=hash31(vec3(floor(uv),4.));
  float drip=grain(world*vec3(.047,.11,.28));
  float grit=grain(world*8.45);
  vec2 gutter=abs(fract(uv*.25+.011)-.5);
  float ridge=(1.-smoothstep(.003,.011+px*.29,min(gutter.x,gutter.y)))*min(1.,.224/px);
  float shade=.649+.163*patchColour+.194*drip+.135*grain(world*.51);
  shade+=(grit-.5)*.134*(1.-smoothstep(.04,.31,px));
  diffuseColor.rgb*=shade-seams*.234-ridge*.176;
`

// The actual hotels retain their surveyed footprint and their existing
// window layout, including the holes cut away for visible rooms.
const hotel = /* glsl */ `
  if (holes<=0.) {
    vec3 n = inverseTransformDirection(normalize(vNormal),viewMatrix);
    vec3 v = inverseTransformDirection(normalize(vViewPosition),viewMatrix);
    float code=floor(own*299.+cell.x*87.+cell.y*31.+.5);
    float steel=step(cell.x,2.39);
    float coast=step(.01,jit);
    vec2 footprint=max(w,vec2(.0001));
    float pixel=max(w.x,w.y);
    float fade=smoothstep(.31,.91,pixel);
    vec2 uv=(f-b.xz)/max(b.yw-b.xz,vec2(.138));
    vec2 glassWidth=b.yw-b.xz;
    float area=glassWidth.x*glassWidth.y;
    float panel=rampAt(f.x-b.x,w.x)*rampAt(b.y-f.x,w.x);
    float opening=panel*rampAt(f.y-b.z,w.y)*rampAt(b.w-f.y,w.y);
    win=mix(opening,area,fade);
    View interiorView=interior(id,f,cs,b,footprint,glassC,night,lo,n,v,code,vWall.y,.0,.23+.37*steel);
    float seam=lineAt(min(f.y,1.-f.y),.009,w.y);
    float jamb=lineAt(min(f.x,1.-f.x),.007,w.x);
    float sill=lineAt(f.y-b.z+.026,.019,w.y)*lineAt(uv.x-.5,.56,w.x);
    float details=1.-smoothstep(.042,.33,pixel);
    float wall=1.+details*(sill*.27-seam*.405-jamb*.18)-.129*smoothstep(.77,1.,f.y);
    wall*=1.-.18*(1.-smoothstep(.0,.72,vWall.y));
    float tile=seed2(floor(id*vec2(.5,1.))+4.);
    // Stone piers and recessed bronze spandrels catch light differently.
    float banding=1.-smoothstep(.025,.039+w.y,min(f.y,1.-f.y));
    float pier=lineAt(abs(fract(q.x*.25)-.5)-.5,.022,w.x*.25);
    float transom=lineAt(uv.y-.742,.014,w.y)*steel;
    float shade=lineAt(f.y-b.w-.043,.054,w.y);
    float returnEdge=lineAt(uv.x-.5,.582,w.x)*lineAt(uv.y-.5,.554,w.y);
    float distress=grain(vAt*vec3(1.81,.109,1.81));
    wall*=1.+.114*(tile-.5)+.079*(distress-.5)-.18*shade;
    // Plaster, a recessed anodised reveal and a pale travertine sill.
    float arch=lineAt(uv.x-.5,.59,w.x)*lineAt(uv.y-.5,.572,w.y);
    float shadeLine=lineAt(f.y-b.w-.018,.014,w.y);
    wall*=1.-.182*shadeLine*details;
    vec3 facing=bare*wall*(1.-rib*.078*step(.5,fract(vWall.x*1.7))*details);
    vec3 stone=mix(bare*.595,vec3(.054,.063,.068),steel);
    facing=mix(facing,stone,max(pier*(.128+.52*coast),banding*.42)*details);
    facing=mix(facing,bare*.559,arch*details*.548);
    facing=mix(facing,stone*.453,returnEdge*details*.89);
    float rail=lineAt(uv.y-.231,.017,w.y)*coast;
    // An intermediate transfer floor has a deeper lintel and opaque
    // spandrel. Wrap it around the block, clear of the occupied rooms.
    if(steel>.5 || (cell.y<2.6 && cell.x<2.5)) {
      float reveal=lineAt(f.y-.031,.067,w.y);
      float darken=max(0.,.85-abs(mod(id.y+3.,11.)-5.));
      float band=darken*lineAt(f.y-.158,.232,w.y);
      float piers=lineAt(min(f.x,1.-f.x),.075,w.x);
      vec3 mullion=mix(vec3(.063,.045,.033),vec3(.16,.184,.194),step(.5,1.-steel));
      facing=mix(facing,mullion,clamp((reveal+band+.617*piers)*details,.0,.9));
      win*=1.-band*.947;
      float e=exp(-abs(f.y-.389)*16.);
      accentLight+=night*darken*e*vec3(.073,.046,.023)*(1.-win)*details;
    }
    float vertical=lineAt(uv.x-.5,.017,w.x);
    transom=max(transom,max(rail,vertical));
    vec3 paneC=mix(interiorView.wall,vec3(.024,.027,.033),transom);
    diffuseColor.rgb=mix(facing,paneC,win);
    roomLight=interiorView.light*(1.-transom);
  } else {
    // Bronze screens on the Bangkok podium. Grazing uplights pick out
    // alternating reveals. The holes still transmit the rooms behind.
    vec2 pos=vec2(vWall.x,vAt.y);
    vec2 px=fwidth(pos)+.0001;
    float edge=lineAt(fract(pos.x/3.3+.5)-.5,.009,px.x/3.3);
    float seam=lineAt(fract(pos.y/3.05+.5)-.5,.008,px.y/3.05);
    float slot=lineAt(fract(pos.x/.273+.5)-.5,.29,px.x/.273);
    float tilt=pos.y/holes;
    float lamp=fract(pos.x/7.76+.5)-.5;
    float beam=exp(-pow(abs(lamp)*6.8/(.31+tilt*1.7),2.)) * exp(-tilt*3.63);
    float rim=exp(-abs(pos.y-holes+.683)*1.34);
    float base=exp(-abs(pos.y-5.18)*.972);
    float lit=beam+.51*rim+.64*base;
    diffuseColor.rgb=bare*(.49+.27*slot+.24*edge-.25*seam);
    accentLight+=night*vec3(.443,.192,.083)*lit*(1.-.49*slot+.3*edge);
  }`

// Local coordinates across one wall prevent windows from turning the corner.
// The ground storey follows a separate, larger retail module.
const city = /* glsl */ `
  #include <color_fragment>
  vec3 roomLight=vec3(0.);
  float pane=0.;
  if(vWall.x>=0.) {
    vec3 n=inverseTransformDirection(normalize(vNormal),viewMatrix);
    vec3 v=inverseTransformDirection(normalize(vViewPosition),viewMatrix);
    int family=int(floor(vProfile.x+.5));
    float code=floor(vProfile.y+.5);
    float finish=seed2(vec2(code,18.));
    float plan=seed2(vec2(code,61.));
    float level=family==0 || vSort.y<8.6 ? 0. : family==8 ? 5.04 : 3.94;
    float shop=step(.01,level)*step(vWall.y,level);
    vec2 pitch=vProfile.zw;
    if(shop>.5) pitch=vec2(max(pitch.x,pitch.x*floor(4.82/max(1.,pitch.x)+.5)),level);
    vec2 q=(vWall-vec2(0.,level*(1.-shop)))/max(pitch,vec2(.02));
    vec2 id=floor(q);
    vec2 f=fract(q);
    vec2 w=fwidth(q)+.0001;
    float px=max(w.x,w.y);
    float fine=1.-smoothstep(.077,.42,px);
    float office=family>=4 && family!=7 ? 1. : 0.;
    float glazed=family==4 || family==6 ? 1. : .184+.316*office;
    vec4 b=vec4(.206,.794,.26,.781);
    vec3 wall=diffuseColor.rgb;
    vec3 glass=mix(vec3(.049,.096,.117),vec3(.111,.168,.19),finish);
    vec3 metal=mix(vec3(.037,.041,.045),vec3(.221,.211,.176),plan);
    if(family==0) {
      // Weatherboard, shutters and a deeper roof shadow.
      b=vec4(.187,.813,.266,.837);
      if(plan<.42) b=vec4(.13,.87,.38,.74);
      float course=fract(vWall.y/.176);
      wall*=1.-.216*lineAt(course-.107,.081,w.y*pitch.y/.176)*fine;
      wall*=1.-.35*smoothstep(.813,1.,f.y);
      if(finish<.37) wall=mix(wall,metal,.68*lineAt(abs(f.x-.5)-.38,.055,w.x)*lineAt(f.y-.55,.305,w.y));
    } else if(family==1) {
      b=vec4(.242,.758,.259,.83);
      vec3 brick=mix(vec3(.261,.1,.066),vec3(.477,.307,.178),finish);
      vec2 brickUV=vWall/vec2(.312,.108);
      brickUV.x+=.5*mod(floor(brickUV.y),2.);
      float close=1.-smoothstep(.006,.032,px);
      vec2 joint=abs(fract(brickUV)-.5);
      float grout=smoothstep(.408,.482,max(joint.y,joint.x*.941));
      wall=mix(wall,brick,.774)*(1.+close*(.252*grout+.18*(seed2(floor(brickUV))-.5)));
      if(plan>.6) b=vec4(.206,.794,.208,.855);
      wall=mix(wall,vec3(.473,.4,.313),.89*lineAt(f.y-.879,.042,w.y)*lineAt(f.x-.5,.335,w.x));
    } else if(family==2) {
      // Ashlar piers, pairs of sash windows and a stone water table.
      b=vec4(.15,.85,.229,.86);
      float joint=lineAt(min(f.x,1.-f.x),.017,w.x);
      float ledge=lineAt(f.y-.142,.032,w.y);
      wall*=.946-.36*joint+.18*ledge-.33*lineAt(f.y-.101,.015,w.y);
      if(finish>.56) glass=vec3(.127,.105,.084);
    } else if(family==3) {
      b=vec4(.089,.911,.04,.86);
      float floorTile=seed2(vec2(id.y,code));
      wall*=.592+.212*floorTile;
      wall*=1.-.374*smoothstep(.49,.97,f.y);
      float balcony=lineAt(f.y-.226,.106,w.y);
      wall=mix(wall,metal,balcony*.37);
      glass=mix(glass,vec3(.036,.087,.083),.62);
    } else if(family==4) {
      b=vec4(.025,.975,.044,.795+.104*plan);
      glass=mix(vec3(.036,.103,.133),vec3(.121,.162,.164),plan);
      wall=mix(glass*.573,metal,lineAt(f.y-.94,.021,w.y));
    } else if(family==5) {
      b=vec4(.016,.984,.309-.085*plan,.852);
      wall=mix(wall,metal,.31+.39*finish);
      wall*=1.-.46*lineAt(f.y-.071,.031,w.y)+.223*lineAt(f.y-.135,.062,w.y);
      glass=mix(vec3(.135,.092,.068),vec3(.037,.072,.068),step(.463,plan));
    } else if(family==6) {
      b=vec4(.095,.905,.16,.949);
      wall=mix(metal*.339,metal,lineAt(min(f.x,1.-f.x),.053,w.x));
      glass=mix(vec3(.126,.081,.045),vec3(.04,.067,.098),step(.572,finish));
    } else if(family==7) {
      // Asymmetric paired openings behind a terracotta screen.
      float hand=mod(id.x+floor(id.y*.5),2.);
      b=vec4(.073+.224*hand,.659+.224*hand,.124,.828);
      wall=mix(wall,vec3(.323,.149,.077),.37+.461*plan);
      wall*=1.-.369*lineAt(min(f.y,1.-f.y),.021,w.y);
    } else {
      b=vec4(.06,.94,.106,.921);
      wall=mix(wall,metal,.381);
      wall*=1.-.284*lineAt(min(f.x,1.-f.x),.032,w.x);
    }
    if(shop>.5){
      b=vec4(.068,.932,.052,.817);
      wall=metal;
      glazed=.61;
    }
    // Omit stub bays and the occasional service riser. Towers usually
    // have a mechanical level at the roof or between banks of lifts.
    float narrow=step(1.27,pitch.x);
    float top=1.-rampAt(vWall.y-vSort.y+.085,w.y*pitch.y);
    float low=rampAt(vWall.y-.078,w.y*pitch.y);
    float riser=0.;
    if (shop<.5 && vSort.y>22. && office>.5) {
      riser=step(.925,seed2(vec2(id.x,code+51.)));
      if(vSort.y>69. && plan<.618) riser=max(riser,1.-step(.5,abs(id.y-floor(vSort.y*.142))));
      float slat=lineAt(fract(q.y*21.)-.5,.157,w.y*21.);
      wall=mix(wall,metal*(.421+.36*slat*fine),riser);
    }
    vec2 span=b.yw-b.xz;
    vec2 range=min(f-b.xz,b.yw-f);
    vec2 inside=clamp(.5+range/w,0.,1.);
    float fade=smoothstep(.28,.91,px);
    pane=mix(inside.x*inside.y,span.x*span.y,fade)*narrow*top*low*(1.-riser);
    float surround=lineAt(f.y-b.z+.022,.023,w.y)*lineAt(f.x-.5,.43,w.x);
    float joint=lineAt(min(f.x,1.-f.x),.008,w.x);
    float edge=lineAt(min(range.x,range.y)+.013,.019,px);
    wall*=1.+fine*(surround*.23-joint*.247-edge*.37);
    if (pane>.0001) {
      View room=interior(id,f,pitch,b,w,glass,night,shop,n,v,code,vWall.y,office,glazed);
      diffuseColor.rgb=mix(wall,room.wall,pane);
      roomLight=room.light*pane;
    } else diffuseColor.rgb=wall;
    if(vSort.y>18. && family!=0) {
      vec3 trim=mix(vec3(.911,.463,.206),vec3(.247,.574,.813),step(.57,finish));
      // A minority of crowns are edge lit. Low level shop light reflects
      // onto the underside of the projecting canopy above it.
      float crown=lineAt(vSort.y-vWall.y-.388,.082,w.y*pitch.y);
      float wash=exp(-abs(vWall.y-level+.572)*1.76);
      float pilaster=lineAt(fract(q.x*.25+.5)-.5,.006,w.x*.25);
      float accent=plan>.823 ? crown*.583 : plan<.095 ? pilaster*.081*fine : .0;
      roomLight+=trim*night*top*(accent+.104*wash*smoothstep(.48,.96,finish));
    }
  } else {
    float sl=1.-abs(normalize(vNormal*mat3(viewMatrix)).y);
    if(sl>.02 && sl<.8 && vSort.x<.5) {
      float r=vUpY/.3, wr=fwidth(r);
      diffuseColor.rgb*=1.-.22*smoothstep(.55,1.,fract(r))*(1.-smoothstep(.25,.8,wr));
    }
    if (sl<.39) { ${membrane} }
  }
`

export const facades = { frontage, pars: glazing, hotel, city }

export function roof(sh) {
  sh.fragmentShader = sh.fragmentShader.replace(
    '#include <color_fragment>',
    /* glsl */ `
    #include <color_fragment>
    ${membrane}
  `,
  )
}
