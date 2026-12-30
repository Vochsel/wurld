// The landing page's interactive oak, loaded as its stage comes into view.
// The poster is a path-traced still of the same script and camera; the live
// view fades in over it when its first frame is up. The numbers in the code
// are the script's promoted parameters, set with `setOverride`.

import { Engine } from '../engine/client'
import type { Camera, ViewStats } from '../engine/types'

const PLACE = 'library/places/landing-oak/place'
const ASSETS = ['library/assets/plant/english-oak.json']
/** The poster's shape and lens: the live camera matches them at any window size. */
const POSTER_ASPECT = 16 / 9
const FPS = 24
/** What the page may set, with the range each control allows (inside the script's own). */
const CONTROLS: Record<string, { min: number; max: number; step: number; text?: boolean; label: string }> = {
  age: { min: 4, max: 90, step: 1, label: 'Age of the oak in years, 4 to 90' },
  seed: { min: 0, max: 99, step: 1, label: 'Seed, 0 to 99: another seed is another tree' },
  hour: { min: 6, max: 18, step: 0.5, label: 'Hour of day, 6 to 18' },
  wind: { min: 0, max: 16, step: 1, text: true, label: 'Wind speed in metres per second, 0 to 16' },
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T
const canvas = $<HTMLCanvasElement>('live')
const traced = $<HTMLCanvasElement>('traced')
const stage = $('stage')
const status = $('status')
const code = $('code')
const traceButton = $<HTMLButtonElement>('trace')
const resetButton = $<HTMLButtonElement>('reset')
const query = new URLSearchParams(location.search)
const still = matchMedia('(prefers-reduced-motion: reduce)')

interface Hooks {
  live: boolean
  error: string | null
  cooks: number
  /** Frames asked for, cooked or not. */
  frames: number
  firstFrameMs: number | null
  cookMs: number | null
  stats: ViewStats | null
  values: Record<string, number>
  paused: boolean
  traced: { ms: number; width: number; height: number; samples: number } | null
  snapshot: (width?: number, height?: number) => number[]
}
const hooks: Hooks = {
  live: false,
  error: null,
  cooks: 0,
  frames: 0,
  firstFrameMs: null,
  cookMs: null,
  stats: null,
  values: {},
  paused: false,
  traced: null,
  snapshot(width = 48, height = 27) {
    const small = document.createElement('canvas')
    small.width = width
    small.height = height
    const g = small.getContext('2d')!
    g.drawImage(traced.classList.contains('on') ? traced : canvas, 0, 0, width, height)
    return [...g.getImageData(0, 0, width, height).data]
  },
}
;(window as unknown as { wurldLanding: Hooks }).wurldLanding = hooks

const say = (text: string, bad = false) => {
  status.textContent = text
  status.classList.toggle('bad', bad)
}

// ---- the code, with its numbers as controls --------------------------------

const defaults: Record<string, number> = {}
const inputs: Record<string, HTMLInputElement> = {}
let changed: (name: string) => void = () => {}

function showCode(source: string) {
  const lines = source.split('\n')
  const from = lines.findIndex((line) => line.startsWith('const p = params('))
  const to = lines.findIndex((line) => line.startsWith('export const oak'))
  if (from < 0 || to < from) return
  const block = document.createElement('code')
  for (const line of lines.slice(from, to + 1)) {
    const param = /^(\s+)(\w+): \{(.*)default: ("?)([\d.]+)"?(.*?)(?:, )?doc: "(.*)" \},$/.exec(line)
    if (param && CONTROLS[param[2]]) {
      const [, indent, name, before, quote, value, after, doc] = param
      const control = CONTROLS[name]
      const input = document.createElement('input')
      input.type = 'number'
      input.min = String(control.min)
      input.max = String(control.max)
      input.step = String(control.step)
      input.value = value
      input.id = `p-${name}`
      input.title = doc
      input.setAttribute('aria-label', control.label)
      input.inputMode = control.step < 1 ? 'decimal' : 'numeric'
      defaults[name] = hooks.values[name] = Number(value)
      inputs[name] = input
      input.addEventListener('input', () => changed(name))
      const key = document.createElement('span')
      key.className = 'k'
      key.textContent = name
      const hint = document.createElement('span')
      hint.className = 'c'
      hint.textContent = '"…"'
      hint.title = doc
      block.append(indent, key, `: {${before}default: ${quote}`, input, `${quote}${after}, doc: `, hint, ' },\n')
    } else if (line.trimStart().startsWith('//')) {
      const comment = document.createElement('span')
      comment.className = 'c'
      comment.textContent = line
      block.append(comment, '\n')
    } else block.append(`${line}\n`)
  }
  block.lastChild!.textContent = block.lastChild!.textContent!.replace(/\n$/, '')
  code.replaceChildren(block)
}

// ---- the camera: an orbit of the tree, started where the poster stands ------

let target: [number, number, number] = [0, 10, 0]
const home = { azimuth: 0, elevation: 0, radius: 1, fov: 42 }
const orbit = { azimuth: 0, elevation: 0, offset: 0 }
let idleFrom = performance.now()
let idleHeld = false

function setHome(camera: Camera) {
  target = camera.target
  const d = [camera.position[0] - target[0], camera.position[1] - target[1], camera.position[2] - target[2]]
  home.radius = Math.hypot(d[0], d[1], d[2])
  home.azimuth = Math.atan2(d[0], d[2])
  home.elevation = Math.asin(d[1] / home.radius)
  home.fov = camera.fov
  orbit.azimuth = home.azimuth
  orbit.elevation = home.elevation
}
function camera(now: number): Camera {
  // A slow sway either side of where the visitor left it; none with reduced motion.
  const sway = still.matches || idleHeld ? 0 : 0.2 * Math.sin(((now - idleFrom) / 1000) * ((2 * Math.PI) / 50))
  const azimuth = orbit.azimuth + sway
  const flat = Math.cos(orbit.elevation) * home.radius
  // The poster is 16 by 9 and covers the stage. A wider stage crops it top and bottom: narrow the lens to match.
  const aspect = stage.clientWidth / Math.max(1, stage.clientHeight)
  const half = Math.tan((home.fov * Math.PI) / 360) * Math.min(1, POSTER_ASPECT / aspect)
  return {
    position: [target[0] + Math.sin(azimuth) * flat, Math.max(0.6, target[1] + Math.sin(orbit.elevation) * home.radius), target[2] + Math.cos(azimuth) * flat],
    target,
    fov: (Math.atan(half) * 360) / Math.PI,
  }
}

function controls(touch: () => void) {
  let from: { x: number; y: number; azimuth: number; elevation: number } | null = null
  canvas.addEventListener('pointerdown', (event) => {
    if (event.button !== 0) return
    // Fold the sway into the orbit so the picture does not jump.
    orbit.azimuth = Math.atan2(camera(performance.now()).position[0] - target[0], camera(performance.now()).position[2] - target[2])
    idleHeld = true
    from = { x: event.clientX, y: event.clientY, azimuth: orbit.azimuth, elevation: orbit.elevation }
    canvas.setPointerCapture(event.pointerId)
    canvas.classList.add('drag')
  })
  canvas.addEventListener('pointermove', (event) => {
    if (!from) return
    orbit.azimuth = from.azimuth - ((event.clientX - from.x) / canvas.clientWidth) * 3.2
    // A finger moving up or down scrolls the page (touch-action: pan-y); only a mouse tilts.
    if (event.pointerType === 'mouse') orbit.elevation = Math.min(0.5, Math.max(-0.21, from.elevation + ((event.clientY - from.y) / canvas.clientHeight) * 1.2))
    touch()
  })
  const release = () => {
    from = null
    canvas.classList.remove('drag')
  }
  canvas.addEventListener('pointerup', release)
  canvas.addEventListener('pointercancel', release)
  canvas.addEventListener('keydown', (event) => {
    const turn = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : 0
    if (!turn) return
    event.preventDefault()
    idleHeld = true
    orbit.azimuth += turn * 0.12
    touch()
  })
}

// ---- start -----------------------------------------------------------------

function pixels(maxPixels = 2_000_000) {
  const ratio = Math.min(window.devicePixelRatio || 1, 2)
  let width = stage.clientWidth * ratio
  let height = stage.clientHeight * ratio
  const scale = Math.min(1, Math.sqrt(maxPixels / (width * height)))
  width = Math.max(2, Math.round(width * scale))
  height = Math.max(2, Math.round(height * scale))
  return { width, height }
}
const text = (path: string) => fetch(path).then((r) => (r.ok ? r.text() : Promise.reject(new Error(`${path}: ${r.status}`))))
const canGl = () => {
  if (query.has('nogl')) return false
  if ('gpu' in navigator && !query.has('webgl')) return true
  try {
    return !!document.createElement('canvas').getContext('webgl2')
  } catch {
    return false
  }
}

async function main() {
  const began = performance.now()
  const script = text(`${PLACE}.js`).then(showCode)
  if (!canGl()) {
    await script.catch(() => {})
    for (const input of Object.values(inputs)) input.disabled = true
    hooks.error = 'no-gl'
    say('This browser offers neither WebGPU nor WebGL 2, so the engine cannot draw here. The picture is a path-traced still of the same script.', true)
    return
  }
  const size = pixels()
  canvas.width = size.width
  canvas.height = size.height
  const [engine, graph, ...assets] = await Promise.all([
    Engine.start(canvas, { webgl: query.has('webgl'), inline: query.has('inline') }),
    text(`${PLACE}.json`),
    ...ASSETS.map(text),
  ])
  await script
  await engine.addAssets(assets)
  const opened = await engine.open(graph)
  if (!opened.ok) throw new Error(opened.error?.text ?? 'the place did not open')
  // Software rasterisers can keep the browser compositor waiting for many
  // seconds per frame. Keep the full lighting and the same seed at a lower
  // geometric detail. Unknown adapters get the normal hardware settings.
  const software = /swiftshader|llvmpipe|softpipe|software rasterizer|microsoft basic render/i.test(engine.info.adapter)
  const resize = () => {
    const next = pixels(software ? 220_000 : undefined)
    engine.resize(next.width, next.height)
  }
  if (software) {
    resize()
    await engine.setParam('english_oak', 'lod', 3)
    await engine.setParam('ground_cover', 'limit', 11_500)
  }
  const meta = JSON.parse(graph).nodes?.out?.params ?? {}
  setHome({ position: meta.camera_position ?? [10.5, 1.5, 35], target: meta.camera_target ?? target, fov: meta.fov ?? 42 })

  let visible = true
  let tracing = false
  let dirty = true
  let moved = true
  let growing = false
  let lastCook = 0
  let clock = 0
  let clockAt = performance.now()
  let paused = false
  const running = () => !paused
  const time = () => (paused || still.matches ? clock : clock + (performance.now() - clockAt) / 1000)
  /** Stops the clock and the cooks while the picture is off screen, the tab hidden or a trace running. */
  const sync = () => {
    const want = !visible || document.hidden || tracing
    if (want && !paused) {
      clock = time()
      paused = true
    } else if (!want && paused) {
      clockAt = performance.now()
      paused = false
    }
    hooks.paused = paused
  }
  const touch = () => (dirty = true)
  const turn = () => (moved = true)

  let waitingForFrame = false
  engine.onStats = (stats) => {
    waitingForFrame = false
    hooks.stats = stats
    if (hooks.live) return
    hooks.live = true
    hooks.firstFrameMs = performance.now() - began
    canvas.classList.add('on')
    report()
  }
  engine.onRenderError = (message) => fail(new Error(message))
  const backend = engine.info.backend.toLowerCase().includes('webgpu') ? 'WebGPU' : 'WebGL 2'
  function report() {
    if (growing || tracing || !hooks.stats) return
    const millions = (hooks.stats.triangles / 1e6).toFixed(1)
    const preview = software ? 'Software preview' : 'Live'
    say(`${preview} on ${backend} · ${millions} million triangles a frame. This tree took ${((hooks.cookMs ?? 0) / 1000).toFixed(1)} s to grow here. Drag the picture to walk round it.`)
  }

  /** One cook, after a number changed. The wind that moves the tree between cooks is the renderer's own. */
  async function cook() {
    // Cleared first: a number changed during the cook asks for another.
    dirty = false
    const start = performance.now()
    const result = (await engine.cook(0, FPS, 0)) as { ok?: boolean; error?: { text?: string } } | null
    if (!result) return touch()
    if (result.ok === false) throw new Error(result.error?.text ?? 'the cook failed')
    lastCook = performance.now() - start
    hooks.cooks++
    if (growing || hooks.cookMs === null) {
      hooks.cookMs = lastCook
      growing = false
    }
    moved = true
    if (hooks.live) report()
  }
  let busy = false
  function loop() {
    if (running() && !busy) {
      if (dirty) {
        busy = true
        cook().then(
          () => (busy = false),
          (error) => fail(error),
        )
      } else if (!waitingForFrame && (moved || !still.matches)) {
        moved = false
        waitingForFrame = software
        engine.setCamera(camera(performance.now()), time())
        hooks.frames++
      }
    }
    requestAnimationFrame(loop)
  }

  changed = (name) => {
    const control = CONTROLS[name]
    const raw = Number(inputs[name].value)
    if (inputs[name].value === '' || !Number.isFinite(raw)) return
    const value = Math.min(control.max, Math.max(control.min, raw))
    if (value === hooks.values[name]) return
    hooks.values[name] = value
    resetButton.hidden = Object.keys(defaults).every((key) => hooks.values[key] === defaults[key])
    clearTimeout(pending)
    pending = window.setTimeout(async () => {
      if (name === 'age' || name === 'seed') {
        growing = true
        say(`Growing a ${hooks.values.age}-year oak from seed ${hooks.values.seed}.`)
      }
      leaveTrace()
      await engine.setOverride(name, control.text ? String(value) : value)
      touch()
    }, 280)
  }
  let pending = 0
  for (const input of Object.values(inputs))
    input.addEventListener('change', () => {
      const control = CONTROLS[input.id.slice(2)]
      input.value = String(Math.min(control.max, Math.max(control.min, Number(input.value) || control.min)))
    })
  resetButton.addEventListener('click', () => {
    for (const [name, value] of Object.entries(defaults)) {
      inputs[name].value = String(value)
      changed(name)
      if (hooks.values[name] === value) void engine.setOverride(name, null).then(touch)
    }
    orbit.azimuth = home.azimuth
    orbit.elevation = home.elevation
    idleHeld = false
    idleFrom = performance.now()
    resetButton.hidden = true
  })

  new IntersectionObserver((entries) => {
    visible = entries[entries.length - 1].isIntersecting
    sync()
  }).observe(stage)
  document.addEventListener('visibilitychange', sync)
  new ResizeObserver(() => {
    resize()
    turn()
  }).observe(stage)
  controls(turn)
  engine.setLook({ wind: !still.matches })

  // "Path trace this view": the CPU path tracer, in this page, on the camera as it stands.
  function leaveTrace() {
    traced.classList.remove('on')
    if (traceButton.dataset.shown) {
      traceButton.textContent = 'Path trace this view'
      delete traceButton.dataset.shown
    }
  }
  if (engine.info.pathTrace) {
    traceButton.hidden = false
    traceButton.addEventListener('click', async () => {
      if (traceButton.dataset.shown) {
        leaveTrace()
        report()
        return
      }
      const width = 512
      const height = Math.max(2, Math.round((width * stage.clientHeight) / stage.clientWidth / 2) * 2)
      const samples = 8
      tracing = true
      sync()
      traceButton.disabled = true
      say(`Path tracing ${width} by ${height} at ${samples} samples a pixel, on the CPU in this page. The live view waits.`)
      const start = performance.now()
      try {
        while (busy) await new Promise((done) => setTimeout(done, 30))
        const rgba = await engine.pathTrace(width, height, samples, camera(performance.now()), time())
        traced.width = width
        traced.height = height
        traced.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(rgba), width, height), 0, 0)
        traced.hidden = false
        traced.classList.add('on')
        hooks.traced = { ms: performance.now() - start, width, height, samples }
        traceButton.textContent = 'Back to live'
        traceButton.dataset.shown = '1'
        say(`Path traced in ${(hooks.traced.ms / 1000).toFixed(1)} s: ${width} by ${height}, ${samples} samples a pixel, by the same code that renders the films.`)
      } catch (error) {
        say(`The path trace failed: ${error instanceof Error ? error.message : error}`, true)
      }
      traceButton.disabled = false
      tracing = false
      sync()
    })
    canvas.addEventListener('pointerdown', () => traceButton.dataset.shown && (leaveTrace(), report()))
  }

  say('Growing the oak in this page.')
  growing = true
  requestAnimationFrame(loop)
}

function fail(error: unknown) {
  const message = error instanceof Error ? error.message : String(error)
  hooks.error = message
  canvas.classList.remove('on')
  say(`The live view could not start (${message}). The picture is a path-traced still of the same script.`, true)
}

main().catch(fail)
