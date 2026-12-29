// The timeline. Without a story it is a frame range for the open graph; with
// one it shows the story's shots and plays them through their own cameras.

import type { Store } from '../state'
import { clamp, h, tidy } from './dom'

export interface TimelineActions {
  /** The frame or the story time changed: cook and draw it. */
  seek(): void
  closeStory(): void
  openStory(path: string): void
}

export class Timeline {
  readonly element: HTMLElement
  private track: HTMLElement
  private canvas: HTMLCanvasElement
  private playButton: HTMLButtonElement
  private frameField: HTMLInputElement
  private startField: HTMLInputElement
  private endField: HTMLInputElement
  private fpsField: HTMLInputElement
  private label: HTMLElement
  private stories: HTMLSelectElement
  private clock = 0
  private carry = 0

  constructor(private store: Store, private actions: TimelineActions) {
    const numeric = (title: string, get: () => number, set: (value: number) => void) => {
      const input = h('input.num', {
        type: 'text',
        inputMode: 'numeric',
        title,
        'aria-label': title,
        onchange: () => {
          const value = Number(input.value)
          if (Number.isFinite(value)) set(value)
          this.render()
        },
        onfocus: () => input.select(),
        onkeydown: (event: KeyboardEvent) => {
          if (event.key === 'Enter') input.blur()
        },
      })
      input.value = String(get())
      return input
    }
    this.playButton = h('button.icon', { title: 'Play or pause (Space)', 'aria-label': 'Play', onclick: () => this.toggle() })
    this.frameField = numeric('Current frame', () => store.frame, (v) => this.setFrame(Math.round(v)))
    this.startField = numeric('First frame', () => store.range[0], (v) => (store.range = [Math.round(v), Math.max(Math.round(v) + 1, store.range[1])]))
    this.endField = numeric('Last frame', () => store.range[1], (v) => (store.range = [Math.min(store.range[0], Math.round(v) - 1), Math.round(v)]))
    this.fpsField = numeric('Frames per second', () => store.fps, (v) => {
      store.fps = clamp(v, 1, 240)
      this.actions.seek()
    })
    this.label = h('span.tl-label')
    this.stories = h('select.ghost', {
      title: 'Story to play',
      'aria-label': 'Story',
      onchange: () => (this.stories.value ? this.actions.openStory(this.stories.value) : this.actions.closeStory()),
    })
    this.canvas = h('canvas')
    this.track = h('div.tl-track', { tabIndex: 0, role: 'slider', 'aria-label': 'Time' }, this.canvas)
    this.element = h('div.timeline', [
      h('div.tl-controls', [
        h('button.icon.first', { title: 'To the start (Home)', 'aria-label': 'To the start', onclick: () => this.jump(-Infinity) }),
        h('button.icon.prev', { title: 'Back one frame (←)', 'aria-label': 'Back one frame', onclick: () => this.jump(-1) }),
        this.playButton,
        h('button.icon.next', { title: 'Forward one frame (→)', 'aria-label': 'Forward one frame', onclick: () => this.jump(1) }),
        this.frameField,
        this.label,
      ]),
      this.track,
      h('div.tl-range', [this.startField, h('span.dim', '–'), this.endField, this.fpsField, h('span.dim', 'fps'), this.stories]),
    ])
    this.bind()
    new ResizeObserver(() => this.draw()).observe(this.track)
    store.on((changes) => {
      if (changes.has('frame') || changes.has('story') || changes.has('library') || changes.has('title')) this.render()
    })
    this.render()
  }

  /** Seconds the timeline covers. */
  private span(): [number, number] {
    const { store } = this
    if (store.story) return [0, store.story.duration]
    return [store.range[0] / store.fps, store.range[1] / store.fps]
  }

  get time(): number {
    return this.store.story ? this.store.storyTime : this.store.frame / this.store.fps
  }

