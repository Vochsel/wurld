// Six-panel golf cap and a curved, lined peak. Use the actual head binding
// from the packed model so the brim follows the gaze through the swing.
import * as THREE from 'three'
import { join } from './shared.js'
import { sunglasses } from './players/lenses.js'

// Radii, crown depth and offset in millimetres in the bind pose. Leave
// hairstyles and models we haven't fitted uncovered.
const fit = {
  Male_Adult_01: [102, 125, 93, 8],
  Male_Adult_02: [100, 116, 86, 12],
  Male_Adult_14: [88, 108, 87, 24],
  Male_Adult_08_Linen: [97, 110, 89, 22],
  Sports_Male_04: [98, 116, 90, 17],
}
const cloth = ['#244639', '#dfddce', '#1d2f40', '#f0eee1', '#596777', '#425342']
const turn = 2 * Math.PI
const edge = (a) => -0.158 + 0.114 * Math.cos(a) - 0.031 * Math.sin(a) ** 2
const arch = (a) => (Math.cos(a) < 0 ? 0.411 * Math.sqrt(Math.max(0, 1 - (Math.sin(a) / 0.474) ** 2)) : 0)
const bound = (a) => edge(a) + arch(a)
function profile(a, v) {
  const b = v * Math.PI * 0.5
  const front = Math.cos(a),
    s = Math.sin(a)
  const back = Math.max(0, -front)
  const seam = 0.011 * (0.5 + 0.5 * Math.cos(a * 6)) ** 9
  const draw =
    (0.011 * Math.sin(17 * a + 4.2 * v) + 0.006 * Math.sin(31 * a - 6.1 * v)) * Math.sin(v * Math.PI)
  const vent = 0.015 * Math.cos(a * 6.0 + v * 0.25) * Math.sin(v * 3.1) ** 2
  const pinch = 0.017 * (0.73 + 0.27 * Math.sin(9 * a - 0.72)) * Math.exp(-(((v - 0.081) / 0.038) ** 2))
  const r =
    (0.94 - seam + draw + vent - pinch + 0.062 * back * Math.sin(2 * b)) *
    Math.cos(b) ** (0.773 - 0.211 * front)
  const x = s * r
  const y = 1.047 * Math.sin(b) + bound(a) * (1 - v) ** 1.62 + 0.037 * front * Math.sin(Math.PI * v)
  const z = front * r + 0.017 + 0.023 * Math.sin(b) + 0.03 * Math.max(0, front) ** 4 * Math.sin(v * Math.PI)
  return [x, y, z]
}
function makeCap() {
  const xyz = [],
    cloth = [],
    index = []
  function panel(nx, ny, kind, fn, reverse = false) {
    const start = xyz.length / 3
    for (let j = 0; j <= ny; j++)
      for (let i = 0; i <= nx; i++) {
        const [x, y, z] = fn(i / nx, j / ny)
        xyz.push(x, y, z)
        cloth.push(i / nx, j / ny, kind)
        const q = start + j * (nx + 1) + i
        if (i >= nx || j >= ny) continue
        if (reverse) index.push(q, q + nx + 1, q + 1, q + nx + 1, q + nx + 2, q + 1)
        else index.push(q, q + 1, q + nx + 1, q + nx + 1, q + 1, q + nx + 2)
      }
  }
  // Structured front panels. A slight draw at each seam pulls the fabric
  // in towards the head. Leave extra room at the front of the crown.
  const nx = 120
  panel(nx, 23, 0, (u, v) => profile(u * turn, v))
  // Binding follows the opening in the crown, with a short return
  // below the outer seam, a soft sweatband and a stitched strap.
  panel(nx, 5, 1, (u, v) => {
    const a = u * turn,
      r = 0.942 + 0.008 * Math.sin(v * Math.PI)
    return [Math.sin(a) * r, bound(a) + v * 0.071 - 0.014, Math.cos(a) * r + 0.017]
  })
  panel(
    nx,
    3,
    2,
    (u, v) => {
      const a = u * turn,
        r = 0.942 - 0.136 * v
      return [Math.sin(a) * r, bound(a) - 0.014 + 0.013 * v, Math.cos(a) * r + 0.017]
    },
    true,
  )
  const strap = (u, v, amount = 0) => {
    const a = Math.PI + 1.17 * (u - 0.5),
      r = 0.938 + 0.017 * Math.sin(Math.PI * v) - 0.025 * Math.sin(Math.PI * u) + amount
    return [
      Math.sin(a) * r,
      edge(a) + 0.153 * v - 0.012 + 0.008 * Math.sin(2 * Math.PI * u),
      Math.cos(a) * r + 0.017,
    ]
  }
  panel(32, 5, 7, strap)
  panel(12, 5, 8, (u, v) => strap(0.626 + 0.31 * u, v, 0.024))
  // Small brushed buckle and two returns at the back of the strap.
  for (const [u0, u1, v0, v1] of [
    [0.61, 0.64, -0.08, 1.08],
    [0.761, 0.791, -0.08, 1.08],
    [0.621, 0.778, -0.104, 0.086],
    [0.621, 0.778, 0.91, 1.111],
    [0.689, 0.71, -0.039, 1.04],
  ]) {
    panel(5, 5, 9, (u, v) =>
      strap(
        u0 + (u1 - u0) * u,
        v0 + (v1 - v0) * v,
        0.038 + 0.021 * Math.sin(u * Math.PI) * Math.sin(v * Math.PI),
      ),
    )
  }
  panel(24, 6, 3, (u, v) => {
    const a = u * turn,
      b = v * Math.PI * 0.5
    return [
      Math.sin(a) * Math.cos(b) * 0.078,
      1.041 + 0.044 * Math.sin(b),
      0.039 + Math.cos(a) * Math.cos(b) * 0.064,
    ]
  })
  // Raised eyelets have an actual lip that catches the sun at grazing angles.
  for (let i = 0; i < 6; i++) {
    const a = ((i + 0.5) * turn) / 6
    const [x, y, z] = profile(a, 0.397)
    const normal = new THREE.Vector3(Math.sin(a), 0.37, Math.cos(a)).normalize()
    const across = new THREE.Vector3(Math.cos(a), 0, -Math.sin(a))
    const up = normal.clone().cross(across)
    panel(20, 4, 10, (u, v) => {
      const radius = 0.017 + 0.026 * v
      const p = new THREE.Vector3(x, y, z)
        .addScaledVector(normal, 0.004 + 0.0061 * Math.sin(v * Math.PI))
        .addScaledVector(up, radius * Math.cos(u * turn))
        .addScaledVector(across, radius * Math.sin(u * turn))
      return p.toArray()
    })
  }
  // Attach the entire root of the peak to the curved lower edge of
  // the cap. Keep its upper and lower skins a constant 3 mm apart.
  function peak(u, v, h) {
    const t = 2 * u - 1,
      a = Math.asin(0.876 * t)
    const x = t * (0.814 + v * (0.044 - 0.099 * t ** 6))
    const z = 0.015 + 0.902 * Math.cos(a) * (1 - v) + v * (1.523 - 0.139 * t * t - 0.243 * t ** 8)
    return [x, edge(a) + 0.042 - v * (0.096 + 0.086 * t * t) - 0.026 * h + 0.019 * Math.sin(Math.PI * v), z]
  }
  // Piping at the root of the bill. End the cord inside the crown.
  panel(54, 8, 11, (u, v) => {
    const [x, y, z] = peak(u, 0.061, 0)
    const a = v * turn
    return [x, y + 0.013 + 0.016 * Math.sin(a), z + 0.011 * Math.cos(a)]
  })
  panel(36, 8, 4, (u, v) => peak(u, v, 0), true)
  panel(36, 8, 5, (u, v) => peak(u, v, 1))
  panel(36, 1, 6, (u, v) => peak(u, 1, v))
  for (const s of [0, 1]) panel(8, 1, 6, (u, v) => peak(s, u, v), !s)
  const g = new THREE.BufferGeometry()
  g.setAttribute('position', new THREE.Float32BufferAttribute(xyz, 3))
  g.setAttribute('panel', new THREE.Float32BufferAttribute(cloth, 3))
  g.setIndex(index)
  g.computeVertexNormals()
  return g
}

