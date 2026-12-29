// An old garden tree whose trunk and limbs are set out by hand, so that lights can be wound round them and tables stood underneath.
// Metres from the foot of the trunk: x, up, z. Its leaves are hung on it as plants ('weep' in trees.js).
import * as THREE from 'three'
import { dice } from '../geo.js'

const V = (x, y, z) => new THREE.Vector3(x, y, z), rnd = dice(23)
const limb = (P, a, b) => ({ curve: new THREE.CatmullRomCurve3(P.map((p) => (p.isVector3 ? p : V(...p))), false, 'centripetal'), a, b })
const thick = (l, k) => l.a + (l.b - l.a) * k ** 0.8
// the points each limb passes through, then how thick it is where it starts and ends. The first is the trunk.
const MAIN = [
  limb([[0, -0.4, 0], [0.07, 0.6, 0.03], [0.02, 1.45, -0.06], [-0.13, 2.3, -0.14]], 0.43, 0.31),
  limb([[-0.02, 1.2, 0], [0.75, 2.15, 0.4], [1.75, 2.62, 0.6], [2.9, 3.05, 1.15], [4.1, 3.75, 1.35]], 0.25, 0.06),
  limb([[-0.1, 1.75, -0.08], [-0.95, 2.8, 0.55], [-2.1, 3.3, 1.15], [-3.2, 4.1, 1.55], [-4.1, 4.7, 2.2]], 0.23, 0.055),
  limb([[-0.12, 1.95, -0.12], [-0.38, 3.3, -0.5], [-0.2, 4.8, -0.95], [0.35, 6.4, -1.15], [0.7, 8, -0.95]], 0.28, 0.06),
  limb([[0.03, 1.5, -0.08], [0.95, 2.85, -0.95], [1.9, 3.9, -1.95], [2.8, 5, -2.6], [3.4, 6.1, -3]], 0.22, 0.055),
  limb([[-0.13, 2.1, -0.12], [-1.2, 3.5, -1.15], [-2.2, 4.8, -2], [-2.9, 6, -2.6]], 0.21, 0.055),
  limb([[-0.28, 2.9, -0.35], [-0.85, 4.4, 0.55], [-1.15, 5.9, 1.3], [-1.5, 7.2, 1.75]], 0.18, 0.05),
  limb([[0.1, 5.6, -1.08], [1.1, 6.4, -0.1], [2.1, 7, 0.9]], 0.1, 0.04),
]
const TWIGS = MAIN.slice(1).flatMap((l, i) => [0.48, 0.66, 0.84].map((k, j) => {
  const p = l.curve.getPoint(k), t = l.curve.getTangent(k), side = V(-t.z, 0, t.x).normalize().multiplyScalar((i + j) % 2 ? 1 : -1), s = 0.85 + rnd() * 0.5
  return limb([p, p.clone().addScaledVector(t, 0.35 * s).addScaledVector(side, 0.6 * s).add(V(0, 0.32 * s, 0)), p.clone().addScaledVector(t, 0.75 * s).addScaledVector(side, 1.35 * s).add(V(0, 0.3 * s, 0))], thick(l, k) * 0.55, 0.018)
}))
// where the leaves hang, and how big a clump
export const TIPS = [...MAIN.slice(1).flatMap((l) => [[l.curve.getPoint(1), 1.5], [l.curve.getPoint(0.74), 1.35]]), ...TWIGS.map((l) => [l.curve.getPoint(1), 1.15 + rnd() * 0.45])].map(([p, r]) => [[p.x, p.y, p.z], r])
// lights wound round the trunk and the limbs, one every `gap` metres of wire
export const wound = (gap = 0.19, pitch = 0.36) => MAIN.flatMap((l, i) => {
  const L = l.curve.getLength(), o = [], f = l.curve.computeFrenetFrames(40); let s = i ? 0.35 : 0.9, a = i
  while (s < L * 0.97) { const k = s / L, r = thick(l, k) * 1.06 + 0.02, j = Math.min(40, Math.round(k * 40)), p = l.curve.getPointAt(k); p.addScaledVector(f.normals[j], Math.cos(a) * r).addScaledVector(f.binormals[j], Math.sin(a) * r); o.push([p.x, p.y, p.z]); const d = gap / Math.hypot(r, pitch / 6.283); a += d; s += (pitch / 6.283) * d }
  return o
})
// the wood itself, as one shape for the model builder
export function wood(m, col) {
  for (const [i, l] of [...MAIN, ...TWIGS].entries()) {
    const L = l.curve.getLength(), n = Math.max(4, Math.ceil(L / (i ? 0.2 : 0.12))), K = i ? (i < MAIN.length ? 12 : 6) : 26, f = l.curve.computeFrenetFrames(n), P = [], I = []
    for (let j = 0; j <= n; j++) {
      const k = j / n, o = l.curve.getPointAt(k), r = thick(l, k), foot = i ? 0 : Math.max(0, 1 - (o.y + 0.2) / 0.8) ** 2
      for (let e = 0; e < K; e++) { const a = (e / K) * 2 * Math.PI, w = r * (1 + (i < MAIN.length ? 0.06 * Math.sin(a * 5 + k * 4 + i) + 0.045 * Math.sin(a * 9 - k * 11 + i * 2) : 0) + foot * (0.45 + 0.3 * Math.sin(a * 5 + 1))), q = o.clone().addScaledVector(f.normals[j], Math.cos(a) * w).addScaledVector(f.binormals[j], Math.sin(a) * w); P.push(q.x, q.y, q.z) }
    }
    for (let j = 0; j < n; j++) for (let e = 0; e < K; e++) { const a = j * K + e, b = j * K + ((e + 1) % K); I.push(a, b, a + K, b, b + K, a + K) }
    const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); g.setIndex(I); g.computeVertexNormals(); m.add(g, col)
  }
}
