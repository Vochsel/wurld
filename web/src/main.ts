// WURLD Studio: the code editor, viewport, graph inspector, library and
// timeline, wired to the engine. This file is the shell: layout, the script and
// cook loops, files and shortcuts.
//
// The script is the document. Typing evaluates it (in a worker) to a graph;
// the graph goes to the engine, which recooks what changed. The graph view
// shows what the script made and is not edited.

import './style.css'
import { Engine } from './engine/client'
import type { CookStats, GraphDoc, LibraryEntry, LibraryIndex, LibraryStory, NodeType } from './engine/types'
import { Store } from './state'
import { download, duration, h, pickFile, set, typing } from './ui/dom'
import { ScriptRunner } from './script/runner'
import { CodeEditor, type Problem } from './ui/code'
import { GraphEditor } from './ui/graph'
import { LibraryPanel } from './ui/library'
import { closePalette } from './ui/palette'
import { ParamsPanel } from './ui/params'
import { Timeline } from './ui/timeline'
import { Viewport } from './ui/viewport'

const query = new URLSearchParams(location.search)
const store = new Store()
let engine: Engine | null = null
const loadedData = new Set<string>()

// ---- shell ----------------------------------------------------------------

const viewport = new Viewport(store)
const code = new CodeEditor(store)
const runner = new ScriptRunner(query.has('inline') || typeof Worker !== 'function')
const graph = new GraphEditor(store)
const params = new ParamsPanel(store)
const library = new LibraryPanel(store, {
  openPlace: (entry) => void openLibrary(entry),
  openAsset: (entry) => void openLibrary(entry),
  addAsset: (entry) => addAsset(entry),
  playStory: (story) => void openStory(story.path),
  newGraph: () => newGraph(),
})
const timeline = new Timeline(store, {
  seek: () => requestCook(0),
  closeStory: () => void closeStory(),
  openStory: (path) => void openStory(path),
})
params.onReveal = (name) => {
  setTab('graph')
  graph.reveal(name)
}

const title = h('button.doc-title', { title: 'Show the graph and its parameters', onclick: () => store.select([]) })
const cookStatus = h('button.cook', { title: 'Last cook', onclick: () => jumpToError() })
const toasts = h('div.toasts', { 'aria-live': 'polite' })
const menu = h('div.menu')

function action(label: string, hint: string, run: () => void, key = '') {
  return h('button', { title: key ? `${hint} (${key})` : hint, onclick: run }, label)
}

function openMenu(anchor: HTMLElement, items: [string, string, () => void][]) {
  const box = anchor.getBoundingClientRect()
  set(menu,
    ...items.map(([label, hint, run]) =>
      h('button', {
        onclick: () => {
          menu.classList.remove('show')
          run()
        },
      }, [h('span', label), h('span.dim', hint)]),
    ),
  )
  menu.style.left = `${Math.min(box.left, window.innerWidth - 240)}px`
  menu.style.top = `${box.bottom + 4}px`
  menu.classList.add('show')
  const close = (event: Event) => {
    if (menu.contains(event.target as Node)) return
    menu.classList.remove('show')
    document.removeEventListener('pointerdown', close, true)
  }
  setTimeout(() => document.addEventListener('pointerdown', close, true))
  ;(menu.firstElementChild as HTMLElement | null)?.focus()
}

const exportButton: HTMLButtonElement = h('button', {
  title: 'Export the scene on show',
  onclick: () =>
    openMenu(exportButton, [
      ['Picture', 'PNG of the viewport', () => void exportPicture()],
      ['Geometry', 'Wavefront OBJ', () => void exportObj()],
      ['Graph', 'the compiled graph, JSON', () => exportGraph()],
      ['Scene', 'binary glTF', () => void exportGlb()],
    ]),
}, 'Export')

const TABS: Record<string, [string, string]> = {
  code: ['Code', 'The script that makes this graph'],
  graph: ['Graph', 'What the script made: nodes, wires and cook times (read only)'],
  params: ['Parameters', 'The sliders of the graph'],
  library: ['Library', 'Places and assets'],
}
const tabs = h('nav.tabs', { 'aria-label': 'Panels' }, Object.entries(TABS).map(([tab, [label, hint]]) =>
  h('button', { dataset: { tab }, title: hint, onclick: () => setTab(tab) }, label),
))

