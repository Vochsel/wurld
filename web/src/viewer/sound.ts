// Sound that follows the camera: wind, birds by the hour, the creek where it
// is near, rain, footsteps on a walk and a splash where water is touched.
// Opt-in Web Audio: nothing is downloaded, decoded or played until asked.
//
// The recordings are the legacy viewer's loops (legacy/sound), converted at
// build time by scripts/build-media.mjs; `sound/index.json` lists them with
// their loop points. Without them the button is hidden.

import { icon } from './ui'

/** What the listener is in the middle of, worked out by the app each frame. */
export interface SoundField {
  /** Metres above the ground. */
  height: number
  /** 0 to 1. */
  rain: number
  /** 0 to 1. */
  wind: number
  hour: number
  /** How loud the nearest water is, 0 to 1, and where it lies, -1 left to 1 right. */
  water: number
  waterPan: number
  /** 0 to 1: how fast someone is walking. */
  steps: number
  /** 0 on the ground, 1 out in space. */
  orbit: number
}

interface Index {
  format: string
  /** First clean second, end, crossfade, high-pass in hertz, trim in decibels. */
  loops: Record<string, [number, number, number, number, number]>
  repairs: Record<string, number[]>
  shots: string[]
}

const amplitude = (db: number) => 10 ** (db / 20)
const soft = (a: number, b: number, x: number) => {
  const t = Math.min(1, Math.max(0, (x - a) / (b - a)))
  return t * t * (3 - 2 * t)
}

/** A stretch of a recording that repeats without a seam: its end is faded into its start. */
function loop(context: AudioContext, raw: AudioBuffer, start: number, end: number, crossfade: number, ticks: number[] = []) {
  const hz = raw.sampleRate
  const first = Math.round(start * hz)
  const last = Math.min(raw.length, Math.round(end * hz))
  const n = Math.round(crossfade * hz)
  const out = context.createBuffer(raw.numberOfChannels, last - first - n, hz)
  for (let i = 0; i < raw.numberOfChannels; i++) {
    const src = raw.getChannelData(i)
    const dst = out.getChannelData(i)
    // Clicks in the recording, patched with the second before each.
    for (const t of ticks) {
      const at = Math.round(t * hz) - Math.round(0.04 * hz)
      const count = Math.round(0.08 * hz)
      if (at >= last || at + count <= first || at < hz) continue
      for (let j = 0; j < count; j++) {
        const k = at + j
        src[k] += (src[k - hz] - src[k]) * Math.sin((Math.PI * j) / (count - 1)) ** 2
      }
    }
    dst.set(src.subarray(first + n, last))
    for (let j = 0; j < n; j++) {
      const angle = (j / (n - 1)) * Math.PI * 0.5
      dst[dst.length - n + j] = src[last - n + j] * Math.cos(angle) + src[first + j] * Math.sin(angle)
    }
  }
  return out
}

/** The level of each bed for where the listener is. */
export function mix(field: SoundField) {
  const sky = soft(3, 62, field.height)
  // The last distant calls fade out with height; high up there is only air.
  const life = (1 - 0.86 * field.rain) * (1 - 0.84 * sky) * (1 - soft(57, 164, field.height))
  const day = soft(5.1, 6.9, field.hour) * soft(20.2, 18.3, field.hour)
  const morning = soft(12.1, 7.5, field.hour) * day
  const evening = soft(13.9, 18.2, field.hour) * day
  return {
    level: 1 - soft(0, 0.95, field.orbit),
    beds: {
      air: 0.3 + 0.64 * field.wind + 0.43 * sky,
      morning: life * morning,
      evening: life * (evening + 0.38 * (1 - day)),
      grove: life * day * (1 - Math.max(morning, evening) * 0.93),
      rain: Math.sqrt(field.rain),
      creek: field.water * (1 - 0.8 * sky),
      walk: field.steps,
    } as Record<string, number>,
  }
}

