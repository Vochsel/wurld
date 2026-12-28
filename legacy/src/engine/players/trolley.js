// All three contacts follow the slope. Wheels turn about the local X axis.
// The parked pull trolley rests its bag on the turf at the front contact.
import * as THREE from 'three'
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js'
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js'
import { microtexture } from '../../kit/world/microtexture.js'
import { join } from '../shared.js'

const tau = 2 * Math.PI
const up = new THREE.Vector3(0, 1, 0)
const vector = (...a) => new THREE.Vector3(...a)
const inset = 0x14171a,
  rubber = 0x23262a,
  graphite = 0x353940,
  enamel = 0x555d64
const aluminium = 0xa8adb1,
  steel = 0xc6c8c7,
  bone = 0xe2ddcb
// Roughness, metalness and the surface treatment within each batch.
const moulded = [0.52, 0.075, 0],
  alloy = [0.33, 0.72, 0],
  chrome = [0.238, 0.84, 0]
const canvas = [0.85, 0, 1],
  jersey = [0.91, 0, 2],
  binding = [0.74, 0, 3]
const tyre = [0.827, 0, 4],
  foam = [0.73, 0, 5],
  face = [0.36, 0.75, 6]
const quilt = [0.683, 0, 7],
  pannier = [0.774, 0, 8],
  paper = [0.873, 0, 9]

function material() {
  return join(
    new THREE.MeshStandardMaterial({
      vertexColors: true,
      defines: { STANDARD: '', MOVING: '' },
    }),
    {
      uniforms: { uCloth: { value: microtexture() } },
      vpars: 'attribute vec4 finish; varying vec3 vFinish; varying vec3 vCut;',
      vertex: `
      vec3 transformed=position;
      vFinish=finish.xyz;
      vCut=vec3(uv,position.y);
      #ifdef USE_INSTANCING_COLOR
        // The same seams remain visible on both ivory and dark bags.
        vec3 dye=instanceColor;
        vec3 trim=dye.g>.28?vec3(.025,.041,.065):
          dye.g>dye.r*1.7?vec3(.46,.285,.116):vec3(.433,.06,.031);
        vColor=color*(finish.w>1.5?trim:mix(vec3(1.),dye,finish.w));
      #endif
    `,
      fpars: 'uniform sampler2D uCloth; uniform float uWet; varying vec3 vFinish; varying vec3 vCut;',
      tint: `
      float kind=vFinish.z;
      vec2 q=vCut.xy;
      vec4 grain=texture2D(uCloth,q*6.7)-.5;
      vec4 nap=texture2D(uCloth,q*1.33)-.5;
      float h=0.;
      vec2 slope=vec2(0.);
      float fibres=step(.5,kind)*(1.-step(3.5,kind))+step(6.5,kind)*(1.-step(8.5,kind));
      if(fibres>.5){
        float thread=kind>1.5?grain.g:grain.b;
        float cloth=.39*thread+.21*grain.r+.13*nap.g+.26*nap.a;
        float crease=nap.g*.11+nap.a*.48+grain.a*.13;
        float wear=1.-smoothstep(.16,.442,vCut.z);
        diffuseColor.rgb*=1.+cloth-.19*uWet;
        diffuseColor.rgb+=vec3(.032,.026,.015)*wear*(.52+nap.a);
        h=.00026*cloth+.00066*crease;
        if(kind>1.5&&kind<2.5){
          // Rib knitting tightens the cuff underneath the padded crown.
          float soft=(1.-smoothstep(-.092,-.053,q.y))*(1.-smoothstep(.0017,.0054,fwidth(q.x)));
          float knit=cos(q.x*748.)*soft;
          diffuseColor.rgb*=1.+.16*knit+.35*grain.b;
          h+=.00032*knit+.00016*grain.b;
        }else if(kind>6.5){
          // Two narrow woven bands and a bias-cut quilt above them.
          bool rental=kind<7.5;
          vec2 local=rental?mat2(.727,-.687,.687,.727)*vec2(q.x,.89*(q.y-.61)):
            mat2(.836,-.548,.548,.836)*(q-vec2(0.,.526));
          float panel=1.-smoothstep(.087,.096,abs(q.x));
          vec2 tile=local/.059;
          vec2 edge=abs(fract(tile+.5)-.5)*.059;
          float aa=length(fwidth(local));
          float band=1.-smoothstep(.006,.008+.42*aa,abs(local.y-.013));
          float cream=1.-smoothstep(.003,.005+.42*aa,abs(local.y+.006));
          float pad=smoothstep(.02,.024,local.y);
          float groove=min(edge.x,edge.y);
          float seam=1.-smoothstep(.00035,.0013+.41*aa,groove);
          float near=panel*(1.-smoothstep(.004,.022,aa));
          float stitch=smoothstep(.2,.5,fract(max(edge.x,edge.y)*281.));
          vec3 trim=rental?vec3(.298,.021,.103):diffuseColor.g>.20?vec3(.021,.03,.052):
            diffuseColor.g>.047?vec3(.43,.285,.094):vec3(.28,.042,.021);
          if(rental)diffuseColor.rgb*=vec3(.79,.806,.91);
          diffuseColor.rgb=mix(diffuseColor.rgb,trim*(1.+cloth),band*near);
          diffuseColor.rgb=mix(diffuseColor.rgb,vec3(.625,.551,.416)*(1.+cloth),cream*near);
          diffuseColor.rgb*=1.+near*pad*(.038-seam*(.43+.22*stitch));
          vec2 swell=smoothstep(vec2(0.),vec2(.027),edge);
          h+=near*(.00072*(band+cream)+pad*(.0015*swell.x*swell.y-.00031*seam));
        }
      }else if(kind>3.5&&kind<4.5){
        // Arc length around the tyre and distance across the contact patch.
        float x=abs(q.y), shoulder=smoothstep(.016,.024,x);
        float a=q.x*56.-x*43.5;
        float tread=fract(a)-.5;
        float aa=min(.38,.42*fwidth(a));
        float gain=.138/(.138+aa)*(1.-smoothstep(.005,.018,fwidth(q.x)));
        gain*=smoothstep(.0003,.002,x)*(1.-shoulder);
        float t=clamp((abs(tread)-.038)/(.09+aa),0.,1.);
        float width=.0012+min(.0015,.45*fwidth(x));
        float groove=clamp((abs(x-.0092)-.00057)/width,0.,1.);
        float cut=1.-smoothstep(.0009,.0036,fwidth(x));
        float channel=cut*(1.-groove*groove*(3.-2.*groove));
        float relief=gain*(1.-t*t*(3.-2.*t))+channel;
        // Differentiate the groove itself. Differencing its height
        // between pixel pairs creates steps along the diagonal tread.
        slope=vec2(dFdx(a),dFdy(a))*(.00071*gain*sign(tread)*6.*t*(1.-t)/(.09+aa));
        slope+=vec2(dFdx(x),dFdy(x))*(.00063*cut*sign(x-.0092)*6.*groove*(1.-groove)/width);
        float dust=smoothstep(-.193,.31,nap.a+.25*grain.r);
        diffuseColor.rgb+=vec3(.055,.046,.031)*dust*(1.-shoulder)*(.72-.51*uWet);
        diffuseColor.rgb*=(1.-.54*relief)*(1.+.41*grain.r+.35*nap.a);
        h=.00021*grain.a+.00011*nap.r;
      }else if(kind>4.5&&kind<5.5){
        diffuseColor.rgb*=1.+grain.r*.46+nap.a*.29;
        h=.00058*grain.r;
      }else if(kind>8.5){
        // A ruled nine-hole scorecard. Keep the fine print below the
        // pixel footprint and leave the writing area empty.
        vec2 p=q-.007;
        float margin=min(min(p.x,p.y),min(.109-p.x,.108-p.y));
        vec2 spacing=vec2(.109/9.,.0135);
        vec2 stroke=abs(fract(p/spacing+.5)-.5)*spacing;
        float px=length(fwidth(q));
        float grid=1.-smoothstep(.00012,.00038+.42*px,min(stroke.x,stroke.y));
        float header=smoothstep(.094,.095,p.y);
        float ink=(.60*grid+.42*header)*smoothstep(-.00045,0.,margin);
        diffuseColor.rgb*=mix(vec3(1.),vec3(.115,.249,.19),ink*(1.-smoothstep(.0015,.007,px)));
      }else if(kind>5.5){
        float px=fwidth(q.y);
        float line=1.-smoothstep(.053,.102+px*49.,abs(fract(q.y*181.)-.5));
        float score=line*(1.-smoothstep(.001,.0048,px))*smoothstep(.007,.013,q.x)*(1.-smoothstep(.068,.081,q.x));
        diffuseColor.rgb*=1.-.76*score;
      }else diffuseColor.rgb*=1.+nap.a*.116+.072*grain.g;
    `,
      rough: `roughnessFactor=clamp(vFinish.x+.106*grain.r+.095*nap.a-uWet*(.095+.15*fibres),.16,1.);`,
      metal: 'metalnessFactor=vFinish.y;',
      bump: `
      vec3 du=dFdx(vViewPosition),dv=dFdy(vViewPosition);
      vec3 u=cross(dv,normal),v=cross(normal,du);
      float area=dot(du,u);
      slope+=vec2(dFdx(h),dFdy(h));
      vec3 perturb=sign(area)*(u*slope.x+v*slope.y)/max(1.e-10,abs(area));
      normal=normalize(normal+perturb/max(1.,length(perturb)*1.74));`,
      ao: `
      float rim=pow(1.-clamp(abs(dot(normal,normalize(vViewPosition))),0.,1.),3.);
      reflectedLight.indirectDiffuse*=1.+.226*fibres*rim;
      reflectedLight.indirectSpecular*=1.-.56*fibres;
    `,
    },
    'trolley',
  )
}