/** The viewer shows library places full screen: the one that is open, if it is one. */
function openViewer() {
  const id = store.doc.meta?.id
  const place = store.library.places.find((p) => p.id === id)
  if (!place) return toast('The viewer shows places from the library. Open one, or save this as a place there.')
  location.href = `viewer.html?world=${encodeURIComponent(place.id)}`
}

// RENDER HOOK. The button is hidden until the engine says it can path trace
// (`engine.info.pathTrace`, set in engine/host.ts). `renderStill` below is
// what it runs; point it at the new path tracing API when wurld-web has it.
const renderButton: HTMLButtonElement = h('button.render', {
  hidden: true,
  title: 'Path trace this view (a still, a few seconds)',
  onclick: () => void renderStill(),
}, 'Render')
const renderView = h('div.render-view', { hidden: true, title: 'Click to go back to the live view', onclick: () => (renderView.hidden = true) })
const splitter = h('div.splitter', { title: 'Drag to resize', role: 'separator' })
const app = document.getElementById('app')!
app.append(
  h('header.topbar', [
    h('span.brand', { title: 'WURLD Studio' }, 'WURLD'),
    title,
    h('div.actions', [
      action('New', 'Start a new script', () => newGraph()),
      action('Open', 'Open a script (.js), a graph (.json, shown as a script) or a story', () => void openFile(), 'Ctrl+O'),
      action('Save', 'Save the script', () => save(), 'Ctrl+S'),
      exportButton,
      renderButton,
      action('View', 'Open this place full screen in the viewer (the library\'s copy of it)', () => openViewer()),
    ]),
    h('span.spacer'),
    cookStatus,
    h('button.round', { title: 'Keyboard shortcuts (?)', 'aria-label': 'Keyboard shortcuts', onclick: () => help() }, '?'),
  ]),
  tabs,
  code.element,
  graph.element,
  h('aside.left', library.element),
  splitter,
  viewport.element,
  renderView,
  h('aside.right', params.element),
  timeline.element,
  toasts,
  menu,
)

function setTab(tab: string) {
  document.body.dataset.tab = tab
  for (const button of tabs.children) button.classList.toggle('on', (button as HTMLElement).dataset.tab === tab)
}
setTab('code')

function toast(message: string, bad = true) {
  const element = h('div.toast', { class: bad ? 'bad' : '', role: bad ? 'alert' : 'status' }, message)
  toasts.appendChild(element)
  setTimeout(() => element.remove(), bad ? 7000 : 3000)
}
window.addEventListener('wurld-toast', (event) => toast((event as CustomEvent).detail))

// The split between the viewport and the graph, kept between visits.
{
  const saved = Number(localStorage.getItem('wurld.codeSplit'))
  if (saved >= 0.2 && saved <= 0.75) app.style.setProperty('--split', String(saved))
  splitter.addEventListener('pointerdown', (event) => {
    splitter.setPointerCapture(event.pointerId)
    const move = (e: PointerEvent) => {
      // The code and the viewport sit side by side: the split is the code's share of the width.
      const box = app.getBoundingClientRect()
      const room = box.width - (document.body.classList.contains('hide-right') ? 0 : 312)
      const split = Math.min(0.75, Math.max(0.2, (e.clientX - box.left) / room))
      app.style.setProperty('--split', String(split))
      localStorage.setItem('wurld.codeSplit', String(split))
    }
    const up = () => {
      splitter.removeEventListener('pointermove', move)
      splitter.removeEventListener('pointerup', up)
    }
    splitter.addEventListener('pointermove', move)
    splitter.addEventListener('pointerup', up)
  })
}

// ---- the script loop ------------------------------------------------------

let scriptTimer = 0
let scriptRun = 0
/** The graph exactly as the script made it, before the inspector laid it out. */
let compiled = ''
/** Library scripts by path, for `import "./parts.js"` between them. */
const libraryScripts: Record<string, string> = {}

/** Evaluates the script soon. Keystrokes close together become one run. */
function requestScript(delay = 220) {
  clearTimeout(scriptTimer)
  scriptTimer = window.setTimeout(() => void runScript(), delay)
}