async function soundscape(ctx: AudioContext, index: Index, signal: AbortSignal) {
  const bus = ctx.createGain()
  bus.gain.value = 0
  const limit = ctx.createDynamicsCompressor()
  limit.threshold.value = -6
  limit.knee.value = 7
  limit.ratio.value = 14
  limit.attack.value = 0.002
  limit.release.value = 0.16
  bus.connect(limit).connect(ctx.destination)
  const tracks: Record<string, { volume: AudioParam; pan: AudioParam; trim: number }> = {}
  const shots: Record<string, AudioBuffer> = {}
  const fetchBuffer = async (name: string) => {
    const response = await fetch(`sound/${name}.${index.format}`, { signal })
    if (!response.ok) throw new Error('Could not load sound ' + name)
    const raw = await ctx.decodeAudioData(await response.arrayBuffer())
    signal.throwIfAborted()
    return raw
  }
  await Promise.all([
    ...Object.entries(index.loops).map(async ([name, [from, to, blend, cutoff, db]]) => {
      const raw = await fetchBuffer(name)
      const src = ctx.createBufferSource()
      src.buffer = loop(ctx, raw, from, to, blend, index.repairs[name])
      src.loop = true
      const filter = ctx.createBiquadFilter()
      filter.type = 'highpass'
      filter.frequency.value = cutoff
      filter.Q.value = -3
      const gain = ctx.createGain()
      const stereo = ctx.createStereoPanner()
      gain.gain.value = 0
      src.connect(filter).connect(gain).connect(stereo).connect(bus)
      tracks[name] = { volume: gain.gain, pan: stereo.pan, trim: amplitude(db) }
      src.start()
    }),
    ...index.shots.map(async (name) => {
      shots[name] = await fetchBuffer(name)
    }),
  ])
  let last = -1
  let lastSplash = -1
  return {
    /** A splash `range` metres away, `pan` from -1 (left) to 1. */
    splash(range: number, pan: number, seed: number) {
      const now = ctx.currentTime
      if (!shots.plop || now - lastSplash < 0.08) return
      lastSplash = now
      const src = ctx.createBufferSource()
      const gain = ctx.createGain()
      const p = ctx.createStereoPanner()
      src.buffer = shots.plop
      // Skip the lead-in and lower the pitch of the close, small splash.
      src.playbackRate.value = 0.752 + 0.06 * Math.sin(seed)
      p.pan.value = pan
      gain.gain.value = amplitude(-5) / Math.sqrt(1 + (range / 4.5) ** 2)
      src.connect(gain).connect(p).connect(bus)
      src.start(now + range / 343, 0.286, 1.35)
      src.onended = () => {
        src.disconnect()
        gain.disconnect()
        p.disconnect()
      }
    },
    frame(field: SoundField) {
      const now = ctx.currentTime
      // The field is read 25 times a second; the audio clock glides between.
      if (now - last < 0.04) return
      last = now
      const { level, beds } = mix(field)
      bus.gain.setTargetAtTime(level, now, 0.108)
      for (const [name, { volume, trim, pan }] of Object.entries(tracks)) {
        volume.setTargetAtTime((beds[name] ?? 0) * trim, now, name === 'walk' ? 0.09 : 0.26)
        if (name === 'creek') pan.setTargetAtTime(field.waterPan, now, 0.108)
      }
    },
    fade() {
      bus.gain.setTargetAtTime(0, ctx.currentTime, 0.016)
    },
  }
}

export type Soundscape = Awaited<ReturnType<typeof soundscape>>

/**
 * Wires the speaker button. The context is made inside the click, as browsers
 * ask; muting cancels downloads and releases the decoded sound.
 */
export function listen(button: HTMLElement, notify: (text: string) => void) {
  const state: { scene: Soundscape | null; on: boolean; available: boolean } = { scene: null, on: false, available: false }
  const Context: typeof AudioContext | undefined = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext
  button.hidden = true
  if (!Context) return state
  let session: { ctx: AudioContext; control: AbortController } | null = null
  let index: Index | null = null
  void fetch('sound/index.json')
    .then((r) => (r.ok ? r.json() : null))
    .then((found: Index | null) => {
      index = found
      state.available = !!found
      button.hidden = !found
    })
    .catch(() => {})
  function status(on: boolean, busy = false) {
    state.on = on
    button.setAttribute('aria-pressed', String(on))
    button.setAttribute('aria-busy', String(busy))
    button.innerHTML = icon(on ? 'sound' : 'muted')
    button.title = on ? 'Mute sound (M)' : 'Enable sound (M)'
  }
  function stop() {
    const old = session
    if (!old) return
    session = null
    status(false)
    old.control.abort()
    state.scene?.fade()
    state.scene = null
    setTimeout(() => old.ctx.close().catch(() => {}), 100)
  }
  status(false)
  button.onclick = async () => {
    if (session) return stop()
    if (!index) return
    const control = new AbortController()
    try {
      const ctx = new Context({ latencyHint: 'interactive' })
      session = { ctx, control }
      status(true, true)
      await ctx.resume()
      const scene = await soundscape(ctx, index, control.signal)
      if (control.signal.aborted) return
      state.scene = scene
      status(true)
    } catch (error) {
      if (control.signal.aborted) return
      stop()
      notify('Sound is unavailable. Try again to reconnect.')
      console.warn((error as Error).message)
    }
  }
  document.addEventListener('visibilitychange', () => {
    if (!session) return
    const { ctx } = session
    void (document.hidden ? ctx.suspend() : ctx.resume()).catch(() => {
      if (session?.ctx === ctx) stop()
    })
  })
  window.addEventListener('pagehide', stop)
  return state
}
