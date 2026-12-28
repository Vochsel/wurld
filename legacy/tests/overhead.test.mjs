import { test } from 'node:test'
import assert from 'node:assert/strict'
import { Vector3 } from 'three'
import { catenary } from '../src/engine/overhead.js'

test('a span ends at its supports with the specified sag below their midpoint', () => {
  const a = new Vector3(10, 21, 12)
  const b = new Vector3(65, 8, 132)
  for (const sag of [0.001, 0.7, 2.06, 12]) {
    const span = catenary(a, b, sag)
    const reverse = catenary(b, a, sag)
    assert.ok(span(0).distanceTo(a) < 1e-8)
    assert.ok(span(1).distanceTo(b) < 1e-8)
    const mid = a.clone().lerp(b, 0.5)
    mid.y -= sag
    assert.ok(span(0.5).distanceTo(mid) < 1e-8)
    for (let i = 1; i < 20; i++) {
      const t = i / 20
      const p = span(t)
      const straight = a.clone().lerp(b, t)
      assert.ok(straight.y > p.y && p.x === straight.x && p.z === straight.z)
      assert.ok(reverse(1 - t).distanceTo(p) < 1e-8)
    }
  }
})

test('straight, vertical and coincident supports use the shortest path', () => {
  const a = new Vector3(6, 12, 9)
  for (const [b, sag] of [
    [a, 2],
    [a.clone().setY(-4), 1],
    [new Vector3(40, 0, 12), 0],
  ]) {
    assert.deepEqual(catenary(a, b, sag)(0.63), a.clone().lerp(b, 0.63))
  }
})
