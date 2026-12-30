// The camera in the viewer's hands: orbit, zoom and pan round a point of
// focus, keys to move and climb, a walk at eye height that follows the ground,
// and smooth moves from one view to another. Pointer events are handled here
// rather than by a library so the camera can keep a clearance over the ground.

import type { Camera } from '../engine/types'
import type { Ground, V3 } from './ground'

export interface Pose {
  eye: V3
  focus: V3
  fov: number
  fstop?: number
  /** Focus plane as a fraction of the distance to the orbit centre. */
  focusScale?: number
}

export const clamp = (x: number, a: number, b: number) => Math.min(b, Math.max(a, x))
const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
const add = (a: V3, b: V3): V3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
const mix = (a: V3, b: V3, t: number): V3 => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
const distance = (a: V3, b: V3) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2])
const reciprocal = (n = 0) => (n > 0 ? 1 / n : 0)

export function poseOf(camera: Camera): Pose {
  const eye = [...camera.position] as V3
  const focus = [...camera.target] as V3
  const range = distance(eye, focus)
  const focusScale = camera.focus && camera.focus > 0 && range > 0 ? camera.focus / range : 1
  return { eye, focus, fov: camera.fov, fstop: camera.fstop, focusScale }
}

/** Height of the eye above the ground when walking, in metres. */
export const EYE = 1.68
/** The least a camera keeps above the ground. */
const CLEAR = 0.19

interface Hooks {
  /** URL override, including zero for a pinhole. */
  fstop?: number
  /** The ground to stay above, once the place has one. */
  ground: () => Ground | null
  /** Someone moved the camera by hand. */
  manual: () => void
  /** Input is ignored while this is true. */
  blocked: () => boolean
  /** Reduced motion: moves between views cut instead of gliding. */
  still: () => boolean
}

export class Nav {
  eye: V3 = [0, 30, 60]
  focus: V3 = [0, 0, 0]
  fov = 45
  walking = false
  /** Metres walked on foot since the last frame, for footsteps. */
  strode = 0

  private pressed = new Set<string>()
  private keyTime = 0
  private walked = 0
  private fstop = 0
  private focusScale = 1
  private pointers = new Map<number, [number, number]>()
  private glide: { from: Pose; to: Pose; t: number; seconds: number; lift: number } | null = null
  private dirty = true

  constructor(
    private canvas: HTMLCanvasElement,
    private hooks: Hooks,
  ) {
    this.listen()
  }

  get gliding() {
    return !!this.glide
  }

  get moving() {
    return !!this.glide || this.pressed.size > 0 || this.pointers.size > 0
  }

  pose(): Pose {
    return { eye: [...this.eye], focus: [...this.focus], fov: this.fov, fstop: this.fstop, focusScale: this.focusScale }
  }

  camera(fstop = this.hooks.fstop ?? this.fstop): Camera {
    const camera: Camera = { position: [...this.eye], target: [...this.focus], fov: this.fov }
    if (fstop > 0) {
      camera.fstop = fstop
      camera.focus = distance(this.eye, this.focus) * this.focusScale
    }
    return camera
  }

  /** Compass bearing the camera looks along, in radians clockwise from north. */
  bearing() {
    return Math.atan2(this.focus[0] - this.eye[0], this.eye[2] - this.focus[2])
  }

  /** Goes to a pose: at once if `cut`, else along a glide. */
  set(pose: Pose, cut = false) {
    if (cut || this.hooks.still()) {
      this.glide = null
      this.eye = [...pose.eye]
      this.focus = [...pose.focus]
      this.fov = pose.fov
      this.fstop = pose.fstop ?? 0
      this.focusScale = pose.focusScale ?? 1
      this.orient()
      return
    }
    const far = distance(this.eye, pose.eye)
    this.glide = {
      from: this.pose(),
      to: { ...pose, eye: [...pose.eye], focus: [...pose.focus] },
      t: 0,
      seconds: clamp(0.55 + 0.32 * Math.log2(1 + far / 12), 0.6, 2.4),
      // A long move rises a little on the way, as a crane would.
      lift: Math.min(40, 0.06 * far),
    }
  }

