// Sweep radial lines of cloth about the top of the hoist. The slack
// between these lines forms hanging folds as the wind lets go.
// At full stretch, travelling waves carry the free edge across the wind.
// Compute the same surface for the eye, reflections and shadow cameras.
import * as THREE from 'three'
import { microtexture } from '../kit/world/microtexture.js'
import { join } from './shared.js'

const clothVertex = /* glsl */ `
  uniform vec3 uWind;
  uniform vec2 uDrift;
  uniform float uWet, uTime;
  varying vec2 vStitch;
  varying float vTension;

  vec3 drape(vec2 st,float tension,float phase){
    float u=st.x;
    vec2 cut=vec2(.51*u,.338*(1.-st.y));
    float reach=length(cut);
    float a=atan(cut.x,max(.00001,cut.y));
    float edge=smoothstep(0.,.24,u);
    float wave=7.1*u-phase+st.y*1.38;
    float twist=17.3*u-phase*1.72-3.4*st.y;
    float flutter=sin(wave)*.056+sin(twist)*.013+sin(29.*u-phase*2.58)*.0045;
    float folds=sin(a*11.3+.94*sin(phase*.27)+reach*4.1);
    float transverse=.106*reach*folds*edge*(1.-.88*tension)+flutter*u*tension;
    float projected=sqrt(max(0.,reach*reach-transverse*transverse));
    float angle=a*(tension+(.3+.7*tension)*(.037*u*sin(twist*.57)+.015*sin(wave)));
    float along=.0107+projected*sin(angle);
    // The bottom free corner tucks back into the folds in still air.
    float slack=(1.-smoothstep(.24,.59,tension))*smoothstep(.35,1.,u);
    float tuck=slack*(1.-st.y)*(.136+.024*folds);
    float drop=projected*cos(angle)*(1.-tuck);
    vec2 xz=uWind.xy*along+vec2(-uWind.y,uWind.x)*transverse;
    return vec3(xz.x,.169-drop,xz.y);
  }
`

const flow = /* glsl */ `
  vec2 root=modelMatrix[3].xz;
  vec2 stream=root-uDrift;
  float phase=dot(-stream,vec2(.587,.402))+.26*sin(uTime*2.13+root.x);
  float gust=.18*sin(dot(stream,vec2(.089,.084)))+.097*cos(dot(stream,vec2(.253,-.07)));
  float lift=uWind.z*(1.+gust)*(1.-.413*uWet);
  float tension=.172+.815*smoothstep(.046,.552,lift);
  vec3 flagPoint=drape(uv,tension,phase);
`

function sail(colour) {
  const fabric = [112, 48, 18].map((n) => {
    const g = new THREE.PlaneGeometry(0.51, 0.338, n, Math.round(n * 0.66))
    // The untensioned fly reaches beneath the plane's rest bounds.
    g.boundingSphere = new THREE.Sphere(new THREE.Vector3(0, -0.126, 0), 0.68)
    return g
  })
  const material = new THREE.MeshStandardMaterial({
    color: colour,
    roughness: 0.824,
    side: THREE.DoubleSide,
    defines: { STANDARD: '', W_LEAF: '', MOVING: '' },
  })
  // Several folds and the shaft can occupy a single sun-map texel.
  // Project each lookup along the light ray to the sunward edge of
  // the cloth's bounds. Leave the actual casting surface untouched.
  material.onBeforeCompile = (shader) => {
    shader.vertexShader = shader.vertexShader.replace(
      '#include <shadowmap_vertex>',
      `
      #ifdef USE_SHADOWMAP
        float front=.22*max(0.,uSun.y)+.54*max(0.,dot(uWind.xy,uSun.xz))+.105;
        worldPosition.xyz+=uSun*max(0.,front-dot(flagPoint,uSun));
      #endif
      #include <shadowmap_vertex>
    `,
    )
  }
  join(
    material,
    {
      uniforms: { uWeave: { value: microtexture() } },
      vpars: clothVertex + 'uniform vec3 uSun;',
      normal:
        flow +
        `
      vec3 tangent=drape(uv+vec2(.003,0.),tension,phase)-flagPoint;
      vec3 rise=flagPoint-drape(uv-vec2(0.,.003),tension,phase);
      vec3 objectNormal=normalize(cross(tangent,rise));`,
      vertex: `
      vec3 transformed=flagPoint;
      vStitch=uv;
      vTension=tension;`,
      fpars: `
      varying vec2 vStitch;
      varying float vTension;
      uniform float uWet;
      uniform sampler2D uWeave;`,
      albedo: `
      vec2 q=vStitch*vec2(.51,.338);
      vec2 edge=min(q,vec2(.51,.338)-q);
      float hem=min(edge.x,edge.y);
      float px=length(fwidth(q));
      float sleeve=1.-smoothstep(.018,.021,q.x);
      float facing=1.-smoothstep(.009,.0105+.24*px,hem);
      float doubled=max(facing,sleeve);
      vec2 seam=abs(edge-vec2(.0071));
      float needle=min(min(seam.x,seam.y),abs(q.x-.0165));
      float stitch=1.-smoothstep(.00026,.00073+px*.65,needle);
      stitch*=.53+.47*smoothstep(.2,.5,fract((q.x+q.y)*265.));
      float close=1.-smoothstep(.0017,.012,px);
      vec4 thread=texture2D(uWeave,q*8.)-.5;
      vec4 nap=texture2D(uWeave,q*1.7)-.5;
      float grain=.234*thread.b+.18*thread.g+.095*nap.r+.16*nap.a;
      float raised=.00017*grain+.00038*doubled-.00046*stitch*close;
      diffuseColor.rgb*=.957+grain-.098*doubled-.36*stitch*close-.091*uWet;
      diffuseColor.rgb*=.87+.13*smoothstep(0.,.042,q.x);
      vec3 wLeaf=diffuseColor.rgb*(.53+.09*uWet)*(1.-.49*doubled);
    `,
      rough: 'roughnessFactor*=1.-.235*uWet+.058*thread.g;',
      bump: `
      vec3 du=dFdx(vViewPosition),dv=dFdy(vViewPosition);
      vec3 a=cross(dv,normal),b=cross(normal,du);
      float det=dot(du,a);
      normal=normalize(normal+sign(det)*(a*dFdx(raised)+b*dFdy(raised))/max(1.e-10,abs(det)));
    `,
      ao: `
      reflectedLight.indirectDiffuse*=.79+.21*vTension;
      reflectedLight.indirectSpecular*=.47;
    `,
    },
    'flag',
  )
  const shadow = join(
    new THREE.MeshDepthMaterial({
      depthPacking: THREE.RGBADepthPacking,
      side: THREE.DoubleSide,
    }),
    { vpars: clothVertex, vertex: flow + 'vec3 transformed=flagPoint;' },
    'flag-depth',
  )
  return { fabric, material, shadow }
}

