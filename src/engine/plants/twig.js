// Shared growth model for a near twig and its smaller, distant print.
// Local X crosses the shoot, Y runs towards its tip and Z faces out.
// The same veins, bends, stems and leaf positions appear at both scales.
import * as THREE from 'three'
import { clamp, dice, lerp } from '../shared.js'
import { compound } from './poinciana.js'

const V = (x = 0, y = 0, z = 0) => new THREE.Vector3(x, y, z)
const C = (hex) => new THREE.Color(hex)
export const variants = [0, 8, 12]
export const templates = variants.flatMap((a) => [a, a + 1, a + 2, a + 3])
const archive = new Map()
export function sprig(code) {
  if (archive.has(code)) return archive.get(code)
  const r = dice(55287 + 137 * code)
  const type = code % 4,
    fine = type === 2,
    gum = type === 3,
    shiny = type === 1
  const leaves = [],
    stems = []
  const twig = (start, tip, base, radius) => {
    stems.push({ start, tip, base, radius })
  }
  // A drooping or nearly horizontal leaf blade. The midrib is offset from
  // the outer margins, and both sides turn gradually towards the point.
  const leaf = (root, direction, long, width, age, edge = false) => {
    const along = direction.clone().normalize()
    const rot = (r() - 0.5) * (edge ? 1.3 : fine ? 0.54 : 1.9)
    const right = V(along.y, -along.x, 0).normalize().applyAxisAngle(along, rot)
    const face = right.clone().cross(along).normalize()
    const droop = (0.12 + r() * 0.36) * long
    const lift = width * (0.24 + 0.56 * r())
    const turn = (r() - 0.5) * width * 0.78
    const centre = (t) =>
      root
        .clone()
        .addScaledVector(along, long * t)
        .addScaledVector(face, t * (1 - t) * lift * 2.7 - t * t * droop)
        .addScaledVector(right, t * t * turn)
    const base = centre(0),
      tip = centre(1)
    if (Math.abs(tip.x) > 0.485 || tip.y > 0.978 || tip.y < 0.012) return
    const roll = r(),
      curl = r(),
      skew = r()
    const edgeSeed = fine ? skew : r()
    const waviness = fine ? 0.039 : 0.029 + 0.081 * r()
    const dry = fine ? roll : r()
    const damage = dry > 0.904
    const fold = (t, n) => {
      const p = centre(t)
      const phase = 6.28 * edgeSeed
      // Mature leaflets of a bipinnate poinciana have rounded tips,
      // unlike the long, narrow blades of a gum. Curve each margin
      // independently around the petiole and its central vein.
      const shape = Math.sin(Math.PI * t ** (fine ? 1.07 : gum ? 0.86 : 0.97))
      const v = (fine ? 1.02 : 0.99) * shape ** (fine ? 0.32 : gum ? 0.83 : 0.706)
      // A few old margins curl or have a small bite out of one side.
      const bite =
        damage && n === (curl > 0.5 ? 1 : -1) ? 0.43 * Math.exp(-((t - 0.18 - 0.65 * skew) ** 2) / 0.0022) : 0
      const fineEdge = 1 + waviness * Math.sin(t * 19.1 + phase + 2 * n) - bite
      const asymmetry = 1 + n * (skew - 0.5) * 0.32
      const w = width * v * fineEdge * asymmetry
      const rise =
        (0.32 + 0.47 * curl + 0.29 * (roll - 0.5) * n + 0.14 * Math.cos(t * 9 + phase) + 0.49 * bite) *
        lift *
        v
      return p.addScaledVector(right, n * w).addScaledVector(face, -Math.abs(n) * rise)
    }
    const rows = fine ? [0.214, 0.743] : [0.257, 0.68]
    const blade = rows.map((t) => [-1, 0, 1].map((n) => fold(t, n)))
    const green = gum ? C('#364933') : fine ? C('#33421c') : shiny ? C('#243d1e') : C('#2b411c')
    const pale = gum ? C('#798562') : fine ? C('#849243') : shiny ? C('#66823f') : C('#7b9141')
    const tone = green.lerp(pale, Math.min(1, r() ** 1.95 * 0.61 + age * 0.27))
    if (r() < 0.045) tone.lerp(C('#886328'), 0.21 + r() * 0.68)
    const normal = face
      .clone()
      .addScaledVector(along, droop / long)
      .normalize()
    leaves.push({
      base,
      tip,
      blade,
      rows,
      fold,
      normal,
      along,
      right,
      tone,
      age,
      dry,
      gloss: shiny ? 0.37 : 0.61,
    })
  }
  const offset = (r() - 0.5) * 0.126,
    curvature = (r() - 0.5) * 0.44
  const path = (y) =>
    V(offset * y + curvature * y * (1 - y) + 0.009 * Math.sin(y * 8.16), y, 0.026 * Math.sin(y * 4.16))
  const length = fine ? 0.686 : gum ? 0.824 : 0.819
  const trunk = Array.from({ length: 17 }, (_, i) => path(0.017 + (length * i) / 16))
  for (let j = 1; j < trunk.length; j++) {
    const size = (0.0058 - (j - 1) * 0.000292) * (fine ? 0.69 : 1)
    twig(trunk[j - 1], trunk[j], size, size * 0.81)
  }
  if (fine) {
    compound(trunk, twig, leaf, r)
    const result = { stems, leaves }
    archive.set(code, result)
    return result
  }
  const branches = gum ? 9 : shiny ? 13 : 15
  for (let i = 0; i < branches; i++) {
    const alpha = (i + r() * 0.52) / branches,
      sign = i % 2 ? -1 : 1
    const y = 0.086 + alpha * length * 0.9
    const ang = sign * (0.97 + 0.46 * r() - 0.51 * alpha)
    const len = (0.395 - 0.214 * alpha + Math.sin(alpha * Math.PI) * 0.052) * (0.81 + 0.23 * r())
    const forward = V(Math.sin(ang), Math.cos(ang), (r() - 0.5) * 1.16).normalize()
    const side = V(forward.y, -forward.x, 0)
    const bent = (r() - 0.5) * 0.14
    // Sample the same straight segments that are sent to the GPU. A
    // branch anchored on the analytic spline can miss a narrow stem.
    const segment = ((y - 0.017) * 16) / length
    const begin = Math.min(15, Math.floor(segment))
    const base = trunk[begin].clone().lerp(trunk[begin + 1], segment - begin)
    const at = (t) =>
      base
        .clone()
        .addScaledVector(forward, len * t)
        .addScaledVector(side, bent * t * t)
        .addScaledVector(V(0, 0, 1), t * (1 - t) * 0.094 - t * t * 0.059)
    const pairs = gum ? 5 : shiny ? 5 : 6
    const step = 1 / (pairs + 1)
    let last = base
    const firstLength = (gum ? 0.177 : shiny ? 0.103 : 0.081) * (0.82 + 0.37 * r())
    for (let j = 1; j <= pairs; j++) {
      const t = j * step
      const p = at(t)
      const limb = 0.0032
      twig(last, p, limb * (1.08 - 0.61 * t), limb * (1 - 0.78 * t))
      for (const n of [-1, 1]) {
        if (r() < 0.192) continue
        const d = forward
          .clone()
          .multiplyScalar(0.36 + r() * 0.55)
          .addScaledVector(side, n * (0.52 + 0.51 * r()))
          .add(V(0, gum ? -0.64 : 0.11, (r() - 0.5) * 1.32))
          .normalize()
        const l = firstLength * (0.65 + r() * 0.51) * (1 - 0.32 * t ** 3)
        const w = l * (gum ? 0.092 : shiny ? 0.239 : 0.226) * (0.8 + 0.38 * r())
        const end = p.clone().lerp(n > 0 && j < pairs ? at(t + step) : last, (n > 0 ? 0.02 : 0.014) / step)
        const stem = end.clone().addScaledVector(d, l * 0.117)
        twig(end, stem, 0.0012, 0.00086)
        leaf(stem, d, l, w, t * alpha, fine)
      }
      last = p
    }
    leaf(last, forward, firstLength * 0.89, firstLength * (gum ? 0.081 : 0.219), 0.47 + alpha * 0.51)
  }
  leaf(trunk.at(-1), V(0.21, 1, 0.05), gum ? 0.115 : 0.093, gum ? 0.016 : 0.025, 0.98)
  const result = { stems, leaves }
  archive.set(code, result)
  return result
}