  /** Moves the focus to a point on the ground, keeping the camera's offset; on foot, walks there. */
  travel(point: V3) {
    if (this.walking) {
      const eye: V3 = [point[0], point[1] + EYE, point[2]]
      const heading = sub(this.focus, this.eye)
      const ahead = sub(point, this.eye)
      const flat = Math.hypot(ahead[0], ahead[2])
      // Keep looking the way you went, level with the horizon.
      const look: V3 = flat > 0.5 ? [(ahead[0] / flat) * 10, heading[1] * 0.3, (ahead[2] / flat) * 10] : heading
      this.set({ eye, focus: add(eye, look), fov: this.fov })
    } else {
      this.set({ ...this.pose(), eye: add(point, sub(this.eye, this.focus)), focus: point })
    }
  }

  /** Steps onto the ground under the focus, or back up to an orbit. */
  walk(on: boolean) {
    if (on === this.walking) return
    const ground = this.hooks.ground()
    const heading = sub(this.focus, this.eye)
    const flat = Math.hypot(heading[0], heading[2]) || 1
    const forward: V3 = [heading[0] / flat, 0, heading[2] / flat]
    if (on) {
      // Stand where the camera was looking, a few steps short of it.
      const back = Math.min(6, 0.5 * flat)
      const x = this.focus[0] - forward[0] * back
      const z = this.focus[2] - forward[2] * back
      const y = (ground?.floor(x, z) ?? this.focus[1]) + EYE
      this.walking = true
      this.set({ eye: [x, y, z], focus: [x + forward[0] * 10, y - 0.6, z + forward[2] * 10], fov: Math.max(this.fov, 58) })
    } else {
      this.walking = false
      const focus: V3 = [this.eye[0] + forward[0] * 6, this.eye[1] - EYE, this.eye[2] + forward[2] * 6]
      if (ground) focus[1] = ground.floor(focus[0], focus[2])
      this.set({ eye: [focus[0] - forward[0] * 26, focus[1] + 11, focus[2] - forward[2] * 26], focus, fov: 45 })
    }
  }

  /** A frame's worth of glide and keys. Returns whether the camera changed. */
  step(real: number, now: number): boolean {
    this.advanceKeys(now)
    this.strode = this.walked
    this.walked = 0
    if (this.glide) {
      const g = this.glide
      // A glide keeps to the clock even when frames are slow.
      g.t = Math.min(1, g.t + real / g.seconds)
      const s = g.t * g.t * (3 - 2 * g.t)
      this.eye = mix(g.from.eye, g.to.eye, s)
      this.focus = mix(g.from.focus, g.to.focus, s)
      this.eye[1] += g.lift * Math.sin(Math.PI * s)
      this.fov = g.from.fov + (g.to.fov - g.from.fov) * s
      // Interpolate the lens opening. Zero is the pinhole at both ends.
      this.fstop = reciprocal((1 - s) * reciprocal(g.from.fstop) + s * reciprocal(g.to.fstop))
      this.focusScale = (1 - s) * (g.from.focusScale ?? 1) + s * (g.to.focusScale ?? 1)
      if (g.t === 1) this.glide = null
      this.orient()
    }
    const changed = this.dirty
    this.dirty = false
    return changed
  }