/** Evaluates the script now. The graph it makes replaces the one on show, and cooks. */
async function runScript(): Promise<boolean> {
  clearTimeout(scriptTimer)
  const run = ++scriptRun
  const text = store.script
  const outcome = await runner.run(store.scriptPath, { ...libraryScripts, [store.scriptPath]: text })
  if (run !== scriptRun) return false // The text changed while this ran.
  if (outcome.ok) {
    compiled = JSON.stringify(outcome.graph)
    store.scriptError = null
    store.setDoc(outcome.graph as GraphDoc, outcome.lines)
    showCook()
    showProblems()
    return true
  }
  const error = { ...outcome.error }
  // The browser does not say where a syntax error is; the editor's own parser does.
  if (!error.line && error.file === store.scriptPath) Object.assign(error, code.syntaxError() ?? {})
  store.scriptError = error
  showCook()
  showProblems()
  return false
}

/** Marks what is wrong on the lines of the script: its own mistakes, and the cook's. */
function showProblems() {
  const problems: Problem[] = []
  const mine = (file: string) => file === store.scriptPath
  const script = store.scriptError
  if (script) {
    const elsewhere = script.file && !mine(script.file) ? `${script.file}:${script.line}: ` : ''
    problems.push({ line: elsewhere ? 1 : script.line, column: elsewhere ? 1 : script.column, message: elsewhere + script.message })
  } else if (store.cook.error) {
    const error = store.cook.error
    const where = store.lines[error.top ?? error.node ?? '']
    problems.push({ line: where && mine(where.file) ? where.line : 0, column: where && mine(where.file) ? where.column : 0, message: error.text || error.message })
  }
  code.show(problems)
}

code.onChange = (text) => {
  store.script = text
  store.dirty = true
  store.emit('title')
  remember()
  requestScript()
}
store.onRefuse = () => {
  const name = store.current
  const line = name ? store.lines[name] : undefined
  toast(line ? `The script makes this graph: change ${name} in the code, line ${line.line}.` : 'The script makes this graph: change it in the code.', false)
  if (line && line.file === store.scriptPath) {
    setTab('code')
    code.reveal(line.line)
  }
}

// ---- the cook loop --------------------------------------------------------

let cookTimer = 0
let sentText = ''
let framedKey = ''

/** Cooks soon. Requests made close together become one cook. */
function requestCook(delay = 40) {
  clearTimeout(cookTimer)
  cookTimer = window.setTimeout(() => void cook(), delay)
}

function applyStats(stats: CookStats) {
  const number = store.cook.number
  const totals = new Map<string, { seconds: number; summary: string }>()
  for (const node of stats.nodes) {
    const [top, ...rest] = node.path.split('/')
    const entry = totals.get(top) ?? { seconds: 0, summary: '' }
    entry.seconds += node.seconds
    if (!rest.length) entry.summary = node.summary
    totals.set(top, entry)
  }
  for (const [name, entry] of totals) {
    const before = store.nodeCook.get(name)
    store.nodeCook.set(name, { seconds: entry.seconds, summary: entry.summary || before?.summary || '', cook: number })
  }
  store.cook.cooked = stats.nodes.length
  store.cook.cached = stats.cached
}

async function cook() {
  if (!engine) return
  store.cook.running = true
  store.emit('cook')
  try {
    if (store.story) return await cookStory()
    const text = JSON.stringify(store.doc)
    if (text !== sentText) {
      sentText = text
      const opened = await engine.update(text)
      if (!opened.ok) {
        store.cook = { ...store.cook, running: engine.busy, error: { kind: 'graph', message: opened.error?.text ?? 'the graph is not valid', text: opened.error?.text ?? '' } }
        return store.emit('cook')
      }
    }
    if (!store.doc.output || !store.doc.nodes[store.doc.output]) {
      store.cook = { ...store.cook, running: false, error: Object.keys(store.doc.nodes).length ? { kind: 'graph', message: 'The graph has no output node. Select a node and press O.', text: '' } : null, scene: null, output: '' }
      return store.emit('cook')
    }
    const display = store.display
    const result = await engine.cook(store.frame, store.fps, store.seed, display === store.doc.output ? '' : display)
    if (!result) return // A newer cook took this one's place.
    store.cook.number += 1
    store.cook.ms = result.ms
    store.cook.running = engine.busy
    if (result.ok) {
      store.cook.error = null
      store.cook.output = result.output
      store.cook.scene = result.scene
      applyStats(result.stats)
      viewport.show(result.scene, framedKey)
      viewport.say(result.scene ? '' : `${display} makes a ${result.type}, which has no picture: ${result.output}`)
    } else {
      store.cook.error = result.error
    }
    store.emit('cook')
  } catch (error) {
    store.cook.running = false
    store.cook.error = { kind: 'engine', message: String((error as Error).message ?? error), text: '' }
    store.emit('cook')
  }
}