// Render each sprig into the colour and normal sheets. Normal XY is in
// the plane of the branch, blue is the leaf's light transmission.
export function printSprig(c, n, code, size) {
  const { leaves, stems } = sprig(code)
  const ink = (colour) => '#' + colour.getHexString()
  const direction = (normal, b) =>
    'rgb(' +
    Math.round(127 + 124 * normal.x) +
    ',' +
    Math.round(127 + 124 * normal.y) +
    ',' +
    Math.round(b * 255) +
    ')'
  const point = (g, method, a) => g[method](a.x * size, (0.5 - a.y) * size)
  function line(a, b, w, tone, normal) {
    for (const [g, f] of [
      [c, tone],
      [n, normal],
    ]) {
      g.strokeStyle = f
      g.lineWidth = w
      g.lineCap = 'round'
      g.beginPath()
      point(g, 'moveTo', a)
      point(g, 'lineTo', b)
      g.stroke()
    }
  }
  for (const { start, tip, base } of stems) {
    line(start, tip, Math.max(0.7, base * size * 1.81), '#614a32', 'rgb(128,127,16)')
  }
  const order = leaves.slice().sort((a, b) => a.base.z - b.base.z)
  for (const { base, tip, blade, normal, right, tone, gloss } of order) {
    for (const s of [-1, 1]) {
      const points = blade.map((row) => row[s + 1])
      const v = normal
        .clone()
        .addScaledVector(right, s * 0.29)
        .normalize()
      const shade = tone.clone().multiplyScalar((0.81 + 0.23 * normal.z) * (0.98 + 0.088 * s))
      for (const [g, f] of [
        [c, ink(shade)],
        [n, direction(v, gloss)],
      ]) {
        g.fillStyle = f
        g.beginPath()
        point(g, 'moveTo', base)
        if (points.length === 2) {
          const [p, q] = points
          g.bezierCurveTo(
            1.38 * p.x * size - 0.38 * base.x * size,
            (0.5 - 1.38 * p.y + 0.38 * base.y) * size,
            (1.4 * q.x - 0.4 * tip.x) * size,
            (0.5 - 1.4 * q.y + 0.4 * tip.y) * size,
            tip.x * size,
            (0.5 - tip.y) * size,
          )
        } else {
          const p = points[0]
          g.quadraticCurveTo(
            (2 * p.x - 0.5 * (base.x + tip.x)) * size,
            (0.5 - 2 * p.y + 0.5 * (base.y + tip.y)) * size,
            tip.x * size,
            (0.5 - tip.y) * size,
          )
        }
        for (let j = blade.length - 1; j >= 0; j--) point(g, 'lineTo', blade[j][1])
        g.closePath()
        g.fill()
      }
    }
    if (code % 4 !== 2)
      line(base, blade[1][1], 0.76, ink(tone.clone().multiplyScalar(1.57)), direction(normal, gloss))
  }
}

