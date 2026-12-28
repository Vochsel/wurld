// Grows a plant from a few habits: how it branches, how its leaves gather, how it holds itself.
// One geometry per plant. aux carries flex, sky access, tissue type and phase.
// Tissue codes are 0 wood, 1 spray, 1.75 pinna and 2+ flower parts.
import * as THREE from 'three'
import { dice, clamp, lerp } from '../shared.js'
import { broadleaf } from './broadleaf.js'
import { SPRAY, cellUV } from './leaves.js'

const V = (x = 0, y = 0, z = 0) => new THREE.Vector3(x, y, z),
  UP = V(0, 1, 0),
  GOLD = 2.399963
// tall: the height it's modelled at. wide: crown width against height. base: where the crown starts. clumps, spray, size, count: the leaves.
export const HABIT = {
  camphor: {
    tall: 15,
    wide: 1.02,
    base: 0.2,
    clumps: 34,
    puff: 0.2,
    spray: 'broad',
    size: 1.13,
    trunk: 0.44,
    bark: ['#4b4034', '#6e6150'],
    tint: ['#718f55', '#a4b96c'],
    dome: 0.62,
  },
  rain: {
    tall: 19,
    wide: 0.87,
    base: 0.265,
    clumps: 30,
    puff: 0.165,
    spray: 'glossy',
    size: 1.24,
    trunk: 0.49,
    bark: ['#5b5348', '#847a68'],
    tint: ['#61805b', '#92a669'],
    dome: 0.5,
    // The open-grown form splits close to the ground. Leaves gather
    // in smaller sprays with space to see between the main boughs.
    spreading: { fork: 0.223, base: 0.159, size: 0.731, puff: 0.132 },
  },
  fig: {
    tall: 19,
    wide: 1.5,
    base: 0.13,
    clumps: 58,
    puff: 0.2,
    spray: 'glossy',
    size: 1.54,
    trunk: 0.95,
    bark: ['#5a5148', '#7f7466'],
    tint: ['#536f48', '#7f925c'],
    dome: 0.72,
    buttress: 1,
  },
  gum: {
    tall: 22,
    wide: 0.65,
    base: 0.41,
    clumps: 21,
    puff: 0.115,
    spray: 'gum',
    size: 1.53,
    trunk: 0.33,
    bark: ['#b9ad9a', '#e0d8c8'],
    tint: ['#6a8669', '#94a77c'],
    dome: 0.35,
    open: 1,
  },
  poinciana: {
    tall: 8.9,
    wide: 1.65,
    base: 0.24,
    clumps: 52,
    puff: 0.142,
    spray: 'fine',
    size: 1.14,
    trunk: 0.253,
    bark: ['#807060', '#ab9b86'],
    tint: ['#788950', '#c7c85f'],
    dome: 0.78,
    flat: 0.76,
  },
  shrub: {
    tall: 2.3,
    wide: 0.72,
    base: 0.05,
    clumps: 9,
    puff: 0.25,
    spray: 'glossy',
    size: 0.48,
    trunk: 0.035,
    bark: ['#4b4034', '#6e6150'],
    tint: ['#547747', '#96a35a'],
    dome: 0.6,
  },
  bush: {
    tall: 4,
    wide: 1.3,
    base: 0.0,
    clumps: 14,
    puff: 0.24,
    spray: 'broad',
    size: 0.81,
    trunk: 0.05,
    bark: ['#4b4034', '#5e5140'],
    tint: ['#647b4c', '#93aa62'],
    dome: 0.8,
  },
  bangalow: {
    tall: 13,
    palm: 'arch',
    fronds: 15,
    trunk: 0.13,
    bark: ['#8a8272', '#aaa18d'],
    tint: ['#5f8038', '#83a048'],
  },
  date: {
    tall: 7,
    palm: 'date',
    fronds: 41,
    trunk: 0.285,
    bark: ['#644829', '#795839'],
    tint: ['#6c8c36', '#a4b84f'],
  },
  fan: {
    tall: 7,
    palm: 'fan',
    fronds: 42,
    trunk: 0.17,
    bark: ['#4d3a28', '#77583a'],
    tint: ['#6f8a40', '#93a650'],
  },
}
export const KINDS = Object.keys(HABIT)

