// Shoe dimensions differ even on actors using the same animation. Measure
// the *skinned* plantar surface, including vertices shared by shin, ankle
// and toes. The same inverse binds and 8-bit weights drive the GPU.
import { Matrix4, Quaternion, Vector3 } from 'three'

const rotation = new Quaternion()
const tilt = new Quaternion()
const vertical = new Vector3(0, 1, 0)
const normal = new Vector3()
const plane = new Float64Array(16)

function restOrientation(m, b) {
  const a = m.rest[b].inv
  const inverse = new Matrix4().set(...a, 0, 0, 0, 1)
  return new Quaternion().setFromRotationMatrix(inverse).normalize().invert()
}

export function shoes(m) {
  const soles = [6, 10].map((b) => ({
    b,
    points: [],
    ankle: restOrientation(m, b + 2),
    toe: new Quaternion().fromArray(m.rest[b + 3].q).normalize(),
  }))
  const p = m.pos,
    scale = m.hi.map((v, i) => (v - m.lo[i]) / 65535)
  for (let i = 0; i < m.kind.length; i++) {
    const y = m.lo[1] + p[i * 3 + 1] * scale[1]
    if (y > 0.245) continue
    // The first UV chart on the new last is the entire rubber outsole,
    // including the tread edge, heel rocker and toe spring.
    if (m.tailored && (m.kind[i] !== 4 || m.uv[i * 2] >= 4096)) continue
    const foot = soles[Math.floor((m.bone[i * 4] - 6) / 4)]
    if (!foot) continue
    const x = m.lo[0] + p[i * 3] * scale[0],
      z = m.lo[2] + p[i * 3 + 2] * scale[2]
    const at = foot.points.length
    for (let k = 0; k < 16; k++) foot.points.push(0)
    for (let j = i * 4; j < i * 4 + 4; j++) {
      const w = m.weight[j] / 255
      if (!w) continue
      const b = m.bone[j],
        f = at + (b - foot.b) * 4,
        a = m.rest[b].inv
      for (let k = 0; k < 3; k++) {
        const t = k * 4
        foot.points[f + k] = w * (a[t] * x + a[t + 1] * y + a[t + 2] * z + a[t + 3])
      }
      foot.points[f + 3] = w
    }
  }
  for (const sole of soles) sole.points = new Float32Array(sole.points)
  return soles
}

// Construct just the row of each skinning matrix that measures signed
// height above the supporting plane. No per-vertex allocation per frame.
export function clearance(sole, X, W, floor, dx, dz, dy = 1) {
  for (let b = sole.b, i = 0; i < 16; b++, i += 4) {
    const j = b * 4,
      x = W[j],
      y = W[j + 1],
      z = W[j + 2],
      w = W[j + 3]
    plane[i] = dy * 2 * (x * y + z * w) - dx * (1 - 2 * (y * y + z * z)) - dz * 2 * (x * z - y * w)
    plane[i + 1] = dy * (1 - 2 * (x * x + z * z)) - dx * 2 * (x * y - z * w) - dz * 2 * (y * z + x * w)
    plane[i + 2] = dy * 2 * (y * z - x * w) - dx * 2 * (x * z + y * w) - dz * (1 - 2 * (x * x + y * y))
    plane[i + 3] = dy * X[b * 3 + 1] - dx * X[b * 3] - dz * X[b * 3 + 2] - floor
  }
  const p = sole.points
  let min = Infinity
  for (let i = 0; i < p.length; i += 16) {
    let d = 0
    for (let j = 0; j < 16; j++) d += plane[j] * p[i + j]
    if (d < min) min = d
  }
  return min
}

