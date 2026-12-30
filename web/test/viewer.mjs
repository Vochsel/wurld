// Smoke test for the viewer (viewer.html), in a real browser: headless
// Chromium with software GL by default. Set WURLD_BROWSER_GPU=1 for hardware.
//
//   npm run build && node test/viewer.mjs        serves dist/ and tests it
//   node test/viewer.mjs --url http://localhost:5173/    tests a running dev server
//   node test/viewer.mjs --quick                 skips the heavier places
//   node test/viewer.mjs --teven                 only the live Teven WebGPU run
// Set CHROME to a browser executable to select a particular build for --teven.
//
// It walks the parity list in docs/ARCHITECTURE.md ("The viewer"): loading,
// orbit, zoom, pan and keys, the walk, going somewhere, views and number keys,
// flights with their timeline, the clock, date and weather, the map, the
// chooser and seeds, the share link, ripples and sound, H and ?, quality and
// adaptive resolution, a subject to follow, the globe, reduced motion, `still`,
// the phone layout, and the message without WebGL. Any console error fails it.
// Screenshots land in test/out/ as viewer-*.png.

import { createServer } from 'node:http'
import { existsSync, mkdirSync, readFileSync, statSync } from 'node:fs'
import { dirname, extname, join, normalize, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { launchBrowser, useHardware } from './chromium.mjs'

const here = dirname(fileURLToPath(import.meta.url))
const dist = resolve(here, '../dist')
const out = join(here, 'out')
const args = process.argv.slice(2)
const urlArg = args.includes('--url') ? args[args.indexOf('--url') + 1] : null
const quick = args.includes('--quick')
const teven = args.includes('--teven')
const TYPES = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.json': 'application/json',
  '.wasm': 'application/wasm',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.mp3': 'audio/mpeg',
  '.svg': 'image/svg+xml',
}

function serve() {
  if (!existsSync(join(dist, 'viewer.html'))) {
    console.error('web/dist/viewer.html is missing: run `npm run build` first, or pass --url.')
    process.exit(2)
  }
  const server = createServer((request, response) => {
    // The site is served under a sub-path, as GitHub Pages serves it: every URL in it must be relative.
    const full = normalize(decodeURIComponent(new URL(request.url, 'http://x').pathname)).replace(/^(\.\.[/\\])+/, '')
    const path = full.startsWith('/wurld/') ? full.slice(6) : null
    let file = join(dist, path ?? 'no-such-file')
    if (!path || !file.startsWith(dist) || !existsSync(file)) {
      response.writeHead(404).end('not found')
      return
    }
    if (statSync(file).isDirectory()) file = join(file, 'index.html')
    response.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream' })
    response.end(readFileSync(file))
  })
  return new Promise((done) => server.listen(0, '127.0.0.1', () => done({ server, url: `http://127.0.0.1:${server.address().port}/wurld/` })))
}

const problems = []
const check = (ok, message) => {
  console.log(`${ok ? '  ok  ' : ' FAIL '} ${message}`)
  if (!ok) problems.push(message)
}
const served = urlArg ? null : await serve()
const base = urlArg ?? served.url
mkdirSync(out, { recursive: true })
const browser = await launchBrowser({ hardware: teven || useHardware, autoplay: !teven })
const errors = []
const times = {}

async function open(viewport, query, options = {}) {
  const context = await browser.newContext({
    viewport,
    deviceScaleFactor: viewport.width < 600 ? 2 : 1,
    hasTouch: viewport.width < 600,
    ...options,
  })
  const page = await context.newPage()
  page.setDefaultTimeout(120_000)
  page.on('console', (message) => message.type() === 'error' && errors.push(message.text()))
  page.on('pageerror', (error) => errors.push(`uncaught: ${error.message}`))
  await page.goto(`${base}viewer.html?${query}`)
  return page
}
/** Waits for the place to be on show, and notes how long it took. */
async function ready(page, name) {
  const start = Date.now()
  await page.waitForFunction(() => window.ready || window.loadError, null, { timeout: 600_000 })
  const state = await page.evaluate(() => ({ error: window.loadError ?? null, cook: window.wurldViewer?.cookSeconds }))
  if (name && !state.error) times[name] = { cook: state.cook, load: (Date.now() - start) / 1000 }
  return state
}
const shot = (page, name) => page.screenshot({ path: join(out, `viewer-${name}.png`), timeout: 120_000 })
const V = (page, expression) => page.evaluate(`(() => { const v = window.wurldViewer; return ${expression} })()`)
const pose = (page) => V(page, '({ eye: v.nav.eye, focus: v.nav.focus, fov: v.nav.fov })')
const far = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2])
const query = (page) => page.evaluate(() => Object.fromEntries(new URLSearchParams(location.search)))
/** Waits until the camera has stopped gliding. */
async function still(page) {
  await page.waitForTimeout(120)
  await page.waitForFunction(() => !window.wurldViewer.nav.gliding, null, { timeout: 60_000 })
  await page.waitForTimeout(120)
  return pose(page)
}
/**
 * Waits until the picture has stopped changing: the frame for the last change is up.
 * Pictures of the same frame say nothing (software rendering draws about one a second), so
 * each comparison waits for the next frame, or for a while where the page has gone to rest.
 */
