// Irregular wall facing. The joint between two stones is their perpendicular
// bisector. Cutting with the same line on both sides makes the stones fit.
import * as THREE from 'three'
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js'
import { dice, lerp, fbm } from './shared.js'

function bisect(poly, [x, y], [u, v]) {
  const a = u - x,
    b = v - y
  const m = 0.5 * (a * (x + u) + b * (y + v))
  const next = []
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i],
      q = poly[(i + 1) % poly.length]
    const d = a * p[0] + b * p[1] - m,
      e = a * q[0] + b * q[1] - m
    if (d <= 0) next.push(p)
    if (d * e < 0) next.push([lerp(p[0], q[0], d / (d - e)), lerp(p[1], q[1], d / (d - e))])
  }
  return next
}

export function stones(width, height, { size = 0.3, seed = 703 } = {}) {
  const r = dice(seed)
  const cols = Math.max(1, Math.round(width / size))
  const rows = Math.max(1, Math.round(height / size))
  const sites = []
  for (let j = 0; j < rows; j++)
    for (let i = 0; i < cols; i++) {
      const x = ((i + 0.06 + r() * 0.88) * width) / cols
      const y = ((j + 0.06 + r() * 0.88) * height) / rows
      sites.push([x, y])
      if (r() < 0.1) sites.push([x * 0.62 + ((i + r()) * 0.38 * width) / cols, ((j + r()) * height) / rows])
    }
  return sites.map((p) => {
    let poly = [
      [0, 0],
      [width, 0],
      [width, height],
      [0, height],
    ]
    for (const q of sites) {
      if (p === q) continue
      poly = bisect(poly, p, q)
    }
    return poly
  })
}

// The first course supports the arch. Its wedge joints radiate outwards
// from the centre. Fit the rubble above it in shallower, uneven beds.
export function archCourses(width, height, seed) {
  const r = dice(seed),
    polygons = []
  let x = 0,
    a = 0
  const spring = 0.404 * height
  while (x < width) {
    let y = x + 0.157 + 0.206 * r()
    if (width - y < 0.137) y = width
    const b = y === width ? y : y + (y - width * 0.5) * 0.025 + 0.071 * (r() - 0.5)
    polygons.push([
      [x, 0],
      [y, 0],
      [b, spring],
      [a, spring],
    ])
    x = y
    a = b
  }
  const upper = stones(width * 0.69, height - spring, { size: 0.149, seed: seed + 768 })
  for (const poly of upper) polygons.push(poly.map(([x, y]) => [x / 0.69, y + spring]))
  // Apply the same settling to both courses at the spring line.
  for (const polygon of polygons)
    for (const pt of polygon) {
      const [u, v] = pt
      pt[1] += 0.109 * (fbm(u * 3.1 + seed, 71.21) - 0.5) * Math.sin((v / height) * Math.PI)
    }
  return polygons
}

// Round the coping edge and knock pieces out before projecting the
// underside onto the arch. Shared corner positions use the same erosion.
export function coping(B, profile, x0, x1, centre, width, col, seed) {
  const depth = 0.096
  const g = new RoundedBoxGeometry(x1 - x0, depth, width, 2, 0.012)
  const pos = g.attributes.position,
    dir = g.attributes.normal
  const colour = []
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i),
      y = pos.getY(i),
      z = pos.getZ(i),
      s = x + 0.5 * (x1 + x0)
    const edge = Math.min((x1 - x0) / 2 - Math.abs(x), width / 2 - Math.abs(z))
    const rough = fbm(x * 15.14 + y * 5.27 + seed, z * 29.91 + y * 13.08, 3)
    const breakage = Math.max(0, 1 - edge * 17) * Math.max(0, rough - 0.39)
    const dz = 0.008 * (rough - 0.5) - 0.037 * breakage
    const tone = (0.77 + 0.41 * rough) * (1 - 0.72 * breakage)
    colour.push(tone, tone, tone)
    pos.setXYZ(
      i,
      s + dir.getX(i) * dz,
      profile(s) + y - depth * 0.5 + dir.getY(i) * dz,
      centre + z + dir.getZ(i) * dz,
    )
  }
  g.setAttribute('color', new THREE.Float32BufferAttribute(colour, 3))
  g.computeVertexNormals()
  B.put('block', g, col)
}