// Return the soles to a relaxed, level pose as the hips settle. Keep
// their recorded heel strike, toe bend and toe-off through the walk.
export function plant(m, X, W, q, moveFoot, sit, high, walk, size, width, ground, planted = null, flight) {
  const seated = sit * (1 - high)
  let support = Infinity
  const anchors = planted ? [] : null
  let settlePelvis = 0
  for (const sole of m.soles) {
    const b = sole.b,
      a = (b + 2) * 3
    let floor = 0,
      dx = 0,
      dz = 0
    if (ground) {
      // The initial IK pass can fall short when the downhill leg is
      // straight. Sample the intended contact before lowering the pelvis.
      const anchor = planted?.[anchors.length]
      const x = (anchor?.[0] ?? X[a]) * width,
        z = ((anchor?.[1] ?? X[a + 2]) + 0.052) * width
      const h = ground(x, z),
        front = ground(x, z + 0.158 * width),
        back = ground(x, z - 0.158 * width)
      const side = ground(x + 0.063 * width, z),
        other = ground(x - 0.063 * width, z)
      // A wide or turned toe can reach the next tread before the ankle.
      // Use the shoe's corners as well as its centre on stepped surfaces.
      const w = 0.109 * width,
        f = 0.184 * width
      const a0 = ground(x - w, z + f),
        b0 = ground(x + w, z + f),
        c = ground(x - w, z - f),
        d = ground(x + w, z - f)
      const top = Math.max(h, front, back, side, other, a0, b0, c, d)
      const bottom = Math.min(h, front, back, side, other, a0, b0, c, d)
      // A continuous bank can rise several centimetres across one shoe.
      // Only use the upper tread if the corners disagree with the slope.
      const riseX = (side - other) / 0.126
      const riseZ = (front - back) / 0.316
      const across = riseX * 0.109,
        along = riseZ * 0.184
      const step =
        top - bottom > 0.043 &&
        Math.max(
          Math.abs(a0 - h + across - along),
          Math.abs(b0 - h - across - along),
          Math.abs(c - h + across + along),
          Math.abs(d - h - across + along),
        ) > 0.012
      if (step) floor = top / size
      else {
        dx = riseX / size
        dz = riseZ / size
        floor =
          Math.max(
            h,
            front - dz * 0.158 * size,
            back + dz * 0.158 * size,
            side - dx * 0.063 * size,
            other + dx * 0.063 * size,
          ) /
            size -
          dx * (x / width) -
          dz * (z / width)
        // Keep the recorded heel lift and toe angle relative to the
        // supporting surface on the steep shoulders of a tiered green.
        if (planted) {
          const amount = Math.min(1, Math.max(0, (Math.hypot(dx, dz) - 0.09) / 0.08))
          if (amount) {
            const i = (b + 2) * 4
            normal.set(-dx, 1, -dz).normalize()
            tilt.setFromUnitVectors(vertical, normal)
            rotation.fromArray(W, i)
            tilt.multiply(rotation)
            rotation.slerp(tilt, amount * amount * (3 - 2 * amount)).toArray(W, i)
            moveFoot(b, X[a], X[a + 1], X[a + 2], 0, true)
          }
        }
      }
    }
    if (seated > 0.001) {
      const i = (b + 2) * 4
      rotation
        .fromArray(W, i)
        .slerp(sole.ankle, 0.9 * seated)
        .toArray(W, i)
      rotation
        .fromArray(q, i + 4)
        .slerp(sole.toe, 0.9 * seated)
        .toArray(q, i + 4)
      // Rehang the toe from its newly rotated ankle.
      moveFoot(b, X[a], X[a + 1], X[a + 2], 0, true)
    }
    const gap = clearance(sole, X, W, floor, dx, dz)
    // Maintain the swing phase and allow feet to hang from high stools.
    // A planted shoe just clears the material and avoids z-fighting.
    const target = 0.0028 / size
    if (planted) {
      // A measured heel lift already includes ankle pitch. Anchor the
      // actual lowest point of the shoe. Settle the hips only as far as
      // required for both legs to reach their targets without stretching.
      const [tx, tz] = planted[anchors.length]
      const ty =
        X[a + 1] + target - gap + dx * (tx - X[a]) + dz * (tz - X[a + 2]) + (flight?.[anchors.length] || 0)
      const dx2 = tx - X[b * 3],
        dz2 = tz - X[b * 3 + 2]
      const reach = (m.shin[0] + m.shin[1]) * 0.996
      const limit = Math.sqrt(Math.max(0.01, reach * reach - dx2 * dx2 - dz2 * dz2))
      settlePelvis = Math.max(settlePelvis, X[b * 3 + 1] - ty - limit)
      anchors.push([b, tx, ty, tz])
      continue
    }
    const lift = Math.min(1, Math.max(0, (gap - 0.014) / 0.024))
    const swing = lift * lift * (3 - 2 * lift)
    const settle = seated + (1 - sit) * (1 - walk * swing)
    const correction = Math.max(target - gap, Math.max(-0.026, (target - gap) * settle))
    if (Math.abs(correction) < 0.00025) {
      support = Math.min(support, gap - target)
      continue
    }
    moveFoot(b, X[a], X[a + 1] + correction, X[a + 2], 1, true)
    const remaining = target - clearance(sole, X, W, floor, dx, dz)
    if (remaining > 0.00045) moveFoot(b, X[a], X[a + 1] + remaining + 0.0005, X[a + 2], 1, true)
    support = Math.min(support, -remaining)
  }
  if (planted) {
    for (let j = 1; j < X.length; j += 3) X[j] -= settlePelvis
    for (const [b, x, y, z] of anchors) moveFoot(b, x, y, z, 1, true)
  }
  // At the longest stride the planted leg can be fully extended. Follow
  // its heel down with the pelvis instead of lengthening either shin.
  if (walk > 0.01 && sit < 0.01 && support > 0.0002 && support < 0.022)
    for (let j = 1; j < X.length; j += 3) X[j] -= support * walk
}
