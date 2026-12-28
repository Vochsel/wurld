import { footwear, tailoring, cotton } from './sportswear.js'
import { microtexture } from '../../kit/world/microtexture.js'
import { Matrix4, Vector4 } from 'three'
import { G } from '../shared.js'

// Inverse hand binding gives measurements in metres from the wrist,
// independent of whether the hand is loose, on a trolley or on a club.
const details = /* glsl */ `
  uniform mat4 cuffFrame;
  uniform vec4 faceFit;
  uniform vec4 style;
  uniform vec4 complexion;
  uniform vec3 eyePigment;
  uniform float rainWear;
  uniform float clock;
  uniform float pageHeight;
  float wardrobeLine(float d,float radius,float pixel) {
    return 1.-smoothstep(radius-pixel,radius+pixel,abs(d));
  }
  // A tapered cut reaches the neck at the centre and rides higher
  // around the ears. Both the short growth on the skin and the longer
  // strands sample this boundary in head space, even inside the cap.
  float hairline(vec3 q){
    float temples=smoothstep(.021,.076,abs(q.x));
    float corner=smoothstep(-.151,-.093,q.z);
    return -.079+.025*temples+.031*corner+
      .0017*sin(q.x*185.+q.z*64.)+.0011*sin(464.*q.x);
  }
  vec3 cabretta(vec3 p,float pixel,float nap,float weave) {
    float back=1.-smoothstep(-.011,.003,p.y);
    float cuff=p.x+.004*abs(p.z/.032);
    float elastic=1.-smoothstep(.005,.011,cuff);
    float welt=wardrobeLine(cuff-.008,.00095,pixel)+wardrobeLine(cuff+.006,.00075,pixel);
    float piping=abs(p.z+.004)-.0275-.041*p.x;
    float edge=wardrobeLine(piping,.00059,pixel);
    vec2 tab=vec2(p.x-.030,p.z+.016);
    float band=length(max(abs(tab)-vec2(.012,.023),0.))-.0054;
    float closure=(1.-smoothstep(-pixel,pixel,band))*back;
    float disc=length(tab-vec2(.001,.006));
    float badgeMask=wardrobeLine(disc,.010,pixel)*closure;
    float rim=wardrobeLine(disc-.0085,.00054,pixel);
    float emblem=wardrobeLine(tab.x+.003-abs(tab.y-.006)*.91,.00105,pixel);
    float seam=wardrobeLine(band,.001,pixel)*back;
    float dash=smoothstep(.18,.5,fract((p.x+p.z)*262.));
    vec2 dotGrid=p.xz/.0068;
    dotGrid.y+=floor(dotGrid.x)*.5;
    float vent=wardrobeLine(length(fract(dotGrid)-.5)*.0068,.0007,pixel);
    vent*=back*smoothstep(.055,.065,p.x)*(1.-smoothstep(.00064,.002,pixel));
    float dim=.09*elastic+.17*welt+.25*edge+.29*seam+.41*vent;
    vec3 leather=vec3(.69,.671,.623)*(1.-dim+.22*nap+weave*.59);
    leather*=1.-.066*closure+.14*dash*(seam+edge);
    vec3 badge=mix(vec3(.023,.031,.043),vec3(.57,.604,.554),max(rim,emblem));
    return mix(leather,badge,badgeMask);
  }
`

