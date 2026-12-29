// WURLD Studio: the node editor, viewport, library and timeline, wired to the
// engine. This file is the shell: layout, the cook loop, files and shortcuts.

import './style.css'
import { Engine } from './engine/client'
import type { CookStats, GraphDoc, LibraryEntry, LibraryIndex, LibraryStory, NodeType } from './engine/types'
import { Store } from './state'
import { download, duration, h, pickFile, set, typing } from './ui/dom'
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
      ['Scene', 'binary glTF', () => void exportGlb()],
    ]),
}, 'Export')

const tabs = h('nav.tabs', { 'aria-label': 'Panels' }, ['graph', 'params', 'library'].map((tab) =>
  h('button', { dataset: { tab }, onclick: () => setTab(tab) }, tab === 'params' ? 'Parameters' : tab[0].toUpperCase() + tab.slice(1)),
))
const splitter = h('div.splitter', { title: 'Drag to resize', role: 'separator' })
const app = document.getElementById('app')!
app.append(
  h('header.topbar', [
    h('span.brand', { title: 'WURLD Studio' }, 'WURLD'),
    title,
    h('div.actions', [
      action('New', 'Start an empty graph', () => newGraph()),
      action('Open', 'Open a graph or story file', () => void openFile(), 'Ctrl+O'),
      action('Save', 'Save the graph as JSON', () => save(), 'Ctrl+S'),
      exportButton,
    ]),
    h('span.spacer'),
    cookStatus,
    h('button.round', { title: 'Keyboard shortcuts (?)', 'aria-label': 'Keyboard shortcuts', onclick: () => help() }, '?'),
  ]),
  h('aside.left', library.element),
  viewport.element,
  tabs,
  splitter,
  graph.element,
  h('aside.right', params.element),
  timeline.element,
  toasts,
  menu,
)

function setTab(tab: string) {
  document.body.dataset.tab = tab
  for (const button of tabs.children) button.classList.toggle('on', (button as HTMLElement).dataset.tab === tab)
}
setTab('graph')

function toast(message: string, bad = true) {
  const element = h('div.toast', { class: bad ? 'bad' : '', role: bad ? 'alert' : 'status' }, message)
  toasts.appendChild(element)
  setTimeout(() => element.remove(), bad ? 7000 : 3000)
}
window.addEventListener('wurld-toast', (event) => toast((event as CustomEvent).detail))

// The split between the viewport and the graph, kept between visits.
{
  const saved = Number(localStorage.getItem('wurld.split'))
  if (saved > 0.15 && saved < 0.85) app.style.setProperty('--split', String(saved))
  splitter.addEventListener('pointerdown', (event) => {
    splitter.setPointerCapture(event.pointerId)
    const move = (e: PointerEvent) => {
      const box = app.getBoundingClientRect()
      const top = viewport.element.getBoundingClientRect().top
      const room = box.bottom - top - timeline.element.offsetHeight
      const split = Math.min(0.85, Math.max(0.15, (e.clientY - top) / room))
      app.style.setProperty('--split', String(split))
      localStorage.setItem('wurld.split', String(split))
    }
    const up = () => {
      splitter.removeEventListener('pointermove', move)
      splitter.removeEventListener('pointerup', up)
    }
    splitter.addEventListener('pointermove', move)
    splitter.addEventListener('pointerup', up)
  })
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
  const error = store.cook.error
  const name = error?.top ?? error?.node
  if (name && store.doc.nodes[name]) {
    store.select([name])
    setTab('graph')
    graph.reveal(name)
  }
}

function showCook() {
  const { cook } = store
  cookStatus.classList.toggle('running', cook.running)
  cookStatus.classList.toggle('bad', !!cook.error && !cook.running)
  if (cook.running) cookStatus.textContent = 'Cooking…'
  else if (cook.error) cookStatus.textContent = cook.error.top ? `Error in ${cook.error.top}` : 'Error'
  else if (cook.number) cookStatus.textContent = `Cooked in ${duration(cook.ms / 1000)}`
  else cookStatus.textContent = engine ? 'Ready' : 'Starting…'
  cookStatus.title = cook.error ? cook.error.text || cook.error.message : cook.number ? `${cook.cooked} nodes cooked, ${cook.cached} from the cache.\n${cook.output}` : ''
}

