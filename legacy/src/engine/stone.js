// Weathered river stone. Clip the parent mass against bedding faces and
// fracture planes, then erode corners. Coarse and fine meshes sample the
// same function so projecting ledges keep their shape at a distance.
import * as THREE from 'three'
import { dice, fbm, soft, vnoise } from './shared.js'

// Quarry-cut facing at a bridge has a planar bed, hammered edges and
// occasional missing corners. Concentrate vertices around the bevel so
// even broad flat ledges have a worn silhouette. Seed each cut once, then
// evaluate it in stone coordinates at all three resolutions.
function slab(seed, detail) {
  const r = dice(8416 + 443 * seed)
  const [nx, ny, nz] = detail >= 5 ? [17, 9, 10] : detail >= 1 ? [6, 4, 4] : [3, 2, 2]
  const g = new THREE.BoxGeometry(2, 2, 2, nx, ny, nz).toNonIndexed()
  const pos = g.attributes.position
  const cuts = []
  for (const x of [-1, 1])
    for (const y of [-1, 1])
      for (const z of [-1, 1]) {
        const normal = new THREE.Vector3(
          x * (0.77 + r() * 0.51),
          y * (0.33 + r() * 0.54),
          z * (0.34 + r() * 0.49),
        ).normalize()
        const limit = normal.dot(new THREE.Vector3(x, y, z)) - 0.04 - 0.34 * r() ** 1.26
        cuts.push({ normal, limit })
      }
  const vertex = new THREE.Vector3()
  const bias = seed * 71.49,
    slant = (r() - 0.5) * 0.091,
    bevel = 0.114 + r() * 0.078
  const dense = (t) => t * (1.31 - 0.31 * t * t)
  const chipped = new Map()
  for (let i = 0; i < pos.count; i++) {
    vertex.fromBufferAttribute(pos, i)
    // BoxGeometry emits six independent grids. Match the coordinates
    // before adding any noise to keep the edges closed.
    const id = vertex
      .toArray()
      .map((x) => Math.round(x * 1e4))
      .join()
    if (!chipped.has(id)) {
      const x = dense(vertex.x),
        y = dense(vertex.y),
        z = dense(vertex.z)
      const q = x * 2.89 + z * 1.73,
        w = y * 1.53 - z * 0.813
      const flecks = fbm(q * 2.15 + bias, w * 2.32, 3)
      const seams = vnoise(4.3 * q + w, 1.106 * w + bias)
      const chip = soft(0.51, 0.82, 0.69 * flecks + 0.31 * seams)
      const size = bevel + 0.194 * chip + 0.157 * (fbm(q, w + bias, 2) - 0.5)
      // The long face of a cut block is roughly twice as wide as its
      // depth. Use a smaller relative radius on the ends.
      vertex.set(x, y, z)
      // Intersect one ray with the rounded box and the cut planes.
      // Moving radially preserves winding at heavily chipped corners.
      let inside = 1 - size,
        outside = 1
      for (let k = 0; k < 9; k++) {
        const t = (inside + outside) * 0.5
        const dx = Math.max(0, (Math.abs(t * x) - 1) / 0.43 + size)
        const dy = Math.max(0, Math.abs(t * y) - 1 + size)
        const dz = Math.max(0, Math.abs(t * z) - 1 + size)
        if (dx * dx + dy * dy + dz * dz > size * size) outside = t
        else inside = t
      }
      for (const { normal, limit } of cuts) {
        outside = Math.min(outside, limit / Math.max(0.001, vertex.dot(normal)))
      }
      vertex.multiplyScalar(outside)
      const layer = fbm(q * 1.57 + bias, y * 16.32 + z * 1.51, 3)
      const flake = 0.067 * (flecks - 0.49) + 0.061 * (layer - 0.5) - 0.057 * chip
      vertex.x *= 1 + 0.48 * flake
      vertex.y = 0.837 * (vertex.y * (1 + flake) + slant * z)
      vertex.z = vertex.z * (1 + flake) + 0.039 * x * w
      chipped.set(id, vertex.clone())
    }
    const p = chipped.get(id)
    pos.setXYZ(i, p.x, p.y, p.z)
  }
  return g
}

export function fracture(seed, cut, detail) {
  const g = cut ? slab(seed, detail) : new THREE.IcosahedronGeometry(1, detail)
  g.userData.cut = !!cut
  if (!cut) erode(g, seed)
  g.computeVertexNormals()
  const pos = g.attributes.position,
    normals = g.attributes.normal
  const axis = new THREE.Vector3(),
    locations = new Map(),
    shared = []
  for (let i = 0; i < pos.count; i++) {
    const id = axis
      .fromBufferAttribute(pos, i)
      .toArray()
      .map((t) => Math.round(t * 100000))
      .join()
    if (!locations.has(id)) locations.set(id, new THREE.Vector3())
    shared.push(locations.get(id))
    shared[i].add(axis.fromBufferAttribute(normals, i))
  }
  for (let i = 0; i < pos.count; i++) {
    axis
      .fromBufferAttribute(normals, i)
      .lerp(shared[i].normalize(), cut ? 0.46 : 0.65)
      .normalize()
    normals.setXYZ(i, axis.x, axis.y, axis.z)
  }
  return g
}