async function cookStory() {
  if (!engine || !store.story) return
  // Shots cook the library's copy of a place; keep it in step with the editor.
  const text = JSON.stringify(store.doc)
  if (text !== sentText && store.doc.kind === 'place') {
    sentText = text
    await engine.update(text)
    await engine.addPlaces([text])
  }
  const result = await engine.storyFrame(store.storyTime, !!store.storyCamera || store.storyShot === '')
  if (!result) return
  store.cook.number += 1
  store.cook.ms = result.ms
  store.cook.running = engine.busy
  if (result.ok) {
    const first = store.storyShot === ''
    store.storyShot = result.shot.id
    store.captions = result.captions
    store.fade = result.fade
    if (store.storyCamera || first) {
      store.storyCamera = result.camera
      viewport.follow(result.camera)
    }
    store.cook.error = null
    store.cook.output = result.output
    store.cook.scene = result.scene
    if (store.doc.meta?.id === result.shot.place) applyStats(result.stats)
    else {
      store.cook.cooked = result.stats.nodes.length
      store.cook.cached = result.stats.cached
    }
  } else {
    store.cook.error = result.error
  }
  store.emit('cook', 'story', 'frame')
}

function jumpToError() {
  setTab('code')
  if (store.scriptError) return code.reveal(store.scriptError.line)
  const error = store.cook.error
  const name = error?.top ?? error?.node
  if (name && store.doc.nodes[name]) {
    store.select([name])
    const line = store.lines[name]
    if (line && line.file === store.scriptPath) code.reveal(line.line)
  }
}

function showCook() {
  const { cook } = store
  cookStatus.classList.toggle('running', cook.running)
  cookStatus.classList.toggle('bad', !!cook.error && !cook.running)
  const script = store.scriptError
  cookStatus.classList.toggle('bad', (!!cook.error && !cook.running) || !!script)
  if (script) {
    cookStatus.textContent = script.line ? `Script error, line ${script.line}` : 'Script error'
    cookStatus.title = `${script.message}\nThe viewport shows the last graph that worked.`
    return
  }
  if (cook.running) cookStatus.textContent = 'Cooking…'
  else if (cook.error) cookStatus.textContent = cook.error.top ? `Error in ${cook.error.top}` : 'Error'
  else if (cook.number) cookStatus.textContent = `Cooked in ${duration(cook.ms / 1000)}`
  else cookStatus.textContent = engine ? 'Ready' : 'Starting…'
  cookStatus.title = cook.error ? cook.error.text || cook.error.message : cook.number ? `${cook.cooked} nodes cooked, ${cook.cached} from the cache.\n${cook.output}` : ''
}

store.on((changes) => {
  if (changes.has('doc') || changes.has('display')) requestCook()
  if (changes.has('cook')) {
    showCook()
    if (!store.cook.running) showProblems()
  }
  if (changes.has('selection') && store.current) {
    // The graph is an index into the code: picking a node shows the line that made it.
    const line = store.lines[store.current]
    if (line && line.file === store.scriptPath && !code.view.hasFocus) code.reveal(line.line)
  }
  if (changes.has('title')) {
    const name = store.doc.meta?.name || store.fileName.replace(/\.(json|js)$/, '')
    set(title, h('span.doc-name', name), h('span.doc-kind', store.doc.kind ?? 'graph'), store.dirty ? h('span.doc-dirty', { title: 'Changed since it was opened or saved' }, '●') : null)
    document.title = `${store.dirty ? '• ' : ''}${name} — WURLD Studio`
  }
  if (changes.has('frame') && !store.story) viewport.push()
})