// Curved double rows of stitching, six embroidered eyelets and a small
// stitched leaf on the front. Fade thread detail at subpixel scale.
function capCloth() {
  return join(
    new THREE.MeshStandardMaterial({
      roughness: 0.877,
      side: THREE.DoubleSide,
      defines: { STANDARD: '', MOVING: '' },
    }),
    {
      vpars: 'attribute vec3 panel; varying vec3 vPanel,vCrown;',
      vertex: 'vec3 transformed=position; vPanel=panel; vCrown=position;',
      fpars: `varying vec3 vPanel,vCrown;
      float stem(vec2 p,vec2 a,vec2 b){
        vec2 s=b-a;
        float t=clamp(dot(p-a,s)/dot(s,s),0.,1.);
        float d=length(p-a-t*s);
        float aa=min(.022,max(.001,fwidth(d))*.76);
        return 1.-smoothstep(.014-aa,.019+aa,d);
      }`,
      tint: `
      vec2 f=vPanel.xy;
      float nearCap=1.-smoothstep(3.64,8.51,length(vViewPosition));
      float close=1.-smoothstep(1.,3.82,length(vViewPosition));
      vec3 dye=diffuseColor.rgb;
      if(vPanel.z<.5){
        float rib=abs(fract(f.x*6.+.5)-.5);
        float joinLine=1.-smoothstep(.0,.044,rib);
        float seam=1.-smoothstep(.002,.011,abs(rib-.031));
        float mark=smoothstep(.09,.42,fract(f.y*41.));
        dye*=1.-.197*joinLine-.306*seam*mark*nearCap;
        float eye=length(vec2((.5-rib)*.78,(f.y-.397)*1.56));
        dye*=1.-(1.-smoothstep(.019,.027,eye))*.66*nearCap;
        dye+=vec3(.092)*smoothstep(.024,.028,eye)*(1.-smoothstep(.029,.041,eye))*nearCap;
        dye*=mix(.79,1.,smoothstep(0.,.179,f.y));
        // Small perforations in the back four panels.
        vec2 g=f*vec2(182.,49.);
        g.x+=.5*mod(floor(g.y),2.);
        float vent=1.-smoothstep(.128,.284,length(fract(g)-.5));
        float mesh=(1.-smoothstep(.021,.345,vCrown.z))*smoothstep(.081,.121,f.y)*
                   (1.-smoothstep(.721,.83,f.y))*smoothstep(.047,.069,rib);
        dye*=1.-.446*close*mesh*vent-.016*mesh;
        if(vCrown.z>.74){
          vec2 p=(vCrown.xy-vec2(.0,.332))*.844;
          float sprig=stem(p,vec2(-.083,-.136),vec2(.083,.16));
          for(int i=0;i<4;i++){
            float t=float(i);
            vec2 c=vec2(-.052+t*.034,-.082+t*.061);
            sprig=max(sprig,stem(p,c,c+vec2(-.043+.014*t,.119-.012*t)));
            sprig=max(sprig,stem(p,c,c+vec2(.112-.012*t,.028+.008*t)));
          }
          vec3 thread=dot(dye,vec3(.24,.61,.15))>.226?vec3(.011,.079,.063):vec3(.83,.69,.461);
          dye=mix(dye,thread*(.92+.11*cos(p.x*443.)*close),sprig*.972);
        }
      }else if(vPanel.z<1.5){
        dye*=.814+.17*f.y-.25*nearCap*step(.61,fract(f.x*186.))*(1.-smoothstep(.026,.148,abs(f.y-.31)));
      }else if(vPanel.z<2.5||abs(vPanel.z-5.)<.5)dye=mix(dye*.117,vec3(.012,.018,.021),.75);
      else if(abs(vPanel.z-4.)<.5){
        vec2 d=vec2(f.x-.5,1.-f.y);
        float line=abs(fract(d.y*11.)-.5);
        float sewn=(1.-smoothstep(.04,.192,line))*smoothstep(.153,.419,fract(f.x*65.));
        dye*=.974-.218*sewn*nearCap;
      }else if(vPanel.z<6.5){
        dye*=.484+.414*smoothstep(.322,.46,f.y);
      }else if(vPanel.z<8.5){
        float stitch=(1.-smoothstep(.031,.114,abs(abs(f.y-.5)-.32)))*step(.31,fract(f.x*23.));
        dye*=.683+.213*stitch;
      }else if(vPanel.z<9.5)dye=vec3(.228,.222,.196);
      else if(vPanel.z<10.5)dye*=.764+.24*sin(f.x*83.);
      else dye*=.579+.26*nearCap*abs(sin(f.x*316.+f.y*9.));
      float fibre=cos(f.x*1354.)*sin(f.y*629.);
      diffuseColor.rgb=dye*(1.+.061*fibre*close);`,
      rough: 'roughnessFactor=(vPanel.z>8.5&&vPanel.z<9.5)?.319:.828;',
      metal: 'metalnessFactor=(vPanel.z>8.5&&vPanel.z<9.5)?.731:0.;',
    },
    'golf-cap',
  )
}