  // At low frame rates a complete key press can fit between frames.
  // Integrate the old chord up to the event that changes it. Key events
  // and animation frames use the same time origin, though a delayed
  // frame can carry an earlier timestamp than the last event.
  private advanceKeys(now: number) {
    if (!this.pressed.size) {
      this.keyTime = now
      return
    }
    if (now <= this.keyTime) return
    const elapsed = Math.min(0.5, (now - this.keyTime) * 0.001)
    this.keyTime = now
    if (this.glide || this.hooks.blocked()) return
    // Small steps keep the floor and altitude-dependent speed current.
    const steps = Math.ceil(elapsed * 60)
    const dt = elapsed / steps
    const key = (name: string) => Number(this.pressed.has('Key' + name))
    const fast = this.pressed.has('ShiftLeft') || this.pressed.has('ShiftRight')
    const right = key('D') - key('A')
    const back = key('S') - key('W')
    const up = key('E') - key('Q')
    if (!right && !back && (!up || this.walking)) return
    for (let i = 0; i < steps; i++) {
      if (this.walking) {
        const speed = dt * (fast ? 5.6 : 1.5)
        this.move(right * speed, back * speed, 0)
        this.walked += Math.hypot(right, back) * speed
      } else {
        const floor = this.hooks.ground()?.floor(this.eye[0], this.eye[2]) ?? 0
        const altitude = this.eye[1] - floor
        const speed = dt * (fast ? 4 : 1) * clamp(3.1 + 0.64 * altitude, 3.1, 90)
        // Close to the ground a move follows its rise and fall.
        this.move(right * speed, back * speed, up * speed, altitude < 3.5)
      }
    }
  }

  private limits(): [number, number, number, number] {
    const whole = this.hooks.ground()?.whole
    if (!whole) return [-1e5, -1e5, 1e5, 1e5]
    return [whole.minX, whole.minZ, whole.minX + whole.sizeX, whole.minZ + whole.sizeZ]
  }

  /** Keeps the focus inside the place and the camera above the ground. */
  private orient() {
    const ground = this.hooks.ground()
    const [x0, z0, x1, z1] = this.limits()
    if (this.walking && !this.glide) {
      const x = clamp(this.eye[0], x0, x1)
      const z = clamp(this.eye[2], z0, z1)
      const y = (ground?.floor(x, z) ?? this.eye[1] - EYE) + EYE
      const moved: V3 = [x - this.eye[0], y - this.eye[1], z - this.eye[2]]
      this.eye = [x, y, z]
      this.focus = add(this.focus, moved)
    } else {
      this.focus[0] = clamp(this.focus[0], x0, x1)
      this.focus[2] = clamp(this.focus[2], z0, z1)
      if (ground) this.eye[1] = Math.max(this.eye[1], ground.floor(this.eye[0], this.eye[2]) + CLEAR)
    }
    this.dirty = true
  }

  /** Orbits the focus, or on foot turns the head. `zoom` scales the distance. */
  private turn(x: number, y: number, zoom = 1) {
    if (this.walking) {
      const look = sub(this.focus, this.eye)
      const radius = Math.hypot(...look) || 1
      const theta = Math.atan2(look[0], look[2]) - x * 0.0032
      const phi = clamp(Math.acos(clamp(look[1] / radius, -1, 1)) + y * 0.0032, 0.25, Math.PI - 0.25)
      this.focus = add(this.eye, [radius * Math.sin(phi) * Math.sin(theta), radius * Math.cos(phi), radius * Math.sin(phi) * Math.cos(theta)])
      // A pinch or the wheel steps forwards and back.
      if (zoom !== 1) this.move(0, Math.log(zoom) * 9, 0)
      else this.orient()
      return
    }
    const offset = sub(this.eye, this.focus)
    let radius = Math.hypot(...offset) || 1
    const theta = Math.atan2(offset[0], offset[2]) - x * 0.0048
    const phi = clamp(Math.acos(clamp(offset[1] / radius, -1, 1)) - y * 0.0048, 0.025, Math.PI * 0.71)
    const whole = this.hooks.ground()?.whole
    radius = clamp(radius * zoom, 1.1, whole ? Math.max(720, 1.2 * Math.max(whole.sizeX, whole.sizeZ)) : 720)
    this.eye = add(this.focus, [radius * Math.sin(phi) * Math.sin(theta), radius * Math.cos(phi), radius * Math.sin(phi) * Math.cos(theta)])
    this.orient()
  }

