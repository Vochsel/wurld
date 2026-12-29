import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { Scene, Vector3, Quaternion, PerspectiveCamera, Vector4 } from 'three'
import { golfers } from '../src/engine/golf.js'
import { people, ACT, outfit } from '../src/kit/life/people.js'
import { dice } from '../src/engine/shared.js'
import { fairwayWalk, walkingCart } from '../src/engine/players/company.js'
import { clearance } from '../src/kit/life/footing.js'
const vec = (...a) => new Vector3(...a)
import { trajectory, puttDuration, radius, teeHeight } from '../src/engine/swing.js'

test('swing and chip share the measured lie, clear rising ground and settle on the ground', () => {
  const floor = (x, z) => 1.5 + 0.093 * x - 0.077 * z
  const hole = { par: 3, long: 135 }
  for (const chip of [0, 24]) {
    let last = 0
    const [x, z] = [2, 4]
    for (let i = 0; i < 1000; i++) {
      const p = trajectory(i * 0.01, hole, chip, false, x, z, 0.8, 0.6, floor)
      if (!i) assert.ok(Math.abs(p.y - floor(x, z) - radius - (chip ? 0 : teeHeight)) < 1e-6)
      assert.ok(p.run >= last && p.y >= floor(p.x, p.z) + radius - 1e-6)
      if (i === 999) assert.ok(Math.abs(p.y - floor(p.x, p.z) - radius) < 1e-6)
      last = p.run
    }
    assert.ok(Math.abs(last - (chip ? chip - 0.8 : hole.long * 0.96)) < 1e-6)
  }
  for (let i = 0; i < 292; i++) {
    const t = i * 0.01
    const p = trajectory(t, hole, 0, true, -2.4, 0, 1, 0, floor)
    if (p.x <= -0.054) assert.ok(Math.abs(p.y - floor(p.x, 0) - radius) < 1e-5)
    if (t === puttDuration) assert.ok(Math.abs(p.x + 0.02986) < 1e-6 && p.y < floor(0, 0))
    if (t > 2.67) assert.equal(p.visible, false)
  }
})

test('the putt rolls around the lip, clears the liner and reaches the base on the sound cue', () => {
  const at = (t) => trajectory(t, {}, 0, true, -2.4, 0, 1, 0, () => 0)
  let contact = 0
  let last = at(1.9)
  for (let frame = 19001; frame <= 21000; frame++) {
    const p = at(frame / 10000)
    const edge = Math.hypot(p.x + 0.054, Math.max(0, p.y))
    assert.ok(p.x >= last.x && p.y <= last.y && p.spin > last.spin)
    assert.ok(p.x <= -0.0083 - radius && edge >= radius - 1e-8)
    if (p.y < -0.029) assert.ok(p.x >= -0.0514 + radius)
    if (p.x > -0.054 && Math.abs(edge - radius) < 1e-8) contact++
    last = p
  }
  assert.ok(contact > 300 && contact < 500)
  assert.ok(Math.abs(at(puttDuration).y - (radius - 0.118)) < 1e-8)
  assert.ok(at(puttDuration + 0.05).y > at(puttDuration).y)
  assert.equal(at(puttDuration + 0.15).y, at(puttDuration).y)
})

test('a group practising on the ninth tee sends no ball or impact sound into the occupied green', () => {
  // Keep the people behind the camera. The simulation still updates all
  // shots, sound cues and ball instances without loading skin textures.
  const hole = (n, x) => ({
    n,
    par: 3,
    tee: [x, 60],
    markers: [x, 60],
    dir: [0, 1],
    pin: [x, 180],
    long: 120,
  })
  const events = []
  const W = {
    scene: new Scene(),
    cam: new PerspectiveCamera(),
    settings: {},
    tick: [],
    plan: { holes: [hole(1, 0), hole(9, 50)] },
    sound: {
      stroke(kind, t, dt, x) {
        if (t >= 0 && t < dt) events.push([kind, x])
      },
    },
    ground: {
      height: () => 0,
      dist: { green: () => -1 },
      uniforms: {
        uBallContact: { value: new Vector4() },
        uTeeContact: { value: new Vector4() },
        uTeeAxis: { value: new Vector3() },
      },
    },
  }
  golfers(W, [
    { hole: 1, do: 'swing', n: 1, take: 'drive' },
    { hole: 9, do: 'swing', n: 1 },
    { hole: 9, do: 'putt', n: 1, take: 'putt', bearing: 1.539 },
  ])
  const balls = W.scene.children.find((o) => o.geometry?.attributes.clearance)
  for (let i = 0; i <= 320; i++) {
    W.time = i / 30
    W.tick.forEach((update) => update(1 / 30))
    assert(balls.count <= 2)
    if (W.time < 5.3) assert.equal(balls.count, 2)
    if (W.time > 6) {
      assert.equal(balls.count, 1)
      assert.equal(balls.instanceMatrix.array[12], 0, 'only the ball on one remains')
    }
  }
  assert.deepEqual(
    events.map(([kind]) => kind),
    ['drive', 'putt', 'cup'],
  )
  assert.equal(events[0][1], 0)
  assert.equal(events[2][1], 50)
})