// The dark shaft, ferrule, spinning sleeve and cap share one profile.
// Keep the distant pole a pixel wide without enlarging the cast shadow.
function stick() {
  const section = [
    [0.0083, -0.113],
    [0.0083, 0.004],
    [0.00785, 0.009],
    [0.00755, 0.251],
    [0.00885, 0.29],
    [0.0093, 1.595],
    [0.0074, 1.75],
    [0.0116, 1.751],
    [0.0123, 1.763],
    [0.011, 1.768],
    [0.011, 2.11],
    [0.013, 2.113],
    [0.013, 2.125],
    [0.0084, 2.128],
    [0.0084, 2.137],
    [0.0121, 2.139],
    [0.0121, 2.146],
    [0.0068, 2.15],
    [0, 2.15],
  ]
  const pole = new THREE.LatheGeometry(
    section.map((p) => new THREE.Vector2(...p)),
    16,
  )
  const material = join(
    new THREE.MeshStandardMaterial({ color: 0x272624, roughness: 0.439 }),
    {
      vpars: 'uniform float uViewportHeight; varying float vLevel;',
      vertex: `
      vec3 transformed=position;
      float cameraDepth=-(modelViewMatrix*vec4(position,1.)).z;
      float apparent=1.08*cameraDepth/(max(1.,uViewportHeight)*projectionMatrix[1][1]);
      transformed.xz*=max(1.,min(.103,apparent)/max(.001,length(position.xz)));
      vLevel=position.y;
    `,
      fpars: 'varying float vLevel; uniform float uWet;',
      albedo: `
      float h=vLevel;
      bool swivel=h>1.751&&h<2.128;
      bool sleeve=h>1.768&&h<2.11;
      if(sleeve)diffuseColor.rgb=vec3(.61,.59,.537);
      else if(swivel||h<.007)diffuseColor.rgb=vec3(.176,.159,.128);
      float wear=1.-smoothstep(.008,.079,h);
      diffuseColor.rgb*=1.-.071*uWet+.32*wear;
    `,
      metal: 'if((swivel&&!sleeve)||h<.007)metalnessFactor=.72;',
      rough: 'roughnessFactor=(sleeve?.84:.44)-.154*uWet;',
    },
    'pin',
  )
  return { pole, material }
}

export function flagsticks(colour) {
  const cloth = sail(colour),
    pin = stick()
  return (x, y, z) => {
    const f = new THREE.LOD(),
      p = new THREE.Mesh(pin.pole, pin.material)
    for (const [i, distance] of [0, 7.5, 29].entries()) {
      const mesh = new THREE.Mesh(cloth.fabric[i], cloth.material)
      mesh.customDepthMaterial = cloth.shadow
      mesh.castShadow = mesh.receiveShadow = true
      mesh.visible = !i
      f.addLevel(mesh, distance)
    }
    f.position.set(x, y + 1.939, z)
    p.position.set(x, y, z)
    p.castShadow = p.receiveShadow = true
    return [f, p]
  }
}