// The material regions and occlusion field are baked by figures/players.py.
// Draw fabric, hair, eyes and skin with a single skinned instance.
const albedo = /* glsl */ `
  vec4 atlas = texture2D(map, vMapUv);
  vec2 garmentUV=vMapUv*vec2(1.,pageHeight);
  vec2 threadUV = garmentUV * vec2(17.6,14.08);
  vec4 twill = texture2D(fabric,threadUV) - .5;
  vec4 nap = texture2D(fabric,threadUV*.22) - .5;
  vec3 bindPoint=vKit.xyz;
  float cavity=vKit.w;
  float weather=max(vMore.w,rainWear*step(-1.5,vHand));
  float pixel=max(.00017,.54*max(length(dFdx(bindPoint)),length(dFdy(bindPoint))));
  bool polo=vPart<.5;
  bool skin=vPart>.5 && vPart<1.5;
  bool detail=vPart>8.5 && vPart<9.5;
  bool trim=vPart>9.5;
  bool strand=(vPart>1.5 && vPart<2.5)||detail;
  bool chinos=vPart>2.5 && vPart<3.5;
  bool sneaker=vPart>3.5 && vPart<4.5;
  bool iris=vPart>4.5&&vPart<5.5;
  bool belt=vPart>5.5 && vPart<8.5;
  bool glove=skin && vHand>.19 && bindPoint.x>0.;
  vec3 cloth=twillColour(vMore.y);
  vec3 dye=atlas.rgb;
  float tone=dot(dye,vec3(.26,.64,.1));
  float weave=.18*twill.b+.12*twill.r+.122*nap.g+.095*nap.r;
  float cornea=0.;
  if (polo) {
    dye=faceFit.w>.5?jersey(vTop.rgb,bindPoint,garmentUV,faceFit.w,faceFit.w,pixel,weave,nap):
      vTop.rgb*clamp(tone*2.47,.024,1.5)*(1.+weave*.77);
  } else if (chinos) {
    dye=faceFit.w>.5?gabardine(cloth,garmentUV,pixel,weave,nap):cloth*(1.+.32*weave);
  } else if (trim){
    dye=hardware(cloth,garmentUV,pixel,weave);
  } else if (belt) {
    if(vPart<6.5) {
      dye=beltLeather(vMore.y,faceFit.w,garmentUV,pixel,weave);
    } else if(vPart<7.5){
      dye=cloth*(.91+weave);
    } else dye=vec3(.346,.351,.334);
  } else if (detail) {
    float grain=clamp((garmentUV.x-.055)/.265,0.,1.);
    float tip=clamp((garmentUV.y-.37)*10.,0.,1.);
    dye=strandTint*(.37+.92*grain*grain)*(.9+.27*tip)+.004*twill.b;
    if(garmentUV.x>.46){
      float fibre=clamp((garmentUV.x-.508)*2.67,0.,1.);
      float sheen=.441+.352*pow(sin(garmentUV.y*6.2),2.);
      dye=strandTint*(.516+1.28*fibre)*sheen*(1.+.419*nap.g+.457*twill.g);
      if(garmentUV.x>.921)dye=vec3(.012,.017,.021)*(1.12+weave);
    }
    // Don't leave full-length dark whiskers below the taper, where
    // the underlying cards have already given way to short stubble.
    vec3 q=(bindPoint-vec3(0.,faceFit.x,faceFit.y))*faceFit.z;
    float root=smoothstep(.017,.04,q.y-hairline(q));
    diffuseColor.a=garmentUV.x>.46?1.:max(root,smoothstep(-.109,-.08,q.z));
  } else if (strand) {
    diffuseColor.a=atlas.a;
    bool brow=vMapUv.x>.5;
    if (brow) {
      float browTint=smoothstep(.717,.720,vMapUv.x);
      if(pageHeight>1. && browTint<.5)discard;
      float mask=mix(.56,.664,browTint);
      diffuseColor.a=smoothstep(mask-.11,mask+.23,atlas.a);
      dye=mix(mix(vec3(.051,.031,.019),vec3(.119,.108,.095),style.x),vec3(.031,.015,.01),browTint);
      dye*=1.41-atlas.a*.53+.44*nap.g;
    }
    else {
      float silver=smoothstep(-.16,.39,nap.r*.18+twill.g*.5+.124)*style.x;
      dye=mix(dye,vec3(.24,.216,.187)*(.47+tone*1.2),silver);
      dye*=style.y*(1.+.49*nap.g+.28*twill.g);
      if(pageHeight>1. && vFace.z>.5){
        vec2 sheet=vFace.xy;
        float lift=.031*smoothstep(.018,.066,bindPoint.y-faceFit.x)*smoothstep(.021,.099,sheet.y);
        sheet.y-=lift;
        vec3 front=texture2D(map,vec2(0.,2./3.)+sheet*vec2(1.,1./3.)).rgb;
        vec3 side=texture2D(map,vec2(0.,2./3.)+vFace.zw*vec2(1.,1./3.)).rgb;
        vec3 q=(bindPoint-vec3(0.,faceFit.x,faceFit.y))*faceFit.z;
        float profile=smoothstep(.036,.069,abs(q.x)-.23*q.z);
        vec3 growth=mix(front,side,profile);
        float luma=dot(growth,vec3(.21,.68,.11));
        float root=smoothstep(-.036,.06,q.y)*smoothstep(-.173,-.13,q.z);
        float undertone=1.-smoothstep(.023,.064,growth.r-growth.g);
        float scalp=smoothstep(.035,.079,luma)*smoothstep(.08,.153,luma+.01);
        undertone*=1.-scalp*(1.-style.x);
        dye=mix(dye,dye*.91+vec3(.087,.082,.071),style.x);
        dye=mix(dye,min(growth,2.2*strandTint)*.855,root*undertone*.81);
        diffuseColor.a*=smoothstep(.632,.886,cavity+nap.g*.071);
        dye+=style.x*vec3(.048,.046,.045)*(.83+twill.r);
        float rear=1.-smoothstep(-.106,-.079,q.z);
        float base=1.-smoothstep(.004,.068,q.y-hairline(q)+.011*nap.g+.009*twill.r);
        float taper=rear*base;
        vec3 fringe=faceFit.w==3.||faceFit.w==5.?vec3(.077,.034,.018):vec3(.153,.069,.038);
        dye=mix(dye,fringe*(.78+nap.g*.36+weave),taper*.851);
        diffuseColor.a*=1.-.964*taper;
        dye=max(dye,.45*strandTint);
        dye*=1.+.231*nap.r+.153*twill.g;
      }
    }
  } else if (sneaker) {
    dye=faceFit.w>.5?performanceShoe(garmentUV,faceFit.w,pixel,weave,nap.r):dye*(.81+weave);
  } else if(glove) {
    vec3 hand=(cuffFrame*vec4(bindPoint,1.)).xyz;
    dye=cabretta(hand,pixel,nap.r,weave)*(.83+.28*tone);
  } else if(skin) {
    dye*=complexion.rgb*(1.+.139*twill.r+.134*nap.a+.072*nap.r);
    // Match exposed arms at the sleeve, including the different hand
    // and forearm exposure on the two darkest body atlases. Keep the
    // lighter palm and the warm edge of each ear.
    float armSkin=smoothstep(.169,.273,abs(bindPoint.x));
    float handSkin=armSkin*smoothstep(.49,.62,abs(bindPoint.x));
    float limb=max(armSkin,1.-smoothstep(.793,.925,bindPoint.y));
    if(faceFit.w==3.){
      vec3 side=mix(vec3(.991),vec3(.624,.564,.562),limb);
      side*=1.-.393*handSkin;
      dye*=side;
    }else if(faceFit.w==5.){
      dye*=1.-.147*limb;
    }else{
      dye*=1.-.084*armSkin;
    }
    // The light palm patch in the original body texture clips when
    // scaled up to match a darker neck. Compress just that highlight.
    float handWeight=smoothstep(.235,.368,-vHand)*step(-1.01,vHand);
    float lightness=dot(dye,vec3(.22,.69,.09));
    float palm=handWeight*smoothstep(.16,.49,lightness);
    dye*=mix(vec3(1.),vec3(.315,.237,.213)/max(.34,lightness),palm);
    vec3 q=(bindPoint-vec3(0.,faceFit.x,faceFit.y))*faceFit.z;
    float side=abs(q.x);
    float beard=smoothstep(-.068,-.038,q.z)*smoothstep(-.111,-.099,q.y);
    float jaw=-.080+.063*smoothstep(.024,.078,side);
    beard*=1.-smoothstep(jaw-.009,jaw+.008,q.y);
    beard*=1.-smoothstep(.066,.078,side);
    float lip=length(vec2(side*.57,q.y+.065));
    float upper=smoothstep(.008,.013,lip)*(1.-smoothstep(.016,.023,lip))*(1.-smoothstep(-.055,-.051,q.y));
    beard=max(beard,upper*smoothstep(.005,.014,q.z));
    float grain=clamp(.62+.74*twill.r+.61*nap.g,0.,1.);
    dye*=mix(vec3(1.),vec3(.35,.494,.536),style.z*grain*beard);
    if(q.z<-.082 && q.y>-.11){
      float line=q.y-hairline(q)+.009*nap.r+.009*twill.g;
      float shadow=smoothstep(-.009,.046,line)*(1.-smoothstep(-.124,-.082,q.z));
      vec3 stubble=strandTint*(.55+.66*grain+.15*nap.r);
      dye=mix(dye,stubble,shadow*(.752+.248*smoothstep(.025,.082,line)));
    }
    if(pageHeight>1.&&q.y>-.158&&q.z>-.113){
      vec2 extent=vec2(1.,1./3.);
      vec2 origin=vec2(0.,2./3.);
      vec3 front=texture2D(map,origin+vFace.xy*extent).rgb;
      vec3 profile=texture2D(map,origin+vFace.zw*extent).rgb;
      float across=side-.43*q.z;
      float blend=smoothstep(.044,.081,across);
      float nose=1.-smoothstep(.042,.061,side);
      blend*=1.-nose*smoothstep(-.039,.008,q.z);
      float reach=smoothstep(-.099,-.061,q.z);
      float throat=smoothstep(-.137,-.104,q.y);
      float browLine=1.-smoothstep(.057,.077,q.y);
      float sampleWeight=reach*throat*browLine;
      vec3 capture=mix(front,profile,blend);
      dye=mix(dye,capture*vec3(.81,.85,.864)*complexion.w,sampleWeight);
      // Contact shadow beneath the forelock. Taper towards the temples.
      float falloff=1.-smoothstep(.048,.063,side);
      float edge=.074-.011*falloff-.009*side;
      dye*=1.-.21*smoothstep(edge-.019,edge,q.y)*smoothstep(-.029,.009,q.z);
    }
  } else if(iris){
    // The two circular eye islands have their own centre in the atlas.
    // Use the photograph for the radial fibres, adding central shadow,
    // a dark limbal ring, a small moving gaze and upper-lid occlusion.
    vec2 lens=(garmentUV*2048.-vec2(644.,1668.))/376.;
    vec2 uv=(lens-((lens.x>lens.y)?vec2(.704,.296):vec2(.296,.704)))/.112;
    float t=clock*.76+vMore.x*161.;
    uv+=vec2(.081*tanh(5.*sin(t)*cos(.79*t)),.027*sin(4.1*t)+.012);
    float radial=length(uv);
    vec3 ring=eyePigment*(.57+.57*smoothstep(.011,.32,tone)+.28*twill.r);
    ring*=.76+.34*smoothstep(-.41,.72,uv.y);
    ring*=1.-.71*smoothstep(.73,.98,radial);
    float dilation=.412-.049*step(-1.5,vHand);
    ring=mix(vec3(.0024),ring,smoothstep(dilation-.02,dilation+.11,radial));
    dye=mix(ring,vec3(.238,.197,.166),smoothstep(.85,1.078,radial));
    float width=clamp(132.*pixel,.025,.27);
    float flash=length(uv+vec2(.245,.29));
    cornea=wardrobeLine(flash,.112,width)+.33*wardrobeLine(length(uv-vec2(.046,-.368)),.054,width);
    cornea*=1.-smoothstep(.00046,.0012,pixel);
    float lid=(bindPoint.y-faceFit.x)*1000.;
    dye*=.893-.66*smoothstep(-2.3,3.6,lid);
    dye*=.39+.61*smoothstep(.63,.96,cavity);
  }
  if(vMore.z<.995 && thinned(gl_FragCoord.xy)>vMore.z)discard;
  if ((polo||chinos||trim)&&!gl_FrontFacing) dye*=.28;
  diffuseColor.rgb=dye*mix(.63,1.,cavity);
  diffuseColor.rgb*=1.-weather*(skin?.044:.19);
`