// Squared-off sections for padded nylon, moulded parts and club covers.
// Each row is height, two half-widths and the centre of the section.
function shell(rows, n, power = 1, phase = 0) {
  const position = [],
    uv = [],
    indices = []
  const shape = (v) => Math.sign(v) * Math.pow(Math.abs(v), power)
  const span = Math.max(...rows.map(([, x, z = x]) => x + z)) * Math.PI
  for (let j = 0; j < rows.length; j++) {
    const [y, x, z = x, cx = 0, cz = 0] = rows[j]
    for (let i = 0; i <= n; i++) {
      const a = (i * tau) / n + phase
      position.push(cx + x * shape(Math.sin(a)), y, cz + z * shape(Math.cos(a)))
      uv.push((i / n) * span, y)
      if (i && j) {
        const b = j * (n + 1) + i
        indices.push(b - n - 2, b - n - 1, b - 1, b - 1, b - n - 1, b)
      }
    }
  }
  const g = new THREE.BufferGeometry()
  g.setAttribute('position', new THREE.Float32BufferAttribute(position, 3))
  g.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2))
  g.setIndex(indices)
  g.computeVertexNormals()
  const normal = g.attributes.normal,
    a = vector(),
    b = vector()
  for (let i = 0; i < normal.count; i += n + 1) {
    a.fromBufferAttribute(normal, i)
      .add(b.fromBufferAttribute(normal, i + n))
      .normalize()
    normal.setXYZ(i, a.x, a.y, a.z)
    normal.setXYZ(i + n, a.x, a.y, a.z)
  }
  return g
}

// Each level has one indexed batch for the chassis, bag and clubs and one
// for all of its wheels. Keep the material coordinates fixed to the part.
function parts(fine) {
  const list = [],
    col = new THREE.Color()
  function put(g, c, surface = moulded, dye = 0) {
    const count = g.attributes.position.count
    if (!g.index) g.setIndex(Array.from({ length: count }, (_, i) => i))
    const color = new Float32Array(count * 3),
      finish = new Float32Array(count * 4)
    col.setHex(c)
    for (let i = 0; i < count; i++) {
      col.toArray(color, i * 3)
      finish.set(surface, i * 4)
      finish[i * 4 + 3] = dye
    }
    g.setAttribute('color', new THREE.BufferAttribute(color, 3))
    g.setAttribute('finish', new THREE.BufferAttribute(finish, 4))
    list.push(g)
    return g
  }
  function rod(a, b, r, c, surface, r2 = r, n = fine ? 10 : 5) {
    const start = vector(...a),
      dir = vector(...b).sub(start),
      h = dir.length()
    const g = new THREE.CylinderGeometry(r2, r, h, n, 1, !fine)
    const uv = g.attributes.uv
    for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * tau * r, uv.getY(i) * h)
    g.translate(0, h / 2, 0).applyQuaternion(new THREE.Quaternion().setFromUnitVectors(up, dir.normalize()))
    return put(g.translate(...a), c, surface)
  }
  function box(w, h, d, r, c, surface, dye) {
    const g = fine && r ? new RoundedBoxGeometry(w, h, d, 1, r) : new THREE.BoxGeometry(w, h, d)
    const uv = g.attributes.uv
    for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * w, uv.getY(i) * h)
    return put(g, c, surface, dye)
  }
  function cord(path, r, c, surface, dye, steps = 10) {
    const line = new THREE.CatmullRomCurve3(path.map((p) => vector(...p)))
    const g = new THREE.TubeGeometry(line, steps, r, fine && r > 0.009 ? 10 : 5)
    const uv = g.attributes.uv,
      length = line.getLength()
    for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * length, uv.getY(i) * tau * r)
    return put(g, c, surface, dye)
  }
  return { fine, put, rod, box, cord, add: (g) => list.push(g), finish: () => mergeGeometries(list) }
}