async function settled(page) {
  let last = null
  let same = 0
  // Sample at each new report from the worker. Small leaves, moving
  // water and the sky keep animating after the camera has come to rest.
  for (let i = 0; i < 160; i++) {
    const drawn = await V(page, 'v.quality.drawn')
    await page.waitForFunction((n) => window.loadError || window.wurldViewer.quality.drawn !== n, drawn,
      { timeout: 30_000, polling: useHardware ? 'raf' : 150 })
    const now = await page.evaluate(() => {
      if (window.loadError) throw new Error(window.loadError)
      // Area-average the samples. Picking a single texel per cell
      // aliases rustling treetops into large changes in brightness.
      const samples = window.wurldViewer.snapshot(192, 108)
      const grid = new Float32Array(48 * 27 * 4)
      for (let y = 0; y < 108; y++) {
        for (let x = 0; x < 192; x++) {
          const i = 4 * (y * 192 + x)
          const j = 4 * ((y >> 2) * 48 + (x >> 2))
          for (let k = 0; k < 4; k++) grid[j + k] += samples[i + k] / 16
        }
      }
      return [...grid]
    })
    // Water and cloud keep moving a little: wait for the large change to pass.
    // A frame drawn in the worker can take a moment to reach the page: black is not settled yet.
    if (last && difference(last, now) < 1.2 && (contrast(now) > 5 || i > 60)) {
      if (++same >= 2) return now
    } else same = 0
    last = now
  }
  return last
}
function difference(a, b) {
  let sum = 0
  for (let i = 0; i < a.length; i++) sum += Math.abs(a[i] - b[i])
  return sum / a.length
}
function contrast(a) {
  let low = 255
  let high = 0
  for (let i = 0; i < a.length; i += 4) {
    const luma = (a[i] + a[i + 1] + a[i + 2]) / 3
    low = Math.min(low, luma)
    high = Math.max(high, luma)
  }
  return high - low
}
async function hold(page, key, ms) {
  await page.keyboard.down(key)
  await page.waitForTimeout(ms)
  await page.keyboard.up(key)
}

