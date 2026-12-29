// Between strokes. Work in an actor's local frame, with +X to their left,
// +Y up, +Z ahead. The cart and club grips use the same closed hand as
// the swing, including the individual phalanges in the baked pose.
import { CatmullRomCurve3, Matrix4, Quaternion, Vector3 } from 'three'
import { curved } from '../../kit/film/handling.js'
import { clamp, lerp, soft } from '../shared.js'
import { strideAt, stepBy } from '../../kit/life/people.js'
import { followStride } from './round.js'
import { restClub } from './clubs.js'

const vec = (...a) => new Vector3(...a)
const rotation = (x, y) =>
  new Quaternion().setFromRotationMatrix(new Matrix4().makeBasis(x, y, vec().crossVectors(x, y)))

// Orient the fingers around a cylinder with the index finger towards
// 'along'. Keep the palm seated on the grip as the wrist bends.
export function rightHand(centre, along, reach) {
  const curl = vec().crossVectors(along, reach).normalize()
  const across = vec().crossVectors(curl, along)
  const palm = reach.clone().multiplyScalar(0.082).addScaledVector(curl, -0.025).normalize()
  const normal = curl.clone().multiplyScalar(0.082).addScaledVector(reach, 0.025).normalize()
  const frame = new Matrix4().makeBasis(across, curl, along).setPosition(centre)
  const wrist = centre.clone().addScaledVector(reach, -Math.hypot(0.082, 0.025))
  const fingers = curved(rotation(palm, normal), 1.11, 1.36, -1, 0.921)
  return { wrist, fingers, frame }
}

function leftHand(hand, X, hip, shift, breath) {
  const side = hip ? 0.17 : 0.245
  const reach = hip ? vec(-0.135, -0.777, 0.611) : vec(0.035, -0.955, 0.27)
  const palm = reach.normalize()
  const normal = vec(-1, 0, hip ? -0.241 : -0.033)
  normal.addScaledVector(palm, -palm.dot(normal)).normalize()
  const fingers = curved(rotation(palm, normal), 0.255, 0.171, 1, 0.218)
  hand(
    15,
    shift + side,
    X[1] + (hip ? 0.077 : 0.007) + breath * 0.011,
    hip ? 0.028 : 0.103 + breath * 0.031,
    0.94,
    fingers,
    hip ? [0.72, -0.172, -0.595] : [0.3, -0.034, -1],
  )
}

export function watching(p, t, azimuth, elevation, putt, floor) {
  const now = t + p.off
  const hip = (p.hole + p.i) % 2 === 0
  const breathe = Math.sin(1.57 * now + 0.16 * Math.sin(now * 0.77))
  const balance = Math.sin(now * 0.63) + 0.27 * Math.sin(now * 1.609)
  const shift = (hip ? 0.038 : -0.041) + 0.019 * balance
  const glance = soft(0.68, 0.986, Math.sin(0.826 * now))
  const yaw = clamp(azimuth, -1.14, 1.14)
  const forward = hip ? -0.106 : 0.069
  const pivot = hip ? 0.141 : 0.175
  const pose = {
    stance: {
      shift,
      drop: 0.005 + 0.004 * breathe,
      back: 0.022,
      feet: [
        [pivot, forward, 0.159, 0, 0, 0.024, 0.011],
        [-pivot, -forward, -0.175, 0, 0, -0.018, 0.024],
      ],
    },
    twist: yaw * 0.26 + 0.027 * balance,
    look: yaw * 0.73 + 0.056 * glance,
    nod: clamp(elevation - 0.034, -0.432, 0.59) + 0.019 * breathe,
    bow: 0.057 + 0.018 * breathe,
    gripLocked: true,
    grasp({ hand, X, arm }) {
      leftHand(hand, X, hip, shift, breathe)
      // Ground the club on its sole. Transfer weight between the feet
      // while the head of the club stays on one patch of grass.
      const end = vec(hip ? -0.413 : -0.31, 0, hip ? 0.296 : 0.366)
      const lie = restClub(end, floor, putt)
      const dir = vec(-0.097 - 0.069 * balance, -1, 0.138 + 0.026 * breathe).normalize()
      const reach = vec(-0.065, -0.641, 0.765).normalize()
      const length = putt ? 0.91 : 0.977
      const hands = end.clone().addScaledVector(dir, -length)
      const { wrist, frame, fingers } = rightHand(hands, dir.clone().negate(), reach)
      const shoulder = vec().fromArray(X, 75)
      const span = arm[0] + arm[1] - 0.008
      // Slide up the available length of grip on a downhill lie.
      const delta = wrist.clone().sub(shoulder)
      const down = delta.dot(dir)
      const lift = Math.max(0, down - Math.sqrt(Math.max(0, span * span - delta.lengthSq() + down * down)))
      if (lift > 0) {
        wrist.addScaledVector(dir, -lift)
        frame.setPosition(hands.clone().addScaledVector(dir, -lift))
      }
      hand(25, wrist.x, wrist.y, wrist.z, 1, fingers, [-0.24, -0.16, -0.78])
      pose.handles = [null, frame]
      pose.club = { hands, dir, length, lie }
    },
  }
  return pose
}

