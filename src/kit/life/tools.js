// Contact points are in model metres, measured from the origins in props.js.
// A contact on the handle and one in the palm must coincide *after* arm IK.
import { Euler, MathUtils, Matrix4, Quaternion, Vector3 } from 'three'

const v = (x, y, z) => new Vector3(x, y, z)
const turn = (x, y, z) => new Quaternion().setFromEuler(new Euler(x, y, z, 'YXZ'))
const orientation = (along, into) => {
  along.normalize()
  into.addScaledVector(along, -along.dot(into)).normalize()
  return new Quaternion().setFromRotationMatrix(new Matrix4().makeBasis(along, into, along.clone().cross(into)))
}
const palm = (side, pitch = 0, yaw = 0) =>
  turn(pitch, yaw, 0).multiply(orientation(v(0, 0, 1), v(-side, 0, 0)))
const hold = (side, item, q, contact, depth = .03, curl = .95) => ({
  bone: side === 1 ? 15 : 25, side, q, curl,
  point: contact.applyQuaternion(item),
  grasp: v(.084, depth, 0).applyQuaternion(q),
})

export function tools({ job, use, s, arm, bone, pose, prop, curved, own, W, amt=1 }) {
  const first = job?.hold?.[0] || job?.reach
  if (!first) return false
  const angle = item => turn(item.tilt || 0, item.spin || 0, item.roll || 0)
  const where = item => v(...item.at).multiplyScalar(1 / s)
  const grip = g => curved(g.q, g.curl, 1.23, -g.side, .82)
  const reach = (arm[0] + arm[1]) * .982
  function one(item, g, at = where(item), q = angle(item)) {
    const wrist = at.clone().add(g.point).sub(g.grasp)
    const solved = pose(g.bone, wrist, grip(g), use === 'pick' ? job.r : 1)
    if (!job.hold?.length) return
    const offset = g.grasp.sub(g.point)
    if (W && use === 'dry') {
      const turn = new Quaternion().fromArray(W,(g.bone+2)*4).multiply(g.q.clone().invert())
      offset.applyQuaternion(turn)
      q.premultiply(turn)
    }
    prop(item.name, solved.add(offset), q, item.size || 1, item.a)
  }
  function pair(item, at, q, grasps) {
    // First bring the *whole* bar or shaft within reach of both shoulders.
    // Solving two unrelated wrist clamps lets the ends slide in the hands.
    const points = grasps.map(g => ({
      g, delta: g.point.clone().sub(g.grasp), anchor: bone(g.bone),
    }))
    for (let i = 0; i < 4; i++) for (const { delta, anchor } of points) {
      const r = at.clone().add(delta).sub(anchor)
      const d = r.length()
      if (d > reach) at.addScaledVector(r, reach / d - 1)
    }
    for (const { g, delta } of points) pose(g.bone, delta.add(at), grip(g))
    prop(item.name, at, q, item.size || 1, item.a)
  }
  const q = angle(first)
  switch (use) {
    case 'coffee':
      one(first, hold(1, q, palm(1, .24, -.33), v(.066, .055, 0), .021))
      break
    case 'dry': {
      // Both handles run across the palm, not through it. Let the
      // forearm roll with the brush as it rounds the crown.
      const brush = job.hold[1], b = angle(brush)
      const across = (axis, forward) => {
        forward.projectOnPlane(axis)
        return orientation(forward,axis.cross(forward))
      }
      const right = across(v(0,.13,.02).normalize().applyQuaternion(q),v(.37,.23,1))
      const left = across(v(0,1,0).applyQuaternion(b),v(-.24,.26,1))
      one(first, hold(-1, q, right, v(0, -.081, -.041), .031, 1.09))
      one(brush, hold(1, b, left, v(0, .055, 0), .025, 1.194))
      break
    }
    case 'pick':
      one(first, hold(-1, q, palm(-1, -.15, .27), v(0, .065, 0), .041, .65))
      break
    case 'cook':
      one(first, hold(-1, q, palm(-1, .18, .13), v(0, .055, .248)))
      break
    case 'plate':
      one(first, hold(-1, q, palm(-1, .32, .36), v(0, -.005, .024), .024))
      break
    case 'buffet': {
      const [plate, food, tongs] = job.hold
      const up = orientation(v(0, 0, 1), v(0, 1, 0))
      const place = where(plate)
      const offset = v(-.025, .029, .08)
      const hand = pose(15, place.sub(offset), curved(up, .05, .085, -1, .14))
      const centre = hand.add(offset)
      prop(plate.name, centre, q)
      prop(food.name, centre.clone().add(v(0, .012, 0)), q, food.size)
      one(tongs, hold(-1, angle(tongs), palm(-1, .23, .33), v(0, -.003, .029), .024))
      break
    }
    case 'water':
      one(first, hold(-1, q, palm(-1, .75, .12), v(0, .002, -.01), .025))
      break
    case 'sweep':
      pair(first, where(first), q, [1, -1].map(d =>
        hold(d, q, palm(d, d > 0 ? .02 : .51, -d * .38), v(0, d === 1 ? .21 : -.133, 0), .028)))
      break
    case 'mirror':
      pair(first, where(first), q, [1, -1].map(d =>
        hold(d, q, palm(d, -.38, -d * .33), v(.161 * d, .013, 0), .025, .73)))
      break
    case 'curl': {
      // Rotate each forearm around a quiet elbow. Alternating curls
      // accelerate in the middle and settle at each end of the lift.
      for (const d of [1, -1]) {
        const item = job.hold[d > 0 ? 0 : 1]
        const a = 1.44 - d * 1.18 * Math.cos(2 * Math.PI * own / 3)
        const forward = v(0, -Math.cos(a), Math.sin(a))
        const face = orientation(forward, v(0, Math.sin(a), Math.cos(a)))
        const g = hold(d, q, face, v(), .033)
        const wrist = bone(g.bone).add(v(d * .043, -arm[0] * .975, .042)).addScaledVector(forward, arm[1])
        one(item, g, wrist.add(g.grasp))
      }
      break
    }
    case 'press': {
      // Pick up at thigh level, rotate into a front rack, then press.
      // Reverse those stages even when interrupted at full extension.
      const rack = MathUtils.smoothstep(amt,.39,.685)
      const lift = (first.at[1]-1.39)*2*MathUtils.smoothstep(amt,.644,1)
      const centre = bone(15).add(bone(25)).multiplyScalar(.5)
      const y = .023+lift*(reach-.011)-(1-rack)*reach*.85
      const z = .25+.131*Math.sin(rack*Math.PI)-.158*MathUtils.smoothstep(lift,.36,1)
      centre.add(v(0,y,z))
      const a=-.895+2.545*rack
      const face = orientation(v(0,Math.sin(a),Math.cos(a)),v(0,-Math.cos(a),Math.sin(a)))
      pair(first, centre, q, [1, -1].map(d => hold(d, q, face, v(.328 * d, 0, 0), .034)))
      break
    }
    case 'swing': {
      const centre = where(first)
      const face = orientation(v(0, -.82 + first.tilt * -.74, .68), v(0, -.5, -.95))
      pair(first, centre, q, [1, -1].map(d =>
        hold(d, q, face, v(d * .036, .256, 0), .031)))
      break
    }
    default: return false
  }
  return true
}