function erode(g, seed) {
  const pos = g.attributes.position
  const r = dice(739 + seed * 241)
  const planes = []
  for (let i = 0; i < 3; i++)
    for (const sign of [-1, 1]) {
      const n = new THREE.Vector3().setComponent(i, sign)
      n.add(new THREE.Vector3(r() - 0.5, r() - 0.5, r() - 0.5).multiplyScalar(0.51)).normalize()
      planes.push([n, 0.96 + r() * 0.076])
    }
  for (let j = 0; j < 14; j++) {
    const n = new THREE.Vector3(r() - 0.5, r() - 0.5, r() - 0.5).normalize()
    planes.push([n, 0.835 + r() * 0.343])
  }
  const p = new THREE.Vector3()
  const f = (x) => Math.sign(x) * Math.abs(x) ** 0.846
  for (let i = 0; i < pos.count; i++) {
    p.fromBufferAttribute(pos, i)
    p.set(f(p.x), f(p.y), f(p.z)).normalize()
    let radial = 1.78
    // Smooth minimum keeps a lip of worn stone along each intersection.
    for (const [n, limit] of planes) {
      const h = limit / Math.max(0.001, p.dot(n))
      const a = Math.max(0, 0.093 - Math.abs(radial - h))
      radial = Math.min(radial, h) - (a * a) / 0.372
    }
    const chip = fbm(p.x * 3.7 + p.y * 1.32 + seed, p.z * 3.2 + p.y * 3.17, 3) - 0.5
    const sediment = fbm(p.x * 1.54 + p.z * 1.46, p.y * 11.89 + seed + p.z * 0.67, 3) - 0.5
    radial *= 1 + 0.071 * sediment
    p.multiplyScalar(radial * (1 + chip * 0.191))
    p.y *= 0.84
    pos.setXYZ(i, p.x, p.y, p.z)
  }
}

