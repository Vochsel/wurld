// Branch skeleton for broadleaf trees. A species-specific cloud of growing
// tips attracts a set of leaders. Recursively divide each leader's tips,
// conserving cross-sectional area at the crotches. Independent random
// streams keep the limbs in place when the foliage representation changes.
import * as THREE from 'three'
import { dice, clamp, lerp } from '../shared.js'
import { blossom } from './blossom.js'
import { trunkSkin } from './trunk.js'
import { variants } from './twig.js'
import { skylight } from './skylight.js'
import { SPRAY, cellUV } from './leaves.js'

const V = (x = 0, y = 0, z = 0) => new THREE.Vector3(x, y, z)
const up = V(0, 1, 0)
const turn = 2.39996323
const mean = (pts) => pts.reduce((a, p) => a.add(p), V()).multiplyScalar(1 / pts.length)
const C = (c) => new THREE.Color(c)

// Initial centres are far apart, then slide towards growing tips.
function divide(pts, n) {
  const centres = [pts[0].clone()]
  while (centres.length < n) {
    let far = -1,
      best
    for (const p of pts) {
      const d = Math.min(...centres.map((c) => c.distanceToSquared(p)))
      if (d > far) {
        far = d
        best = p
      }
    }
    centres.push(best.clone())
  }
  let groups
  for (let pass = 0; pass < 3; pass++) {
    groups = centres.map(() => [])
    for (const p of pts) {
      let best = 0,
        near = Infinity
      for (let i = 0; i < n; i++) {
        const d = centres[i].distanceToSquared(p)
        if (d < near) {
          near = d
          best = i
        }
      }
      groups[best].push(p)
    }
    groups.forEach((g, i) => {
      if (g.length) centres[i].copy(mean(g))
    })
  }
  return groups.filter((g) => g.length)
}

function tissue(s, cones, base, along, normal, length, aspect, tone, aux, code, lod) {
  const right = along.clone().cross(normal).normalize()
  const face = right.clone().cross(along).normalize()
  const root = base.clone().addScaledVector(along, -0.017 * length)
  const X = right.clone().multiplyScalar(length * aspect)
  const Y = along.clone().multiplyScalar(length)
  const Z = face.clone().multiplyScalar(length)
  const centre = root.clone().addScaledVector(Y, 0.49)
  const v = (u, t) => {
    const p = root
      .clone()
      .addScaledVector(Y, t)
      .addScaledVector(X, u - 0.5)
    const n = normal
      .clone()
      .addScaledVector(face, 0.23)
      .addScaledVector(right, (u - 0.5) * 0.61)
      .addScaledVector(along, 0.24 * (t - 0.5))
      .normalize()
    return s.v(p, n, ...cellUV(code, u, t), [aux[0] * (0.55 + 0.45 * t), aux[1], 1, aux[3]], tone)
  }
  const a = v(0, 0),
    b = v(1, 0),
    c = v(0, 1),
    d = v(1, 1)
  s.tri(a, b, c, c, b, d)
  if (!lod) cones.push({ centre, code, at: a, root, axes: [X, Y, Z], tone, aux })
}

