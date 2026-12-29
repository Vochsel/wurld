// Model each spray as a short branch with side shoots and opposite pairs
// of leaves. Generate a small cutout atlas once, including the branch
// silhouettes in the sun's depth pass using the standard material map.
import * as THREE from 'three'
import { dice } from '../geo.js'

let atlas
export function branches() {
  if (atlas) return atlas
  const S = 768,
    canvas = document.createElement('canvas')
  canvas.width = canvas.height = S * 2
  const c = canvas.getContext('2d'),
    random = dice(4298)
  const ink = (v, r = 1, g = 1, b = 1) => 'rgb(' + [v * r, v * g, v * b].map(Math.round).join(',') + ')'
  c.lineCap = 'round'
  function leaf(x, y, a, l, w) {
    c.save()
    c.translate(x, y)
    c.rotate(a)
    const lit = random(),
      shade = 152 + 94 * lit
    c.fillStyle = ink(shade, 0.91 + 0.13 * lit, 1, 0.91)
    c.beginPath()
    c.moveTo(0, 0)
    c.bezierCurveTo(w, 0.29 * l, w * 0.42, l * 0.74, 0, l)
    c.bezierCurveTo(-w * 0.51, l * 0.83, -w, 0.18 * l, 0, 0)
    c.fill()
    c.fillStyle = 'rgba(16,37,11,.19)'
    c.beginPath()
    c.moveTo(0, 0)
    c.bezierCurveTo(w, 0.29 * l, w * 0.42, l * 0.74, 0, l)
    c.closePath()
    c.fill()
    c.lineWidth = 1.4
    c.strokeStyle = 'rgba(204,240,139,.66)'
    c.beginPath()
    c.moveTo(0, 0)
    c.lineTo(0, 0.81 * l)
    c.stroke()
    c.restore()
  }
  function spray(x, y, angle, len, n, kind, branch) {
    const width = [0.376, 0.26, 0.498, 0.58][kind],
      full = branch ? 11 : n
    const other = angle + (random() - 0.5) * 0.41
    let px = x,
      py = y
    for (let i = 1; i <= full; i++) {
      const k = i / full,
        a = angle + (other - angle) * k
      const X = px - (Math.sin(a) * len) / full,
        Y = py + (Math.cos(a) * len) / full
      c.beginPath()
      c.moveTo(px, py)
      c.lineTo(X, Y)
      c.strokeStyle = branch ? '#a27154' : '#857452'
      c.lineWidth = (branch ? 6 : 3) * (1 - k) + 1
      c.stroke()
      if (branch && i < 11) {
        spray(
          X,
          Y,
          a + (i % 2 ? 1 : -1) * (0.791 + random() * 0.49),
          (0.36 + 0.15 * random()) * (1.08 - 0.49 * k) * len,
          5 + (kind % 3),
          kind,
          false,
        )
      } else
        for (const sign of [-1, 1]) {
          const l = (0.69 + random() * 0.46) * (1 - k * 0.35) * (kind === 1 ? 131 : 106)
          leaf(X, Y, a + sign * (0.67 + random() * 0.77 - 0.43 * k), l, l * width)
        }
      px = X
      py = Y
    }
    leaf(px, py, other, 89, 89 * width)
  }
  for (let i = 0; i < 4; i++) {
    c.save()
    c.translate(((i % 2) + 0.5) * S, 2 * S - Math.floor(i / 2) * S - 48)
    c.scale(0.894, -0.916)
    spray(0, 0, (random() - 0.5) * 0.28, 589, 10, i, true)
    c.restore()
  }
  // Untextured parts of the trunk and the core of each crown use (0,0).
  c.fillStyle = 'white'
  c.fillRect(0, 2 * S - 16, 16, 16)
  atlas = new THREE.CanvasTexture(canvas)
  // Filter radiance and area together, then divide by the coverage
  // in the shader. Transparent texels otherwise give thin leaves black rims.
  atlas.premultiplyAlpha = true
  atlas.anisotropy = 8
  return atlas
}

const V = (x, y, z) => new THREE.Vector3(x, y, z)
const C = (c, v) => new THREE.Color(c).multiplyScalar(v)

export function thatch(t, o, r, sq, pal, crown, count, size, seed, droop = 0) {
  const total = t.distant ? 8 : Math.min(156, Math.max(86, Math.round(count * 0.87)))
  const variant = droop > 0.34 ? 1 : size > 0.29 ? (seed % 2 < 1 ? 0 : 2) : 3
  t.sprays ||= []
  for (let i = 0; i < total; i++) {
    const a = i * 2.39996 + t.r() * 0.43,
      h = 1 - (1.82 * (i + 0.5)) / total,
      w = Math.sqrt(1 - h * h)
    const dir = V(Math.cos(a) * w, h, Math.sin(a) * w)
    const p = V(o.x + r * dir.x, o.y + sq * r * h, o.z + r * dir.z)
    const n = p.clone().sub(crown.at).divide(crown.size).addScaledVector(dir, 0.46).normalize()
    const ink = t.leafCol(new THREE.Color(), p, crown, pal, (t.r() - 0.49) * 0.61)
    // The highest sprays lie across the top of the clump and face the sky.
    // Fanned out from the middle like the rest, they would leave it bare.
    const cap = t.distant ? 0 : Math.min(1, Math.max(0, (h - 0.34) / 0.46))
    const l = (0.71 + 0.342 * t.r()) * r * (t.distant ? 1.24 : 1),
      turn = a + (t.r() - 0.5) * (1.32 + cap * 2.4)
    const rise = h * 0.89 - 0.32 - droop * 1.18 + (t.r() - 0.5) * 1.08
    const stem = V(Math.cos(turn), rise + ((t.r() - 0.5) * 0.62 - 0.06 - rise) * cap, Math.sin(turn)).normalize()
    const across = V(-Math.sin(turn), t.r() - 0.5, Math.cos(turn))
      .normalize()
      .applyAxisAngle(stem, (t.r() - 0.5) * (2.69 - 1.42 * cap))
      .multiplyScalar(l * 0.46)
    const base = p
      .clone()
      .addScaledVector(dir, -r * (0.324 + t.r() * 0.268) * (1 - 0.62 * cap))
      .addScaledVector(stem, -0.47 * l * cap)
    const tip = base.clone().addScaledVector(stem, l)
    const light = n.clone().addScaledVector(stem, 0.31).normalize()
    const left = base.clone().sub(across),
      right = base.clone().add(across)
    const end = tip.clone().add(across),
      start = tip.clone().sub(across)
    t.sprays.push([t.p.length / 3, variant])
    const tint = C(ink, 1.06 + t.r() * 0.292),
      low = C(ink, 0.609)
    t.v(left, n, low, 0.52)
    t.v(right, n, low, 0.52)
    t.v(end, light, tint, 1)
    t.v(left, n, low, 0.52)
    t.v(end, light, tint, 1)
    t.v(start, light, tint, 1)
  }
}

export function mapSprays(t, g) {
  if (!t.sprays) return
  const uv = new Float32Array(g.attributes.position.count * 2)
  for (const [idx, variant] of t.sprays) {
    const x = (variant % 2) * 0.5 + 0.012,
      y = Math.floor(variant / 2) * 0.5 + 0.012
    uv.set([x, y, x + 0.476, y, x + 0.476, y + 0.476, x, y, x + 0.476, y + 0.476, x, y + 0.476], idx * 2)
  }
  g.setAttribute('uv', new THREE.BufferAttribute(uv, 2))
}