store.on((changes) => {
  if (changes.has('doc') || changes.has('display')) requestCook()
  if (changes.has('cook')) showCook()
  if (changes.has('title')) {
    const name = store.doc.meta?.name || store.fileName.replace(/\.json$/, '')
    set(title, h('span.doc-name', name), h('span.doc-kind', store.doc.kind ?? 'graph'), store.dirty ? h('span.doc-dirty', { title: 'Changed since it was opened or saved' }, '●') : null)
    document.title = `${store.dirty ? '• ' : ''}${name} — WURLD Studio`
  }
  if (changes.has('doc') || changes.has('positions')) remember()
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
      const text = store.text()
      if (text.length < 1_500_000) localStorage.setItem('wurld.session', JSON.stringify({ fileName: store.fileName, text }))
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

async function openDoc(doc: GraphDoc, fileName: string) {
  if (!doc || typeof doc !== 'object' || typeof doc.nodes !== 'object') throw new Error('This is not a WURLD graph: it has no nodes.')
  if (store.story) await closeStory(false)
  const text = JSON.stringify(doc)
  try {
    await ensureData(text, doc.kind === 'place' && doc.meta?.id ? [doc.meta.id] : [])
  } catch (error) {
    toast(`Could not load data for this graph: ${(error as Error).message}`)
  }
  store.playing = false
  store.frame = 1
  graph.refit()
  store.load(doc, fileName)
  framedKey = `${fileName} ${Date.now()}`
  viewport.reset()
  sentText = JSON.stringify(store.doc)
  const opened = await engine?.open(sentText)
  if (opened && !opened.ok) toast(opened.error?.text ?? 'The engine could not open this graph.')
  store.emit('frame')
  requestCook(0)
}

async function openLibrary(entry: LibraryEntry) {
  try {
    const response = await fetch(`library/${entry.path}`)
    if (!response.ok) throw new Error(`${response.status} ${response.statusText}`)
    await openDoc(await response.json(), entry.path.split('/').slice(-2).join('-'))
  } catch (error) {
    toast(`Could not open ${entry.name}: ${(error as Error).message}`)
  }
}

function addAsset(entry: LibraryEntry) {
  const below = store.current ? store.doc.nodes[store.current]?.ui : undefined
  const names = Object.values(store.doc.nodes)
  const at: [number, number] = below ? [below[0] + 190, below[1]] : [Math.max(0, ...names.map((n) => n.ui?.[0] ?? 0)) + 190, 0]
  const name = store.addNode(`asset:${entry.id}`, names.length ? at : [0, 0])
  setTab('graph')
  graph.reveal(name)
  toast(`Added ${entry.name} as ${name}. Wire it into the graph, or press D to look at it.`, false)
}

function newGraph() {
  void openDoc({ wurld: 1, kind: 'graph', nodes: {}, output: '' }, 'untitled.json')
}

async function openFile() {
  const file = await pickFile('.json,application/json')
  if (!file) return
  try {
    const doc = JSON.parse(await file.text())
    if (Array.isArray(doc?.beats)) await startStory(JSON.stringify(doc), doc.beats.flatMap((b: { shots?: { place?: string }[] }) => (b.shots ?? []).map((s) => s.place ?? '')))
    else await openDoc(doc, file.name)
  } catch (error) {
    toast(`Could not open ${file.name}: ${(error as Error).message}`)
  }
}

function save() {
  const name = store.fileName.endsWith('.json') ? store.fileName : `${store.fileName}.json`
  download(name, store.text() + '\n', 'application/json')
  store.dirty = false
  store.emit('title')
}

async function exportObj() {
  try {
    download(store.fileName.replace(/\.json$/, '') + '.obj', await engine!.exportObj(), 'model/obj')
  } catch (error) {
    toast(`OBJ export: ${(error as Error).message}`)
  }
}

async function exportGlb() {
  try {
    download(store.fileName.replace(/\.json$/, '') + '.glb', (await engine!.exportGlb()) as Uint8Array<ArrayBuffer>, 'model/gltf-binary')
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
    copy.toBlob((blob) => blob && download(store.fileName.replace(/\.json$/, '') + '.png', blob, 'image/png'), 'image/png')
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
  ['Tab', 'Add a node (type to search, Enter to add)'],
  ['Drag from a port', 'Wire nodes; drop on empty space to add a node there'],
  ['Delete', 'Delete the selected nodes or wire'],
  ['D / O', 'Show the selected node / make it the output'],
  ['Enter or F2', 'Rename the selected node'],
  ['Arrows', 'Walk the graph along its wires'],
  ['F / Shift+F', 'Frame the selection / everything'],
  ['L', 'Tidy the layout'],
  ['Shift+drag', 'Select nodes in a box'],
  ['Ctrl+C / V / D', 'Copy, paste, duplicate nodes'],
  ['Ctrl+Z / Ctrl+Shift+Z', 'Undo / redo'],
  ['Space', 'Play or pause'],
  [', / .', 'Back / forward one frame'],
  ['Ctrl+S / Ctrl+O', 'Save / open a graph file'],
  ['/', 'Search the library'],
  ['[ / ]', 'Hide or show the library / the parameters'],
  ['Viewport', 'Drag to orbit, right-drag or Shift-drag to pan, wheel to dolly'],
  ['Numbers', 'Drag sideways to scrub; type =… for an expression'],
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
  const own = target.closest?.('.viewport canvas, .tl-track, .lib-list, .palette, .help, button, .menu')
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
  if (event.key === '[') return void document.body.classList.toggle('hide-left')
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
  store.emit('library')
  viewport.say('')

  // What to open: ?open=<library id or path>, else the last session, else an example.
  const wanted = query.get('open')
  const entry = wanted ? [...index.places, ...index.assets].find((e) => e.id === wanted || e.path === wanted) : undefined
  let restored = false
  if (!entry && !wanted && !query.has('fresh')) {
    try {
      const session = JSON.parse(localStorage.getItem('wurld.session') ?? 'null')
      if (session?.text) {
        await openDoc(JSON.parse(session.text), session.fileName ?? 'untitled.json')
        restored = true
      }
    } catch {
      localStorage.removeItem('wurld.session')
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
Object.assign(window, { wurld: { store, viewport, graph, timeline, snapshot, get engine() { return engine } } })

start().catch((error) => {
  console.error(error)
  viewport.say(`The studio could not start: ${(error as Error).message ?? error}`, true)
  store.cook.error = { kind: 'engine', message: String((error as Error).message ?? error), text: '' }
  showCook()
})