// Crooked centre lines follow the growth direction before seeking the
// daughter branch. The angular parting of the smaller twigs remains visible.
function crooked(a, b, dir, segments, roll, roughness, bow, raise = 0) {
  const len = a.distanceTo(b)
  const path = [a],
    mid = a
      .clone()
      .lerp(b, 0.42)
      .addScaledVector(dir, len * 0.18)
  mid.y += bow * len
  const w = V(roll() - 0.5, roll() - 0.5, roll() - 0.5).multiplyScalar(len * roughness)
  const outward = b.clone().sub(a).setY(0).normalize()
  const bend = V(outward.z, 0, -outward.x).multiplyScalar(w.dot(outward) * 0.87)
  // Only the first leaders reach outward for sunlight before turning up.
  // Give the lower third a tighter bend and let the tip straighten.
  mid.addScaledVector(outward, raise * len * 0.36)
  mid.y -= raise * len * 0.31
  const jitter = dice(Math.round(roll() * 83465))
  for (let j = 1; j < segments; j++) {
    const t = j / segments
    const p = a
      .clone()
      .multiplyScalar((1 - t) ** 2)
      .addScaledVector(mid, 2 * t * (1 - t))
      .addScaledVector(b, t * t)
    p.addScaledVector(w, Math.sin(t * 5.2) * Math.sin(t * Math.PI))
    p.addScaledVector(bend, Math.sin(t * 2.68 * Math.PI) * Math.sin(t * Math.PI))
    p.addScaledVector(V(jitter() - 0.5, jitter() - 0.5, jitter() - 0.5), len * roughness * 0.23)
    path.push(p)
  }
  path.push(b)
  // Mature wood has thickened over the sharp changes in direction of
  // the young shoot. Keep the knots at either end fixed across LODs.
  if (segments > 3)
    for (let k = 0; k < (segments > 6 ? 3 : 1); k++) {
      const prior = path.slice()
      for (let i = 1; i < segments; i++) {
        const avg = prior[i - 1].clone().lerp(prior[i + 1], 0.5)
        path[i] = prior[i].clone().lerp(avg, 0.55)
      }
    }
  return path
}

