import test from 'node:test'
import assert from 'node:assert/strict'
import { Object3D, Scene, Vector3 } from 'three'
import { waterbirds, flightPose } from '../worlds/teven/birds.js'

test('the two egrets fly continuous, separated paths including the loop seam', () => {
  const pair = [new Object3D(), new Object3D()]
  const last = new Vector3()
  const dt = 1 / 60
  for (let frame = 0; frame <= 180 / dt; frame++) {
    for (const [index, bird] of pair.entries()) {
      last.copy(bird.position)
      flightPose(bird, frame * dt, index)
      const speed = last.distanceTo(bird.position) / dt
      if (frame) assert(index ? speed > 9 && speed < 12.5 : speed > 10.7 && speed < 11)
      assert(Math.abs(bird.rotation.z) < 0.4)
    }
    assert(pair[0].position.distanceTo(pair[1].position) > 5)
  }
})

test('the great egrets share their mesh data, flap independently and glide on seek', () => {
  const world = { scene: new Scene(), tick: [], time: 0 }
  waterbirds(world)
  const [leader, partner] = world.scene.children
  assert.equal(partner.geometry, leader.geometry)
  assert.notEqual(partner.skeleton, leader.skeleton)
  const vertices = leader.geometry.getAttribute('position')
  let tip = 0
  for (let j = 1; j < vertices.count; j++) if (vertices.getX(j) > vertices.getX(tip)) tip = j
  const at = (seconds) => {
    world.time = seconds
    for (const tick of world.tick) tick()
    world.scene.updateMatrixWorld()
    return world.scene.children.map((b) => b.getVertexPosition(tip, new Vector3()))
  }
  let maxSpan = 0,
    highest = -1,
    lowest = 1,
    beats = 0,
    previous = 0
  for (let i = 0; i < 8 * 60; i++) {
    const [p] = at(8 + i / 60)
    maxSpan = Math.max(maxSpan, 2 * p.x)
    lowest = Math.min(lowest, p.y)
    highest = Math.max(highest, p.y)
    if (p.y > 0.21 && previous <= 0.21) beats++
    previous = p.y
  }
  assert(maxSpan > 1.31 && maxSpan < 1.45)
  assert(highest > 0.47 && lowest < -0.39 && beats >= 10 && beats <= 16)
  const pose = at(12)
  assert(Math.abs(pose[0].y) < 0.11 && pose[1].y > 0.29)
  at(132.5)
  assert.deepEqual(at(12), pose)
})
