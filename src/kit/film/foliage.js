// Close-range botanical meshes. The same species at street-map distances
// use the cheaper silhouettes in trees.js. Dimensions here are metres.
import { branches, thatch, mapSprays } from './canopy.js'
import * as THREE from 'three'

const V = (x = 0, y = 0, z = 0) => new THREE.Vector3(x, y, z)
const C = (hex, s = 1) => new THREE.Color(hex).multiplyScalar(s)
const radial = (a, r = 1, y = 0) => V(Math.cos(a) * r, y, Math.sin(a) * r)
const golden = 2.399963,
  circle = Math.PI * 2

function panel(t, a, b, c, d) {
  t.v(...a)
  t.v(...b)
  t.v(...c)
  t.v(...a)
  t.v(...c)
  t.v(...d)
}

// Carry the cross-section along a bent stem. The start and end of each
// segment share a position and normal, even in a tight bend.
function stem(t, at, radius, colour, count, sides, flex = 0, ribs = 0) {
  let last
  const tangent = (k) =>
    at(k + 0.0001)
      .sub(at(k - 0.0001))
      .normalize()
  let prev = V(0.631, 0, 0.778)
  for (let j = 0; j <= count; j++) {
    const k = j / count,
      p = at(k),
      n = tangent(k),
      w = radius(k),
      ink = colour(k)
    const du = prev.addScaledVector(n, -n.dot(prev)).normalize(),
      dv = n.clone().cross(du)
    const row = []
    for (let i = 0; i < sides; i++) {
      const a = (i * circle) / sides
      const v = du.clone().multiplyScalar(Math.cos(a)).addScaledVector(dv, Math.sin(a))
      const b = ribs ? Math.cos(a * ribs) : 0
      const normal = v
        .clone()
        .addScaledVector(n, (radius(k - 0.001) - radius(k + 0.001)) / Math.max(0.0001, at(k + 0.001).distanceTo(at(k - 0.001))))
        .normalize()
      row.push([p.clone().addScaledVector(v, w * (1 + b * 0.068)), normal, C(ink, 1 + b * 0.258), flex * k])
    }
    if (last)
      for (let i = 0; i < sides; i++) {
        const a = (i + 1) % sides
        panel(t, last[i], last[a], row[a], row[i])
      }
    last = row
    prev = du
  }
}

// Shared curved, folded blades with a central rib and uneven margins.
function blade(t, at, width, side, colour, steps, fold = 0.23, flex = 1, split = false) {
  let prev
  const curl = (t.r() - 0.5) * 1.17
  for (let i = 0; i <= steps; i++) {
    const u = i / steps,
      middle = at(u),
      len = width(u)
    const dir = at(u + 0.001)
      .sub(at(u - 0.001))
      .normalize()
    const n = side.clone().cross(dir).normalize()
    const transverse = side.clone().applyAxisAngle(dir, curl * u)
    n.applyAxisAngle(dir, curl * u)
    const wind = flex * (0.14 + 0.86 * u)
    const row = [-1, 0, 1].map((h) => {
      const tear = split && h && u > 0.38 && t.r() < 0.084
      const pos = middle.clone().addScaledVector(transverse, h * len * (tear ? 0.22 : 1))
      if (h) pos.addScaledVector(n, (0.071 * Math.sin(38 * u + h) - fold) * len)
      const ink = C(colour, (h ? 0.83 + h * 0.069 : 1.24) * (0.54 + 0.44 * Math.sqrt(u) + 0.079 * t.r()))
      return [
        pos,
        n
          .clone()
          .addScaledVector(transverse, h * fold)
          .normalize(),
        ink,
        wind,
      ]
    })
    if (prev) for (const h of [0, 1]) panel(t, prev[h], prev[h + 1], row[h + 1], row[h])
    prev = row
  }
}

const palms = {
  // trunk, foliage, height, lean, base, crown size, frond length, breadth
  palm: ['#9d8b72', '#799247', 7, 1.1, 0.175, 23, 2.81, 0.215],
  coconut: ['#9b8a71', '#7a9342', 8.2, 2.1, 0.16, 26, 3.2, 0.19],
  date: ['#8b745a', '#788c69', 6.8, 0.15, 0.27, 40, 2.88, 0.145],
  bangalow: ['#b7b09e', '#65813e', 6, 0.4, 0.133, 18, 2.36, 0.192],
}

