// Poses in unscaled skeleton space. X points to the actor's left, Z forward.
// Rocketbox uses +X along the palm and +Y into a grasp. Fingers bend about Z.
import { Euler, Matrix4, Quaternion, Vector3 } from 'three'
import { tools } from '../life/tools.js'
import { ACT } from '../life/people.js'

const v = (x, y, z) => new Vector3(x, y, z)
const rot = (x, y, z) => new Quaternion().setFromEuler(new Euler(x, y, z, 'YXZ'))
const basis = (length, normal) =>
  new Quaternion().setFromRotationMatrix(new Matrix4().makeBasis(length, normal, length.clone().cross(normal)))
const ramp = (x, a = 0, b = 1) => {
  const u = Math.max(0, Math.min(1, (x - a) / (b - a)))
  return u * u * (3 - 2 * u)
}
export const curved = (orient, first, second, side = 1, thumb = 0.62) => [
  orient,
  rot(0, -side * 0.47, thumb),
  rot(0, side * 0.24, 0.63),
  rot(0, 0, first),
  rot(0, 0, second),
  rot(0, 0, first + 0.045),
  rot(0, 0, second + 0.05),
]
const flat = (sign) => [
  basis(v(0, 0, 1), v(0, sign, 0)),
  rot(0, -0.46, 0.08),
  rot(0, 0.17, 0.19),
  rot(0, -0.1, 0.045),
  rot(0, 0, 0.08),
  rot(0, 0.06, 0.04),
  rot(0, 0, 0.078),
]
const palmUp = flat(1), palmDown = flat(-1)
// Cup the base under the fingers, with room for the shirt cuff behind
// the wrist. Extend the two finger chains back towards horizontal.
palmUp[0].premultiply(rot(-.34,0,0))
palmUp[3] = rot(0,-.1,-.16)
palmUp[4] = rot(0,0,-.055)
palmUp[5] = rot(0,.06,-.16)
palmUp[6] = rot(0,0,-.055)
const thin = new Set(['martini', 'red', 'white', 'empty', 'spritz'])
const fingerFood = new Set(['croissant', 'doughnut', 'muffin', 'pizza'])
const sizes = {
  beer: [0.15, 0.07, 0.035],
  red: [0.195, 0.061, 0.004],
  white: [0.195, 0.061, 0.004],
  martini: [0.17, 0.063, 0.004],
  spritz: [0.181, 0.062, 0.004],
  water: [0.28, 0.115, 0.041],
  paper_cup: [0.116, 0.055, 0.034],
  flat_white: [0.063, 0.033, 0.038],
  juice: [0.13, 0.064, 0.035],
  tumbler: [0.09, 0.05, 0.033],
  latte: [0.096, 0.048, 0.034],
}
const noRotation = new Quaternion()
const along = v(0, 0, 1)

