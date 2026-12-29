// Opt-in Web Audio. Nothing is downloaded, decoded, or played on startup.
import { locate, soundField } from '../engine/listener.js'
import { icon } from './icons.js'
// First clean second, end, crossfade, high-pass Hz and trim dB.
import beds from '../../sound/loops.json' with { type: 'json' }
import repairs from '../../sound/repairs.json' with { type: 'json' }
import drive from '../../sound/drive.json' with { type: 'json' }

const amplitude = (db) => 10 ** (db / 20)
// Offset of contact in the golf effects recording, lead, tail, trim dB.
const cues = {
  drive: [drive.contact, drive.lead, 1.22, -4],
  chip: [6.008, 0.23, 0.8, -7.5],
  putt: [9.765, 0.103, 0.46, 7.1],
  cup: [11.625, 0.126, 0.85, 7.15],
}

// Move the separately recorded swish into the final part of the downswing.
// Bake it into the decoded buffer once so seeking still fires just one cue.
export function driveSwish(buffer) {
  const hz = buffer.sampleRate
  const first = Math.round(drive.swish * hz)
  const start = Math.round((drive.contact - drive.lead) * hz)
  const count = Math.round(drive.duration * hz)
  const level = amplitude(drive.swishDb - drive.strikeDb)
  for (let channel = 0; channel < buffer.numberOfChannels; channel++) {
    const samples = buffer.getChannelData(channel)
    for (let i = 0; i < count; i++) {
      const fade = Math.min(1, i / (hz * drive.attack), (count - i) / (hz * drive.release))
      samples[start + i] += level * Math.sin((fade * Math.PI) / 2) * samples[first + i]
    }
  }
}