function palm(t, kind, distant = false) {
  const [bark, green, height, lean, r, count, len, width] = palms[kind]
  const a = t.r() * circle,
    date = kind === 'date'
  const at = (u) => radial(a, lean * u * u, height * u).add(radial(a + 1.4, Math.sin(u * 3.1) * 0.23))
  const base = (u) => r * (1 - 0.24 * u + 0.42 * Math.exp(-u * 23) + 0.28 * Math.exp(-31 * (1 - u)))
  const rings = date ? 48 : 39
  stem(
    t,
    (k) => at(k * 1.04 - 0.038),
    (k) => base(k) * (1 + 0.035 * Math.cos(k * rings * circle)),
    (k) => C(bark, 0.852 + 0.089 * Math.cos(k * 37) + 0.17 * Math.sin(k * rings * circle + 0.4)),
    distant ? 7 : rings * 3,
    distant ? 5 : 14
  )
  const o = at(1)
  if (date && !distant) {
    // Diamond-shaped scars at the bases of the old leaves.
    for (let j = 0; j < 38; j++)
      for (let i = 0; i < 10; i++) {
        const k = (j + 0.45) / 38,
          az = ((i + j * 0.5) * circle) / 10
        const p = at(k).add(radial(az, base(k) * 1.21))
        const face = [p, radial(az), C(bark, 1.21), 0]
        const point = (d, h, l) => [
          at(k + h).add(radial(az + d, base(k + h) * 1.056)),
          radial(az + d, 1, h * 13).normalize(),
          C(bark, l),
          0,
        ]
        const edge = [point(-0.309, 0, 0.73), point(0, -0.014, 0.46), point(0.309, 0, 0.93), point(0, 0.009, 0.67)]
        for (let n = 0; n < 4; n++) {
          t.v(...face)
          t.v(...edge[n])
          t.v(...edge[(n + 1) % 4])
        }
      }
  }
  for (let j = 0; j < count; j++) {
    const u = (j + t.r() * 0.67) / count,
      angle = j * golden + t.r() * 0.34
    const side = radial(angle + Math.PI / 2),
      L = len * (0.87 + t.r() * 0.26)
    const frond = (k) =>
      o
        .clone()
        .add(
          radial(
            angle,
            L * k * (0.99 - 0.143 * k - 0.36 * u ** 7),
            0.14 + (0.39 * u - 0.19) + L * (k * (1.76 * u - 0.17) - (1.01 - 0.11 * u) * k * k)
          )
        )
    const live = u > 0.102
    const ink = C(live ? green : '#9a844c', 0.66 + 0.44 * u + t.r() * 0.29)
    const blades = date ? 36 : 43
    if (distant) {
      // At a distance a pair of curved, drooping ribbons subtends the
      // same arc as the pinnate leaves. Match the high-detail seed so
      // neither the trunk nor any frond changes direction as we approach.
      let last
      for (let j = 0; j <= 6; j++) {
        const k = j / 6, c = frond(k)
        const reach = L * width * .72 * Math.pow(Math.sin(k * Math.PI), .63)
        const row = [-1,0,1].map(sign => {
          const pt = c.clone().addScaledVector(side, reach * sign)
          if (sign) pt.y -= reach * (.76 - .26*u)
          const n = radial(angle, 1.29*k - .659*u, 1).addScaledVector(side,sign*.38).normalize()
          return [pt, n, C(ink,(sign ? .91 : .76) + .19*k), k]
        })
        if (last) for (const i of [0,1]) panel(t, last[i],last[i+1],row[i+1],row[i])
        last = row
      }
      // Six samples per leaflet, two sides of each spine.
      for (let i = 0; i < blades * 12; i++) t.r()
      continue
    }
    stem(
      t,
      frond,
      (k) => (0.041 - 0.035 * k) * (date ? 0.89 : 1),
      (k) => C(k < 0.21 ? bark : ink, 1.32),
      9,
      4,
      0.88
    )
    for (const sign of [-1, 1])
      for (let i = 0; i < blades; i++) {
        const k = 0.098 + (0.89 * (i + t.r() * 0.57)) / blades
        const breadth = L * width * (0.88 + t.r() * 0.27) * Math.sin(Math.PI * (0.064 + 0.922 * k)) ** 0.633
        const lean = 0.055 + 0.104 * k + 0.029 * t.r()
        const reach = side.clone().multiplyScalar(sign * breadth)
        const bend = breadth * (0.449 + 0.61 * t.r() - 0.31 * u)
        const p = frond(k),
          tip = frond(k + lean)
            .add(reach)
            .add(V(0, -bend))
        const mid = frond(k + lean * 0.46)
          .addScaledVector(reach, 0.57)
          .add(V(0, breadth * 0.041 - bend * 0.22))
        const rib = radial(angle, 0.5, 0.798 * u - 0.37 - k)
          .normalize()
          .multiplyScalar(L * (0.0059 + 0.0033 * t.r()))
        const n = radial(angle, 1.29 * k - 0.659 * u, 1)
          .addScaledVector(side, sign * 0.34)
          .normalize()
        const c = C(ink, 0.74 + t.r() * 0.46)
        const l = [mid.clone().sub(rib), n, c, k + 0.064],
          h = [mid.clone().add(rib), n, c, k + 0.064]
        panel(t, [p, n, C(c, 0.55), k * 0.88], [frond(k + 0.013), n, C(c, 0.69), k * 0.88], h, l)
        t.v(...l)
        t.v(...h)
        t.v(tip, n, C(c, 1.21), k + 0.29)
      }
  }
}