export function broadleaf(s, h, seed, r, bark, lod, limb, sky) {
  const H = h.tall,
    R = H * h.wide * 0.5
  const small = H < 5,
    high = !!h.open,
    flat = !!h.flat
  const y0 = h.base * H,
    crown = H - y0
  const lean = V((r() - 0.5) * H * (high ? 0.27 : 0.116), 0, (r() - 0.5) * H * (high ? 0.28 : 0.147))
  const centre = lean.clone().addScaledVector(up, y0 + (flat ? 0.613 : 0.454) * crown)
  const branchY = H * (h.fork ?? (small ? 0.1 : flat ? 0.285 : high ? 0.628 : 0.404))
  const trunkEnd = lean.clone().multiplyScalar(0.57).addScaledVector(up, branchY)
  const trunk = crooked(V(0, -0.62, 0), trunkEnd, up, 14, r, high ? 0.079 : 0.043, -0.11)
  const barkTone = bark.clone().multiplyScalar(high ? 0.67 : 0.78)
  const reduce = (path, n) => (lod ? path.filter((_, i) => i % n === 0 || i === path.length - 1) : path)
  const targets = []
  const n = Math.round(h.clumps * (flat ? 1.09 : high ? 2.95 : small ? 1.65 : 2.57))
  const asym = r() * Math.PI * 2
  const valley = r() * Math.PI * 2
  const heightScale = flat ? 0.29 : high ? 0.401 : 0.425
  for (let j = 0; j < n; j++) {
    const az = j * turn + (r() - 0.5) * 0.88
    const y = lerp(0.985, -h.dome, (j + r()) / n)
    // Exposure, crowding and storm damage tend to affect entire sectors
    // of a crown. Adjacent shoots share a strong and a weak side.
    const band = Math.cos(az * 3 + valley * 0.6 + 0.72 * y)
    const irregular = 0.106 * Math.sin(az * 4 + asym) + 0.072 * Math.sin(az * 7 + valley)
    const extent = 0.856 + irregular + 0.129 * band + 0.115 * Math.sin(2 * az + asym * 0.47)
    const radial = R * Math.sqrt(1 - y * y) * extent * (0.754 + r() * 0.36)
    const inside = r() < 0.127
    const elevation = (0.154 * band + 0.171 * Math.sin(az * 2 + asym + 1.42 * y)) * Math.sqrt(1 - y * y)
    const p = centre
      .clone()
      .add(
        V(
          Math.cos(az) * radial,
          (y * (1 + irregular * 0.49) + elevation + (r() - 0.5) * 0.366) * heightScale * crown,
          Math.sin(az) * radial * (0.85 + 0.14 * Math.cos(az * 3 + valley)),
        ),
      )
    if (flat) {
      const crownEdge = Math.max(0, radial / R - 0.42)
      p.y -= 0.217 * H * crownEdge
      // A set of spreading boughs gives the canopy visible shelves.
      const dy = (p.y - y0) / H
      p.y += H * 0.016 * Math.sin(dy * 34.9 - 0.28 * az)
    }
    if (inside) p.lerp(centre, 0.35 + r() * 0.25)
    targets.push(p)
  }
  // Gums carry groups of fine sprays at the ends of long boughs. Leave
  // sky between the fans, keeping more of their radial reach than their
  // spread across the crown. Change the tips before growing the wood so
  // the forks and open spaces agree in the mesh and the distant view.
  if (high) {
    for (const fan of divide(targets, 12)) {
      const tip = mean(fan)
      const axis = tip.clone().sub(centre).normalize()
      tip.lerp(centre, -0.13)
      for (const p of fan) {
        const reach = p.clone().sub(tip).dot(axis)
        p.lerp(tip, 0.77).addScaledVector(axis, 0.23 * reach)
      }
    }
  }

  const cones = []
  const collars = []
  let shootsMade = 0
  // Secondary shoots fan out along their parent, avoiding a starburst of
  // cards pivoting around one point. Tips in the shade are cooler and older.
  function leafOut(path, terminal, index, thick, mainDir, lateral = false) {
    const roll = dice(88837 * seed + index * 3127 + H * 15343)
    const outer = terminal.clone().sub(centre)
    outer.y *= R / (crown * heightScale)
    const radial = outer.length() / R
    outer.normalize()
    const vertical = clamp((terminal.y - y0) / crown)
    const amb = clamp(0.13 + 0.47 * radial ** 1.82 + 0.16 * outer.y + 0.33 * vertical, 0.14, 0.98)
    const beat = roll()
    const baseColor = C(h.tint[0]).lerp(C(h.tint[1]), roll() * 0.47 + 0.29 * vertical)
    // Copper flushes on the ends of new shoots take months to harden.
    if (flat) {
      const top = clamp((vertical - 0.55) * 3.2)
      baseColor.lerp(C('#d7833f'), top * (0.26 + 0.58 * roll() ** 2))
    }
    const length = h.size * (0.86 + 0.27 * roll()) * (lateral ? 0.698 : 1)
    const shoots = Math.round((lateral ? 3 : small ? 6 : flat ? 5 : high ? 7 : 8) * (0.82 + 0.36 * roll()))
    for (let j = 0; j < shoots; j++) {
      const mix = (j + 0.35) / shoots
      const angle = j * turn + index * 3.79 + (roll() - 0.5) * 0.64
      const side = V(Math.cos(angle), flat ? roll() * 0.44 - 0.17 : roll() * 1.6 - 0.71, Math.sin(angle))
      const dir = side
        .clone()
        .addScaledVector(mainDir, 0.56 * mix)
        .addScaledVector(outer, 0.19)
      dir.y += flat ? 0.14 : high ? 0.08 : 0.21
      dir.normalize()
      const base =
        path[
          j === shoots - 1
            ? path.length - 1
            : Math.max(0, Math.round((path.length - 1) * (0.36 + 0.61 * mix)))
        ]
      const reach = (0.62 + 0.83 * roll()) * Math.max(length * 0.71, h.puff * R * (lateral ? 0.42 : 0.67))
      const end = base.clone().addScaledVector(dir, reach)
      const mid = base
        .clone()
        .lerp(end, 0.48)
        .addScaledVector(mainDir, 0.133 * reach)
      mid.y += reach * (high ? 0.26 : flat ? 0.025 : 0.094)
      const colour = barkTone.clone().multiplyScalar(0.73 + roll() * 0.31)
      const thickness = Math.min(0.023, Math.max(0.004, thick * 0.63, length * 0.012))
      const twig = [base, mid, end]
      if (flat) {
        const tangent = end.clone().sub(base)
        const curve = mid.clone().sub(base).addScaledVector(tangent, -0.5)
        twig.splice(1, 0, base.clone().addScaledVector(tangent, 0.25).addScaledVector(curve, 0.75))
        twig.splice(3, 0, base.clone().addScaledVector(tangent, 0.75).addScaledVector(curve, 0.75))
      }
      // Even in the light mesh, carry the thin stalks that hold the
      // flowers out beyond the edge of the poinciana's leaf sprays.
      if (!lod || flat) limb(s, twig, thickness, 0.0035, flat && !lod ? 5 : 3, colour, 0.79, H, { beat })
      const shade = clamp(amb + 0.19 * side.dot(outer) + 0.079 * dir.y + 0.15 * (roll() - 0.5), 0.155, 1)
      const count = small || high || flat || lateral ? 4 : 5
      const leaf = dice(886193 * seed + index * 746 + j * 13)
      for (let q = 0; q < count; q++) {
        if (lod && q > (small ? 1 : 2)) break
        // Every petiole starts on the polyline of the smaller twig.
        const t = q === 0 ? 1 : q === 1 ? 0.42 : q === 2 ? 0.81 : q === 3 ? 0.14 : 0.64
        const u = t * (twig.length - 1),
          a = Math.min(twig.length - 2, Math.floor(u))
        const start = twig[a].clone().lerp(twig[a + 1], u - a)
        const v = dir.clone().multiplyScalar(0.64 + leaf() * 0.37)
        v.x += leaf() * 1.66 - 0.83
        v.z += leaf() * 1.66 - 0.83
        v.y += (leaf() - 0.46) * (flat ? 0.46 : 1.4) + (high ? -0.74 : flat ? 0 : 0.09)
        if (flat) v.y *= 0.68
        v.normalize()
        const normal = side.clone().multiplyScalar(0.33).addScaledVector(outer, 0.5)
        normal.x += leaf() * 1.05 - 0.525
        normal.z += leaf() * 1.05 - 0.525
        normal.y += 0.24 + leaf() * 0.69
        normal.normalize()
        const bright = leaf() ** 2 * 0.32 + Math.max(0, v.y) * 0.21
        const tone = baseColor
          .clone()
          .lerp(C(h.tint[1]), bright)
          .multiplyScalar(0.77 + 0.42 * leaf())
        const l = length * (0.79 + 0.49 * leaf()) * (lod ? 1.293 : 1)
        const variant = SPRAY[h.spray] + variants[Math.floor(leaf() * variants.length)]
        const aux = [0.75 + 0.38 * leaf(), clamp(shade + 0.12 * (leaf() - 0.5), 0.13, 1), 1, beat]
        if (lod && sky) aux[1] = sky[shootsMade + q]
        tissue(s, cones, start, v, normal, l, 0.76 + 0.38 * leaf(), tone, aux, variant, lod)
      }
      shootsMade += count
      if (flat && shade > 0.49 && roll() < 0.25)
        blossom(s, end, 25217 * index + 441 * j, length, shade, beat, lod)
    }
  }

  const top = [],
    edges = []
  for (const p of targets) {
    const d = Math.hypot(p.x - lean.x, p.z - lean.z)
    if (!small && p.y > centre.y && d < (flat ? 0.586 : 0.48) * R) top.push(p)
    else edges.push(p)
  }
  const leaders = divide(edges, small ? 4 : flat ? 6 : high ? 4 : 5).sort((a, b) => mean(a).y - mean(b).y)
  if (top.length) leaders.push(top)
  let branchIndex = 0
  function fork(start, points, parentDir, radius, order) {
    const roll = dice(31449 * seed + ++branchIndex * 1747)
    const one = points.length === 1
    const dest = one ? points[0] : mean(points)
    const f = order === 0 ? (flat ? 0.546 : 0.562) : 0.462 + roll() * 0.232
    const end = one ? dest : start.clone().lerp(dest, f)
    const dist = end.distanceTo(start)
    if (!one) {
      end.addScaledVector(V(roll() - 0.5, roll() - 0.5, roll() - 0.5), dist * 0.29)
      if (!order) end.y += flat ? 0.006 * crown : 0.015 * crown
    }
    const slender = order > 1 || one
    const upright = points === top
    const path = crooked(
      start,
      end,
      parentDir,
      order === 0 ? 13 : one ? 3 : 5,
      roll,
      (slender ? 0.069 : h.fork ? 0.148 : 0.088) + roll() * 0.071,
      (roll() - 0.55) * 0.19,
      order === 0 && !upright ? (flat ? 0.32 : high ? 0.28 : 0.21) : 0,
    )
    const d = end.clone().sub(path.at(-2)).normalize()
    const factor = one ? 0.33 : order ? 0.79 : 0.72
    const tint = barkTone.clone().multiplyScalar(0.78 + 0.34 * roll())
    const sides = lod ? (order ? 3 : 6) : order === 0 ? 11 : order === 1 ? 7 : 5
    if (!order) collars.push({ start, reach: path[2], radius })
    limb(
      s,
      flat ? path : reduce(path, lod && order > 1 ? 5 : 2),
      radius,
      Math.max(0.004, radius * factor),
      sides,
      tint,
      0.46 + 0.079 * order,
      H,
      { fork: !one },
    )
    if (one) {
      leafOut(path, end, branchIndex, radius * factor, d)
      return
    }
    // A few suppressed laterals survive beneath the crown. They follow
    // the tangent at their fork before turning towards a gap in the light.
    if (!small && order < 2 && dist > 1.72) {
      const sub = dice(7413 * seed + 17837 * branchIndex)
      if (sub() < (flat ? 0.92 : high ? 0.49 : 0.31)) {
        const j = Math.round((path.length - 1) * (0.37 + 0.34 * sub()))
        const from = path[j],
          tangent = path[j + 1]
            .clone()
            .sub(path[j - 1])
            .normalize()
        const side = V(tangent.z, 0.064, -tangent.x).normalize()
        const dir = tangent.clone().addScaledVector(side, sub() < 0.5 ? 1.51 : -1.51)
        dir.y *= 0.22
        dir.y += sub() * 0.48
        const aim = from
          .clone()
          .addScaledVector(dir.normalize(), Math.min(H * 0.19, dist * (0.49 + 0.58 * sub())))
        const twig = crooked(from, aim, tangent, 4, sub, 0.184, 0.038)
        limb(s, reduce(twig, 2), radius * 0.36, 0.005, lod ? 3 : 5, tint, 0.53, H)
        leafOut(twig, aim, branchIndex + 1763, 0.012, dir, true)
      }
    }
    const children = divide(points, Math.min(points.length, order === 0 ? 4 : 3))
    for (let j = 0; j < children.length; j++) {
      const set = children[j]
      const at = j < 2 ? end : path[roll() > 0.41 ? path.length - 2 : Math.ceil((path.length - 1) * 0.51)]
      const k = Math.pow(set.length / points.length, 0.47)
      fork(at, set, d, Math.max(0.006, radius * (order ? 0.86 : 0.84) * k), order + 1)
    }
  }
  for (let i = 0; i < leaders.length; i++) {
    const group = leaders[i]
    const k = Math.round((flat ? 9 : 8) + ((flat ? 5 : 6) * i) / (leaders.length - 1))
    const x = trunk[k]
    const weight = (high ? 0.88 : flat ? 1.17 : 0.97) * Math.sqrt(group.length / n)
    fork(x, group, up, h.trunk * weight, 0)
  }
  let slice
  if (!lod && !small) slice = trunkSkin(s, trunk, h, barkTone, seed, collars)
  else
    limb(s, reduce(trunk, 2), h.trunk, 0.59 * h.trunk, 9, barkTone, 0.21, H, {
      buttress: h.buttress || 0,
      fork: true,
    })
  const geometry = s.done()
  if (slice) geometry.userData.slice = slice
  geometry.userData.sprigs = cones
  const pivot = new Float32Array(geometry.attributes.position.count * 4)
  if (!lod) {
    const light = skylight(cones)
    for (let i = 0; i < cones.length; i++) {
      const { centre, at, aux } = cones[i]
      // Mix local sky access with orientation and the broader sky line.
      // Keep diffuse multiple scattering alive inside the canopy.
      const exposure = clamp(0.104 + 0.34 * aux[1] + 0.58 * Math.sqrt(light[i]), 0.14, 1)
      light[i] = aux[1] = exposure
      for (let j = at; j < at + 4; j++) {
        pivot[j * 4] = centre.x
        pivot[j * 4 + 1] = centre.y
        pivot[j * 4 + 2] = centre.z
        pivot[j * 4 + 3] = 1
        geometry.attributes.aux.setY(j, exposure)
      }
    }
    geometry.userData.skylight = light
  }
  geometry.setAttribute('pivot', new THREE.BufferAttribute(pivot, 4))
  return geometry
}