  setTime(seconds: number) {
    const { store } = this
    if (store.story) {
      store.storyTime = clamp(seconds, 0, Math.max(0, store.story.duration - 1e-4))
      store.frame = Math.round(store.storyTime * store.fps)
    } else {
      store.frame = clamp(Math.round(seconds * store.fps), store.range[0], store.range[1])
    }
    store.emit('frame')
    this.actions.seek()
  }

  setFrame(frame: number) {
    this.setTime(frame / this.store.fps)
  }

  jump(frames: number) {
    const [start] = this.span()
    if (frames === -Infinity) return this.setTime(start)
    this.setTime(this.time + frames / this.store.fps)
  }

  toggle() {
    const { store } = this
    store.playing = !store.playing
    if (store.playing) {
      const [start, end] = this.span()
      if (this.time >= end - 1 / store.fps) this.setTime(start)
      this.clock = performance.now()
      this.carry = 0
      requestAnimationFrame(() => this.tick())
    }
    this.render()
  }

  private tick() {
    const { store } = this
    if (!store.playing) return
    const now = performance.now()
    // Advance in whole frames of real time; a slow cook skips frames rather than slowing the clock.
    this.carry += Math.min(0.25, (now - this.clock) / 1000)
    this.clock = now
    const step = 1 / store.fps
    if (this.carry >= step) {
      const frames = Math.floor(this.carry / step)
      this.carry -= frames * step
      const [start, end] = this.span()
      let next = this.time + frames * step
      if (next > end - (store.story ? 1e-3 : 0)) next = start
      this.setTime(next)
    }
    requestAnimationFrame(() => this.tick())
  }

  render() {
    const { store } = this
    this.playButton.classList.toggle('playing', store.playing)
    this.playButton.setAttribute('aria-label', store.playing ? 'Pause' : 'Play')
    if (document.activeElement !== this.frameField) this.frameField.value = String(store.frame)
    if (document.activeElement !== this.startField) this.startField.value = String(store.story ? 0 : store.range[0])
    if (document.activeElement !== this.endField) this.endField.value = String(store.story ? Math.round(store.story.duration * store.fps) : store.range[1])
    if (document.activeElement !== this.fpsField) this.fpsField.value = tidy(store.fps, 2)
    this.startField.disabled = this.endField.disabled = this.fpsField.disabled = !!store.story
    this.label.textContent = store.story ? `${tidy(store.storyTime, 2)} s · ${store.storyShot}` : `${tidy(store.frame / store.fps, 2)} s`
    // Stories shot in the open place come first; any other can still be picked.
    const here = store.doc.kind === 'place' ? store.doc.meta?.id : undefined
    const stories = [...store.library.stories].sort((a, b) => Number(b.places.includes(here ?? '')) - Number(a.places.includes(here ?? '')))
    const current = stories.find((s) => s.id === store.story?.id)?.path ?? ''
    this.stories.replaceChildren(h('option', { value: '' }, stories.length ? 'No story' : 'No stories'), ...stories.map((s) => h('option', { value: s.path }, s.title)))
    this.stories.value = current
    this.track.setAttribute('aria-valuenow', tidy(this.time, 2))
    this.draw()
  }