// Graph-level parameters are session values: the engine overrides them.
const setOverride = store.setOverride.bind(store)
store.setOverride = (name, value) => {
  void engine?.setOverride(name, value)
  setOverride(name, value)
}

// ---- documents ------------------------------------------------------------

let rememberTimer = 0
function remember() {
  clearTimeout(rememberTimer)
  rememberTimer = window.setTimeout(() => {
    try {
      const text = store.script
      if (text.length < 1_500_000) localStorage.setItem('wurld.script', JSON.stringify({ fileName: store.fileName, path: store.scriptPath, text }))
    } catch {
      // Storage is full or unavailable: the session is simply not remembered.
    }
  }, 600)
}

async function ensureData(text: string, places: string[] = []) {
  if (!engine) return
  const wanted = store.library.data.filter((file) => {
    if (loadedData.has(file.path)) return false
    const folder = file.path.slice(0, file.path.lastIndexOf('/'))
    return text.includes(folder) || places.some((id) => file.path.startsWith(`places/${id}/`))
  })
  await Promise.all(
    wanted.map(async (file) => {
      const response = await fetch(`library/${file.path}`)
      if (!response.ok) throw new Error(`library/${file.path}: ${response.status}`)
      await engine!.addData(file.path, await response.arrayBuffer())
      loadedData.add(file.path)
    }),
  )
}

/** Opens a script: the editor shows it, and the graph it makes cooks. `path` is where its imports start from. */
async function openScript(text: string, fileName: string, path = fileName) {
  if (store.story) await closeStory(false)
  store.playing = false
  store.frame = 1
  graph.refit()
  store.script = text
  store.scriptPath = path
  store.scriptError = null
  store.load({ wurld: 1, nodes: {}, output: '' }, fileName)
  code.setText(text)
  framedKey = `${fileName} ${Date.now()}`
  viewport.reset()
  sentText = ''
  const made = await runScript()
  if (made) {
    const doc = store.doc
    try {
      await ensureData(JSON.stringify(doc), doc.kind === 'place' && doc.meta?.id ? [doc.meta.id] : [])
    } catch (error) {
      toast(`Could not load data for this graph: ${(error as Error).message}`)
    }
    sentText = JSON.stringify(doc)
    const opened = await engine?.open(sentText)
    if (opened && !opened.ok) toast(opened.error?.text ?? 'The engine could not open this graph.')
  }
  store.dirty = false
  store.emit('frame', 'title')
  requestCook(0)
}

/** Opens a graph file by writing it as the script that makes it (`wurld to-js`). */
async function openDoc(doc: GraphDoc, fileName: string) {
  if (!doc || typeof doc !== 'object' || typeof doc.nodes !== 'object') throw new Error('This is not a WURLD graph: it has no nodes.')
  if (!engine) throw new Error('The engine has not started.')
  const name = fileName.replace(/\.json$/, '') + '.js'
  await openScript(await engine.toJs(JSON.stringify(doc)), name)
}

async function openLibrary(entry: LibraryEntry) {
  try {
    // A library graph written as code opens as its own script; the others as the script `to-js` writes.
    const path = entry.script ?? entry.path
    const response = await fetch(`library/${path}`)
    if (!response.ok) throw new Error(`${response.status} ${response.statusText}`)
    const fileName = path.split('/').slice(-2).join('-')
    if (entry.script) await openScript(await response.text(), fileName, entry.script)
    else await openDoc(await response.json(), fileName)
  } catch (error) {
    toast(`Could not open ${entry.name}: ${(error as Error).message}`)
  }
}

function addAsset(entry: LibraryEntry) {
  const name = entry.id.split('/').pop()!.replace(/[^A-Za-z0-9_$]/g, '_')
  setTab('code')
  code.insert(`const ${name} = asset("${entry.id}")`)
  toast(`Added ${entry.name} as ${name}. Use it in the scene, or import { asset } if the script does not yet.`, false)
}

const STARTER = `import { expr, grid, params, place } from "wurld"

const p = params({
  hour: { default: 9, min: 0, max: 24, doc: "Local hour of day." },
})

const ground = grid({ size: [100, 0, 100], columns: 50, rows: 50 })

export default place({
  id: "untitled",
  name: "Untitled",
  params: p,
  scene: [ground],
  environment: { sun_elevation: expr\`max(2, 90 - abs(\${p.hour} - 12) * 15)\`, camera_position: [0, 3, 30] },
})
`