export function golfCaps(scene, limit) {
  const glasses = sunglasses(scene, limit)
  const m = capCloth()
  const cap = new THREE.InstancedMesh(makeCap(), m, limit)
  cap.frustumCulled = false
  cap.castShadow = cap.receiveShadow = true
  cap.name = 'Golf caps'
  scene.add(cap)
  const pose = new THREE.Matrix4(),
    local = new THREE.Matrix4(),
    tint = new THREE.Color()
  return {
    begin() {
      cap.count = 0
      glasses.begin()
    },
    wear(p, model, rows, offset, lod) {
      const sizes = model.cap || fit[p.look.id]
      if (!sizes || !p.hole || cap.count >= limit) return
      const [x, z, y, centre, base] = sizes
      const head = offset + 5 * 12
      pose.set(...rows.subarray(head, head + 12), 0, 0, 0, 1)
      glasses.wear(p, model, pose, lod)
      if (p.look.bare) return
      local
        .makeScale(x * 0.001, y * 0.001, z * 0.001)
        .setPosition(0, base ? base * 0.001 : model.hi[1] - 0.001 * y + 0.007, centre * 0.001)
      cap.setMatrixAt(cap.count, pose.multiply(local))
      cap.setColorAt(cap.count++, tint.set(p.look.cap || cloth[(p.hole + 2 * p.i) % cloth.length]))
    },
    end() {
      glasses.end()
      cap.instanceMatrix.needsUpdate = true
      if (cap.instanceColor) cap.instanceColor.needsUpdate = true
    },
  }
}