  private draw() {
    const { store } = this
    const ratio = window.devicePixelRatio || 1
    const width = this.track.clientWidth
    const height = this.track.clientHeight
    if (!width || !height) return
    if (this.canvas.width !== Math.round(width * ratio) || this.canvas.height !== Math.round(height * ratio)) {
      this.canvas.width = Math.round(width * ratio)
      this.canvas.height = Math.round(height * ratio)
    }
    const g = this.canvas.getContext('2d')!
    g.setTransform(ratio, 0, 0, ratio, 0, 0)
    g.clearRect(0, 0, width, height)
    const style = getComputedStyle(this.element)
    const color = (name: string) => style.getPropertyValue(name).trim()
    const [start, end] = this.span()
    const x = (t: number) => 6 + ((t - start) / Math.max(end - start, 1e-6)) * (width - 12)
    g.font = '10px ui-monospace, SFMono-Regular, Menlo, monospace'
    g.textBaseline = 'top'

    if (store.story) {
      // Shots as blocks, alternating by beat, with their names.
      let beat = ''
      let odd = false
      for (const shot of store.story.shots) {
        if (shot.beat !== beat) {
          beat = shot.beat
          odd = !odd
        }
        const x0 = x(shot.start)
        const x1 = x(shot.start + shot.duration)
        g.fillStyle = color(odd ? '--shot-a' : '--shot-b')
        g.fillRect(x0 + 0.5, 15, x1 - x0 - 1, height - 19)
        if (shot.id === store.storyShot) {
          g.strokeStyle = color('--accent')
          g.strokeRect(x0 + 1, 15.5, x1 - x0 - 2, height - 20)
        }
        g.fillStyle = color('--text')
        g.save()
        g.beginPath()
        g.rect(x0, 0, x1 - x0 - 2, height)
        g.clip()
        g.fillText(shot.id, x0 + 5, 19)
        g.fillStyle = color('--dim')
        g.fillText(shot.place, x0 + 5, 31)
        g.restore()
        for (const caption of shot.captions ?? []) {
          g.fillStyle = color('--caption')
          g.fillRect(x(shot.start + caption.at), height - 7, x(shot.start + caption.at + caption.duration) - x(shot.start + caption.at), 3)
        }
      }
    }

    // Ticks: a readable step in seconds or frames.
    const seconds = end - start
    const perPixel = seconds / Math.max(width - 12, 1)
    const frames = !store.story
    const unit = frames ? 1 / store.fps : 1
    const steps = frames ? [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000] : [0.1, 0.2, 0.5, 1, 2, 5, 10, 30, 60, 120]
    const step = (steps.find((s) => (s * unit) / perPixel >= 46) ?? steps[steps.length - 1]) * unit
    const minor = step / 5
    g.fillStyle = color('--dim')
    for (let t = Math.ceil(start / minor) * minor; t <= end + 1e-6; t += minor) {
      const major = Math.abs(t / step - Math.round(t / step)) < 1e-4
      g.globalAlpha = major ? 0.9 : 0.35
      g.fillRect(Math.round(x(t)), 0, 1, major ? 12 : 5)
      if (major) g.fillText(frames ? String(Math.round(t * store.fps)) : `${tidy(t, 1)}s`, x(t) + 3, 1)
    }
    g.globalAlpha = 1

    // The playhead.
    const px = Math.round(x(this.time)) + 0.5
    g.strokeStyle = color('--accent')
    g.lineWidth = 1.5
    g.beginPath()
    g.moveTo(px, 0)
    g.lineTo(px, height)
    g.stroke()
    g.fillStyle = color('--accent')
    g.beginPath()
    g.moveTo(px - 5, 0)
    g.lineTo(px + 5, 0)
    g.lineTo(px, 7)
    g.fill()
  }

  private bind() {
    const seek = (event: PointerEvent) => {
      const box = this.track.getBoundingClientRect()
      const [start, end] = this.span()
      const t = clamp((event.clientX - box.left - 6) / Math.max(box.width - 12, 1), 0, 1)
      this.setTime(start + t * (end - start))
    }
    let dragging = false
    this.track.addEventListener('pointerdown', (event) => {
      dragging = true
      this.track.setPointerCapture(event.pointerId)
      this.track.focus({ preventScroll: true })
      seek(event)
    })
    this.track.addEventListener('pointermove', (event) => dragging && seek(event))
    const stop = () => (dragging = false)
    this.track.addEventListener('pointerup', stop)
    this.track.addEventListener('pointercancel', stop)
    this.track.addEventListener('keydown', (event) => {
      if (this.key(event)) event.preventDefault()
    })
  }

  /** Transport keys. Returns true if the key was used. */
  key(event: KeyboardEvent): boolean {
    const big = event.shiftKey ? 10 : 1
    if (event.key === 'ArrowLeft') this.jump(-big)
    else if (event.key === 'ArrowRight') this.jump(big)
    else if (event.key === 'Home') this.jump(-Infinity)
    else if (event.key === 'End') this.setTime(this.span()[1])
    else return false
    return true
  }
}