// Break up each straight cut with a shared displacement so both stones
// follow the same jagged fracture. The cuts at the corners and the depth
// of each split face vary separately. Each stone has an inset lip where
// the recessed mortar can collect dirt and cast a small contact shadow.
export function facing(
  B,
  { width, height, profile, depth, offset, seed, palette, size = 0.3, arch = false, inward = false },
) {
  const r = dice(seed + 401)
  const polygons = arch ? archCourses(width, height, seed) : stones(width, height, { size, seed })
  const sign = (Math.sign(offset) || 1) * (inward ? -1 : 1)
  function warp(x, y) {
    const u = x / size,
      v = y / size
    const A = fbm(u * 2.83 + seed, v * 2.83 + 13, 3) - 0.5
    const B = fbm(u * 3.72 + seed + 291, v * 3.72, 3) - 0.5
    const q = lerp(0.36, 1, Math.min(1, 10 * Math.min(y, height - y)))
    return [x - width * 0.5 + size * 0.165 * A, y + size * 0.147 * B * q]
  }
  for (const poly of polygons) {
    if (poly.length < 3) continue
    const [cx, cy] = poly.reduce(([u, v], [x, y]) => [u + x / poly.length, v + y / poly.length], [0, 0])
    const C = cx - width * 0.5
    const Y = profile(C, cy / height)
    const col = new THREE.Color(palette[Math.floor(r() * palette.length)]).multiplyScalar(0.81 + r() * 0.39)
    const outward = offset + sign * depth * (0.46 + (arch ? 0.188 : 0.24) * r())
    const slope = (r() - 0.5) * 0.093,
      tilt = (r() - 0.5) * 0.13
    const stone = (u, v, z, shade = 1) => [u, v, z, shade]
    const crown = stone(C, Y, outward + sign * (0.003 + 0.007 * r()), 1.01)
    const face = [],
      lip = [],
      base = []
    const chip = poly.map(() => 0.019 + 0.14 * r() ** 1.69)
    for (let i = 0; i < poly.length; i++) {
      const p = poly[i],
        next = (i + 1) % poly.length,
        q = poly[next]
      const dist = Math.hypot(p[0] - q[0], p[1] - q[1])
      const steps = Math.max(1, Math.floor(dist / (arch ? 0.035 : 0.056)))
      for (let j = 0; j <= steps; j++) {
        const t = j === 0 ? chip[i] : j === steps ? 1 - chip[next] : j / steps
        const [x, v] = warp(lerp(p[0], q[0], t), lerp(p[1], q[1], t))
        const y = profile(x, v / height)
        const len = Math.max(0.052, Math.hypot(x - C, y - Y))
        const joint = ((arch ? 0.0019 : 0.003) + 0.0021 * r()) / len
        const inset = joint + (0.0044 + 0.011 * r() ** 1.25) / len
        const z = outward + sign * ((x - C) * slope + (y - Y) * tilt + (arch ? 0.012 : 0.006) * (r() - 0.5))
        const X = lerp(x, C, joint),
          Z = lerp(y, Y, joint)
        face.push(stone(lerp(x, C, inset), lerp(y, Y, inset), z, 0.83 + 0.19 * r()))
        lip.push(stone(X, Z, z - sign * (0.005 + 0.011 * r()), 0.46 + 0.24 * r()))
        base.push(stone(X, Z, offset - sign * 0.51 * depth, 0.31))
      }
    }
    const P = [],
      K = []
    function tri(a, b, c) {
      for (const [x, y, z, shade] of sign > 0 ? [a, b, c] : [a, c, b]) {
        P.push(x, y, z)
        K.push(shade, shade, shade)
      }
    }
    for (let i = 0; i < face.length; i++) {
      const j = (i + 1) % face.length
      tri(crown, face[i], face[j])
      tri(face[i], lip[i], lip[j])
      tri(face[i], lip[j], face[j])
      tri(lip[i], base[i], base[j])
      tri(lip[i], base[j], lip[j])
    }
    const g = new THREE.BufferGeometry()
    g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3))
    g.setAttribute('color', new THREE.Float32BufferAttribute(K, 3))
    g.computeVertexNormals()
    B.put('block', g, col)
  }
}

// Pass along the profile before the batch is rotated into the world.
// s and v run along and across the road. h and d are signed distances
// above the intrados and below the coping respectively, all in metres.
export function weathering(B, bottom, crown) {
  return {
    put(material, g, colour) {
      const pos = g.attributes.position
      const exposures = new Float32Array(pos.count * 4)
      for (let i = 0; i < pos.count; i++) {
        const x = pos.getX(i),
          y = pos.getY(i)
        exposures.set([x, pos.getZ(i), y - bottom(x), crown(x) - y], 4 * i)
      }
      g.setAttribute('exposure', new THREE.BufferAttribute(exposures, 4))
      B.put(material === 'block' ? 'riverstone' : material, g, colour)
    },
  }
}