// The index finger curls over the edge, the thumb rests on the near face.
// The wrist sits below that contact so its bend follows the forearm.
function edgeGrip(centre, width, d, up, back, low, angle) {
  const dir = back
    .clone()
    .multiplyScalar(0.85)
    .add(v(-d * 0.5268, 0, 0))
    .normalize()
  const normal = back
    .clone()
    .multiplyScalar(-0.5268)
    .add(v(-d * 0.85, 0, 0))
    .normalize()
  dir.multiplyScalar(Math.cos(angle)).addScaledVector(up, Math.sin(angle))
  const target = centre
    .clone()
    .add(v(d * width, 0, 0))
    .addScaledVector(up, -low)
    .addScaledVector(back, 0.014)
    .addScaledVector(dir, -0.094)
  return { b: d === 1 ? 15 : 25, target, grip: curved(basis(dir, normal), 0.72, 0.65, -d, 1.04) }
}
export function handling({ act, amt, own, beat, sit, salon, s, wide=1, X, W, arm, knuckles = .022, hand, place, drink, food, load, cupCol, job, use }) {
  if (salon && sit > .01 && act === ACT.rest) {
    // Keep the wrists on the arm pads as the back of the chair tilts.
    const rinse = salon === 'basin', weight = ramp(sit,.24,.93)
    for (const d of [1,-1]) {
      const palm = rot(.028,-.116*d,-.143*d).multiply(palmDown[0])
      const grip = curved(palm,.12,.155,-d,.4)
      const z = (rinse ? -.067 : .018)+.009*Math.sin(own*.69+d)
      hand(d>0 ? 15 : 25,.296*d/(s*wide),(rinse ? .62 : .655)/s+.036,z/(s*wide),
        weight,grip,[d*.383,-.72,-.62])
    }
    return []
  }
  if (place && !place.low && sit > 0.01 && (act === ACT.talk || act === ACT.rest)) {
    // Counter stools and dining chairs have different work heights.
    // Rest the palms at the near edge of the table between gestures.
    const weight = ramp(sit, 0.28, 0.89) * ramp(amt, 0, 0.471)
    const desk = place.y / s
    const t = own * 1.739 + 0.53 * Math.sin(own * 1.84)
    const emphasis = act === ACT.talk ? ramp(Math.sin(t), -0.35, 0.856) : 0
    for (const d of [1, -1]) {
      const speak = emphasis * (d > 0 ? 0.31 : 1)
      const x = d * (0.188 + 0.023 * Math.sin(own * 0.83 + d) + 0.036 * speak)
      const z = Math.min(0.331, Math.max(0.248, place.d / s - 0.171)) - 0.069 * speak
      const y = desk + 0.046 + speak * (0.104 + 0.043 * Math.cos(t * 4.41))
      const face = rot(-0.48 * speak, -0.207 * d, -1.31 * speak * d).multiply(palmDown[0])
      hand(d > 0 ? 15 : 25, x, y, z, weight, curved(face, 0.078 + speak * 0.233, 0.069 + speak * 0.116, -d, 0.283))
    }
    return []
  }
  if (act === ACT.bike) {
    // Shorter arms naturally take the closer end of each grip.
    const weight = ramp(amt,0,.92)
    const span = ramp((arm[0]+arm[1])*s,.475,.566)
    const reach = .527+.103*span
    for (const d of [-1,1]) {
      const grip = curved(palmDown[0],1.27,1.16,-d,.84)
      hand(d>0 ? 15 : 25,d*(.27-.1*reach)/(s*wide),(1.09+.1*reach)/s+.034,reach/(s*wide)-.075,weight,grip)
    }
    return []
  }
  if (act !== ACT.menu && act !== ACT.tray && act !== ACT.drink && act !== ACT.phone && act !== ACT.eat && act !== ACT.use) return
  const bone = (i) => new Vector3().fromArray(X, i * 3)
  const styling = use === 'dry' || use === 'wash'
  const weight = ramp(amt, 0, act === ACT.phone ? .835 : styling ? .794 : .395)
  const props = []
  const prop = (name, at, q = noRotation, scale = 1, a) => props.push({ name, at, q, scale, a })
  // Use the solved wrist as the anchor, including at the reach limit.
  const pose = (b, wrist, grip, strength = 1) => {
    // Lift the dryer and brush in an arc clear of the shoulder, then
    // draw them back to the head. Retrace that arc when lowering them.
    if (styling) wrist.z += .39*(1-weight)
    hand(b, wrist.x, wrist.y, wrist.z, weight * strength, grip)
    return bone(b + 2)
  }
  const head = bone(5)
  // The head bone's X axis is up, Y forward and Z across the face.
  // Follow its pitch and yaw rather than a fixed point above the neck.
  const face = W && new Quaternion().fromArray(W, 5 * 4)
  const lip = head.clone().add(face ? v(.037, .128, 0).applyQuaternion(face) : v(0, .041, .104))
  const table = place?.y / s
  const cycle = (own / 6.4) % 1
  if (act === ACT.menu && place) {
    // The printed side faces the reader. Both thumbs stay on that face,
    // with the fingertips hooked over the opposite side of the sheet.
    const tip = 1.113 + 0.047 * Math.sin(0.92 * own)
    const page = v(0, Math.sin(tip), Math.cos(tip)),
      back = v(0, -page.z, page.y)
    const centre = v(0.009 * Math.sin(own * 0.64), Math.max(X[10] + 0.044, table + 0.179), Math.min(place.d / s + 0.024, X[11] + 0.348))
    const wrists = [1, -1].map((d) => edgeGrip(centre, 0.105, d, page, back, 0.061, 0.72))
    // Pull the whole card closer if either elbow is about to straighten.
    for (const { b, target } of wrists) {
      const shoulder = bone(b)
      const max = Math.sqrt(Math.max(0, ((arm[0] + arm[1]) * 0.984) ** 2 - (target.x - shoulder.x) ** 2 - (target.y - shoulder.y) ** 2))
      const excess = Math.max(0, target.z - shoulder.z - max)
      centre.z -= excess
      for (const other of wrists) other.target.z -= excess
    }
    for (const { b, target, grip } of wrists) pose(b, target, grip)
    prop('hand_menu', centre, rot(tip, Math.PI, 0))
  } else if (act === ACT.tray) {
    const palm = pose(25, v(-0.191, 1.208 + 0.012 * Math.cos(own * 2.5), 0.326), palmUp)
    // The index and middle finger roots also give us a size reference
    // for the supporting pad. Keep the underside on it across hand sizes.
    const thickness = .033 + Math.min(.003,Math.max(-.003,knuckles-.022))
    const shelf = palm.add(v(.122,thickness,0).applyQuaternion(palmUp[0]))
    prop('tray', shelf)
    const loaded = (load?.food || load?.plate) && load?.drink
    if (load?.food || load?.plate) {
      const plate = shelf.clone().add(v(loaded ? 0.042 : 0, 0.01, 0))
      prop('plate', plate)
      if (load.food) prop(load.food, plate.clone().add(v(0, 0.011, 0)))
    }
    if (load?.drink) prop(load.drink, shelf.clone().add(v(loaded ? -0.132 : 0, 0.01, loaded ? 0.036 : 0)))
  } else if (act === ACT.drink) {
    const [height, handle, radius] = sizes[drink] || sizes.tumbler
    const stem = thin.has(drink)
    const up = ramp(cycle, 0.145, 0.381) * (1 - ramp(cycle, 0.62, 0.841)) * ramp(amt, 0.39, 0.94)
    const tip = ramp(cycle, 0.342, 0.502) * (1 - ramp(cycle, 0.586, 0.735)) * ramp(amt, 0.65, 1)
    const tilt = rot(-tip * (stem ? 0.86 : 0.667), 0, 0)
    // Turn the grasp around the stem as the glass rises. Keep the rim
    // on the lips, and the fingers pointing in along the forearm.
    const grasp = tilt.clone().multiply(rot(0, .19 + up * 1.13, 0))
    const palm = grasp.clone().multiply(basis(along, v(1, 0, 0)))
    const grip = curved(palm, stem ? 1.15 : 0.565, stem ? 1.27 : 1.02, 1, stem ? 0.98 : 0.57)
    const centre = place ? v(food ? -0.2 : -0.12, table + 0.005, place.d / s + (food ? 0.05 : 0)) : v(-0.153, X[1] + 0.157, 0.369)
    if (place) centre.y += ramp(amt, 0.4, 0.82) * (place.low ? 0.17 : 0.047)
    const rim = lip.clone().sub(v(0, height, -(stem ? 0.031 : 0.034)).applyQuaternion(tilt))
    centre.lerp(rim, up)
    centre.y += 0.047 * Math.sin(Math.PI * up)
    // At mid-grasp the wrist lies a palm's length behind the vessel.
    const offset = v(-(0.019 + radius), handle, -0.089).applyQuaternion(grasp)
    const wrist = pose(25, centre.clone().add(offset), grip)
    prop(drink === 'flat_white' ? 'hand_cup' : drink, wrist.sub(offset), tilt, 1, cupCol)
  } else if (act === ACT.phone || (use === 'order' && job?.pay > 0)) {
    const call = act === ACT.phone && (beat * 3.7) % 1 > 0.72 && !sit
    if (call) {
      const centre = head.clone().add(face ? v(.072, .043, -.091).applyQuaternion(face) : v(-0.11, 0.075, 0.024))
      const delta = v(-0.027, -0.093, 0.004)
      // A straight interpolation from pocket to ear passes through the
      // shoulder. Sweep out in front before folding back toward the cheek.
      const grip = curved(basis(v(0,1,0),v(1,0,0)),.49,.33)
      const target = centre.add(delta).addScaledVector(v(-.224,0,.766),1-weight)
      const wrist = pose(25,target,grip)
      const turn = W ? new Quaternion().fromArray(W,27*4).multiply(grip[0].clone().invert()) : new Quaternion()
      prop('phone',wrist.sub(delta.applyQuaternion(turn)),turn.multiply(rot(-.046,Math.PI/2,.01)))
    } else {
      const centre = v(-0.087 + 0.01 * Math.sin(own), head.y - 0.216, 0.274)
      const angle = 0.581 + 0.029 * Math.sin(own * 1.07)
      const page = v(0, Math.cos(angle), Math.sin(angle)),
        back = v(0, -page.z, page.y)
      const { target, grip } = edgeGrip(centre, 0.034, -1, page, back, 0.019, 1.012)
      const swipe = ramp(Math.sin(own * 3.67 + 0.21 * Math.cos(own * 4.2)), 0.29, 0.961)
      grip[1].multiply(rot(0.09 * swipe, 0.138 * swipe, 0.16 * swipe))
      grip[2].multiply(rot(-0.18 * swipe, 0.08 * swipe, -0.316 * swipe))
      const paying = use === 'order'
      const wrist = pose(25, target, grip, paying ? ramp(job.pay, 0, .88) : 1)
      if (paying && job.pay <= .4) return props
      const turn = W ? new Quaternion().fromArray(W,27*4).multiply(grip[0].clone().invert()) : new Quaternion()
      prop('phone',wrist.add(centre.sub(target).applyQuaternion(turn)),turn.multiply(rot(-angle,Math.PI,0)))
    }
  } else if (use === 'wash') {
    for (const d of [1,-1]) {
      const wrist = v(...(d===1 ? job.L : job.R)).multiplyScalar(1/s)
      const palm = rot(-.18,-.16*d,-.62*d).multiply(palmDown[0])
      pose(d===1 ? 15 : 25,wrist,curved(palm,.338,.279,-d,.524))
    }
  } else if (use === 'massage') {
    for (const d of [1,-1]) {
      const goal = v(...(d===1 ? job.L : job.R)).multiplyScalar(1/s)
      const palm = rot(.143,-.21*d,.04*d).multiply(palmDown[0])
      pose(d===1 ? 15 : 25,goal,curved(palm,.077,.12,-d,.42))
    }
  } else if (act === ACT.eat && place && food) {
    const t = (own / (5.2 + beat * 0.4)) % 1
    const rise = ramp(t, 0.285, 0.5) * (1 - ramp(t, 0.604, 0.79))
    const aim = v(0.018 + 0.024 * Math.sin(own * 1.4), table + 0.04 + 0.008 * Math.sin(own * 9), place.d / s)
    aim.lerp(lip, rise)
    aim.y += 0.042 * Math.sin(Math.PI * rise)
    if (fingerFood.has(food)) {
      const centre = aim.add(v(-0.021, 0.034 - 0.041 * rise, 0.056 * rise))
      const turn = rot(-.21 * rise, .13 + rise * 1.08, 0)
      const offset = v(-0.045, 0.003, -0.081).applyQuaternion(turn)
      const wrist = pose(25, centre.add(offset), curved(turn.multiply(basis(along, v(1, 0, 0))), 0.65, 1.06))
      prop(food, wrist.sub(offset), noRotation, food === 'pizza' ? 0.49 : 0.69)
    } else {
      // The tine tips travel from plate to lips. The handle rests in the
      // web of the thumb, never detached from the solved grip.
      const direction = v(0.74, -0.684 + 1.004 * rise, 0.52 - 1.034 * rise).normalize()
      const q = new Quaternion().setFromUnitVectors(along, direction)
      const shaft = rot(-0.158 - 0.18 * rise, 0.33 + 0.74 * rise, 0).multiply(basis(along, v(1, 0, 0)))
      const offset = v(0.086, 0.022, 0.013).applyQuaternion(shaft)
      const wrist = pose(25, aim.addScaledVector(direction, -0.128).sub(offset), curved(shaft, 1.17, 1.19, 1, 0.98))
      const origin = wrist.add(offset).addScaledVector(direction, -0.042)
      prop('hand_fork', origin, q)
      const bite = ramp(t, 0.251, 0.312) * (1 - ramp(t, 0.508, 0.618))
      if (bite > 0.015) prop('morsel', origin.clone().addScaledVector(direction, 0.158), q, bite)
    }
    pose(15, v(0.164, table + 0.046, Math.min(0.305, place.d / s - 0.125)), palmDown)
  } else if (use === 'wipe' && job?.R) {
    const target = v(...job.R).multiplyScalar(1 / s)
    target.y = (job.hold[0].at[1] + 0.052) / s
    const wrist = pose(25, target, palmDown)
    prop('cloth', wrist.add(v(0, -0.052, 0.077)))
  } else if ((use === 'shake' || use === 'pull') && job?.hold?.length) {
    const item = job.hold[0],
      q = rot(item.tilt || 0, item.spin || 0, item.roll || 0)
    const shake = use === 'shake'
    const right = q.clone().multiply(rot(0, shake ? .66 : .38, 0)).multiply(basis(along, v(1, 0, 0)))
    const left = q.clone().multiply(rot(0, -.85, 0)).multiply(basis(along, v(-1, 0, 0)))
    // Tilt the palm towards the lid while the body of the tin tips away.
    // Both anchors remain on the cylinder axis as the fingers close.
    if (shake) {
      right.multiply(rot(0, -.48 - .52 * item.tilt, 0))
      left.multiply(rot(0, .44, 0))
    }
    const handle = v(0, shake ? .106 : .07, 0).applyQuaternion(q)
      .sub(v(.088, .055, 0).applyQuaternion(right))
    const wrist = pose(25, v(...item.at).multiplyScalar(1 / s).add(handle), curved(right, .57, 1.04))
    const centre = wrist.sub(handle)
    prop(item.name, centre, q)
    if (shake) {
      const lid = centre.clone().add(v(0, .204, 0).applyQuaternion(q)).sub(v(.084, .053, 0).applyQuaternion(left))
      pose(15, lid, curved(left, .83, 1.03, -1))
    }
  } else if (!tools({ job, use, s, arm, bone, pose, prop, curved, own, W, amt })) return
  return props
}
