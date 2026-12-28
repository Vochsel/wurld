// Grass grows in small fans with a shared meristem, then individual shoots
// curve, fold and twist. All LODs stay planted in world space. Frustum tests
// are per patch so walking never requires rebuilding the individual blades.
import * as THREE from 'three'
import { G, NOISE, WIND, join } from './shared.js'
import { GROUND } from './ground.js'
import { RAIN_BAND } from './rain.js'
import { TURF, CLOSE_OBJECTS, CONTACT } from './turf.js'
import { fanPrints, renderFans } from './plants/fans.js'
import { groundFlora } from './plants/floor.js'

const PATCH = 12
// Tuft spacing, outer radius, width factor, segments, shoots, folded cross section.
const HIGH = [
  [0.0124, 1.53, 1, 4, 5, true],
  [0.0178, 3.31, 1.1, 2, 4],
  [0.027, 6.15, 1.36, 2, 3],
  [0.057, 12.7, 1, 1, 2],
  [0.128, 27.5, 1, 1, 2],
  [0.277, 55, 1, 1, 1],
]
const AUTO = [
  [0.0147, 1.46, 1.07, 3, 4, true],
  [0.0198, 3.15, 1.18, 2, 3],
  [0.0325, 5.6, 1.36, 2, 3],
  [0.062, 12.2, 1, 1, 2],
  [0.14, 26, 1, 1, 2],
  [0.292, 50, 1, 1, 1],
]
const SMOOTH = [
  [0.0164, 1.75, 1.14, 2, 4],
  [0.029, 3.26, 1.42, 2, 2],
  [0.053, 8.7, 1, 1, 2],
  [0.146, 20, 1, 1, 2],
  [0.264, 36, 1, 1, 1],
]
const digits = (n) => n.toFixed(6)

// A ridged blade uses 3 vertices across the base, a flat ribbon uses 2.
// The last cross section narrows to a point unless the shoot was cut.
export function tuftPatch(segments, shoots, folded = false, bunch = false) {
  const g = new THREE.InstancedBufferGeometry(),
    p = [],
    idx = []
  const w = folded ? 3 : 2
  for (let i = 0; i < PATCH * PATCH * shoots; i++) {
    let start = p.length / 3
    for (let t = 0; t < segments; t++) {
      const y = 1 - (1 - t / segments) ** 1.29
      for (let j = 0; j < w; j++) p.push((j * 2) / (w - 1) - 1, y, i)
      if (t > 0)
        for (let j = 0; j < w - 1; j++) {
          const a = start + j
          idx.push(a - w, a - w + 1, a, a, a - w + 1, a + 1)
        }
      start += w
    }
    // A distinct final pair gives short turf its cut edge. Distant
    // blades converge to one vertex to keep the triangle count bounded.
    if (segments > 1 || bunch) {
      p.push(-1, 1, i, 1, 1, i)
      const a = start - w
      idx.push(a, a + 1, start)
      if (folded) idx.push(start, a + 1, start + 1, a + 1, a + 2, start + 1)
      else idx.push(start, a + 1, start + 1)
    } else {
      p.push(0, 1, i)
      idx.push(start - 2, start - 1, start)
    }
  }
  g.setAttribute('position', new THREE.Float32BufferAttribute(p, 3))
  g.setIndex(idx)
  return g
}

const randomPair = /* glsl */ `
// Integer mix. At millimetre spacing the camera may be tens of thousands
// of cells from the origin, where float hashes develop visible patterns.
vec2 seedPair(ivec2 p,uint seed){
  uvec2 h=uvec2(p)*uvec2(1664525u,22695477u)+seed;
  h^=h.yx>>16u;
  h*=uvec2(2246822519u,3266489917u);
  h^=h.yx>>13u;
  h*=uvec2(3266489917u,2246822519u);
  h^=h>>16u;
  return vec2(h)*2.32830643654e-10;
}
`

// At a 1440p output, individual shoots remain legible for longer. A
// tighter spacing lets the outer bands use narrower sprays on fast moves.
const FILM = [...HIGH.slice(0, 3), [0.046, 12.7, 1, 1, 2], [0.102, 27.5, 1, 1, 2], [0.209, 55, 1, 1, 1]]