// The quarry grain runs through a whole stone. Surface stains and lichen
// cross its seams. Rain drains vertically down the face, leaving a darker
// apron above the water. The pitted exposed tops are bleached by the sun.
export const riverstone = {
  rough: 0.91,
  deep: 1,
  exposure: true,
  stone: true,
  glsl: `uniform highp sampler3D uStone;
    vec2 grain3(vec3 p,float scale){return texture(uStone,p*(scale/64.)).rg;}
    float hgt(vec2 q,vec3 p){
      vec2 vein=grain3(p*vec3(1.,1.8,1.),12.1),rind=grain3(p,57.4);
      vec2 chips=grain3(p,146.);
      float flake=.56*chips.r+.44*rind.g;
      float pit=smoothstep(.63,.86,flake);
      return .012*vein.r+.005*rind.r+.0013*chips.g-.0028*pit
        -.0036*(1.-smoothstep(.017,.088,abs(vein.y+.16*rind.r-.55)));
    }`,
  tint: `vec2 grit=grain3(p,26.7),pit=grain3(p,118.),dust=grain3(p,373.);
    vec2 strata=grain3(p*vec3(1.,3.3,1.),5.9);
    float seam=1.-smoothstep(.008,.07,abs(strata.r+.23*grit.r+.073*pit.g-.63));
    vec3 mineral=mix(vec3(.61,.67,.73),vec3(1.28,1.18,1.06),.34*grit.r+.66*strata.g);
    c*=mineral*(.59+.31*dust.r+.42*pit.g+.32*(grit.r-.5))*(1.-.39*seam);
    float cavities=smoothstep(.6,.79,.31*grit.r+.4*pit.g+.29*dust.g);
    c*=1.-.58*cavities;
    vec2 mottling=grain3(p,4.71);
    float below=vExposure.w;
    float damp=1.-smoothstep(-.018,.336,vExposure.z-.189*(mottling.x-.5));
    float patina=grain3(p,2.25).g;
    float under=1.-smoothstep(.0,.068,below);
    float base=smoothstep(2.07,3.46,abs(vExposure.x));
    float channel=vExposure.x+.018*(grit.x-.5)+.004*pit.y+1.36*sign(vExposure.y);
    float runs=.56*vnoise(vec2(channel*12.14,p.y*1.81))+.28*vnoise(vec2(channel*43.77,p.y*2.4))+.16*grit.g;
    float streaks=smoothstep(.49,.8,runs-.18*below);
    float bleed=smoothstep(.27,.74,.57*mottling.y+.26*grit.y+.17*pit.y);
    c*=1.-.24*damp-.16*base-.27*streaks-.14*bleed;
    float drip=smoothstep(.071,.087,below)*(1.-smoothstep(.091,.263,below+.17*(mottling.g-.5)));
    c*=1.-.286*drip-.128*patina;
    c*=mix(vec3(1.),vec3(.45,.49,.32),smoothstep(.5,.67,.29*streaks+.48*patina+.23*grit.g));
    c*=mix(vec3(1.),vec3(.81,.65,.49),bleed*streaks);
    float sunbleach=smoothstep(.02,.71,wn.y)*under;
    c+=vec3(.086,.083,.074)*sunbleach*(.5+.76*grit.r);
    float colonies=.31*mottling.x+.24*grit.g+.23*pit.g+.125*dust.g+.095*strata.r;
    float lime=smoothstep(.617,.664,colonies-.051*damp+.08*(patina-.5));
    c=mix(c,vec3(.319,.317,.23)*(.41+.76*dust.y+.32*pit.x),.74*lime);
    float moss=smoothstep(.642,.74,1.-colonies+.214*damp+.104*streaks+.093*base+.11*(patina-.5));
    c=mix(c,vec3(.036,.051,.009)*(.32+1.21*dust.x+.37*grit.r),.91*moss);
    c*=1.-.31*uWet;`,
  rain: 0.37,
}

export const wornRoad = {
  rough: 0.89,
  deep: 1,
  exposure: true,
  glsl: `float crack(vec2 p) {
      vec2 point = p*.931+.047*(fbm3(p*7.5)-.5)+.017*(vnoise(p*53.)-.5);
      vec2 cell = floor(point), f = fract(point);
      vec2 d = vec2(4.);
      for(int j=-1;j<=1;j++)for(int i=-1;i<=1;i++){
        vec2 k=vec2(float(i),float(j));
        vec2 disp=k+.14+.72*h22(k+cell)-f;
        float r=dot(disp,disp);
        d=vec2(min(d.x,r),min(d.y,max(d.x,r)));
      }
      return (1.-smoothstep(.001,.018,d.y-d.x))*smoothstep(.37,.71,vnoise(p*.87+26.));
    }
    float hgt(vec2 q,vec3 p){
      return .0019*vnoise(q*131.)+.0021*fbm3(q*21.)+.005*vnoise(q*2.);
    }`,
  tint: `float grit=vnoise(q*186.),wash=fbm3(q*5.2);
    float track=abs(vExposure.y+.024*(wash-.5)+.057*sin(vExposure.x*1.13));
    float lane=1.-smoothstep(.071,.25,abs(track-.538));
    float dirt=smoothstep(.769,1.123,track+.267*(wash-.5));
    c*=.76+.51*wash+.72*(grit-.5)+.18*(vnoise(q*28.1)-.5);
    float patches=smoothstep(.23,.65,.59*fbm3(q*1.17)+.41*wash);
    c*=.96-.146*lane-.295*dirt+.18*(patches-.5);
    float mud=smoothstep(.17,.34,wash*wash*(.74+.36*grit));
    c*=mix(vec3(1.),vec3(.654,.583,.495),mud*dirt);
    c*=1.-.58*smoothstep(.934,1.132,track);
    c=mix(c,vec3(.059,.037,.02)*(.56+grit),dirt*smoothstep(.44,.65,wash));
    c*=1.-.69*crack(q)*(1.-smoothstep(.003,.022,length(fwidth(q))));
    c+=vec3(.127,.113,.085)*smoothstep(.826,.95,grit);`,
  rain: 0.44,
}
