// Club geometry in metres. The origin of each head is the centre of
// the ball at impact, with +X facing the target and the toe towards +Z.
import * as THREE from 'three'
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js'
import { join, soft } from '../shared.js'
import { recorded, IMPACT } from './mocap.js'

const vector = (...xyz) => new THREE.Vector3(...xyz)
const down = vector(0, -1, 0),
  up = vector(0, 1, 0)

// A player's resting club sits on a different part of the slope from
// their feet. Measure the plane through the head and leave a millimetre
// under its lowest edge. Distances are from the impact centre.
export function restClub(end, floor, putt) {
  const { x, z } = end
  const dx = (floor(x + 0.05, z) - floor(x - 0.05, z)) / 0.1
  const dz = (floor(x, z + 0.05) - floor(x, z - 0.05)) / 0.1
  const normal = vector(-dx, 1, -dz).normalize()
  end.y = floor(x, z) + (putt ? 0.02 : 0.0241) / normal.y
  return new THREE.Quaternion().setFromUnitVectors(up, normal)
}

export function balls() {
  // Latitude bands follow the sphere's circumference. The two neighbouring
  // bands are enough to locate the nearest dimple, including at the poles.
  return join(
    new THREE.MeshStandardMaterial({
      color: '#f4f5ef',
      roughness: 0.31,
      defines: { STANDARD: '', MOVING: '' },
    }),
    {
      vpars: 'attribute float clearance; varying float vAboveGreen; varying vec3 vBall; varying mat3 vRoll;',
      vertex: `vec3 transformed=position;
        vBall=normal;
        vRoll=mat3(modelViewMatrix)*mat3(instanceMatrix);
        vAboveGreen=clearance+(mat3(instanceMatrix)*normal).y;`,
      fpars: `varying float vAboveGreen; varying vec3 vBall; varying mat3 vRoll;
      vec3 pit(vec3 p,float i){
        float a=i*PI/16., r=sin(a);
        float count=max(1.,floor(31.5*r+.5));
        float stepSize=2.*PI/count, stagger=fract(i*.5);
        float t=atan(p.z,p.x)/stepSize;
        float angle=(floor(t-stagger+.5)+stagger)*stepSize;
        return p-vec3(cos(angle)*r,cos(a),sin(angle)*r);
      }`,
      bump: `
      vec3 p=normalize(vBall);
      float band=floor(acos(clamp(p.y,-1.,1.))*16./PI);
      vec3 a=pit(p,band), b=pit(p,band+1.);
      vec3 delta=dot(a,a)<dot(b,b)?a:b;
      float r=length(delta);
      float nearBall=1.-smoothstep(1.4,4.3,length(vViewPosition));
      float dip=1.-smoothstep(.064,.095,r);
      normal=normalize(normal-vRoll*delta*(3.2*dip*nearBall));
      diffuseColor.rgb*=1.-.051*nearBall*dip;
      // Two tapered strokes and a registration dot, printed under the
      // clear coat. Filter at the pixel scale to avoid flicker in flight.
      vec2 mark=abs(p.xz);
      float line=max(mark.y-.019,abs(mark.x-.34)-.231);
      float nib=max(mark.y+.64*(mark.x-.62),.563-mark.x);
      float ink=min(line,nib);
      float pixel=max(.002,.53*(fwidth(p.x)+fwidth(p.z)));
      float pigment=nearBall*(1.-smoothstep(-pixel,pixel,ink));
      float dotInk=nearBall*(1.-smoothstep(.047-pixel,.047+pixel,length(mark)));
      diffuseColor.rgb*=mix(vec3(1.),vec3(.017,.04,.083),pigment);
      diffuseColor.rgb*=mix(vec3(1.),vec3(.47,.035,.012),dotInk);
    `,
      ao: `
      // As the ball drops below the cut edge the visible sky contracts.
      // The white liner still returns some indirect light.
      float skyOpen=.16+.84*smoothstep(-1.68,.24,vAboveGreen);
      float above=smoothstep(-.38,.25,vAboveGreen);
      reflectedLight.indirectDiffuse*=skyOpen;
      reflectedLight.indirectSpecular*=skyOpen;
      reflectedLight.directDiffuse*=above;
      reflectedLight.directSpecular*=above;
    `,
    },
    'match-ball',
  )
}

const heels = {
  drive: vector(-0.033, 0.012, -0.04),
  wedge: vector(-0.031, 0.002, -0.033),
  putter: vector(-0.04, 0.012, -0.036),
}
function frame(d, across) {
  const y = d.clone().negate()
  const z = vector().crossVectors(across, y).normalize()
  return new THREE.Quaternion().setFromRotationMatrix(
    new THREE.Matrix4().makeBasis(vector().crossVectors(y, z), y, z),
  )
}
const references = new Map()
function reference(take) {
  if (!references.has(take)) {
    const p = recorded(IMPACT, false, take)
    references.set(take, frame(p.dir, p.wrists[0].sub(p.wrists[1])).invert())
  }
  return references.get(take)
}