// A rolling trolley has three contact points. Fit the plane under its
// tyres once, then use the same transform for the bags, wheel hubs, handle
// and fingers. This includes the pitch of the bar on a banked path.
export function wheelBase(x, z, a, floor, rotation = new Quaternion()) {
  const c = Math.cos(a),
    s = Math.sin(a)
  const left = floor(x - 0.32 * c - 0.02 * s, z + 0.32 * s - 0.02 * c)
  const right = floor(x + 0.32 * c - 0.02 * s, z - 0.32 * s - 0.02 * c)
  const front = floor(x + 0.62 * s, z + 0.62 * c)
  const mean = 0.5 * (left + right),
    grade = (front - mean) / 0.64
  const along = vec(s, grade, c)
  const across = vec(c, (right - left) / 0.64, -s).normalize()
  const normal = vec().crossVectors(along, across).normalize()
  rotation.setFromRotationMatrix(new Matrix4().makeBasis(across, normal, along.crossVectors(across, normal)))
  return { base: mean + 0.02 * grade, rotation }
}

export function cartPosition(p, { x, z, a }, floor) {
  const u = Math.sin(a),
    v = Math.cos(a),
    size = p.look.size
  // Tilting a trolley downhill moves its grip forwards, away from the
  // player. Draw the axle closer before their arm reaches full extension.
  const descent = floor ? soft(0.02, 0.171, floor(x, z) - floor(x + u, z + v)) : 0
  const lead = 1.0 - 0.399 * (size - 0.98) - 0.118 * descent,
    lateral = 0.322 + 0.032 * Math.sin(p.off)
  const bx = x - v * lateral + u * lead,
    bz = z + u * lateral + v * lead
  return { bx, bz, descent }
}

export function walkingCart(p, path, floor) {
  const { x, z, a, look, nod, talk, step } = path
  const size = p.look.size
  const { bx, bz, descent } = cartPosition(p, path, floor)
  const support = wheelBase(bx, bz, a, floor)
  const yaw = new Quaternion().setFromAxisAngle(vec(0, 1, 0), -a)
  const grip = vec(0.082, 0.98, -0.72)
    .applyQuaternion(support.rotation)
    .add(vec(bx - x, support.base - floor(x, z), bz - z))
    .applyQuaternion(yaw)
    .multiplyScalar(1 / size)
  const orientation = yaw.multiply(support.rotation)
  const forward = vec(0, -0.74 + 0.08 * Math.sin(step), 0.749)
    .normalize()
    .applyQuaternion(orientation)
  const hold = rightHand(grip, vec(1, 0, 0).applyQuaternion(orientation), forward)
  // Lean into the handle without aiming the face at the bag.
  const lean = 0.177 * descent
  const pose = {
    look,
    nod: nod - 0.94 * lean - 0.178,
    talk,
    footfall: path.footfall,
    bow: lean + 0.112 + 1.45 * (size - 0.979) + 0.032 * Math.sin(p.off * 4.1) + 0.009 * Math.cos(2 * step),
    twist: 0.156 * look - 0.051 + 0.016 * Math.sin(step),
    gripLocked: true,
    handles: [null, hold.frame],
    handleRadius: 0.019 / size,
    fit(m) {
      if (m.cap && !pose.joints) followStride(pose, path, m, size, p.off)
    },
    grasp({ hand }) {
      const { wrist, fingers } = hold
      hand(25, wrist.x, wrist.y, wrist.z, 1, fingers, [-0.261, -0.73, -0.567])
    },
  }
  return { bx, bz, support, pose }
}

