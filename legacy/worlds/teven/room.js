// The course is lit by an outdoor environment map. Cut its contribution
// under the roof and add bounce from the pendants, backbar and shop lights.
// Keep those calculations on the building batches, away from the course.
import * as THREE from 'three'
import { surfaces } from '../../src/engine/build.js'
import { HOUSE } from './terrace.js'
import { floorShadow } from './floor-shadow.js'

// The front of the house faces the morning sun. By late afternoon the
// slope and roof shade the entire shop, long before the street lamps
// switch on. Let the fixed lights read against that cooler light.
const fixtures = `
  float cloud=max(uDeck,smoothstep(.42,.734,uCloudy));
  float shade=(1.-smoothstep(.11,.62,uSun.y))*(1.-smoothstep(.02,.47,(mat3(uRoom)*uSun).z));
  float evening=shade*(1.-.79*smoothstep(.0,.54,uLit));
`

const luminaire = `
  {
    ${fixtures}
    // A small source can fall below a pixel on the approach to the ninth.
    // Keep its output above the adjacent illuminated shelf.
    totalEmissiveRadiance+=diffuseColor.rgb*(.54+1.15*cloud+6.1*evening);
  }
`

const plinth = `
  {
    ${fixtures}
    vec3 pos=(uRoom*vec4(vWp,1.)).xyz;
    if(pos.z>8.84&&pos.y<.1){
      // Splash stains by the mulch and a thin overhang at the sill.
      float fleck=fbm3(pos.xy*vec2(1.73,6.3));
      float soil=1.-smoothstep(-1.58,-.66,pos.y+.41*(fleck-.5));
      float lip=smoothstep(-.154,.013,pos.y);
      float damp=1.-.42*soil-.39*lip-.21*uWet*(.28+soil);
      // Sparse iron oxide bands and flecks across the cut mineral faces.
      float seam=fbm3(pos.xy*vec2(6.,24.)+fleck*2.);
      float rust=smoothstep(.598,.73,seam+.22*(fleck-.5));
      vec3 stone=mix(vec3(1.),vec3(.946,.727,.495),rust)*damp;
      reflectedLight.indirectDiffuse*=stone;
      reflectedLight.directDiffuse*=stone;
      // Two louvred path lights, at the same centres as the fittings.
      // Use the perturbed stone normal to let their low grazing light
      // pick out the chips and darken recesses between individual stones.
      vec3 n=mat3(uRoom)*(normal*mat3(viewMatrix));
      vec3 bulb=vec3((pos.x<.57?-4.99:6.14),-.847,9.618)-pos;
      float distance2=dot(bulb,bulb);
      float beam=max(.0,dot(n,normalize(bulb)))/(distance2+.21);
      beam*=smoothstep(-.61,.14,bulb.y);
      reflectedLight.indirectDiffuse+=diffuseColor.rgb*vec3(1.,.625,.29)*beam*(.47*evening+uLit)*stone;
    }
  }
`

