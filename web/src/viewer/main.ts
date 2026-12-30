// The WURLD viewer: a place full screen, to look round, walk in and fly over.
//
// It is the old Three.js viewer's interaction (legacy/src/viewer) on the new
// engine: the place is a library graph cooked in wasm and drawn by wurld-gpu;
// everything here is the camera, the controls and the page. The parity table
// is in docs/ARCHITECTURE.md, "The viewer".

import './viewer.css'
import { Engine } from '../engine/client'
import type { Camera, CookResult, GraphDoc, LibraryEntry, LibraryIndex, ParamDef, SceneInfo, SubjectBounds } from '../engine/types'
import { Grid, Ground, type V3 } from './ground'
import { makeMap, type Pin } from './map'
import { Nav, clamp, poseOf, type Pose } from './nav'
import { listen, type SoundField } from './sound'
import { build, change, el, hud, icon } from './ui'

const q = new URLSearchParams(location.search)
const motion = matchMedia('(prefers-reduced-motion: reduce)')
const reduced = () => motion.matches
const still = q.has('still')
const page = window as unknown as { ready?: boolean; loadError?: string; wurldViewer?: unknown }

// ---------------------------------------------------------------- loading

const veil = el('veil')
const say = el('say')
const meter = el('meter')
let shown = 0
function progress(fraction: number, text: string) {
  shown = Math.max(shown, fraction)
  meter.style.setProperty('--pct', `${Math.round(100 * shown)}%`)
  meter.setAttribute('aria-valuenow', String(Math.round(100 * shown)))
  say.textContent = text
}
function fail(error: unknown) {
  const message = String((error as Error)?.message ?? error)
  console.error(error)
  page.loadError = message
  veil.classList.remove('gone')
  veil.classList.add('failed')
  say.innerHTML = ''
  say.append(message + ' ')
  const retry = document.createElement('button')
  retry.textContent = 'Try again'
  retry.onclick = () => location.reload()
  say.append(retry)
}

/** Whether this browser can draw at all: WebGPU, or WebGL 2. */
function canDraw() {
  if (q.has('nogl')) return false
  if ('gpu' in navigator && !q.has('webgl')) return true
  try {
    return !!document.createElement('canvas').getContext('webgl2')
  } catch {
    return false
  }
}

// ------------------------------------------------------------------ names

const WEATHER: Record<string, string> = {
  clear: 'Clear',
  coastal: 'Scattered cloud',
  mist: 'Morning mist',
  overcast: 'Overcast',
  rain: 'Rain',
  golden_hour: 'Golden hour',
  night: 'Night',
}
const BEARINGS = ['N', 'NNE', 'NE', 'ENE', 'E', 'ESE', 'SE', 'SSE', 'S', 'SSW', 'SW', 'WSW', 'W', 'WNW', 'NW', 'NNW']
const title = (key: string) => {
  const words = key.replace(/[-_]+/g, ' ').trim()
  return words.charAt(0).toUpperCase() + words.slice(1)
}
function clockLabel(minutes: number) {
  const hour = Math.floor(minutes / 60) % 24
  return (hour % 12 || 12) + ':' + String(minutes % 60).padStart(2, '0') + (hour < 12 ? ' am' : ' pm')
}
const elapsed = (s: number) => Math.floor(s / 60) + ':' + String(Math.floor(s % 60)).padStart(2, '0')
function region(entry: LibraryEntry) {
  if (entry.tags.includes('generated')) return 'Generated landscape'
  if (entry.tags.includes('survey')) return entry.category === 'city' ? 'Surveyed street' : 'Surveyed landscape'
  return title(entry.category || 'place')
}

// ------------------------------------------------------------------ types

interface Flight {
  name: string
  duration: number
  frame: (seconds: number) => Pose
  /** Where it runs, for the map. */
  line: [number, number][]
}

interface View {
  key: string
  name: string
  pose: Pose
  flight?: Flight
  /** The subject this view stays with. */
  follow?: string
}

type Quality = 'smooth' | 'auto' | 'high'

/** Pull just the wire from the viewer's copy. The actor node still needs
 * the place's graph, parameters and cached terrain to pose each frame. */
function splitActors(doc: GraphDoc) {
  const roots = Object.values(doc.nodes).filter((node) => node.type === 'scene_output')
  // A composite scene may transform or repeat its inputs. Keep it intact.
  const inputs = roots.length === 1 ? roots[0].inputs : undefined
  if (!inputs || typeof inputs.actors !== 'string' || !doc.nodes[inputs.actors]) return ''
  const node = inputs.actors
  delete inputs.actors
  // This viewer continuously bends the original plants on the GPU. Avoid
  // baking the same wind into frame zero as well. Only bypass final passes
  // driven by the three place channels that setWindFromPlace reads. Keep
  // local rigs, custom wind and any downstream processing intact.
  const restPose = (key: string) => {
    const pass = doc.nodes[key]
    const source = pass?.inputs?.geometry
    if (pass?.type !== 'wind' || typeof source !== 'string') return key
    const p = pass.params
    if (p?.speed !== '=ch("../wind")' || p.direction !== '=ch("../wind_direction")' || p.gustiness !== '=ch("../gustiness")') return key
    return source
  }
  if (Array.isArray(inputs.geometry)) inputs.geometry = inputs.geometry.map(restPose)
  else if (typeof inputs.geometry === 'string') inputs.geometry = restPose(inputs.geometry)
  return node
}

// ------------------------------------------------------------------- start

