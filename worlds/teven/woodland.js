// Vegetation missing from the coarse survey. The heights along the creek
// and in the windbreaks are estimates from the registered camera tracks.
// A centreline defines a stand. Individual stems and species are inferred.
import * as THREE from 'three'
import { dice, vnoise, join, NOISE, WIND } from '../../src/engine/shared.js'
import { grow, HABIT } from '../../src/engine/plants/grow.js'
import { treeBend } from '../../src/engine/plants/wind.js'
import { blossom } from '../../src/engine/plants/blossom.js'
import { compound } from '../../src/engine/plants/poinciana.js'
import { inside } from '../../src/engine/geo.js'
import { site } from './terrace.js'
import { pace } from '../../src/engine/build.js'
import tracks from './flights.json' with { type: 'json' }

function growthSheet() {
  const P = [],
    N = [],
    C = [],
    I = [],
    leaves = []
  const v = (p, n, c, u = 0, t = -1, age = 0) => {
    leaves.push(u, t, age)
    P.push(p.x, p.y, p.z)
    N.push(n.x, n.y, n.z)
    C.push(c.r, c.g, c.b)
    return P.length / 3 - 1
  }
  const finish = () => {
    const geo = new THREE.BufferGeometry()
    for (const [name, values] of [
      ['position', P],
      ['normal', N],
      ['color', C],
      ['blade', leaves],
    ])
      geo.setAttribute(name, new THREE.Float32BufferAttribute(values, 3))
    geo.setIndex(I)
    return geo
  }
  return { v, I, finish }
}

// Spreading compound leaves sit just below the flower heads. At a
// distance each pinna takes the place of its tiny opposing leaflets.
function flowerLeaves({ v, I }, height, far) {
  const V = (x, y, z) => new THREE.Vector3(x, y, z)
  const green = new THREE.Color('#829949')
  const stem = new THREE.Color('#7c8038')
  const r = dice(7162)
  const strip = (a, b, w, t, tone) => {
    const d = b.clone().sub(a)
    const side = V(d.y, -d.x, 0).normalize()
    const n = side.clone().cross(d).normalize()
    const vertex = (p, x) => v(V(p.x + side.x * x, p.z, -p.y - side.y * x), V(n.x, n.z, -n.y), tone)
    const i = vertex(a, -w)
    vertex(a, w)
    vertex(b, -t)
    vertex(b, t)
    I.push(i, i + 1, i + 2, i + 2, i + 1, i + 3)
  }
  const axis = Array.from({ length: 17 }, (_, i) => V(0, 0, (i * height) / 16))
  const rib = (a, b, w, t, pinna) => {
    if (far && pinna) strip(a, b, 0.0075, 0.0061, green)
    else strip(a, b, w, t, stem)
  }
  const leaflet = (p, d, length, width, age) => {
    if (far) return
    const tone = green.clone().multiplyScalar(0.72 + 0.33 * r() + 0.31 * age)
    strip(p, p.clone().addScaledVector(d, length), width, width * 0.79, tone)
  }
  compound(axis, rib, leaflet, dice(151), 3)
}

// The same branches carry both representations. Model complete stamens
// and petals by the bridge. Beyond it a flower is only a pixel or two.
function flowerHeads(clusters, material, r) {
  const flowers = new THREE.LOD()
  const hues = clusters.map(() => new THREE.Color(0.83, 0.71, 0.68).multiplyScalar(0.53 + r() * 0.54))
  for (const distance of [0, 24, 65]) {
    const far = distance === 65
    const sheet = growthSheet()
    const petals = { v: (p, n, u, t, a, c) => sheet.v(p, n, c), tri: (...a) => sheet.I.push(...a) }
    // Keep each centre on its own stalk across the switch. Only the
    // petal area needs compensation when it falls below a pixel.
    const junction = blossom(petals, new THREE.Vector3(), 133, 1, 1, 0, far, far ? 1.66 : 1)
    flowerLeaves(sheet, junction.y, distance > 0)
    const bunches = new THREE.InstancedMesh(sheet.finish(), material, clusters.length)
    clusters.forEach((m, i) => {
      bunches.setMatrixAt(i, m)
      bunches.setColorAt(i, hues[i])
    })
    bunches.receiveShadow = true
    flowers.addLevel(bunches, distance, 0.09)
  }
  return flowers
}

