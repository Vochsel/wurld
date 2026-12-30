// Smoke test for the landing page (index.html), in headless Chromium with
// software GL, on a desktop and a phone, served from a sub-path.
//
//   npm run build && node test/landing.mjs       serves dist/ under /wurld/ and tests it
//   node test/landing.mjs --shots /tmp/landing   also writes full-page pictures there
//
// It checks the Three.js world picker and that only scrolling to the oak
// starts the Rust demo. It checks that the live view replaces the poster,
// that changing a value in the code changes the picture, that the wind moves
// and stops off screen, that reduced motion holds still, that a browser with
// no WebGL keeps the poster and says so, that the path trace button works,
// that nothing scrolls sideways and that no console error is logged.

import { createServer } from 'node:http'
import { existsSync, mkdirSync, readFileSync, statSync } from 'node:fs'
import { createRequire } from 'node:module'
import { dirname, extname, join, normalize, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const dist = resolve(here, '../dist')
const args = process.argv.slice(2)
const out = args.includes('--shots') ? args[args.indexOf('--shots') + 1] : join(here, 'out')
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.wasm': 'application/wasm', '.webp': 'image/webp', '.jpg': 'image/jpeg', '.svg': 'image/svg+xml', '.png': 'image/png' }

let chromium
try {
  ;({ chromium } = await import('playwright'))
} catch {
  ;({ chromium } = createRequire(import.meta.url)('playwright'))
}
if (!existsSync(join(dist, 'index.html'))) {
  console.error('web/dist/index.html is missing: run `npm run build` first.')
  process.exit(2)
}
const server = createServer((request, response) => {
  // Served under a sub-path, as GitHub Pages serves it: every URL in the page must be relative.
  const full = normalize(decodeURIComponent(new URL(request.url, 'http://x').pathname)).replace(/^(\.\.[/\\])+/, '')
  const path = full.startsWith('/wurld/') ? full.slice(6) : null
  let file = join(dist, path ?? 'no-such-file')
  if (!path || !file.startsWith(dist) || !existsSync(file)) return response.writeHead(404).end('not found')
  if (statSync(file).isDirectory()) file = join(file, 'index.html')
  response.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream' })
  response.end(readFileSync(file))
})
await new Promise((done) => server.listen(0, '127.0.0.1', done))
const base = `http://127.0.0.1:${server.address().port}/wurld/`

const problems = []
const check = (ok, message) => {
  console.log(`${ok ? '  ok  ' : ' FAIL '} ${message}`)
  if (!ok) problems.push(message)
}
mkdirSync(out, { recursive: true })
const browser = await chromium.launch({ args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] })
const errors = []

async function open(viewport, query = '', options = {}) {
  const phone = viewport.width < 600
  const context = await browser.newContext({ viewport, deviceScaleFactor: phone ? 2 : 1, hasTouch: phone, isMobile: phone, ...options })
  const page = await context.newPage()
  page.setDefaultTimeout(180_000)
  page.on('console', (message) => message.type() === 'error' && errors.push(message.text()))
  page.on('pageerror', (error) => errors.push(`uncaught: ${error.message}`))
  const load = { bytes: 0, files: 0 }
  page.on('response', async (response) => {
    const body = await response.body().catch(() => null)
    if (body) {
      load.bytes += body.length
      load.files++
    }
  })
  await page.goto(`${base}${query}`)
  return { page, load }
}
const L = (page, expression) => page.evaluate(`(() => { const v = window.wurldLanding; return ${expression} })()`)
const live = (page) => page.waitForFunction(() => window.wurldLanding?.live || window.wurldLanding?.error, null, { timeout: 300_000 })
const difference = (a, b) => a.reduce((sum, value, i) => sum + Math.abs(value - b[i]), 0) / a.length
const sideways = (page) => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)
const showOak = (page) => page.evaluate(() => document.getElementById('stage').scrollIntoView({ behavior: 'instant', block: 'center' }))
/** Waits for the cook that a changed number asks for, then for three new frames to be drawn and shown. */
async function settle(page, cook = false) {
  const from = await L(page, '({ cooks: v.cooks, frames: v.stats.frames })')
  await page.waitForFunction(
    ([cooks, frames]) => window.wurldLanding.cooks >= cooks && window.wurldLanding.stats.frames >= frames,
    [from.cooks + (cook ? 1 : 0), from.frames + 3],
    { timeout: 300_000 },
  )
  await page.waitForTimeout(1500)
  return L(page, 'v.snapshot()')
}