function roller(fine) {
  const { put, rod, finish } = parts(fine)
  // Radii are fractions of the loaded radius. The crown is flat between
  // the shoulders, so both sizes of wheel touch the ground at radius 1.
  const n = fine ? 40 : 16
  const tyreRows = fine
    ? [
        [-0.128, 0.79],
        [-0.159, 0.822],
        [-0.162, 0.907],
        [-0.145, 0.97],
        [-0.114, 0.995],
        [-0.076, 1],
        [0.076, 1],
        [0.114, 0.995],
        [0.145, 0.97],
        [0.162, 0.907],
        [0.159, 0.822],
        [0.128, 0.79],
      ]
    : [
        [-0.127, 0.79],
        [-0.157, 0.958],
        [-0.097, 1],
        [0.097, 1],
        [0.157, 0.958],
        [0.127, 0.79],
      ]
  const tread = shell(tyreRows, n)
  const uv = tread.attributes.uv
  for (let i = 0; i < uv.count; i++) {
    const [across, radius] = tyreRows[Math.floor(i / (n + 1))]
    uv.setXY(i, (i % (n + 1)) / n, (across + Math.sign(across) * (1 - radius)) * 0.15)
  }
  put(tread.rotateZ(-Math.PI / 2), 0x252629, tyre)
  function turn(profile, c, surface = moulded, sides = n) {
    put(shell(profile, sides).rotateZ(-Math.PI / 2), c, surface)
  }
  // The inside of the rim faces the axle. Reverse the meridian.
  turn(
    (fine
      ? [
          [-0.114, 0.824],
          [-0.124, 0.79],
          [-0.118, 0.747],
          [-0.086, 0.728],
          [0.086, 0.728],
          [0.118, 0.747],
          [0.124, 0.79],
          [0.114, 0.824],
        ]
      : [
          [-0.099, 0.823],
          [-0.099, 0.724],
          [0.099, 0.724],
          [0.099, 0.823],
        ]
    ).reverse(),
    graphite,
  )
  // Curved, tapered webs fork as they meet the rim.
  for (let i = 0; i < 5; i++) {
    const a = (i * tau) / 5
    const web = shell(
      fine
        ? [
            [0.128, 0.096, 0.101],
            [0.247, 0.082, 0.085, 0, 0.012],
            [0.45, 0.055, 0.059, 0, 0.062],
            [0.64, 0.045, 0.056, 0, 0.122],
            [0.767, 0.054, 0.079, 0, 0.142],
          ]
        : [
            [0.158, 0.086, 0.092],
            [0.773, 0.052, 0.059, 0, 0.14],
          ],
      fine ? 8 : 4,
      0.67,
    )
    put(web.rotateX(a), graphite)
    if (fine) {
      const rib = shell(
        [
          [0.35, 0.04, 0.032, 0, 0.036],
          [0.53, 0.031, 0.03, 0, -0.055],
          [0.762, 0.043, 0.04, 0, -0.186],
        ],
        6,
        0.7,
      )
      put(rib.rotateX(a), enamel, alloy)
    }
  }
  rod([-0.169, 0, 0], [0.169, 0, 0], 0.198, graphite, moulded, 0.198, fine ? 18 : 9)
  if (fine)
    for (const s of [-1, 1]) {
      const axial = (a, b, r, c, m, r2 = r) => rod([s * a, 0, 0], [s * b, 0, 0], r, c, m, r2, 16)
      axial(0.142, 0.179, 0.203, rubber, moulded, 0.174)
      axial(0.178, 0.185, 0.136, aluminium, alloy)
      axial(0.17, 0.198, 0.113, inset, moulded, 0.097)
      axial(0.197, 0.203, 0.062, 0x93432c, alloy)
      const lip = [
        [0.122 * s, 0.781],
        [0.128 * s, 0.781],
        [0.128 * s, 0.764],
        [0.121 * s, 0.764],
      ]
      turn(s > 0 ? lip : lip.reverse(), enamel, alloy)
    }
  return finish()
}

