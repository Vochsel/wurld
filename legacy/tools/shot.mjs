// npm run shot -- shots [name=x,up,z,X,UP,Z,fov,hour,time ...]
// SIZE=1600x900 FRAMES=32 PORT=5173 Q='&quality=high'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { basename, dirname } from 'node:path'
import { browserTest } from './browser.mjs'
const [out = 'shots', ...views] = process.argv.slice(2)
const [width, height] = (process.env.SIZE || '1600x900').split('x').map(Number)
const frames = Number(process.env.FRAMES || 32)
const samples = Number(process.env.BENCH || 0)
if (
  ![width, height, frames].every((n) => Number.isInteger(n) && n > 0) ||
  !Number.isInteger(samples) ||
  samples < 0
)
  throw new Error('Use SIZE=1600x900 and positive integer FRAMES. BENCH can also be zero.')
const presets = {
  home: [-57, 14, 141, 52, 0.5, 138, 35, 7.3],
  tee: [-93.3, 1.42, 77.3, -88.2, 0.99, 78.66, 36, 7.3, 2.95],
  tee1: [-80, 10, 59, -165, 1, 154, 44, 7.3],
  drone: [330, 70, 330, 20, 0, -20, 40, 17.2],
  nine: [95, 4, 96, -60, 6, 58, 44, 8.2],
  five: [-19, 6, -122, -109, 2, -223, 40, 7.3],
  green7: [205, 3, 60, 232, 0, 86, 50, 8],
  low: [-34, 1.6, 140, 20, 1.5, 122, 46, 7.6],
  house: [-46, 9, 71, -76, 2, 57, 40, 7.15],
  bridge: [79.6, 2.1, 151, 62, 2.05, 140.3, 40, 7.3],
  golfers: [-36, 1.48, -220, -41, 1, -212, 31, 8.5, 1.7],
  putt: [-33.47, 1.33, 56.93, -42.47, 0.94, 52.93, 34, 7.3, 2.3],
  valley: [-68, 14, 96, 2, 0, 137, 40, 7.25],
}
const list = (views.length ? views : Object.keys(presets)).flatMap((view) => {
  if (/^view:[\w-]+$/.test(view)) return [[view.slice(5), { key: view.slice(5) }]]
  if (view.startsWith('@')) {
    const [path, frames] = view.slice(1).split('#')
    const cameras = JSON.parse(readFileSync(path, 'utf8'))
    const prefix = basename(dirname(path)).replace(/[^a-zA-Z0-9_-]/g, '_')
    return (frames ? frames.split(',') : Object.keys(cameras)).map((frame) => {
      const pose = cameras[+frame]
      if (!pose || !/^\d+$/.test(frame)) throw new Error('Missing camera ' + view + ' frame ' + frame)
      return [prefix + '-' + Number(frame), pose]
    })
  }
  const [name, coords] = view.split('=')
  const a = coords ? coords.split(',').map(Number) : presets[name]
  if (!/^[\w-]+$/.test(name) || !a || a.length < 6 || a.length > 9 || !a.every(Number.isFinite))
    throw new Error('Invalid view ' + view)
  return [[name, a]]
})

mkdirSync(out, { recursive: true })
await browserTest(
  async (page, open) => {
    await open('?still&ratio=1' + (process.env.Q || ''))
    const initial = await page.evaluate(() => ({
      time: new URLSearchParams(location.search).has('at') ? W.time : 1.5,
      hour: W.hour,
    }))
    for (const [name, coords] of list) {
      await page.evaluate(
        (a, defaults) => {
          W.time = a[8] ?? defaults.time
          const hour = a[7] ?? defaults.hour
          if (hour !== W.hour) W.setHour(hour)
          W.cam.up.set(0, 1, 0)
          if (a.key) {
            const entry = [...window.views.places, ...window.views.stops].find((s) => s.key === a.key)
            if (!entry) throw new Error('Unknown view in ' + W.id + ' ' + a.key)
            if (W.kind === 'venue') {
              W.show(entry)
              W.frame(0)
              return
            }
            const { eye, aim, fov } = entry.pose
            W.cam.position.copy(eye)
            W.cam.fov = fov
            W.cam.focus = eye.distanceTo(aim)
            W.cam.lookAt(aim)
            W.cam.updateProjectionMatrix()
            W.post.forget()
          } else if (a.eye) {
            W.cam.position.fromArray(a.eye)
            W.cam.up.fromArray(a.up)
            W.cam.fov = a.fov
            W.cam.focus = 0
            W.cam.lookAt(...a.aim)
            W.cam.updateProjectionMatrix()
            W.post.forget()
          } else W.view(...a.slice(0, 7))
          W.frame(0)
        },
        coords,
        initial,
      )
      await page.waitForFunction(() => !W.crowd?.waiting, { timeout: 30000 })
      const result = await page.evaluate(
        async ({ frames, samples }) => {
          const gl = W.rd.getContext(),
            pixel = new Uint8Array(4)
          const sync = () => gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel)
          if (W.crowd?.failed?.length) throw new Error('Missing people ' + W.crowd.failed.join(', '))
          W.post?.forget()
          // Freeze the simulation. Projection jitter still samples the pixel area.
          await window.settleFrame(frames)
          const image = W.rd.domElement.toDataURL('image/jpeg', 0.96)
          const times = []
          sync()
          for (let i = 0; i < samples; i++) {
            const start = performance.now()
            W.cam.position.x += 0.01
            W.frame(0.016)
            sync()
            times.push(performance.now() - start)
          }
          if (gl.isContextLost() || gl.getError() !== gl.NO_ERROR) throw new Error('Render failed')
          const { triangles, calls } = W.rd.info.render
          return { image, triangles, calls, people: W.crowd?.drawn, times }
        },
        { frames, samples },
      )
      writeFileSync(out + '/' + name + '.jpg', Buffer.from(result.image.split(',')[1], 'base64'))
      const timing = result.times.sort((a, b) => a - b)
      console.log(
        name,
        samples ? timing[Math.floor(samples * 0.5)].toFixed(1) + ' ms median,' : '',
        result.triangles + ' triangles,',
        result.calls + ' calls,',
        result.people?.join('/') || 'no actors',
      )
    }
  },
  { width, height },
)
