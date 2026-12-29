// Smoke test for the studio, in a real browser (headless Chromium, software GL).
//
//   npm run build && npm test          serves dist/ and tests it
//   node test/smoke.mjs --url http://localhost:5173/     tests a running dev server
//
// It loads the app and waits for the example place (a script) to cook and
// draw; checks the script makes the graph the native build pinned; moves a
// parameter slider and edits the code and checks the picture changes each
// time; checks completions, and that a wrong parameter, a syntax error, an
// endless loop and a cook error are each reported on a line of the code; looks
// at the read-only graph tab; path traces if the engine can; opens a JSON
// asset as a script; plays a story frame; loads the phone layout; and fails on
// any console error or uncaught exception.
// Screenshots land in test/out/.

import { createServer } from 'node:http'
import { existsSync, mkdirSync, readFileSync, statSync } from 'node:fs'
import { createRequire } from 'node:module'
import { dirname, extname, join, normalize, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const dist = resolve(here, '../dist')
const out = join(here, 'out')
const args = process.argv.slice(2)
const urlArg = args.includes('--url') ? args[args.indexOf('--url') + 1] : null
const TYPES = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.json': 'application/json',
  '.wasm': 'application/wasm',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
}

// Playwright is expected to be installed already, here or globally.
let chromium
try {
  ;({ chromium } = await import('playwright'))
} catch {
  ;({ chromium } = createRequire(import.meta.url)('playwright'))
}

function serve() {
  if (!existsSync(join(dist, 'index.html'))) {
    console.error('web/dist is missing: run `npm run build` first, or pass --url.')
    process.exit(2)
  }
  const server = createServer((request, response) => {
    const path = normalize(decodeURIComponent(new URL(request.url, 'http://x').pathname)).replace(/^(\.\.[/\\])+/, '')
    let file = join(dist, path)
    if (!file.startsWith(dist) || !existsSync(file)) {
      response.writeHead(404).end('not found')
      return
    }
    if (statSync(file).isDirectory()) file = join(file, 'index.html')
    response.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream' })
    response.end(readFileSync(file))
  })
  return new Promise((done) =>
    server.listen(0, '127.0.0.1', () => done({ server, url: `http://127.0.0.1:${server.address().port}/` })),
  )
}

const problems = []
const check = (ok, message) => {
  console.log(`${ok ? '  ok  ' : ' FAIL '} ${message}`)
  if (!ok) problems.push(message)
}

const served = urlArg ? null : await serve()
const base = urlArg ?? served.url
mkdirSync(out, { recursive: true })
const browser = await chromium.launch({
  args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'],
})
const errors = []

async function open(viewport, query) {
  const context = await browser.newContext({
    viewport,
    deviceScaleFactor: viewport.width < 600 ? 2 : 1,
    hasTouch: viewport.width < 600,
  })
  const page = await context.newPage()
  page.on('console', (message) => message.type() === 'error' && errors.push(message.text()))
  page.on('pageerror', (error) => errors.push(`uncaught: ${error.message}`))
  await page.goto(`${base}studio.html?fresh&test&${query}`)
  return page
}

/** Waits until cook number `after` has been passed, nothing is cooking, and the frame is on the page. */
async function cooked(page, after = 0) {
  await page.waitForFunction(
    (n) => window.wurld && wurld.store.cook.number > n && !wurld.store.cook.running,
    after,
    { timeout: 180_000 },
  )
  await settled(page)
  return page.evaluate(() => ({ number: wurld.store.cook.number, error: wurld.store.cook.error?.message ?? null }))
}

/** Waits until the viewport's picture has stopped changing: the frame for the last cook is up. */
async function settled(page) {
  let last = null
  for (let i = 0; i < 100; i++) {
    await page.waitForTimeout(250)
    const now = await pixels(page)
    if (last && contrast(now) > 0 && difference(last, now) === 0) return
    last = now
  }
  throw new Error('the viewport never settled')
}

