// Exercise the real pose evaluator and packed skins in Node. Only the bitmap
// decoder and fetching the local assets need browser substitutes.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { Scene, Vector3, Quaternion, Matrix4, Line3, Ray } from 'three'
import { people, ACT, outfit } from '../src/kit/life/people.js'
import { clearance } from '../src/kit/life/footing.js'
import { dice } from '../src/engine/shared.js'
import { celebrate } from '../src/engine/players/round.js'
import { watching } from '../src/engine/players/company.js'
import { span, hasChip } from '../src/engine/players/mocap.js'
import { IMPACT, strokePose, radius, teedCentre } from '../src/engine/swing.js'

const v = (...xyz) => new Vector3(...xyz)
const planes = [15, 16, 25, 26]

// Make the shader's four-weight transform measurable. Partition the two
// sleeves and bare arms at the elbow. The fingers interlock on purpose.
function surfaces(m) {
  const vertices = Object.fromEntries(planes.map((b) => [b, []]))
  const [bone] = m.lists.bone,
    [weight] = m.lists.weight
  for (let i = 0; i < m.kind.length; i++) {
    let b = m.bone[4 * i]
    const [grasp] = m.lists.held
    const g = 4 * i,
      grip = grasp[g + 3] / 32767
    if ((b === 17 || b === 27) && grip === 0) b--
    if (m.kind[i] > 1 || !vertices[b]) continue
    const [x, y, z] = m.lo.map((lo, j) => lo + ((m.hi[j] - lo) * m.pos[3 * i + j]) / 65535)
    const held = [0, 1, 2].map((j) => (0.256 * grasp[g + j]) / 32767)
    vertices[b].push({ i: g, x, y, z, grip, held })
  }
  const positions = Object.fromEntries(planes.map((b) => [b, new Float32Array(vertices[b].length * 3)]))
  return (rows) => {
    for (const b of planes) {
      const dst = positions[b]
      let n = 0
      for (const { i, x, y, z, grip, held } of vertices[b]) {
        let X = 0,
          Y = 0,
          Z = 0
        for (let j = i; j < i + 4 && weight[j]; j++) {
          const s = 12 * bone[j],
            w = weight[j] / 255
          X += w * (rows[s] * x + rows[s + 1] * y + rows[s + 2] * z + rows[s + 3])
          Y += w * (rows[s + 4] * x + rows[s + 5] * y + rows[s + 6] * z + rows[s + 7])
          Z += w * (rows[s + 8] * x + rows[s + 9] * y + rows[s + 10] * z + rows[s + 11])
        }
        if (grip > 0) {
          const s = b < 20 ? 480 : 492
          const [u, v, w] = held
          X += grip * (rows[s] * u + rows[s + 1] * v + rows[s + 2] * w + rows[s + 3] - X)
          Y += grip * (rows[s + 4] * u + rows[s + 5] * v + rows[s + 6] * w + rows[s + 7] - Y)
          Z += grip * (rows[s + 8] * u + rows[s + 9] * v + rows[s + 10] * w + rows[s + 11] - Z)
        }
        dst[n++] = X
        dst[n++] = Y
        dst[n++] = Z
      }
    }
    return positions
  }
}
function support(points, n) {
  let max = -Infinity,
    index = 0
  for (let i = 0; i < points.length; i += 3) {
    const d = n.x * points[i] + n.y * points[i + 1] + n.z * points[i + 2]
    if (d > max) {
      max = d
      index = i
    }
  }
  return v().fromArray(points, index)
}
function separation(a, b, left, right) {
  // The shortest segment between the axes is a candidate plane normal.
  const l = v(),
    r = v()
  new Ray(a.start, a.delta(v()).normalize()).distanceSqToSegment(b.start, b.end, l, r)
  if (l.distanceTo(a.start) > a.distance()) {
    l.copy(a.end)
    b.closestPointToPoint(l, true, r)
  }
  const n = l.sub(r)
  const gap = n.length()
  // The forearms taper. If the first axis doesn't separate their convex
  // hulls, move the normal toward the nearest pair of support vertices.
  let skin = -Infinity
  for (let i = 0; i < 24; i++) {
    const direction = n.clone().normalize()
    const distance = support(left, direction.clone().negate()).sub(support(right, direction))
    skin = Math.max(skin, direction.dot(distance))
    if (skin > 0.012) break
    const delta = distance.sub(n)
    n.addScaledVector(delta, Math.min(1, -n.dot(delta) / (delta.lengthSq() || 1)))
  }
  return { gap, skin }
}

