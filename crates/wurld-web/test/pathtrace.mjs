// Tests the progressive path tracer of wurld-web in a real browser (headless Chromium).
//
//   node crates/wurld-web/test/pathtrace.mjs            build the wasm, serve, test
//   node crates/wurld-web/test/pathtrace.mjs --no-build use test/pkg as it is
//   node crates/wurld-web/test/pathtrace.mjs --serve    only serve, to try pathtrace.html by hand
//   node crates/wurld-web/test/pathtrace.mjs --gpu      also trace through WebGPU
//
// It renders the same small frame and compares the ways of making it: on the CPU in tiles,
// on the CPU by two workers sharing the tiles (the same bytes), with `auto`, and with
// --gpu on the GPU through WebGPU (the same picture to within noise).
//
// Chromium is started with SwiftShader as its WebGPU adapter, so there is an adapter on
// machines without graphics hardware. `auto` must then choose the CPU: a software adapter
// is slower than the wasm it would replace. --gpu is not the default because SwiftShader
// needs more than 5 GB to compile the path tracer's shader (it inlines every call), and
// Chromium's GPU process is killed where that is not to be had; use it on a machine with
// a GPU, where `--gpu --hardware` leaves the adapter to the browser.
// Screenshots land in test/out/.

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
const BINDGEN = '0.2.131'
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.json': 'application/json', '.wasm': 'application/wasm' }

function run(command, commandArgs) {
  console.log(`> ${command} ${commandArgs.join(' ')}`)
  const result = spawnSync(command, commandArgs, { stdio: 'inherit', cwd: root })
  if (result.status !== 0) process.exit(result.status ?? 1)
}

if (!args.includes('--no-build')) {
  const version = spawnSync('wasm-bindgen', ['--version'], { encoding: 'utf8' })
  if (version.error || !version.stdout.includes(BINDGEN)) {
    console.error(`wasm-bindgen ${BINDGEN} is needed: cargo install wasm-bindgen-cli --version ${BINDGEN} --locked`)
    process.exit(2)
  }
  run('cargo', ['build', '--release', '--target', 'wasm32-unknown-unknown', '-p', 'wurld-web'])
  const target = process.env.CARGO_TARGET_DIR ?? join(root, 'target')
  const wasm = join(target, 'wasm32-unknown-unknown/release/wurld_web.wasm')
  run('wasm-bindgen', ['--target', 'web', '--out-dir', join(here, 'pkg'), '--out-name', 'wurld', wasm])
}

function files(folder, found = []) {
  for (const name of readdirSync(folder).sort()) {
    const path = join(folder, name)
    if (statSync(path).isDirectory()) files(path, found)
    else if (name.endsWith('.json')) found.push(path)
  }
  return found
}

const server = createServer((request, response) => {
  const path = normalize(decodeURIComponent(new URL(request.url, 'http://x').pathname)).replace(/^(\.\.[/\\])+/, '')
  if (path === '/assets.json') {
    // Every asset of the library, for the session to hold.
    const urls = files(join(library, 'assets')).map((file) => '/library' + file.slice(library.length).replaceAll('\\', '/'))
    response.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(urls))
    return
  }
  const file = path.startsWith('/library/') ? join(library, path.slice(9)) : join(here, path === '/' ? 'pathtrace.html' : path)
  if (!(file.startsWith(library) || file.startsWith(here)) || !existsSync(file) || statSync(file).isDirectory()) {
    response.writeHead(404).end('not found')
    return
  }
  response.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream' })
  response.end(readFileSync(file))
})
await new Promise((done) => server.listen(args.includes('--serve') ? 8377 : 0, '127.0.0.1', done))
const base = `http://127.0.0.1:${server.address().port}/`
if (args.includes('--serve')) {
  console.log(`${base}pathtrace.html?device=auto&size=320x180&samples=16`)
  await new Promise(() => {})
}

// Playwright is expected to be installed already, here or globally.
let chromium
try {
  ;({ chromium } = await import('playwright'))
} catch {
  const globals = spawnSync('npm', ['root', '-g'], { encoding: 'utf8' }).stdout.trim()
  ;({ chromium } = createRequire(join(globals, 'x.js'))('playwright'))
}
const flags = ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--ignore-gpu-blocklist']
if (!args.includes('--hardware')) flags.push('--use-webgpu-adapter=swiftshader')
const browser = await chromium.launch({ args: flags })
mkdirSync(out, { recursive: true })
const failures = []
const check = (ok, message) => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${message}`)
  if (!ok) failures.push(message)
}

async function trace(name, query) {
  const page = await browser.newPage()
  const errors = []
  page.on('pageerror', (error) => errors.push(String(error)))
  page.on('console', (message) => message.type() === 'error' && errors.push(message.text()))
  await page.goto(`${base}pathtrace.html?${query}`)
  await page.waitForFunction(() => window.result, null, { timeout: 240000 })
  const result = await page.evaluate(() => window.result)
  await page.screenshot({ path: join(out, `${name}.png`) })
  await page.close()
  if (!result.error && errors.length) result.error = errors.join('; ')
  if (!result.error) {
    console.log(
      `     ${name}: ${result.device} (${result.adapter}), ${result.steps} steps, setup ${result.setupSeconds.toFixed(2)} s, ` +
        `${result.seconds.toFixed(2)} s in all, ${Math.round(result.pathsPerSecond)} paths/s`,
    )
  }
  return result
}

/** Mean difference of two RGBA8 pictures, in 8-bit steps. */
function apart(a, b) {
  let sum = 0
  for (let i = 0; i < a.length; i++) sum += Math.abs(a[i] - b[i])
  return sum / a.length
}

const frame = 'size=96x54&samples=8'
const cpu = await trace('cpu', `device=cpu&${frame}`)
check(!cpu.error && cpu.device === 'cpu', `the CPU traces in tiles${cpu.error ? `: ${cpu.error}` : ''}`)
if (!cpu.error) {
  check(cpu.steps === 6, `a 96x54 frame is 6 tiles (${cpu.steps} steps)`)
  const lit = cpu.pixels.filter((v, i) => i % 4 === 3 && v === 255).length
  check(lit === 96 * 54, 'every pixel was traced')
  const shared = await trace('cpu-workers', `device=cpu&workers=2&${frame}`)
  check(!shared.error, `two workers share the tiles${shared.error ? `: ${shared.error}` : ''}`)
  if (!shared.error) check(apart(cpu.pixels, shared.pixels) === 0, 'and make the same bytes')

  const auto = await trace('auto', `device=auto&${frame}`)
  check(!auto.error, `auto renders${auto.error ? `: ${auto.error}` : ''}`)
  if (!auto.error && !args.includes('--hardware')) check(auto.device === 'cpu', 'auto does not take a software adapter')

  if (args.includes('--gpu')) {
    const gpu = await trace('gpu', `device=gpu&${frame}`)
    check(!gpu.error && gpu.device === 'gpu', `WebGPU traces${gpu.error ? `: ${gpu.error}` : ` on ${gpu.adapter}`}`)
    if (!gpu.error) {
      const difference = apart(cpu.pixels, gpu.pixels)
      check(difference < 4, `the GPU's picture is the CPU's (${difference.toFixed(2)} of 255 apart)`)
    }
  } else {
    console.log('skip WebGPU (pass --gpu)')
  }
}
await browser.close()
server.close()
if (failures.length) {
  console.error(`${failures.length} failed`)
  process.exit(1)
}
console.log('path tracing in the browser: all passed')