function newGraph() {
  void openScript(STARTER, 'untitled.js')
}

async function openFile() {
  const file = await pickFile('.js,.mjs,.json,application/json,text/javascript')
  if (!file) return
  try {
    if (/\.m?js$/.test(file.name)) return await openScript(await file.text(), file.name)
    const doc = JSON.parse(await file.text())
    if (Array.isArray(doc?.beats)) await startStory(JSON.stringify(doc), doc.beats.flatMap((b: { shots?: { place?: string }[] }) => (b.shots ?? []).map((s) => s.place ?? '')))
    else await openDoc(doc, file.name)
  } catch (error) {
    toast(`Could not open ${file.name}: ${(error as Error).message}`)
  }
}

function save() {
  const name = /\.m?js$/.test(store.fileName) ? store.fileName : `${store.fileName.replace(/\.json$/, '')}.js`
  download(name, store.script, 'text/javascript')
  store.dirty = false
  store.emit('title')
}

const baseName = () => store.fileName.replace(/\.(json|m?js)$/, '')

/** The compiled graph: what `wurld build` writes beside the script. */
function exportGraph() {
  download(baseName() + '.json', JSON.stringify(JSON.parse(compiled || '{}'), null, 2) + '\n', 'application/json')
}

/** RENDER HOOK: path traces the view on show and lays the picture over the viewport. */
async function renderStill() {
  if (!engine?.info.pathTrace || renderButton.disabled) return
  const box = viewport.element.getBoundingClientRect()
  const width = Math.min(640, Math.max(160, Math.round(box.width / 2) * 2))
  const height = Math.max(90, Math.round((width * box.height) / box.width / 2) * 2)
  renderButton.disabled = true
  renderButton.textContent = 'Rendering…'
  try {
    const pixels = await engine.pathTrace(width, height, 16, viewport.camera(), store.story ? store.storyTime : (store.frame - 1) / store.fps)
    const canvas = h('canvas', { width, height })
    canvas.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(pixels.buffer as ArrayBuffer, pixels.byteOffset, width * height * 4), width, height), 0, 0)
    set(renderView, canvas, h('span.render-note', `Path traced, ${width}×${height}, 16 samples. Click to go back.`))
    renderView.hidden = false
  } catch (error) {
    toast(`Render: ${(error as Error).message}`)
  } finally {
    renderButton.disabled = false
    renderButton.textContent = 'Render'
  }
}

async function exportObj() {
  try {
    download(baseName() + '.obj', await engine!.exportObj(), 'model/obj')
  } catch (error) {
    toast(`OBJ export: ${(error as Error).message}`)
  }
}

async function exportGlb() {
  try {
    download(baseName() + '.glb', (await engine!.exportGlb()) as Uint8Array<ArrayBuffer>, 'model/gltf-binary')
  } catch (error) {
    toast(`glTF export: ${(error as Error).message}`)
  }
}

/** The viewport's pixels, as the page shows them. */
async function snapshot(): Promise<HTMLCanvasElement> {
  const source = viewport.canvas
  const copy = h('canvas', { width: source.width, height: source.height })
  // A canvas whose drawing happens in a worker still paints its last frame.
  const bitmap = await createImageBitmap(source)
  copy.getContext('2d')!.drawImage(bitmap, 0, 0)
  bitmap.close()
  return copy
}

async function exportPicture() {
  try {
    const copy = await snapshot()
    copy.toBlob((blob) => blob && download(baseName() + '.png', blob, 'image/png'), 'image/png')
  } catch (error) {
    toast(`Picture: ${(error as Error).message}`)
  }
}

// ---- stories --------------------------------------------------------------

async function startStory(text: string, places: string[]) {
  if (!engine) return
  await ensureData('', places)
  const info = await engine.loadStory(text)
  if (!info.ok) return toast(`Story: ${info.error.text}`)
  // Show the place the story opens in, so its graph is there to edit.
  const first = store.library.places.find((p) => p.id === info.shots[0]?.place)
  if (first && store.doc.meta?.id !== first.id) await openLibrary(first)
  await engine.loadStory(text)
  store.story = info
  store.fps = info.fps
  store.storyTime = 0
  store.storyShot = ''
  store.storyCamera = null
  store.playing = false
  store.emit('story', 'frame')
  requestCook(0)
}