// The lone trees below the terrace carry pale new growth, and the one
// by the bridge has summer flowers on its upper branches. Keep their
// woody framework and put the flush on the actual ends of the shoots.
function summerGrowth(trees, plan) {
  const material = join(
    new THREE.MeshStandardMaterial({
      vertexColors: true,
      side: THREE.DoubleSide,
      roughness: 0.56,
      defines: { STANDARD: '', W_LEAF: '' },
    }),
    {
      vpars: NOISE + WIND + treeBend + 'attribute vec3 blade; varying vec3 vBlade;',
      vertex: `vBlade=blade; vec3 transformed=position;
      #ifdef USE_INSTANCING
        vec3 point=(instanceMatrix*vec4(position,1.)).xyz;
        transformed+=inverse(mat3(instanceMatrix))*treeBend(point+modelMatrix[3].xyz,modelMatrix[3].y);
      #else
        transformed+=treeBend(position+modelMatrix[3].xyz,modelMatrix[3].y);
      #endif`,
      fpars: NOISE + 'varying vec3 vBlade;',
      // A small leaf resolves to a fraction of a pixel from the terrace.
      // Resolve its margin and veins only as the eye approaches the twig.
      tint: `float t=vBlade.y;
      float detail=1.-smoothstep(.08,.45,fwidth(t));
      if(t>=0.&&detail>.001){
        float seed=vBlade.z;
        float x=vBlade.x+.055*sin(4.3*t+seed)*sin(t*3.141593);
        float surface=vnoise(vec2(x*3.,t*11.)+seed*12.);
        float bite=.12*smoothstep(.6,.85,surface);
        float halfWidth=pow(max(0.,sin(3.141593*t)),.86)*(.94+.03*sin(t*57.+seed)-bite);
        if(abs(x)>mix(1.18,halfWidth,detail))discard;
        float rib=1.-smoothstep(.018,.068,abs(x));
        float fork=t*8.6-.94*abs(x)+.09*surface;
        float vein=1.-smoothstep(.02,.123,abs(fract(fork)-.5));
        diffuseColor.rgb*=1.+detail*(.28*rib+.12*vein+.17*(surface-.5)-.14*x*x);
      }
      vec3 wLeaf=diffuseColor.rgb*vec3(.31,.36,.21);`,
      ao: `reflectedLight.indirectSpecular*=.15;
        reflectedLight.directSpecular*=.18;`,
    },
    'tevenGrowth',
  )
  const V = (x, y, z) => new THREE.Vector3(x, y, z)
  const up = V(0, 1, 0)
  for (const { x, z, h, w = 1, k, flush } of plan.trees) {
    if (!flush) continue
    // The forest stores the selected form alongside the rotation of
    // each trunk. The survey adds its own ridge trees before the plan.
    const [, soil, , , turn, , , layer] = trees.list.findLast((t) => t[0] === x && t[2] === z)
    const r = dice(Math.round(x * 177 + z * 713))
    const clusters = []
    const { v, I, finish } = growthSheet()
    const pale = flush === 'lime',
      flower = flush === 'flower'
    const fresh = new THREE.Color(pale ? '#87a346' : flower ? '#729148' : '#63803c')
    const old = new THREE.Color(pale ? '#537038' : flower ? '#4e6735' : '#334d2c')
    const wood = new THREE.Color('#6f693b')
    const scale = h / HABIT[k].tall
    const width = V(scale * w, scale, scale * w)
    const template = grow(k, 1 + (layer % 2), 1)
    const { position, aux } = template.attributes
    const light = flower ? 0.48 : 0.28
    const density = flower ? 0.75 : pale ? 0.8 : 0.53
    const lower = h * (flower ? 0.363 : 0.246)
    // Each broadleaf sprig in the light mesh starts with a pair of
    // vertices either side of its stem. The same node survives at all
    // distances, including the macro view among the flowers.
    const point = (i) => V().fromBufferAttribute(position, i).multiply(width).applyAxisAngle(up, turn)
    for (let j = 0; j < position.count; j++) {
      if (aux.getZ(j) !== 1) continue
      const a = j
      j += 3
      const exposure = aux.getY(a)
      if (exposure < light || r() > density) continue
      const root = point(a).lerp(point(a + 1), 0.5)
      const top = point(a + 2).lerp(point(a + 3), 0.5)
      if (root.y < lower) continue
      // All the shoots on a terminal branch share its phase. They flush
      // together, with the most new growth on the upper and outer tips.
      const branch = aux.getW(a)
      const radius = Math.hypot(root.x, root.z) / (h * w)
      if (pale) {
        const edge = Math.max(root.y / h, 2.33 * radius)
        if (branch > 0.27 + 0.62 * THREE.MathUtils.smoothstep(edge, 0.5, 0.87)) continue
      }
      // The parent spray extends 1.7% past the petiole in broadleaf().
      root.lerp(top, 0.017)
      const tip = root.clone().lerp(top, flower ? 0.23 + r() * 0.31 : 0.39 + r() * 0.43)
      tip.y += 0.12
      if (flower) {
        const lateral = THREE.MathUtils.smoothstep(radius, 0.4, 0.78)
        if (branch > 0.66 + 0.25 * lateral || tip.y < h * (0.53 + 0.25 * branch - 0.27 * lateral)) continue
      }
      const dir = tip.clone().sub(root).normalize()
      const side = dir.clone().cross(up).normalize()
      // Cross two tapered strips so the twig still reads edge-on.
      for (const axis of [side, dir.clone().cross(side)]) {
        const n = dir.clone().cross(axis)
        const p = v(root.clone().addScaledVector(axis, -0.005), n, wood)
        const q = v(tip.clone().addScaledVector(axis, -0.002), n, wood)
        const u = v(root.clone().addScaledVector(axis, 0.005), n, wood)
        const end = v(tip.clone().addScaledVector(axis, 0.002), n, wood)
        I.push(p, q, u, u, q, end)
      }
      if (flower) {
        clusters.push(
          new THREE.Matrix4()
            .makeRotationFromEuler(new THREE.Euler((r() - 0.5) * 0.76, r() * 6.28, (r() - 0.5) * 0.63, 'YXZ'))
            .scale(V().setScalar(1.05 + r() * 0.44))
            .setPosition(tip),
        )
        continue
      }
      const phase = r() * 6.28,
        colour = old.clone().lerp(fresh, r() * 0.32 + 0.49 * exposure + 0.15 * branch)
      for (let i = 0; i < 8; i++) {
        const u = (i + 1) / 8,
          base = root.clone().lerp(tip, u)
        const out = side
          .clone()
          .applyAxisAngle(dir, phase + i * 2.4)
          .addScaledVector(dir, 0.55 + 0.56 * u)
          .normalize()
        const size = (0.147 + 0.076 * r()) * (pale ? 0.94 : 1.3)
        const across = out
          .clone()
          .cross(up)
          .normalize()
          .applyAxisAngle(out, (r() - 0.5) * 1.26)
        const face = across.clone().cross(out).normalize()
        const tone = colour
          .clone()
          .multiplyScalar((0.7 + 0.3 * u) * (0.48 + (0.56 * root.y) / h) * (0.84 + 0.31 * r()))
        // Arch the young blade along its length, with the two margins
        // facing away from the midrib. Older leaves curl further down.
        const blade = (t, w) => {
          const curl = 0.44 * t - (pale ? 0.57 : 0.64) * t * t
          const p = base
            .clone()
            .addScaledVector(out, t * size)
            .addScaledVector(across, w * size)
            .addScaledVector(face, curl * size)
          const n = face
            .clone()
            .addScaledVector(across, w * 1.61)
            .addScaledVector(out, t - 0.33)
            .normalize()
          return v(p, n, tone, w / 0.232, t, phase + i * 3.39)
        }
        const low = blade(0, 0),
          left = blade(0.208, -0.223),
          right = blade(0.195, 0.219)
        const tipL = blade(0.76, -0.234),
          tipR = blade(0.78, 0.23),
          end = blade(1, 0)
        I.push(low, right, left, left, right, tipL, tipL, right, tipR, tipL, tipR, end)
      }
    }
    template.dispose()
    // The parent crowns already cast shadows in every cascade.
    const mesh = new THREE.Mesh(finish(), material)
    mesh.position.set(x, soil, z)
    mesh.receiveShadow = true
    trees.group.add(mesh)
    if (flower) mesh.add(flowerHeads(clusters, material, r))
  }
}

