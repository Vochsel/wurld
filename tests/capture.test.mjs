import test from 'node:test'
import assert from 'node:assert/strict'
import { frameQueue, settleFrame } from '../src/engine/frames.js'
function fakeDriver() {
  const processed = [],
    pending = []
  let lost = false,
    flushed = 0
  return {
    processed,
    pending,
    get flushed() {
      return flushed
    },
    SYNC_GPU_COMMANDS_COMPLETE: 1,
    TIMEOUT_EXPIRED: 2,
    WAIT_FAILED: 3,
    CONDITION_SATISFIED: 4,
    fenceSync(mode, flags) {
      assert.equal(mode, this.SYNC_GPU_COMMANDS_COMPLETE)
      assert.equal(flags, 0)
      const s = { status: this.TIMEOUT_EXPIRED }
      pending.push(s)
      return s
    },
    deleteSync(fence) {
      assert.equal(fence, pending.shift())
      processed.push(fence)
    },
    clientWaitSync(fence, flags, timeout) {
      assert.equal(flags, 0)
      assert.equal(timeout, 0)
      return fence.status
    },
    isContextLost() {
      return lost
    },
    lose() {
      lost = true
    },
    flush() {
      flushed++
    },
  }
}

test('the frame queue yields while two frames are in flight and releases them in order', () => {
  const driver = fakeDriver()
  const queue = frameQueue(driver)
  assert(queue.ready())
  queue.submit()
  assert(queue.ready())
  queue.submit()
  assert(!queue.ready())
  driver.pending[1].status = driver.CONDITION_SATISFIED
  assert(!queue.ready())
  driver.pending[0].status = driver.CONDITION_SATISFIED
  assert(queue.ready())
  assert.equal(driver.processed.length, 2)
  assert.equal(driver.flushed, 2)
  queue.submit()
  driver.pending[0].status = driver.WAIT_FAILED
  assert.throws(queue.ready, /driver/)
  assert.equal(driver.processed.length, 3)
})

test('stills integrate all samples, wait for the last fence and reject a context loss', async () => {
  const driver = fakeDriver()
  let draws = 0
  const W = {
    rd: { getContext: () => driver },
    frame: (dt) => {
      assert.equal(dt, 0)
      assert.equal(driver.pending.length, 0)
      draws++
    },
  }
  driver.flush = () =>
    queueMicrotask(() => {
      driver.pending[0].status = driver.CONDITION_SATISFIED
    })
  await settleFrame(W, 5)
  assert.equal(driver.processed.length, 3)
  assert.equal(draws, 5)
  driver.lose()
  await assert.rejects(settleFrame(W, 1), /graphics context/)
})
