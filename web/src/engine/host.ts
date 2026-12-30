// The engine's host: owns the wasm session and the viewport, and answers
// requests. It runs inside a worker (worker.ts) so that a long cook never
// freezes the interface, or on the main thread where a canvas cannot be
// handed to a worker.

import init, { Session, Viewport, createViewport, graphHash, node_catalog, toJs, version } from './pkg/wurld.js'
import type { Camera } from './types'

export type Request =
  | { op: 'init'; canvas: OffscreenCanvas | HTMLCanvasElement; width: number; height: number; webgl: boolean }
  | { op: 'assets'; files: string[] }
  | { op: 'places'; files: string[] }
  | { op: 'data'; path: string; bytes: ArrayBuffer }
  | { op: 'assetSchema'; id: string }
  | { op: 'open'; json: string; actors?: string }
  | { op: 'update'; json: string }
  | { op: 'override'; name: string; value: string }
  | { op: 'cook'; frame: number; fps: number; seed: number; node: string }
  | { op: 'loadStory'; json: string }
  | { op: 'closeStory' }
  | { op: 'storyFrame'; time: number; useCamera: boolean }
  | { op: 'camera'; camera: Camera; time: number; actorTime?: number }
  | { op: 'animate'; on: boolean }
  | { op: 'resize'; width: number; height: number }
  | { op: 'exposure'; stops: number }
  | { op: 'shadows'; on: boolean }
  | { op: 'exportObj' }
  | { op: 'exportGlb' }
  | { op: 'toJs'; json: string }
  | { op: 'graphHash'; json: string }
  | { op: 'param'; node: string; name: string; value: string }
  | { op: 'ground'; n: number; window?: [number, number, number, number] }
  | { op: 'routes'; step: number }
  | { op: 'subjects' }
  | { op: 'ripple'; x: number; z: number; strength: number }
  | { op: 'renderScale'; scale: number }
  | { op: 'look'; wind?: boolean; quality?: 'smooth' | 'auto' | 'high'; rain?: number; meter?: boolean; photo?: boolean }
  | { op: 'pathTrace'; width: number; height: number; samples: number; camera: Camera; time: number }

export type HostEvent = { event: 'stats'; stats: string; ms: number } | { event: 'renderError'; message: string }

/** Calls a renderer may or may not have yet; each is looked for before use. */
interface Optional {
  addRipple?: (x: number, y: number, z: number, time: number, strength: number) => void
  setRenderScale?: (scale: number) => void
}

const now = () => performance.now()

export class EngineHost {
  private session: Session | null = null
  private viewport: Viewport | null = null
  private camera = ''
  private time = 0
  private actorTime?: number
  private dirty = false
  private animate = false
  /** The renderer blows on the plants itself, frame by frame, with the place's wind. */
  private wind = false
  /** Only the moving viewer opts in. Poses are sampled on the render clock. */
  private actors: { node: string; fps: number; seed: number; frame?: number } | null = null
  private scheduled = false
  private clock = 0
  private lastStats = 0
  private failed = ''
  private ready = false
  private statsTimer: ReturnType<typeof setTimeout> | undefined
  private canvas: OffscreenCanvas | HTMLCanvasElement | null = null

  constructor(private emit: (event: HostEvent) => void) {}

