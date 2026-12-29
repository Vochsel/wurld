// Keep luminance continuous as a real opening dwindles to a few subpixels.
// All dimensions are fractions of the bay except where multiplied by pitch.
export const glazing = /* glsl */ `
  struct View { vec3 wall; vec3 light; };
  float plain=0.;  // 1: the frame and bars are drawn outside
  float seed2(vec2 id) { return hash31(vec3(id,2.734)); }
  float lineAt(float x, float radius, float pixel) {
    float p=max(.00001,pixel);
    return clamp((min(x+.5*p,radius)-max(x-.5*p,-radius))/p,0.,1.);
  }
  float rampAt(float x, float pixel) {
    return clamp(.5+x/max(.00001,pixel),0.,1.);
  }
  // Reflection of the skyline and a second, more distant layer of buildings.
  // As the eye passes a room the reflection and room parallax travel in
  // opposite directions. A bowed lite shifts the reflected angle very slightly.
  vec3 surroundings(vec3 dir, vec2 uv, float height, float night, float px, float bend) {
    float bearing=atan(dir.z,dir.x)*14.1;
    float horizon=dir.y+height*.00232;
    float field=bearing+.18*bend*uv.x;
    horizon+=.022*bend*uv.y;
    vec2 panes=vec2(field,horizon*36.);
    float line=seed2(vec2(floor(field),3.75));
    float high=.625*pow(line,2.)-.162;
    float softness=.026+px*.087;
    float sky=smoothstep(high-softness,high+softness,horizon);
    float haze=.25*seed2(vec2(floor(2.24*field),12.55));
    float far=smoothstep(haze-softness,haze+softness,horizon);
    vec3 clouds=mix(vec3(.56,.614,.65),vec3(.137,.288,.437),smoothstep(-.16,.88,dir.y));
    float falloff=.69+.31*sin(3.4*dir.x-6.1*dir.y+dir.z);
    clouds*=falloff;
    vec3 city=mix(vec3(.023,.044,.056),vec3(.167,.195,.179),.78*line);
    vec3 day=mix(city,mix(vec3(.253,.297,.302),clouds,far),sky);
    vec3 dusk=mix(vec3(.007,.01,.026),vec3(.043,.056,.103),sky);
    dusk+=vec3(.056,.032,.021)*sky*exp(-3.7*abs(dir.y));
    float rows=seed2(floor(panes*vec2(4.,1.)));
    vec2 bar=abs(fract(panes*vec2(4.,1.))-.5);
    float glint=(1.-sky)*smoothstep(.875,1.,rows)*(1.-smoothstep(.18,.5,max(bar.x,bar.y)))*(1.-smoothstep(.015,.13,px));
    dusk+=mix(vec3(.59,.252,.092),vec3(.284,.373,.491),line)*glint;
    return mix(day,dusk,night);
  }
  // Lighting belongs to tenants. A meeting room spans several panes, while
  // two adjacent guest rooms can be occupied independently. Floors share
  // colour temperatures and after-hours lighting at different strengths.
  View interior(vec2 id, vec2 f, vec2 pitch, vec4 glass, vec2 pixel, vec3 tint,
                float night, float shop, vec3 n, vec3 v, float building,
                float height, float office, float glazed) {
    // Keep the floor circuit at the corner, but never mirror the entire
    // tenancy and its curtains onto the adjoining elevation.
    id.x+=11.*floor(dot(n.xz,vec2(32.,11.))+.5);
    vec2 span=max(vec2(.08),glass.yw-glass.xz);
    vec2 uv=(f-glass.xz)/span;
    vec2 m=min(f-glass.xz,glass.yw-f)*pitch;
    vec2 p=pixel/span;
    float scale=max(p.x,p.y);
    float far=smoothstep(.107,.535,scale);
    float distant=smoothstep(.49,1.25,max(pixel.x,pixel.y));
    float floorId=id.y+building;
    float storey=seed2(vec2(floorId,4.17));
    float circuit=seed2(vec2(floorId,31.21));
    float kind=seed2(vec2(building,35.1));
    float tenancy=seed2(vec2(building,11.38));
    float cluster=mix(1.,2.+floor(circuit*4.),office);
    vec2 suite=vec2(floor((id.x+floor(storey*4.))/cluster)+building*.25,floorId);
    float shade=seed2(suite+3.2), key=seed2(suite+17.9);
    float bedroom=seed2(id+vec2(building,12.3));
    float warm=mix(seed2(suite+31.),.42*kind+.58*circuit,office*.85);
    float factor=clamp(.12+.47*tenancy+.24*(storey-.5)+office*.27*(storey-.48),.04,.87);
    float coverage=mix(factor,.59+.29*kind,shop);
    float activity=step(1.-coverage,key);
    float power=mix(.036+.677*shade*shade,(.071+.278*storey)*(.68+.68*shade),office);
    float strength=mix(activity*power*(.67+bedroom*.568),coverage*(.262-.052*office),distant);
    vec3 bulb=mix(vec3(1.,.384,.128),vec3(1.,.841,.643),warm);
    bulb=mix(bulb,mix(vec3(.621,.791,1.),vec3(1.,.873,.654),warm),office*mix(.421,.947,kind));
    if(warm>.868 && office<.5) bulb=vec3(.661,.788,.958);
    if(warm<.222 && office>.5) bulb=vec3(.747,.867,.792);
    vec3 reflected=reflect(-v,n);
    float cosine=clamp(dot(n,v),0.,1.);
    float grazing=pow(1.-cosine,4.);
    vec3 outside=surroundings(reflected,uv-.5,height,night,scale,bedroom-.46);
    vec3 base=tint*(.237+.201*shade);
    vec3 mirror=outside*(.105+.166*glazed+(.576+.092*glazed)*grazing)*(.876+.253*bedroom);
    vec3 light=bulb*strength*(night*1.095+.09);
    vec3 average=mirror+light*.55;
    if (far>=.999) return View(base,average);

    vec3 ray=vec3(-dot(v,cross(vec3(0.,1.,0.),n)),-v.y,-max(.038,cosine));
    vec3 room=vec3(.5*pitch,2.48+shade*2.54);
    vec3 origin=vec3((f-.5)*pitch,0.);
    // A parallel ray never hits that side. Avoid zero divisions along
    // the axes, especially at the centred frame of a long dolly.
    vec3 walls=(room-sign(ray)*origin)/max(abs(ray),vec3(.00001));
    float t=min(walls.x,min(walls.y,walls.z));
    vec3 hit=(origin+ray*t)/room;
    float rear=step(walls.z,t+.001), side=step(walls.x,t+.001);
    float ceiling=step(walls.y,t+.001)*step(.0,hit.y);
    float floorLine=smoothstep(-.95,-.58,hit.y);
    vec2 coord=vec2(mix(hit.x,hit.z*2.+1.,side),hit.y);
    float variant=seed2(suite+41.19);
    float art=lineAt(coord.x+.31-.42*variant,.317,scale)*lineAt(coord.y-.11,.257,scale)*rear;
    float cabinet=lineAt(coord.x-.58,.29,scale)*(1.-rampAt(coord.y+.26,scale))*(1.-ceiling);
    float desk=lineAt(coord.y+.379,.045,scale)*lineAt(coord.x,.75,scale);
    float frame=lineAt(abs(coord.x)-.841,.024,scale);
    float wash=(.385+.176*side+.4*ceiling-.246*art-.245*cabinet-.243*desk-.163*frame);
    wash=max(.028,wash*(.28+.72*floorLine)*(.76+.24*variant));
    wash*=1.-.31*smoothstep(.56,1.,abs(coord.x));
    float lampX=variant>.5 ? .514 : -.485;
    vec2 lampUv=(coord-vec2(lampX,-.032))*vec2(5.8,4.8);
    float lamp=(exp(-length(lampUv)*.934)+lineAt(lampUv.x,.46,scale*6.)*lineAt(lampUv.y,.343,scale*6.))*rear;
    float top=ceiling*lineAt(hit.z+.44,.033,scale)*lineAt(hit.x,.537,scale);
    float cove=lineAt(coord.y-.764,.054,scale)*(1.-ceiling);
    float fixtures=mix(lamp*.931+.386*cove*step(.65,shade),.975*top+.532*cove,office);
    vec2 drape=uv + .19*ray.xy/max(.32,-ray.z)/pitch;
    // Drawn curtains, a sheer inner layer, or a roller blind, set a
    // little behind the transom. Vary fullness, material and fall.
    float fabric=seed2(id+vec2(23.04,building));
    float width=.037+.481*pow(fabric,2.53);
    float left=width*(.4+1.12*shade);
    float right=width*(.66+.85*variant);
    float curtain=1.-rampAt(min(drape.x-left,1.-drape.x-right),p.x+.03);
    float folds=cos(drape.x*mix(46.,119.,shade)+.28*sin(drape.y*4.17));
    float fold=.81+.19*folds*(1.-smoothstep(.004,.042,p.x));
    float covered=mix(.749,.35,office);
    float blind=step(covered,fabric)*rampAt(drape.y-(.06+.87*shade),.012+p.y);
    curtain=max(curtain*(1.-office),blind);
    fold=mix(fold,.72+.116*cos(uv.y*139.)*(1.-smoothstep(.008,.032,p.y)),blind);
    vec3 muslin=mix(vec3(.156,.123,.098),vec3(.701,.672,.586),variant);
    vec3 fabricC=mix(muslin,vec3(.501,.526,.532),office)*fold;
    vec3 colour=mix(vec3(.061,.053,.047),vec3(.231,.212,.184),shade)*wash;
    colour=mix(colour,fabricC*(.39+.117*shade),curtain);
    float softLight=mix(wash+.053+fixtures,fold*(.22+.39*variant),curtain);
    float edge=lineAt(min(m.x,m.y),mix(.083,.04,glazed),max(pixel.x*pitch.x,pixel.y*pitch.y));
    float bars=0.;
    float divisions=pitch.x>4.1?3.:pitch.x>2.4||office<.5?2.:1.;
    if (divisions>1.) bars=lineAt(fract(uv.x*divisions+.5)-.5,.029*divisions/(span.x*pitch.x),p.x*divisions);
    if(shop>.5 || (kind>.61 && office<.5)) bars=max(bars,lineAt(uv.y-.813,.016,p.y));
    float joinery=clamp(max(bars*.96,edge*.85),0.,1.)*(1.-plain);
    vec3 frameC=mix(vec3(.034,.038,.039),vec3(.183,.169,.147),kind*kind);
    float shadow=1.-.36*smoothstep(.69,1.,uv.y);
    vec3 surface=mix(colour+tint*.13,frameC,joinery)*shadow;
    vec3 radiance=(mirror*(.863-.323*curtain)+light*softLight*shadow)*(1.-joinery*.916);
    return View(mix(surface,base,far),mix(radiance,average,far));
  }
`