/** The public viewer and its worker, with the adaptive scale held at 1 for timings. */
async function liveTeven() {
  const page = await open({ width: 1280, height: 720 }, 'world=teven&quality=auto&ratio=1&view=tee')
  const state = await ready(page, 'teven')
  if (state.error) throw new Error(state.error)
  const backend = await V(page, 'v.engine.info.backend')
  if (backend !== 'webgpu') throw new Error(`Teven test requires WebGPU, got ${backend}`)
  check(await V(page, 'v.cook.live === "actors" && v.current.key === "tee"'), 'the first tee opens with a separate actor stream')
  check(await V(page, 'v.nav.camera().fstop > 0 && !v.nav.camera(0).fstop'), 'the tee uses its lens and zero still selects a pinhole')
  const start = await V(page, 'v.snapshot(96, 54)')
  check(contrast(start) > 40, 'the first tee has a visible image')
  await page.waitForFunction(() => window.wurldViewer.state.time >= 2.5)
  const end = await V(page, 'v.snapshot(96, 54)')
  // The player is in the middle third. Keep the running creek and sky out of this measurement.
  const centre = (pixels) => pixels.filter((_, i) => {
    const x = (i >> 2) % 96
    const y = Math.floor(i / (4 * 96))
    return x >= 32 && x < 64 && y >= 15 && y < 42
  })
  check(difference(centre(start), centre(end)) > 2, 'the golfer moves through the drive')
  const restarted = await page.evaluate(() => {
    const v = window.wurldViewer
    v.go('putting')
    return v.state.time === 0 && v.current.key === 'putting'
  })
  check(restarted, 'selecting another view restarts its action')
  await still(page)
  await page.waitForFunction(() => window.wurldViewer.state.time >= 1.4)
  await shot(page, 'teven-putting')
  await page.keyboard.press('r')
  check(await V(page, 'v.state.time < 1'), 'reset replays the stroke')
  for (const key of ['grass', 'bridge', 'overview']) {
    await V(page, `v.go("${key}")`)
    await still(page)
    const lens = await V(page, 'v.nav.camera()')
    if (key === 'grass') check(Math.abs(lens.focus - 1.58) < 0.01, 'the grass view focuses in front of the orbit centre after a glide')
    if (key === 'overview') check(!lens.fstop && !lens.focus, 'a view without a lens returns to a pinhole')
    const from = await V(page, 'v.quality.drawn')
    await page.waitForFunction((n) => window.wurldViewer.quality.drawn > n, from)
    await page.waitForTimeout(1500)
    const frame = await V(page, 'v.quality')
    console.log(`  ${key} at 1280×720, ${frame.fps.toFixed(1)} frames/s, ratio ${frame.ratio}`)
    check(frame.ratio === 1 && await V(page, 'v.current.key') === key, `${key} draws at the requested scale`)
    await shot(page, 'teven-' + key)
  }
  await V(page, 'v.play()')
  await page.waitForFunction(() => window.wurldViewer.tour?.time > 0.1)
  await V(page, 'v.play()')
  await page.locator('#seek').evaluate((slider) => {
    slider.value = '500'
    slider.dispatchEvent(new Event('input'))
  })
  await page.waitForFunction(() => {
    const v = window.wurldViewer
    return v.tour?.paused && Math.abs(v.state.time - v.tour.duration * 0.5) < 0.01
  })
  const paused = await V(page, 'v.state.time')
  await page.waitForTimeout(300)
  check(await V(page, 'v.state.time') === paused, 'the actor clock follows the paused flight seek')
  await page.context().close()
}

