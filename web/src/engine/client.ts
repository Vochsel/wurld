// The studio's handle on the engine. Every call is asynchronous: the engine
// usually runs in a worker and draws to the viewport canvas from there, so
// the interface stays live while a place cooks.

import type { HostEvent, Request } from './host'
import type {
  Camera,
  CookResult,
  EngineInfo,
  NodeType,
  RouteSamples,
  SubjectBounds,
  StoryFrame,
  StoryInfo,
  ViewStats,
} from './types'

type Send = (request: Request, transfer?: Transferable[]) => Promise<unknown>

export interface EngineOptions {
  /** Use WebGL2 even where WebGPU is offered. */
  webgl?: boolean
  /** Run on the main thread even where a worker could be used. */
  inline?: boolean
}

export class Engine {
  info!: EngineInfo
  onStats: (stats: ViewStats) => void = () => {}
  onRenderError: (message: string) => void = () => {}

  private send!: Send
  private cooking = false
  private queued: { start: () => void; cancel: () => void } | null = null

  static async start(canvas: HTMLCanvasElement, options: EngineOptions = {}): Promise<Engine> {
    const engine = new Engine()
    const width = Math.max(1, canvas.width)
    const height = Math.max(1, canvas.height)
    const webgl = options.webgl || !('gpu' in navigator)
    const threaded = !options.inline && typeof canvas.transferControlToOffscreen === 'function'
    const event = (data: HostEvent) => {
      if (data.event === 'stats') engine.onStats({ ...JSON.parse(data.stats), ms: data.ms })
      else engine.onRenderError(data.message)
    }
    if (threaded) {
      const worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' })
      const waiting = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>()
      let next = 1
      worker.onmessage = (message) => {
        const data = message.data
        if (data.event) return event(data)
        const entry = waiting.get(data.id)
        if (!entry) return
        waiting.delete(data.id)
        if ('error' in data) entry.reject(new Error(data.error))
        else entry.resolve(data.result)
      }
      worker.onerror = (error) => {
        for (const entry of waiting.values()) entry.reject(new Error(error.message || 'the engine worker failed'))
        waiting.clear()
      }
      engine.send = (request, transfer = []) =>
        new Promise((resolve, reject) => {
          const id = next++
          waiting.set(id, { resolve, reject })
          worker.postMessage({ id, request }, transfer)
        })
      const offscreen = canvas.transferControlToOffscreen()
      const info = (await engine.send({ op: 'init', canvas: offscreen, width, height, webgl }, [offscreen])) as EngineInfo
      engine.info = { ...info, threaded: true }
    } else {
      const { EngineHost } = await import('./host')
      const host = new EngineHost(event)
      engine.send = (request) => host.handle(request)
      const info = (await engine.send({ op: 'init', canvas, width, height, webgl })) as EngineInfo
      engine.info = { ...info, threaded: false }
    }
    return engine
  }

  addAssets(files: string[]) {
    return this.send({ op: 'assets', files }) as Promise<({ ok: true; id: string } | { ok: false; message: string })[]>
  }
  addPlaces(files: string[]) {
    return this.send({ op: 'places', files }) as Promise<({ ok: true; id: string } | { ok: false; message: string })[]>
  }
  addData(path: string, bytes: ArrayBuffer) {
    return this.send({ op: 'data', path, bytes }, [bytes])
  }
  assetSchema(id: string) {
    return this.send({ op: 'assetSchema', id }) as Promise<NodeType>
  }
  /** The viewer can take a moving node off the scene's inputs and draw it separately. */
  open(json: string, actors = '') {
    return this.send({ op: 'open', json, actors }) as Promise<{ ok: boolean; error?: { text: string } }>
  }
  update(json: string) {
    return this.send({ op: 'update', json }) as Promise<{ ok: boolean; error?: { text: string } }>
  }
  setOverride(name: string, value: unknown) {
    return this.send({ op: 'override', name, value: JSON.stringify(value ?? null) })
  }