const response = /* glsl */ `
  float facing=clamp(abs(dot(normal,normalize(vViewPosition))),0.,1.);
  float rim=pow(1.-facing,3.);
  vec3 ambient=reflectedLight.indirectDiffuse;
  float ao=mix(.15,1.,pow(cavity,1.2));
  float sheen=smoothstep(.027,.42,facing);
  reflectedLight.indirectDiffuse*=ao;
  reflectedLight.indirectSpecular*=ao*mix(.25,1.,sheen);
  reflectedLight.directSpecular*=mix(.15,1.,sheen)*mix(.73,1.,cavity);
  if(skin&&!glove){
    #if NUM_DIR_LIGHTS>0
      float side=dot(normal,directionalLights[0].direction);
      float wrap=saturate((side+.31)/1.31)-saturate(side);
      reflectedLight.directDiffuse+=sunLight*RECIPROCAL_PI*diffuseColor.rgb*wrap*vec3(.83,.39,.26);
    #endif
    reflectedLight.indirectDiffuse+=ambient*vec3(.194,.062,.036)*cavity*(.43+rim);
    float exposure=smoothstep(.011,.067,bindPoint.y-faceFit.x+.075);
    reflectedLight.indirectDiffuse+=ambient*exposure*cavity*vec3(.214,.262,.305);
    reflectedLight.directSpecular*=.649;
    reflectedLight.indirectSpecular*=.56;
  }else if(iris){
    vec3 ray=reflect(-normalize(vViewPosition),normal);
    vec3 glint=normalize(vec3(-.51,.63,.784));
    float highlight=pow(saturate(dot(ray,glint)),138.);
    reflectedLight.indirectSpecular+=vec3(.57,.61,.66)*(highlight+.75*cornea)*cavity*saturate(length(ambient)*167.);
  }else if(strand){
    reflectedLight.directSpecular*=.42;
    reflectedLight.indirectSpecular*=.27;
    reflectedLight.indirectDiffuse+=(ambient+.31*reflectedLight.directDiffuse)*rim*.49;
  }else if(!iris){
    reflectedLight.indirectDiffuse+=(ambient+.29*reflectedLight.directDiffuse)*rim*(strand?.32:.106);
    reflectedLight.indirectSpecular*=strand?.71:.39;
  }
`
// Grey fibres, strand exposure, beard growth and shirt pattern.
const styles = [
  [0.042, 0.77, 0.73, 0],
  [0, 1.06, 0, 1],
  [0, 0.57, 0.39, 2],
  [0.88, 1.06, 0.55, 3],
  [0, 0.47, 0, 4],
  [0.02, 1.69, 0.24, 0],
]
// Match the captured cheek to the neutral body in linear colour. Last
// component compensates the exposure of the two facial projections.
const skinMatch = [
  [0.73, 0.6, 0.58, 0.94],
  [0.79, 0.7, 0.718, 0.94],
  [2.53, 2.9, 3.15, 0.63],
  [0.83, 0.738, 0.76, 0.954],
  [1.67, 2.024, 2.271, 0.668],
  [0.76, 0.705, 0.723, 0.978],
]
const strandTint = [
  [0.078, 0.044, 0.027],
  [0.139, 0.058, 0.032],
  [0.019, 0.012, 0.011],
  [0.225, 0.204, 0.184],
  [0.05, 0.025, 0.014],
  [0.026, 0.016, 0.012],
]
const eyes = [
  [0.052, 0.043, 0.028],
  [0.063, 0.067, 0.038],
  [0.036, 0.013, 0.005],
  [0.061, 0.049, 0.035],
  [0.044, 0.017, 0.008],
  [0.043, 0.018, 0.009],
]
export function golfFabric(shader, thin, m) {
  shader.uniforms.fabric = { value: microtexture() }
  shader.uniforms.pageHeight = { value: m.facial ? 1.5 : 1 }
  shader.uniforms.rainWear = G.uRain
  shader.uniforms.cuffFrame = { value: new Matrix4().set(...m.rest[17].inv, 0, 0, 0, 1) }
  const [rx, rz, , centre, base] = m.cap
  shader.uniforms.faceFit = {
    value: new Vector4(
      (base - 32) * 0.001,
      (centre + rz * 0.713) * 0.001,
      92 / rx,
      m.tailored ? Number(m.id.slice(-2)) : 0,
    ),
  }
  const index = Number(m.id.slice(-2)) - 1
  shader.uniforms.style = { value: new Vector4(...(styles[index] || styles[0])) }
  shader.uniforms.complexion = { value: new Vector4(...(skinMatch[index] || skinMatch[0])) }
  shader.uniforms.strandTint = { value: strandTint[index] || strandTint[0] }
  shader.uniforms.eyePigment = { value: eyes[index] || eyes[0] }
  shader.vertexShader =
    'attribute vec4 cameras; varying vec4 vFace; attribute float occlusion;\n' +
    shader.vertexShader.replace('vKit = vec4(p,row(105).z);', 'vKit=vec4(p,occlusion);vFace=cameras;')
  shader.fragmentShader = 'varying vec4 vFace;\n' + shader.fragmentShader
  shader.fragmentShader =
    'varying float vHand; varying vec4 vTop, vMore, vKit; varying float vPart; uniform vec3 strandTint; uniform sampler2D fabric;\n' +
    thin +
    shader.fragmentShader
      .replace('#include <common>', '#include <common>\n' + details + footwear + tailoring + cotton)
      .replace('#include <map_fragment>', albedo)
      .replace(
        '#include <metalnessmap_fragment>',
        '#include <metalnessmap_fragment>\n if(vPart>7.5 && vPart<8.5) metalnessFactor=.78;',
      )
      .replace(
        '#include <roughnessmap_fragment>',
        `
       #include <roughnessmap_fragment>
       roughnessFactor=vPart>7.5&&vPart<8.5?.278:iris?.135:strand?.646:glove?.664:skin?.553:sneaker?.718:.857;
       roughnessFactor+=(iris?0.:.058*nap.a+.075*twill.g);
       roughnessFactor=mix(roughnessFactor,.31+.16*nap.r,weather*(skin?.62:.91));`,
      )
      .replace('#include <lights_fragment_end>', '#include <lights_fragment_end>\n' + response)
}