try {
  for (const [name, viewport] of [
    ['desktop', { width: 1440, height: 900 }],
    ['phone', { width: 390, height: 844 }],
  ]) {
    console.log(`${name} ${viewport.width}x${viewport.height}`)
    const { page, load } = await open(viewport)
    await page.waitForSelector('.worlds button')
    const hero = page.locator('.panorama img')
    await hero.evaluateAll((imgs) => Promise.all(imgs.map((img) => img.decode())))
    check(!(await L(page, 'v')) && !(await page.evaluate(() => performance.getEntriesByType('resource').some((r) => r.name.endsWith('.wasm')))), 'the world picker starts without the 3D engine')
    await page.screenshot({ path: join(out, `landing-${name}-worlds.png`) })
    for (const world of ['teven', 'fernwater', 'warrenview']) {
      await page.click(`[data-world="${world}"]`)
      const link = new URL(await page.getAttribute('#visit', 'href'), base)
      const tour = new URL(await page.getAttribute('#tour', 'href'), base)
      const rust = new URL(await page.getAttribute('#rust-view', 'href'), base)
      check(link.pathname === '/wurld/explore/index.html' && !link.searchParams.has('fly') && tour.searchParams.has('fly')
        && [link, tour, rust].every((u) => u.searchParams.get('world') === world)
        && await page.locator('.panorama img:not([aria-hidden="true"])').getAttribute('src') === `explore/stills/${world}.jpg`
        && (await sideways(page)) <= 0, `${world} selects the matching panorama, 3D view, flight and Rust viewer`)
    }
    await page.keyboard.press('ArrowRight')
    check((await page.textContent('#scene-title')) === 'Teven', 'the arrow key wraps the last choice to the first')
    check((await page.request.get(base + 'explore/index.html?world=teven')).ok(), 'the Three.js viewer is deployed under the same sub-path')
    await showOak(page)
    await page.waitForSelector('#poster')
    const poster = await page.locator('#poster').evaluate((img) => img.decode().then(() => img.naturalWidth))
    check(poster === 1600 && !(await L(page, 'v?.live')), 'the poster shows before the engine is ready')
    await page.screenshot({ path: join(out, `landing-${name}-poster.png`) })
    await live(page)
    const state = await L(page, '({ error: v.error, first: v.firstFrameMs, cook: v.cookMs, triangles: v.stats?.triangles })')
    check(!state.error, `the live view starts (${state.error ?? 'no error'})`)
    const faded = await page.waitForFunction(() => getComputedStyle(document.getElementById('live')).opacity === '1', null, { timeout: 15_000 }).then(() => true, () => false)
    check(faded, 'the live view has faded in over the poster')
    console.log(`       first live frame after ${(state.first / 1000).toFixed(1)} s; the oak cooked in ${(state.cook / 1000).toFixed(1)} s; ${(state.triangles / 1e6).toFixed(2)} million triangles a frame; ${(load.bytes / 1048576).toFixed(2)} MB in ${load.files} files`)
    check(state.triangles > 100_000 && state.triangles < 3_500_000, 'a frame is under about three million triangles')
    check((await page.locator('#code input').count()) === 4, 'the code shows four values as controls')
    check(/million triangles/.test(await page.textContent('#status')), `the status gives measured numbers ("${(await page.textContent('#status')).slice(0, 70)}…")`)
    let picture = await settle(page)
    await page.screenshot({ path: join(out, `landing-${name}-live.png`) })
    await page.screenshot({ path: join(out, `landing-${name}-full.png`), fullPage: true })
    check((await sideways(page)) <= 0, 'the page does not scroll sideways')

    // The wind moves the picture, with the camera held where an arrow key left it.
    await page.focus('#live')
    await page.keyboard.press('ArrowRight')
    picture = await settle(page)
    const later = await settle(page)
    check(difference(picture, later) > 0.02, `the wind moves the picture (difference ${difference(picture, later).toFixed(2)})`)

    // A value in the code regrows the tree.
    await page.fill('#p-age', '18')
    await page.waitForFunction(() => window.wurldLanding.values.age === 18)
    const young = await settle(page, true)
    check(difference(later, young) > 1.5, `age 18 is a smaller tree (difference ${difference(later, young).toFixed(1)})`)
    await page.screenshot({ path: join(out, `landing-${name}-young.png`) })
    await page.fill('#p-hour', '17')
    const evening = await settle(page, true)
    check(difference(young, evening) > 1.5, `hour 17 changes the light (difference ${difference(young, evening).toFixed(1)})`)
    check(await page.locator('#reset').isVisible(), 'a changed value offers Reset')

    if (name === 'desktop') {
      // Drag to orbit; arrow keys too.
      const before = await L(page, 'v.snapshot()')
      const box = await page.locator('#live').boundingBox()
      const x = box.x + box.width * 0.35
      const y = box.y + box.height * 0.5
      await page.mouse.move(x, y)
      await page.mouse.down()
      await page.mouse.move(x + 170, y, { steps: 5 })
      await page.mouse.up()
      const turned = await settle(page)
      check(difference(before, turned) > 0.5, `a drag orbits the tree (difference ${difference(before, turned).toFixed(1)})`)
      await page.focus('#live')
      await page.keyboard.press('ArrowRight')
      await page.keyboard.press('ArrowRight')
      check(difference(turned, await settle(page)) > 0.2, 'the arrow keys orbit it')
      // Wheel events are asynchronous. Check the actual distance scrolled
      // from the canvas, including on a slow software compositor.
      await page.mouse.move(x, y)
      const from = await page.evaluate(() => scrollY)
      await page.mouse.wheel(0, 500)
      const scrolled = await page.waitForFunction((y) => scrollY - y > 300, from, { timeout: 5000 }).then(() => true, () => false)
      check(scrolled, 'the wheel over the picture scrolls the page')
      await showOak(page)

      // Path trace this view.
      if (await page.locator('#trace').isVisible()) {
        await page.click('#trace')
        await page.waitForFunction(() => window.wurldLanding.traced, null, { timeout: 300_000 })
        const traced = await L(page, 'v.traced')
        check(/Back to live/.test(await page.textContent('#trace')), `the view is path traced in the page (${traced.width}x${traced.height}, ${traced.samples} samples, ${(traced.ms / 1000).toFixed(1)} s)`)
        await page.screenshot({ path: join(out, 'landing-desktop-traced.png') })
        await page.click('#trace')
      } else console.log('       no path trace in this build of the engine: the button stays hidden')
    } else {
      check((await page.locator('#live').evaluate((c) => getComputedStyle(c).touchAction)).includes('pan-y'), 'on a phone a vertical swipe on the picture scrolls the page')
    }

    // Off screen the engine rests.
    await page.evaluate(() => document.getElementById('start').scrollIntoView())
    await page.waitForFunction(() => window.wurldLanding.paused)
    await page.waitForTimeout(1500)
    const rested = await L(page, 'v.cooks + v.frames')
    await page.waitForTimeout(2000)
    check((await L(page, 'v.cooks + v.frames')) === rested, 'off screen it stops cooking and drawing')
    const stills = page.locator('.stills img')
    await stills.first().scrollIntoViewIfNeeded()
    check(await stills.evaluateAll(async (imgs) => {
      await Promise.all(imgs.map((img) => img.decode()))
      return imgs.length === 2 && imgs.every((img, i) => img.naturalWidth >= 1280 &&
        new URL(img.closest('a').href).searchParams.get('view') === ['canopy', 'terrace'][i])
    }), 'poinciana and rainfall stills open their Teven cameras')
    check(await page.locator('a[href*="world=the-cast"], img[src$="/cast.webp"]').count() === 0, 'the gallery has no cast preview or link')
    const links = await page.locator('a[href^="studio.html"], a[href^="viewer.html"]').count()
    check(links >= 8 && (await page.locator('a[href^="/"]').count()) === 0, `links to the studio and viewer are relative (${links})`)
    await page.context().close()
  }

  // Reduced motion: no sway, no wind clock.
  {
    const { page } = await open({ width: 1000, height: 700 }, '', { reducedMotion: 'reduce' })
    await showOak(page)
    await live(page)
    await page.waitForTimeout(2500)
    const [cooks, frames] = await L(page, '[v.cooks, v.frames]')
    await page.waitForTimeout(2500)
    check(!(await L(page, 'v.error')) && (await L(page, 'v.cooks')) === cooks && (await L(page, 'v.frames')) === frames && cooks >= 1, `with reduced motion the picture holds still (${cooks} cook, ${frames} frame, ${await L(page, 'v.error')})`)
    await page.context().close()
  }

  // Neither WebGPU nor WebGL 2: the poster stays and the page says so.
  {
    const { page } = await open({ width: 1000, height: 700 }, '?nogl')
    await showOak(page)
    await page.waitForFunction(() => window.wurldLanding?.error)
    const text = await page.textContent('#status')
    check(/neither WebGPU nor WebGL 2/.test(text) && (await page.locator('#live').evaluate((c) => getComputedStyle(c).opacity)) === '0', 'without WebGPU or WebGL 2 the poster stays and the page says why')
    await page.screenshot({ path: join(out, 'landing-no-webgl.png') })
    await page.context().close()
  }

  // The studio moved to studio.html and still opens.
  {
    const { page } = await open({ width: 1200, height: 760 }, 'studio.html?fresh&open=landing-oak')
    await page.waitForFunction(() => /groundCover/.test(document.querySelector('.cm-content')?.textContent ?? ''), null, { timeout: 120_000 }).catch(() => {})
    check(/groundCover/.test((await page.textContent('.cm-content').catch(() => '')) ?? ''), 'studio.html opens the landing place as code')
    await page.context().close()
  }

  check(errors.length === 0, `no console errors${errors.length ? `: ${errors.slice(0, 3).join(' | ')}` : ''}`)
} finally {
  await browser.close()
  server.close()
}
if (problems.length) {
  console.error(`\n${problems.length} problem(s):\n  ${problems.join('\n  ')}`)
  process.exit(1)
}
console.log('\nlanding: all checks passed')