async function openStory(path: string) {
  try {
    const response = await fetch(`library/${path}`)
    if (!response.ok) throw new Error(`${response.status} ${response.statusText}`)
    const entry = store.library.stories.find((s: LibraryStory) => s.path === path)
    await startStory(await response.text(), entry?.places ?? [])
  } catch (error) {
    toast(`Could not open the story: ${(error as Error).message}`)
  }
}

async function closeStory(recook = true) {
  if (!store.story) return
  store.story = null
  store.storyCamera = null
  store.storyShot = ''
  store.captions = []
  store.fade = 0
  store.playing = false
  store.fps = 24
  store.frame = 1
  await engine?.closeStory()
  store.emit('story', 'frame')
  if (recook) {
    viewport.push()
    requestCook(0)
  }
}

viewport.onReturn = () => {
  if (!store.story || !store.storyShot) return
  store.storyCamera = viewport.camera()
  requestCook(0)
}

// ---- keyboard -------------------------------------------------------------

const SHORTCUTS: [string, string][] = [
  ['Code', 'Type: the script runs and the scene recooks as you go'],
  ['Ctrl+Space', 'Complete: node types, and inside { } a node\'s parameters'],
  ['Hover', 'Documentation for a node type or parameter'],
  ['Graph tab', 'What the script made. Click a node to see the line that made it'],
  ['D', 'In the graph: show the selected node in the viewport'],
  ['Arrows', 'Walk the graph along its wires'],
  ['F / Shift+F', 'Frame the selection / everything'],
  ['L', 'Tidy the layout'],
  ['Shift+drag', 'Select nodes in a box'],
  ['Ctrl+Z / Ctrl+Shift+Z', 'Undo / redo, in the code'],
  ['Space', 'Play or pause'],
  [', / .', 'Back / forward one frame'],
  ['Ctrl+S / Ctrl+O', 'Save the script / open a script or graph file'],
  ['/', 'Search the library'],
  ['[ / ]', 'Hide or show the library / the parameters'],
  ['Viewport', 'Drag to orbit, right-drag or Shift-drag to pan, wheel to dolly'],
  ['Parameters', 'The graph\'s sliders: drag sideways to scrub a number'],
]

function help() {
  const existing = document.querySelector('.help')
  if (existing) return existing.remove()
  const panel = h('div.help', { role: 'dialog', 'aria-label': 'Keyboard shortcuts', tabIndex: -1, onclick: () => panel.remove() }, h('div.help-card', [
    h('h2', 'Shortcuts'),
    h('dl', SHORTCUTS.map(([keys, what]) => [h('dt', keys), h('dd', what)])),
    h('p.dim.small', engine ? `Engine ${engine.info.version} · ${engine.info.backend} · ${engine.info.adapter}` : ''),
  ]))
  panel.addEventListener('keydown', (event) => event.key === 'Escape' && panel.remove())
  document.body.appendChild(panel)
  panel.focus()
}

window.addEventListener('keydown', (event) => {
  const mod = event.ctrlKey || event.metaKey
  const key = event.key.toLowerCase()
  if (mod && key === 's') {
    event.preventDefault()
    return save()
  }
  if (mod && key === 'o') {
    event.preventDefault()
    return void openFile()
  }
  if (typing(event.target)) return
  if (mod && key === 'z') {
    event.preventDefault()
    return event.shiftKey ? store.redo() : store.undo()
  }
  if (mod && key === 'y') {
    event.preventDefault()
    return store.redo()
  }
  const target = event.target as HTMLElement
  // Controls with their own keys (the viewport, the time track, lists) keep them.
  const own = target.closest?.('.viewport canvas, .tl-track, .lib-list, .palette, .help, button, .menu, .script')
  if (event.key === 'Escape') {
    closePalette()
    document.querySelector('.help')?.remove()
    menu.classList.remove('show')
  }
  if (event.key === ' ' && !target.closest?.('button')) {
    event.preventDefault()
    return timeline.toggle()
  }
  if (mod) {
    if (!own && graph.key(event)) return
    return
  }
  if (event.key === '?') return help()
  if (event.key === '/') {
    event.preventDefault()
    setTab('library')
    document.body.classList.remove('hide-left')
    return library.search.focus()
  }
  if (event.key === '[') {
    document.body.classList.toggle('hide-left')
    return viewport.element.dispatchEvent(new Event('resize'))
  }
  if (event.key === ']') return void document.body.classList.toggle('hide-right')
  if (event.key === ',') return timeline.jump(-1)
  if (event.key === '.') return timeline.jump(1)
  if (key === 'f' && target.closest?.('.viewport')) return viewport.frame()
  if (own && !(event.key === 'Tab' && target.closest?.('.viewport canvas'))) return
  if (target.closest?.('.graph')) return // The graph editor heard it already.
  if (graph.key(event)) return
})

