// A continuous skin from the buried root flare to the first leaders. The
// ridges taper upwards and sweep outwards along separate root directions.
// Normals across the folds are derived from the neighbouring surface points.
import { dice, lerp, soft } from '../shared.js'
import * as THREE from 'three'

const loop = Math.PI * 2
const V = (x, y, z) => new THREE.Vector3(x, y, z)
export function trunkSkin(sheet, spine, habit, bark, seed, collars = []) {
  const r = dice(seed * 61243)
  const R = habit.trunk,
    buttress = habit.buttress || 0
  const crown = spine.at(-1).y
  const count = buttress ? 10 : 6 + Math.floor(r() * 4)
  const roots = Array.from({ length: count }, (_, i) => ({
    az: (loop * (i + (r() - 0.5) * 0.64)) / count,
    spread: 0.129 + r() * 0.209,
    extent: 1.31 + 1.58 * r() + 0.41 * buttress,
    curl: (r() - 0.5) * 0.68,
    tall: 0.28 + 0.38 * r() + buttress * 0.36,
  }))
  // Insert closely spaced cross sections at the change of curvature
  // near ground level. The centre line above stays on the original stem.
  const ys = new Set(spine.map((p) => p.y))
  for (const t of [-0.33, -0.04, 0.035, 0.13, 0.24, 0.36, 0.53, 0.75, 1, 1.33, 1.67, 2.1, 2.73, 3.33]) {
    if (t * R < crown && !spine.some((p) => Math.abs(p.y - t * R) < R * 0.043)) ys.add(t * R)
  }
  const joints = collars.map(({ start, reach, radius }) => {
    const d = reach.clone().sub(start).normalize()
    const y = Math.min(crown, start.y + (d.y * 0.69 * R) / Math.max(0.26, Math.hypot(d.x, d.z)))
    const width = Math.min(0.82, (1.54 * radius) / R)
    for (const t of [-2.5, -1.5, -0.6, 0.6]) {
      const v = y + t * radius
      if (v > 0 && v < crown && ![...ys].some((h) => Math.abs(h - v) < R * 0.164)) ys.add(v)
    }
    return { az: Math.atan2(d.z, d.x), y, radius, width }
  })
  const side = buttress ? 72 : 52
  const sections = [...ys]
    .sort((a, b) => a - b)
    .map((y) => {
      const k = Math.max(
        1,
        spine.findIndex((p) => p.y >= y),
      )
      const a = spine[k - 1],
        b = spine[k]
      const centre = a.clone().lerp(b, (y - a.y) / (b.y - a.y))
      const t = lerp(1, 0.59, (Math.max(0, y) / crown) ** 0.914)
      const f = Math.max(0, y - 0.021) / R,
        points = []
      for (let i = 0; i < side; i++) {
        const theta = (loop * i) / side
        const ridge = 0.61 * Math.sin(theta * 7 + y * 0.637) + 0.32 * Math.cos(theta * 5 - y * 0.713)
        const swell = 0.035 * Math.sin(theta * 3 + y * 1.43) + 0.013 * Math.sin(theta * 11 + y * 2.13)
        let flare = 0
        for (const root of roots) {
          const g = Math.exp(-f / root.tall)
          const angle = theta - root.az - root.curl * (1 - g) * 0.47
          const span = root.spread * (1.31 - 0.63 * g)
          const toe = Math.exp((-2 * (1 - Math.cos(angle))) / (span * span))
          const rootHeight = g * toe * root.extent
          const ridge = buttress * 0.57 * toe * Math.exp(-f * 0.59)
          flare += rootHeight + ridge
        }
        let collar = 0
        for (const joint of joints) {
          const delta = (y - joint.y) / joint.radius
          const theta0 = joint.az + 0.048 * delta
          const out = (1 - Math.cos(theta - theta0)) / (joint.width * joint.width)
          // Grain rises into a limb as a tapering rib below its junction.
          const shoulder = Math.exp(-0.21 * (delta + 0.53) ** 2 - 1.6 * out)
          const lip = Math.exp(-2 * (delta + 1.21 + 0.59 * out) ** 2 - 1.9 * out)
          collar += (joint.radius / R) * (0.45 * shoulder + 0.15 * lip)
        }
        const base = t * (1 + swell + 0.049 * ridge) + 0.26 * Math.exp(-f * 0.92) + Math.min(0.354, collar)
        const radius = R * (base + flare)
        const point = V(centre.x + Math.cos(theta) * radius, y, centre.z + Math.sin(theta) * radius)
        const shade =
          (0.56 + 0.44 * soft(0, 0.69, y)) * (0.86 + 0.14 * soft(0.08, 0.42, flare)) * (1 + 0.081 * ridge)
        points.push({ point, shade, flare })
      }
      return points
    })
  for (let j = 0; j < sections.length; j++) {
    const row = sections[j]
    for (let i = 0; i <= side; i++) {
      const index = i % side
      const { point: p, shade, flare } = row[index]
      const along = sections[Math.min(j + 1, sections.length - 1)][index].point
        .clone()
        .sub(sections[Math.max(j - 1, 0)][index].point)
      const around = row[(i + 1) % side].point.clone().sub(row[(i + side - 1) % side].point)
      const normal = along.cross(around).normalize()
      const v = p.y - 0.68 * R * flare
      const u = (R * loop * i) / side
      const occlusion = 0.66 + 0.23 * soft(-0.025, 0.7, p.y)
      const id = sheet.v(p, normal, u, v, [0, occlusion, 0, 0], bark.clone().multiplyScalar(shade))
      if (i && j) sheet.tri(id - side - 2, id - 1, id - side - 1, id - 1, id, id - side - 1)
      if (i === side && j === sections.length - 1) {
        const top = spine.at(-1).clone()
        top.y += 0.44 * R
        const cap = sheet.v(top, V(0, 1, 0), u * 0.5, top.y, [0, 0.45, 0, 0], bark)
        for (let q = id - side; q < id; q++) sheet.tri(q, cap, q + 1)
      }
    }
  }
  // Return just the cross sections needed for the root shadow, in the
  // same local coordinates as the mesh. Height is measured along Y.
  return (y) => {
    let k = 1
    while (k < sections.length - 1 && sections[k][0].point.y < y) k++
    const lo = sections[k - 1],
      hi = sections[k]
    const a = lo[0].point.y,
      b = hi[0].point.y
    const u = Math.min(1, Math.max(0, (y - a) / (b - a)))
    return lo.map(({ point }, i) => point.clone().lerp(hi[i].point, u))
  }
}