  async handle(request: Request): Promise<unknown> {
    switch (request.op) {
      case 'init': {
        await init()
        this.session = new Session()
        let viewport: Viewport
        try {
          viewport = await createViewport(request.canvas, request.width, request.height, request.webgl)
        } catch (error) {
          if (request.webgl) throw error
          // WebGPU is advertised but would not start: fall back to WebGL2.
          viewport = await createViewport(request.canvas, request.width, request.height, true)
        }
        this.viewport = viewport
        this.canvas = request.canvas
        return {
          version: version(),
          backend: viewport.backend(),
          adapter: viewport.adapter(),
          catalog: JSON.parse(node_catalog()),
          // RENDER HOOK. The studio shows its "Render" button only when this is
          // true. Today it is the session's `render` (a still, in one call).
          // When wurld-web gains its path tracing API, test for it here and
          // call it in the `pathTrace` case below; nothing else needs to change.
          pathTrace: typeof (Session.prototype as { render?: unknown }).render === 'function',
          // Optional calls of the renderer, used by the viewer where they exist.
          ripple: typeof (viewport as unknown as Optional).addRipple === 'function',
          renderScale: typeof (viewport as unknown as Optional).setRenderScale === 'function',
        }
      }
      case 'assets':
        return request.files.map((json) => this.attempt(() => this.need().addAsset(json)))
      case 'places':
        return request.files.map((json) => this.attempt(() => this.need().addPlace(json)))
      case 'data':
        this.need().addData(request.path, new Uint8Array(request.bytes))
        return null
      case 'assetSchema':
        return JSON.parse(this.need().assetSchema(request.id))
      case 'open': {
        const session = this.need()
        const opened = JSON.parse(session.setGraph(request.json))
        if (opened.ok && (this.actors || request.actors)) {
          // The renderer retains the moving layer across a scene relight. A
          // different document must explicitly release the old one.
          if (this.actors) this.viewport?.setActors(session, '', 0, 24, 0)
          this.actors = request.actors ? { node: request.actors, fps: 24, seed: 0 } : null
          this.actorTime = undefined
          this.ready = false
        }
        return opened
      }
      case 'update':
        return JSON.parse(this.need().updateGraph(request.json))
      case 'override':
        this.need().setOverride(request.name, request.value)
        return null
      case 'cook': {
        const start = now()
        const result = JSON.parse(this.need().cookOpen(request.frame, request.fps, request.seed, request.node))
        result.ms = now() - start
        // No frame is asked for here: the studio answers every cook with the
        // camera to look through, and that draws. A new document is then
        // never shown for a moment through the previous one's camera.
        if (result.ok && result.scene) {
          this.ready = true
          if (this.actors) {
            this.actors.fps = request.fps > 0 ? request.fps : 24
            this.actors.seed = request.seed
            // Overrides can move a character even on a paused frame.
            this.actors.frame = undefined
          }
        }
        return result
      }
      case 'loadStory':
        return JSON.parse(this.need().loadStory(request.json))
      case 'closeStory':
        this.need().closeStory()
        return null
      case 'storyFrame': {
        const start = now()
        const result = JSON.parse(this.need().storyFrame(request.time))
        result.ms = now() - start
        if (result.ok) {
          if (request.useCamera) this.camera = JSON.stringify(result.camera)
          this.time = request.time
          this.ready = true
        }
        this.touch()
        return result
      }
      case 'camera':
        this.camera = JSON.stringify(request.camera)
        this.time = request.time
        this.actorTime = request.actorTime
        this.touch()
        return null
      case 'animate':
        this.animate = request.on
        this.clock = now()
        this.touch()
        return null
      case 'resize': {
        const width = Math.max(1, Math.round(request.width))
        const height = Math.max(1, Math.round(request.height))
        // The WebGL backend draws into the canvas as it is; size it first.
        if (this.canvas && (this.canvas.width !== width || this.canvas.height !== height)) {
          this.canvas.width = width
          this.canvas.height = height
        }
        this.viewport?.resize(width, height)
        this.touch()
        return null
      }
      case 'exposure':
        this.viewport?.setExposure(request.stops)
        this.touch()
        return null
      case 'shadows':
        this.viewport?.setShadows(request.on)
        this.touch()
        return null
      case 'param':
        this.need().setParam(request.node, request.name, request.value)
        return null
      case 'ground':
        return this.need().groundMap(request.n, ...(request.window ?? [0, 0, 0, 0]))
      case 'routes':
        return JSON.parse(this.need().routes(request.step))
      case 'subjects':
        return JSON.parse(this.need().subjects())
      case 'ripple': {
        const viewport = this.viewport as unknown as Optional | null
        if (!viewport?.addRipple) return false
        viewport.addRipple(request.x, 0, request.z, this.time, request.strength)
        this.touch()
        return true
      }
      case 'renderScale': {
        const viewport = this.viewport as unknown as Optional | null
        if (!viewport?.setRenderScale) return false
        viewport.setRenderScale(request.scale)
        this.touch()
        return true
      }
      case 'look':
        if (request.quality) this.viewport?.setQuality(request.quality)
        if (request.rain !== undefined) this.viewport?.setRain(request.rain)
        if (request.meter !== undefined) this.viewport?.setAutoExposure(request.meter)
        if (request.photo !== undefined) this.viewport?.setPhotoGrade(request.photo)
        if (request.wind !== undefined) this.wind = request.wind
        if (request.wind === false) this.viewport?.setWind(0, 0, 0)
        this.touch()
        return null
      case 'exportObj':
        return this.need().exportObj()
      case 'exportGlb':
        return this.need().exportGlb()
      case 'toJs':
        return toJs(request.json)
      case 'graphHash':
        return graphHash(request.json)
      case 'pathTrace':
        // RENDER HOOK: see `init` above.
        return this.need().render(
          request.width,
          request.height,
          request.samples,
          JSON.stringify(request.camera),
          request.time,
        )
    }
  }

  private need(): Session {
    if (!this.session) throw new Error('the engine has not started')
    return this.session
  }

  private attempt(run: () => string): { ok: true; id: string } | { ok: false; message: string } {
    try {
      return { ok: true, id: run() }
    } catch (error) {
      return { ok: false, message: String((error as Error).message ?? error) }
    }
  }

  /** Asks for a frame. Frames are drawn at most once per display refresh. */
  private touch() {
    this.dirty = true
    if (this.scheduled) return
    this.scheduled = true
    const frame = () => {
      this.scheduled = false
      this.draw()
      if (this.animate) this.touch()
    }
    if (typeof requestAnimationFrame === 'function') requestAnimationFrame(frame)
    else setTimeout(frame, 16)
  }

  private draw() {
    // Nothing is drawn until there is a scene: an empty sky says nothing.
    if (!this.viewport || !this.session || !this.camera || !this.ready || !(this.dirty || this.animate)) return
    this.dirty = false
    const start = now()
    if (this.animate) {
      this.time += (start - this.clock) / 1000
      this.clock = start
    }
    try {
      if (this.actors) {
        const { node, fps, seed } = this.actors
        // An explicit transport can address a subframe of a high-rate
        // capture. Preserve the graph's fps for $F, $T and cached poses.
        const frame = this.actorTime == null ? Math.floor(this.time * fps) : this.actorTime * fps
        if (frame !== this.actors.frame) {
          this.viewport.setActors(this.session, node, frame, fps, seed)
          this.actors.frame = frame
        }
      }
      if (this.wind) this.viewport.setWindFromPlace(this.session, this.time)
      this.viewport.render(this.session, this.camera, this.time)
      this.failed = ''
    } catch (error) {
      const message = String((error as Error).message ?? error)
      if (message !== this.failed) this.emit({ event: 'renderError', message })
      this.failed = message
      return
    }
    // Statistics go out at most five times a second, and always for the last frame.
    const ms = now() - start
    const report = () => {
      this.lastStats = now()
      if (this.viewport) this.emit({ event: 'stats', stats: this.viewport.stats(), ms })
    }
    clearTimeout(this.statsTimer)
    if (start - this.lastStats > 200) report()
    else this.statsTimer = setTimeout(report, 200)
  }
}