function strelitzia(t) {
  for (let i = 0; i < 14; i++) {
    const k = (i + t.r()) / 14,
      a = golden * i + t.r() * 0.46
    const h = 0.254 + k * 1.283,
      reach = 0.582 - 0.413 * k
    const p = radial(a, reach, h)
    const stalk = (u) => radial(a, 0.055 + (reach - 0.055) * u * u, h * u)
    stem(
      t,
      stalk,
      (u) => 0.022 - u * 0.011,
      (u) => C('#799855', 0.56 + u * 0.58),
      6,
      5,
      0.14
    )
    const len = 0.59 + t.r() * 0.22
    const at = (u) => p.clone().add(radial(a, u * len * (0.96 - 0.44 * k), len * u * (0.76 + k * 0.95 - u * 0.829)))
    const ink = C(['#426a41', '#64864a', '#699254', '#55783e'][i % 4], 0.78 + t.r() * 0.52)
    blade(t, at, (u) => len * (0.125 + 0.063 * t.r()) * Math.sin(Math.PI * u) ** 0.657, radial(a + Math.PI / 2), ink, 19, 0.28, 0.46, true)
    stem(
      t,
      at,
      (u) => 0.009 - 0.008 * u,
      () => C('#a3b968'),
      10,
      3,
      0.46
    )
  }
}

function dragon(t) {
  const base = (u) => V(0.061 * Math.sin(u * 3.48), -0.21 + 1.82 * u, 0.034 * u)
  stem(
    t,
    base,
    (u) => 0.195 - 0.076 * u + 0.042 * Math.exp(-u * 9),
    () => C('#85755f'),
    11,
    10
  )
  for (let i = 0; i < 6; i++) {
    const a = i * 1.05 + t.r() * 0.39,
      h = 1.06 + t.r() * 0.718,
      bend = 0.455 + t.r() * 0.43
    const branch = (u) => base(0.93).add(radial(a, bend * Math.sin(1.5 * u), h * u))
    stem(
      t,
      branch,
      (u) => 0.117 - 0.064 * u,
      () => C('#a39279'),
      9,
      8
    )
    for (let j = 0; j < 73; j++) {
      const k = j / 73,
        p = branch(0.89 + 0.11 * k),
        f = golden * j,
        length = 0.52 + t.r() * 0.34
      const at = (u) => p.clone().add(radial(f, u * length * (1 - k * 0.81), length * u * (0.53 + k * 1.25 - 0.95 * u)))
      blade(
        t,
        at,
        (u) => (0.014 + 0.018 * Math.sin(u * 3.14)) * (1 - u * u),
        radial(f + 1.57),
        C(k < 0.085 ? '#988459' : '#809755', 0.66 + t.r() * 0.68),
        7,
        0.32
      )
    }
  }
}