window.addEventListener('beforeunload', (event) => {
  if (store.dirty && !query.has('test')) event.preventDefault()
})

// ---- start ----------------------------------------------------------------

async function start() {
  showCook()
  store.emit('title')
  viewport.say('Starting the engine…')
  const [width, height] = viewport.pixels()
  viewport.canvas.width = width
  viewport.canvas.height = height
  engine = await Engine.start(viewport.canvas, { webgl: query.has('webgl'), inline: query.has('inline') })
  for (const type of engine.info.catalog) store.types.set(type.name, type)
  renderButton.hidden = !engine.info.pathTrace
  viewport.attach(engine)
  viewport.say('Loading the library…')

  const index: LibraryIndex = await fetch('library/index.json').then((r) => (r.ok ? r.json() : Promise.reject(new Error(`library/index.json: ${r.status}`))))
  store.library = index
  const text = (path: string) => fetch(`library/${path}`).then((r) => r.text())
  const [assets, places] = await Promise.all([Promise.all(index.assets.map((a) => text(a.path))), Promise.all(index.places.map((p) => text(p.path)))])
  const added = await engine.addAssets(assets)
  added.forEach((result, i) => !result.ok && toast(`${index.assets[i].path}: ${result.message}`))
  const placed = await engine.addPlaces(places)
  placed.forEach((result, i) => !result.ok && toast(`${index.places[i].path}: ${result.message}`))
  // Assets become node types, with their own parameters and inputs.
  await Promise.all(
    index.assets.map(async (asset, i) => {
      if (!added[i].ok) return
      const schema: NodeType = await engine!.assetSchema(asset.id)
      store.types.set(schema.name, { ...schema, inputs: schema.inputs ?? [], params: schema.params ?? [] })
    }),
  )
  // Library scripts, so one can import another.
  await Promise.all((index.scripts ?? []).map(async (path) => (libraryScripts[path] = await text(path))))
  store.emit('library')
  viewport.say('')

  // What to open: ?open=<library id or path>, else the last session, else an example.
  const wanted = query.get('open')
  const entry = wanted ? [...index.places, ...index.assets].find((e) => e.id === wanted || e.path === wanted) : undefined
  let restored = false
  if (!entry && !wanted && !query.has('fresh')) {
    try {
      const session = JSON.parse(localStorage.getItem('wurld.script') ?? 'null')
      if (session?.text) {
        await openScript(session.text, session.fileName ?? 'untitled.js', session.path ?? session.fileName ?? 'untitled.js')
        restored = true
      }
    } catch {
      localStorage.removeItem('wurld.script')
    }
  }
  if (!restored) {
    const first = entry ?? index.places.find((p) => p.id === 'pebble-flat') ?? index.places[0]
    if (first) await openLibrary(first)
    else newGraph()
  }
  const story = query.get('story')
  if (story) await openStory(index.stories.find((s) => s.id === story || s.path === story)?.path ?? story)
}

// A handle for tests and for poking at the app from the console.
Object.assign(window, { wurld: { store, viewport, graph, timeline, snapshot, code, hash: () => engine!.graphHash(compiled), get engine() { return engine } } })

start().catch((error) => {
  console.error(error)
  viewport.say(`The studio could not start: ${(error as Error).message ?? error}`, true)
  store.cook.error = { kind: 'engine', message: String((error as Error).message ?? error), text: '' }
  showCook()
})
