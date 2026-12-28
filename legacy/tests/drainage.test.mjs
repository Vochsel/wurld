import test from 'node:test'
import assert from 'node:assert/strict'
import { settle, drainage, discharge, packRunoff } from '../src/engine/drainage.js'
import { sideBank } from '../src/engine/ground.js'
import { sward, impressions } from '../src/engine/sward.js'
import { landscape } from '../src/engine/survey.js'

test('runoff conserves volume, flows downhill and never crosses a high bank', () => {
  const n = 17
  const bed = Float32Array.from({ length: n * n }, (_, i) => {
    const x = i % n
    return x === 8 ? 4 : Math.abs(x - 5) * 0.03
  })
  const water = Float32Array.from(bed, (_, i) => (i % n < 8 ? 0.01 : 0))
  const sum = (a) => a.reduce((v, x) => v + x, 0)
  const volume = sum(water)
  settle(bed, water, n, 32)
  assert(Math.abs(sum(water) - volume) < 1e-5)
  for (let j = 0; j < n; j++) {
    const row = water.subarray(j * n, (j + 1) * n)
    assert(row[5] > 0.04)
    assert(row[0] < 0.001)
    assert(row.slice(8).every((v) => v === 0))
    assert(row.every((v) => v >= 0 && Number.isFinite(v)))
    assert.deepEqual(row, water.subarray(0, n))
  }
})

test('a level puddle stays still, a single drop spreads symmetrically', () => {
  const n = 9,
    mid = 40
  const bed = new Float32Array(n * n)
  const base = new Float32Array(n * n).fill(0.014)
  const flux = discharge(n)
  assert.deepEqual(settle(bed, base.slice(), n, 22, flux), base)
  for (const values of Object.values(flux)) assert(values.every((v) => v === 0))
  const drop = new Float32Array(n * n)
  drop[mid] = 0.115
  settle(bed, drop, n, 6)
  for (let i = 1; i < 5; i++) {
    assert(drop[mid + i] > 0)
    assert(Math.abs(drop[mid + i] - drop[mid - n * i]) < 1e-6)
    assert(Math.abs(drop[mid - i] - drop[mid + n * i]) < 1e-6)
  }
})

test('a sloping valley concentrates flow while a terminal depression retains water', () => {
  const n = 33,
    axis = (n - 1) / 2
  // A 3 mm burst on a 1 in 10 grade, with a crossfall to the centre.
  const bed = Float32Array.from(
    { length: n * n },
    (_, i) => Math.abs((i % n) - axis) * 0.053 + (n - 1 - Math.floor(i / n)) * 0.1,
  )
  const water = new Float32Array(n * n).fill(0.003)
  const flux = discharge(n)
  const reference = settle(bed, water.slice(), n)
  settle(bed, water, n, 22, flux)
  assert.deepEqual(water, reference)
  const mid = axis * n + axis,
    pit = (n - 1) * n + axis
  assert(flux.total[mid] > 4 * flux.total[mid + 6])
  assert(flux.total[mid] > flux.total[pit])
  assert(flux.z[mid] > 0.98 * flux.total[mid])
  assert(flux.x[mid - 6] > 0 && flux.x[mid + 6] < 0)
  assert(Math.abs(flux.x[mid]) < 1e-6)
  assert(water[pit] > 4 * water[mid])
  assert(flux.total.every((v) => Number.isFinite(v) && v >= 0))
})

test('a high outside bank eases into the hillside without moving the channel or a path', () => {
  let previous
  for (let i = -100; i <= 600; i++) {
    const distance = i / 100
    const survey = 13.8 + distance * 0.47
    const bank = sideBank(survey, 9, distance, 0, 4)
    const fixed = sideBank(survey, 9, distance, 0, 0)
    assert(bank <= fixed + 1e-6)
    if (distance <= 0.42) assert.equal(bank, fixed)
    if (distance > 2.25) assert(Math.abs(fixed - survey) < 1e-6)
    if (distance > 5.62) assert.equal(bank, fixed)
    if (previous !== undefined) {
      assert(bank >= previous)
      assert(bank - previous < 0.021)
    }
    previous = bank
  }
})

test('overlapping quadrants filter depth and signed flow continuously across both seams', () => {
  const n = 12,
    half = n / 2
  const depth = Float32Array.from({ length: n * n }, (_, i) => i * 0.0005)
  const flux = discharge(n)
  flux.total.fill(0.1)
  flux.x.fill(-0.04)
  flux.z.fill(0.08)
  const packed = packRunoff(depth, flux, n)
  for (let z = 1; z < n - 1; z++)
    for (let x = 1; x < n - 1; x++) {
      const tile = (z >= half ? 2 : 0) + (x >= half ? 1 : 0)
      const u = x - (x >= half ? half - 1 : 1),
        v = z - (z >= half ? half - 1 : 1)
      const index = 4 * (tile * half * half + v * half + u)
      const sample = [...packed.slice(index, index + 4)]
      assert.deepEqual(sample, [z * n + x, 9, 77, 230])
      const across = index + (x === half - 1 ? 1 : -1) * 4 * (half * half - half + 2)
      const down = index + (z === half - 1 ? 1 : -1) * 4 * half * (half + 2)
      if (x === half - 1 || x === half) assert.deepEqual([...packed.slice(across, across + 4)], sample)
      if (z === half - 1 || z === half) assert.deepEqual([...packed.slice(down, down + 4)], sample)
    }
})

test('depth and discharge share the turf map and survive contact updates', () => {
  const n = 16
  const area = {
    span: n * 2,
    n: n * 2,
    a: new Uint8Array(n * n * 16),
    b: new Uint8Array(n * n * 16),
    read: { linear: (x, z) => 0.011 * (x * x + z * z) },
  }
  const cells = drainage(area, n)
  assert.deepEqual(cells, drainage(area, n))
  assert.equal(cells.length, 16 * n * n)
  assert(cells.some((c, i) => i % 4 === 0 && c > 64))
  assert(cells.some((c, i) => i % 4 === 1 && c > 64))
  const map = sward(landscape(), 8, n, true, cells)
  const pressure = impressions(map)
  pressure.press(0, 0, 0.1, 0.4, 0, 0.7)
  pressure.update({ x: 0, z: 0 }, 0.03)
  assert.deepEqual(map.image.data.slice(16 * n * n), cells)
  map.dispose()
})