function chassis({ fine, rod, box, cord }) {
  rod([-0.32, 0.15, -0.02], [0.32, 0.15, -0.02], 0.012, enamel, alloy)
  rod([-0.038, 0.12, 0.62], [0.038, 0.12, 0.62], 0.009, steel, alloy)
  rod([-0.157, 0.98, -0.72], [0.157, 0.98, -0.72], 0.019, rubber, foam, 0.019, 16)
  const hinge = [0, 0.536, -0.139]
  rod([0, 0.142, 0.095], hinge, 0.022, enamel, alloy, 0.017)
  rod(hinge, [0, 0.744, -0.239], 0.016, enamel, alloy)
  // Sliding handle, height lock and padded cradle.
  rod(hinge, [0, 0.833, -0.537], 0.023, aluminium, alloy, 0.017)
  rod([0, 0.817, -0.516], [0, 0.904, -0.631], 0.022, graphite, moulded, 0.017)
  rod([-0.079, 0.739, -0.237], [0.079, 0.739, -0.237], 0.026, rubber)
  for (const s of [-1, 1]) {
    const rail = [s * 0.059, 0.15, 0.127],
      fork = [s * 0.051, 0.149, 0.435]
    const corner = [s * 0.265, 0.15, -0.02],
      pivot = [s * 0.034, 0.536, -0.139]
    rod(rail, fork, 0.015, aluminium, alloy, 0.013)
    rod(fork, [s * 0.034, 0.12, 0.62], 0.018, graphite, moulded, 0.012)
    rod(corner, pivot, 0.017, enamel, alloy, 0.014)
    rod(corner, rail, 0.016, aluminium, alloy, 0.013)
    rod([s * 0.227, 0.15, -0.02], [s * 0.29, 0.15, -0.02], 0.025, graphite)
    if (!fine) continue
    rod([s * 0.023, 0.12, 0.62], [s * 0.047, 0.12, 0.62], 0.018, rubber)
    rod([s * 0.047, 0.12, 0.62], [s * 0.05, 0.12, 0.62], 0.009, steel, alloy, 0.009, 6)
    rod([s * 0.048, 0.145, 0.405], [s * 0.056, 0.152, 0.454], 0.021, graphite)
    rod([s * 0.246, 0.15, -0.02], [s * 0.25, 0.15, -0.02], 0.026, aluminium, alloy)
    rod([s * 0.126, 0.98, -0.72], [s * 0.15, 0.98, -0.72], 0.0205, rubber, foam)
    rod([s * 0.15, 0.98, -0.72], [s * 0.154, 0.98, -0.72], 0.0203, enamel, alloy)
    rod([s * 0.154, 0.98, -0.72], [s * 0.158, 0.98, -0.72], 0.02, inset)
    // Stays for the handle, and the rear latch that retains the bag.
    rod([s * 0.123, 0.98, -0.72], [s * 0.105, 0.954, -0.618], 0.012, rubber)
    rod([s * 0.105, 0.954, -0.618], [s * 0.018, 0.877, -0.57], 0.013, graphite)
    rod([s * 0.074, 0.74, -0.236], [s * 0.111, 0.765, -0.117], 0.017, graphite)
    rod([s * 0.111, 0.765, -0.117], [s * 0.107, 0.783, -0.061], 0.018, graphite, moulded, 0.013)
    rod([s * 0.059, 0.536, -0.139], [s * 0.062, 0.536, -0.139], 0.016, aluminium, alloy)
    rod([s * 0.062, 0.536, -0.139], [s * 0.065, 0.536, -0.139], 0.009, inset, moulded, 0.009, 6)
  }
  rod([-0.061, 0.536, -0.139], [0.061, 0.536, -0.139], 0.038, graphite, moulded, 0.038, 16)
  rod([-0.097, 0.156, 0.145], [0.097, 0.156, 0.145], 0.021, rubber)
  box(0.18, 0.031, 0.178, 0.01, graphite).rotateX(-0.263).translate(0, 0.944, -0.609)
  if (!fine) return
  box(0.129, 0.026, 0.096, 0.006, rubber).rotateX(-0.263).translate(0, 0.916, -0.602)
  rod([0, 0.766, -0.441], [0, 0.798, -0.483], 0.026, graphite)
  rod([0, 0.793, -0.475], [0, 0.798, -0.483], 0.027, 0x9a4331, alloy)
  // Clip, folded card, pencil and a brake cable running down the offside.
  const card = box(0.123, 0.003, 0.123, 0, 0xd2cebd, paper)
  const { position, uv } = card.attributes
  for (let i = 0; i < uv.count; i++) uv.setXY(i, 0.0615 + position.getX(i), 0.0615 - position.getZ(i))
  card.rotateX(-0.263).translate(0, 0.963, -0.604)
  box(0.046, 0.006, 0.014, 0.002, aluminium, alloy).rotateX(-0.263).translate(0, 0.98, -0.55)
  rod([-0.074, 0.95, -0.663], [-0.074, 0.983, -0.539], 0.004, 0xd7a155, moulded, 0.004, 6)
  rod([-0.074, 0.95, -0.663], [-0.074, 0.947, -0.674], 0.004, 0xc9976a, moulded, 0.0012, 6)
  rod([-0.074, 0.947, -0.674], [-0.074, 0.946, -0.677], 0.0012, graphite, moulded, 0.0002, 6)
  rod([-0.146, 0.948, -0.705], [-0.075, 0.943, -0.681], 0.006, enamel, alloy)
  rod([-0.075, 0.943, -0.681], [-0.042, 0.972, -0.717], 0.009, graphite)
  cord(
    [
      [-0.057, 0.96, -0.698],
      [-0.123, 0.886, -0.57],
      [-0.047, 0.775, -0.467],
      [-0.052, 0.507, -0.137],
      [-0.17, 0.357, -0.095],
      [-0.264, 0.16, -0.026],
    ],
    0.0028,
    inset,
    moulded,
    0,
    15,
  )
}

// The bag is built upright, then strapped at the same rake as the spine.
// A zip runs up the face of each pocket, over its shoulder and back down.
function pocket(B, turn, profile, colour, dye, padded = false) {
  const { put, cord, box, fine } = B
  const a = profile[0][0],
    b = profile.at(-1)[0]
  const first = [a - 0.011, 0, 0, 0, profile[0][4]],
    last = [b + 0.008, 0, 0, 0, profile.at(-1)[4]]
  const n = fine ? 24 : 8
  const g = shell([first, ...profile, last], n, 0.63, -Math.PI)
  if (turn) {
    const { uv, position } = g.attributes
    for (let i = 0; i < uv.count; i++) {
      const x = padded ? position.getX(i) : 0.114 * tau * ((i % (n + 1)) / n - 0.5)
      uv.setX(i, Math.sign(turn) * x)
    }
  }
  put(g.rotateY(turn), colour, padded ? quilt : turn ? pannier : canvas, dye)
  if (!fine) return
  const path = []
  // Same sections as the gusset. Seat the welt just above the surface.
  const point = ([y, w, d, , z], s) => [s * w * 0.804, y, z + d * 0.804 + 0.0006]
  for (const p of profile) path.push(point(p, -1))
  const [, , d, , z] = profile.at(-1)
  path.push([0, b, z + d + 0.001])
  for (const p of profile.slice().reverse()) path.push(point(p, 1))
  const steps = profile.length * 4
  cord(path, 0.0054, inset, binding, 0, steps).rotateY(turn)
  cord(
    path.map(([x, y, z]) => [x, y, z + 0.0037]),
    0.0021,
    enamel,
    alloy,
    0,
    steps,
  ).rotateY(turn)
  const [x, y, f] = path[profile.length]
  box(0.012, 0.016, 0.009, 0.002, steel, alloy)
    .translate(x, y, f + 0.005)
    .rotateY(turn)
  cord(
    [
      [x, y, f + 0.011],
      [x + 0.006, y - 0.012, f + 0.022],
      [x + 0.009, y - 0.037, f + 0.018],
    ],
    0.0024,
    inset,
    binding,
    0,
    5,
  ).rotateY(turn)
  box(0.009, 0.023, 0.005, 0, aluminium, alloy)
    .rotateZ(0.19)
    .translate(x + 0.01, y - 0.042, f + 0.021)
    .rotateY(turn)
}