const indirect = `
  {
    vec3 pos=(uRoom*vec4(vWp,1.)).xyz;
    vec3 n=mat3(uRoom)*normalize(vWn);
    ${fixtures}
    float inner=1.-smoothstep(8.815,8.975,pos.z);
    if(pos.y>.135&&pos.y<3.319&&abs(pos.x)<13.86&&pos.z>1.799){
      float room=smoothstep(-3.581,-3.458,pos.x)*(1.-smoothstep(11.06,11.31,pos.x))*inner;
      float window=clamp((pos.z-2.09)/6.78,0.,1.);
      // A smaller solid angle of sky reaches the back wall, and very
      // little gets to undersides of shelves and the returns by the jambs.
      float aisle=room*smoothstep(1.62,2.46,pos.x)*smoothstep(4.68,7.22,pos.z);
      float light=.138+.28*window*window+.08*max(.0,n.z)+.112*cloud+.06*uWet;
      float eave=max(smoothstep(12.08,13.85,abs(pos.x)),smoothstep(9.08,10.33,pos.z));
      float terrace=mix(.23+.49*window,1.,eave);
      float exposure=mix(terrace,light,room)*(1.-.29*aisle*cloud);
      float transmission=mix(mix(.91,1.,eave),.283,room);
      vec3 paneTint=mix(vec3(.941,.952,.999),vec3(.866,.929,.981),room);
      paneTint*=mix(vec3(1.),vec3(.63,.78,.997),cloud*aisle);
      reflectedLight.indirectDiffuse*=paneTint*exposure;
      reflectedLight.indirectSpecular*=exposure;
      reflectedLight.directDiffuse*=transmission*paneTint;
      reflectedLight.directSpecular*=transmission;
      // Areas beneath the shop downlights and the bar pendants. Falloff
      // widens with the distance between the lamp and the receiving surface.
      vec2 lamp=mod(pos.xz-vec2(4.294,6.06),vec2(2.288,2.26))-vec2(1.144,1.13);
      float b=mod(pos.x+8.822+1.142,2.284)-1.142;
      float r=length(vec2(b,pos.z-4.786));
      float pendantWidth=max(.25,1.36-.49*pos.y);
      float pendants=exp(-r*r/(pendantWidth*pendantWidth))*smoothstep(-10.2,-9.3,pos.x)*(1.-smoothstep(.34,1.4,pos.x));
      float shop=smoothstep(1.438,2.1,pos.x)*(1.-smoothstep(10.3,11.2,pos.x));
      float spotWidth=max(.17,1.11-.282*pos.y);
      float spot=exp(-dot(lamp,lamp)/(spotWidth*spotWidth))*shop*(1.-smoothstep(7.31,8.34,pos.z));
      float down=(1.54*pendants*(1.-smoothstep(2.12,2.49,pos.y))+.84*spot)*(.31+.69*max(0.,n.y));
      // The pendant shades cast pools across the vertical reeding of the bar.
      down+=.52*pendants*smoothstep(4.91,5.13,pos.z)*(1.-smoothstep(5.19,5.29,pos.z))*smoothstep(.14,1.2,pos.y);
      float bottleShelf=1.-smoothstep(.053,.31,mod(2.236-pos.y,.394));
      float stockShelf=1.-smoothstep(.028,.61,mod(2.356-pos.y,.628));
      float display=exp(-2.69*abs(pos.z-2.294))*smoothstep(.41,.99,pos.y)*(1.-smoothstep(2.449,2.771,pos.y));
      float backlight=display*mix(.58+.79*bottleShelf,1.18+.86*stockShelf,shop)*(1.-smoothstep(7.65,8.17,pos.x));
      float apparel=exp(-1.61*abs(pos.z-2.536))*smoothstep(7.7,8.29,pos.x)*(1.-smoothstep(1.81,2.31,pos.y));
      float ceiling=smoothstep(3.274,3.307,pos.y)*max(.0,-n.y);
      float lampPower=.376+.998*evening+.43*uLit+.158*cloud+.046*uWet;
      vec3 fill=vec3(1.,.68,.386)*(down+backlight+.57*apparel+.103+ceiling*.19);
      fill*=1.-(.36+cloud*.581)*aisle;
      // Light spilling from the illuminated returns by both entrances.
      vec2 jamb=vec2(abs(pos.x)-11.58,pos.z-5.593);
      fill+=vec3(1.,.62,.331)*exp(-dot(jamb,jamb)*.51)*max(.0,2.24-pos.y)*.24;
      reflectedLight.indirectDiffuse+=diffuseColor.rgb*fill*lampPower;
      // Stock on the display case sits below a shallow overhang.
      vec2 caseEdge=vec2(abs(abs(pos.x-7.0815)-.909)-.308,abs(pos.z-7.061)-1.18);
      float cabinet=1.-smoothstep(-.048,.117,max(caseEdge.x,caseEdge.y));
      float inset=cabinet*(1.-smoothstep(.919,.963,pos.y));
      float lip=smoothstep(-.235,-.007,caseEdge.x);
      reflectedLight.indirectDiffuse*=1.-(.79-.49*lip)*inset;
      reflectedLight.indirectSpecular*=1.-.689*inset;
      // Broad, cool reflections of the actual window on the tap towers,
      // display tops, polished club heads and bottle shoulders.
      vec3 eye=mat3(uRoom)*normalize(cameraPosition-vWp);
      #ifdef CLUB_BOARDS
      bool varnish=n.y>.01;
      #else
      bool varnish=false;
      #endif
      if(metalnessFactor>.2||varnish){
        vec3 grain=mat3(uRoom)*(normal*mat3(viewMatrix));
        vec3 ray=reflect(-eye,mix(n,grain,.53));
        vec2 pane=pos.xy+ray.xy*(8.897-pos.z)/max(.013,ray.z);
        float edge=min(min(11.16-pane.x,pane.x+11.16),min(3.17-pane.y,pane.y-.14));
        float glint=smoothstep(-.65,.55,edge)*smoothstep(.04,.21,ray.z);
        glint*=max(.0,1.-1.86*uLit);
        if(varnish){
          float fresnel=.026+.715*pow(1.-clamp(dot(n,eye),0.,1.),5.);
          // The grain breaks up the skylight in the satin finish. Preserve
          // the wood colour through the stronger reflection at grazing angles.
          float satin=.97+.33*(vnoise(pos.xz*vec2(146.,4.))-.5);
          float sky=.36+smoothstep(.94,1.98,pane.y);
          // Satin walnut reflects the broad lower panes most clearly at
          // the window end. The high sill cuts light near the aisle.
          float frame=smoothstep(.014,.186,min(abs(pane.x-7.897),abs(pane.x-6.266)));
          sky=mix(sky,.27+1.64*smoothstep(6.76,8.15,pos.z)*(.39+.61*frame),cabinet);
          vec2 towel=abs(pos.xz-vec2(7.931,7.981))-vec2(.163,.167);
          vec2 stack=abs(pos.xz-vec2(7.965,7.551))-vec2(.241,.197);
          float visible=smoothstep(-.013,.052,min(max(towel.x,towel.y),max(stack.x,stack.y)));
          reflectedLight.indirectDiffuse*=.43+.57*visible;
          reflectedLight.indirectSpecular+=vec3(.94,1.13,1.452)*glint*fresnel*satin*sky*visible*(1.-inset);
        }else{
          vec3 colour=mix(vec3(.17),diffuseColor.rgb,.72);
          reflectedLight.indirectSpecular+=vec3(.554,.642,.761)*glint*colour;
          if(pos.x>6.18&&pos.x<8.89&&pos.z>8.26&&pos.y<1.28){
            // Warm timber below the shop window, a dark frame at its
            // centre and a narrow, bright reflection on the polished lip.
            float rim=exp(-71.*(ray.y-.36)*(ray.y-.36));
            vec3 returnLight=vec3(.51,.217,.053)*(1.-smoothstep(-.73,-.12,ray.y));
            returnLight+=vec3(.91,.955,1.)*rim;
            reflectedLight.indirectSpecular+=returnLight*colour*(1.-uLit);
          }
          float shoulder=smoothstep(.18,.91,n.y)*backlight;
          reflectedLight.indirectSpecular+=vec3(1.,.677,.31)*(.009+.108*shoulder)*(down+backlight)*lampPower;
          if(pos.x<1.28&&backlight>.05){
            // A vertical return reflects as a narrow ribbon in each
            // curved bottle. The cool strip moves with the observer.
            float line=ray.x-.366;
            float shine=exp(-135.*line*line)*smoothstep(.42,.91,ray.z);
            reflectedLight.indirectSpecular+=vec3(.297,.39,.45)*shine*backlight*(1.-1.65*uLit);
          }
        }
      }
      if(pos.y>1.184&&pos.y<1.237&&pos.x<1.255&&pos.x> -9.56&&abs(pos.z-4.762)<.505){
        // Honed counter stone and the diffuse image of the brass lamps.
        float aggregate=.67*vnoise(pos.xz*212.)+.33*fbm3(pos.xz*39.);
        reflectedLight.indirectDiffuse*=.895+.211*aggregate;
        vec2 hit=pos.xz-eye.xz*1.231/max(.07,eye.y);
        float lampX=mod(hit.x+8.822+1.142,2.284)-1.142;
        vec2 offset=vec2(lampX,hit.y-4.786);
        float glow=exp(-dot(offset,offset)*2.23)*smoothstep(-10.,-8.86,hit.x)*(1.-smoothstep(.32,1.41,hit.x));
        reflectedLight.indirectSpecular+=vec3(1.,.72,.46)*glow*lampPower*.255*max(.0,n.y);
      }
      // Light reflected up from the terrace and the pale paving.
      reflectedLight.indirectDiffuse+=diffuseColor.rgb*ceiling*vec3(.08,.054,.049)*(.41+window)*(1.-uLit);
      #ifdef CLUB_FLOOR
      if(pos.y<.157){
        // The tile strip beyond the mat catches the sky between the cases.
        float spill=(1.-smoothstep(.34,.71,abs(pos.x-7.0815)))*smoothstep(8.05,8.72,pos.z);
        reflectedLight.indirectSpecular+=vec3(.041,.063,.09)*spill*window*(1.-uLit);
        // Furniture meets the mat in soft-edged, grounded contact patches.
        vec2 q=caseEdge+vec2(.03,.086);
        vec2 till=abs(pos.xz-vec2(3.064,4.402))-vec2(1.196,.405);
        vec2 displayCase=abs(pos.xz-vec2(5.911,4.031))-vec2(1.49,.507);
        float distance=min(length(max(q,0.)),min(length(max(till,0.)),length(max(displayCase,0.))));
        float bar=length(max(abs(pos.xz-vec2(-4.132,4.718))-vec2(5.349,.416),0.));
        float foot=min(length(pos.xz-vec2(-5.551,7.604)),length(pos.xz-vec2(-2.071,7.513)))-.275;
        foot=min(foot,length(pos.xz-vec2(-10.032,7.37))-.32);
        float contact=.31+.69*smoothstep(.0,.36,min(distance,min(foot,bar)));
        vec2 uv=vec2(pos.x+14.,pos.z)/vec2(28.,10.);
        contact*=1.-texture2D(uFurniture,uv).r*uDetail;
        reflectedLight.indirectDiffuse*=contact;
        reflectedLight.indirectSpecular*=contact;
      }
      #endif
    }
  }
`