function rig(t, inspect) {
  t.mock.method(globalThis, 'fetch', async (url) => new Response(readFileSync('public' + url)))
  const decode = globalThis.createImageBitmap
  globalThis.createImageBitmap = async () => ({})
  t.after(() => {
    if (decode) globalThis.createImageBitmap = decode
    else delete globalThis.createImageBitmap
  })

  const film = {
    onPose(p, m, data, i, lod, X, W) {
      inspect(m, data.subarray(i), X, W)
    },
  }
  return people(new Scene(), (x) => x, { max: 2, film })
}

async function drawPose(cast, p, ground, pose) {
  do {
    cast.begin(() => 2)
    cast.draw(p, 0, 0, 0, 0, { ground, act: ACT.use, amt: 1, use: { use: 'golf', pose } })
    cast.end()
    assert.deepEqual(cast.failed || [], [])
    if (cast.waiting) await new Promise((resolve) => setImmediate(resolve))
  } while (!pose.club)
}

test('the first driver takes the club back in three beats and strikes in one', async (t) => {
  const cast = rig(t, () => {})
  const p = { look: { ...outfit(dice(27)), id: 'Fairway_01', size: 1, wide: 1 } }
  const path = new Map()
  // Measure the head of the fitted club after both arms have been solved.
  const hz = 240
  for (let i = -312; i <= 84; i++) {
    cast.clock.value = IMPACT + i / hz
    const pose = strokePose(cast.clock.value, false, 0.906, teedCentre, 'drive')
    await drawPose(cast, p, () => 0, pose)
    const { hands, dir, length } = pose.club
    path.set(i, hands.clone().addScaledVector(dir, length))
  }
  const speed = (i) => path.get(i).distanceTo(path.get(i - 1)) * hz
  const frames = [...path.keys()]
  const start = frames.find((i) => i > -312 && speed(i) > 0.35)
  const top = frames.filter((i) => i < 0).reduce((a, b) => (path.get(a).x > path.get(b).x ? a : b))
  assert(Math.abs(top / hz + 0.3) < 0.015)
  assert(Math.abs((start - top) / top - 3) < 0.17)
  assert(path.get(0).distanceTo(v(0, teedCentre, 0.906)) < 1e-5)
  assert(speed(0) > 34 && speed(0) < 38)
  assert(speed(0) > speed(-24) && speed(1) > 30)
  assert(path.get(72).y > 2.6, 'the club did not reach the high finish')
})

