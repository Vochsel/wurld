import assert from 'node:assert/strict'
import test from 'node:test'
import { rainAt, shower, skies, weatherAt } from '../src/engine/conditions.js'
import { cloudMap } from '../src/engine/cloud-map.js'
import { roofData } from '../src/engine/rain.js'
import { weatherLabel } from '../src/viewer/daylight.js'

const close = (a, b, tolerance = 1e-6) => assert(Math.abs(a - b) < tolerance, `${a} differs from ${b}`)

test('weather is deterministic on seek and all presets stay in range', () => {
  for (const key of Object.keys(skies)) {
    const first = weatherAt(key, 42.625)
    for (const t of [-21600, -135.19, 0, 43, 93, 301.5, 87654]) {
      const state = weatherAt(key, t)
      assert.equal(state.key, key)
      assert(state.base > 0 && state.depth > 0 && state.speed > 0)
      for (const name of ['wet', 'wind', 'rain', 'deck', 'cloud', 'mist', 'cirrus']) {
        assert(state[name] >= 0 && state[name] <= 1, `${key} ${name}`)
      }
      close(Math.hypot(state.x, state.z), 1)
    }
    assert.deepEqual(first, weatherAt(key, 42.625))
  }
  assert.deepEqual(weatherAt('constructor', 0), weatherAt('coastal', 0))
})

test('cloud drift follows the current wind even after a long session', () => {
  const dt = 0.001
  for (const t of [-0.5, 0, 1, 35, 59.2, shower.period, 2500, 86400]) {
    const a = weatherAt('passing', t - dt),
      b = weatherAt('passing', t + dt)
    const dx = (b.driftX - a.driftX) / (2 * dt),
      dz = (b.driftZ - a.driftZ) / (2 * dt)
    const length = Math.hypot(dx, dz),
      wind = weatherAt('passing', t)
    close(dx, wind.vx)
    close(dz, wind.vz)
    close(dx / length, wind.x)
    close(dz / length, wind.z)
    close(length * 0.33, wind.speed)
  }
  assert(Math.abs(weatherAt('clear', 30).x - weatherAt('clear', 100).x) > 0.1)
})

test('a moving shower darkens the sky first and leaves wet turf in the sun', () => {
  const at = (t) => weatherAt('passing', t)
  const upwind = { x: -400, z: -300 },
    downwind = { x: 400, z: 300 }
  assert(shower.period >= 90 && shower.period <= 150)
  assert(at(17).deck > 0.5 && at(17).rain === 0)
  assert(rainAt(at(17), upwind) > 0.2 && rainAt(at(17), downwind) === 0)
  assert(at(42).rain > 0.8 && at(42).wet > 0.9 && at(42).deck > 0.9)
  assert(at(36).speed > at(90).speed * 1.35)
  assert(rainAt(at(71), downwind) > 0.05 && rainAt(at(71), upwind) === 0)
  assert(at(88).rain === 0 && at(88).deck === 0 && at(88).wet > 0.7)
  assert(at(125).wet < 0.25)
  for (const t of [-3, 0, 19, 37, 55, 72, 99]) {
    close(rainAt(at(t), { x: 0, z: 0 }), at(t).rain)
    close(rainAt(at(t), upwind), rainAt(at(t + shower.period), upwind))
    close(at(t).wet, at(t + shower.period).wet)
  }
})

test('weather panel reports source bearing and local rainfall', () => {
  const state = weatherAt('passing', 17)
  assert.match(weatherLabel(state, { x: -400, z: -300 })[1], /mm\/h/)
  assert.equal(weatherLabel(state, { x: 400, z: 300 })[1], 'Shower approaching')
  assert.equal(weatherLabel(weatherAt('passing', 98))[1], 'Sunbreak')
  assert.equal(weatherLabel(weatherAt('showers', 7))[1], 'No rain')
  const [wind, rain] = weatherLabel({ ...weatherAt('rain', 0), x: 1, z: 0, speed: 5 })
  assert.equal(wind, 'W wind · 18 km/h')
  assert.match(rain, /mm\/h/)
})

test('a rotated roof shelters the full offset deck footprint', () => {
  const roof = { x: -78, z: 58.4, y: 25.97, a: 1.257, bounds: [-13.94, -6.49, 13.94, 10.4] }
  assert.deepEqual(roofData([]), [])
  const [centre, box] = roofData([roof])
  for (const u of [roof.bounds[0], roof.bounds[2]])
    for (const v of [roof.bounds[1], roof.bounds[3]]) {
      const x = roof.x + u * Math.cos(roof.a) + v * Math.sin(roof.a) - centre.x
      const z = roof.z - u * Math.sin(roof.a) + v * Math.cos(roof.a) - centre.y
      close(Math.abs(centre.z * x - centre.w * z), box.x)
      close(Math.abs(centre.w * x + centre.z * z), box.y)
      close(box.z, roof.y)
    }
})

test('the camera, light probes and shadows can reuse a repeatable cloud field', () => {
  const a = cloudMap(151).image,
    b = cloudMap(151).image,
    c = cloudMap(152).image
  assert.equal(a.data.length, a.width * a.height * 4)
  assert.deepEqual(a.data, b.data)
  assert.notDeepEqual(a.data, c.data)
  for (let i = 0; i < 4; i++) {
    let max = 0,
      min = 255,
      edge = 0
    for (let z = 0; z < a.height; z++) {
      const start = z * a.width * 4 + i
      const value = a.data[start]
      min = Math.min(min, value)
      max = Math.max(max, value)
      edge += Math.abs(value - a.data[start + (a.width - 1) * 4])
    }
    assert(max - min > 80)
    assert(edge / a.height < 40)
  }
})