function sheet() {
  const P = [],
    N = [],
    T = [],
    A = [],
    K = [],
    I = []
  return {
    v(p, n, u, v, a, k) {
      P.push(p.x, p.y, p.z)
      N.push(n.x, n.y, n.z)
      T.push(u, v)
      A.push(...a)
      K.push(k.r, k.g, k.b)
      return P.length / 3 - 1
    },
    tri: (...i) => I.push(...i),
    done() {
      const g = new THREE.BufferGeometry()
      g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3))
      g.setAttribute('normal', new THREE.Float32BufferAttribute(N, 3))
      g.setAttribute('uv', new THREE.Float32BufferAttribute(T, 2))
      g.setAttribute('aux', new THREE.Float32BufferAttribute(A, 4))
      g.setAttribute('tint', new THREE.Float32BufferAttribute(K, 3))
      g.setIndex(I)
      return g
    },
  }
}
function limb(
  s,
  pts,
  r0,
  r1,
  sides,
  col,
  sway,
  H,
  { buttress = 0, beat = 0, fork = false, column = false } = {},
) {
  let last = null,
    side = V(1, 0, 0.01),
    run = 0
  const L = pts.length - 1
  const start = pts[0]
  const phase = start.x * 3.1 + start.z * 4.78 + start.y * 0.637
  const big = clamp((r0 - 0.063) * 8) * (column ? 0.31 : 1)
  const basal = start.y < 0 && r0 > 0.118
  const circumference = Math.max(0.14, r0 * 6.28)
  pts.forEach((p, i) => {
    const t = i / L
    const d = pts[Math.min(L, i + 1)]
      .clone()
      .sub(pts[Math.max(0, i - 1)])
      .normalize()
    if (Math.abs(d.dot(side)) > 0.998) side.set(0, Math.abs(d.y) < 0.98 ? 1 : 0, Math.abs(d.y) < 0.98 ? 0 : 1)
    const a = side.clone().addScaledVector(d, -side.dot(d)).normalize()
    const b = d.clone().cross(a),
      r = lerp(r0, r1, t ** 0.917),
      row = []
    if (i) run += p.distanceTo(pts[i - 1])
    side = a
    for (let q = 0; q <= sides; q++) {
      const w = (q / sides) * Math.PI * 2
      const y = Math.max(0, p.y)
      const ridge =
        Math.cos(w * 5 + phase + 0.65 * Math.sin(run * 0.86)) * 0.62 + 0.38 * Math.sin(w * 8 + run * 0.71)
      const knots = Math.cos(w * 3 + 0.91 * run) * Math.sin(2.56 * run + phase)
      const flare = basal
        ? Math.exp(-y * 1.81) * (0.18 + (column ? 0.22 : 0.57) * Math.max(0, ridge) ** 2)
        : 0
      const fins = buttress * Math.exp(-y * 0.66) * (0.45 + 1.32 * Math.max(0, Math.cos(w * 5 + 1)) ** 2)
      const n = a.clone().multiplyScalar(Math.cos(w)).addScaledVector(b, Math.sin(w))
      // The flared collar left by annual growth rings around a fork has
      // a raised lip underneath. It follows the emerging branch axis.
      const collar = fork ? Math.exp(-run / (r0 * 1.81)) * (0.14 + 0.24 * Math.max(0, -n.y)) : 0
      const swell = fork ? Math.exp(-(1 - t) * 13) * 0.117 : 0
      const rad =
        r *
        (1 +
          flare +
          fins +
          collar +
          swell +
          big * (0.078 * ridge + 0.083 * knots + 0.048 * Math.sin(w * 2 + run * 2.16)))
      const point = p.clone().addScaledVector(n, rad)
      const edge = b.clone().multiplyScalar(Math.cos(w)).addScaledVector(a, -Math.sin(w))
      const norm = n
        .addScaledVector(edge, 0.16 * Math.sin(w * 5 + run) * big)
        .addScaledVector(
          d,
          (r0 - r1) / (0.27 + pts[0].distanceTo(pts[L])) + 0.34 * flare + 0.46 * collar - 0.084 * swell,
        )
        .normalize()
      const tone = col
        .clone()
        .multiplyScalar((1 + 0.068 * ridge) * lerp(basal ? 0.49 : 0.96, 1, clamp(y * 1.75)))
      row.push(
        s.v(
          point,
          norm,
          (w * circumference) / 6.283,
          run,
          [sway * clamp(p.y / H) ** 1.5, lerp(0.84, 0.58, t), 0, beat],
          tone,
        ),
      )
    }
    if (last)
      for (let q = 0; q < sides; q++) s.tri(last[q], last[q + 1], row[q], last[q + 1], row[q + 1], row[q])
    last = row
    // Daughters do not always hide the section between them. Round off
    // the remaining skin so a crotch cannot open onto the sky.
    if (i === L && fork) {
      const cap = s.v(
        p.clone().addScaledVector(d, r1 * 0.68),
        d,
        circumference * 0.5,
        run + r1,
        [sway, 0.41, 0, beat],
        col.clone().multiplyScalar(0.72),
      )
      for (let q = 0; q < sides; q++) s.tri(last[q], last[q + 1], cap)
    }
  })
}
const bend = (a, b, up, n, r, wob) => {
  const o = [],
    m = a.clone().lerp(b, 0.45)
  m.y += up
  const j = V((r() - 0.5) * wob, (r() - 0.5) * wob, (r() - 0.5) * wob)
  for (let i = 0; i <= n; i++) {
    const t = i / n,
      p = a
        .clone()
        .multiplyScalar((1 - t) ** 2)
        .addScaledVector(m, 2 * t * (1 - t))
        .addScaledVector(b, t * t)
    o.push(p.addScaledVector(j, Math.sin(t * 6.28)))
  }
  return o
}

