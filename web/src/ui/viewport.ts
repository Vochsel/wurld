// The 3D viewport: an orbit camera around the canvas the engine draws on,
// the list of the scene's own views, and the heads-up display.

import type { Engine } from '../engine/client'
import type { Camera, SceneInfo, ViewStats } from '../engine/types'
import type { Store } from '../state'
import { clamp, count, h, tidy } from './dom'

type V3 = [number, number, number]
const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
const add = (a: V3, b: V3): V3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
const mul = (a: V3, s: number): V3 => [a[0] * s, a[1] * s, a[2] * s]
const len = (a: V3) => Math.hypot(a[0], a[1], a[2])
const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
const norm = (a: V3): V3 => {
  const l = len(a) || 1
  return [a[0] / l, a[1] / l, a[2] / l]
}

const FREE = 'free'

export class Viewport {
  readonly element: HTMLElement
  readonly canvas: HTMLCanvasElement
  /** Fraction of device pixels drawn; lower is faster on slow GPUs. */
  scale = 1

  private target: V3 = [0, 1, 0]
  private distance = 12
  private yaw = 0.6
  private pitch = 0.35
  private fov = 45
  private view = FREE
  private scene: SceneInfo | null = null
  private framedFor = ''
  private engine: Engine | null = null
  private views: HTMLSelectElement
  private hud: HTMLElement
  private badge: HTMLElement
  private caption: HTMLElement
  private fade: HTMLElement
  private message: HTMLElement
  private size: [number, number] = [0, 0]

  constructor(private store: Store) {
    this.canvas = h('canvas', { tabIndex: 0, 'aria-label': '3D viewport' })
    this.views = h('select.ghost', { title: 'View (scene cameras)', onchange: () => this.pick(this.views.value) })
    this.hud = h('div.vp-stats')
    this.badge = h('button.vp-badge', { title: 'Return to the shot camera', onclick: () => this.onReturn() })
    this.caption = h('div.vp-caption')
    this.fade = h('div.vp-fade')
    this.message = h('div.vp-message')
    const exposure = h('input', {
      type: 'range',
      min: -4,
      max: 4,
      step: 0.1,
      value: 0,
      title: 'Exposure, in stops. Double-click to reset.',
      oninput: () => this.engine?.setExposure(Number(exposure.value)),
      ondblclick: () => {
        exposure.value = '0'
        this.engine?.setExposure(0)
      },
    })
    const shadows = h('button.ghost.on', {
      title: 'Sun shadows',
      onclick: () => {
        shadows.classList.toggle('on')
        this.engine?.setShadows(shadows.classList.contains('on'))
      },
    }, 'Shadows')
    const motion = h('button.ghost', {
      title: 'Keep drawing, so water and clouds move',
      onclick: () => {
        motion.classList.toggle('on')
        this.engine?.setAnimate(motion.classList.contains('on'))
      },
    }, 'Motion')
    const quality = h('select.ghost', {
      title: 'Resolution of the viewport',
      onchange: () => {
        this.scale = Number(quality.value)
        this.resized(true)
      },
    }, h('option', { value: 1 }, 'Full'), h('option', { value: 0.75 }, '¾'), h('option', { value: 0.5 }, '½'))
    this.element = h('div.viewport', [
      this.canvas,
      this.fade,
      h('div.vp-bar', [
        this.views,
        h('button.ghost', { title: 'Frame the scene (F)', onclick: () => this.frame() }, 'Frame'),
        h('span.spacer'),
        h('label.vp-exposure', { title: 'Exposure' }, 'EV', exposure),
        shadows,
        motion,
        quality,
      ]),
      this.badge,
      this.caption,
      this.message,
      this.hud,
    ])
    this.controls()
    new ResizeObserver(() => this.resized()).observe(this.element)
    store.on((changes) => {
      if (changes.has('story')) this.overlay()
    })
  }

  attach(engine: Engine) {
    this.engine = engine
    engine.onStats = (stats) => this.stats(stats)
    engine.onRenderError = (message) => this.say(message, true)
    this.resized(true)
    this.push()
  }