export function shadeRooms(shell, furniture, rotor) {
  const inverse = new THREE.Matrix4().makeRotationY(HOUSE.a).setPosition(HOUSE.x, HOUSE.y, HOUSE.z).invert()
  const detail = { value: 1 },
    permanent = { value: 1 }
  const contact = { value: floorShadow(furniture, inverse) }
  const fixed = new Map(),
    movable = new Map()
  for (const g of [shell, furniture, rotor])
    for (const o of g.children) {
      const source = o.material
      if (source === surfaces.pv) continue
      const materials = g === shell ? fixed : movable
      if (!materials.has(source)) {
        const m = source.clone()
        m.customProgramCacheKey = () => source.customProgramCacheKey() + '-club'
        m.onBeforeCompile = (shader, rd) => {
          source.onBeforeCompile(shader, rd)
          shader.uniforms.uRoom = { value: inverse }
          // Shelf lighting and fixed timber stay at full coverage. Fade the
          // stock and fine furniture over several metres of the ninth approach.
          shader.uniforms.uRoomCoverage = g === shell ? permanent : detail
          const lighting =
            source === surfaces.luminaire ? luminaire : source === surfaces.block ? plinth : indirect
          if (source === surfaces.boards)
            shader.fragmentShader = '#define CLUB_BOARDS\n' + shader.fragmentShader
          if (source === surfaces.tile || source === surfaces.carpet) {
            shader.uniforms.uDetail = detail
            shader.uniforms.uFurniture = contact
            shader.fragmentShader =
              '#define CLUB_FLOOR\nuniform float uDetail; uniform sampler2D uFurniture;\n' +
              shader.fragmentShader
          }
          shader.fragmentShader =
            'uniform mat4 uRoom; uniform float uRoomCoverage, uDeck;\n' +
            shader.fragmentShader
              .replace(
                '#include <clipping_planes_fragment>',
                `#include <clipping_planes_fragment>
            if(uRoomCoverage<1.&&coverageSample(gl_FragCoord.xy+vec2(33.,8.),uFrame)>uRoomCoverage)discard;`,
              )
              .replace('#include <aomap_fragment>', '#include <aomap_fragment>\n' + lighting)
        }
        materials.set(source, m)
      }
      o.material = materials.get(source)
    }
  return detail
}
