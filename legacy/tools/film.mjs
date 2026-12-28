// Offline recording of the real viewer, driven by simulation time. Stream
// straight to the encoder so long flights need no temporary frame directory.
import { mkdirSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { dirname } from 'node:path'
import { execFileSync, spawn } from 'node:child_process'
import { filmCache } from './film-cache.mjs'
import { once } from 'node:events'
import { preview } from 'vite'
import { soundtrack } from './sound.mjs'
import { abandonEncode, validateEdit } from './movie.mjs'
import { tour, inserts, timing } from './tour.mjs'
import { browserTest } from './browser.mjs'

const [output = 'shots/teven-tour.mp4', ...cuts] = process.argv.slice(2)
const [width, height] = (process.env.SIZE || '2560x1440').split('x').map(Number)
const fps = Number(process.env.FPS || 30),
  samples = Number(process.env.SAMPLES || 8)
if (!/\.mp4$/i.test(output)) throw new Error('Expected a destination ending in .mp4')
if (![width, height].every((n) => Number.isInteger(n) && n >= 2 && n % 2 === 0))
  throw new Error('SIZE must have even dimensions, e.g. 1920x1080')
if (![fps, samples].every((n) => Number.isInteger(n) && n > 0))
  throw new Error('FPS and SAMPLES must be positive integers')
const staging = output + '.' + process.pid + '.tmp.mp4'
mkdirSync(dirname(output), { recursive: true })

// This function runs inside the page. The film, chapter marks and sound
// path all use the same frame-quantised cut list.
async function prepare({ width, height, fps, samples, cuts, shots, titles }) {
  const { cam, rd } = W
  const canvas = rd.domElement,
    gl = rd.getContext()
  const averaged = document.createElement('canvas')
  averaged.width = width
  averaged.height = height
  const ctx = averaged.getContext('2d', { alpha: false })
  const edit = window.planFilm(shots, cuts, fps)
  for (const take of edit) take.field = window.sampleListener(take, take.seconds)
  const pose = (p) => {
    cam.position.copy(p.eye)
    cam.fov = p.fov
    cam.focus = p.focus ?? p.eye.distanceTo(p.aim)
    cam.lookAt(p.aim)
  }
  async function actors() {
    const until = performance.now() + 30000
    while (W.crowd?.waiting) {
      if (performance.now() > until) throw new Error('Timed out loading an actor')
      await new Promise((done) => setTimeout(done, 20))
    }
    if (W.crowd?.failed?.length) throw new Error('Failed to load ' + W.crowd.failed.join(', '))
  }
  let previous = 0
  async function render(shot, t) {
    if (!t && !shot.continuous) {
      previous = 0
      W.time = shot.simTime
      if (W.crowd) {
        W.crowd.victory = shot.key === 'salute'
        W.crowd.action = shot.action
      }
      W.post.common.uScud.value.set(...(shot.scud ?? [0, 0, 0, 0]))
      if (shot.hour !== W.hour || shot.weather !== W.weather) W.setConditions(shot)
      const poses = window.filmPoses(edit, edit.indexOf(shot))
      pose(poses[0])
      W.prepareFilm(poses)
      W.frame(0)
      await actors()
      W.post.forget()
      await window.settleFrame(14)
      return
    }
    if (!t) previous = W.time - shot.simTime
    pose(shot.frame(t / shot.seconds, t))
    if (shot.scud) {
      const mist = Math.min(1, Math.max(0, (cam.position.y - 79) / 56))
      W.post.common.uScud.value.w = shot.scud[3] * mist * mist * (3 - 2 * mist)
    }
    if (shot.splash != null && previous < shot.splash && t >= shot.splash)
      W.water.userData.waves.disturb(70.91, 145.54, 0.6)
    W.frame(t - previous)
    previous = t
    if (W.crowd?.waiting) {
      await actors()
      W.frame(0)
    }
  }
  // Keep just the short moving overlap, compressed in memory. A dissolve
  // never repeats a held picture and never writes intermediate stills.
  const carry = []
  window.exportOverlap = () =>
    Promise.all(
      carry.map(
        (image) =>
          new Promise((resolve, reject) => {
            const r = new FileReader()
            r.onload = () => resolve(r.result.split(',')[1])
            r.onerror = () => reject(r.error)
            r.readAsDataURL(image)
          }),
      ),
    )
  window.importOverlap = (frames) => {
    carry.length = 0
    for (const frame of frames) {
      const binary = atob(frame)
      const bytes = new Uint8Array(binary.length)
      for (let n = 0; n < bytes.length; n++) bytes[n] = binary.charCodeAt(n)
      carry.push(new Blob([bytes], { type: 'image/jpeg' }))
    }
  }
  async function blend(shot, i, source) {
    if (i >= shot.frames) {
      carry.push(await new Promise((resolve) => source.toBlob(resolve, 'image/jpeg', 0.987)))
      return null
    }
    if (i >= shot.blendIn) return source
    const image = await createImageBitmap(carry.shift())
    if (source === canvas) {
      ctx.globalAlpha = 1
      ctx.drawImage(canvas, 0, 0)
    }
    const u = (i + 0.5) / shot.blendIn
    ctx.globalAlpha = 1 - u * u * (3 - 2 * u)
    ctx.drawImage(image, 0, 0)
    image.close()
    ctx.globalAlpha = 1
    return averaged
  }
  function finish(shot, frame) {
    const t = frame / fps
    const fade = (a, b, value) => {
      const x = Math.min(1, Math.max(0, (value - a) / (b - a)))
      return x * x * (3 - 2 * x)
    }
    const intro = shot.key === 'descent'
    const title = titles && intro ? fade(8.21, 9.24, t) * fade(14.13, 13.08, t) : 0
    const label = shot.labelDelay ?? shot.blendIn / fps
    const card = titles && shot.card ? fade(0.09, 0.74, t - label) * fade(4.22, 3.41, t - label) : 0
    const black = intro
      ? fade(0.97, 0, t)
      : shot.key === 'last'
        ? fade(shot.seconds - 1.8, shot.seconds - 0.08, t)
        : 0
    if (!title && !black && !card) return samples > 1 ? averaged : canvas
    ctx.save()
    if (samples === 1) {
      ctx.globalAlpha = 1
      ctx.drawImage(canvas, 0, 0)
    }
    if (title || card) {
      const scale = Math.min(height / 1080, width / 1920)
      ctx.globalAlpha = title || card
      ctx.translate(width * 0.059, height * (title ? 0.85 : 0.887))
      ctx.scale(scale, scale)
      const cx = title ? 208 : 106
      const shade = ctx.createRadialGradient(cx, -18, 0, cx, -18, title ? 645 : 398)
      shade.addColorStop(0, 'rgba(5,18,10,.58)')
      shade.addColorStop(1, 'rgba(5,18,10,0)')
      ctx.fillStyle = shade
      ctx.fillRect(-460, -670, 1330, 1350)
      ctx.fillStyle = '#fffdf1'
      ctx.shadowColor = 'rgba(3,10,6,.43)'
      ctx.shadowBlur = 9 * scale
      ctx.shadowOffsetY = 2 * scale
      if (title) {
        ctx.font = '78px Georgia, "Times New Roman", serif'
        ctx.letterSpacing = '-1.2px'
        ctx.fillText('Teven Golf Course', -2, -26)
        ctx.font = '500 18px "Helvetica Neue", Arial, sans-serif'
        ctx.letterSpacing = '3.7px'
        ctx.fillText('NORTHERN RIVERS   /   NEW SOUTH WALES', 2, 22)
      } else {
        const { number, par, metres } = shot.card
        ctx.font = 'italic 76px Georgia, "Times New Roman", serif'
        ctx.letterSpacing = '-1.6px'
        ctx.fillText(String(number).padStart(2, '0'), 0, 3)
        ctx.fillStyle = '#e6cf92'
        ctx.fillRect(114, -48, 2, 58)
        ctx.font = '500 21px "Helvetica Neue", Arial, sans-serif'
        ctx.letterSpacing = '3px'
        ctx.fillStyle = '#fffdf1'
        ctx.fillText('PAR ' + par, 139, -27)
        ctx.letterSpacing = '1.9px'
        ctx.fillText(metres + ' m', 139, 7)
      }
    } else {
      ctx.globalAlpha = black
      ctx.fillStyle = 'black'
      ctx.fillRect(0, 0, width, height)
    }
    ctx.restore()
    return averaged
  }
  window.exposeFrames = async (index, first, count, impact) => {
    const frames = []
    for (let i = first; i < first + count; i++) {
      // Integrate over a half-frame shutter. A moving club should follow
      // the hand smoothly even when the display cannot run at film speed.
      // The shaft and then the closest leaves can cross hundreds of
      // pixels in one exposure. Keep sampling through the handoff from
      // the passing player to the ball until we clear the trees.
      const key = edit[index].key
      const when = i / fps - impact
      let steps = samples
      if (samples >= 3) {
        if (key === 'drive') steps *= when < -0.39 ? 2 : 4
        if (key === 'first' && edit[index].continuous && i / fps < 1.97) steps *= 3
        if (key === 'chip' && Math.abs(when) < 0.285) steps *= 3
        if (key === 'roll' && Math.abs(when) < 0.19) steps *= 4
        // The folded metal and roof panels pass through a grazing angle
        // as the lens rises. Resolve the narrow highlights across the move.
        if (key === 'house' || (key === 'last' && edit[index].continuous && i / fps < 2.66)) steps *= 2
      }
      // Tighten the shutter gradually as the lens passes within two
      // metres of the player. Retain a short moving edge on the shaft.
      const proximity = key === 'drive' ? Math.exp(-((when / 0.672) ** 2)) : 0
      // A short exposure on the macro lens preserves the turning dimples
      // and prevents the rim from splitting into bands during free fall.
      let shutter = key === 'roll' ? 0.207 : 0.5 - 0.235 * proximity
      if (key === 'chip' && edit[index].turf) {
        // At launch and landing the ball is moving fastest across the
        // picture. Open up again through the slower top of the arc.
        const landing = (i / fps - edit[index].turf[0]) / 0.38
        shutter -= 0.375 * Math.exp(-(((when - 0.03) / 0.37) ** 2)) + 0.303 * Math.exp(-(landing ** 2))
      }
      for (let j = 0; j < steps; j++) {
        await render(edit[index], (i + (shutter * j) / steps) / fps)
        if (samples > 1) {
          ctx.globalAlpha = 1 / (j + 1)
          ctx.drawImage(canvas, 0, 0)
        }
      }
      const output = await blend(edit[index], i, finish(edit[index], i))
      if (output) frames.push(output.toDataURL('image/jpeg', 0.986).split(',')[1])
    }
    if (gl.isContextLost() || gl.getError() !== gl.NO_ERROR || window.loadError)
      throw new Error(window.loadError || 'Film render failed')
    return frames
  }
  return {
    world: W.id,
    edit: edit.map(
      ({
        key,
        frames,
        clock,
        chapter,
        splash,
        hour,
        weather,
        field,
        card,
        simTime,
        continuous,
        legacy,
        blendIn,
        blendOut,
        turf,
      }) => ({
        key,
        frames,
        clock,
        chapter,
        splash,
        hour,
        weather,
        field,
        card,
        simTime,
        continuous,
        legacy,
        blendIn,
        blendOut,
        turf,
      }),
    ),
  }
}

let score, encoder
// Ctrl-C during a capture can make Puppeteer exit synchronously. Keep
// the last finished movie and release only this run's mix and staging files.
function cleanCapture() {
  abandonEncode(encoder)
  for (const suffix of ['', '.tail', '.json']) rmSync(staging + '.part.mp4' + suffix, { force: true })
  score?.close()
  rmSync(staging, { force: true })
  rmSync(staging + '.json', { force: true })
}
const server = await preview({ preview: { host: '127.0.0.1', port: 0, open: false } })
process.env.BASE = server.resolvedUrls.local[0]
process.once('exit', cleanCapture)
try {
  await browserTest(
    async (page, open) => {
      const options = new URLSearchParams(process.env.Q)
      options.set('still', '')
      options.set('film', '')
      options.set('ratio', '1')
      if (!options.has('quality')) options.set('quality', 'high')
      await open('?' + options)
      const { world, edit } = await page.evaluate(prepare, {
        width,
        height,
        fps,
        samples,
        cuts,
        shots: cuts.length ? { ...tour, ...inserts } : tour,
        titles: process.env.TITLES !== '0',
      })
      const sequence = timing(edit, fps).map((take) => ({ ...take, world }))
      const { frames: total } = validateEdit(sequence)
      writeFileSync(staging + '.json', JSON.stringify(sequence, null, 2))
      score = soundtrack(sequence, { teven: world === 'teven', audio: process.env.SFX !== '0' })
      const cache =
        process.env.FILM_CACHE &&
        filmCache(
          process.env.FILM_CACHE,
          { width, height, fps, samples, titles: process.env.TITLES !== '0', query: options.toString() },
          sequence,
        )
      if (cache) console.log('Resumable capture in ' + cache.dir)
      let progress = 0
      const start = Date.now()
      let fresh = 0,
        printed = 0
      async function capture({ index, shots, frames: expected }, file) {
        encoder = spawn(
          'ffmpeg',
          [
            '-nostdin',
            '-v',
            'error',
            '-f',
            'image2pipe',
            '-framerate',
            String(fps),
            '-c:v',
            'mjpeg',
            '-i',
            'pipe:0',
            ...(cache ? ['-an'] : [...score.inputs, ...score.mapping]),
            '-vf',
            'scale=in_range=full:out_range=tv:out_color_matrix=bt709',
            '-force_key_frames',
            shots.map((s) => s.start / fps).join(','),
            '-c:v',
            'libx264',
            '-threads',
            '4',
            '-preset',
            'medium',
            '-crf',
            '17',
            '-maxrate',
            '64M',
            '-bufsize',
            '128M',
            '-pix_fmt',
            'yuv420p',
            '-colorspace',
            'bt709',
            '-color_trc',
            'bt709',
            '-color_primaries',
            'bt709',
            '-movflags',
            '+faststart',
            file,
          ],
          { stdio: ['pipe', 'ignore', 'inherit'] },
        )
        let failure
        const done = once(encoder, 'close').catch((e) => {
          failure = e
          return [-1]
        })
        encoder.stdin.on('error', (err) => {
          failure = err
        })
        try {
          const from = progress
          for (const [offset, shot] of shots.entries()) {
            const idx = index + offset
            console.log(shot.key, progress + '/' + total, (progress / fps).toFixed(2) + 's')
            const exposed = shot.frames + shot.blendOut
            for (let i = 0; i < exposed; i += 3) {
              const frames = await page.evaluate(
                (...args) => window.exposeFrames(...args),
                idx,
                i,
                Math.min(3, exposed - i),
                sequence[idx].impact ?? sequence[idx].drop,
              )
              for (const frame of frames) {
                if (failure) throw failure
                if (encoder.stdin.destroyed) throw new Error('FFmpeg stopped early')
                if (!encoder.stdin.write(Buffer.from(frame, 'base64'))) await once(encoder.stdin, 'drain')
                progress++
                fresh++
              }
              if (Date.now() - start - printed > 45000 && fresh) {
                printed = Date.now() - start
                const rate = (fresh * 1000) / printed
                const remaining = (total - progress) / (rate * 60)
                console.log(
                  shot.key,
                  progress + '/' + total,
                  rate.toFixed(2) + ' frames/s',
                  remaining.toFixed(1) + ' min remaining at average speed',
                )
              }
            }
          }
          if (progress - from !== expected) throw new Error('Missing frames at end of capture')
          encoder.stdin.end()
          const [code] = await done
          if (failure) throw failure
          if (code !== 0) throw new Error('FFmpeg returned ' + code)
        } finally {
          if (!encoder.stdin.writableEnded) abandonEncode(encoder)
          await done
        }
      }
      if (cache) {
        let restore = false
        for (const [i, group] of cache.groups.entries()) {
          if (cache.valid(i)) {
            progress += group.frames
            console.log('Resumed through ' + group.shots.at(-1).key, progress + '/' + total)
            restore = true
            continue
          }
          if (restore) await page.evaluate((frames) => window.importOverlap(frames), cache.overlap(i - 1))
          restore = false
          const file = staging + '.part.mp4'
          await capture(group, file)
          cache.checkIn(i, file, await page.evaluate(() => window.exportOverlap()))
        }
        execFileSync(
          'ffmpeg',
          [
            '-nostdin',
            '-v',
            'error',
            '-f',
            'concat',
            '-safe',
            '1',
            '-i',
            cache.playlist(),
            ...score.inputs,
            ...score.mapping,
            '-c:v',
            'copy',
            '-video_track_timescale',
            String(fps * 512),
            '-movflags',
            '+faststart',
            staging,
          ],
          { stdio: 'inherit' },
        )
      } else await capture({ index: 0, shots: sequence, frames: total }, staging)
      console.log(total + ' frames at ' + fps + ' fps, ' + (total / fps).toFixed(2) + 's')
    },
    { width, height },
  )
  renameSync(staging, output)
  renameSync(staging + '.json', output + '.json')
  console.log('Saved ' + output)
} finally {
  cleanCapture()
  process.off('exit', cleanCapture)
  server.httpServer.closeAllConnections()
  await server.close()
}