  /** Device pixels the canvas should have for its place on the page. */
  pixels(): [number, number] {
    const ratio = Math.min(window.devicePixelRatio || 1, 2) * this.scale
    const box = this.element.getBoundingClientRect()
    return [Math.max(2, Math.round(box.width * ratio)), Math.max(2, Math.round(box.height * ratio))]
  }

  private resized(force = false) {
    const [width, height] = this.pixels()
    if (!force && width === this.size[0] && height === this.size[1]) return
    this.size = [width, height]
    this.engine?.resize(width, height)
  }

  say(text: string, bad = false) {
    this.message.textContent = text
    this.message.classList.toggle('bad', bad)
    this.message.classList.toggle('show', !!text)
  }

  /** Shows a newly cooked scene. The camera moves only for a new document. */
  show(scene: SceneInfo | null, key: string) {
    this.scene = scene
    const names = scene?.cameras.map((c) => c.name ?? '') ?? []
    this.views.replaceChildren(
      h('option', { value: FREE }, 'Free camera'),
      ...names.map((name) => h('option', { value: name }, name || 'camera')),
    )
    if (scene && this.framedFor !== key) {
      this.framedFor = key
      if (scene.cameras.length) this.pick(scene.cameras[0].name ?? '')
      else this.frame()
    } else {
      if (this.view !== FREE && !names.includes(this.view)) this.view = FREE
      this.views.value = this.view
      this.push()
    }
  }

  /** Forget which document was framed, so the next scene sets the camera. */
  reset() {
    this.framedFor = ''
  }

  pick(name: string) {
    const camera = this.scene?.cameras.find((c) => (c.name ?? '') === name)
    this.view = camera ? name : FREE
    this.views.value = this.view
    if (camera) this.look(camera)
    this.push()
  }

  frame() {
    if (this.scene?.bounds) {
      const { min, max } = this.scene.bounds
      const size = len(sub(max, min))
      this.target = mul(add(min, max), 0.5)
      this.distance = clamp((size * 0.5) / Math.tan((this.fov * Math.PI) / 360), 0.2, 50000) * 0.75
      this.pitch = clamp(this.pitch, 0.25, 1.2)
    }
    this.free()
    this.push()
  }

  /** Follows a story's camera, so that orbiting starts from where the shot is. */
  follow(camera: Camera) {
    this.look(camera)
    this.overlay()
  }

  /** Hands the camera back to the story's shots. */
  onReturn: () => void = () => {}

  private look(camera: Camera) {
    const offset = sub(camera.position, camera.target)
    this.distance = Math.max(len(offset), 0.01)
    this.target = [...camera.target]
    this.yaw = Math.atan2(offset[0], offset[2])
    this.pitch = Math.asin(clamp(offset[1] / this.distance, -1, 1))
    this.fov = camera.fov || 45
  }

  private free() {
    this.view = FREE
    this.views.value = FREE
    if (this.store.story && this.store.storyCamera) {
      this.store.storyCamera = null
      this.overlay()
    }
  }

  camera(): Camera {
    const cp = Math.cos(this.pitch)
    const offset: V3 = [Math.sin(this.yaw) * cp, Math.sin(this.pitch), Math.cos(this.yaw) * cp]
    return {
      name: this.view,
      position: add(this.target, mul(offset, this.distance)),
      target: this.target,
      up: [0, 1, 0],
      fov: this.fov,
      near: clamp(this.distance * 0.002, 0.02, 1),
      far: 20000,
    }
  }

  /** Sends the camera to the engine, which draws a frame. */
  push() {
    if (!this.engine) return
    // While a story plays, its shots hold the camera until the user moves it.
    if (this.store.story && this.store.storyCamera) return
    this.engine.setCamera(this.camera(), this.store.frame / this.store.fps)
    this.overlay()
  }

  private overlay() {
    const { story, storyCamera, storyShot, captions, fade } = this.store
    this.badge.textContent = story ? (storyCamera ? `Shot ${storyShot}` : `Shot ${storyShot} · free camera · return`) : ''
    this.badge.classList.toggle('show', !!story)
    this.caption.textContent = story ? captions.join('\n') : ''
    this.fade.style.opacity = story ? String(fade) : '0'
  }