function rosette(t, kind) {
  const agave = kind === 'agave',
    n = agave ? 32 : 23
  for (let i = 0; i < n; i++) {
    const k = (i + t.r()) / n,
      a = i * golden,
      len = 0.63 + t.r() * 0.27
    const fall = agave ? 0.35 : 0.96
    const at = (u) => radial(a, (1 - k ** 2 * 0.91) * u * len, 0.035 + len * u * (fall + 0.081 + k * 0.99 - fall * u))
    const colour = agave ? C('#849e93', 0.71 + k * 0.42) : C('#6a9048', 0.6 + t.r() * 0.59)
    const width = (u) => (agave ? 0.095 * (0.55 + Math.sin(Math.PI * u * 0.85)) * (1 - u ** 1.88) : 0.093 * Math.sin(u * Math.PI) ** 0.715)
    blade(t, at, width, radial(a + 1.57), colour, 10, agave ? -0.39 : 0.28, agave ? 0.17 : 0.92, !agave)
  }
}

function saguaro(t) {
  const green = (k) => C('#698152', 0.764 + 0.294 * k)
  const spine = (at, r, arms) => {
    stem(t, at, (k) => r * (1 - 0.064 * k + 0.074 * Math.sin(k * 3.14)), green, arms ? 12 : 7, 26, 0, 13)
    // Rounded crown.
    stem(
      t,
      (k) => at(1).add(V(0, k * r * 0.916)),
      (k) => r * 0.936 * Math.sqrt(Math.max(0.0, 1 - k * k)),
      () => green(0.95),
      6,
      26,
      0,
      13
    )
  }
  const h = 4.51 + t.r() * 1.35
  spine((k) => V(k * 0.073, h * k - 0.14, 0.0), 0.282, false)
  const n = 1 + Math.floor(t.r() * 4)
  for (let i = 0; i < n; i++) {
    const a = i * golden,
      y = 1.79 + i * 0.51,
      r = 0.53 + t.r() * 0.286,
      arm = 1.19 + t.r() * 1.74
    spine((k) => radial(a, r * (1 - (1 - k) ** 4), y + arm * k * k), 0.153 + t.r() * 0.046, true)
  }
}

function grow(t, kind) {
  if (palms[kind]) palm(t, kind)
  else if (kind === 'bird' || kind === 'pot') strelitzia(t)
  else if (kind === 'dragon') dragon(t)
  else if (kind === 'agave' || kind === 'fern') rosette(t, kind)
  else if (kind === 'saguaro') saguaro(t)
  else if (kind === 'prickly') prickly(t)
  else return false
  return true
}

// Surface grain stays attached to the trunk under instancing and wind.
function surface(sh) {
  sh.vertexShader =
    'varying vec3 plantPoint;\n' + sh.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nplantPoint = position;')
  sh.fragmentShader =
    'varying vec3 plantPoint;\n' +
    sh.fragmentShader.replace('#include <map_fragment>', /* glsl */ `
      #ifdef USE_MAP
        vec4 spray=texture2D(map,vMapUv);
        diffuseColor.rgb*=spray.rgb/max(.001,spray.a);
        diffuseColor.a*=spray.a;
      #endif
    `).replace('#include <alphatest_fragment>', /* glsl */ `
      #ifdef ALPHA_TO_COVERAGE
        // Filtered alpha estimates the visible area of a spray. Preserve
        // intermediate values instead of toggling entire groups of leaves.
        float a=diffuseColor.a;
        diffuseColor.a=clamp(a*1.21-.012,.0,1.);
        if(diffuseColor.a<.055) discard;
      #else
        #include <alphatest_fragment>
      #endif
    `).replace(
      '#include <color_fragment>',
      /* glsl */ `
    #include <color_fragment>
    float stemMask=step(diffuseColor.g,diffuseColor.r);
    float grainSize=length(fwidth(plantPoint));
    float closeGrain = 1. - smoothstep(.014, .046, grainSize);
    vec3 along=plantPoint*vec3(36.,5.,37.);
    float grainA=.5;
    if(closeGrain>0.) grainA=mix(.5,grain(along)*.63+grain(along*2.63)*.37,closeGrain);
    float bark=.79+.52*(grainA-.32)+.21*grain(plantPoint*9.);
    bark-=.19*smoothstep(.68,.99,sin(plantPoint.y*79.+grainA*4.));
    vec3 blade=diffuseColor.rgb*vec3(.896,.95,.986)*(.87+.26*grainA);
    diffuseColor.rgb=mix(blade,diffuseColor.rgb*bark,stemMask);
    diffuseColor.rgb=mix(diffuseColor.rgb,vColor.rgb*.93,smoothstep(.027,.19,grainSize));
    #ifdef USE_MAP
      // Small, irregular pools of light inside the crown survive when
      // individual sprays are reduced to their average coverage.
      float canopy = grain(plantPoint*vec3(4.6,5.9,3.8));
      float leaf = grain(plantPoint*13.);
      diffuseColor.rgb *= 1. + (1.-stemMask) * (
        (canopy-.5)*.51*(1.-smoothstep(.16,.39,grainSize)) +
        (leaf-.5)*.47*(1.-smoothstep(.026,.12,grainSize)));
    #endif
  `
    )
}