/** The viewport's picture as a coarse grid of colours. */
function pixels(page) {
  return page.evaluate(async () => {
    const shot = await wurld.snapshot()
    const small = document.createElement('canvas')
    small.width = 48
    small.height = 27
    const g = small.getContext('2d')
    g.drawImage(shot, 0, 0, small.width, small.height)
    return [...g.getImageData(0, 0, small.width, small.height).data]
  })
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

const nodeCount = (page) => page.evaluate(() => Object.keys(wurld.store.doc.nodes).length)

/** Replaces the script as if it had been typed, and waits for it to be evaluated. */
async function retype(page, change) {
  await page.evaluate((source) => {
    const edit = new Function('text', `return (${source})(text)`)
    wurld.code.type(edit(wurld.code.text))
  }, change.toString())
  // The script runs a moment after the last keystroke.
  await page.waitForTimeout(700)
}
const scriptError = (page) => page.evaluate(() => wurld.store.scriptError)
const pinned = JSON.parse(readFileSync(resolve(here, '../../crates/wurld-script/tests/hashes.json'), 'utf8'))

try {
  // ---- desktop: load, cook, edit ----------------------------------------
  const page = await open({ width: 1440, height: 900 }, 'open=pebble-flat')
  let state = await cooked(page)
  check(state.error === null, `the example place cooks (${await page.textContent('.cook')})`)
  const info = await page.evaluate(() => ({
    backend: wurld.engine.info.backend,
    threaded: wurld.engine.info.threaded,
    version: wurld.engine.info.version,
    types: wurld.store.types.size,
  }))
  console.log(
    `       engine ${info.version}, ${info.backend}, ${info.threaded ? 'in a worker' : 'on the main thread'}, ${info.types} node types`,
  )
  check(info.types > 50, 'the node catalogue is loaded')

  // The code is the default view, and it is the library's own script.
  const original = await page.evaluate(() => wurld.code.text)
  check(
    (await page.locator('.script .cm-content').isVisible()) && original.includes('export default place({') && original.includes('from "wurld"'),
    'the code editor shows the place as a script',
  )
  const hash = await page.evaluate(() => wurld.hash())
  check(
    hash === pinned['library/places/pebble-flat/place.js'],
    `the script makes the same graph here as natively (hash ${hash})`,
  )
  const nodes = await nodeCount(page)
  const first = await pixels(page)
  check(contrast(first) > 30, `the viewport shows a picture (contrast ${contrast(first).toFixed(0)})`)
  await page.screenshot({ path: join(out, 'studio.png') })

  // A place parameter, through its slider in the parameters panel.
  const hour = page.locator('.param[data-param="hour"] input.num')
  await hour.click()
  await hour.fill('17.5')
  await hour.press('Enter')
  state = await cooked(page, state.number)
  const second = await pixels(page)
  check(
    state.error === null && difference(first, second) > 2,
    `the parameter slider "hour" changes the picture (difference ${difference(first, second).toFixed(1)})`,
  )

  // Editing the code recooks.
  await retype(page, (text) => text.replace('amplitude: 0.6', 'amplitude: 4'))
  state = await cooked(page, state.number)
  const third = await pixels(page)
  check(
    state.error === null && difference(second, third) > 2,
    `editing "amplitude" in the code changes the picture (difference ${difference(second, third).toFixed(1)})`,
  )
  check(
    (await page.evaluate(() => wurld.store.overrides.hour)) === 17.5,
    'the slider keeps its value when the code changes',
  )
  await page.screenshot({ path: join(out, 'edited.png') })

  // Completions come from the node catalogue: node types, then a node's parameters.
  await page.locator('.script .cm-content').click()
  await page.keyboard.press('Control+End')
  await page.keyboard.press('Enter')
  await page.keyboard.type('const more = ground.scat')
  await page.waitForSelector('.cm-tooltip-autocomplete', { timeout: 5000 })
  const offered = await page.locator('.cm-tooltip-autocomplete li').allTextContents()
  check(offered.some((o) => o.startsWith('scatter')), `typing ".scat" offers scatter (${offered.slice(0, 3).join(', ')})`)
  // The list ignores keys for a moment after it opens.
  await page.waitForTimeout(400)
  await page.keyboard.press('Enter')
  await page.keyboard.type('({ co')
  await page.waitForSelector('.cm-tooltip-autocomplete', { timeout: 5000 })
  const keys = await page.locator('.cm-tooltip-autocomplete li').allTextContents()
  check(keys.some((o) => o.startsWith('count')), `inside scatter({ … }) its parameters are offered (${keys.slice(0, 2).join(', ')})`)
  await page.screenshot({ path: join(out, 'completion.png') })
  await page.keyboard.press('Escape')

  // A mistake in the script: marked on its line, and the last good picture stays.
  await retype(page, (text) => text.slice(0, text.lastIndexOf('const more')).replace('count: p.stones', 'cont: p.stones'))
  let wrong = await scriptError(page)
  check(
    wrong && wrong.line > 0 && wrong.message.includes('did you mean `count`') && (await page.locator('.cm-lintRange-error').count()) > 0,
    `a wrong parameter is marked on its line (line ${wrong?.line}: ${wrong?.message})`,
  )
  check((await page.textContent('.cook')).startsWith('Script error'), 'the status says the script has an error')
  check(difference(third, await pixels(page)) === 0, 'the viewport keeps the last graph that worked')
  await page.locator('.cm-lintRange-error').first().hover()
  await page.waitForTimeout(500)
  await page.screenshot({ path: join(out, 'error.png') })
  await page.mouse.move(700, 500)

  // Half-typed code is a syntax error with a line, not a crash.
  await retype(page, (text) => text.replace('cont: p.stones', 'count: p.stones').replace('grid({ size: [80, 0, 80],', 'grid({ size: [80, 0, 80,'))
  wrong = await scriptError(page)
  check(wrong && wrong.line > 0, `a syntax error has a line (line ${wrong?.line}: ${wrong?.message})`)

  // A loop that never ends is stopped, and the next script runs.
  await retype(page, (text) => text.replace('grid({ size: [80, 0, 80,', 'grid({ size: [80, 0, 80],') + '\nwhile (true) {}\n')
  await page.waitForFunction(() => wurld.store.scriptError?.message.includes('did not finish'), null, { timeout: 20_000 })
  check(true, 'an endless loop is stopped')

  // A mistake only the engine can see: reported on the line of the node.
  await retype(page, (text) => text.replace('\nwhile (true) {}\n', '').replace('amplitude: 4', 'amplitude: "=no_such_function(1)"'))
  state = await cooked(page, state.number)
  const marked = await page.evaluate(() => ({
    line: wurld.store.lines.dunes?.line,
    text: document.querySelector('.cm-lintRange-error')?.closest('.cm-line')?.textContent ?? '',
  }))
  check(
    (await scriptError(page)) === null && state.error !== null && marked.text.includes('noiseDisplace'),
    `a bad expression is reported on the line of its node (line ${marked.line}: ${state.error})`,
  )
  await page.evaluate((text) => wurld.code.type(text), original)
  state = await cooked(page, state.number)
  check(state.error === null && (await page.locator('.cm-lintRange-error').count()) === 0, 'putting the code right clears the error')

  // The graph is an inspector behind a tab.
  await page.locator('.tabs button[data-tab="graph"]').click()
  check((await page.locator('.graph .node').count()) === nodes, `the graph tab shows all ${nodes} nodes`)
  check((await page.locator('.node-time').count()) > 0, 'nodes show their cook times')
  await page.locator('.node[data-name="dunes"]').click()
  check(
    (await page.textContent('.params-type')).includes('noise_displace'),
    'selecting a node shows its parameters and documentation',
  )
  await page.screenshot({ path: join(out, 'graph.png') })
  await page.keyboard.press('Delete')
  check((await nodeCount(page)) === nodes, 'the graph cannot be edited: the script makes it')
  await page.locator('.tabs button[data-tab="code"]').click()

  // The Render button is there only when the engine can path trace.
  if (await page.evaluate(() => !!wurld.engine.info.pathTrace)) {
    await page.locator('button.render').click()
    await page.waitForSelector('.render-view canvas', { timeout: 240_000 })
    check(true, 'Render path traces the view')
    await page.screenshot({ path: join(out, 'render.png') })
    await page.locator('.render-view').click()
  } else {
    check(await page.locator('button.render').isHidden(), 'without a path tracing API the Render button is hidden')
  }

  // A story: the shot's camera and caption come from the story file.
  const stories = await page.locator('.timeline select option').count()
  if (stories > 1) {
    await page.locator('.timeline select').selectOption({ index: 1 })
    await page.waitForFunction(() => wurld.store.story && wurld.store.storyShot !== '' && !wurld.store.cook.running, null, {
      timeout: 180_000,
    })
    await page.evaluate(() => wurld.timeline.setTime(1.5))
    await page.waitForFunction(() => wurld.store.captions.length > 0 && !wurld.store.cook.running, null, { timeout: 60_000 })
    await settled(page)
    const shot = await page.evaluate(() => ({
      shot: wurld.store.storyShot,
      caption: wurld.store.captions.join(' '),
      error: wurld.store.cook.error?.message ?? null,
      length: wurld.store.story.duration,
    }))
    check(
      shot.error === null && shot.shot !== '',
      `a story plays: shot "${shot.shot}" of ${shot.length} s, caption "${shot.caption}"`,
    )
    await page.screenshot({ path: join(out, 'story.png') })
  }
  // A graph file opens as the script that makes it, and that script makes the same graph.
  await page.locator('.tabs button[data-tab="library"]').click()
  await page.locator('.lib-search input').fill('outcrop')
  await page.locator('.lib-row.asset').first().click()
  await page.locator('.library button:text-is("Open")').click()
  await page.waitForFunction(() => wurld.store.doc.meta?.id === 'rock/outcrop' && !wurld.store.cook.running && wurld.store.cook.scene, null, { timeout: 120_000 })
  const converted = await page.evaluate(async () => ({
    text: wurld.code.text,
    hash: await wurld.hash(),
    json: await wurld.engine.graphHash(await (await fetch('library/assets/rock/outcrop.json')).text()),
  }))
  check(
    converted.text.includes('export default asset({') && converted.hash === converted.json,
    `a JSON asset opens as a script that makes the same graph (hash ${converted.hash})`,
  )
  await page.locator('.tabs button[data-tab="code"]').click()
  await settled(page)
  await page.screenshot({ path: join(out, 'asset.png') })

  await page.context().close()

  // ---- phone: the same app in one column ---------------------------------
  const phone = await open({ width: 390, height: 844 }, 'open=pebble-flat')
  state = await cooked(phone)
  check(state.error === null && contrast(await pixels(phone)) > 30, 'the phone layout cooks and draws')
  const fits = await phone.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
  check(fits, 'the phone layout does not overflow sideways')
  check(await phone.locator('.script .cm-content').isVisible(), 'the phone shows the code under the viewport')
  await phone.screenshot({ path: join(out, 'phone-code.png') })
  await phone.locator('.tabs button[data-tab="params"]').click()
  await phone.waitForTimeout(200)
  check(await phone.locator('.param[data-param="hour"]').isVisible(), 'the parameters tab shows the place parameters')
  await phone.screenshot({ path: join(out, 'phone-params.png') })
  await phone.locator('.tabs button[data-tab="graph"]').click()
  await phone.waitForTimeout(200)
  check((await phone.locator('.graph .node').count()) > 0, 'the graph tab shows the nodes')
  await phone.screenshot({ path: join(out, 'phone-graph.png') })
  await phone.context().close()

  check(errors.length === 0, `no console errors${errors.length ? `:\n        ${errors.join('\n        ')}` : ''}`)
} catch (error) {
  problems.push(String(error?.stack ?? error))
  console.error(error)
  if (errors.length) console.error('console errors:\n  ' + errors.join('\n  '))
} finally {
  await browser.close()
  served?.server.close()
}

console.log(
  problems.length ? `\n${problems.length} problem(s). Screenshots: ${out}` : `\nSmoke test passed. Screenshots: ${out}`,
)
process.exit(problems.length ? 1 : 0)