function between(points, t) {
  const u = clamp(t) * (points.length - 1),
    i = Math.min(points.length - 2, Math.floor(u))
  return points[i].clone().lerp(points[i + 1], u - i)
}

// Persistent bases of cut petioles spiral around the bent trunk. Bury
// both ends and the sides of each boot in the stem. The torn lip is
// weathered on top and sheltered where the next base overlaps it.
function leafBases(s, trunk, bark, radius) {
  const stems = dice(3034)
  const count = 197
  for (let i = 0; i < count; i++) {
    const t = i / count,
      a = i * GOLD + (stems() - 0.5) * 0.074
    const h = 0.081 + 0.887 * t,
      d = 0.052 + 0.016 * stems()
    const w = 0.32 + 0.051 * stems(),
      r = radius * (1 + 0.18 * h)
    const rise = 0.062 + 0.061 * t + 0.028 * (stems() - 0.5)
    const age = stems()
    const shade = bark.clone().lerp(new THREE.Color('#aa885c'), 0.13 + 0.28 * age)
    const grain = stems() * 7,
      rows = []
    for (const k of [-1, 0, 1]) {
      const az = a + w * k
      const radial = V(Math.cos(az), 0, Math.sin(az))
      const edge = Math.abs(k)
      const lip = (stems() - 0.5) * 0.005
      const v = (y, depth, tilt, light) => {
        const p = between(trunk, y).addScaledVector(radial, depth)
        const n = radial.clone().addScaledVector(UP, tilt).normalize()
        return s.v(p, n, grain + k * w * r, p.y, [0, 0.69, 0, 0.15], shade.clone().multiplyScalar(light))
      }
      rows.push([
        v(h + 0.015 * edge, r * 0.54, -0.9, 0.24),
        v(h + d * 0.58, r + rise * (0.63 - 0.41 * edge), -0.39, 0.51 + 0.21 * age),
        v(h + d + lip - 0.019 * edge, r + rise * (1 - 0.44 * edge), 0.12, 0.83 + 0.34 * age),
        v(h + d + lip + 0.012 - 0.017 * edge, r * 0.54, 2.1, 0.47 + 0.39 * age),
      ])
    }
    for (const [a, b] of [
      [rows[0], rows[1]],
      [rows[1], rows[2]],
    ]) {
      for (let j = 0; j < 3; j++) s.tri(a[j], a[j + 1], b[j], b[j], a[j + 1], b[j + 1])
    }
    for (const i of [0, 2]) {
      const [a, b, c, d] = rows[i]
      if (i === 0) s.tri(a, b, c, a, c, d)
      else s.tri(c, b, a, d, c, a)
    }
  }
}