function distant(t, kind) {
  if (!palms[kind]) return false
  palm(t,kind,true)
  return true
}

export const foliage = { grow, distant, thatch, surface, branches, mapSprays }

// Opuntia branches from the rim of a pad. Ellipsoids have much less
// thickness than width, with fruit, raised areoles and new growth at the tips.
function prickly(t) {
  function pad(base, angle, tilt, h, w, depth, col, fruit = false) {
    const along = radial(angle, Math.sin(tilt), Math.cos(tilt))
    const side = radial(angle, Math.cos(tilt), -Math.sin(tilt))
    const normal = side.clone().cross(along)
    const point = (x, y, z) =>
      base
        .clone()
        .addScaledVector(along, (1 + y) * h)
        .addScaledVector(side, x * w * (1 + y * 0.12))
        .addScaledVector(normal, z * depth)
    const n = fruit ? 7 : 14,
      m = fruit ? 5 : 9
    let last
    for (let j = 0; j <= m; j++) {
      const b = (j / m - 0.5) * Math.PI,
        y = Math.sin(b),
        c = Math.cos(b),
        row = []
      const tint = C(col, 0.87 + 0.2 * y)
      for (let i = 0; i < n; i++) {
        const a = (i * circle) / n,
          x = c * Math.sin(a),
          z = c * Math.cos(a)
        const N = normal
          .clone()
          .multiplyScalar(z / depth)
          .addScaledVector(side, x / w)
          .addScaledVector(along, y / h)
          .normalize()
        row.push([point(x, y, z), N, tint, 0])
      }
      if (last) for (let i = 0; i < n; i++) panel(t, last[i], last[(i + 1) % n], row[(i + 1) % n], row[i])
      last = row
    }
    if (fruit) return
    for (let j = 0; j < 18; j++) {
      const a = j * golden,
        r = Math.sqrt((j + 0.2) / 18) * 0.97
      const x = r * Math.sin(a),
        y = r * Math.cos(a),
        z = Math.sqrt(1 - r * r)
      for (const s of [-1, 1]) {
        const start = point(x, y, z * s * 0.921)
        const tip = point(x * 1.023, y * 1.022, z * s * 1.154)
        t.limb(start, tip, 0.006, 0.0017, '#d7c395', 3)
      }
    }
    if (t.r() < 0.43) {
      const edge = t.r() * 0.8 - 0.4
      pad(point(edge, Math.sqrt(1 - edge * edge) * 0.94, 0), angle, tilt + edge, 0.04, 0.023, 0.022, '#973540', true)
    }
    return point(0, 0.845, 0)
  }
  for (let i = 0; i < 7; i++) {
    const a = i * golden,
      h = 0.184 + 0.076 * t.r(),
      lean = 0.13 + i * 0.141
    let end = pad(radial(a, 0.048, -0.071), a, lean, h, 0.153, 0.054, '#576d41')
    end = pad(end, a + t.r() * 0.6, lean * 0.83 - 0.132, h, 0.146, 0.042, '#6b8557')
    if (i < 5) pad(end, a - t.r() * 0.931, t.r() - 0.2, h * 0.836, 0.112, 0.033, '#87995e')
  }
}
