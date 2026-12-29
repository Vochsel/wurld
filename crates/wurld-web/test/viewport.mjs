// Draws places with the realtime renderer in headless Chromium on WebGL2 (ANGLE on
// SwiftShader, so it runs without a GPU) and checks that each quality gives a picture:
// no error, not black, not blank.
//
//   node crates/wurld-web/test/viewport.mjs [--no-build] [--auto|--high] [--verbose] [--serve] [place ...]
//
// Screenshots land in test/out/viewport-<place>-<quality>.png.

import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { createServer } from 'node:http'
import { createRequire } from 'node:module'
import { dirname, extname, join, normalize, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const root = resolve(here, '../../..')
const library = join(root, 'library')
const out = join(here, 'out')
const args = process.argv.slice(2)
const places = args.filter((a) => !a.startsWith('--'))
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.json': 'application/json', '.wasm': 'application/wasm' }

if (!args.includes('--no-build')) {
  for (const [command, commandArgs] of [
    ['cargo', ['build', '--release', '--target', 'wasm32-unknown-unknown', '-p', 'wurld-web']],
    [
      'wasm-bindgen',
      ['--target', 'web', '--out-dir', join(here, 'pkg'), '--out-name', 'wurld',
        join(process.env.CARGO_TARGET_DIR ?? join(root, 'target'), 'wasm32-unknown-unknown/release/wurld_web.wasm')],
    ],
  ]) {
    console.log(`> ${command} ${commandArgs.join(' ')}`)
    const result = spawnSync(command, commandArgs, { stdio: 'inherit', cwd: root })
    if (result.status !== 0) process.exit(result.status ?? 1)
  }
}

function files(folder, keep, found = []) {
  if (!existsSync(folder)) return found
  for (const name of readdirSync(folder).sort()) {
    const path = join(folder, name)
    if (statSync(path).isDirectory()) files(path, keep, found)
    else if (keep(name)) found.push(path)
  }
  return found
}
const urls = (paths) => paths.map((file) => '/library' + file.slice(library.length).replaceAll('\\', '/'))

const server = createServer((request, response) => {
  const url = new URL(request.url, 'http://x')
  const path = normalize(decodeURIComponent(url.pathname)).replace(/^(\.\.[/\\])+/, '')
  const json = (value) => response.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(value))
  if (path === '/assets.json') return json(urls(files(join(library, 'assets'), (n) => n.endsWith('.json'))))
  if (path === '/data.json') {
    // What a place reads besides graphs: its survey and the like.
    const place = (url.searchParams.get('place') ?? '').replace(/[^a-z0-9-]/g, '')
    return json(urls(files(join(library, 'places', place), (n) => n !== 'place.json' && !n.endsWith('.md') && !n.endsWith('.js'))))
  }
  const file = path.startsWith('/library/') ? join(library, path.slice(9)) : join(here, path)
  if (!(file.startsWith(library) || file.startsWith(here)) || !existsSync(file) || statSync(file).isDirectory()) {
    return response.writeHead(404).end('not found')
  }
  response.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream' }).end(readFileSync(file))
})
await new Promise((done) => server.listen(Number(process.env.PORT ?? 0), '127.0.0.1', done))
const base = `http://127.0.0.1:${server.address().port}/`

if (args.includes('--serve')) {
  // Only serve, to open the page in a browser by hand.
  console.log(`${base}viewport.html?place=pebble-flat`)
  await new Promise(() => {})
}

let chromium
try {
  ;({ chromium } = await import('playwright'))
} catch {
  const globals = spawnSync('npm', ['root', '-g'], { encoding: 'utf8' }).stdout.trim()
  ;({ chromium } = createRequire(join(globals, 'x.js'))('playwright'))
}
const browser = await chromium.launch({
  args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'],
})
mkdirSync(out, { recursive: true })
const failures = []
for (const place of places.length ? places : ['pebble-flat']) {
  for (const quality of args.includes("--auto") ? ["auto"] : args.includes("--high") ? ["high"] : ["smooth", "auto", "high"]) {
    const page = await browser.newPage()
    const errors = []
    page.on('pageerror', (error) => errors.push(String(error)))
    page.on('console', (message) => {
      if (message.type() === 'error') errors.push(message.text())
      else if (args.includes('--verbose')) console.log(`     ${message.text()}`)
    })
    await page.goto(`${base}viewport.html?place=${place}&quality=${quality}&size=320x180&frames=4`)
    let result
    try {
      // A panic in the wasm leaves the page waiting: stop at the first error.
      const failed = new Promise((_, reject) => {
        page.on('pageerror', (error) => reject(error))
        page.on('console', (message) => message.type() === 'error' && reject(new Error(message.text())))
      })
      await Promise.race([page.waitForFunction(() => window.result, null, { timeout: 280000 }), failed])
      result = await page.evaluate(() => window.result)
    } catch (error) {
      result = { error: String(error) }
    }
    await page.screenshot({ path: join(out, `viewport-${place}-${quality}.png`) })
    await page.close()
    if (!result.error && errors.length) result.error = errors.join('; ')
    const ok = !result.error && result.backend === 'webgl2' && result.mean > 8 && result.dark < 0.9
    console.log(
      `${ok ? 'ok  ' : 'FAIL'} ${place} at ${quality}: ` +
        (result.error ?? `${result.backend}, mean ${result.mean.toFixed(1)}, ${result.stats.triangles} triangles, ` +
          `${result.stats.render_width}x${result.stats.render_height}, ${result.seconds.toFixed(1)} s for 4 frames`),
    )
    if (!ok) failures.push(`${place} ${quality}`)
  }
}
await browser.close()
server.close()
if (failures.length) {
  console.error(`${failures.length} failed: ${failures.join(', ')}`)
  process.exit(1)
}
