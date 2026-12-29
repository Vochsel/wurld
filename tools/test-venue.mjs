// npm run test:browser. Open a venue in the built site and use its controls.
import assert from 'node:assert/strict'
import { preview } from 'vite'
import { browserTest, drawn, fits } from './browser.mjs'

// How bright the picture is, from 0 to 255.
const brightness = () => {
  W.frame(0)
  const gl = W.rd.getContext(),
    { drawingBufferWidth: w, drawingBufferHeight: h } = gl
  const image = new Uint8Array(w * h * 4)
  gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, image)
  let sum = 0
  for (let i = 0; i < image.length; i += 4) sum += image[i] + image[i + 1] + image[i + 2]
  return sum / (3 * w * h)
}

const server = await preview({ preview: { host: '127.0.0.1', port: 0, open: false } })
process.env.BASE = server.resolvedUrls.local[0]
const base = new URL(process.env.BASE)
try {
  await browserTest(
    async (page, open) => {
      const requested = [],
        outside = []
      page.on('request', (req) => {
        const u = new URL(req.url())
        if (!/^https?:$/.test(u.protocol)) return
        if (u.origin !== base.origin) outside.push(u.href)
        requested.push(u.pathname)
      })
      const ready = (fn, ...args) => page.waitForFunction(fn, { timeout: 30000 }, ...args)
      const phase = (name) => ready((v) => app.phase === v, name)
      const key = (k) => page.keyboard.press(k)
      const click = (s) => page.click(s)
      const hidden = (s) => page.$eval(s, (e) => e.hidden)
      const param = (k) => new URL(page.url()).searchParams.get(k)
      const camera = () => page.evaluate(() => [...W.cam.position.toArray(), W.cam.fov])
      const same = (a, b) =>
        assert(
          a.every((v, i) => Math.abs(v - b[i]) < 0.002),
          `${a} is not ${b}`,
        )
      const view = async (name) => {
        await click('#choose')
        await click(`#chooser [data-view="${name}"]`)
        await ready((v) => app.current.key === v, name)
        await drawn(page)
      }

      // check makes three.js report a shader that fails to compile.
      await open('?world=warrenview&quality=smooth&ratio=1&check')
      assert.deepEqual(
        await page.evaluate(() => [W.kind, app.phase, app.current.key, W.hour, document.title]),
        ['venue', 'ground', 'hotel', 11, 'The Warren View Hotel · wurld'],
      )
      await drawn(page)
      await fits(page)
      assert(!requested.some((p) => /\/landscape-[^/]+\.js$/.test(p)))
      for (const s of ['#globe', '#map', '.shuffle']) assert.equal(await page.$(s), null)
      assert(await hidden('#sound'))
      assert.match(await page.$eval('#credits', (e) => e.textContent), /OpenStreetMap/)

      const outdoors = await camera()
      for (const room of ['mainbar', 'teddys']) {
        await view(room)
        assert.equal(param('view'), room)
        assert((await camera()).some((v, i) => Math.abs(v - outdoors[i]) > 5))
        await click('#fly')
        await phase('playing')
        assert.equal(param('fly'), '1')
        // Let the camera get inside, among the people, before looking.
        await page.evaluate(() => {
          for (let i = 0; i < 40; i++) W.frame(0.05)
        })
        await drawn(page)
        await key('Escape')
        await phase('ground')
        assert.equal(param('fly'), null)
      }
      console.log('Both rooms and their walk-throughs passed')

      await view('corner')
      const corner = await camera()
      await page.mouse.move(540, 250)
      await page.mouse.down()
      await page.mouse.move(700, 270, { steps: 4 })
      await page.mouse.up()
      await ready(() => !document.getElementById('reset').hidden)
      assert((await camera()).some((v, i) => Math.abs(v - corner[i]) > 1))
      await click('#reset')
      same(await camera(), corner)
      assert(await hidden('#reset'))
      await key(' ')
      await phase('playing')
      await key(' ')
      await phase('ground')
      same(await camera(), corner)
      await key('h')
      assert(await hidden('#hud'))
      await click('#stage')
      assert(!(await hidden('#hud')))

      const day = await page.evaluate(brightness)
      await click('#clock')
      await page.$eval('#hour', (b) => {
        b.value = 1290
        b.dispatchEvent(new Event('input'))
      })
      await ready(() => W.hour === 21.5)
      const night = await page.evaluate(brightness)
      assert(night > 2 && night < day * 0.6, `${night} at night and ${day} by day`)
      await page.select('#weather', 'rain')
      await ready(() => W.weather === 'rain' && document.querySelector('#rain').textContent.includes('mm/h'))
      await page.evaluate(() => {
        for (let i = 0; i < 20; i++) W.frame(0.05)
      })
      await drawn(page)
      await key('Escape')
      await key('0')
      await ready(() => app.current.key === 'hotel')
      assert.deepEqual([param('view'), param('hour'), param('weather')], [null, '21.5', 'rain'])
      console.log('Camera, keys, night and rain passed')

      for (const [width, height] of [
        [390, 844],
        [320, 640],
        [844, 390],
      ]) {
        await page.setViewport({ width, height, isMobile: true, hasTouch: true, deviceScaleFactor: 1 })
        await ready(() => window.app && window.ready)
        for (const name of ['teddys', 'corner']) {
          await view(name)
          await fits(page)
        }
        await click('#clock')
        assert(
          await page.$eval('#day', (e) => {
            const { left, right, bottom } = e.getBoundingClientRect()
            return !e.hidden && left >= 0 && right <= innerWidth && bottom <= innerHeight
          }),
        )
        await key('Escape')
      }
      console.log('Touch layouts passed')

      await page.setViewport({ width: 1080, height: 608 })
      await page.emulateMediaFeatures([{ name: 'prefers-reduced-motion', value: 'reduce' }])
      await open('?world=warrenview&quality=smooth&ratio=1&view=nowhere&hour=99&weather=none')
      assert.deepEqual(await page.evaluate(() => [app.current.key, W.hour, W.weather]), [
        'hotel',
        11,
        'coastal',
      ])
      assert(await hidden('#fly'))
      const rest = await camera()
      await page.evaluate(() => {
        for (let i = 0; i < 20; i++) W.frame(0.05)
      })
      same(await camera(), rest)
      assert.deepEqual(outside, [])
      console.log('Reduced motion, bad links and local-only asset requests passed')
    },
    { width: 1080, height: 608 },
  )
} finally {
  server.httpServer.closeAllConnections()
  await server.close()
}