export function equipment({ paint, merge, cyl, many, mat, contact }) {
  const box = (a, b, c, r = 0.002) => new RoundedBoxGeometry(a, b, c, 2, r)
  const steel = '#afb2b3',
    graphite = '#202427',
    silver = '#dbddda'
  const shaft = many(
    merge([
      paint(cyl(0.0142, 0.0117, 0.284, 0, -0.041, 0, 20), '#222528'),
      paint(cyl(0.0146, 0.0146, 0.006, 0, 0.1, 0, 20), '#1a1c20'),
      ...[-0.167, 0.079, 0.09].map((y) => paint(cyl(0.0143, 0.0143, 0.0018, 0, y, 0, 20), '#b3aa94')),
      paint(cyl(0.0063, 0.0041, 0.827, 0, -0.589, 0, 12), silver),
      paint(cyl(0.0055, 0.006, 0.032, 0, -0.985, 0, 12), graphite),
    ]),
    mat('shaft', { roughness: 0.345, metalness: 0.62 }),
    48,
  )
  const socket = many(
    paint(cyl(0.0067, 0.0065, 1, 0, -0.5, 0, 12), steel),
    mat('hosel', { roughness: 0.29, metalness: 0.75 }),
    48,
  )
  const knife = (w, h, l) => box(w, h, l, 0.0022)
  const drive = many(
    merge([
      paint(box(0.078, 0.054, 0.103, 0.021).translate(-0.061, -0.003, 0), graphite),
      paint(
        new THREE.SphereGeometry(1, 24, 16).scale(0.054, 0.025, 0.053).translate(-0.082, -0.006, 0),
        '#1e2126',
      ),
      paint(knife(0.004, 0.036, 0.084).rotateZ(0.159).translate(-0.0224, 0, 0), '#858c93'),
      ...[0, 1, 2, 3, 4, 5].map((i) =>
        paint(
          knife(0.0015, 0.00065, 0.074).translate(-0.0187 - 0.00075 * i, -0.012 + i * 0.0046, 0),
          '#3a3d40',
        ),
      ),
      paint(knife(0.027, 0.0013, 0.0018).translate(-0.064, 0.0245, 0), silver),
    ]),
    mat('drive', { roughness: 0.245, metalness: 0.45 }),
    30,
  )
  const iron = (w, h, l, dy, dx, colour) => paint(knife(w, h, l).rotateZ(0.665).translate(dx, dy, 0), colour)
  const wedge = many(
    merge([
      iron(0.012, 0.049, 0.09, -0.001, -0.029, steel),
      iron(0.009, 0.038, 0.083, 0.001, -0.0245, silver),
      iron(0.021, 0.016, 0.091, -0.01, -0.028, '#757676'),
      ...[0, 1, 2, 3, 4, 5, 6].map((i) =>
        iron(0.0011, 0.00065, 0.073, -0.012 + 0.004 * i, -0.0081 - 0.00312 * i, '#626464'),
      ),
    ]),
    mat('wedge', { roughness: 0.349, metalness: 0.73 }),
    26,
  )
  const putter = many(
    merge([
      paint(knife(0.025, 0.028, 0.114).translate(-0.034, -0.005, 0), '#363e43'),
      paint(knife(0.003, 0.019, 0.084).translate(-0.021, -0.004, 0), '#c7cbc8'),
      ...[-1, 1].map((s) =>
        paint(box(0.054, 0.021, 0.025, 0.005).translate(-0.049, -0.007, 0.044 * s), steel),
      ),
      paint(knife(0.029, 0.006, 0.091).translate(-0.048, -0.014, 0), graphite),
      paint(knife(0.017, 0.001, 0.0027).translate(-0.034, 0.0094, 0), silver),
    ]),
    mat('putter', { roughness: 0.278, metalness: 0.61 }),
    28,
  )
  const heads = { drive, wedge, putter },
    all = [shaft, socket, drive, wedge, putter]
  const matrix = new THREE.Matrix4(),
    scale = vector()
  function put(mesh, p, q, s, y = s) {
    if (mesh.count >= mesh.instanceMatrix.count) return
    mesh.setMatrixAt(mesh.count++, matrix.compose(p, q, scale.set(s, y, s)))
  }
  const yaw = new THREE.Quaternion(),
    q = new THREE.Quaternion(),
    flat = new THREE.Quaternion()
  const centre = vector(),
    ray = vector(),
    end = vector(),
    heel = vector(),
    axis = vector()
  function draw(club, x, y, z, angle, size, kind) {
    const { hands, dir, length, roll, take } = club
    yaw.setFromAxisAngle(up, angle)
    centre.copy(hands).applyQuaternion(yaw).multiplyScalar(size)
    centre.x += x
    centre.y += y
    centre.z += z
    ray.copy(dir).applyQuaternion(yaw)
    q.setFromUnitVectors(down, ray)
    put(shaft, centre, q, size, (length - 0.069) * size)
    end.copy(centre).addScaledVector(ray, length * size)
    // Roll the clubface with the hands. Square the face to the target
    // and level the sole as the club comes down to the turf.
    if (roll) {
      const level = 1 - soft(0.073, 0.39, hands.y + dir.y * length)
      q.copy(frame(dir, roll)).multiply(reference(take)).slerp(flat, level).premultiply(yaw)
    } else {
      q.copy(yaw)
      if (club.lie) q.multiply(club.lie)
    }
    put(heads[kind], end, q, size)
    if (club.lie && contact) {
      const putt = kind === 'putter'
      heel.set(putt ? -0.043 : -0.029, putt ? -0.014 : -0.018, 0)
      heel.applyQuaternion(q).multiplyScalar(size).add(end)
      contact.draw(heel.x, heel.y, heel.z, 0.093 * size, 0.157 * size, q, 0.46)
    }
    heel.copy(heels[kind]).applyQuaternion(q).multiplyScalar(size).add(end)
    centre.addScaledVector(ray, (length - 0.07) * size)
    axis.subVectors(heel, centre)
    const span = axis.length()
    put(socket, centre, q.setFromUnitVectors(down, axis.normalize()), size, span + 0.002)
  }
  return {
    draw,
    begin() {
      for (const m of all) m.count = 0
    },
    end() {
      for (const m of all) m.instanceMatrix.needsUpdate = true
    },
  }
}
