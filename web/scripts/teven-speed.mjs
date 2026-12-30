// Compare the Rust film viewport with Three's film path in the same
// browser on a single GPU. Render one scene at a time in both orders.
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { launchBrowser } from '../test/chromium.mjs'
import { filmPath, filmRoute, fps, frameSamples, preRoll, shots } from './teven-edit.mjs'

// This runs in the Explore page. Both engines use the capture script's
// camera samples, clock, linear-light integration and complete RGBA readback.
async function prepareExplore({ width, height, path }) {
  if (window.loadError) throw Error(window.loadError)
  const { makeExposure } = await import('/exposure.js')
  const integrate = makeExposure(width * height)
  const { W } = window
  const gl = W.rd.getContext()
  if (gl.drawingBufferWidth !== width || gl.drawingBufferHeight !== height ||
      !W.settings.film || !W.crowd || !(gl instanceof WebGL2RenderingContext)) throw Error('Unexpected Explore setup')
  const canvas = document.createElement('canvas')
  canvas.width = width
  canvas.height = height
  const ctx = canvas.getContext('2d', { alpha: false, willReadFrequently: true })
  W.prepareFilm(path.map(({ camera, time }) => ({
    eye: W.cam.position.clone().fromArray(camera.position),
    aim: W.cam.position.clone().fromArray(camera.target),
    focus: camera.focus, fov: camera.fov, time,
  })))
  let prev
  function draw({ camera, time }) {
    W.cam.position.fromArray(camera.position)
    W.cam.fov = camera.fov
    W.cam.focus = camera.focus
    W.cam.lookAt(...camera.target)
    W.time = prev ?? time
    W.frame(time - W.time)
    prev = time
  }
  window.expose = async ({ poses, warm }) => {
    for (const pose of warm) {
      draw(pose)
      const start = performance.now()
      while (W.crowd.waiting) {
        if (performance.now() - start > 60000) throw Error('Waiting for the Three.js cast')
        await new Promise(resolve => setTimeout(resolve, 30))
      }
    }
    for (const [i, pose] of poses.entries()) {
      draw(pose)
      ctx.drawImage(W.rd.domElement, 0, 0)
      const data = ctx.getImageData(0, 0, width, height).data
      let peak = 0
      for (let j = 0; j < data.length; j += 4 * 193) peak = Math.max(peak, data[j], data[j + 1], data[j + 2])
      if (!peak || gl.isContextLost() || gl.getError() || W.crowd.failed?.length) throw Error('Invalid Three.js frame')
      integrate(data, i, poses.length)
    }
  }
  return 'webgl2'
}

function median(times) {
  const sorted = [...times].sort((a, b) => a - b)
  const m = (sorted.length - 1) / 2
  return (sorted[Math.floor(m)] + sorted[Math.ceil(m)]) / 2
}

export async function benchmark({ assets, data, graph, width, height, samples, origin, output, quality, prepare }) {
  const flight = graph.nodes.ball_drive.params
  const report = {
    width, height, fps, quality, units: 'ms per delivered picture through readback, excluding encoding',
    results: [], medians: {},
  }
  // Include the aerial move above the bridge where a shadow used to jump.
  const pairs = [['valley', 57], ['bridge', 29]]
  const order = pairs.flatMap(([id, first], i) =>
    (i ? ['three', 'rust'] : ['rust', 'three']).map(engine => ({ id, first, engine })))
  for (const { id, first, engine } of [...order, ...order.slice().reverse()]) {
    const shot = shots.find(s => s.id === id)
    const warmup = 3
    const frames = Array.from({ length: warmup + 16 }, (_, i) => ({
      warm: i ? [] : preRoll(shot, flight, first - warmup),
      poses: frameSamples(shot, first + i - warmup, flight, samples),
      board: false, level: 1,
    }))
    const browser = await launchBrowser({ hardware: true })
    try {
      report.browser = browser.version()
      const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 1 })
      let error
      page.on('pageerror', err => { error = err })
      let backend
      if (engine === 'rust') {
        await page.goto(origin)
        const path = quality === 'max' && filmPath(shot, flight)
        backend = await page.evaluate(prepare, { assets, data, graph, width, height, path, timing: true })
      } else {
        await page.goto(origin + '/explore/index.html?world=teven&still&quality=high&film&ratio=1&people=1&fstop=0')
        await page.waitForFunction(() => window.ready || window.loadError, null, { timeout: 90000 })
        const path = filmRoute(shot, flight)
        backend = await page.evaluate(prepareExplore, { width, height, path })
      }
      const times = await page.evaluate(async frames => {
        const timings = []
        for (const frame of frames) {
          const t = performance.now()
          await window.expose(frame)
          timings.push(performance.now() - t)
          await new Promise(resolve => setTimeout(resolve, 0))
        }
        return timings
      }, frames)
      if (error) throw error
      const run = {
        id, first, engine, backend, samples: frames.slice(warmup).map(frame => frame.poses.length),
        warmup: times.slice(0, warmup), times: times.slice(warmup),
      }
      report.results.push(run)
      console.log(id, engine, backend, Math.round(median(run.times)), 'ms/frame')
    } finally {
      await browser.close()
    }
  }
  for (const [id] of pairs) {
    const results = report.results.filter(r => r.id === id)
    report.medians[id] = {}
    for (const engine of ['rust', 'three']) {
      const times = results.filter(r => r.engine === engine).flatMap(r => r.times)
      report.medians[id][engine] = median(times)
    }
  }
  const file = join(output, 'frame-times.json')
  writeFileSync(file, JSON.stringify(report, null, 2) + '\n')
  console.log('Overall medians in ms/frame', report.medians, file)
}
