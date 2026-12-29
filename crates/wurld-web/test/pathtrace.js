// The whole of the path tracing API of wurld-web, in use. See docs/ARCHITECTURE.md,
// "Path tracing in the browser".
import init, { Session, createPathTrace } from './pkg/wurld.js'

const query = new URLSearchParams(location.search)
const device = query.get('device') ?? 'auto'
const [width, height] = (query.get('size') ?? '96x54').split('x').map(Number)
const samples = Number(query.get('samples') ?? 8)
const workers = Number(query.get('workers') ?? 0)
const place = query.get('place') ?? 'pebble-flat'
const status = document.getElementById('status')
const canvas = document.getElementById('view')
canvas.width = width
canvas.height = height
const context = canvas.getContext('2d')

/** A session with the place cooked. Workers run the same code and get the same scene. */
async function cookedSession(place) {
  await init()
  const session = new Session()
  for (const url of await (await fetch('/assets.json')).json()) session.addAsset(await (await fetch(url)).text())
  const opened = JSON.parse(session.setGraph(await (await fetch(`/library/places/${place}/place.json`)).text()))
  if (!opened.ok) throw new Error(JSON.stringify(opened.error))
  const cooked = JSON.parse(session.cookOpen(0, 24, 0, ''))
  if (!cooked.ok) throw new Error(JSON.stringify(cooked.error))
  return session
}

async function show(trace) {
  const pixels = await trace.pixels()
  context.putImageData(new ImageData(new Uint8ClampedArray(pixels), width, height), 0, 0)
  return pixels
}

async function run() {
  const session = await cookedSession(place)
  const started = performance.now()
  // With workers the frame is the CPU's: tiles are a CPU trace's.
  const trace = await createPathTrace(session, width, height, samples, '', 0, workers > 0 ? 'cpu' : device)
  const setup = performance.now() - started
  status.textContent = `${trace.device()} (${trace.adapter()})`
  let steps = 0
  let pixels
  if (workers > 0) {
    // Each worker cooks the same place, traces the tiles it is sent and posts them back;
    // this thread only gathers them.
    const pool = Array.from({ length: workers }, () => new Worker('./pathtrace-worker.js', { type: 'module' }))
    let next = 0
    await Promise.all(
      pool.map(
        (worker) =>
          new Promise((resolve, reject) => {
            const more = () => {
              if (next >= trace.tileCount()) return resolve()
              worker.postMessage({ tile: next++ })
            }
            worker.onerror = reject
            worker.onmessage = async ({ data }) => {
              if (data.error) return reject(new Error(data.error))
              if (data.tile !== undefined) {
                trace.putTile(data.tile, data.rgb)
                steps += 1
                pixels = await show(trace)
              }
              more()
            }
            worker.postMessage({ place, width, height, samples })
          }),
      ),
    )
    pool.forEach((worker) => worker.terminate())
  } else {
    while (!trace.done()) {
      await trace.step(0)
      steps += 1
      pixels = await show(trace)
      status.textContent = `${trace.device()} (${trace.adapter()}) ${Math.round(trace.progress() * 100)}%`
      // Let the page breathe: this is what keeps a main-thread host live.
      await new Promise((resolve) => setTimeout(resolve))
    }
  }
  const seconds = (performance.now() - started) / 1000
  const result = {
    device: trace.device(),
    adapter: trace.adapter(),
    steps,
    setupSeconds: setup / 1000,
    seconds,
    pathsPerSecond: (width * height * samples) / Math.max(seconds - setup / 1000, 1e-6),
    pixels: Array.from(pixels),
  }
  status.textContent = `${result.device} (${result.adapter}): ${steps} steps in ${seconds.toFixed(2)} s`
  trace.free()
  return result
}

if (typeof document !== 'undefined') {
  run().then(
    (result) => (window.result = result),
    (error) => {
      status.textContent = String(error)
      window.result = { error: String(error?.message ?? error) }
    },
  )
}
