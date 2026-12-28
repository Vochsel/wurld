// Keep a small number of frames in flight. Polling a WebGL2 fence at the
// next animation callback avoids blocking input on a GPU readback.
export function frameQueue(gl, capacity = 2) {
  const pending = []
  const ready = () => {
    while (pending.length) {
      const fence = pending[0]
      const state = gl.clientWaitSync(fence, 0, 0)
      if (state === gl.TIMEOUT_EXPIRED) break
      pending.shift()
      gl.deleteSync(fence)
      if (state === gl.WAIT_FAILED) throw new Error('The graphics driver could not finish the frame.')
    }
    return pending.length < capacity
  }
  const submit = () => {
    const fence = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0)
    if (fence) pending.push(fence)
    // A canvas composite implicitly flushes at the end of a browser frame.
    // Offline recording and background tabs can run without that composite.
    gl.flush()
  }
  return { ready, submit }
}

export async function settleFrame(W, count) {
  const gl = W.rd.getContext()
  const queue = frameQueue(gl, 1)
  // Still renders must include every sample. Yield between pairs instead
  // of trying to submit dozens of full frames to a busy driver at once.
  for (let i = 0; i < count; i += 2) {
    W.frame(0)
    if (i + 1 < count) W.frame(0)
    queue.submit()
    while (!queue.ready()) {
      if (gl.isContextLost()) throw new Error('The graphics context was lost during capture')
      await new Promise((done) => setTimeout(done, 4))
    }
    if (gl.isContextLost() || globalThis.loadError)
      throw new Error(globalThis.loadError || 'Could not resolve the frame')
  }
}
