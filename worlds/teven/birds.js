import { CatmullRomCurve3, Vector3 } from 'three'
import { egret, egretGeometry, egretMaterial } from '../../src/engine/wildlife/egret.js'

// An illustrative flight across the second fairway towards the creek.
// Absolute heights include room for the power line and the forested ridge.
const course = new CatmullRomCurve3(
  [
    [-7, 19.6, 141],
    [16, 19.3, 105],
    [71, 26, 64],
    [137, 35, -30],
    [146, 62, -184],
    [162, 86, -281],
    [112, 99, -390],
    [-158, 104, -386],
    [-341, 105, -231],
    [-392, 103, 8],
    [-284, 90, 225],
    [-189, 66, 233],
    [-116, 42, 197],
    [-53, 24, 179],
    [-26, 21, 164],
  ].map((v) => new Vector3(...v)),
  true,
)
// Include every spline joint in the arc-length table. Interpolating over
// a joint between different length sections otherwise changes speed there.
course.arcLengthDivisions = course.points.length * 128
const speed = 10.87
const period = course.getLength() / speed
const sample = (t, p) => course.getPointAt(t / period - Math.floor(t / period), p)
const before = new Vector3(),
  after = new Vector3(),
  tangent = new Vector3()

export function flightPose(bird, time, index) {
  const t = time - 12 - index * (0.55 + 0.074 * Math.sin(0.73 * time))
  const d = 0.54
  const p = sample(t, bird.position)
  sample(t - d, before)
  sample(t + d, after)
  tangent.subVectors(after, before).normalize()
  const yaw = Math.atan2(tangent.x, tangent.z)
  const pitch = -Math.asin(tangent.y) * 0.68
  // Roll into a curve by the horizontal acceleration required to turn.
  const x = Math.cos(yaw),
    z = -Math.sin(yaw)
  const acceleration = after.add(before).addScaledVector(p, -2)
  const bank = -Math.atan((x * acceleration.x + z * acceleration.z) / (d * d * 9.81))
  bird.rotation.set(pitch, yaw, bank, 'YXZ')
  if (index) {
    const offset = 3.79 + 0.54 * Math.sin(t * 0.54)
    p.x += x * offset
    p.z += z * offset
    p.y += 1.54 + 0.37 * Math.sin(t * 0.71)
  }
}

export function waterbirds(W) {
  const geometry = egretGeometry(),
    material = egretMaterial()
  for (const i of [0, 1]) {
    const { bird, flap } = egret(geometry, material, i)
    W.scene.add(bird)
    W.tick.push(() => {
      flightPose(bird, W.time, i)
      flap(W.time)
    })
  }
}