function bag(B, pull) {
  const { fine, put, box, rod, cord } = B
  const n = fine ? 24 : 10
  const ring = (rows, c, surface, dye) => put(shell(rows, n, 0.894), c, surface, dye)
  ring(
    [
      [0.115, 0.111],
      [0.249, 0.122],
      [0.67, 0.113],
      [0.837, 0.119],
      [0.955, 0.122],
    ],
    0xe4e3e2,
    canvas,
    1,
  )
  const lip = pull ? 0.122 : 0.116
  ring(
    fine
      ? [
          [0.104, 0],
          [0.104, 0.106],
          [lip, 0.123],
          [0.147, 0.124],
          [0.161, 0.121],
          [0.166, 0.115],
        ]
      : [
          [0.104, 0],
          [0.104, 0.106],
          [lip, 0.123],
          [0.163, 0.12],
        ],
    rubber,
  )
  ring(
    fine
      ? [
          [0.91, 0.122],
          [0.93, 0.127],
          [0.962, 0.13],
          [0.988, 0.127],
          [0.996, 0.116],
          [0.993, 0.107],
          [0.978, 0.103],
          [0.939, 0.103],
        ]
      : [
          [0.93, 0.128],
          [0.994, 0.126],
          [0.996, 0.106],
        ],
    pull ? 0x253145 : graphite,
    binding,
  )
  if (fine) {
    ring(
      [
        [0.944, 0.104],
        [0.856, 0.104],
        [0.856, 0],
      ],
      0x0b0d10,
      canvas,
    )
    ring(
      [
        [0.916, 0.124],
        [0.922, 0.127],
      ],
      pull ? inset : bone,
      binding,
    )
    ring(
      [
        [0.125, 0.124],
        [0.131, 0.125],
      ],
      enamel,
    )
    // The open cuff has real wells. The short dividers stop at the
    // transverse bars so there is room for the headcovers to lean out.
    for (const s of [-1, 1]) {
      box(0.207, 0.042, 0.009, 0.003, rubber, binding).translate(0, 0.958, 0.035 * s)
      box(0.009, 0.045, 0.064, 0.003, inset, binding).translate(0, 0.958, 0.068 * s)
      box(0.009, 0.035, 0.07, 0.003, rubber, binding).translate(0.033 * s, 0.955, 0)
      if (!pull)
        cord(
          [
            [0.081 * s, 0.902, 0.011],
            [0.132 * s, 0.92, 0.024],
            [0.147 * s, 0.946, 0.018],
            [0.151 * s, 0.966, -0.031],
            [0.107 * s, 0.977, -0.067],
          ],
          0.01,
          rubber,
          foam,
          0,
          8,
        )
    }
  } else
    ring(
      [
        [0.996, 0.106],
        [0.93, 0.103],
        [0.93, 0],
      ],
      0x0b0d10,
      canvas,
    )
  for (const [y, r] of pull
    ? [[0.166, 0.122]]
    : [
        [0.189, 0.122],
        [0.818, 0.123],
      ]) {
    ring(
      [
        [y - 0.016, r],
        [y - 0.013, r + 0.003],
        [y + 0.013, r + 0.003],
        [y + 0.016, r],
      ],
      rubber,
      binding,
    )
    if (fine) {
      box(0.049, 0.036, 0.012, 0.003, inset).rotateY(0.64).translate(0.077, y, 0.107)
      box(0.027, 0.026, 0.015, 0.002, enamel, alloy).rotateY(0.64).translate(0.08, y, 0.111)
    }
  }
  // Side apparel pockets, a front ball pocket and a separate padded pouch.
  const long = pull
    ? [
        [0.19, 0.072, 0.017, 0, 0.109],
        [0.207, 0.106, 0.037, 0, 0.109],
        [0.275, 0.122, 0.058, 0, 0.107],
        [0.412, 0.128, 0.061, 0, 0.107],
        [0.594, 0.125, 0.057, 0, 0.11],
        [0.714, 0.113, 0.046, 0, 0.109],
        [0.815, 0.089, 0.036, 0, 0.107],
        [0.879, 0.052, 0.03, 0, 0.107],
        [0.891, 0.027, 0.025, 0, 0.107],
      ]
    : [
        [0.214, 0.052, 0.029, 0, 0.108],
        [0.234, 0.089, 0.045, 0, 0.112],
        [0.273, 0.101, 0.058, 0, 0.119],
        [0.47, 0.093, 0.058, 0, 0.112],
        [0.641, 0.077, 0.049, 0, 0.111],
        [0.731, 0.054, 0.044, 0, 0.112],
        [0.757, 0.037, 0.024, 0, 0.114],
      ]
  for (const s of [-1, 1]) pocket(B, s * 1.497, long, 0xffffff, 1, pull)
  pocket(
    B,
    0,
    [
      [0.215, 0.071, 0.026, 0, 0.11],
      [0.231, 0.093, 0.051, 0, 0.119],
      [0.282, 0.098, 0.064, 0, 0.129],
      [0.41, 0.095, 0.068, 0, 0.129],
      [0.465, 0.084, 0.05, 0, 0.124],
      [0.496, 0.063, 0.023, 0, 0.114],
    ],
    pull ? 0x253652 : graphite,
    0,
  )
  pocket(
    B,
    0,
    [
      [0.49, 0.069, 0.014, 0, 0.111],
      [0.508, 0.087, 0.034, 0, 0.114],
      [0.544, 0.087, 0.044, 0, 0.122],
      [0.635, 0.078, 0.043, 0, 0.117],
      [0.683, 0.066, 0.029, 0, 0.117],
      [0.698, 0.052, 0.01, 0, 0.112],
    ],
    0xe2e0de,
    1,
  )
  if (!fine) return
  // Flexible carry strap and an open handle above the two front pockets.
  cord(
    [
      [0, 0.718, 0.116],
      [0, 0.741, 0.147],
      [0, 0.786, 0.164],
      [0, 0.856, 0.166],
      [0, 0.887, 0.116],
    ],
    0.012,
    rubber,
    binding,
  )
  rod([0, 0.756, 0.158], [0, 0.855, 0.166], 0.017, graphite, foam)
  if (pull) {
    for (let i = 0; i < 12; i++) {
      const a = (i * tau) / 12
      const stud = new THREE.SphereGeometry(0.0058, 7, 5).scale(1, 1, 0.47)
      put(stud.translate(0, 0.942, 0.13).rotateY(a), steel, chrome)
    }
    return
  }
  cord(
    [
      [-0.076, 0.242, -0.075],
      [-0.14, 0.45, -0.104],
      [-0.126, 0.677, -0.108],
      [-0.091, 0.871, -0.073],
    ],
    0.014,
    inset,
    binding,
  )
  cord(
    [
      [-0.14, 0.444, -0.104],
      [-0.133, 0.544, -0.112],
      [-0.127, 0.643, -0.108],
    ],
    0.021,
    rubber,
    binding,
  )
}

