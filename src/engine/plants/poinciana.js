// A poinciana shoot carries several compound leaves. The rachis of each
// leaf bears paired pinnae, each of which in turn carries opposite pairs
// of tiny pinnules. Local units are relative to the parent shoot length.
import * as THREE from 'three'
import { clamp } from '../shared.js'
const V = (x, y, z) => new THREE.Vector3(x, y, z)

export function compound(trunk, stem, blade, r, leaves = 10) {
  // A bend midway along each pinna keeps the leaflets on its stem.
  function pinna(from, dir, across, up, length, age) {
    const end = from
      .clone()
      .addScaledVector(dir, length)
      .addScaledVector(up, -length * (0.11 + 0.19 * r()))
    const middle = from
      .clone()
      .lerp(end, 0.54)
      .addScaledVector(up, 0.078 * length)
    stem(from, middle, 0.00062, 0.00041, true)
    stem(middle, end, 0.00041, 0.00021, true)
    const pairs = clamp(Math.ceil(length / 0.00435), 10, 22)
    const width = 0.00165 + r() * 0.00061
    const size = 0.00793 + r() * 0.00271
    const bend = (r() - 0.5) * 0.42
    for (let j = 0; j < pairs; j++) {
      const t = (0.45 + j) / pairs
      const p = t < 0.5 ? from.clone().lerp(middle, t * 2) : middle.clone().lerp(end, t * 2 - 1)
      const habit = 0.98 - 0.28 * t ** 5 - 0.22 * (1 - t) ** 6
      for (const sign of [-1, 1]) {
        if (r() < 0.029) continue
        const d = across
          .clone()
          .multiplyScalar(sign)
          .addScaledVector(dir, 0.067 + 0.35 * t + 0.111 * r())
          .addScaledVector(up, bend + 0.35 * (r() - 0.5))
        blade(p, d, size * habit * (0.863 + 0.25 * r()), width * habit * (0.91 + 0.17 * r()), age)
      }
    }
  }
  // On a short flowering shoot only the first few nodes carry leaves.
  for (let i = 0; i < leaves; i++) {
    const sign = i % 2 ? 1 : -1,
      t = i / 9
    const rise = 0.21 + 0.68 * t + 0.18 * (r() - 0.5)
    const d = V(sign * Math.cos(rise), Math.sin(rise), 0.82 * (r() - 0.5)).normalize()
    const across = V(d.y, -d.x, 0)
      .normalize()
      .applyAxisAngle(d, (r() - 0.5) * 1.12)
    const up = across.clone().cross(d)
    const length = (0.287 + 0.104 * Math.sin(Math.PI * t)) * (0.9 + 0.17 * r())
    const pairs = 9 + Math.floor(5 * r())
    const u = 1.25 + 13.38 * t,
      k = Math.floor(u)
    const base = trunk[k].clone().lerp(trunk[k + 1], u - k)
    const twist = (r() - 0.5) * 0.3,
      droop = 0.21 + 0.16 * r()
    let last = base
    for (let j = 0; j < pairs; j++) {
      const along = (j + 0.41) / pairs
      const h = 0.096 + 0.874 * along
      const at = base
        .clone()
        .addScaledVector(d, length * h)
        .addScaledVector(across, twist * length * h * (1 - h))
        .addScaledVector(up, length * (0.28 * h - droop * h * h))
      stem(last, at, 0.0021 - 0.00165 * (j / pairs), 0.0021 - 0.00165 * ((j + 1) / pairs))
      last = at
      const span = Math.sin(Math.PI * (0.113 + 0.855 * along)) ** 0.48
      const plane = across.clone().applyAxisAngle(d, twist * h)
      for (const s of [-1, 1]) {
        const dir = plane
          .clone()
          .multiplyScalar(s)
          .addScaledVector(d, 0.162 + 0.45 * along + 0.127 * r())
          .addScaledVector(up, 0.17 + 0.29 * (r() - 0.5) - 0.37 * h)
          .normalize()
        const face = dir.clone().cross(up).normalize()
        pinna(at, dir, face, up, (0.049 + 0.027 * r() + 0.012 * t) * span, 0.13 + 0.63 * t + 0.21 * along)
      }
    }
  }
}