export function woodland({ geo, trees, ground, plan }) {
  const { height, dist } = ground
  if (trees.group) summerGrowth(trees, plan)
  const r = dice(7705)
  const used = trees.list.filter(([x, , z, h]) => h > 4 && Math.max(Math.abs(x), Math.abs(z)) < 340)
  const cams = Object.values(tracks)
    .flat()
    .map(([x, y, z]) => [x, y, z])
  function plant(x, z, h, spread, k, space) {
    const pad = h < 5 ? 0.55 : h > 13 ? 3.68 : 2.27
    if (
      Math.min(dist.fairway(x, z), dist.green(x, z), dist.bunker(x, z), dist.road(x, z)) < pad ||
      dist.tee(x, z) < Math.max(pad, 1.8) ||
      dist.bed(x, z) < pad ||
      dist.path(x, z) < Math.min(2.28, pad) ||
      dist.water(x, z) < 0.28
    )
      return
    if (plan.pads.some((p) => inside(p.l, x, z))) return
    if (
      used.some(
        ([a, , b, s]) =>
          Math.abs(x - a) < space && (x - a) ** 2 + (z - b) ** 2 < (s > 4 ? space : space * 0.54) ** 2,
      )
    )
      return
    // Don't plant a wall of foliage in the path of a flyover.
    const w = h * spread * (k === 'gum' ? 0.32 : 0.58)
    const crown = height(x, z) + h + 1
    if (cams.some(([a, y, b]) => y < crown && (x - a) ** 2 + (z - b) ** 2 < (w + 4) ** 2)) return
    trees.add(k, x, z, h, spread, r())
    used.push([x, 0, z, h])
  }

  // The waterway passes through the mapped course polygon. Recover the
  // actual canopy peaks along it that the general lawn mask has removed.
  const { data, scale } = geo.parts.trees
  for (let i = 0; i < data.length; i += 4) {
    const x = data[i] * scale,
      z = data[i + 1] * scale,
      h = data[i + 2] * scale
    if (h < 2.5 || Math.max(Math.abs(x), Math.abs(z)) > 285 || !plan.lawn(x, z)) continue
    if (!((z < -122 && x > -94) || (x > 147 && z < 60))) continue
    plant(x, z, h, 1, h < 4.5 ? 'bush' : r() < 0.67 ? 'camphor' : 'rain', 0.58 * h)
  }
  const stand = (points, width, tall, spacing = 4.1) => {
    const path = pace(points, spacing)
    for (const { x, z, dx, dz } of path) {
      for (let j = 0; j < 3; j++) {
        const side = (r() - 0.5) * width,
          along = spacing * (r() - 0.5)
        const u = x - dz * side + along * dx,
          v = z + dx * side + along * dz
        const patch = vnoise(u * 0.047, v * 0.047 + 33)
        if (r() > patch + 0.41) continue
        const h =
          j > 0 ? (1.4 + r() * 4.25) * Math.min(1, tall / 6) : tall * (0.42 + 0.55 * r() + 0.39 * patch)
        const kind =
          h < 3 ? 'shrub' : h < 6 ? 'bush' : h > 16 && r() < 0.23 ? 'gum' : r() < 0.53 ? 'camphor' : 'rain'
        plant(u, v, h, 0.83 + r() * 0.5, kind, h < 6 ? 1.15 : 0.31 * h)
      }
    }
  }
  // Maguires Creek curves around the back of the fifth and then follows
  // the left of six and seven. The far bank is noticeably more wooded.
  stand(
    [
      [-155, -209],
      [-123, -254],
      [-90, -285],
      [-54, -266],
      [-21, -229],
      [31, -201],
      [67, -165],
      [123, -156],
      [156, -125],
      [187, -25],
      [212, 11],
      [244, 42],
    ],
    19,
    20,
    3.9,
  )
  stand(
    [
      [-50, -238],
      [-23, -211],
      [17, -186],
      [53, -151],
    ],
    11,
    12,
    3.83,
  )
  stand(
    [
      [137, -122],
      [159, -58],
      [176, -14],
      [205, 23],
    ],
    12,
    13,
    4.5,
  )
  // Sheltered fringe west of 1 and the two belts bordering 2 and 3.
  stand(
    [
      [-255, 210],
      [-242, 161],
      [-209, 138],
      [-168, 105],
      [-153, 95],
    ],
    24,
    17,
  )
  stand(
    [
      [-246, 183],
      [-226, 138],
      [-183, 114],
    ],
    18,
    12,
  )
  stand(
    [
      [-228, 239],
      [-198, 240],
      [-151, 230],
      [-107, 215],
      [-68, 199],
      [-23, 190],
      [28, 173],
      [78, 168],
      [106, 164],
    ],
    20,
    18,
    3.86,
  )
  // The near side of the bend is clear fence behind the third flag.
  stand(
    [
      [131, 135],
      [145, 137],
      [180, 148],
      [216, 148],
    ],
    10,
    14,
  )
  stand(
    [
      [109, 144],
      [112, 157],
      [109, 167],
    ],
    13,
    11,
    2.87,
  )
  // On the road side of five and along the uphill side of the ninth.
  stand(
    [
      [-142, -184],
      [-122, -166],
      [-93, -146],
      [-47, -99],
    ],
    12,
    12,
    4.43,
  )
  stand(
    [
      [-146, -188],
      [-166, -222],
      [-180, -248],
    ],
    25,
    14,
  )
  stand(
    [
      [-143, 13],
      [-97, -16],
      [-77, -22],
      [-36, 1],
      [-22, 17],
    ],
    14,
    16,
  )
  stand(
    [
      [-82, -2],
      [-45, 0.5],
      [-24, 9],
      [-5, 12],
    ],
    5.8,
    10,
  )
  // Through the ninth tee's gap the open gum crowns on the left are
  // silhouetted against the sky, with a denser canopy on the right.
  // Leave the retaining-wall garden in front of these trees open.
  for (const [u, v, h, w, k] of [
    [-22, -46, 18.5, 1.06, 'gum'],
    [-15, -44, 19.6, 1.1, 'gum'],
    [-7, -46.5, 20.6, 1.32, 'gum'],
    [-3, -41, 2.4, 1.09, 'bush'],
    [11, -49, 19.8, 1.04, 'rain'],
    [14, -43, 21.7, 1.13, 'camphor'],
    [24, -41, 20.3, 1.13, 'rain'],
    [34, -44, 20.8, 1.44, 'gum'],
  ]) {
    const [x, z] = site(u, v)
    trees.add(k, x, z, h, w, r())
    used.push([x, 0, z, h])
  }
  stand([site(-24, -43), site(-13, -40)], 10, 9.6, 2.93)
  stand([site(-13, -40), site(8, -42)], 6.8, 2.74, 2.43)
  stand([site(8, -42), site(24, -42)], 10, 9.6, 2.93)

  // The two tee views and terrace give complementary views of the
  // same trees. Use those sightlines to recover the height and spread
  // of the prominent crowns. Smaller stems are filled in separately.
  const grove = (points) => {
    for (const [x, z, h, w, k, seed] of points) {
      // Stable forms when a neighbouring stand is regenerated.
      trees.add(k, x, z, h, w, seed ?? (x * 0.137 + z * 0.071 + 99) % 1)
      used.push([x, 0, z, h])
    }
  }
  // Below the first tee, looking across the second fairway. The pale
  // trunks project above a thicket right down to the water.
  grove([
    [-64.7, 114.1, 13.7, 1.02, 'rain'],
    [-70.5, 109.7, 13.5, 0.91, 'camphor'],
    [-83.4, 108.8, 13.5, 1.16, 'rain'],
    [-60.8, 102.7, 9.8, 0.97, 'camphor'],
    [-73.2, 99.8, 9.9, 1.17, 'camphor'],
    [-80.6, 92.4, 9.9, 1.08, 'rain'],
    [-87.6, 87.8, 12.6, 1.09, 'camphor'],
    [-56.5, 111.3, 11.4, 0.89, 'rain'],
    [-51.15, 115.15, 14.8, 0.84, 'rain'],
    [-105.7, 113.6, 20.3, 0.93, 'gum'],
    [-101.3, 110.4, 18.4, 1.05, 'gum'],
    [-111.7, 112.6, 13.2, 1.24, 'rain'],
  ])
  // Eltham Road entrance. The drive faces the ninth, with the dense
  // side of the belt uphill and low planting along its paved edge.
  grove([
    // A reddish, wide crown just above the road in the ninth tee views.
    [-104.4, 3.6, 15.1, 0.91, 'poinciana'],
    [-84, 23.5, 12.8, 1.16, 'rain'],
    [-76.3, 21, 13.5, 1.11, 'camphor'],
    [-66.8, 22.1, 12.1, 1.1, 'rain'],
    [-59.4, 20.4, 13.7, 1.03, 'camphor'],
    [-48.5, 20.8, 15.1, 1.17, 'camphor'],
    [-38, 20.5, 13.9, 1.21, 'rain'],
    [-30.4, 19, 13.6, 1.05, 'camphor'],
    [-24.5, 14.4, 21, 0.61, 'rain'],
    [-18, 15.8, 11.2, 1.08, 'camphor'],
    [-10.6, 15.1, 13.2, 1.15, 'camphor'],
    [-0.8, 12.6, 9.3, 1.08, 'rain'],
    [3, 8.3, 11.8, 1.13, 'date'],
    [6, 7, 9.2, 0.96, 'rain'],
    [13.8, 3.2, 13.1, 0.88, 'camphor'],
    // Along the two fences from the front gate to the road crossing.
    [46.1, 22.2, 7.3, 1.17, 'date'],
    [77.6, 67.3, 5.31, 1.09, 'fan'],
    [81.6, 72, 4.88, 1.15, 'fan'],
    [85.9, 77.1, 5.78, 1.03, 'fan'],
    [88.3, 51.3, 4.04, 1.93, 'rain'],
    [98.8, 61.9, 5.11, 1.69, 'camphor'],
  ])
  // Across three the taller trees sit well behind the low fence line.
  // The deck view gives a skyline. The morning shadow on the bridge
  // constrains how close to the fairway its sources could have stood.
  grove([
    [39.1, 188.8, 31.8, 1.02, 'camphor'],
    [46, 200, 31.7, 1.15, 'rain'],
    [58, 212, 34.5, 1.06, 'camphor'],
    [74, 214, 35.8, 1.12, 'rain'],
    [88, 224, 36.0, 1.13, 'camphor'],
    [106, 214, 36.8, 1.16, 'rain'],
    [119, 227, 36.5, 1.09, 'camphor'],
    [131, 219, 35.8, 1.22, 'rain'],
    [151, 209, 34.4, 1.06, 'camphor'],
    [161, 191, 31.7, 1.16, 'camphor'],
    [172, 199, 31.8, 1.12, 'rain'],
    [149, 178, 25.2, 0.95, 'rain'],
    [135, 165, 14.2, 1.1, 'camphor'],
    [170, 152, 22.3, 1.16, 'camphor'],
    [126, 141, 12.6, 0.95, 'rain'],
  ])
  // Tall, open crowns break the low undulating line of the east ridge.
  // Heights here are estimated from the angular extent above the
  // surrounding canopy. The ridge is hundreds of metres from the tees.
  grove([
    [377, -112, 30.2, 1.24, 'rain'],
    [389, -76, 39.8, 1.29, 'gum'],
    [382, -59, 40.1, 1.33, 'gum', 0.225],
    [405, -39, 31.4, 1.06, 'rain'],
    [393, -18, 40.9, 1.28, 'gum'],
    [400, -6, 35.3, 0.95, 'rain'],
    [380, -4, 34.9, 1.03, 'camphor'],
    [376, 9, 32, 1.18, 'rain'],
    [393, 27, 29.6, 1.13, 'camphor'],
    [387, 39, 32.2, 1.22, 'gum'],
    [366, 41, 31.6, 1.13, 'rain'],
    [384, 58, 29.4, 1.14, 'camphor'],
    [392, 74, 28.6, 1.1, 'rain'],
    [365, 86, 35.1, 1.17, 'gum'],
    // Continue the line through the bend on Maguires Creek.
    [235.3, 54.4, 23.6, 1.1, 'camphor'],
    [219.6, 26.8, 29.7, 1.01, 'fig'],
  ])
  // Behind the seventh, the forest follows the grade down to the
  // creek. Projecting the slope from the terrace shows several broad
  // intermediate crowns between the low scrub and the upper ridge.
  grove([
    [214.8, -51.2, 34.8, 1.05, 'rain'],
    [243.7, -47.3, 29.4, 1.21, 'gum'],
    [324.4, -46.1, 29.2, 1.07, 'camphor'],
    [353.7, -16.7, 29.9, 1.18, 'rain'],
    [290.5, 17.7, 36.7, 1.18, 'rain'],
    [287.9, 46.3, 36, 1.16, 'camphor'],
    [332.5, 88.9, 31.7, 1.19, 'rain'],
    [332.6, 119.2, 31.2, 1.17, 'gum'],
    [199.25, -82.75, 29.3, 1.08, 'camphor'],
    [207, -70, 26.4, 1.23, 'rain'],
    [198.75, -54.5, 26.5, 0.98, 'camphor'],
    [222.5, -41.75, 29.4, 1.04, 'rain'],
    [230.5, -30.75, 33.4, 1.03, 'camphor'],
    [243.5, -20.5, 29.5, 1.09, 'rain'],
    [250, -13.5, 33.2, 1.15, 'camphor'],
    [262.75, -0.75, 30.8, 1.22, 'gum'],
    [277, 9, 34.8, 0.92, 'rain'],
    [274.75, 18.25, 29.6, 1.14, 'camphor'],
    [279, 31, 34.5, 1.05, 'rain'],
    [279.75, 45.25, 31.4, 1.09, 'camphor'],
    [283.5, 57.75, 28.6, 1.13, 'rain'],
    [297, 73, 28.1, 1.05, 'camphor'],
    [292.75, 81.25, 34.7, 1.09, 'rain'],
    [287.75, 88.25, 28.4, 1.19, 'camphor'],
  ])
  // Beyond the first green. Layer the taller trees behind the belt so
  // the gap between one and two remains open at playing height.
  grove([
    [-244, 189, 29.8, 0.93, 'rain'],
    [-267, 207, 33.6, 1.02, 'camphor'],
    [-257, 225, 32.3, 1.16, 'rain'],
    [-265, 250, 34.8, 1.08, 'rain'],
    [-244, 252, 35.6, 0.99, 'camphor'],
    [-258, 201, 34.4, 1.28, 'gum'],
  ])
  stand(
    [
      [-98, 113],
      [-69, 114],
      [-55, 114],
      [-53, 116],
    ],
    4.5,
    6.8,
    2.27,
  )
  stand(
    [
      [-88, 88],
      [-75, 97],
      [-61, 106],
      [-54, 111],
    ],
    8.4,
    6.3,
    2.86,
  )
  stand(
    [
      [-89, 108],
      [-78, 102],
      [-66, 100],
    ],
    6.8,
    8.7,
    2.82,
  )
  stand(
    [
      [-76, 25],
      [-60, 24.5],
      [-40, 24.4],
      [-24, 23.6],
    ],
    3.2,
    6.3,
    1.77,
  )
  stand(
    [
      [-66, 15],
      [-42, 12],
      [-23, 16],
      [-8, 15],
      [5, 15],
    ],
    10.9,
    8.2,
    2.46,
  )
  stand(
    [
      [50, 30],
      [52, 33],
      [54, 35],
    ],
    2.4,
    2.2,
    1.63,
  )
  stand(
    [
      [60, 43],
      [62, 45],
      [66, 49],
    ],
    2.4,
    2.2,
    1.83,
  )
  stand(
    [
      [76, 65],
      [80, 70],
      [84, 75],
    ],
    3.5,
    3.6,
    1.83,
  )
  stand(
    [
      [38, 177],
      [74, 173],
      [94, 176],
      [107, 170],
      [111, 151],
    ],
    9.7,
    6.9,
    3.3,
  )
  // The drone sees the far fence through the two crowns by the burn
  // on two, then sees the same gap behind the third green. The pale
  // upright tree rises above a lower thicket across the road.
  grove([
    [149, 128, 16.1, 0.56, 'camphor', 0.47],
    [144, 122, 6.4, 1.13, 'rain'],
    [148, 126, 5.2, 1.29, 'bush'],
    [152, 129, 7.34, 1.31, 'fig'],
    [157, 133, 5.48, 1.16, 'camphor'],
  ])
  // The mapped bed on two includes the windbreak itself. The usual
  // infill avoids mulch, leaving the old gums marooned in the open.
  // Follow the rear margin between peaks seen from holes one and two.
  grove([
    [-193.2, 235.8, 12, 0.92, 'rain'],
    [-182.4, 233.6, 13.5, 1.07, 'fig'],
    [-171.7, 230.9, 15.8, 1.12, 'camphor'],
    [-159.4, 225.5, 11.5, 1.03, 'fig'],
    [-150.6, 225.4, 14.1, 1.09, 'rain'],
    [-141.7, 220.8, 12.6, 1.02, 'fig'],
    [-132.1, 218.4, 15.5, 1.18, 'rain'],
    [-122.1, 214.5, 14.2, 1.11, 'camphor'],
    [-114, 206.5, 15.8, 0.97, 'fig'],
    [-104.1, 207.7, 12.25, 1.13, 'rain'],
    [-96, 206.7, 28.2, 1.02, 'gum'],
    [-94.4, 203, 14.3, 1.13, 'camphor'],
    [-84.2, 202.9, 12.55, 1.06, 'fig'],
    [-75.2, 199.2, 11.35, 1.27, 'rain'],
    [-67.2, 197.6, 13.3, 1.15, 'camphor'],
    [-57.3, 194.6, 10.61, 1.13, 'fig'],
    [-3.9, 190.2, 16.6, 1.04, 'rain'],
    [77.2, 166.1, 10.2, 1.08, 'fig'],
  ])
}