// A wood has a ribbed cuff and a padded sock. Offset the toe in successive
// sections so that the crown follows the driver inside it.
function cover({ put, fine, cord }, accent) {
  const n = fine ? 16 : 7
  const sock = [
    [-0.178, 0.019],
    [-0.133, 0.021],
    [-0.083, 0.023],
    [-0.054, 0.029, 0.026, 0.005],
    [-0.019, 0.054, 0.042, 0.027],
    [0.008, 0.067, 0.047, 0.037],
    [0.035, 0.064, 0.044, 0.04],
    [0.051, 0.054, 0.037, 0.043],
    [0.059, 0.034, 0.024, 0.043],
    [0.061, 0, 0, 0.043],
  ]
  put(
    shell(fine ? sock : sock.filter((_, i) => ![1, 3, 5, 8].includes(i)), n, 0.782),
    accent ? 0xffffff : 0x252730,
    jersey,
    accent ? 2 : 0,
  )
  if (!fine) return
  for (const [y, h] of [
    [-0.167, 0.006],
    [-0.153, 0.011],
    [-0.102, 0.004],
  ]) {
    const r = 0.0218 + (y + 0.153) * 0.036
    put(
      shell(
        [
          [y, r],
          [y + h, r + 0.0005],
        ],
        n,
        0.774,
      ),
      bone,
      binding,
    )
  }
  // Split front panel with a turned seam over the toe.
  const edge = [
    [0.019, -0.088, 0],
    [0.033, -0.054, 0],
    [0.081, -0.019, 0],
    [0.104, 0.008, 0],
    [0.104, 0.035, 0],
    [0.097, 0.051, 0],
    [0.077, 0.059, 0],
    [0.043, 0.061, 0],
    [0.009, 0.059, 0],
    [-0.011, 0.051, 0],
    [-0.024, 0.035, 0],
    [-0.03, 0.008, 0],
    [-0.027, -0.019, 0],
    [-0.024, -0.054, 0],
    [-0.019, -0.088, 0],
  ]
  cord(edge, 0.0024, bone, binding, 0, 26)
  for (const sign of [-1, 1]) {
    cord(
      [
        [0.003, -0.071, 0.024 * sign],
        [0.027, -0.02, 0.042 * sign],
        [0.038, 0.009, 0.047 * sign],
        [0.04, 0.035, 0.044 * sign],
        [0.042, 0.054, 0.035 * sign],
      ],
      0.0031,
      0xffffff,
      binding,
      accent ? 1 : 2,
    )
  }
}

function blade({ put, rod, box, fine }, loft) {
  const profile = [
    [0, 0],
    [0.003, -0.014],
    [0.012, -0.015],
    [0.066, -0.007],
    [0.077, 0.001],
    [0.078, 0.022],
    [0.073, 0.034],
    [0.061, 0.04],
    [0.026, 0.031],
    [0.004, 0.012],
  ]
  // The inverted club has a broad sole and a thinner, lofted leading edge.
  const wedge = (depth, scale, c, m, offset, bevel = 0) => {
    const shape = new THREE.Shape()
    shape.moveTo(0, 0)
    for (let i = 1; i < profile.length; i++) {
      const [x, y] = profile[i],
        [u, v] = profile[(i + 1) % profile.length]
      if (fine) shape.quadraticCurveTo(x, y, (x + u) / 2, (y + v) / 2)
      else shape.lineTo(x, y)
    }
    shape.closePath()
    const g = new THREE.ExtrudeGeometry(shape, {
      depth,
      steps: 1,
      curveSegments: 2,
      bevelEnabled: !!bevel,
      bevelThickness: bevel,
      bevelSize: bevel,
      bevelSegments: 1,
    })
    g.translate(-0.042, -0.012, 0).scale(scale, scale, 1).translate(0.042, 0.012, offset)
    if (m === face) {
      const { normal, uv, position } = g.attributes
      for (let i = 0; i < uv.count; i++)
        uv.setXY(i, normal.getZ(i) < -0.95 ? position.getX(i) : 0, position.getY(i))
    }
    put(g.rotateX(loft), c, m)
  }
  wedge(0.01, 1, 0x969897, fine ? face : chrome, -0.004, fine ? 0.0016 : 0)
  if (!fine) return
  wedge(0.003, 0.714, graphite, alloy, 0.007)
  box(0.041, 0.004, 0.003, 0, 0x949899, chrome).translate(0.045, 0.012, 0.011).rotateX(loft)
  box(0.052, 0.009, 0.014, 0.002, aluminium, chrome)
    .rotateZ(0.116)
    .translate(0.042, 0.027, 0.008)
    .rotateX(loft)
  rod([0, -0.023, 0], [0.004, 0.012, 0], 0.0064, steel, chrome, 0.008, 8)
  rod([0, -0.033, 0], [0, -0.017, 0], 0.0051, rubber, moulded, 0.006, 8)
}