// Typical grades at the first, third, fifth, seventh, eighth and ninth.
const cases = [
  ['64_01', 1],
  ['64_01', 2],
  ['64_01', 6],
  ['64_08', 6],
  ['64_08', 2],
  ['64_08', 3],
  ['64_12', 6, 0.056, -0.017],
  ['64_15', 2, -0.023, 0.091],
  ['64_15', 3, 0.006, -0.016],
  ['64_12', 5, -0.017, -0.013],
  ...(hasChip ? [['chip', 2, 0.016, 0.087]] : []),
  ['drive', 1],
  ['full', 3],
  ['pitch', 2, 0.016, 0.087],
  ['putt', 3, 0.006, -0.016],
]
test('recorded golf strokes keep both arms separate, both soles planted and the grip on the club', async (t) => {
  let pose, inspect
  const cast = rig(t, (...args) => inspect(...args))
  const rng = dice(27)
  for (const [key, id, slopeX = 0, slopeZ = 0] of cases) {
    const putt = key === '64_12' || key === '64_15' || key === 'putt',
      chip = key === 'chip' || key === 'pitch'
    const offset = chip ? 0.746 : putt ? 0.64 : 0.906
    const ground = (x, z) => slopeX * x + slopeZ * z
    const height = ground(0, offset) + (chip || putt ? radius : teedCentre)
    const p = { look: { ...outfit(rng), id: 'Fairway_0' + id, size: 1, wide: 1 } }
    const start = key === 'chip' ? IMPACT - span(key).contact : 0,
      period = key === 'chip' ? span(key).seconds : putt ? 11 : 10.5
    let frame, skin, first, last, length, initial, final
    const worst = {},
      previous = new Map()
    const measure = (k, val) => {
      assert.ok(Number.isFinite(val), k)
      if (!worst[k] || worst[k][0] < val) worst[k] = [val, frame]
    }
    inspect = (m, rows, X, W) => {
      const point = (k) => v().fromArray(X, 3 * k)
      const line = (b) => new Line3(point(b), point(b + 1))
      // A side view can hide one shin behind the other. Check the actual
      // centre spacing and keep the lead knee on its side of the stance.
      const lead = point(7),
        trail = point(11)
      measure('knees', -lead.distanceTo(trail))
      measure('stance', trail.x - lead.x)
      const { hands, dir, length: shaft } = pose.club
      const tip = hands.clone().addScaledVector(dir, shaft)
      length ??= shaft
      measure('length', Math.abs(length - shaft))
      // Only the drive's downswing and follow-through reach high angular
      // velocities. A wrist flip during a putt or recovery is a rig error.
      for (const id of [5, 15, 16, 17, 25, 26, 27]) {
        const orientation = new Quaternion().fromArray(W, 4 * id)
        if (previous.has(id)) {
          const change = orientation.angleTo(previous.get(id))
          measure(putt ? 'putting' : chip ? 'chipping' : frame > 4.04 ? 'recovery' : 'swing', change)
        }
        previous.set(id, orientation)
      }
      if (frame === IMPACT) assert.ok(tip.distanceTo(v(0, height, offset)) < 1e-5)
      if (frame === IMPACT && ['drive', 'full', 'pitch', 'putt'].includes(key)) {
        const upper = point(16).sub(point(15)),
          lower = point(17).sub(point(16))
        assert(upper.angleTo(lower) < (putt ? 0.97 : 0.74), 'lead elbow collapsed at impact')
      }
      if (!first) first = tip
      initial ??= X.slice(0, 102)
      final = X.slice(0, 102)
      last = tip
      assert.equal(rows[105 * 4 + 3], 3)
      for (const i of [0, 1]) {
        const wrist = i ? 27 : 17
        const centre = v(0.082, 0.025, 0)
          .applyQuaternion(new Quaternion().fromArray(W, 4 * wrist))
          .add(point(wrist))
        const grip = hands.clone().addScaledVector(dir, i ? 0.042 : -0.042)
        measure('grip', grip.distanceTo(centre))
        measure('shoe', Math.abs(clearance(m.soles[i], X, W, 0, slopeX, slopeZ) - 0.0028))
      }
      // The cap follows bone 5. Bound the head even on the follow-through
      // when the back of the arm passes close to the ear.
      const head = new Matrix4().set(...rows.subarray(60, 72), 0, 0, 0, 1)
      const [, radius, , centre, h] = m.cap
      const skull = v(0, h - 38, centre)
        .multiplyScalar(0.001)
        .applyMatrix4(head)
      const peak = v(0, h, centre + radius * 1.19)
        .multiplyScalar(0.001)
        .applyMatrix4(head)
      const probe = v()
      for (const b of [...planes, 0]) {
        const bone = b ? line(b) : new Line3(hands.clone().addScaledVector(dir, -0.09), tip)
        const pad = !b ? 0.014 : b % 10 === 5 ? 0.054 : 0.037
        measure('skull', 0.102 + pad - bone.closestPointToPoint(skull, true, probe).distanceTo(skull))
        measure('peak', 0.062 + pad - bone.closestPointToPoint(peak, true, probe).distanceTo(peak))
      }
      skin ??= surfaces(m)
      const points = skin(rows)
      for (const a of [15, 16])
        for (const b of [25, 26]) {
          const d = separation(line(a), line(b), points[a], points[b])
          measure('axes', -d.gap)
          measure('arm' + a + '-' + b, -d.skin)
        }
    }
    const hz = 120
    for (let j = 0; j <= Math.round(period * hz); j++) {
      frame = start + j / hz
      cast.clock.value = frame
      pose = strokePose(frame, putt, offset, height, key)
      await drawPose(cast, p, ground, pose)
    }
    measure('loop', last.distanceTo(first))
    for (let i = 0; i < initial.length; i++) measure('loop', Math.abs(initial[i] - final[i]))
    const summary = Object.entries(worst)
      .map(([k, [gap, t]]) => k + ' ' + (gap * 1000).toFixed(1) + '@' + t.toFixed(2))
      .join(' ')
    if (process.env.DEBUG_GOLF) console.log(key, id, summary)
    const thresholds = {
      loop: 0.0001,
      length: 1e-5,
      grip: 0.001,
      shoe: 0.004,
      knees: -0.15,
      stance: -0.09,
      skull: 0.001,
      peak: 0,
      axes: -0.066,
      swing: key === 'drive' ? 0.38 : 0.36,
      chipping: key === 'pitch' ? 0.2 : 0.065,
      putting: 0.022,
      recovery: key === 'full' ? 0.085 : 0.074,
    }
    for (const [metric, [value, t]] of Object.entries(worst)) {
      const limit = thresholds[metric] ?? -0.003
      assert.ok(
        value <= limit,
        p.look.id + ' ' + key + ' ' + metric + ' at ' + t.toFixed(3) + ' s. ' + summary,
      )
    }
  }
})