  private stats(stats: ViewStats) {
    const info = this.engine!.info
    const fps = stats.ms > 0 ? ` · ${tidy(stats.ms, 1)} ms` : ''
    this.hud.textContent =
      `${count(stats.triangles)} tris · ${count(stats.visible_instances)}/${count(stats.instances)} inst` +
      `${stats.placed > stats.instances ? ` (thinned from ${count(stats.placed)})` : ''} · ` +
      `${stats.draw_calls} draws${fps} · ${info.backend}${info.threaded ? '' : ' (inline)'}`
    this.hud.title = info.adapter
  }

  private controls() {
    const canvas = this.canvas
    const pointers = new Map<number, { x: number; y: number }>()
    let mode: 'orbit' | 'pan' | null = null
    let pinch = 0

    const pan = (dx: number, dy: number) => {
      const camera = this.camera()
      const forward = norm(sub(camera.target, camera.position))
      const right = norm(cross(forward, [0, 1, 0]))
      const up = cross(right, forward)
      const scale = (this.distance * Math.tan((this.fov * Math.PI) / 360) * 2) / Math.max(canvas.clientHeight, 1)
      this.target = add(this.target, add(mul(right, -dx * scale), mul(up, dy * scale)))
    }
    const dolly = (factor: number) => {
      this.distance = clamp(this.distance * factor, 0.02, 100000)
    }

    canvas.addEventListener('contextmenu', (event) => event.preventDefault())
    canvas.addEventListener('pointerdown', (event) => {
      canvas.focus({ preventScroll: true })
      canvas.setPointerCapture(event.pointerId)
      pointers.set(event.pointerId, { x: event.clientX, y: event.clientY })
      mode = event.button === 2 || event.button === 1 || event.shiftKey ? 'pan' : 'orbit'
      if (pointers.size === 2) {
        const [a, b] = [...pointers.values()]
        pinch = Math.hypot(a.x - b.x, a.y - b.y)
      }
      event.preventDefault()
    })
    canvas.addEventListener('pointermove', (event) => {
      const last = pointers.get(event.pointerId)
      if (!last) return
      const dx = event.clientX - last.x
      const dy = event.clientY - last.y
      pointers.set(event.pointerId, { x: event.clientX, y: event.clientY })
      if (pointers.size === 2) {
        const [a, b] = [...pointers.values()]
        const spread = Math.hypot(a.x - b.x, a.y - b.y)
        if (pinch > 0 && spread > 0) dolly(pinch / spread)
        pinch = spread
        pan(dx / 2, dy / 2)
      } else if (mode === 'pan') {
        pan(dx, dy)
      } else {
        this.yaw -= dx * 0.006
        this.pitch = clamp(this.pitch + dy * 0.006, -1.55, 1.55)
      }
      this.free()
      this.push()
    })
    const release = (event: PointerEvent) => {
      pointers.delete(event.pointerId)
      if (!pointers.size) mode = null
      pinch = 0
    }
    canvas.addEventListener('pointerup', release)
    canvas.addEventListener('pointercancel', release)
    canvas.addEventListener(
      'wheel',
      (event) => {
        event.preventDefault()
        dolly(Math.exp(clamp(event.deltaY, -240, 240) * (event.ctrlKey ? 0.01 : 0.0018)))
        this.free()
        this.push()
      },
      { passive: false },
    )
    canvas.addEventListener('keydown', (event) => {
      const step = event.shiftKey ? 0.02 : 0.1
      if (event.key === 'ArrowLeft') this.yaw -= step
      else if (event.key === 'ArrowRight') this.yaw += step
      else if (event.key === 'ArrowUp') this.pitch = clamp(this.pitch + step, -1.55, 1.55)
      else if (event.key === 'ArrowDown') this.pitch = clamp(this.pitch - step, -1.55, 1.55)
      else if (event.key === '+' || event.key === '=') dolly(0.9)
      else if (event.key === '-') dolly(1.1)
      else return
      event.preventDefault()
      this.free()
      this.push()
    })
  }
}