  /** Slides camera and focus together: `right` and `back` in the camera's own flat directions. */
  private move(right: number, back: number, up = 0, follow = false) {
    const dx = this.eye[0] - this.focus[0]
    const dz = this.eye[2] - this.focus[2]
    const d = Math.hypot(dx, dz) || 1
    const x = (dz * right + dx * back) / d
    const z = (dz * back - dx * right) / d
    const [x0, z0, x1, z1] = this.limits()
    const anchor = this.walking ? this.eye : this.focus
    if (anchor[0] + x < x0 || anchor[0] + x > x1 || anchor[2] + z < z0 || anchor[2] + z > z1) return
    const ground = this.hooks.ground()
    const rise = follow && ground ? ground.floor(this.eye[0] + x, this.eye[2] + z) - ground.floor(this.eye[0], this.eye[2]) : 0
    const delta: V3 = [x, up + rise, z]
    this.eye = add(this.eye, delta)
    this.focus = add(this.focus, delta)
    this.orient()
  }

  private metresPerPixel() {
    return (distance(this.eye, this.focus) * Math.tan((this.fov * Math.PI) / 360) * 2) / Math.max(1, this.canvas.clientHeight)
  }

  private manual() {
    this.glide = null
    this.hooks.manual()
  }

  private listen() {
    const { canvas, pointers, pressed } = this
    const blocked = () => this.hooks.blocked()
    const typing = (target: EventTarget | null) => (target as Element | null)?.closest?.('input, select, textarea, [contenteditable]')
    canvas.addEventListener('pointerdown', (e) => {
      if (blocked()) return
      canvas.setPointerCapture(e.pointerId)
      canvas.focus({ preventScroll: true })
      pointers.set(e.pointerId, [e.clientX, e.clientY])
      canvas.classList.add('dragging')
    })
    canvas.addEventListener('pointermove', (e) => {
      const p = pointers.get(e.pointerId)
      if (!p || blocked()) return
      const dx = e.clientX - p[0]
      const dy = e.clientY - p[1]
      if (dx === 0 && dy === 0) return
      this.manual()
      const m = this.metresPerPixel()
      if (pointers.size === 2) {
        const other = [...pointers.values()].find((q) => q !== p)!
        const a = Math.hypot(p[0] - other[0], p[1] - other[1])
        const b = Math.hypot(e.clientX - other[0], e.clientY - other[1])
        if (a > 5 && b > 5) this.turn(0, 0, a / b)
        if (!this.walking) this.move(-dx * m * 0.5, -dy * m * 0.5)
      } else if (!this.walking && (e.buttons === 2 || e.buttons === 4 || e.shiftKey)) this.move(-dx * m, -dy * m)
      else this.turn(dx, dy)
      p[0] = e.clientX
      p[1] = e.clientY
    })
    const release = (e: PointerEvent) => {
      pointers.delete(e.pointerId)
      if (!pointers.size) canvas.classList.remove('dragging')
    }
    for (const name of ['pointerup', 'pointercancel', 'lostpointercapture'] as const) canvas.addEventListener(name, release)
    canvas.addEventListener('contextmenu', (e) => e.preventDefault())
    canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault()
        if (blocked()) return
        this.manual()
        const speed = e.deltaMode ? 20 : e.ctrlKey ? 6 : 1
        this.turn(0, 0, Math.exp(clamp(e.deltaY * speed, -240, 240) * 0.00155))
      },
      { passive: false },
    )
    window.addEventListener('keydown', (e) => {
      if (e.metaKey || e.ctrlKey || e.altKey || typing(e.target) || blocked()) return
      if (/^(Key[WASDQE]|ShiftLeft|ShiftRight)$/.test(e.code)) {
        if (!pressed.has(e.code)) {
          this.advanceKeys(e.timeStamp)
          if (!e.code.startsWith('Shift')) this.manual()
          pressed.add(e.code)
        }
        e.preventDefault()
      }
    })
    window.addEventListener('keyup', (e) => {
      if (!pressed.has(e.code)) return
      this.advanceKeys(e.timeStamp)
      pressed.delete(e.code)
    })
    window.addEventListener('blur', () => {
      pointers.clear()
      pressed.clear()
      canvas.classList.remove('dragging')
    })
  }
}