async function standardViewer() {
  // ---- no WebGL: a clear message ------------------------------------------
  {
    const page = await open({ width: 900, height: 600 }, 'nogl')
    await page.waitForFunction(() => window.loadError)
    const text = await page.textContent('#say')
    check(/WebGPU or WebGL 2/.test(text), `without WebGL the page says what it needs ("${text.slice(0, 60)}…")`)
    await shot(page, 'no-webgl')
    await page.context().close()
  }

  // ---- desktop: a generated landscape ------------------------------------
  const page = await open({ width: 1280, height: 800 }, 'world=fernwater&quality=smooth')
  await page.waitForFunction(() => Number(document.getElementById('meter').getAttribute('aria-valuenow')) > 20)
  check(/Growing Fernwater|Reading|Fetching|Surveying/.test(await page.textContent('#say')), 'the loading screen says what it is doing, with a bar')
  await shot(page, 'loading')
  let state = await ready(page, 'fernwater')
  check(!state.error, `Fernwater opens (cooked in ${state.cook?.toFixed(1)} s)`)
  const info = await V(page, '({ backend: v.engine.info.backend, threaded: v.engine.info.threaded, ripple: !!v.engine.info.ripple, scale: !!v.engine.info.renderScale, views: v.views.map((x) => x.key), flights: v.flights.map((f) => f.name) })')
  console.log(`       ${info.backend}, ${info.threaded ? 'in a worker' : 'on the main thread'}; renderer ripples: ${info.ripple}, render scale: ${info.scale}`)
  let picture = await settled(page)
  check(contrast(picture) > 40, `the place is drawn (contrast ${contrast(picture).toFixed(0)})`)
  check((await page.textContent('h1')) === 'Fernwater' && (await page.textContent('#facts')) === 'Seed 7921', 'the card names the place and its seed')
  check(/^\d+:\d\d [ap]m$/.test(await page.textContent('#clock time')), 'the clock shows the hour')
  await shot(page, 'desktop')

  // Orbit, zoom, pan.
  const home = await pose(page)
  await page.mouse.move(640, 300)
  await page.mouse.down()
  await page.mouse.move(760, 340, { steps: 6 })
  await page.mouse.up()
  let now = await pose(page)
  check(far(now.eye, home.eye) > 1 && far(now.focus, home.focus) < 1e-3, 'a drag orbits the focus')
  check(await page.locator('#reset').isVisible(), 'taking the camera offers a way back')
  const before = far(now.eye, now.focus)
  await page.mouse.wheel(0, 400)
  now = await pose(page)
  check(far(now.eye, now.focus) > before * 1.2, 'the wheel zooms')
  let focus = now.focus
  await page.keyboard.down('Shift')
  await page.mouse.down()
  await page.mouse.move(700, 300, { steps: 4 })
  await page.mouse.up()
  await page.keyboard.up('Shift')
  now = await pose(page)
  check(far(now.focus, focus) > 0.5, 'Shift and drag pans')

  // Keys.
  focus = now.focus
  await hold(page, 'w', 500)
  now = await pose(page)
  check(far(now.focus, focus) > 0.5, 'W moves forward')
  const height = now.eye[1]
  await hold(page, 'e', 400)
  const slow = (await pose(page)).eye[1] - height
  await page.keyboard.down('Shift')
  const from = (await pose(page)).eye[1]
  await hold(page, 'e', 400)
  await page.keyboard.up('Shift')
  const fast = (await pose(page)).eye[1] - from
  check(slow > 0.3 && fast > slow * 2, `E climbs, faster with Shift (${slow.toFixed(1)} m, then ${fast.toFixed(1)} m)`)
  // Dispatch both edges in one turn so no animation frame can see the key held.
  const tap = await page.evaluate(() => {
    const nav = window.wurldViewer.nav
    const y = nav.eye[1], end = performance.now()
    for (const [type, when] of [['keydown', end - 80], ['keyup', end]]) {
      const event = new KeyboardEvent(type, { key: 'e', code: 'KeyE', bubbles: true })
      Object.defineProperty(event, 'timeStamp', { value: when })
      document.body.dispatchEvent(event)
    }
    return nav.eye[1] - y
  })
  check(tap > 0.2 && tap <= 7.21, 'a complete climb key press between frames is counted once')
  await page.keyboard.press('r')
  now = await still(page)
  check(far(now.eye, home.eye) < 0.01, 'R glides back to the view')

  // Double-click goes somewhere.
  const target = await V(page, 'v.pick([640, 520])')
  await page.mouse.dblclick(640, 520)
  now = await still(page)
  check(target && far(now.focus, target.point) < 0.5, 'a double-click moves the focus to that spot on the ground')

  // Walk.
  await page.keyboard.press('r')
  await still(page)
  await page.keyboard.press('t')
  await still(page)
  const above = () => V(page, 'v.nav.eye[1] - v.ground.floor(v.nav.eye[0], v.nav.eye[2])')
  check((await V(page, 'v.phase')) === 'walking' && Math.abs((await above()) - 1.68) < 0.02, 'T steps down to eye height on the ground')
  const stood = (await pose(page)).eye
  await page.keyboard.down('Shift')
  await hold(page, 'w', 1500)
  await page.keyboard.up('Shift')
  now = await pose(page)
  check(far(now.eye, stood) > 0.3 && Math.abs((await above()) - 1.68) < 0.02, `a walk follows the ground (${far(now.eye, stood).toFixed(1)} m on, still at eye height)`)
  await page.mouse.move(640, 300)
  await page.mouse.down()
  await page.mouse.move(540, 300, { steps: 4 })
  await page.mouse.up()
  const turned = await pose(page)
  check(far(turned.eye, now.eye) < 1e-3 && far(turned.focus, now.focus) > 0.5, 'on foot a drag turns the head')
  await shot(page, 'walk')
  await page.keyboard.press('t')
  await still(page)
  check((await V(page, 'v.phase')) === 'ground', 'T again rises back to an orbit')

  // Views and number keys.
  await page.keyboard.press('1')
  now = await still(page)
  const stream = await V(page, 'v.views[1]')
  check((await V(page, 'v.current.key')) === stream.key && far(now.eye, stream.pose.eye) < 0.01, `1 glides to the view "${stream.name}"`)
  check((await query(page)).view === stream.key && (await page.textContent('h1')) === stream.name, 'the address and the card follow the view')
  await page.click('#choose')
  check((await page.locator('#views button').count()) === info.views.length, 'the chooser lists every view')
  await shot(page, 'views')
  await page.locator('#views button').nth(2).click()
  await still(page)
  check((await V(page, 'v.current.key')) === info.views[2], 'choosing a view goes to it')
  await page.keyboard.press('0')
  await still(page)
  check((await V(page, 'v.current.key')) === 'overview' && !(await query(page)).view, '0 returns home')

  // A flight: play, scrub, pause, take control, rejoin, leave.
  await page.keyboard.press(' ')
  // Software GL draws a frame a second or slower, and a flight advances at most half a second a frame.
  await page.waitForFunction(() => window.wurldViewer.tour?.time > 0.5, null, { timeout: 30_000 }).catch(() => {})
  let tour = await V(page, '({ phase: v.phase, time: v.tour.time, duration: v.tour.duration })')
  check(tour.phase === 'playing' && tour.time > 0.5 && (await page.locator('#transport').isVisible()), `Space starts the flight (${tour.duration.toFixed(0)} s long)`)
  check((await query(page)).fly === '1', 'the address says a flight is playing')
  await page.locator('#seek').evaluate((slider) => {
    slider.value = '500'
    slider.dispatchEvent(new Event('input', { bubbles: true }))
  })
  tour = await V(page, '({ time: v.tour.time, duration: v.tour.duration })')
  check(Math.abs(tour.time - tour.duration / 2) < 0.1, 'the timeline scrubs the flight')
  await shot(page, 'flight')
  await page.keyboard.press(' ')
  const paused = await V(page, 'v.tour.time')
  await page.waitForTimeout(400)
  check((await V(page, 'v.phase')) === 'paused' && (await V(page, 'v.tour.time')) === paused, 'Space pauses it')
  await page.keyboard.press(' ')
  await page.waitForTimeout(300)
  await page.mouse.move(640, 300)
  await page.mouse.down()
  await page.mouse.move(700, 320, { steps: 4 })
  await page.mouse.up()
  check((await V(page, 'v.phase')) === 'taken', 'a drag takes control and the flight waits')
  const left = await V(page, 'v.tour.time')
  await page.keyboard.press('r')
  await page.waitForTimeout(600)
  check((await V(page, 'v.phase')) === 'playing' && (await V(page, 'v.tour.time')) > left, 'R rejoins the flight where it was')
  await page.keyboard.press('Escape')
  await still(page)
  check((await V(page, 'v.phase')) === 'ground' && !(await query(page)).fly && (await page.locator('#place').isVisible()), 'Escape leaves the flight')

  // Clock, date and weather.
  picture = await settled(page)
  const morning = await V(page, 'v.scene.sun')
  await page.click('#clock')
  await shot(page, 'clock')
  await page.locator('#hour').evaluate((slider) => {
    slider.value = String(17.5 * 60)
    slider.dispatchEvent(new Event('input', { bubbles: true }))
  })
  await page.waitForFunction((was) => window.wurldViewer.scene.sun.azimuth !== was, morning.azimuth)
  const hourCook = await V(page, 'v.cook.lastCookMs')
  times.hour = hourCook
  check(hourCook < 1500, `a new hour cooks the sky alone (${hourCook.toFixed(0)} ms)`)
  check((await query(page)).hour === '17.5' && (await page.textContent('#clock time')) === '5:30 pm', 'the address and the clock show 5:30 pm')
  let evening = await settled(page)
  check(difference(picture, evening) > 2, 'the light changes with the hour')
  check(/Sun \d+° up · [NSEW]+/.test(await page.textContent('#sunline')), `the panel says where the sun is (${await page.textContent('#sunline')})`)
  await page.selectOption('#weather', 'overcast')
  await page.waitForFunction(() => !window.wurldViewer.cook.cooking && !window.wurldViewer.cook.pending)
  const overcast = await settled(page)
  check((await query(page)).weather === 'overcast' && difference(evening, overcast) > 2, 'the weather changes the sky')
  const summer = await V(page, 'v.scene.sun.elevation')
  await page.fill('#calendar', '2026-06-21')
  await page.locator('#calendar').dispatchEvent('change')
  await page.waitForFunction((was) => window.wurldViewer.scene.sun.elevation !== was, summer)
  const winter = await V(page, 'v.scene.sun.elevation')
  check((await query(page)).day === '2026-06-21' && winter < summer, `the date moves the sun (${summer.toFixed(0)}° in December, ${winter.toFixed(0)}° in June)`)
  await page.locator('#times button').nth(1).click()
  await page.waitForFunction(() => !window.wurldViewer.cook.cooking && !window.wurldViewer.cook.pending)
  check((await page.textContent('#clock time')) === '12:30 pm', 'Midday sets the clock')
  await page.selectOption('#weather', 'clear')
  await page.keyboard.press('Escape')
  await settled(page)

  // The map.
  const ink = await page.locator('#mini').evaluate((canvas) => {
    const data = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data
    let blue = 0
    let low = 255
    let high = 0
    for (let i = 0; i < data.length; i += 4) {
      if (data[i + 2] > data[i] + 30) blue++
      low = Math.min(low, data[i + 1])
      high = Math.max(high, data[i + 1])
    }
    return { blue, range: high - low }
  })
  check(ink.blue > 200 && ink.range > 40, 'the little map shows the land and its water')
  await page.click('#map')
  await page.waitForTimeout(300)
  check((await page.locator('#map-pins button').count()) === info.views.length, 'the map has a pin for each view')
  await shot(page, 'map')
  await page.locator('#map-pins button').nth(1).click()
  await still(page)
  check((await V(page, 'v.current.key')) === info.views[1], 'a pin goes to its view')
  await page.click('#map')
  await page.waitForTimeout(300)
  const sheet = await page.locator('#map-pins').boundingBox()
  await page.mouse.click(sheet.x + sheet.width * 0.3, sheet.y + sheet.height * 0.7)
  now = await still(page)
  const grid = await V(page, '(({ minX, minZ, sizeX, sizeZ }) => ({ minX, minZ, sizeX, sizeZ }))(v.ground.near ?? v.ground.whole)')
  check(Math.abs(now.focus[0] - (grid.minX + 0.3 * grid.sizeX)) < 2 && Math.abs(now.focus[2] - (grid.minZ + 0.7 * grid.sizeZ)) < 2, 'a click on the map goes there')
  const arrow = await page.locator('#here').evaluate((node) => [parseFloat(node.style.left), parseFloat(node.style.top)])
  check(arrow[0] > 0 && arrow[0] < 100, 'the map marks where the camera is')
  await page.keyboard.press('Escape')

  // Places, seeds, share.
  await page.click('#brand')
  const places = await page.locator('#worlds a.option:not(.shuffle)').count()
  check(places >= 8 && (await page.locator('#worlds [aria-current]').textContent()).includes('Fernwater'), `the chooser lists ${places} places and marks this one`)
  const shuffle = await page.getAttribute('#shuffle', 'href')
  check(/world=fernwater/.test(shuffle) && /seed=\d+/.test(shuffle), 'New landscape links to another seed')
  check(/studio\.html\?open=fernwater/.test(await page.getAttribute('#studio', 'href')), 'the place opens in the studio from here')
  await shot(page, 'places')
  await page.click('#share')
  await page.waitForTimeout(200)
  check(await page.locator('#notice').isVisible(), 'the share link is copied, or shown')

  // Ripples: tap the water.
  await page.keyboard.press('1')
  await still(page)
  const wet = await V(page, '(() => { for (let y = 780; y > 300; y -= 20) for (let x = 200; x < 1100; x += 30) { const hit = v.pick([x, y]); if (hit?.water && !document.elementFromPoint(x, y).closest("#ui button, #ui .panel, #ui a")) return [x, y] } return null })()')
  check(!!wet, 'the stream view has water under the pointer somewhere')
  if (wet) {
    await page.mouse.click(wet[0], wet[1])
    await page.waitForTimeout(200)
    const tapped = await V(page, 'v.taps.at(-1)')
    check(tapped?.water && (info.ripple || (await page.locator('.ripple').count()) > 0), `a tap on water makes a ripple (${info.ripple ? 'drawn by the renderer' : 'a ring on the page: the renderer has no addRipple yet'})`)
    await shot(page, 'ripple')
  }

  // Sound.
  const audible = await V(page, 'v.sound.available')
  check(audible && (await page.locator('#sound').isVisible()), 'the sound button is there when the loops are built')
  if (audible) {
    await page.keyboard.press('m')
    await page.waitForFunction(() => window.wurldViewer.sound.ready, null, { timeout: 60_000 })
    const field = await V(page, 'v.sound.field')
    check(field.water > 0.05 && field.height < 30, `M turns sound on; by the stream the water is heard (level ${field.water.toFixed(2)}, pan ${field.waterPan.toFixed(2)})`)
    if (wet) await page.mouse.click(wet[0], wet[1])
    await page.keyboard.press('m')
    check(!(await V(page, 'v.sound.on')), 'M turns it off again')
  }

  // H, ?, quality.
  await page.keyboard.press('h')
  check(!(await page.locator('#hud').isVisible()), 'H hides the interface')
  await shot(page, 'hidden')
  await page.mouse.click(640, 200)
  check(await page.locator('#hud').isVisible(), 'a tap on the scene brings it back')
  await page.keyboard.press('?')
  check(await page.locator('#guide').isVisible(), '? opens the controls')
  await shot(page, 'help')
  check((await page.locator('#full').count()) === 1, 'there is a full screen button (F)')
  const ratio = await V(page, 'v.quality')
  check(ratio.quality === 'smooth' && ratio.ratio < 0.85, `slow frames lower the resolution (${ratio.fps.toFixed(1)} frames a second, scale ${ratio.ratio})`)
  await page.keyboard.press('Escape')
  await page.context().close()

  // ---- ratio, at, and a link that holds its state --------------------------
  {
    const page = await open({ width: 1000, height: 640 }, 'world=pebble-flat&hour=17.25&weather=overcast&ratio=0.5&at=42&fstop=2.8&quality=high')
    state = await ready(page, 'pebble-flat')
    const got = await V(page, '({ hour: v.state.hour, weather: v.state.weather, time: v.state.time, quality: v.quality, clock: document.querySelector("#clock time").textContent, size: [document.getElementById("stage").width, document.getElementById("stage").height] })')
    check(!state.error && got.hour === 17.25 && got.weather === 'overcast' && got.clock === '5:15 pm', 'a link opens at its hour and weather')
    check(got.time >= 42 && got.quality.ratio === 0.5 && got.quality.quality === 'high', 'at= starts the clock there and ratio= fixes the render scale')
    check((await V(page, 'v.nav.camera().fstop')) === 2.8, 'the aperture from the link reaches the camera')
    await page.keyboard.press('?')
    await page.click('[data-quality="auto"]')
    check((await query(page)).quality === 'auto', 'the quality switch changes the address')
    await page.context().close()
  }

  // ---- still: no interface, one frame --------------------------------------
  {
    const page = await open({ width: 800, height: 450 }, 'world=pebble-flat&still')
    state = await ready(page)
    check(!state.error && !(await page.locator('#ui').isVisible()), '`still` hides the interface and sets window.ready')
    await page.waitForTimeout(1500)
    const frames = await V(page, 'v.quality.drawn')
    await page.waitForTimeout(1500)
    check((await V(page, 'v.quality.drawn')) === frames, '`still` stops drawing once the frame is up')
    await shot(page, 'still')
    await page.context().close()
  }

  // ---- reduced motion ------------------------------------------------------
  {
    const page = await open({ width: 1000, height: 640 }, 'world=pebble-flat&fly', { reducedMotion: 'reduce' })
    state = await ready(page)
    check((await V(page, 'v.phase')) === 'ground', 'with reduced motion a link does not start a flight by itself')
    await page.mouse.move(500, 300)
    await page.mouse.down()
    await page.mouse.move(600, 330, { steps: 4 })
    await page.mouse.up()
    const moved = await pose(page)
    await page.keyboard.press('r')
    const back = await pose(page)
    const home = await V(page, 'v.views[0].pose')
    check(far(moved.eye, home.eye) > 0.5 && far(back.eye, home.eye) < 0.01, 'with reduced motion a view is cut to, not glided to')
    await page.context().close()
  }

  // ---- a subject to follow -------------------------------------------------
  {
    const page = await open({ width: 1000, height: 640 }, 'world=tiny-walk&view=follow-walker')
    state = await ready(page, 'tiny-walk')
    const views = await V(page, 'v.views.map((x) => x.key)')
    check(!state.error && views.includes('follow-walker'), 'a place with a subject offers to follow it')
    await page.waitForFunction(() => window.wurldViewer.cook.live !== 'unknown' && window.wurldViewer.cook.live !== 'probing')
    const live = await V(page, 'v.cook.live')
    const first = (await pose(page)).focus
    await page.waitForTimeout(2500)
    const later = (await pose(page)).focus
    check(live === 'yes' && far(first, later) > 0.2, `the camera stays with the walker as it moves (${far(first, later).toFixed(2)} m in 2.5 s)`)
    await shot(page, 'follow')
    await page.context().close()
  }

  // ---- phone ---------------------------------------------------------------
  {
    const page = await open({ width: 390, height: 844 }, quick ? 'world=pebble-flat' : 'world=fernwater&seed=5')
    state = await ready(page, quick ? null : 'fernwater (phone, seed 5)')
    check(!state.error && contrast(await settled(page)) > 40, 'the phone layout draws')
    check((await V(page, 'v.quality.quality')) === 'smooth', 'a touch screen starts in smooth quality')
    if (!quick) check((await page.textContent('#facts')) === 'Seed 5', 'a seed in the address grows that landscape')
    check(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'the phone layout does not overflow sideways')
    const inside = await page.evaluate(() => [...document.querySelectorAll('#bar button, #actions button, #map')].filter((b) => b.offsetParent).every((b) => { const r = b.getBoundingClientRect(); return r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight }))
    check(inside, 'every control is on the screen')
    await shot(page, 'phone')
    await page.locator('#clock').tap()
    check(await page.locator('#day').isVisible(), 'the clock panel opens on a tap')
    await shot(page, 'phone-clock')
    await page.locator('#day [data-close]').tap()
    await page.locator('#map').tap()
    await page.waitForTimeout(300)
    await shot(page, 'phone-map')
    await page.locator('#atlas [data-close]').tap()
    // Pinch: two fingers moving apart zoom in.
    const before = await pose(page)
    await page.evaluate(() => {
      const stage = document.getElementById('stage')
      const fire = (type, id, x, y) => stage.dispatchEvent(new PointerEvent(type, { pointerId: id, pointerType: 'touch', isPrimary: id === 11, clientX: x, clientY: y, bubbles: true, buttons: 1 }))
      stage.setPointerCapture = () => {}
      fire('pointerdown', 11, 150, 400)
      fire('pointerdown', 12, 240, 400)
      for (let i = 1; i <= 6; i++) {
        fire('pointermove', 11, 150 - 10 * i, 400)
        fire('pointermove', 12, 240 + 10 * i, 400)
      }
      fire('pointerup', 11, 90, 400)
      fire('pointerup', 12, 300, 400)
    })
    const after = await pose(page)
    check(far(after.eye, after.focus) < 0.8 * far(before.eye, before.focus), 'a pinch zooms')
    await page.locator('#choose').tap()
    await shot(page, 'phone-views')
    await page.context().close()
  }

  // ---- a real place: the globe ---------------------------------------------
  if (!quick) {
    const page = await open({ width: 1280, height: 800 }, 'world=warrenview&quality=smooth')
    state = await ready(page, 'warrenview')
    check(!state.error, `The Warren View opens (cooked in ${state.cook?.toFixed(1)} s)`)
    await settled(page)
    await shot(page, 'warrenview')
    check(await page.locator('#globe').isVisible(), 'a surveyed place has a Globe button')
    check(/OpenStreetMap/.test(await page.textContent('#credits')), 'its map data is credited on the page')
    await page.keyboard.press('g')
    await page.waitForFunction(() => window.wurldViewer.phase === 'orbit', null, { timeout: 60_000 })
    await page.waitForTimeout(600)
    check((await query(page)).globe === '1' && /km$/.test(await page.textContent('#distance')), `G rises to Earth (${await page.textContent('#distance')} up)`)
    check(await page.locator('#marker').isVisible(), 'the place is marked on the globe')
    await shot(page, 'globe')
    await page.locator('#back').click()
    await page.waitForFunction(() => window.wurldViewer.phase === 'ground', null, { timeout: 60_000 })
    check(!(await query(page)).globe && (await page.locator('#place').isVisible()), 'Return comes back down to the place')
    await page.context().close()
  }

}

try {
  if (teven) await liveTeven()
  else await standardViewer()
  check(errors.length === 0, `no console errors${errors.length ? `:\n        ${errors.join('\n        ')}` : ''}`)
} catch (error) {
  problems.push(String(error?.stack ?? error))
  console.error(error)
  if (errors.length) console.error('console errors:\n  ' + errors.join('\n  '))
} finally {
  await browser.close()
  served?.server.close()
}

console.log(teven ? '\nTimes in this browser (WebGPU)' : useHardware ? '\nTimes in this browser (native graphics)' : '\nTimes in this browser (software GL)')
for (const [name, value] of Object.entries(times))
  console.log(typeof value === 'number' ? `  ${name}: ${value.toFixed(0)} ms` : `  ${name}: cook ${value.cook?.toFixed(1)} s, on show after ${value.load.toFixed(1)} s`)
console.log(problems.length ? `\n${problems.length} problem(s). Screenshots: ${out}` : `\nViewer test passed. Screenshots: ${out}`)
process.exit(problems.length ? 1 : 0)