test('walking golfers keep their grip and stay planted on uphill, downhill and level ground', async (t) => {
  t.mock.method(globalThis, 'fetch', async (url) => new Response(readFileSync('public' + url)))
  const decode = globalThis.createImageBitmap
  globalThis.createImageBitmap = async () => ({})
  t.after(() => {
    if (decode) globalThis.createImageBitmap = decode
    else delete globalThis.createImageBitmap
  })
  let inspect
  const film = {
    onPose(p, m, data, i, lod, X, W) {
      inspect(m, data.subarray(i), X, W)
    },
  }
  const cast = people(new Scene(), (x) => x, { max: 2, film })
  const rng = dice(593)
  for (let i = 0; i < 6; i++) {
    for (const size of [0.955, 1.045]) {
      const p = {
        look: { ...outfit(rng), id: 'Fairway_0' + (i + 1), size, wide: 1 },
        off: rng() * 10,
        start: 3.88,
        i: i % 4,
        n: 4,
        step: rng() * 6,
        h: { tee: [0, 0], long: 196, n: 4 },
        at: 50,
        dir: [0.8, 0.6],
        side: [-0.6, 0.8],
        across: i * 2 - 3,
      }
      const at = fairwayWalk(p)
      const worst = {}
      for (const [a, b] of [
        [0, 0],
        [-0.045, 0.07],
        [0.03, -0.085],
        [0.1, 0.11],
        [-0.1, -0.11],
      ]) {
        const floor = (u, v) => a * u + b * v
        const planted = []
        for (let j = 0; j < 120; j++) {
          const seconds = j * 0.05
          const path = at(seconds)
          const { x, z, step, stride } = path
          const c = Math.cos(path.a),
            s = Math.sin(path.a)
          const base = floor(x, z)
          const ground = (u, v) => floor(x + c * u + s * v, z - s * u + c * v) - base
          const { bx, bz, support, pose } = walkingCart(p, path, floor)
          const measure = (key, value) => {
            if (!worst[key] || worst[key].value < value) worst[key] = { value, seconds, a, b }
          }
          let loaded = false
          inspect = (m, rows, X, W) => {
            loaded = true
            const right = vec(0.082, 0.025, 0)
              .applyQuaternion(new Quaternion().fromArray(W, 27 * 4))
              .add(vec().fromArray(X, 81))
            const actual = right
              .multiplyScalar(size)
              .applyAxisAngle(vec(0, 1, 0), path.a)
              .add(vec(x, base, z))
            const ideal = vec(0.082, 0.98, -0.72)
              .applyQuaternion(support.rotation)
              .add(vec(bx, support.base, bz))
            measure('palm', actual.distanceTo(ideal))
            const tip = vec(rows[495], rows[499], rows[503])
            measure('grip', tip.distanceTo(ideal))
            const feet = m.soles.map((sole) => clearance(sole, X, W, 0, a * c - b * s, a * s + b * c))
            measure('float', Math.min(...feet))
            measure('sink', -Math.min(...feet))
            // Track a point under the ball of each foot while it bears
            // weight. A height-only test cannot catch a sliding sole.
            for (const [k, sole] of m.soles.entries()) {
              const f = step / (Math.PI * 2) - m.move.leftMidstance - k * 0.5
              const phase = f - Math.round(f)
              if (phase < -0.11 || phase > 0.19) continue
              const j = sole.b + 2
              const point = vec(0, -0.098, 0.126)
                .applyQuaternion(sole.ankle.clone().invert())
                .applyQuaternion(new Quaternion().fromArray(W, 4 * j))
                .add(vec().fromArray(X, 3 * j))
                .multiplyScalar(size)
                .applyAxisAngle(vec(0, 1, 0), path.a)
                .add(vec(x, base, z))
              if (planted[k]?.cycle !== Math.round(f)) planted[k] = { cycle: Math.round(f), point }
              measure('slide', point.distanceTo(planted[k].point))
            }
          }
          cast.clock.value = seconds
          do {
            cast.begin(() => 2)
            cast.draw(p, x, base, z, path.a, {
              ground,
              walk: 1,
              step,
              stride,
              act: ACT.use,
              amt: 1,
              use: { use: 'push', pose },
            })
            cast.end()
            assert.deepEqual(cast.failed || [], [])
            if (!loaded) await new Promise((resolve) => setImmediate(resolve))
          } while (!loaded)
        }
      }
      for (const [metric, tolerance] of Object.entries({
        palm: 0.003,
        grip: 0.00002,
        float: 0.0035,
        sink: 0.001,
        slide: 0.012,
      })) {
        const { value, seconds, a, b } = worst[metric]
        assert.ok(
          value < tolerance,
          p.look.id + ' ' + metric + ' ' + value + ' at ' + seconds + ' on ' + [a, b],
        )
      }
    }
  }
})
