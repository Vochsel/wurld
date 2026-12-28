// The Rocketbox upper arm and forearm run down local +X. Both elbows
// flex about local -Z, including the mirrored rig. Construct both bones
// from one plane so reaching cannot twist the sleeve at the elbow.
import { Vector3, Matrix4, Quaternion, MathUtils } from 'three'

const shoulder = new Vector3(), target = new Vector3(), axis = new Vector3()
const across = new Vector3(), out = new Vector3(), pole = new Vector3(), bend = new Vector3()
const upper = new Vector3(), lower = new Vector3(), hinge = new Vector3(), normal = new Vector3()
const rotation = new Quaternion(), frame = new Matrix4()
const smooth = MathUtils.smoothstep

function align(W, index, direction) {
  normal.crossVectors(hinge, direction)
  rotation.setFromRotationMatrix(frame.makeBasis(direction, normal, hinge)).toArray(W, index * 4)
}

// Ease through the final few centimetres of reach. Hard clamping at full
// extension turns a small change in wrist speed into an elbow snap.
const limit = (d, end, width) => d < end - width ? d : end - width * Math.exp((end - width - d) / width)

export function solveArm(X, W, b, lengths, x, y, z, weight, swimPole, constrained = false) {
  if (weight <= 0) return
  const side = b === 15 ? 1 : -1
  const [a, c] = lengths
  shoulder.fromArray(X, b * 3)
  target.fromArray(X, (b + 2) * 3).lerp(axis.set(x, y, z), weight)
  axis.subVectors(target, shoulder)
  const d = axis.length()
  if (d < 1e-6) axis.set(0, -.8, .6)
  else axis.multiplyScalar(1 / d)
  const length = a + c
  const max = length * .9977, min = Math.sqrt(a*a + c*c - 2*a*c*.8660254)
  const reach = -limit(-limit(d, max, length * (constrained ? .009 : .041)), -min, length * .033)

  // Side comes from the arm's attachment, even as the wrist crosses the
  // chest. Use shoulder rotation with a small stable body-frame component.
  across.fromArray(X, 45).sub(out.fromArray(X, 75)).normalize()
  across.y = 0
  across.lerp(out.set(1, 0, 0), .54).normalize()
  if (swimPole) {
    // The swimmer's pole follows the phase of the catch and recovery.
    pole.fromArray(swimPole)
    pole.addScaledVector(axis, -pole.dot(axis))
  } else {
    const crossBody = smooth(-axis.dot(across) * side, -.12, .62)
    const raised = smooth(axis.y, -.16, .8)
    // Swing the down-and-out neutral bend from straight ahead to the
    // requested reach. Transport keeps its length even when reaching
    // straight to the side, where projecting a pole is singular.
    out.set(-across.z, 0, across.x)
    pole.set(0, -1, 0).addScaledVector(across, side * (.184 + .862 * crossBody + .61 * raised))
    const scale = -pole.dot(axis) / Math.max(.001, 1 + out.dot(axis))
    pole.addScaledVector(out, scale).addScaledVector(axis, scale)
    pole.addScaledVector(axis, -pole.dot(axis))
  }
  if (pole.lengthSq() < 1e-8) {
    pole.set(0, -1, -.46)
    pole.addScaledVector(axis, -pole.dot(axis))
  }
  pole.normalize()
  if (weight < 1) {
    // Transport the original hinge into the new plane for a continuous
    // hand-off from recorded motion, including a nearly straight arm.
    bend.set(0, 0, 1).applyQuaternion(rotation.fromArray(W, b * 4)).cross(axis)
    if (bend.lengthSq() > 1e-6) {
      bend.normalize()
      const angle = Math.atan2(axis.dot(hinge.crossVectors(bend, pole)), bend.dot(pole))
      pole.copy(bend).applyAxisAngle(axis, angle * smooth(weight, 0, 1))
    }
  }
  const along = (a*a - c*c + reach*reach) / (2 * reach)
  const radius = Math.sqrt(Math.max(0, a*a - along*along))
  upper.copy(axis).multiplyScalar(along).addScaledVector(pole, radius)
  lower.copy(axis).multiplyScalar(reach).sub(upper)
  target.copy(shoulder).add(upper).toArray(X, (b + 1) * 3)
  target.add(lower).toArray(X, (b + 2) * 3)
  hinge.crossVectors(axis, pole).normalize()
  align(W, b, upper.normalize())
  align(W, b + 1, lower.normalize())
}