// A date palm carries a crown of pinnate fronds. Each successive leaf
// tips further out, then hangs below the crown as it ages.
function datePalm(s, h, r, lod) {
  const H = h.tall,
    fork = H * 0.602
  const top = V((r() - 0.5) * 0.42, fork, (r() - 0.5) * 0.42)
  const bark = new THREE.Color('#644829')
  const trunk = bend(V(0, -0.5, 0), top, 0, lod ? 6 : 14, r, 0.063)
  limb(s, trunk, h.trunk, h.trunk * 1.18, lod ? 8 : 14, bark, 0.18, H, { column: true })
  if (!lod) leafBases(s, trunk, bark, h.trunk)
  const heart = [-0.18, 0.11, 0.29, 0.49].map((y) => top.clone().addScaledVector(UP, y))
  limb(s, heart, 0.364, 0.031, lod ? 6 : 10, new THREE.Color('#7f7338'), 0.35, H, { fork: true })
  for (let k = 0; k < h.fronds; k++) {
    const f = k / h.fronds,
      phi = k * GOLD + (r() - 0.5) * 0.2
    const az = V(Math.cos(phi), 0, Math.sin(phi)),
      side = V(-az.z, 0, az.x)
    const base = top.clone().addScaledVector(UP, 0.42 - 0.54 * f)
    const tint = new THREE.Color(h.tint[0]).lerp(new THREE.Color(h.tint[1]), r())
    const tone = tint.lerp(new THREE.Color('#c49a43'), 0.68 * f ** 6)
    const tilt = 1.56 - 1.35 * f ** 1.35 + 0.12 * Math.sin(phi * 17)
    const length = (2.48 + 1.32 * Math.sin(f * Math.PI)) * (0.94 + 0.13 * r())
    const droop = 0.43 + 1.64 * f + 0.21 * Math.sin(phi * 3.57)
    const twist = (r() - 0.5) * 0.45,
      beat = r(),
      thick = 0.49 + 0.16 * r()
    const count = lod ? 6 : 13
    const curve = (t) => {
      const a = tilt - t * droop
      const q = base
        .clone()
        .addScaledVector(az, ((Math.sin(tilt) - Math.sin(a)) * length) / droop)
        .addScaledVector(UP, ((Math.cos(a) - Math.cos(tilt)) * length) / droop)
      return q.addScaledVector(side, twist * t * t)
    }
    // Date palms have individual leaflets that splay, curl and project
    // different shadows. Keep the rib and silhouette across distances.
    const spine = Array.from({ length: count + 1 }, (_, j) => curve(j / count))
    limb(s, spine, 0.037, 0.0027, lod ? 3 : 5, new THREE.Color('#928049'), 0.95, H, { beat })
    const leaf = dice(2130 + Math.round(beat * 69013))
    const pairs = Math.floor(56 + length * 6)
    const yellow = new THREE.Color('#ab8248')
    for (let i = 0; i < pairs; i++)
      for (const sign of [-1, 1]) {
        const t = 0.095 + (0.9 * (i + (sign === 1 ? 0.2 : 0.7) + 0.49 * (leaf() - 0.5))) / pairs
        if (leaf() < 0.024 + f * f * 0.034) continue
        const span = Math.sin(Math.PI * (0.092 + 0.9 * t)) ** 0.62
        const long = (thick * (0.69 + 0.31 * span) + 0.18) * (0.85 + 0.29 * leaf()) * (0.18 + 0.82 * span)
        const spread = 0.49 + 0.66 * t + 0.37 * (leaf() - 0.5)
        const hang = (leaf() - 0.5) * 1.22 + 0.35 - 0.64 * f + 0.18 * Math.sin(t * 17)
        const roll = (leaf() - 0.5) * 1.03,
          curveDown = leaf() * 0.27 + 0.11 + 0.21 * f
        const colour = tone
          .clone()
          .lerp(yellow, 0.05 + 0.58 * leaf() ** 5 * f * f)
          .multiply(new THREE.Color(0.157, 0.29, 0.232))
          .multiplyScalar(0.59 + 0.78 * leaf())
        const width = (0.014 + 0.007 * leaf()) * (lod ? 1.97 : 1)
        // Sample the same spiral and colours when thinning at distance.
        if (lod && i % 2) continue
        const angle = tilt - t * droop
        const axis = az.clone().multiplyScalar(Math.cos(angle)).addScaledVector(UP, Math.sin(angle))
        const up = az.clone().multiplyScalar(-Math.sin(angle)).addScaledVector(UP, Math.cos(angle))
        const root = between(spine, t)
        const radial = side
          .clone()
          .multiplyScalar(sign * Math.cos(hang))
          .addScaledVector(up, Math.sin(hang))
        const along = radial.clone().addScaledVector(axis, spread).normalize()
        const cross = axis.clone().addScaledVector(radial, -spread).normalize()
        const normal = cross.clone().cross(along).multiplyScalar(-sign)
        let prev
        const sections = lod ? 1 : 3
        for (let j = 0; j <= sections; j++) {
          const u = j / sections
          const p = root
            .clone()
            .addScaledVector(along, long * u)
            .addScaledVector(UP, -u * u * long * curveDown)
          const across = cross.clone().applyAxisAngle(along, roll * (0.39 + u))
          const n = normal
            .clone()
            .applyAxisAngle(along, roll * (0.39 + u))
            .addScaledVector(along, curveDown * u)
            .normalize()
          const ext = width * (lod ? (j ? 0.15 : 1) : [0.48, 1, 0.7, 0.075][j])
          const aux = [0.26 + 0.83 * t + 0.48 * u, 0.5 + 0.34 * t + 0.15 * u, 1.75, beat]
          const tint = colour.clone().multiplyScalar(0.69 + 0.51 * u)
          const row = [-1, 1].map((k) =>
            s.v(
              p.clone().addScaledVector(across, k * ext),
              n
                .clone()
                .addScaledVector(across, k * 0.18)
                .normalize(),
              k,
              u,
              aux,
              tint,
            ),
          )
          if (prev) s.tri(prev[0], row[0], prev[1], prev[1], row[0], row[1])
          prev = row
        }
      }
  }
  return s.done()
}