export function loop(context, raw, start, end, crossfade, ticks = []) {
  const hz = raw.sampleRate
  const first = Math.round(start * hz),
    last = Math.min(raw.length, Math.round(end * hz))
  const n = Math.round(crossfade * hz)
  const mix = context.createBuffer(raw.numberOfChannels, last - first - n, hz)
  for (let i = 0; i < raw.numberOfChannels; i++) {
    const src = raw.getChannelData(i),
      dst = mix.getChannelData(i)
    // Match the film mix at the browser's decoded sample rate.
    for (const t of ticks) {
      const at = Math.round(t * hz) - Math.round(0.04 * hz)
      const count = Math.round(0.08 * hz)
      if (at >= last || at + count <= first) continue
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
  return mix
}

export async function soundscape(ctx, W, signal) {
  const bus = ctx.createGain()
  bus.gain.value = 0
  const low = ctx.createBiquadFilter()
  low.Q.value = -2
  const limit = ctx.createDynamicsCompressor()
  limit.threshold.value = -6
  limit.knee.value = 7
  limit.ratio.value = 14
  limit.attack.value = 0.002
  limit.release.value = 0.16
  bus.connect(low).connect(limit).connect(ctx.destination)
  const tracks = {}
  let golf,
    walker,
    plop,
    lastSplash = -1
  const ready = async (name) => {
    const response = await fetch(new URL(`../../sound/${name}.flac`, import.meta.url), { signal })
    if (!response.ok) throw new Error('Could not load sound ' + name)
    const raw = await ctx.decodeAudioData(await response.arrayBuffer())
    signal.throwIfAborted()
    if (name === 'golf') {
      driveSwish(raw)
      golf = raw
      return
    }
    if (name === 'plop') {
      plop = raw
      return
    }
    const [from, to, blend, cutoff, db] = beds[name]
    const src = ctx.createBufferSource()
    src.buffer = loop(ctx, raw, from, to, blend, repairs[name])
    src.loop = true
    const filter = ctx.createBiquadFilter()
    filter.type = 'highpass'
    filter.frequency.value = cutoff
    filter.Q.value = -3
    const gain = ctx.createGain(),
      stereo = ctx.createStereoPanner()
    gain.gain.value = 0
    src.connect(filter).connect(gain).connect(stereo).connect(bus)
    tracks[name] = { volume: gain.gain, pan: stereo.pan, trim: amplitude(db) }
    src.start()
  }
  const names = Object.keys(beds).filter((k) => W.crowd || k !== 'walk')
  names.push('plop')
  if (W.crowd) names.push('golf')
  await Promise.all(names.map(ready))
  let last = -1
  return {
    splash(x, y, z) {
      const now = ctx.currentTime
      if (now - lastSplash < 0.08) return
      lastSplash = now
      const { range, pan } = locate(W.cam, x, y, z)
      const src = ctx.createBufferSource(),
        gain = ctx.createGain(),
        p = ctx.createStereoPanner()
      src.buffer = plop
      // Skip the lead-in and lower the pitch of the close, small splash.
      // Distance and position give each hit a slightly different colour.
      src.playbackRate.value = 0.752 + 0.06 * Math.sin(x * 7.7 + z * 4.6 + W.time)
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
    walk(x, y, z) {
      const person = locate(W.cam, x, y, z)
      if (!walker || walker.range > person.range) walker = person
    },
    stroke(kind, t, dt, x, y, z) {
      const [contact, lead, tail, db] = cues[kind]
      // t is simulation time relative to contact. Fire once as the
      // simulation crosses the lead-in, including slower display frames.
      if (!golf || t < -lead || t - dt >= -lead) return
      const { range, pan } = locate(W.cam, x, y, z)
      const radius = kind === 'drive' ? 11 : kind === 'chip' ? 6.8 : 3.9
      if (range > radius * 6) return
      const src = ctx.createBufferSource(),
        g = ctx.createGain(),
        p = ctx.createStereoPanner()
      src.buffer = golf
      p.pan.value = pan
      const peak = amplitude(db) / Math.sqrt(1 + (range / radius) ** 3)
      const now = ctx.currentTime + range / 343
      const offset = Math.min(t + (ctx.baseLatency ?? 0) + (ctx.outputLatency ?? 0), -0.02)
      const end = now + tail - offset
      g.gain.setValueAtTime(0, now)
      g.gain.linearRampToValueAtTime(peak, now + 0.011)
      g.gain.setValueAtTime(peak, end - 0.135)
      g.gain.linearRampToValueAtTime(0, end)
      src.connect(g).connect(p).connect(bus)
      src.start(now, contact + offset, tail - offset)
      src.onended = () => {
        src.disconnect()
        g.disconnect()
        p.disconnect()
      }
    },
    frame(orbit) {
      const now = ctx.currentTime
      // Sample the sound field at 25 Hz and let the audio clock glide
      // smoothly between values even on a slow graphics device.
      if (now - last >= 0.04) {
        const field = soundField(W, orbit)
        const set = (param, value, t = 0.108) => param.setTargetAtTime(value, now, t)
        set(bus.gain, field.level)
        set(low.frequency, field.cutoff, 0.2)
        field.beds.walk = walker ? Math.max(0, 1 - walker.range / 24) ** 1.7 : 0
        for (const [name, { volume, trim, pan }] of Object.entries(tracks)) {
          set(volume, field.beds[name] * trim, 0.26)
          if (name === 'creek') set(pan, field.pan)
          if (name === 'walk') set(pan, walker?.pan ?? 0)
        }
        last = now
      }
      walker = null
    },
    fade() {
      bus.gain.setTargetAtTime(0, ctx.currentTime, 0.016)
    },
  }
}

// Create the context directly inside the gesture. Cancel downloads and
// release decoded buffers when muted. A failed audio device leaves WebGL running.
export function listen(W, button, notify) {
  let session
  const Context = window.AudioContext || window.webkitAudioContext
  if (!Context) {
    button.hidden = true
    return
  }
  function status(on, busy = false) {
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
    W.sound?.fade()
    W.sound = null
    setTimeout(() => old.ctx.close().catch(() => {}), 100)
  }
  status(false)
  button.onclick = async () => {
    if (session) {
      stop()
      return
    }
    const control = new AbortController()
    try {
      const ctx = new Context({ latencyHint: 'interactive' })
      session = { ctx, control }
      status(true, true)
      await ctx.resume()
      const scene = await soundscape(ctx, W, control.signal)
      if (control.signal.aborted) return
      W.sound = scene
      status(true)
    } catch (e) {
      if (control.signal.aborted) return
      stop()
      notify('Sound is unavailable. Try again to reconnect.')
      console.warn(e.message)
    }
  }
  document.addEventListener('visibilitychange', () => {
    if (!session) return
    const { ctx } = session
    const mode = document.hidden ? 'suspend' : 'resume'
    ctx[mode]().catch(() => {
      if (session?.ctx === ctx) stop()
    })
  })
  window.addEventListener('pagehide', stop)
}