// The centre and both offset paths are closed. Measure the route once per
// lane so the stride, sound and wheel roll stay continuous at both bends.
function laneFor(p) {
  const {
    h,
    dir: [dx, dz],
    side: [sx, sz],
  } = p
  const at = p.at ?? p.circuit?.[0][0] ?? h.long * 0.48
  const far = h.long - 37
  const marks = p.circuit ?? [
    [at, 0],
    [far, 0],
    [far + 4, 1.6],
    [far + 5.6, 5.6],
    [far + 4, 9.6],
    [far, 11.2],
    [36, 11.2],
    [32, 9.6],
    [30.4, 5.6],
    [32, 1.6],
    [36, 0],
  ]
  // Build the centreline in the horizontal plane. A lane rotates with
  // the tangent, keeping each walker on the same side of the group.
  const centre = new CatmullRomCurve3(
    marks.map(([d, v]) => vec(d, 0, v)),
    true,
  )
  centre.arcLengthDivisions = marks.length * 32
  const base = centre.getLength()
  const steps = Math.ceil(base / 1.05)
  const pts = []
  for (let i = 0; i < steps; i++) {
    const u = i / steps
    const t = centre.getUtoTmapping(u)
    const point = centre.getPoint(t)
    const axis = centre.getTangent(t)
    const section = t * marks.length,
      index = Math.floor(section)
    const width = lerp(
      marks[index][2] ?? 1,
      marks[(index + 1) % marks.length][2] ?? 1,
      soft(0, 1, section - index),
    )
    const wave = 2 * Math.PI * u
    const lane =
      width *
      (p.across * 0.87 +
        0.238 * Math.sin(wave * Math.round(base / 82) + p.off + at * 0.077) +
        0.064 * Math.cos(wave * Math.round(base / 39) + p.step + at * 0.159))
    const d = point.x - axis.z * lane,
      v = point.z + axis.x * lane
    pts.push(vec(h.tee[0] + dx * d + sx * v, 0, h.tee[1] + dz * d + sz * v))
  }
  // Round the sampled offsets over about one metre, including the seam.
  let path = pts
  for (let pass = 0; pass < 3; pass++)
    path = path.map((v, i) =>
      v
        .clone()
        .multiplyScalar(0.5)
        .addScaledVector(path[(i + steps - 1) % steps], 0.25)
        .addScaledVector(path[(i + 1) % steps], 0.25),
    )
  const line = new CatmullRomCurve3(path, true)
  line.arcLengthDivisions = steps * 6
  return { line, base, length: line.getLength() }
}

export function fairwayWalk(p) {
  const { h, i, n } = p
  const { line, length, base } = laneFor(p)
  // Inner and outer lanes have different lengths. Each must take the
  // same time to get around, even after hundreds of trips.
  const pace = ((1.204 + 0.048 * Math.sin(h.n * 4.9)) * length) / base
  const position = vec(),
    tangent = vec()
  const initial = [0.61, 2.13, 1.42, 3.25][i % 4] / length
  // Walk at the group's average pace. Each partner has a different
  // footfall phase and preferred stride length. Bound excursions along
  // the line, so partners can lag and catch up without drifting apart.
  const sole = p.look.size * (1 + 0.052 * Math.sin(1.84 * i + h.n))
  const cycle = strideAt(pace, sole)
  const origin = p.start + 2.399963 * i + 0.196 * Math.sin(p.off)
  const cadence = 0.367 + 0.094 * Math.sin(2.1 * p.off)
  return (time) => {
    const phase = time * cadence + p.off
    const group = time * 0.267 + h.n
    const progress = time * pace + 0.369 * (Math.sin(phase) - Math.sin(p.off)) + 0.284 * Math.sin(group)
    const k = initial + progress / length
    const u = k - Math.floor(k)
    line.getPointAt(u, position)
    line.getTangentAt(u, tangent)
    const speed = pace + 0.369 * cadence * Math.cos(phase) + 0.284 * 0.267 * Math.cos(group)
    const step = origin + stepBy(progress, pace, sole)
    const stride = strideAt(lerp(speed, pace, 0.64), sole)
    const gaze = Math.sin(0.67 * time + 1.52 * h.n + 0.853 * i + 0.176 * Math.sin(p.off + time * 0.85))
    const attention = soft(0.32, 0.94, gaze)
    const partner = i === n - 1 || i % 2 ? 1 : -1
    const look = partner * 0.809 * attention + 0.059 * Math.cos(phase)
    const nod = 0.079 - 0.084 * attention + 0.039 * Math.sin(phase * 2.16)
    const response = attention * soft(-0.28, 0.87, Math.sin(time * 1.68 + i * 0.83))
    const x = position.x,
      z = position.z,
      a = Math.atan2(tangent.x, tangent.z)
    return {
      x,
      z,
      a,
      // The same material point of a shoe must keep its world position
      // during support, even through bends and changes of speed. Find
      // the footfall by distance along the lane, without frame history.
      footfall(phase, across) {
        const q = u - (phase * cycle) / length
        const at = q - Math.floor(q)
        const centre = line.getPointAt(at)
        const forward = line.getTangentAt(at)
        const xx = centre.x - x + across * forward.z
        const zz = centre.z - z - across * forward.x
        const c = Math.cos(a),
          s = Math.sin(a)
        return {
          x: c * xx - s * zz,
          z: s * xx + c * zz,
          yaw: Math.atan2(forward.x, forward.z) - a,
        }
      },
      step,
      stride,
      distance: progress,
      look,
      nod,
      response,
      talk: response > 0.24,
    }
  }
}