export function grow(kind, seed = 1, lod = 0, sky) {
  const habit = HABIT[kind],
    h = habit.spreading && seed === 2 ? { ...habit, ...habit.spreading } : habit,
    r = dice(seed * 977 + kind.length * 31),
    s = sheet(),
    H = h.tall,
    C = (x) => new THREE.Color(x),
    bark = C(h.bark[0]).lerp(C(h.bark[1]), 0.5),
    sides = lod ? 5 : 9
  if (h.palm === 'date') return datePalm(s, h, r, lod)
  if (h.palm) {
    const lean = V((r() - 0.5) * 0.09 * H, H * 0.86, (r() - 0.5) * 0.09 * H),
      trunk = bend(V(0, -0.4, 0), lean, 0, lod ? 5 : 14, r, 0.12)
    limb(s, trunk, h.trunk, h.trunk * 0.72, lod ? 6 : 12, bark, 0.5, H, { beat: r() })
    const top = trunk.at(-1)
    if (h.palm === 'arch')
      limb(
        s,
        [top.clone().add(V(0, -0.5, 0)), top.clone().add(V(0, 0.4, 0)), top.clone().add(V(0, 1, 0))],
        0.13,
        0.07,
        lod ? 6 : 10,
        C('#7f9a4a'),
        0.5,
        H,
      )
    const n = h.fronds
    for (let i = 0; i < n; i++) {
      const a = i * GOLD + r() * 0.3,
        f = i / n,
        tone = C(h.tint[0]).lerp(C(h.tint[1]), r()),
        b = [0.8, 1, 1, r()]
      if (h.palm === 'arch') {
        // out and over in a long curve, the two sides hanging from the rib
        const rise = lerp(1.35, 0.05, f ** 0.9),
          L = 2.9 + r() * 0.5,
          seg = lod ? 4 : 9,
          d = V(Math.cos(a), 0, Math.sin(a)),
          sd = V(-d.z, 0, d.x)
        let p = top.clone().add(V(0, 0.75, 0)),
          an = rise,
          rows = []
        for (let q = 0; q <= seg; q++) {
          const t = q / seg,
            w = 0.62,
            dir = d
              .clone()
              .multiplyScalar(Math.cos(an))
              .add(V(0, Math.sin(an), 0)),
            nn = sd.clone().cross(dir).normalize().multiplyScalar(-1)
          if (nn.y < 0) nn.multiplyScalar(-1)
          const hang = 0.28 + 0.3 * t,
            A = [0.6 + t * 1.4, lerp(0.55, 1, t), 1, b[3]]
          rows.push(
            [-1, 0, 1].map((e) =>
              s.v(
                p
                  .clone()
                  .addScaledVector(sd, e * w * Math.cos(hang))
                  .addScaledVector(nn, -Math.abs(e) * w * Math.sin(hang)),
                nn
                  .clone()
                  .addScaledVector(sd, e * 0.5)
                  .normalize(),
                ...cellUV(SPRAY.frond, e * 0.5 + 0.5, t),
                A,
                tone,
              ),
            ),
          )
          p = p.clone().addScaledVector(dir, L / seg)
          an -= (1.75 + 0.5 * f) / seg
        }
        for (let q = 0; q < seg; q++)
          for (let e = 0; e < 2; e++)
            s.tri(
              rows[q][e],
              rows[q][e + 1],
              rows[q + 1][e],
              rows[q + 1][e],
              rows[q][e + 1],
              rows[q + 1][e + 1],
            )
      } else {
        const el = lerp(1.25, -1.05, f ** 0.8),
          dir = V(Math.cos(a) * Math.cos(el), Math.sin(el), Math.sin(a) * Math.cos(el)),
          stalk = 0.75 + r() * 0.3,
          c = top.clone().addScaledVector(dir, stalk),
          sd = V(-Math.sin(a), 0, Math.cos(a)),
          nn = sd.clone().cross(dir).normalize()
        if (nn.y < 0) nn.multiplyScalar(-1)
        const S = 1.05 + r() * 0.2,
          dead = f > 0.86 ? C('#a98f5c') : tone,
          A = [1.2, lerp(1, 0.5, f), 1, b[3]]
        limb(s, [top, c], 0.02, 0.012, 3, C('#7b8a40'), 0.6, H)
        const rows = [0, 0.5, 1].map((v) =>
          [0, 0.5, 1].map((u) => {
            const e = (u - 0.5) * 2,
              out = (v - 0.02) * S,
              droop = 0.42 * v * v + 0.22 * Math.abs(e) * v
            return s.v(
              c
                .clone()
                .addScaledVector(dir, out - 0.5 * S + 0.5 * S)
                .addScaledVector(sd, e * S * 0.56)
                .addScaledVector(nn, 0.1 - Math.abs(e) * 0.12)
                .add(V(0, -droop * S * 0.75, 0)),
              nn
                .clone()
                .addScaledVector(dir, 0.3 + v * 0.4)
                .normalize(),
              ...cellUV(SPRAY.fan, u, v),
              A,
              dead,
            )
          }),
        )
        for (let j = 0; j < 2; j++)
          for (let e = 0; e < 2; e++)
            s.tri(
              rows[j][e],
              rows[j][e + 1],
              rows[j + 1][e],
              rows[j + 1][e],
              rows[j][e + 1],
              rows[j + 1][e + 1],
            )
      }
    }
    return s.done()
  }
  return broadleaf(s, h, seed, r, bark, lod, limb, sky)
}