  /**
   * Cooks the open graph. Only one cook runs at a time; while one runs, the
   * newest request waits and older waiting ones are dropped (they resolve to
   * null), so dragging a slider never queues up stale cooks.
   */
  cook(frame: number, fps: number, seed: number, node = ''): Promise<CookResult | null> {
    return this.serial(() => this.send({ op: 'cook', frame, fps, seed, node }) as Promise<CookResult>)
  }
  /** Cooks the open story at `time` seconds; `useCamera` also looks through the shot's camera. */
  storyFrame(time: number, useCamera: boolean): Promise<StoryFrame | null> {
    return this.serial(() => this.send({ op: 'storyFrame', time, useCamera }) as Promise<StoryFrame>)
  }
  get busy() {
    return this.cooking
  }

  private serial<T>(run: () => Promise<T>): Promise<T | null> {
    return new Promise((resolve, reject) => {
      const start = () => {
        this.cooking = true
        // The next request starts before this one's caller hears back, so
        // `busy` is already right when they look.
        const finish = () => {
          const queued = this.queued
          this.queued = null
          this.cooking = false
          queued?.start()
        }
        run().then(
          (value) => {
            finish()
            resolve(value)
          },
          (error) => {
            finish()
            reject(error)
          },
        )
      }
      if (!this.cooking) return start()
      // Whoever was waiting has been superseded.
      this.queued?.cancel()
      this.queued = { start, cancel: () => resolve(null) }
    })
  }

  loadStory(json: string) {
    return this.send({ op: 'loadStory', json }) as Promise<StoryInfo | { ok: false; error: { text: string } }>
  }
  closeStory() {
    return this.send({ op: 'closeStory' })
  }
  /** A replay may seek the actors while wind and water keep their own clock. */
  setCamera(camera: Camera, time: number, actorTime?: number) {
    void this.send({ op: 'camera', camera, time, actorTime })
  }
  setAnimate(on: boolean) {
    void this.send({ op: 'animate', on })
  }
  resize(width: number, height: number) {
    void this.send({ op: 'resize', width, height })
  }
  setExposure(stops: number) {
    void this.send({ op: 'exposure', stops })
  }
  setShadows(on: boolean) {
    void this.send({ op: 'shadows', on })
  }
  exportObj() {
    return this.send({ op: 'exportObj' }) as Promise<string>
  }
  exportGlb() {
    return this.send({ op: 'exportGlb' }) as Promise<Uint8Array>
  }
  /** A graph file written as the script that makes it. */
  toJs(json: string) {
    return this.send({ op: 'toJs', json }) as Promise<string>
  }
  /** The hash of a graph file: the same as `wurld hash` gives natively. */
  graphHash(json: string) {
    return this.send({ op: 'graphHash', json }) as Promise<string>
  }
  /** Sets one parameter of a node of the open graph; `null` restores its default. */
  setParam(node: string, name: string, value: unknown) {
    return this.send({ op: 'param', node, name, value: JSON.stringify(value ?? null) })
  }
  /** The scene from above: see `Session.groundMap`. */
  groundMap(n: number, window?: [number, number, number, number]) {
    return this.send({ op: 'ground', n, window }) as Promise<Float32Array>
  }
  routes(step = 0.1) {
    return this.send({ op: 'routes', step }) as Promise<RouteSamples[]>
  }
  subjects() {
    return this.send({ op: 'subjects' }) as Promise<SubjectBounds[]>
  }
  /** A ripple on the water at a point, where the renderer can draw one. Resolves to whether it can. */
  addRipple(x: number, z: number, strength = 1) {
    return this.send({ op: 'ripple', x, z, strength }) as Promise<boolean>
  }
  /** The renderer's own resolution scale, where it has one. Resolves to whether it has. */
  setRenderScale(scale: number) {
    return this.send({ op: 'renderScale', scale }) as Promise<boolean>
  }
  /** How the renderer draws: its own wind on the plants (no cook), a quality, rain from 0 to 1,
   *  and a light meter as `wurld render` has instead of a fixed exposure. */
  setLook(look: { wind?: boolean; quality?: 'smooth' | 'auto' | 'high'; rain?: number; meter?: boolean; photo?: boolean }) {
    void this.send({ op: 'look', ...look })
  }
  pathTrace(width: number, height: number, samples: number, camera: Camera, time: number) {
    return this.send({ op: 'pathTrace', width, height, samples, camera, time }) as Promise<Uint8Array>
  }
}