async function start() {
  if (!canDraw()) {
    veil.classList.add('failed')
    say.textContent =
      'This browser cannot draw WURLD. It needs WebGPU or WebGL 2: use a current Chrome, Edge, Firefox or Safari, and check that hardware acceleration is on.'
    page.loadError = 'no WebGPU or WebGL 2'
    return
  }
  const canvas = el<HTMLCanvasElement>('stage')
  const coarse = matchMedia('(pointer: coarse)').matches
  let quality = (['smooth', 'auto', 'high'].includes(q.get('quality') ?? '') ? q.get('quality') : coarse ? 'smooth' : 'auto') as Quality
  const fixedRatio = q.has('ratio') ? clamp(Number(q.get('ratio')) || 1, 0.33, 3) : null
  const fstop = q.has('fstop') ? Math.max(0, Number(q.get('fstop')) || 0) : undefined

  // Resolution: a fraction of the device's pixels, lowered when frames are slow.
  const STEPS = [0.33, 0.45, 0.55, 0.7, 0.85, 1, 1.25, 1.5, 2]
  const ceiling = () => (fixedRatio ?? (quality === 'smooth' ? Math.min(1, devicePixelRatio) : quality === 'high' ? Math.min(2, devicePixelRatio) : Math.min(1.5, devicePixelRatio)))
  let ratio = fixedRatio ?? (quality === 'smooth' ? Math.min(0.85, ceiling()) : ceiling())
  const size = (): [number, number] => [Math.max(2, Math.round(innerWidth * ratio)), Math.max(2, Math.round(innerHeight * ratio))]
  ;[canvas.width, canvas.height] = size()

  progress(0.04, 'Starting the engine')
  const engine = await Engine.start(canvas, { webgl: q.has('webgl'), inline: q.has('inline') })
  let scaled = false
  const resize = () => {
    // Where the renderer has its own scale the canvas keeps its size and only
    // the picture inside it changes; otherwise the canvas itself is resized.
    if (engine.info.renderScale) {
      const top = ceiling()
      if (!scaled || canvasFor !== `${innerWidth}x${innerHeight}x${top}`) {
        engine.resize(Math.round(innerWidth * top), Math.round(innerHeight * top))
        canvasFor = `${innerWidth}x${innerHeight}x${top}`
        scaled = true
      }
      void engine.setRenderScale(ratio / top)
    } else engine.resize(...size())
  }
  let canvasFor = ''

  progress(0.1, 'Reading the library')
  const index: LibraryIndex = await fetch('library/index.json').then((r) => (r.ok ? r.json() : Promise.reject(new Error(`The library is missing (library/index.json: ${r.status}).`))))
  const wanted = q.get('world') ?? 'fernwater'
  const entry = index.places.find((p) => p.id === wanted) ?? index.places.find((p) => p.id === 'fernwater') ?? index.places[0]
  if (!entry) throw new Error('The library holds no places.')
  if (entry.id !== wanted && q.has('world')) change('world', entry.id)
  document.title = `${entry.name} · WURLD`

  const text = (path: string) => fetch(`library/${path}`).then((r) => (r.ok ? r.text() : Promise.reject(new Error(`library/${path}: ${r.status}`))))
  let fetched = 0
  const assets = await Promise.all(
    index.assets.map(async (a) => {
      const body = await text(a.path)
      progress(0.1 + 0.12 * (++fetched / index.assets.length), 'Reading the library')
      return body
    }),
  )
  const placeText = await text(entry.path)
  const doc = JSON.parse(placeText) as GraphDoc
  const added = await engine.addAssets(assets)
  added.forEach((result, i) => !result.ok && console.warn(`${index.assets[i].path}: ${result.message}`))

  // Surveys, characters and motions the place names, and anything in its folder.
  const folder = entry.path.slice(0, entry.path.lastIndexOf('/'))
  const data = index.data.filter((file) => {
    const dir = file.path.slice(0, file.path.lastIndexOf('/'))
    return file.path.startsWith(folder + '/') || placeText.includes(dir)
  })
  const total = data.reduce((sum, file) => sum + file.bytes, 0)
  let got = 0
  await Promise.all(
    data.map(async (file) => {
      const response = await fetch(`library/${file.path}`)
      if (!response.ok) throw new Error(`library/${file.path}: ${response.status}`)
      await engine.addData(file.path, await response.arrayBuffer())
      got += file.bytes
      progress(0.22 + 0.1 * (got / Math.max(1, total)), `Fetching ${entry.name} · ${(got / 1048576).toFixed(1)} MB`)
    }),
  )

  // ------------------------------------------------------- place and state

  const params = new Map<string, ParamDef>((doc.params ?? []).map((p) => [p.name, p]))
  const has = (name: string) => params.has(name)
  // The node that sets the sky holds the place's latitude and its date.
  const skyNode = Object.entries(doc.nodes).find(([, node]) => node.type === 'scene_environment' || node.type === 'scene_sun')
  const sky = (skyNode?.[1].params ?? {}) as Record<string, unknown>
  const number = (value: unknown, otherwise: number) => (typeof value === 'number' ? value : otherwise)
  const pad = (n: number) => String(n).padStart(2, '0')
  const homeDay = `2026-${pad(number(sky.month, 6))}-${pad(number(sky.day, 21))}`
  const earth = entry.tags.includes('survey') && typeof sky.latitude === 'number' && typeof sky.longitude === 'number'
  const at = Number(q.get('at'))
  const state = {
    hour: has('hour') ? clamp(q.has('hour') ? Number(q.get('hour')) || 0 : Number(params.get('hour')!.default), 0, 24) : 12,
    day: /^\d{4}-\d\d-\d\d$/.test(q.get('day') ?? '') ? q.get('day')! : homeDay,
    weather: has('weather') && (params.get('weather')!.choices ?? []).includes(q.get('weather') ?? '') ? q.get('weather')! : String(params.get('weather')?.default ?? 'clear'),
    seed: has('seed') ? (q.has('seed') ? Number(q.get('seed')) | 0 : Number(params.get('seed')!.default)) : null,
    time: Number.isFinite(at) ? Math.max(0, at) : 0,
  }

  async function applySettings() {
    if (has('hour')) await engine.setOverride('hour', state.hour)
    if (has('weather')) await engine.setOverride('weather', state.weather)
    if (state.seed != null) await engine.setOverride('seed', state.seed)
    if (has('people') && q.has('people')) {
      const def = params.get('people')!
      const value = q.get('people')!
      await engine.setOverride('people', def.type === 'bool' ? value !== '0' : def.type === 'string' || def.type === 'enum' ? value : Number(value))
    }
    if (has('tree_lod')) {
      // Smooth draws coarser trees; high and auto the place's own.
      const def = params.get('tree_lod')!
      const base = Number(def.default)
      await engine.setOverride('tree_lod', quality === 'smooth' ? Math.min(def.max ?? 3, base + 1) : base)
    }
    if (skyNode && state.day !== homeDay) {
      const [, month, day] = state.day.split('-').map(Number)
      await engine.setParam(skyNode[0], 'month', month)
      await engine.setParam(skyNode[0], 'day', day)
    }
  }

  const moving = !still && !q.has('frozen') && !reduced()
  const actors = moving ? splitActors(doc) : ''
  const actionStart = state.time
  let environmentTime = state.time
  const opened = await engine.open(actors ? JSON.stringify(doc) : placeText, actors)
  if (!opened.ok) throw new Error(opened.error?.text ?? 'The place could not be opened.')
  await applySettings()

  // Keep the landscape's frame fixed in a split scene. A still or frozen
  // view cooks the complete graph at the requested instant, even mid-frame.
  let frame = actors ? 0 : state.time * 24
  // The cook is one call with no news until it ends: the bar creeps towards
  // how long this place took last time.
  const cookKey = `wurld.viewer.cook.${entry.id}.${quality === 'smooth' ? 's' : 'a'}`
  const expect = Number(localStorage.getItem(cookKey)) || 25
  const began = performance.now()
  const creep = setInterval(() => {
    const seconds = (performance.now() - began) / 1000
    progress(0.34 + 0.5 * (1 - Math.exp(-seconds / expect)), `Growing ${entry.name} · ${Math.round(seconds)} s`)
  }, 250)
  let cookResult: CookResult | null
  try {
    cookResult = await engine.cook(frame, 24, 0)
  } finally {
    clearInterval(creep)
  }
  if (!cookResult?.ok) throw new Error(cookResult ? cookResult.error.text : 'The place did not cook.')
  if (!cookResult.scene) throw new Error(`${entry.name} did not cook to a scene.`)
  const cookSeconds = (performance.now() - began) / 1000
  try {
    localStorage.setItem(cookKey, cookSeconds.toFixed(1))
  } catch {
    // Private windows may refuse storage; the estimate is only a nicety.
  }
  let scene: SceneInfo = cookResult.scene

  // ------------------------------------------------------- ground and views

  progress(0.86, 'Surveying the ground')
  let ground: Ground | null = null
  let views: View[] = []
  let flights: Flight[] = []
  let subjects: SubjectBounds[] = []
  let map: ReturnType<typeof makeMap> | null = null
  let waterPoints: Float32Array | null = null
  const aspectWiden = () => 1 + clamp((1.17 - innerWidth / innerHeight) * 0.64, 0, 0.38)

  async function survey() {
    const [routes, found] = await Promise.all([engine.routes(0.1), engine.subjects()])
    subjects = found
    flights = routes.map((route) => {
      const count = route.poses.length / 7
      const at = (i: number, k: number) => route.poses[7 * Math.min(count - 1, Math.max(0, i)) + k]
      const line: [number, number][] = []
      for (let i = 0; i < count; i += 5) line.push([at(i, 0), at(i, 2)])
      return {
        name: route.name,
        duration: Math.max(0.1, route.duration),
        line,
        frame(seconds: number) {
          const s = clamp(seconds, 0, route.duration) / route.step
          const i = Math.floor(s)
          const f = s - i
          const lerp = (k: number) => at(i, k) + (at(i + 1, k) - at(i, k)) * f
          return { eye: [lerp(0), lerp(1), lerp(2)], focus: [lerp(3), lerp(4), lerp(5)], fov: lerp(6) }
        },
      }
    })
    // A scene nobody gave a camera has a stock one called `main`; beside
    // authored views it is not a view of anything.
    const stock = (c: Camera) => c.name === 'main' && Math.hypot(c.position[0], c.position[1] - 1.7, c.position[2] - 10) < 1e-3 && Math.hypot(c.target[0], c.target[1] - 1, c.target[2]) < 1e-3
    const authored = scene.cameras.filter((c) => !stock(c))
    const cameras = authored.length ? authored : scene.cameras.length ? scene.cameras : [scene.framing]
    // The view called `main` is home, wherever the place lists it.
    const main = Math.max(0, cameras.findIndex((c) => c.name === 'main'))
    const ordered = [cameras[main], ...cameras.filter((_, i) => i !== main)]
    views = ordered.map((camera, i) => {
      const key = camera.name || (i ? `view-${i}` : 'main')
      return { key: i ? key : 'overview', name: i ? title(key) : entry.name, pose: poseOf(camera), flight: flights.find((f) => f.name === key) }
    })
    for (const subject of subjects) {
      const centre: V3 = [0.5 * (subject.min[0] + subject.max[0]), 0.5 * (subject.min[1] + subject.max[1]), 0.5 * (subject.min[2] + subject.max[2])]
      const reach = Math.max(2.5, 2.2 * Math.hypot(subject.max[0] - subject.min[0], subject.max[1] - subject.min[1], subject.max[2] - subject.min[2]))
      views.push({
        key: `follow-${subject.name}`,
        name: `Follow ${title(subject.name).toLowerCase()}`,
        pose: { eye: [centre[0] + 0.7 * reach, centre[1] + 0.35 * reach, centre[2] + 0.7 * reach], focus: centre, fov: 40 },
        follow: subject.name,
      })
    }
    // A place with no routes still has something to play: a slow turn round home.
    if (!flights.length) {
      const home = views[0].pose
      const offset: V3 = [home.eye[0] - home.focus[0], home.eye[1] - home.focus[1], home.eye[2] - home.focus[2]]
      const radius = Math.hypot(offset[0], offset[2])
      const from = Math.atan2(offset[0], offset[2])
      const line: [number, number][] = []
      for (let i = 0; i <= 48; i++) line.push([home.focus[0] + radius * Math.sin(from + (i / 48) * 2 * Math.PI), home.focus[2] + radius * Math.cos(from + (i / 48) * 2 * Math.PI)])
      flights = [
        {
          name: 'Look around',
          duration: 60,
          line,
          frame: (seconds) => {
            const a = from + (seconds / 60) * 2 * Math.PI
            return { ...home, eye: [home.focus[0] + radius * Math.sin(a), home.eye[1], home.focus[2] + radius * Math.cos(a)] }
          },
        },
      ]
    }

    // The ground: all of it coarsely, and the part the views and routes cover finely.
    const whole = new Grid(await engine.groundMap(256))
    let [x0, z0, x1, z1] = [Infinity, Infinity, -Infinity, -Infinity]
    const reachTo = (x: number, z: number) => {
      x0 = Math.min(x0, x)
      z0 = Math.min(z0, z)
      x1 = Math.max(x1, x)
      z1 = Math.max(z1, z)
    }
    for (const view of views) {
      reachTo(view.pose.eye[0], view.pose.eye[2])
      reachTo(view.pose.focus[0], view.pose.focus[2])
    }
    for (const flight of flights) for (const [x, z] of flight.line) reachTo(x, z)
    const span = Math.max(80, 1.3 * Math.max(x1 - x0, z1 - z0))
    let near: Grid | null = null
    if (span < 0.7 * Math.max(whole.sizeX, whole.sizeZ)) {
      const cx = clamp(0.5 * (x0 + x1), whole.minX + 0.5 * span, Math.max(whole.minX + 0.5 * span, whole.minX + whole.sizeX - 0.5 * span))
      const cz = clamp(0.5 * (z0 + z1), whole.minZ + 0.5 * span, Math.max(whole.minZ + 0.5 * span, whole.minZ + whole.sizeZ - 0.5 * span))
      near = new Grid(await engine.groundMap(640, [cx - 0.5 * span, cz - 0.5 * span, span, span]))
    }
    ground = new Ground(whole, near)
    waterPoints = null
  }
  await survey()

  // -------------------------------------------------------------- interface

  const ui = el('ui')
  const link = (place: LibraryEntry, seed?: number) => {
    const url = new URL(location.href)
    for (const key of ['seed', 'hour', 'day', 'weather', 'view', 'world', 'globe', 'fly', 'at']) url.searchParams.delete(key)
    url.searchParams.set('world', place.id)
    if (seed != null) url.searchParams.set('seed', String(seed))
    return url.pathname + url.search
  }
  build(ui, {
    name: entry.name,
    places: index.places.map((p) => ({ id: p.id, name: p.name, region: region(p), href: link(p), current: p.id === entry.id })),
    shuffle: state.seed != null ? link(entry, Math.floor(Math.random() * 2147483647)) : null,
    explore: ['teven', 'fernwater', 'warrenview'].includes(entry.id) ? `explore/index.html?world=${entry.id}` : null,
    studio: `studio.html?open=${encodeURIComponent(entry.id)}`,
    weathers: (params.get('weather')?.choices ?? []).map((key) => [key, WEATHER[key] ?? title(key)]),
    hasClock: has('hour'),
    hasWalk: true,
    hasGlobe: earth,
    credit: /openstreetmap/i.test(entry.licence + entry.source) || /ODbL/.test(entry.licence) ? '© OpenStreetMap contributors · ' : '',
  })
  if (still) ui.hidden = true

  let current: View = views[0]
  let tour: { origin: View; duration: number; segments: { view: View | null; flight: Flight; start: number; end: number }[]; segment: number; time: number; paused: boolean; taken: boolean } | null = null
  let following: { name: string; centre: V3 } | null = null
  let globe: import('./globe').Globe | null = null
  let globeLoading = false
  const busy = () => globeLoading || !!globe?.phase

  const nav = new Nav(canvas, { ground: () => ground, manual, blocked: busy, still: reduced, fstop })
  const pageHud = hud(ui, canvas, {
    onPanel: (name) => name === 'atlas' && map?.layout(),
    onTap: tap,
    onDouble: (at) => {
      if (busy() || tour) return
      const hit = pickAt(at)
      if (!hit) return
      manual()
      nav.travel(hit.point)
    },
  })
  const { panel, focus, notify } = pageHud
  const sound = listen(el('sound'), notify)

  function ray(at: [number, number]): V3 {
    const box = canvas.getBoundingClientRect()
    const x = (2 * (at[0] - box.x)) / box.width - 1
    const y = 1 - (2 * (at[1] - box.y)) / box.height
    const forward = unit([nav.focus[0] - nav.eye[0], nav.focus[1] - nav.eye[1], nav.focus[2] - nav.eye[2]])
    const right = unit([-forward[2], 0, forward[0]])
    const up: V3 = [right[1] * forward[2] - right[2] * forward[1], right[2] * forward[0] - right[0] * forward[2], right[0] * forward[1] - right[1] * forward[0]]
    const t = Math.tan((nav.fov * Math.PI) / 360)
    const a = (t * box.width) / box.height
    return unit([forward[0] + right[0] * x * a + up[0] * y * t, forward[1] + right[1] * x * a + up[1] * y * t, forward[2] + right[2] * x * a + up[2] * y * t])
  }
  const pickAt = (at: [number, number]) => ground?.pick(nav.eye, ray(at)) ?? null
  /** Where a point is for the ears: metres away, and left (-1) to right (1). */
  function locate(point: V3) {
    const d: V3 = [point[0] - nav.eye[0], point[1] - nav.eye[1], point[2] - nav.eye[2]]
    const range = Math.hypot(...d)
    const forward = unit([nav.focus[0] - nav.eye[0], 0, nav.focus[2] - nav.eye[2]])
    return { range, pan: clamp((-forward[2] * d[0] + forward[0] * d[2]) / Math.max(1, range), -1, 1) * 0.83 }
  }
  const taps: { point: V3; water: boolean }[] = []
  function tap(at: [number, number]) {
    if (busy() || tour) return
    const hit = pickAt(at)
    if (hit) taps.push(hit)
    if (!hit?.water) return
    const { range, pan } = locate(hit.point)
    if (range > 160) return
    sound.scene?.splash(range, pan, hit.point[0] * 7.7 + hit.point[2] * 4.6 + state.time)
    if (engine.info.ripple) void engine.addRipple(hit.point[0], hit.point[2], 1)
    else {
      // Until the renderer draws ripples, a ring on the page marks the touch.
      const ring = document.createElement('i')
      ring.className = 'ripple'
      ring.style.left = at[0] + 'px'
      ring.style.top = at[1] + 'px'
      ring.style.setProperty('--tilt', String(clamp((nav.eye[1] - hit.point[1]) / Math.max(1, range), 0.12, 1)))
      ui.append(ring)
      setTimeout(() => ring.remove(), 1400)
    }
  }

  // ---------------------------------------------------------------- views

  function fillViews() {
    const list = el('views')
    list.innerHTML = views
      .map((v, i) => `<button class="option place" data-view="${v.key}"><span>${i < 10 ? `<kbd>${i}</kbd>` : ''}${v.name.replace(/[&<>]/g, '')}</span>${icon('check')}</button>`)
      .join('')
    list.querySelectorAll<HTMLElement>('[data-view]').forEach((b) => (b.onclick = () => go(views.find((v) => v.key === b.dataset.view))))
    const grid = ground!.near ?? ground!.whole
    const pins: Pin[] = views
      .filter((v) => !v.follow)
      .map((v) => ({ key: v.key, label: String(views.indexOf(v)), name: v.name, x: v.pose.focus[0], z: v.pose.focus[2] }))
      .filter((pin) => grid.contains(pin.x, pin.z))
    map = makeMap(grid, pins, flights.filter((f) => f.name !== 'Look around').map((f) => f.line), {
      pin: (key) => go(views.find((v) => v.key === key)),
      point: (x, z) => {
        if (busy()) return
        manual()
        nav.travel([x, ground!.floor(x, z), z])
        if (matchMedia('(max-width: 600px)').matches) panel(null)
      },
    })
    map.select(current.key)
  }

  function details(view: View) {
    current = view
    const home = view === views[0]
    el('region').textContent = home ? region(entry) : entry.name
    ui.querySelector('h1')!.textContent = view.name
    el('facts').textContent = home && state.seed != null ? 'Seed ' + state.seed : ''
    ui.querySelector('#fly span')!.textContent = view.flight ? 'Fly ' + title(view.flight.name).toLowerCase() : flights.length > 1 ? 'Fly all' : flights[0]?.name === 'Look around' ? 'Look around' : 'Fly through'
    el('fly').hidden = !flights.length
    for (const b of ui.querySelectorAll<HTMLElement>('[data-view]')) b.setAttribute('aria-pressed', String(b.dataset.view === view.key))
    map?.select(view.key)
  }
  // Narrow screens see a little more either side.
  const setPose = (pose: Pose, cut = false) => nav.set({ ...pose, fov: Math.min(100, pose.fov * aspectWiden()) }, cut)

  function stop() {
    if (tour) change('fly', null)
    tour = null
    el('transport').hidden = true
    el('place').hidden = false
  }
  function walking(on: boolean) {
    nav.walk(on)
    const button = el('walk')
    button?.setAttribute('aria-pressed', String(on))
    if (button) button.title = on ? 'Fly above the ground (T)' : 'Walk on the ground (T)'
    button?.setAttribute('aria-label', button.title)
  }
  /** Someone took the camera: a flight waits where it was, a view is no longer the view. */
  function manual() {
    if (tour && !tour.paused) {
      tour.paused = true
      tour.taken = true
      playback()
    } else if (tour) tour.taken = true
    following = null
    if (pageHud.menu && pageHud.menu !== 'atlas') panel(null)
    el('reset').hidden = false
  }
  function go(view: View | undefined, animate = true) {
    if (!view || busy()) return
    panel(null)
    stop()
    // A short, non-looping action may already have finished at the overview.
    if (actors && !reduced()) state.time = actionStart
    if (nav.walking) {
      nav.walking = false
      walking(false)
    }
    details(view)
    following = null
    if (view.follow) {
      const subject = subjects.find((s) => s.name === view.follow)
      if (subject) {
        const centre: V3 = [0.5 * (subject.min[0] + subject.max[0]), 0.5 * (subject.min[1] + subject.max[1]), 0.5 * (subject.min[2] + subject.max[2])]
        const offset: V3 = [view.pose.eye[0] - view.pose.focus[0], view.pose.eye[1] - view.pose.focus[1], view.pose.eye[2] - view.pose.focus[2]]
        view.pose = { ...view.pose, eye: [centre[0] + offset[0], centre[1] + offset[1], centre[2] + offset[2]], focus: centre }
        following = { name: subject.name, centre }
      }
    }
    setPose(view.pose, !animate)
    el('reset').hidden = true
    change('view', view === views[0] ? null : view.key)
    if (animate) focus()
  }

  // -------------------------------------------------------------- flights

  function playback() {
    if (!tour) return
    const active = !tour.paused
    const label = active ? 'Pause' : tour.time >= tour.duration ? 'Replay' : 'Resume'
    const button = el('toggle')
    button.innerHTML = icon(active ? 'pause' : label === 'Replay' ? 'reset' : 'play')
    button.setAttribute('aria-label', label)
    button.title = label
  }
  function seek(seconds: number, glide = false) {
    if (!tour) return
    const t = (tour.time = clamp(seconds, 0, tour.duration))
    let i = tour.segments.findIndex(({ end }) => t < end)
    if (i < 0) i = tour.segments.length - 1
    const segment = tour.segments[i]
    const cut = tour.segment !== i
    if (cut) {
      tour.segment = i
      if (segment.view) details(segment.view)
      el('playing').textContent = segment.view && segment.view !== views[0] ? segment.view.name : title(segment.flight.name)
      el('skip').hidden = tour.segments.length < 2
    }
    setPose(segment.flight.frame(t - segment.start), !glide)
    const pct = t / tour.duration
    const slider = el<HTMLInputElement>('seek')
    slider.value = String(Math.round(pct * 1000))
    slider.style.setProperty('--pct', 100 * pct + '%')
    const label = elapsed(t) + ' / ' + elapsed(tour.duration)
    if (label !== el('counter').textContent) {
      el('counter').textContent = label
      slider.setAttribute('aria-valuetext', label)
    }
    if (t >= tour.duration) {
      tour.paused = true
      playback()
    }
  }
  function play() {
    if (busy() || !flights.length) return
    panel(null)
    if (!tour) {
      if (nav.walking) walking(false)
      const list = current.flight ? [current.flight] : flights
      let duration = 0
      const segments = list.map((flight) => {
        const start = duration
        duration += flight.duration
        return { view: views.find((v) => v.flight === flight) ?? null, flight, start, end: duration }
      })
      tour = { origin: current, duration, segments, segment: -1, time: 0, paused: false, taken: false }
      following = null
      change('fly', '1')
      el('transport').hidden = false
      el('place').hidden = true
      el('reset').hidden = true
      seek(0)
    } else if (tour.time >= tour.duration) {
      tour.segment = -1
      tour.taken = false
      seek(0)
      tour.paused = false
    } else if (tour.taken) rejoin()
    else tour.paused = !tour.paused
    playback()
    focus()
  }
  /** Back onto the flight where it was left. */
  function rejoin() {
    if (!tour) return
    tour.taken = false
    tour.paused = false
    seek(tour.time, true)
    playback()
  }
  el('fly').onclick = el('toggle').onclick = play
  el<HTMLInputElement>('seek').oninput = (e) => {
    if (!tour) return
    // The fraction first, so the last tick is exactly the end.
    tour.taken = false
    seek(tour.duration * (Number((e.target as HTMLInputElement).value) / 1000))
    playback()
  }
  el('skip').onclick = () => {
    if (!tour) return
    const segment = tour.segments[tour.segment]
    tour.taken = false
    seek(segment.end >= tour.duration ? 0 : segment.end)
    focus()
  }
  el('end').onclick = () => go(tour?.origin ?? current)
  el('reset').onclick = () => (tour ? rejoin() : go(current))
  if (el('walk')) el('walk').onclick = () => {
    if (busy()) return
    if (tour) stop()
    manual()
    walking(!nav.walking)
    focus()
  }

  // -------------------------------------------------- clock, date, weather

  const clockButton = el('clock')
  const slider = el<HTMLInputElement>('hour')
  const output = ui.querySelector<HTMLOutputElement>('#day output')!
  const calendar = el<HTMLInputElement>('calendar')
  const weather = el<HTMLSelectElement>('weather')
  let pending = false
  let cooking = false
  function labelClock() {
    const minutes = Math.round(state.hour * 60) % 1440
    output.value = clockButton.querySelector('time')!.textContent = clockLabel(minutes)
    slider.setAttribute('aria-valuetext', clockLabel(minutes))
    slider.style.setProperty('--pct', (100 * Number(slider.value)) / 1439 + '%')
    const sun = scene.sun as { azimuth?: number; elevation?: number } | null
    if (sun && typeof sun.elevation === 'number' && typeof sun.azimuth === 'number') {
      const up = Math.round(sun.elevation)
      el('sunline').textContent = up > 0 ? `Sun ${up}° up · ${BEARINGS[Math.round((((sun.azimuth % 360) + 360) % 360) / 22.5) % 16]}` : 'Sun below the horizon'
      clockButton.querySelector('svg')!.outerHTML = icon(up > 0 && state.weather !== 'night' ? 'sun' : 'moon')
    }
    el('skyline').textContent = WEATHER[state.weather] ?? title(state.weather)
  }
  slider.value = String(Math.round(state.hour * 60) % 1440)
  calendar.value = state.day
  weather.value = state.weather
  weather.closest('label')!.hidden = !has('weather')
  calendar.closest('label')!.hidden = !skyNode
  const setHour = (hour: number) => {
    state.hour = hour
    slider.value = String(Math.round(hour * 60) % 1440)
    change('hour', has('hour') && Math.abs(hour - Number(params.get('hour')!.default)) > 1e-4 ? Number(hour.toFixed(4)) : null)
    labelClock()
    pending = true
  }
  slider.oninput = () => setHour(Number(slider.value) / 60)
  ui.querySelectorAll<HTMLElement>('#times button').forEach((b, i) => (b.onclick = () => setHour([7.5, 12.5, 17.75][i])))
  calendar.onchange = () => {
    if (!calendar.validity.valid) {
      calendar.value = state.day
      return
    }
    state.day = calendar.value
    change('day', state.day === homeDay ? null : state.day)
    pending = true
  }
  weather.onchange = () => {
    state.weather = weather.value
    engine.setLook({ rain: state.weather === 'rain' ? 0.8 : 0 })
    change('weather', state.weather === params.get('weather')?.default ? null : state.weather)
    labelClock()
    pending = true
  }

  /**
   * Sends what changed to the engine and cooks. The evaluator keeps everything
   * a change does not reach, so a new hour cooks the sky and nothing else and
   * the renderer uploads a few hundred bytes.
   */
  async function recook(geometry = false) {
    if (cooking) {
      pending = true
      return
    }
    cooking = true
    pending = false
    const before = JSON.stringify(scene.cameras)
    try {
      await applySettings()
      if (skyNode && state.day === homeDay) {
        await engine.setParam(skyNode[0], 'month', null)
        await engine.setParam(skyNode[0], 'day', null)
      }
      const result = await engine.cook(frame, 24, 0)
      if (result && !result.ok) notify(result.error.message)
      else if (result?.scene) {
        scene = result.scene
        lastCookMs = result.ms
        if (geometry || JSON.stringify(scene.cameras) !== before) {
          const key = current.key
          await survey()
          fillViews()
          details(views.find((v) => v.key === key) ?? views[0])
        }
        labelClock()
        dirty = true
      }
    } catch (error) {
      notify(String((error as Error).message ?? error))
    } finally {
      cooking = false
    }
  }

  // ---------------------------------------------------------------- quality

  const frames = { count: 0, at: 0, fps: 60, slow: 0, fast: 0 }
  const resetTiming = () => {
    frames.at = frames.slow = frames.fast = 0
  }
  document.addEventListener('visibilitychange', resetTiming)
  function showQuality() {
    for (const b of ui.querySelectorAll<HTMLElement>('[data-quality]')) b.setAttribute('aria-pressed', String(b.dataset.quality === quality))
  }
  ui.querySelectorAll<HTMLElement>('[data-quality]').forEach(
    (b) =>
      (b.onclick = () => {
        const old = quality
        quality = b.dataset.quality as Quality
        change('quality', quality)
        engine.setLook({ quality })
        resetTiming()
        showQuality()
        if (fixedRatio == null) ratio = quality === 'smooth' ? Math.min(0.85, ceiling()) : ceiling()
        resize()
        // Trees are grown coarser for smooth: that is a cook, though a cached one on the way back.
        if (has('tree_lod') && (old === 'smooth') !== (quality === 'smooth')) {
          notify(`Growing ${entry.name} again…`, 0)
          void recook(true).then(() => notify(''))
        }
      }),
  )
  showQuality()
  engine.setLook({ quality, meter: true, photo: true, rain: state.weather === 'rain' ? 0.8 : 0 })
  let drawn = 0
  engine.onStats = (stats) => {
    drawn = stats.frames
    const now = performance.now()
    // A first cook, a hidden tab or a change of quality can take several
    // seconds. Start timing when the next picture actually arrives.
    if (!frames.at) {
      frames.count = drawn
      frames.at = now
      return
    }
    if (now - frames.at < 1000) return
    frames.fps = ((stats.frames - frames.count) * 1000) / (now - frames.at)
    frames.count = stats.frames
    frames.at = now
    if (fixedRatio != null || quality === 'high' || still || document.hidden) return
    // Reducing pixels helps less when most of the work is in the geometry
    // or shadow maps. Keep Auto near 480 pixels on the short axis unless
    // playback is seriously slow, and bring detail back on 30 Hz displays.
    const at = STEPS.findIndex((s) => s >= ratio - 1e-3)
    const top = ceiling()
    const lower = Math.max(STEPS[Math.max(0, at - 1)], engine.info.renderScale ? top / 4 : 0)
    const belowTarget = (scale: number) => quality === 'auto' && scale < 1 && scale * Math.min(innerWidth, innerHeight) < 480
    const slow = belowTarget(lower) ? 16 : 24
    const fast = belowTarget(ratio) ? 26 : quality === 'auto' && ratio < 1 ? 38 : 50
    frames.slow = frames.fps < slow ? frames.slow + 1 : 0
    frames.fast = frames.fps > fast ? frames.fast + 1 : 0
    if (frames.slow >= 2 && lower < ratio - 1e-3) {
      ratio = lower
      frames.slow = 0
      resize()
    } else if (frames.fast >= 4 && ratio < top - 1e-3) {
      ratio = Math.min(top, STEPS.find((s) => s > ratio + 1e-3) ?? top)
      frames.fast = 0
      resize()
    }
  }
  engine.onRenderError = (message) => fail(new Error(message))

  // ------------------------------------------------------------------ globe

  function space() {
    const phase = globe?.phase ?? null
    ui.classList.toggle('orbit', !!phase)
    el('space').hidden = !phase
    if (!phase) el('marker').hidden = true
  }
  async function toGlobe() {
    if (!earth || globeLoading) return
    panel(null)
    focus()
    if (!globe) {
      globeLoading = true
      el('globe').classList.add('loading')
      try {
        const { makeGlobe } = await import('./globe')
        globe = await makeGlobe(el<HTMLCanvasElement>('earth'), el('marker'), { lat: sky.latitude as number, lng: sky.longitude as number })
      } catch (error) {
        console.warn(error)
        notify('Earth imagery could not load. Try Globe again.')
        return
      } finally {
        globeLoading = false
        el('globe').classList.remove('loading')
      }
    }
    const out = !globe.phase || globe.phase === 'in'
    if (out && tour && !tour.paused) manual()
    globe.start(out, reduced())
    change('globe', out ? '1' : null)
    space()
  }
  if (earth) {
    el('globe').onclick = toGlobe
    el('back').onclick = el('marker').onclick = toGlobe
  }

  // ------------------------------------------------------------------- keys

  el('share').onclick = async () => {
    try {
      await navigator.clipboard.writeText(location.href)
      notify('Link copied. It opens this place, view, time and weather.')
    } catch {
      notify(location.href, 12)
    }
    panel(null)
  }
  window.addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey || e.repeat) return
    const key = e.key.toLowerCase()
    const typing = (e.target as Element).matches('input,textarea,select,[contenteditable]')
    if ((key === 'escape' || !typing) && pageHud.shortcut(e)) return
    if (key === 'escape') {
      if (globe?.phase) void toGlobe()
      else if (tour) go(tour.origin)
      else if (nav.walking) walking(false)
      else go(current)
      return
    }
    if (typing) return
    if (key === 'm' && !el('sound').hidden) el('sound').click()
    else if (key === 'g') void toGlobe()
    else if (!busy()) {
      if (key === 'r') tour ? rejoin() : go(current)
      else if (key === 't') el('walk')?.click()
      else if (/^[0-9]$/.test(key)) go(views[Number(key)])
      else if (key === ' ' && !(e.target as Element).closest('button,a')) {
        e.preventDefault()
        play()
      }
    }
  })
  window.addEventListener('resize', () => {
    resetTiming()
    resize()
    if (busy()) return
    if (tour && !tour.taken) seek(tour.time)
    else if (el('reset').hidden && !tour) setPose(current.pose, true)
    dirty = true
  })

  // ------------------------------------------------------------------ sound

  /** The water near enough to hear, weighed over a reach so a bend does not snap from side to side. */
  function waterSound() {
    const grid = ground?.near ?? ground?.whole
    if (!grid) return { level: 0, pan: 0 }
    if (!waterPoints) {
      const found: number[] = []
      const stride = Math.max(1, Math.round(4 / (grid.sizeX / grid.n)))
      for (let j = 0; j < grid.n; j += stride)
        for (let i = 0; i < grid.n; i += stride) {
          const at = j * grid.n + i
          if (grid.water[at] > grid.height[at] + 0.01) found.push(grid.minX + ((i + 0.5) / grid.n) * grid.sizeX, grid.water[at], grid.minZ + ((j + 0.5) / grid.n) * grid.sizeZ)
        }
      waterPoints = new Float32Array(found)
    }
    let leftRight = 0
    let total = 0
    let nearest = Infinity
    for (let k = 0; k < waterPoints.length; k += 3) {
      const x = waterPoints[k]
      const z = waterPoints[k + 2]
      if (Math.abs(nav.eye[0] - x) > 46 || Math.abs(nav.eye[2] - z) > 46) continue
      const { range, pan } = locate([x, waterPoints[k + 1], z])
      const d = Math.max(0.1, range)
      const weight = softstep(39, 13, d) / (d * d + 17)
      total += weight
      leftRight += weight * pan
      nearest = Math.min(nearest, d)
    }
    return { level: total ? softstep(39, 3, nearest) / (1 + (nearest / 11) ** 2) : 0, pan: total ? (0.74 * leftRight) / total : 0 }
  }
  function soundField(): SoundField {
    const water = waterSound()
    const wind = Number(params.get('wind')?.default)
    return {
      height: Math.max(0, nav.eye[1] - (ground?.height(nav.eye[0], nav.eye[2]) ?? 0)),
      rain: state.weather === 'rain' ? 0.8 : 0,
      wind: clamp((Number.isFinite(wind) ? wind : 2.5) / 12 + (state.weather === 'rain' ? 0.2 : 0), 0, 1),
      hour: state.weather === 'night' ? 23 : state.hour,
      water: water.level,
      waterPan: water.pan,
      steps: strideLevel,
      orbit: globe?.opacity ?? 0,
    }
  }
  let strideLevel = 0

  // ----------------------------------------------------------------- frames

  fillViews()
  labelClock()
  const requested = q.get('view')
  go(views.find((v) => v.key === requested) ?? views[0], false)
  resize()

  let lastCookMs = 0
  let dirty = true
  let last = performance.now()
  // A place that moves by itself (a walker, a flag) is cooked again as time
  // passes, when a frame of it is cheap enough to keep up.
  let live: 'unknown' | 'probing' | 'yes' | 'no' | 'actors' = actors ? 'actors' : moving ? 'unknown' : 'no'
  /** Plants that no cook moves are moved by the renderer, with the place's own wind. */
  const blow = () => engine.setLook({ wind: !reduced() })
  if (actors) {
    blow()
    motion.addEventListener('change', blow)
  }
  async function animate() {
    if (live === 'unknown') {
      if (cooking) return
      // A cook holds the frame up, so only a place that cooked in a moment is
      // asked for another frame to see whether it moves.
      if (cookSeconds > 4) {
        live = 'no'
        blow()
        return
      }
      live = 'probing'
      cooking = true
      try {
        const probe = await engine.cook(frame + 1, 24, 0)
        // Nothing cooked for another frame: the place does not move.
        live = probe?.ok && probe.stats.nodes.length > 0 && probe.ms < 90 ? 'yes' : 'no'
        if (live === 'no' && probe?.ok && probe.stats.nodes.length > 0) await engine.cook(frame, 24, 0)
      } finally {
        cooking = false
      }
      if ((live as string) === 'no') blow()
      return
    }
    if (live !== 'yes' || cooking) return
    cooking = true
    try {
      frame = Math.floor(state.time * 24)
      const result = await engine.cook(frame, 24, 0)
      if (result?.ok && result.scene) {
        scene = result.scene
        if (following) {
          const subject = (await engine.subjects()).find((s) => s.name === following?.name)
          if (subject && following) {
            const centre: V3 = [0.5 * (subject.min[0] + subject.max[0]), 0.5 * (subject.min[1] + subject.max[1]), 0.5 * (subject.min[2] + subject.max[2])]
            const d: V3 = [centre[0] - following.centre[0], centre[1] - following.centre[1], centre[2] - following.centre[2]]
            following.centre = centre
            if (!reduced()) nav.set({ ...nav.pose(), eye: [nav.eye[0] + d[0], nav.eye[1] + d[1], nav.eye[2] + d[2]], focus: centre }, true)
          }
        }
        dirty = true
      }
    } finally {
      cooking = false
    }
  }

  let revealed = false
  let firstDrawn = 0
  const probe = document.createElement('canvas')
  probe.width = probe.height = 8
  /** Whether a frame has reached the page: a drawn frame can take a moment to be shown. */
  function onShow() {
    firstDrawn ||= performance.now()
    const g = probe.getContext('2d', { willReadFrequently: true })!
    g.clearRect(0, 0, 8, 8)
    g.drawImage(canvas, 0, 0, 8, 8)
    return g.getImageData(0, 0, 8, 8).data.some((value, i) => i % 4 < 3 && value > 0)
  }
  function loop(t: number) {
    if (page.loadError) return
    // Keys move by a capped step, so a stalled frame is not a leap; glides
    // and flights keep to the clock.
    const real = clamp((t - last) * 0.001, 0, 0.5)
    const dt = Math.min(real, 0.07)
    last = t
    try {
      const phase = globe?.phase ?? null
      if (!phase || globe!.opacity < 1) {
        if (pending && !cooking) void recook()
        if (tour && !tour.paused && (!actors || revealed)) seek(tour.time + real)
        if (nav.step(real, t)) dirty = true
        strideLevel += ((nav.walking ? clamp(nav.strode / Math.max(dt, 1e-3) / 3, 0, 1) : 0) - strideLevel) * Math.min(1, dt * 6)
        if (actors) {
          // Start once the view is on screen. The flight transport controls
          // the pose, leaving wind and water continuous through a replay.
          if (revealed && !reduced()) {
            environmentTime += real
            if (tour) state.time = tour.time
            else if (!nav.gliding) state.time += real
          }
        } else if (!still) {
          state.time += real
          if (revealed) void animate()
        }
        // Water and cloud move, so frames keep coming unless asked for one still.
        if (actors) {
          // The Fairway drive and putt have keys every 1/120 s. Sample
          // only the nearest key for this display frame. In particular
          // their impacts (188 and 140) need not fall on a 24 Hz tick.
          const close = entry.id === 'teven' && (current.key === 'tee' || current.key === 'putting')
          const rate = close && state.time < 3 ? 120 : 24
          engine.setCamera(nav.camera(), environmentTime, Math.round(state.time * rate) / rate)
        } else if (dirty || !still) engine.setCamera(nav.camera(), state.time)
        dirty = false
        map?.update(nav.eye[0], nav.eye[2], nav.bearing())
      }
      if (globe?.tick(real)) {
        if (phase !== globe.phase) space()
        const h = globe.altitude
        el('distance').textContent = h > 2000 ? Math.round(h / 1000).toLocaleString('en-AU') + ' km' : Math.round(h) + ' m'
      }
      sound.scene?.frame(soundField())
      if (!revealed && drawn > 0 && (onShow() || performance.now() - firstDrawn > 20000)) {
        revealed = true
        veil.classList.add('gone')
        page.ready = true
      }
    } catch (error) {
      fail(error)
      return
    }
    requestAnimationFrame(loop)
  }
  progress(0.97, 'Drawing the first frame')
  requestAnimationFrame(loop)
  if (q.has('globe') && earth) void toGlobe()
  else if (q.has('fly') && !still && !reduced()) {
    play()
    if (state.time) seek(state.time)
  }

  // A handle for tests and for poking at the viewer from the console.
  page.wurldViewer = {
    engine,
    nav,
    entry,
    state,
    cookSeconds,
    taps,
    go: (key: string) => go(views.find((v) => v.key === key)),
    play,
    /** The picture as a coarse grid of colours, for tests. */
    snapshot(width = 48, height = 27) {
      const small = document.createElement('canvas')
      small.width = width
      small.height = height
      const g = small.getContext('2d')!
      g.drawImage(canvas, 0, 0, width, height)
      return [...g.getImageData(0, 0, width, height).data]
    },
    pick: pickAt,
    get ground() {
      return ground
    },
    get views() {
      return views
    },
    get flights() {
      return flights
    },
    get scene() {
      return scene
    },
    get tour() {
      return tour
    },
    get current() {
      return current
    },
    get phase() {
      return globe?.phase || (tour ? (tour.paused ? (tour.taken ? 'taken' : 'paused') : 'playing') : nav.walking ? 'walking' : 'ground')
    },
    get quality() {
      return { quality, ratio, fps: frames.fps, drawn }
    },
    get cook() {
      return { cooking, pending, lastCookMs, live }
    },
    get sound() {
      return { on: sound.on, available: sound.available, ready: !!sound.scene, field: soundField() }
    },
  }
}

const unit = (v: V3): V3 => {
  const l = Math.hypot(...v) || 1
  return [v[0] / l, v[1] / l, v[2] / l]
}
const softstep = (a: number, b: number, x: number) => {
  const t = clamp((x - a) / (b - a), 0, 1)
  return t * t * (3 - 2 * t)
}

start().catch(fail)