// A small, periodic 3D volume gives stone and bark relief independent of
// projection. The second field is used to warp the veins in the first.
function grainVolume() {
  const n = 64,
    r = dice(4787)
  const data = Uint8Array.from({ length: n ** 3 * 2 }, () => Math.floor(r() * 256))
  const t = new THREE.Data3DTexture(data, n, n, n)
  t.format = THREE.RGFormat
  t.magFilter = THREE.LinearFilter
  t.minFilter = THREE.LinearMipmapLinearFilter
  t.wrapS = t.wrapT = t.wrapR = THREE.RepeatWrapping
  t.generateMipmaps = true
  t.needsUpdate = true
  return t
}
export const geologicalNoise = grainVolume()
// Bedding and splits turn with individual stones. The flood stain, rain
// streaks and dark apron under the water are relative to the stream.
export const rockShader = {
  uniforms: { uStone: { value: geologicalNoise } },
  vpars: 'attribute float bankLevel; varying vec4 vBlock; varying vec3 vWp, vSize;',
  vertex: `vec3 transformed=position;
    vWp=(instanceMatrix*vec4(position,1.)).xyz;
    vSize=vec3(length(instanceMatrix[0].xyz),length(instanceMatrix[1].xyz),length(instanceMatrix[2].xyz));
    vBlock=vec4(position*vSize,bankLevel);`,
  fpars: `
    varying vec4 vBlock; varying vec3 vWp, vSize;
    uniform float uWet;
    uniform highp sampler3D uStone;
    vec2 mineral(vec3 p,float scale){
      return texture(uStone,p*(scale/64.)).rg;
    }
    float fault(float x,float size){
      float pixel=max(.0001,fwidth(x)*.49);
      return (1.-smoothstep(.25*size,size+pixel,abs(x)))*size/(size+.57*pixel);
    }
    float patina(vec3 p){
      vec2 grit=mineral(p,37.29);
      vec2 nicks=mineral(p,142.);
      float pit=smoothstep(.591,.779,.51*grit.g+.49*nicks.g);
      return .0061*grit.x+.00196*nicks.r-.0028*pit;
    }`,
  tint: `
    float above=vWp.y-vBlock.w;
    vec3 p=vBlock.xyz+vSize.zxy*7.3;
    vec2 broad=mineral(p,3.41);
    vec3 q=p+vec3(-.057,.039,.024)*(broad.r-.5);
    vec2 strata=mineral(q*vec3(1.,3.3,1.),5.85);
    vec2 stain=mineral(vWp,8.57);
    vec2 grit=mineral(q,24.71);
    vec2 chips=mineral(p,68.3);
    vec2 fleck=mineral(vWp,171.6);
    vec2 dust=mineral(p,385.);
    // Minerals split preferentially along the bed. Deep fractures follow
    // a coarser field and peter out under the unbroken rock.
    float vein=.31*broad.r+.46*strata.r+.23*grit.g;
    float flank=strata.g-.5+.21*(grit.g-.5)+.084*(chips.x-.5);
    float bed=fault(flank,.039)*smoothstep(.38,.73,.74*broad.x+.26*chips.y);
    float field=broad.g-.5+.19*(strata.r-.5)+.046*(grit.r-.5)+.024*(chips.x-.5);
    float cleft=fault(field,.013)*smoothstep(.37,.61,vein);
    float holes=smoothstep(.625,.805,.49*chips.g+.34*fleck.x+.17*dust.r);
    float textureLight=.37*stain.g+.23*grit.r+.22*chips.r+.18*fleck.g;
    float decay=smoothstep(.51,.76,textureLight+.28*(broad.x-.5));
    float dark=(1.-.44*holes)*(1.-.54*bed)*(1.-.72*cleft);
    vec3 iron=mix(vec3(.57,.64,.778),vec3(1.189,1.039,.894),smoothstep(.26,.81,vein));
    float tone=.51+.397*grit.r+.42*chips.r+.48*(fleck.g-.5)+.43*(dust.g-.5);
    diffuseColor.rgb*=iron*tone;
    // Rain follows pores and leaves permanent dark runs behind.
    vec3 wash=vWp+vec3(.024,.007,.016)*(stain.g-.5);
    vec2 trail=mineral(wash*vec3(1.,.138,1.),11.47);
    float scar=smoothstep(.462,.81,.57*trail.g+.27*grit.g+.16*chips.x);
    float drip=.087*(stain.r-.5)+.074*(trail.g-.5)+.051*(grit.r-.5)+.021*(chips.r-.5);
    float capillary=above-drip;
    float tide=1.-smoothstep(.021,.173,capillary);
    float wet=1.-smoothstep(.002,.07,above-.34*drip);
    wet=max(wet,uWet*(.56+.28*scar+.22*chips.r));
    float aprons=1.-smoothstep(.083,.336,capillary);
    diffuseColor.rgb*=1.-.21*decay-.17*scar-.15*aprons;
    diffuseColor.rgb+=vec3(.051,.042,.036)*smoothstep(.66,.83,.45*fleck.g+.55*dust.r);
    // Pale crusts cluster on exposed ledges. Saturated moss favours the
    // porous stone above normal flow. Their edges break into tiny flecks.
    float colony=.36*stain.g+.21*grit.r+.23*fleck.g+.2*dust.r;
    float pale=smoothstep(.636,.712,colony+.087*(broad.r-.5)-.16*aprons);
    float moss=smoothstep(.623,.741,1.-colony+.081*scar+.141*aprons+.103*(trail.r-.5));
    moss*=smoothstep(-.031,.049,capillary);
    diffuseColor.rgb=mix(diffuseColor.rgb,vec3(.279,.293,.192)*(.33+.92*dust.g+.28*chips.r),pale*.68);
    diffuseColor.rgb=mix(diffuseColor.rgb,vec3(.041,.053,.013)*(.28+.66*fleck.r+.82*dust.g),moss*.93);
    diffuseColor.rgb*=mix(vec3(1.),vec3(.34,.431,.403),tide);
    diffuseColor.rgb*=mix(vec3(1.),vec3(.47,.51,.53),wet)*dark;
    float grain=.018*(strata.r-.5)+.009*(grit.r-.5)-.0033*bed-.0065*cleft;`,
  rough: `roughnessFactor=mix(.85+.14*(grit.r-.5),.255+.078*chips.x,wet);
    roughnessFactor=mix(roughnessFactor,.946,moss*.69);`,
  // Differentiate the broad splits in the view frame. The smallest
  // pits can fill only a fraction of one pixel. Evaluate those in world
  // space so highlights don't share the screen's 2x2 derivative blocks.
  bump: `
    vec3 dx=-dFdx(vViewPosition),dy=-dFdy(vViewPosition);
    vec3 U=cross(dy,normal), V=cross(normal,dx);
    float det=dot(dx,U);
    vec3 relief=sign(det)*(dFdx(grain)*U+dFdy(grain)*V)/max(1.e-10,abs(det));
    float texel=clamp(.52*length(fwidth(vWp)),.0017,.021);
    float baseHeight=patina(vWp);
    vec3 e=vec3(texel,0.,0.);
    vec3 perturb=vec3(patina(vWp+e.xyy),patina(vWp+e.yxy),patina(vWp+e.yyx))-baseHeight;
    perturb=mat3(viewMatrix)*perturb/texel;
    relief+=perturb-dot(normal,perturb)*normal;
    normal=normalize(normal-relief*((.89-.48*wet)/max(1.,length(relief)*1.34)));`,
  ao: `
    reflectedLight.indirectDiffuse*=mix(.37,.94,dark)*(1.-.137*aprons);
    reflectedLight.indirectSpecular*=mix(.087,.414,wet)*dark;
    reflectedLight.directSpecular*=mix(.071,.382,wet)*dark;`,
}
