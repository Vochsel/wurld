import test from 'node:test'
import assert from 'node:assert/strict'
import { PerspectiveCamera, Vector3 } from 'three'
import { approach, flight, groundPose } from '../src/kit/world/earth.js'

const v = (...p) => new Vector3(...p)
const camera = new PerspectiveCamera()
const anchor = v(0, 8, 0)
const target = v()
const path = { at: v(52, 4, 138), elevation: 0.173, fov: 35 }

test('the global map stays north-up and the handoff preserves its nadir, centre and lens', () => {
  for (const distance of [1.8, 22, 110, 1536])
    for (const aspect of [0.45, 16 / 9, 2.71]) {
      const yaw = -1.54
      const { split } = approach(yaw, distance, 0, false)
      let last = Infinity,
        overlap = false
      for (let j = 1000; j >= 0; j--) {
        const sample = flight(j / 1000, distance, 16000000, 2048, aspect, split)
        const { mix, height, bearing, turn } = sample
        assert(height <= last)
        last = height
        if (mix > 0) assert.equal(bearing, 0)
        if (mix <= 0 || mix >= 1) continue
        overlap = true
        assert.equal(turn, 0)
        groundPose(camera, target, anchor, { ...path, yaw }, sample, 32)
        assert.equal(camera.fov, 32)
        assert(camera.position.distanceTo(v(0, 8 + height, 0)) < 1e-8)
        assert(
          v(0, 1, 0)
            .applyQuaternion(camera.quaternion)
            .distanceTo(v(0, 0, -1)) < 1e-8,
        )
        assert(
          v(1, 0, 0)
            .applyQuaternion(camera.quaternion)
            .distanceTo(v(1, 0, 0)) < 1e-8,
        )
      }
      assert(overlap)
    }
})

test('all approach headings stay level and return to the original gaze, position and lens', () => {
  for (const yaw of [-Math.PI, -1.53, 0, 0.57, Math.PI])
    for (const elevation of [-0.27, 0.159, 0.81]) {
      const { split, duration } = approach(yaw, 110, 0.02, false)
      const p = { ...path, yaw, elevation }
      const frames = Math.round(duration * 60)
      let previous
      for (let j = frames; j >= 0; j--) {
        const sample = flight(j / frames, 110, 20000000, 2048, 1.78, split)
        if (sample.mix === 1) continue
        groundPose(camera, target, anchor, p, sample, 32)
        const q = camera.quaternion
        assert(Math.abs(v(1, 0, 0).applyQuaternion(q).y) < 1e-9)
        if (previous) assert(previous.angleTo(q) * 60 < 1.4)
        previous = q.clone()
      }
      const offset = v(
        Math.sin(yaw) * Math.cos(elevation),
        Math.sin(elevation),
        Math.cos(yaw) * Math.cos(elevation),
      )
      assert(camera.position.distanceTo(offset.multiplyScalar(110).add(p.at)) < 1e-7)
      assert(target.distanceTo(p.at) < 1e-9)
      assert.equal(camera.fov, p.fov)
    }
})