test('watching golfers plant both shoes on the bank above nine and respect a real step', async (t) => {
  let check
  const cast = rig(t, (...args) => check(...args))
  const p = {
    i: 1,
    hole: 9,
    off: 1.73,
    look: { ...outfit(dice(96)), id: 'Fairway_04', size: 1.036, wide: 1 },
  }
  const size = p.look.size
  // A shoe on the shoulder of the upper green spans about 65 mm of
  // rise, enough to fool a step test based only on the height range.
  for (const [dx, dz, riser] of [
    [-0.216, -0.053, 0],
    [0.2, 0.13, 0],
    [0, 0, 0.13],
  ]) {
    const ground = (x, z) => dx * x + dz * z + (z > 0 ? riser : 0)
    const floor = (x, z) => ground(x * size, z * size) / size
    for (let i = 0; i < 72; i++) {
      const time = 22 + i / 12
      cast.clock.value = time
      const pose = watching(p, time, 0.29, 0.42, true, floor)
      check = (m, rows, X, W) => {
        for (const sole of m.soles) {
          const gap = size * clearance(sole, X, W, riser / size, dx, dz)
          assert(Math.abs(gap - 0.0028) < 0.0005, 'gap ' + gap + ' at ' + time)
          const ankle = new Quaternion().fromArray(W, (sole.b + 2) * 4)
          const up = v(0, 1, 0).applyQuaternion(ankle.multiply(sole.ankle.clone().invert()))
          assert(up.angleTo(v(-dx, 1, -dz)) < 0.002, 'shoe against the slope')
        }
        const { hands, dir, length } = pose.club
        const end = hands.clone().addScaledVector(dir, length)
        assert(Math.abs(end.y - floor(end.x, end.z) - 0.02 * Math.hypot(dx, 1, dz)) < 1e-5)
      }
      await drawPose(cast, p, ground, pose)
    }
  }
})

test('the ninth-hole celebration keeps the putter in the left glove and above the green', async (t) => {
  let pose, previous, time
  const a = 0.006,
    b = -0.016
  const floor = (x, z) => a * x + b * z
  const p = { look: { ...outfit(dice(27)), id: 'Fairway_03', size: 1, wide: 1 } }
  const peaks = {}
  function measure(k, v) {
    assert.ok(Number.isFinite(v), k)
    if (!peaks[k] || v > peaks[k][0]) peaks[k] = [v, time]
  }
  const cast = rig(t, (m, rows, X, W) => {
    const wrist = v().fromArray(X, 3 * 17)
    const left = new Quaternion().fromArray(W, 4 * 17)
    const right = new Quaternion().fromArray(W, 4 * 27)
    const centre = v(0.082, 0.025, 0).applyQuaternion(left).add(wrist)
    const { hands, dir, length } = pose.club
    const tip = hands.clone().addScaledVector(dir, length)
    const lift = m.soles.map((sole) => clearance(sole, X, W, 0, a, b))
    measure('shoe', Math.abs(Math.min(...lift) - 0.0028))
    measure('grip', centre.distanceTo(hands))
    measure('floor', floor(tip.x, tip.z) - tip.y)
    measure('left', pose.handles[0].determinant())
    measure('right', -pose.handles[1].determinant())
    if (previous) {
      measure('tip', tip.distanceTo(previous.tip))
      measure('glove', left.angleTo(previous.left))
      measure('fist', right.angleTo(previous.right))
      measure('head', dir.angleTo(previous.dir))
    }
    previous = { left, right, tip, dir }
  })
  for (let i = 0; i <= 404; i++) {
    time = 1.91 + i / 120
    cast.clock.value = time + 3.99
    pose = celebrate(time, floor)
    await drawPose(cast, p, floor, pose)
  }
  // Distances are metres, angular changes are radians per 1/120 s.
  // A reflected grip on the left is intentional and required by the
  // baked finger coordinates. The other hand is a slightly compressed fist.
  const limits = {
    shoe: 0.003,
    grip: 0.0001,
    floor: -0.04,
    left: -0.999,
    right: -0.79,
    tip: 0.025,
    glove: 0.072,
    fist: 0.11,
    head: 0.025,
  }
  for (const [metric, limit] of Object.entries(limits)) {
    const [value, seconds] = peaks[metric]
    assert.ok(value <= limit, metric + ' at ' + seconds + ' s measured ' + value)
  }
})