// Exposed metal woods on the two-wheeler. The head projects behind the
// face, swelling towards the sole. The neck fits the painted shaft.
function woodHead({ put, rod, fine }, small) {
  const shape = new THREE.Shape()
  shape.moveTo(-0.004, 0.002)
  shape.quadraticCurveTo(-0.003, -0.006, 0.007, -0.006)
  shape.bezierCurveTo(0.026, -0.007, 0.067, -0.008, 0.087, -0.006)
  shape.bezierCurveTo(0.113, -0.002, 0.094, 0.052, 0.058, 0.049)
  shape.bezierCurveTo(0.022, 0.048, -0.006, 0.028, -0.004, 0.002)
  const scale = small ? 0.759 : 1
  const faceplate = new THREE.ShapeGeometry(shape, fine ? 8 : 4)
  if (fine) {
    const bevel = new THREE.ExtrudeGeometry(shape, {
      curveSegments: 5,
      depth: 0.006,
      bevelSize: 0.0024,
      bevelThickness: 0.002,
      bevelSegments: 1,
    })
    bevel.rotateY(Math.PI).translate(0, 0, 0.006)
    put(bevel.rotateX(0.184).translate(0, 0, -0.003).scale(scale, scale, scale), aluminium, chrome)
    faceplate.translate(-0.046, -0.019, 0).scale(0.916, 0.866, 1).translate(0.046, 0.019, 0)
  }
  faceplate.rotateY(Math.PI)
  put(faceplate.rotateX(0.184).translate(0, 0, -0.00545).scale(scale, scale, scale), 0x797f85, face)
  const body = shell(
    [
      [0.002, 0, 0, -0.055, 0.012],
      [0.006, 0.049, 0.027, -0.05, 0.019],
      [0.03, 0.051, 0.029, -0.049, 0.027],
      [0.052, 0.046, 0.023, -0.049, 0.025],
      [0.073, 0.033, 0.018, -0.05, 0.021],
      [0.081, 0, 0, -0.052, 0.023],
    ],
    fine ? 16 : 7,
    0.914,
  )
  put(
    body
      .rotateX(Math.PI * 0.5)
      .translate(0, 0.047, 0)
      .scale(scale, scale, scale),
    graphite,
    alloy,
  )
  rod([0, -0.023, 0], [-0.004, 0.013, 0.006], 0.006, steel, chrome, 0.009)
  rod([0, -0.034, 0], [0, -0.016, 0], 0.0057, inset, moulded, 0.006)
}

function clubs(B, pull) {
  // Coordinates at the cuff, the height of the hosel, the spread from the
  // lie of the shaft, and the yaw of the toe. Each bay has a different lie.
  const lie = pull
    ? [
        [0.042, 0.068, 1.242, 0.024, 0.024, -1.52],
        [-0.047, 0.061, 1.14, 0.031, 0.029, -2.36],
        [0.061, 0.007, 1.132, 0.021, -0.011, 1.36],
        [-0.062, -0.004, 1.111, -0.019, -0.015, 1.78],
        [0.013, 0.004, 1.075, 0.002, -0.026, 2.27],
        [-0.012, -0.01, 1.053, -0.002, -0.021, 1.43],
        [0.051, -0.064, 1.028, 0.009, -0.019, 0.742],
        [-0.046, -0.065, 1.034, -0.017, -0.016, 2.176],
      ]
    : [
        [0.051, -0.064, 1.248, 0.021, -0.029, 0.645],
        [-0.042, -0.063, 1.204, -0.019, -0.024, 2.58],
        [0.065, 0.003, 1.148, 0.031, 0.005, -0.25],
        [-0.064, 0.002, 1.129, -0.029, 0.003, 3.67],
        [0.013, -0.011, 1.195, 0.007, -0.004, -0.09],
        [-0.01, 0.011, 1.162, -0.01, 0.016, 2.93],
        [0.045, 0.058, 1.089, 0.021, 0.017, -0.96],
        [-0.042, 0.056, 1.057, -0.01, 0.018, 3.41],
        [0.019, 0.079, 1.046, 0.002, 0.02, -0.21],
        [-0.018, 0.073, 1.102, -0.008, 0.034, 3.02],
      ]
  lie.forEach(([x, z, h, dx, dz, yaw], i) => {
    const wood = i < 2
    const start = [x - (dx * 0.09) / (h - 0.98), 0.89, z - (dz * 0.09) / (h - 0.98)],
      end = [x + dx, h, z + dz]
    const shaftColour = wood ? (i ? 0x3f5e87 : graphite) : aluminium
    B.rod(start, end, 0.0054, shaftColour, chrome, 0.0047, B.fine ? 8 : 4)
    const head = parts(B.fine)
    if (wood) {
      if (pull) woodHead(head, !!i)
      else cover(head, !!i)
    } else blade(head, 0.31 + 0.04 * i)
    const shaft = vector(...end)
      .sub(vector(...start))
      .normalize()
    const q = new THREE.Quaternion().setFromUnitVectors(up, shaft)
    const g = head.finish()
    if (pull) g.rotateZ(wood ? -0.296 : 0.225)
    g.rotateY(yaw)
      .applyQuaternion(q)
      .translate(...end)
    B.add(g)
  })
}