// Hold the same shoots through small camera moves around a golfer, the
// cup and the cut edge. A wider journey follows the eye and blends bands.
export function tuftCentre(poses) {
  if (!poses?.length) return null
  const bounds = new THREE.Box3()
  for (const { eye } of poses) bounds.expandByPoint(eye)
  const centre = bounds.getCenter(new THREE.Vector3())
  return poses.every(({ eye }) => centre.distanceToSquared(eye) < 0.64 ** 2) ? centre : null
}

export function grass(ground, quality, seed, film = false) {
  const rings = quality === 'smooth' ? SMOOTH : quality === 'high' ? (film ? FILM : HIGH) : AUTO
  const group = new THREE.Group(),
    fr = new THREE.Frustum(),
    pv = new THREE.Matrix4(),
    sphere = new THREE.Sphere()
  group.name = 'Growing grass'
  const centre = { value: new THREE.Vector3() }
  let locked = null
  if (film)
    group.userData.prepareFilm = (poses) => {
      locked = tuftCentre(poses)
    }
  const flora = groundFlora(ground, quality, seed)
  group.add(flora.group)
  const fans = fanPrints(seed)
  // The dense lower tier only runs when the eye is close to the grass.
  // First among the strips to be occluded, each young blade is a single
  // cut ribbon. The mature plants above it keep their V-shaped sections.
  const nursery = quality === 'high' ? [0.00577, 1.08, 0.78, 1, 4] : [0.0068, 0.94, 0.86, 1, 4]
  const under = quality === 'smooth' ? [] : [nursery]
  const layers = [...under, ...rings].map(([cell, radius, width, segments, shoots, folded], i) => {
    const k = i - under.length,
      young = k < 0
    const size = PATCH * cell,
      reach = Math.ceil(radius / size) + 2,
      inner = k > 0 ? rings[k - 1][1] : 0
    const bunch = segments === 1 && !young
    const g = tuftPatch(segments, shoots, folded, segments === 1)
    const tiles = new THREE.InstancedBufferAttribute(new Float32Array(2 * (reach * 2 + 1) ** 2), 2)
    tiles.setUsage(THREE.DynamicDrawUsage)
    g.setAttribute('offsetCell', tiles)
    const projection = { value: 1 }
    const material = join(
      new THREE.MeshStandardMaterial({
        roughness: 0.79,
        side: THREE.DoubleSide,
        defines: { STANDARD: '', W_LEAF: '', W_BLADE: '' },
        envMapIntensity: 0.82,
      }),
      {
        uniforms: { ...ground.uniforms, uFans: { value: fans }, uProjection: projection, uTuftEye: centre },
        vpars: `${GROUND}${NOISE}${WIND}${TURF}${RAIN_BAND}${randomPair}
        attribute vec2 offsetCell;
        uniform float uProjection;
        uniform vec3 uTuftEye;
        uniform vec3 uSun;
        varying vec4 vTissue;
        ${bunch ? 'varying vec4 vFan;' : ''}
        uniform sampler2DArray uPlayMasks,uMidMasks,uCanopy;
        varying vec3 vC;
        varying vec4 vBlade;
        float in_(float v){return (.5-v)*8.;}`,
        normal: `
        float tuftId=floor(position.z/${shoots}.);
        float bladeId=mod(position.z,${shoots}.);
        vec2 id=offsetCell+vec2(mod(tuftId,${PATCH}.),floor(tuftId/${PATCH}.));
        vec2 rn=seedPair(ivec2(id),${93374 + 47583 * k}u);
        vec2 r2=seedPair(ivec2(id),${62377 + k * 1357}u);
        uint seed=uint(bladeId)*982451653u+${8593 + 683 * k}u;
        vec2 r3=seedPair(ivec2(id),seed),r4=seedPair(ivec2(id),seed+83497u);
        vec2 at=(id+rn*1.17-.085+(r4-.5)*.34)*${digits(cell)};
        float e=max(abs(at.x),abs(at.y));
        vec2 uv=at/768.+.5;
        vec4 a,b;
        if(e<379.) {
          a=textureLod(uPlayMasks,vec3(uv,0.),0.);
          b=textureLod(uPlayMasks,vec3(uv,1.),0.);
        } else if(e<780.) {
          vec2 mv=at/1600.+.5;
          a=textureLod(uMidMasks,vec3(mv,0.),0.);
          b=textureLod(uMidMasks,vec3(mv,1.),0.);
        } else {a=vec4(0.);b=vec4(0.);}
        vec4 mo=maintenance(at);
        vec3 vis=e<383.?textureLod(uCanopy,vec3(uv,0.),0.).rgb:textureLod(uCanopy,vec3(at/5200.+.5,1.),0.).rgb;
        vis.b*=1.-.78*rootShadow(at);
        float wood=smoothstep(3.,7.,textureLod(uFar,at/uFarSpan+.5,0.).g)*(1.-mo.b);
        float dg=in_(a.r), df=in_(a.g), db=in_(a.b), dt=in_(a.a);
        float dp=in_(b.r), dr=in_(b.g), dm=in_(b.b), dw=in_(b.a);
        float kf=1.-smoothstep(-.049,.073,df),kt=1.-smoothstep(-.039,.073,dt);
        float kg=1.-smoothstep(-.064,.07,dg),kc=1.-smoothstep(.75,.97,dg);
        float cut=max(kc,max(kt,kf));
        // Rolled turf is a closed mat of overlapping rhizomes. Spread the
        // new shoots over the plot. In pasture they grow in tight clumps.
        ${bunch ? '' : `at+=(r3-.5)*${digits(cell)}*(.32*mo.b+.51*cut);`}
        vec2 toEye=normalize(cameraPosition.xz-at+1e-4);
        float rain=rainfall(at);
        Turf field=growing(at,mo,kf,dt,kg,dp,dr,dw,vis.b,toEye,rain);
        float s=field.strength;
        float clump=field.tuft;
        float density=smoothstep(.21,.78,.51*clump+.49*field.fold);
        float pasture=.055+.237*density*density+.143*s*s;
        float lawn=.018+.021*density+.031*s;
        float bank=(1.-smoothstep(.54,2.15,dw))*smoothstep(.12,.61,dw)*smoothstep(-.09,.4,df);
        float tall=mix(pasture,lawn,mo.b);
        tall=mix(tall,.052+.147*density+.072*s*s,bank);
        tall*=.71+.55*field.stand;
        float pass=df+.11*(field.middle-.5);
        float tracks=(1.-smoothstep(.047,.164,abs(pass-.54)))+.77*(1.-smoothstep(.053,.179,abs(pass-1.45)));
        float fringe=mo.b*(1.-smoothstep(1.22,1.61,pass));
        float rim=mo.b*(1.-smoothstep(.038,.154,abs(df-.103)));
        tall=mix(tall,tall*(.826-.113*tracks-.153*rim),fringe);
        tall=mix(tall,.0107+.0038*s,kf);
        tall=mix(tall,.0086+.0039*s,kt);
        tall=mix(tall,mix(.0107,.0037,kg),kc);
        // Uncut volunteers and dry, bent stems on the outside of the cut.
        float stray=(1.-kg)*smoothstep(.92-.14*field.stand,.99,r2.x)*smoothstep(.31,.73,field.fold)*mix(1.,.027,cut);
        tall*=mix(1.,mix(2.25,1.64,mo.b),stray)*mix(.74+.38*r2.y,.97+.067*r2.y,cut);
        tall*=mix(.54+.85*r3.x,.828+.269*r3.x+.048*kg,cut);
        ${young ? 'tall*=mix(.37+.43*r2.x,.49+.44*r2.x+.13*kg,cut);' : ''}
        tall*=step(-.94,db)*smoothstep(-.041,.14,dp)
          *smoothstep(-.02,.3,dr)*smoothstep(-.05,.155,dm)*smoothstep(.68,1.31,dw+.28*(clump-.5))*(1.-.78*wood);
        tall*=smoothstep(.27,.89,vis.b)*(1.-smoothstep(.19,.77,field.wear+.174*(rn.y-.5)));
        tall*=step(uOpening.z,distance(at,uOpening.xy));
        float level=groundAt(at);
        vec3 gp=vec3(at.x,level-mix(.0028,mix(.00091,.00045,kg),cut),at.y);
        float away=distance(gp,uTuftEye);
        // Thin individual fans across the band. Shrinking the entire band
        // would leave a visible circular depression at each transition.
        float fade=smoothstep(${digits(radius * 0.652)},${digits(radius)},away);
        ${k > 0 ? `fade+=1.-smoothstep(${digits(inner * 0.652)},${digits(inner)},away);` : ''}
        tall*=1.-smoothstep(.0,1.,fade*1.82-.82*r4.x);
        tall*=1.-kg*smoothstep(.37,1.69,away);
        float slick=cut*min(1.,.078+.221*kt+.83*uWet);
        tall*=1.-slick*smoothstep(4.23,7.61,away);
        ${bunch ? 'tall*=1.-kg;' : ''}
        vec3 blade=gp;
        vec3 objectNormal=vec3(0.,1.,0.);
        vC=vec3(0.);
        vBlade=vec4(0.);
        vTissue=vec4(0.);
        ${bunch ? 'vFan=vec4(0.);' : ''}
        if(tall>.00043) {
          vec2 st=vec2(.375-.095*smoothstep(.1,.72,db),0.);
          vec3 gn=normalize(vec3(groundAt(at-st)-groundAt(at+st),2.*st.x,groundAt(at-st.yx)-groundAt(at+st.yx)));
          tall*=smoothstep(-.026,.067,sandEdge(db,gn.y));
          Runoff runoff=pooled(at,field,kg,max(kf,kt),kt,0.,rain,gn.y);
          tall*=1.-.984*max(runoff.pool,runoff.stream*.75);
          vec2 press=pressure(at);
          float load=min(1.,length(press));
          vec2 flattened=press*tall;
          tall*=1.-.83*load;
          vec2 mow=normalize(mo.xy*2.-1.+.001);
          float angle=6.2832*(r2.x+.19*r3.y)+2.399963*bladeId;
          float grain=field.fold*8.2+clump*3.1+1.24*field.stand;
          float comb=.51+.18*s+(1.-cut)*.56*field.stand;
          vec2 tilt=vec2(cos(angle),sin(angle))+comb*vec2(cos(grain),sin(grain));
          tilt+=cut*(mow*field.stripe*.62);
          tilt+=kg*mow*.84;
          float knee=(.172+.94*r3.y+.47*field.thatch)*mix(1.,1.12+.28*kg,cut);
          float t=position.y,side=position.x;
          float curve=t*t*(1.22-.22*t);
          float wind=(gust(at)*.73+.092*uWind.z*sin(3.13*uTime+at.x*2.7+7.*clump))*smoothstep(.012,.099,tall);
          vec2 deflect=normalize(tilt)*knee+wind*uWind.xy;
          // Fragments of the dry blades are almost horizontal.
          float straw=smoothstep(.961-.27*field.dry-.17*field.thatch,.999,r4.y)*(1.-.51*cut)*(1.-.72*kg);
          float droop=clamp(.31*knee*knee+.14*wind+.38*straw,0.,.96);
          float twist=(r4.x-.5)*(1.99+.74*(1.-cut))*t;
          vec2 bent=normalize(tilt);
          vec2 across=mat2(cos(twist),sin(twist),-sin(twist),cos(twist))*vec2(-bent.y,bent.x);
          float frayed=.71*cut+.29*cut*smoothstep(.035,.61,r4.y);
          float taper=(1.-.291*t)*mix(1.-smoothstep(.52,1.043,t),.785-.37*r4.x,frayed);
          float spread=mix(1.61,1.09-.31*kg,mo.b)*(1.+(1.-cut)*(.42*rn.y-.29));
          float width=(.00082+.00111*r3.x)*${digits(width)}*spread*(1.+.37*stray)*taper;
          // Thin blades merge into the mat when seen from above. Near a
          // horizon their vertical silhouettes stay visible much longer.
          float range=max(.01,distance(cameraPosition,gp));
          float focal=uProjection/range;
          float edge=1.-smoothstep(.075,.83,abs(dot(gn,cameraPosition-gp))/range);
          float detail=smoothstep(.132,.827,focal*mix(.00216,.00133,cut));
          float mat=(1.-detail)*(.93-.26*edge);
          ${
            bunch
              ? `
            // A distant fan represents dozens of fine shoots. Their buried
            // bases should never form a solid dark streak across the cut.
            mat=max(mat,.57+.19*cut-.25*edge);
            float turn=rn.y*6.2832+bladeId*1.59;
            across=vec2(cos(turn),sin(turn));
            width=min(${digits(cell * 0.559)},.005+.608*tall)*(.76+.44*r4.x);
            float stamp=floor(r3.y*7.999)+8.*(1.-step(.5,cut));
            float view=smoothstep(.43,3.1,tall*focal)*(.42+.58*edge)*(.54+.46*detail);
            vFan=vec4(side*.5+.5,t,stamp,view);
          `
              : ''
          }
          vec2 fold=across*side+bent*(1.-abs(side))*.375;
          vec2 bend=(.08*t*bent+deflect*.69*curve)*tall;
          blade.xz+=bend+width*fold+flattened*(.79*t);
          blade.y+=tall*(t-.48*droop*t*curve*(1.-.77*cut));
          ${bunch ? '' : 'blade.y+=cut*smoothstep(.92,1.,t)*width*side*(r2.y-.5)*.55;'}
          ${
            bunch
              ? 'blade.y+=groundAt(blade.xz)-level;'
              : 'blade.y-=dot(gn.xz,blade.xz-at)/max(.47,gn.y)*.59;'
          }
          vec3 tangent=normalize(vec3(deflect.x*t*1.36,1.-1.25*droop*curve*(1.-.77*cut),deflect.y*t*1.36));
          vec3 n=cross(tangent,vec3(across.x,0.,across.y));
          if(n.y<0.)n=-n;
          objectNormal=normalize(gn*mix(.864,1.31+3.03*kg,cut)+n*.877+vec3(across.x,0.,across.y)*side*.42);
          // As the mower's stubble becomes sparse, it should reflect the
          // same sky as the mat below. Otherwise a wet tee seen against
          // the sun turns into isolated dark needles on a bright carpet.
          float shortTip=max(mat,slick*smoothstep(1.81,4.84,away));
          objectNormal=normalize(mix(objectNormal,gn,shortTip*.86));
          // Estimate optical depth to the top of neighbouring shoots.
          // This shades the lower blade more at grazing solar elevations.
          float optical=(1.-t)*(.42+.32*s+.23*field.stand)*mix(1.,.74-.56*kg,cut);
          optical/=max(.26,dot(gn,uSun));
          optical*=1.-shortTip*.83;
          float basal=mix(.42,.489+.29*kg,cut);
          float lift=mix(basal,1.32-.15*kg,smoothstep(.0,.88,t));
          vC=field.tone*wetBank(dot(gn.xz,toEye),kf,kg,kt,rain)*(1.-.13*tracks*mo.b-.113*rim-.243*load);
          vec3 bedTone=vC*mix(.39,1.,vis.b);
          vC=mix(vC,mix(vec3(.143,.093,.021),vec3(.301,.219,.078),r3.x),straw);
          vC*=mix(vec3(.73,.824,.854),vec3(1.41,1.184,1.11),r3.y);
          vC*=mix(vec3(1.),vec3(.81,.91,.82),(.18+field.strength*.42)*(1.-kg));
          float span=.46+cut*(1.-kg)*.33;
          vC*=lift*(.99+span*(rn.y-.5))*mix(.39,1.,vis.b);
          vC*=mix(vec3(1.),vec3(1.17,1.11,.97),t*t*(1.-cut)*field.stand);
          vC=mix(vC,bedTone,mat*.86);
          vBlade=vec4(mix(t,.76,.61*shortTip),mix(.26,1.,vis.r)*mix(.25,1.,vis.b),straw,side);
          vTissue=vec4(cut,kg,exp2(-optical),r4.y);
        }`,
        vertex: 'vec3 transformed=blade;',
        fpars:
          CLOSE_OBJECTS +
          'varying vec3 vC; varying vec4 vBlade, vTissue; uniform float uWet;' +
          (bunch ? 'uniform sampler2D uFans;varying vec4 vFan;' : ''),
        albedo: `
        float x=abs(vBlade.w),foot=min(1.,fwidth(x));
        float rib=(1.-smoothstep(.06,.137+foot*.54,x))*(1.-.81*foot);
        float margin=smoothstep(.883-.47*foot,.99,x)*(1.-.76*foot);
        float nick=smoothstep(.935,.99,vBlade.x)*vTissue.x*(.14+.69*vTissue.w);
        diffuseColor.rgb=vC*(.94+.168*rib+.084*vBlade.w+.093*margin);
        // Longitudinal cell bands disappear once narrower than a pixel.
        diffuseColor.rgb*=1.+.053*cos(13.7*x+vTissue.w*2.1)*(1.-smoothstep(.07,.27,foot));
        diffuseColor.rgb*=1.+vec3(.56,.2,.19)*nick;
        ${bunch ? renderFans : ''}
        vec3 wLeaf=vC*vec3(.91,1.,.49)*vBlade.x*(1.-.69*vBlade.z)*(1.-.62*vTissue.y);`,
        bump: 'normal=normalize(vNormal);',
        rough: `
        float dew=uWet*smoothstep(.79,.98,vBlade.x)*smoothstep(.89,.991,vTissue.w);
        roughnessFactor=clamp(mix(.79,.53,vBlade.x)+.13*vBlade.z+.103*vTissue.y-.077*uWet-.176*dew,.29,.96);`,
        ao:
          `reflectedLight.indirectDiffuse*=mix(.62+.194*vTissue.y,1.,vBlade.x)*vBlade.y;
          reflectedLight.directDiffuse*=vTissue.z;
          reflectedLight.directSpecular*=vTissue.z*(.04+.063*vBlade.x+.141*dew);
          reflectedLight.indirectSpecular*=.136*vBlade.y;` + CONTACT,
      },
      'grass' + [k, cell, radius, width, segments, shoots, folded].join('-'),
    )
    const mesh = new THREE.Mesh(g, material)
    mesh.frustumCulled = false
    mesh.receiveShadow = true
    group.add(mesh)
    return (eye, up, pixels) => {
      projection.value = pixels
      if (up > radius * 1.45 + (young ? 0.28 : 2.4)) {
        mesh.visible = false
        return
      }
      let count = 0
      const cx = Math.floor(eye.x / size),
        cz = Math.floor(eye.z / size)
      const pad = size * 0.82 + (young ? 0.095 : 0.225)
      sphere.radius = pad
      for (let j = cz - reach; j <= cz + reach; j++)
        for (let i = cx - reach; i <= cx + reach; i++) {
          const x = (i + 0.5) * size,
            z = (j + 0.5) * size
          sphere.center.set(x, ground.height(x, z) + 0.09, z)
          const d = eye.distanceToSquared(sphere.center)
          if (
            d > (radius + pad) ** 2 ||
            d < Math.max(0, inner * 0.6 - pad) ** 2 ||
            !fr.intersectsSphere(sphere)
          )
            continue
          tiles.setXY(count++, i * PATCH, j * PATCH)
        }
      g.instanceCount = count
      mesh.visible = count > 0
      if (count) {
        tiles.clearUpdateRanges()
        tiles.addUpdateRange(0, 2 * count)
        tiles.needsUpdate = true
      }
    }
  })
  return {
    group,
    update(cam, up) {
      fr.setFromProjectionMatrix(pv.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse))
      centre.value.copy(locked ?? cam.position)
      const pixels = G.uViewportHeight.value * 0.5 * cam.projectionMatrix.elements[5]
      const level = locked ? locked.y - ground.height(locked.x, locked.z) : up
      for (const layer of layers) layer(centre.value, level, pixels)
      flora.update(cam, up)
    },
  }
}