export function twigGeometry(code, detailed = false) {
  const { stems, leaves } = sprig(code)
  const P = [],
    N = [],
    T = [],
    K = [],
    I = [],
    R = []
  function vertex(p, n, colour, u, v, transmission, seed = 0, anchor = p) {
    const i = P.length / 3
    P.push(p.x, p.y, p.z)
    N.push(n.x, n.y, n.z)
    T.push(u, v, transmission, seed)
    K.push(colour.r, colour.g, colour.b)
    R.push(anchor.x, anchor.y, anchor.z)
    return i
  }
  // Tapered stalks turn to the light at short range. Reduce them to
  // ribbons once the diameter of the cylinder falls below one pixel.
  const baseColour = C('#735238'),
    tipColour = C('#76833e')
  for (const { start, tip, base, radius } of stems) {
    const axis = tip.clone().sub(start).normalize()
    const cross = V(axis.y, -axis.x, 0).normalize()
    if (cross.lengthSq() < 0.5) cross.set(1, 0, 0)
    const colour = baseColour.clone().lerp(tipColour, clamp(0.96 - base * 173 + 0.17 * start.y))
    if (detailed) {
      const sides = base > 0.002 ? 5 : 3
      const k = P.length / 3
      for (let j = 0; j < sides; j++) {
        const normal = cross.clone().applyAxisAngle(axis, (j * Math.PI * 2) / sides)
        vertex(start.clone().addScaledVector(normal, base), normal, colour, 0, 0, 0)
        vertex(tip.clone().addScaledVector(normal, radius), normal, colour, 0, 0, 0)
        const a = k + 2 * j,
          b = k + 2 * ((j + 1) % sides)
        I.push(a, b, a + 1, b, b + 1, a + 1)
      }
      continue
    }
    for (let i = 0; i < (base > 0.002 ? 2 : 1); i++) {
      if (i) cross.applyAxisAngle(axis, Math.PI * 0.5)
      const n = cross.clone().cross(axis).normalize()
      const k = P.length / 3
      for (const p of [start, tip])
        for (const sign of [-1, 1])
          vertex(p.clone().addScaledVector(cross, (p === start ? base : radius) * sign), n, colour, 0, 0, 0)
      I.push(k, k + 1, k + 2, k + 2, k + 1, k + 3)
    }
  }
  const fine = code % 4 === 2
  const dense = fine ? [0.107, 0.451, 0.839] : [0.047, 0.168, 0.312, 0.478, 0.654, 0.796, 0.927]
  for (const { base, tip, blade, rows, fold, normal, right, along, tone, gloss, dry } of leaves) {
    if (fine && !detailed) {
      // Beyond the nearest shoots a leaflet is at most a few pixels wide.
      // Keep both edges of the blade and motion about its own attachment.
      const a = P.length / 3
      for (const t of [0.057, 0.926])
        for (const n of [-1, 1]) vertex(fold(t, n), normal, tone, n, t, gloss, dry, base)
      I.push(a, a + 1, a + 2, a + 2, a + 1, a + 3)
      continue
    }
    let last = []
    const low = vertex(
      base,
      normal.clone().addScaledVector(along, -0.27).normalize(),
      tone,
      0.0,
      0,
      gloss,
      dry,
    )
    const high = vertex(
      tip,
      normal.clone().addScaledVector(along, 0.55).normalize(),
      tone,
      0,
      1,
      gloss,
      dry,
      base,
    )
    const cuts = detailed ? dense : rows
    for (let i = 0; i < cuts.length; i++) {
      const t = cuts[i]
      const edge = detailed ? [-1, 0, 1].map((n) => fold(t, n)) : blade[i]
      const row = edge.map((p, j) => {
        const n = normal
          .clone()
          .addScaledVector(right, (j - 1) * 0.42)
          .addScaledVector(along, (t - 0.4) * 0.74)
          .normalize()
        if (detailed) {
          const u = edge[Math.min(j + 1, 2)].clone().sub(edge[Math.max(0, j - 1)])
          const tangent = fold(clamp(t + 0.031), j - 1).sub(fold(clamp(t - 0.031), j - 1))
          n.lerp(u.cross(tangent).normalize(), 0.66).normalize()
        }
        return vertex(p, n, tone, j - 1, t, gloss, dry, base)
      })
      for (let j = 0; j < 2; j++) {
        if (!i) I.push(low, row[j + 1], row[j])
        else I.push(last[j], last[j + 1], row[j], last[j + 1], row[j + 1], row[j])
        if (i === cuts.length - 1) I.push(row[j], row[j + 1], high)
      }
      last = row
    }
  }
  const g = new THREE.BufferGeometry()
  for (const [k, a] of Object.entries({ position: P, normal: N, tissue: T, color: K, anchor: R }))
    g.setAttribute(k, new THREE.Float32BufferAttribute(a, k === 'tissue' ? 4 : 3))
  g.setIndex(I)
  return g
}