// On the parked trolley the rounded bag shoe, rather than a third wheel,
// bears on z=.62. Both variants therefore use the same support plane.
function pullCart(fine) {
  const load = parts(fine),
    frame = parts(fine)
  const { box, rod, put, cord } = frame
  const rake = 0.715,
    s = Math.sin(rake),
    c = Math.cos(rake)
  const lift = 0.106 * s - 0.104 * c,
    forward = 0.62 + 0.106 * c + 0.104 * s
  bag(load, true)
  clubs(load, true)
  const spine = (h, d) => [0, lift + c * h + s * d, forward - s * h + c * d]
  // The rental bag is shorter. Keep its shoe on the support plane.
  const scale = 0.89,
    height = (h) => 0.104 + scale * (h - 0.104)
  const payload = load
    .finish()
    .scale(1, scale, 1)
    .translate(0, height(0), 0)
    .rotateX(-rake)
    .translate(0, lift, forward)
  const beam = (a, b, w = 0.03) => {
    const start = vector(...a),
      dir = vector(...b).sub(start)
    box(w, dir.length(), w, 0.0026, rubber, alloy)
      .translate(0, dir.length() / 2, 0)
      .applyQuaternion(new THREE.Quaternion().setFromUnitVectors(up, dir.normalize()))
      .translate(...a)
  }
  beam(spine(0.156, -0.146), spine(1.25, -0.146))
  const top = spine(1.245, -0.146)
  const arc = [
    [0, 0, 0],
    [0, 0.029, -0.02],
    [0, 0.05, -0.066],
    [0, 0.069, -0.105],
    [0, 0.097, -0.119],
    [0, 0.12, -0.109],
    [-0.008, 0.133, -0.089],
  ].map((p) => p.map((v, i) => v + top[i]))
  cord(arc, 0.0122, inset, moulded, 0, fine ? 18 : 7)
  const tip = arc.at(-1)
  const grip = shell(
    fine
      ? [
          [0, 0.012],
          [0.004, 0.016],
          [0.01, 0.016],
          [0.013, 0.015],
          [0.019, 0.016],
          [0.087, 0.016],
          [0.095, 0.017],
          [0.103, 0.014],
          [0.107, 0.009],
          [0.108, 0],
        ]
      : [
          [0, 0.015],
          [0.098, 0.016],
          [0.108, 0],
        ],
    fine ? 14 : 6,
  )
  put(
    grip
      .rotateX(1.328)
      .rotateY(-0.962)
      .translate(...tip),
    inset,
    foam,
  )
  if (fine) {
    put(new THREE.SphereGeometry(0.0135, 12, 8).translate(...tip), inset)
    rod(spine(1.218, -0.146), spine(1.255, -0.146), 0.02, rubber, moulded, 0.018)
  }
  // Curved rear stays and wide five-spoke wheels with a plain tread.
  const n = fine ? 36 : 12
  for (const sign of [-1, 1]) {
    const joint = spine(0.548, -0.146)
    const hub = [0.32 * sign, 0.15, -0.02]
    const knee = [0.164 * sign, 0.186, 0.178]
    cord(
      [joint, [0.087 * sign, 0.257, 0.285], knee, [0.227 * sign, 0.158, 0.081], [0.277 * sign, 0.15, -0.02]],
      0.0142,
      rubber,
      alloy,
      0,
      fine ? 12 : 4,
    )
    rod([0.249 * sign, 0.15, -0.02], hub, 0.013, rubber)
    const rim = shell(
      fine
        ? [
            [-0.037, 0.113],
            [-0.037, 0.136],
            [-0.031, 0.148],
            [-0.021, 0.15],
            [0.021, 0.15],
            [0.031, 0.148],
            [0.037, 0.136],
            [0.037, 0.113],
            [0.031, 0.109],
            [-0.031, 0.109],
            [-0.037, 0.113],
          ]
        : [
            [-0.035, 0.11],
            [-0.035, 0.15],
            [0.035, 0.15],
            [0.035, 0.11],
            [-0.035, 0.11],
          ],
      n,
    )
    put(rim.rotateZ(-Math.PI / 2).translate(...hub), 0x222326, foam)
    for (let i = 0; i < 5; i++) {
      const a = (i * tau) / 5 + 0.34
      box(0.039, 0.106, 0.014, 0.002, inset)
        .translate(0, 0.066, 0)
        .rotateX(a)
        .translate(...hub)
      if (fine)
        box(0.006, 0.093, 0.011, 0, rubber)
          .translate(0.019 * sign, 0.068, 0)
          .rotateX(a)
          .translate(...hub)
    }
    rod([0.28 * sign, 0.15, -0.02], [0.36 * sign, 0.15, -0.02], 0.031, inset, moulded, 0.026, fine ? 16 : 7)
    if (fine) rod([0.36 * sign, 0.15, -0.02], [0.365 * sign, 0.15, -0.02], 0.017, rubber)
    for (const h of [height(0.166), height(0.91)]) {
      const path = [spine(h, -0.146), spine(h, -0.105), spine(h, -0.037)]
      path[1][0] = 0.093 * sign
      path[2][0] = 0.121 * sign
      cord(path, 0.012, inset, moulded, 0, 6)
    }
  }
  // The divot sand pail hangs vertically from the central rail.
  const bucket = shell(
    fine
      ? [
          [0, 0],
          [0, 0.055],
          [0.011, 0.057],
          [0.157, 0.069],
          [0.161, 0.072],
          [0.166, 0.071],
          [0.166, 0.066],
          [0.117, 0.063],
          [0.117, 0],
        ]
      : [
          [0, 0],
          [0, 0.055],
          [0.166, 0.071],
          [0.117, 0.063],
          [0.117, 0],
        ],
    fine ? 22 : 8,
  )
  put(bucket.translate(0.035, 0.16, 0.154), 0x182122)
  if (fine) {
    rod([0.035, 0.277, 0.154], [0.035, 0.283, 0.154], 0.063, 0x8b7660, canvas)
    const hook = spine(0.687, -0.146)
    cord([[-0.035, 0.317, 0.154], hook, [0.105, 0.317, 0.154]], 0.0026, enamel, alloy, 0, 11)
    // Leave the tag hanging plumb, independently of the bag's rake.
    const [, y, z] = spine(height(0.933), -0.089)
    cord(
      [
        [0.094, y, z],
        [0.127, y - 0.015, z],
        [0.152, y - 0.056, z],
        [0.17, y - 0.132, z],
      ],
      0.0028,
      inset,
      binding,
    )
    rod([0.168, y - 0.164, z], [0.172, y - 0.164, z], 0.032, 0xc6cbd1, binding, 0.032, 24)
      .translate(0, 0.164 - y, 0)
      .scale(1, 1.39, 1)
      .translate(0, y - 0.164, 0)
    rod([0.167, y - 0.132, z], [0.173, y - 0.132, z], 0.004, enamel, alloy)
  }
  return mergeGeometries([payload, frame.finish()])
}

function cart(fine) {
  const load = parts(fine),
    frame = parts(fine)
  bag(load)
  clubs(load)
  chassis(frame)
  const tilted = load.finish().rotateX(-0.46).translate(0, 0.051, 0.285)
  return mergeGeometries([tilted, frame.finish()])
}

export function trolley(many) {
  const finish = material()
  const levels = [true, false].map((fine) => ({
    buggy: many(cart(fine), finish, 40),
    wheels: many(roller(fine), finish, 120),
  }))
  const parked = [true, false].map((fine) => ({ buggy: many(pullCart(fine), finish, 12) }))
  const batches = levels.flatMap(({ buggy, wheels }) => [buggy, wheels]).concat(parked.map((p) => p.buggy))
  const offsets = [
    [-0.32, 0.15, -0.02],
    [0.32, 0.15, -0.02],
    [0, 0.12, 0.62],
  ].map((p) => vector(...p))
  return {
    offsets,
    level(range, pull) {
      return (pull ? parked : levels)[range < 24 ? 0 : 1]
    },
    begin() {
      for (const batch of batches) batch.count = 0
    },
    end() {
      for (const batch of batches) {
        batch.visible = !!batch.count
        if (!batch.visible) continue
        batch.instanceMatrix.needsUpdate = true
        if (batch.instanceColor) batch.instanceColor.needsUpdate = true
      }
    },
  }
}
