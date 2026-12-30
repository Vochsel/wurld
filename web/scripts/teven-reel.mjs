// Frame-locked capture of the live Rust/WASM viewport. Run after npm run wasm.
// node scripts/teven-reel.mjs board|film [shot ...] or bench   (see docs/ARCHITECTURE.md)
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, statfsSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { extname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { launchBrowser } from '../test/chromium.mjs'
import { filmPath, animateGolfBalls, fps, frameSamples, preRoll, sample, shots, totalFrames } from './teven-edit.mjs'

const [mode, ...selection] = process.argv.slice(2)
const board = mode === 'board'
const timing = mode === 'bench'
const quality = process.env.QUALITY || 'max'
if (!['max', 'high'].includes(quality)) throw Error('Expected QUALITY=max or high')
const max = quality === 'max'
const root = fileURLToPath(new URL('../../', import.meta.url))
const width = Number(process.env.WIDTH || (board ? 512 : 2560))
const height = width * 9 / 16
const samples = Number(process.env.SAMPLES || (board ? 1 : 3))
// Keep interactive comparisons away from takes for the finished reel.
const output = resolve(process.env.REEL_DIR || join(root, '.cache/teven-reel', max ? '' : 'high', mode || ''))
if (!['board', 'film', 'bench'].includes(mode) || (timing && selection.length) || !Number.isInteger(height / 2) || width < 128 ||
    !Number.isInteger(samples) || samples < 1 || selection.some(id => !shots.some(s => s.id === id)))
  throw Error('Usage: node teven-reel.mjs board|film [shot ...] or bench. Width must be a positive multiple of 32.')
mkdirSync(output, { recursive: true })
const files = new Map()
function list(dir, include, base = root) {
  const paths = []
  for (const e of readdirSync(join(root, dir), { recursive: true, withFileTypes: true })) {
    if (!e.isFile() || !include(e.name)) continue
    const file = join(e.parentPath, e.name)
    const path = '/' + relative(base, file).replaceAll('\\', '/')
    paths.push(path)
    files.set(path, file)
  }
  return paths.sort()
}
if (timing) {
  if (!existsSync(join(root, 'web/public/explore/index.html'))) throw Error('Run npm run explore before bench')
  list('web/public/explore', () => true, join(root, 'web/public'))
}
const assets = list('library/assets', n => n.endsWith('.json'))
const data = list('library/places/teven', n => n !== 'place.json' && !/\.(md|js)$/.test(n))
const graph = JSON.parse(readFileSync(join(root, 'library/places/teven/place.json')))
animateGolfBalls(graph.nodes)
const flight = graph.nodes.ball_drive.params
for (const name of ['wurld.js', 'wurld_bg.wasm']) {
  const file = join(root, 'web/src/engine/pkg', name)
  if (!existsSync(file)) throw Error('Build the Rust viewport with npm run wasm first')
  files.set('/pkg/' + name, file)
}
files.set('/exposure.js', join(root, 'web/scripts/teven-exposure.mjs'))
let pipe, pending
const server = createServer(async (req, res) => {
  if (req.url === '/') return res.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><link rel="icon" href="data:,"><canvas></canvas>')
  if (req.method === 'POST' && req.url === '/frame' && pipe && pending &&
      req.headers.origin === origin && +req.headers['content-length'] === width * height * 4) {
    pending = false
    try {
      for await (const chunk of req) if (!pipe.write(chunk)) await once(pipe, 'drain')
      return res.writeHead(204).end()
    } catch (error) {
      return res.writeHead(500).end(String(error))
    }
  }
  const file = files.get(req.url.split('?')[0])
  if (!file || req.method !== 'GET') return res.writeHead(404).end()
  const mime = {
    '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json',
    '.html': 'text/html', '.css': 'text/css', '.svg': 'image/svg+xml', '.webp': 'image/webp', '.jpg': 'image/jpeg',
  }
  res.writeHead(200, { 'content-type': mime[extname(file)] || 'application/octet-stream' }).end(readFileSync(file))
})
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
const origin = 'http://127.0.0.1:' + server.address().port

async function prepare({ assets, data, graph, width, height, path, timing }) {
  const { default: init, Session, createViewport, createFilmViewport } = await import('/pkg/wurld.js')
  const { makeExposure } = await import('/exposure.js')
  await init()
  const session = new Session()
  if (!navigator.gpu) throw Error('This capture needs a hardware WebGPU adapter')
  // Keep readback failure visible even if the browser presents black after
  // a device reset. Let one exposure finish before starting the next.
  const request = GPUAdapter.prototype.requestDevice
  let gpu, failed
  GPUAdapter.prototype.requestDevice = async function (...args) {
    gpu = await request.apply(this, args)
    gpu.addEventListener('uncapturederror', event => { failed = event.error.message })
    gpu.lost.then(info => { failed = 'WebGPU device lost: ' + info.reason + ' ' + info.message })
    return gpu
  }
  for (const file of assets) session.addAsset(await (await fetch(file)).text())
  for (const file of data) session.addData(file.slice(9), new Uint8Array(await (await fetch(file)).arrayBuffer()))
  // Mirror the viewer's moving layer and GPU wind. Cook the survey just once.
  const inputs = graph.nodes.assembled.inputs
  const actors = inputs.actors
  delete inputs.actors
  inputs.geometry = inputs.geometry.map(key => graph.nodes[key].type === 'wind' ? graph.nodes[key].inputs.geometry : key)
  session.setGraph(JSON.stringify(graph))
  const result = JSON.parse(session.cookOpen(0, 24, 0, ''))
  if (!result.ok) throw Error(JSON.stringify(result.error))
  const canvas = document.querySelector('canvas')
  canvas.width = width
  canvas.height = height
  const vp = path ? await createFilmViewport(canvas, width, height, JSON.stringify(path))
    : await createViewport(canvas, width, height, false)
  GPUAdapter.prototype.requestDevice = request
  if (vp.backend() !== 'webgpu' || !gpu) throw Error('WebGPU required')
  const finish = async () => {
    await gpu.queue.onSubmittedWorkDone()
    if (failed) throw Error(failed)
  }
  vp.setQuality('high')
  vp.setAutoExposure(true)
  vp.setPhotoGrade(true)
  vp.setWindFromPlace(session, 0)
  vp.setShadows(true)
  const capture = document.createElement('canvas')
  capture.width = width
  capture.height = height
  const ctx = capture.getContext('2d', { alpha: false, willReadFrequently: true })
  function checkImage(data, time) {
    // Stagger the samples across rows. The opening and closing fades can
    // be very dark, so inspect a warm exposure before applying either.
    for (let i = 0; i < data.length; i += 4 * 193) {
      if (data[i] || data[i + 1] || data[i + 2]) return
    }
    throw Error('Empty frame at ' + time)
  }
  let integrate
  window.expose = async ({ poses, warm, board, level }) => {
    let pixels
    function draw(pose) {
      vp.setActors(session, actors, pose.actor * 24, 24, 0)
      vp.render(session, JSON.stringify(pose.camera), pose.time)
    }
    for (const pose of warm) {
      draw(pose)
      await finish()
    }
    for (const [i, pose] of poses.entries()) {
      draw(pose)
      // The WebGPU texture expires at presentation. Copy before yielding.
      ctx.drawImage(canvas, 0, 0)
      await finish()
      const data = ctx.getImageData(0, 0, width, height).data
      checkImage(data, pose.time)
      if (!board) {
        integrate ??= makeExposure(width * height)
        pixels = integrate(data, i, poses.length, level)
      }
    }
    if (warm.length) {
      const s = JSON.parse(vp.stats())
      if (s.quality !== (path ? 'max' : 'high')) throw Error('Unexpected capture quality ' + s.quality)
      console.log(s.quality, s.triangles, 'triangles', s.visible_instances, 'instances', s.msaa, 'MSAA', JSON.stringify(s.passes))
    }
    if (board) return capture.toDataURL('image/jpeg', .96).split(',')[1]
    if (!pixels) throw Error('Empty shutter')
    if (timing) return
    const response = await fetch('/frame', { method: 'POST', body: new Blob([pixels]) })
    if (!response.ok) throw Error('Frame encoding failed ' + response.status)
  }
  return vp.backend()
}

const wanted = shots.filter(s => !selection.length || selection.includes(s.id))
const space = () => {
  const stat = statfsSync(output)
  if (stat.bavail * stat.bsize < 95 * 1024 * 1024) throw Error('Low disk space. Finished clips are safe.')
}
// Isolate temporal history, the light meter and the GPU allocation lifetime
// at a cut. Draft panels can share a browser.
let browser, page, problem
async function open(shot) {
  problem = undefined
  browser = await launchBrowser({ hardware: true })
  page = await browser.newPage({ viewport: { width: 640, height: 360 } })
  page.on('pageerror', e => { problem = e })
  page.on('console', m => {
    if (m.type() === 'error') problem = Error(m.text())
    if (m.type() !== 'warning') console.log(m.type(), m.text().slice(0, 950))
  })
  await page.goto(origin)
  const path = max && filmPath(shot, flight)
  const backend = await page.evaluate(prepare, { assets, data, graph, width, height, path })
  console.log(backend, width, height, 'minimum samples', samples)
}
async function capture(shot) {
  const file = join(output, shot.id)
  space()
  if (!page) await open(shot)
  const start = performance.now()
  let encoder, done
  try {
    if (!board) {
      encoder = spawn('ffmpeg', ['-loglevel', 'error', '-y', '-f', 'rawvideo', '-pix_fmt', 'rgba',
        '-s:v', width + 'x' + height, '-framerate', String(fps), '-i', 'pipe:0', '-an', '-filter_threads', '2',
        '-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p', '-colorspace', 'bt709',
        '-color_primaries', 'bt709', '-color_trc', 'bt709', '-c:v', 'libx264', '-threads', '3',
        '-preset', 'fast', '-rc-lookahead', '17', '-crf', '16', '-maxrate', '42M', '-bufsize', '60M', '-video_track_timescale', '90000',
        file + '.part.mp4'], { stdio: ['pipe', 'ignore', 'inherit'] })
      pipe = encoder.stdin
      done = once(encoder, 'close').catch(error => {
        problem = error
        return [1]
      })
      pipe.on('error', e => { problem = e })
    }
    const frames = board ? [0, Math.floor(shot.frames / 2), shot.frames - 1]
      : Array.from({ length: shot.frames }, (_, i) => i)
    let exposures = 0
    for (const [i, frame] of frames.entries()) {
      const poses = board ? [sample(shot, frame, flight)] : frameSamples(shot, frame, flight, samples)
      exposures += poses.length
      const time = shot.offset + frame
      const level = Math.max(0, Math.min(1, time / 13, (totalFrames - time - 1) / 27))
      pending = !board
      const warm = board ? [poses[0], poses[0]] : i ? [] : preRoll(shot, flight)
      const jpg = await page.evaluate(req => window.expose(req), { poses, board, warm, level })
      if (problem) throw problem
      if (pending) throw Error('Missing frame')
      if (board) writeFileSync(file + '-' + i + '.jpg', Buffer.from(jpg, 'base64'))
      if (!(i % 15)) {
        space()
        console.log(shot.id, i + 1, '/', frames.length, Math.round(performance.now() - start) + 'ms')
      }
    }
    if (!board) {
      pipe.end()
      pipe = undefined
      const [code] = await done
      if (code !== 0) throw Error('Encoder failed')
      renameSync(file + '.part.mp4', file + '.mp4')
    }
    const elapsed = performance.now() - start
    console.log('done', shot.id, Math.round(elapsed) + 'ms', exposures, 'exposures over',
      frames.length, 'frames,', Math.round(elapsed / frames.length) + 'ms/frame')
  } finally {
    pending = false
    if (pipe) {
      pipe.end()
      pipe = undefined
      await done
    }
  }
}
async function close() {
  await browser?.close()
  page = browser = undefined
}

async function record() {
  console.log(totalFrames, 'frames', totalFrames / fps, 's')
  for (const shot of wanted) {
    try {
      await capture(shot)
    } catch (error) {
      // A transient GPU reset invalidates every temporal buffer. Restart
      // this take once on a fresh device, never splice in a held frame.
      if (!/WebGPU device lost|external Instance reference|Page crashed|Empty frame/.test(error.message)) throw error
      console.warn(shot.id, error.message, 'Restarting this take')
      await close()
      await capture(shot)
    }
    if (max || !board) await close()
  }
}

try {
  if (timing) {
    const { benchmark } = await import('./teven-speed.mjs')
    await benchmark({ assets, data, graph, width, height, samples, origin, output, quality, prepare })
  } else await record()
} finally {
  await close()
  server.close()
}
