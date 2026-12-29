// The studio's document and session state, and the edits that change it.
// The graph file (`doc`) is the source of truth: every edit goes through
// `Store.edit`, which records an undo step and tells listeners what changed.

import type {
  Camera,
  CookError,
  GraphDoc,
  GraphNode,
  LibraryIndex,
  NodeType,
  ParamDef,
  ParamValue,
  SceneInfo,
  StoryInfo,
} from './engine/types'
import { layout } from './layout'

export type Change =
  | 'doc' // the graph's structure or parameters
  | 'positions' // nodes moved in the editor
  | 'selection'
  | 'display'
  | 'cook' // a cook started, finished or failed
  | 'frame'
  | 'story'
  | 'library'
  | 'title'

export interface NodeCook {
  seconds: number
  summary: string
  /** The cook number this entry is from. Older than the latest means cached. */
  cook: number
}

export interface CookState {
  running: boolean
  number: number
  ms: number
  output: string
  cooked: number
  cached: number
  error: CookError | null
  scene: SceneInfo | null
}

type Listener = (changes: Set<Change>) => void

const HISTORY = 120

export class Store {
  doc: GraphDoc = { wurld: 1, nodes: {}, output: '' }
  /** File name the document was opened from or will be saved as. */
  fileName = 'untitled.js'
  dirty = false
  selection = new Set<string>()
  /** The wire selected in the editor, as `node input source`. */
  selectedWire: { node: string; input: string; source: string } | null = null
  /** Values of the graph's own parameters for this session. */
  overrides: Record<string, ParamValue> = {}
  frame = 1
  fps = 24
  seed = 0
  range: [number, number] = [1, 240]
  playing = false
  cook: CookState = { running: false, number: 0, ms: 0, output: '', cooked: 0, cached: 0, error: null, scene: null }
  nodeCook = new Map<string, NodeCook>()
  types = new Map<string, NodeType>()
  library: LibraryIndex = { assets: [], places: [], stories: [], data: [] }
  story: StoryInfo | null = null
  storyTime = 0
  storyShot = ''
  storyCamera: Camera | null = null
  captions: string[] = []
  fade = 0

  /** The script that makes the graph: the source of truth when `readOnly`. */
  script = ''
  /** The script's path, as its imports see it (a library path, or a bare file name). */
  scriptPath = 'untitled.js'
  /** What is wrong with the script, if it did not make a graph. */
  scriptError: { file: string; line: number; column: number; message: string } | null = null
  /** For each node, the script line that made it. */
  lines: Record<string, { file: string; line: number; column: number }> = {}
  /** True while a script makes the graph: the graph is then an inspector, not an editor. */
  readOnly = true
  /** The node on show in the viewport, when it is not the script's own choice. */
  shown: string | null = null
  /** Called when an edit of a read-only graph is refused. */
  onRefuse: () => void = () => {}

  private listeners: Listener[] = []
  private pending = new Set<Change>()
  private flushing = false
  private undoStack: string[] = []
  private redoStack: string[] = []

  on(listener: Listener) {
    this.listeners.push(listener)
  }

  /** Tells listeners something changed. Notifications are batched per task. */
  emit(...changes: Change[]) {
    for (const change of changes) this.pending.add(change)
    if (this.flushing) return
    this.flushing = true
    queueMicrotask(() => {
      this.flushing = false
      const changes = this.pending
      this.pending = new Set()
      for (const listener of this.listeners) listener(changes)
    })
  }

  // ---- document ---------------------------------------------------------

  /** The node the viewport shows: the display flag, or the output. */
  get display(): string {
    const name = this.shown ?? this.doc.display
    return name && this.doc.nodes[name] ? name : this.doc.output
  }

  typeOf(node: GraphNode | undefined): NodeType | undefined {
    return node ? this.types.get(node.type) : undefined
  }

  load(doc: GraphDoc, fileName: string) {
    this.doc = doc
    this.fileName = fileName
    this.dirty = false
    this.selection.clear()
    this.shown = null
    this.selectedWire = null
    this.overrides = {}
    this.nodeCook.clear()
    this.undoStack = []
    this.redoStack = []
    this.cook = { ...this.cook, error: null, scene: null, output: '' }
    layout(this.doc, this.types)
    this.emit('doc', 'selection', 'display', 'title', 'cook')
  }

  /**
   * Replaces the graph with what the script now makes. Selection, parameter
   * overrides and node positions carry over by name.
   */
  setDoc(doc: GraphDoc, lines: Store['lines']) {
    for (const [name, node] of Object.entries(doc.nodes)) {
      const before = this.doc.nodes[name]?.ui
      if (before && !node.ui) node.ui = before
    }
    const changed = JSON.stringify(doc) !== JSON.stringify(this.doc)
    this.doc = doc
    this.lines = lines
    for (const name of [...this.selection]) if (!doc.nodes[name]) this.selection.delete(name)
    if (this.shown && !doc.nodes[this.shown]) this.shown = null
    for (const name of [...this.nodeCook.keys()]) if (!doc.nodes[name]) this.nodeCook.delete(name)
    this.selectedWire = null
    layout(this.doc, this.types)
    if (changed) this.emit('doc', 'selection', 'display', 'title')
  }

  /** The document as file text, with editor positions. */
  text(): string {
    return JSON.stringify(this.doc, null, 2)
  }

  /**
   * Changes the document. `label` names the undo step; successive edits with
   * the same `merge` key (a slider being dragged) share one step.
   */
  edit(change: (doc: GraphDoc) => void, options: { merge?: string; positions?: boolean } = {}) {
    // A graph made by a script is changed in the script. Moving nodes about is still allowed.
    if (this.readOnly && !options.positions) return this.onRefuse()
    const before = JSON.stringify(this.doc)
    change(this.doc)
    if (JSON.stringify(this.doc) === before) return
    const merged = options.merge !== undefined && options.merge === this.lastMerge && Date.now() - this.lastEdit < 1500
    if (!merged) {
      this.undoStack.push(before)
      if (this.undoStack.length > HISTORY) this.undoStack.shift()
    }
    this.lastMerge = options.merge
    this.lastEdit = Date.now()
    this.redoStack = []
    this.dirty = true
    this.emit(options.positions ? 'positions' : 'doc', 'title')
  }
  private lastMerge: string | undefined
  private lastEdit = 0

  undo() {
    if (this.readOnly) return
    this.step(this.undoStack, this.redoStack)
  }
  redo() {
    if (this.readOnly) return
    this.step(this.redoStack, this.undoStack)
  }
  private step(from: string[], to: string[]) {
    const text = from.pop()
    if (text === undefined) return
    to.push(JSON.stringify(this.doc))
    this.doc = JSON.parse(text)
    this.lastMerge = undefined
    for (const name of [...this.selection]) if (!this.doc.nodes[name]) this.selection.delete(name)
    this.selectedWire = null
    this.dirty = true
    this.emit('doc', 'selection', 'display', 'title')
  }

  // ---- selection --------------------------------------------------------

  select(names: string[], add = false) {
    if (!add) this.selection.clear()
    for (const name of names) this.selection.add(name)
    this.selectedWire = null
    this.emit('selection')
  }

  toggle(name: string) {
    if (!this.selection.delete(name)) this.selection.add(name)
    this.selectedWire = null
    this.emit('selection')
  }

  /** The one selected node, if exactly one is. */
  get current(): string | null {
    return this.selection.size === 1 ? [...this.selection][0] : null
  }

  // ---- edits ------------------------------------------------------------

  uniqueName(base: string): string {
    const clean = base.replace(/^asset:/, '').split('/').pop()!.replace(/[^A-Za-z0-9_-]+/g, '_') || 'node'
    if (!this.doc.nodes[clean]) return clean
    for (let i = 2; ; i++) if (!this.doc.nodes[`${clean}${i}`]) return `${clean}${i}`
  }

  addNode(type: string, at: [number, number], wireFrom?: string): string {
    if (this.readOnly) {
      this.onRefuse()
      return this.current ?? this.doc.output
    }
    const name = this.uniqueName(type)
    this.edit((doc) => {
      const node: GraphNode = { type, ui: [Math.round(at[0]), Math.round(at[1])] }
      const def = this.types.get(type)
      if (wireFrom && doc.nodes[wireFrom] && def?.inputs.length) node.inputs = { [def.inputs[0].name]: wireFrom }
      doc.nodes[name] = node
      if (!doc.output) doc.output = name
    })
    this.select([name])
    return name
  }

  deleteNodes(names: string[]) {
    if (!names.length) return
    const gone = new Set(names)
    this.edit((doc) => {
      for (const name of gone) delete doc.nodes[name]
      for (const node of Object.values(doc.nodes)) {
        for (const [input, wire] of Object.entries(node.inputs ?? {})) {
          const kept = (Array.isArray(wire) ? wire : [wire]).filter((source) => !gone.has(source))
          setWire(node, input, kept, Array.isArray(wire))
        }
      }
      if (doc.display && gone.has(doc.display)) delete doc.display
    })
    for (const name of gone) this.selection.delete(name)
    this.emit('selection', 'display')
  }

  /** Wires `source` into `node.input`. Multi inputs gain a wire; others are replaced. */
  connect(source: string, nodeName: string, input: string) {
    if (source === nodeName || this.dependsOn(source, nodeName)) return false
    const multi = this.typeOf(this.doc.nodes[nodeName])?.inputs.find((i) => i.name === input)?.kind === 'multi'
    this.edit((doc) => {
      const node = doc.nodes[nodeName]
      const wire = node.inputs?.[input]
      const sources = wire === undefined ? [] : Array.isArray(wire) ? wire : [wire]
      if (multi) {
        if (!sources.includes(source)) setWire(node, input, [...sources, source], true)
      } else {
        setWire(node, input, [source], false)
      }
    })
    return true
  }

  disconnect(nodeName: string, input: string, source: string) {
    this.edit((doc) => {
      const node = doc.nodes[nodeName]
      const wire = node?.inputs?.[input]
      if (wire === undefined) return
      const kept = (Array.isArray(wire) ? wire : [wire]).filter((s) => s !== source)
      setWire(node, input, kept, Array.isArray(wire))
    })
    this.selectedWire = null
    this.emit('selection')
  }

  /** Does `node` read `target`, directly or through other nodes? */
  dependsOn(nodeName: string, target: string): boolean {
    const seen = new Set<string>()
    const walk = (name: string): boolean => {
      if (name === target) return true
      if (seen.has(name)) return false
      seen.add(name)
      return sourcesOf(this.doc.nodes[name]).some(walk)
    }
    return sourcesOf(this.doc.nodes[nodeName]).some(walk)
  }

  rename(from: string, to: string): string | null {
    to = to.trim()
    if (!to || to === from) return null
    if (!/^[A-Za-z_][A-Za-z0-9_-]*$/.test(to)) return 'Names are letters, digits, _ and -, and do not start with a digit.'
    if (this.doc.nodes[to]) return `There is already a node called ${to}.`
    this.edit((doc) => {
      const nodes: Record<string, GraphNode> = {}
      for (const [name, node] of Object.entries(doc.nodes)) {
        for (const [input, wire] of Object.entries(node.inputs ?? {})) {
          if (Array.isArray(wire)) node.inputs![input] = wire.map((s) => (s === from ? to : s))
          else if (wire === from) node.inputs![input] = to
        }
        nodes[name === from ? to : name] = node
      }
      doc.nodes = nodes
      if (doc.output === from) doc.output = to
      if (doc.display === from) doc.display = to
    })
    const cooked = this.nodeCook.get(from)
    if (cooked) this.nodeCook.set(to, cooked)
    this.selection.delete(from)
    this.selection.add(to)
    this.emit('selection', 'display')
    return null
  }

  setParam(nodeName: string, def: ParamDef, value: ParamValue | undefined) {
    this.edit(
      (doc) => {
        const node = doc.nodes[nodeName]
        if (!node) return
        const params = { ...(node.params ?? {}) }
        if (value === undefined || same(value, def.default)) delete params[def.name]
        else params[def.name] = value
        if (Object.keys(params).length) node.params = params
        else delete node.params
      },
      { merge: `${nodeName}.${def.name}` },
    )
  }

  setDisplay(name: string) {
    // Looking at a node of a script's graph is a matter for the session, not the script.
    if (this.readOnly) {
      this.shown = name === this.doc.output ? null : name
      return this.emit('display')
    }
    this.edit((doc) => {
      if (name === doc.output) delete doc.display
      else doc.display = name
    })
    this.emit('display')
  }

  setOutput(name: string) {
    this.edit((doc) => {
      doc.output = name
      if (doc.display === name) delete doc.display
    })
    this.emit('display')
  }

  setOverride(name: string, value: ParamValue | undefined) {
    if (value === undefined) delete this.overrides[name]
    else this.overrides[name] = value
    this.emit('doc')
  }
}

function setWire(node: GraphNode, input: string, sources: string[], many: boolean) {
  const inputs = { ...(node.inputs ?? {}) }
  if (!sources.length) delete inputs[input]
  else inputs[input] = many || sources.length > 1 ? sources : sources[0]
  if (Object.keys(inputs).length) node.inputs = inputs
  else delete node.inputs
}

export function sourcesOf(node: GraphNode | undefined): string[] {
  if (!node?.inputs) return []
  return Object.values(node.inputs).flatMap((wire) => (Array.isArray(wire) ? wire : [wire]))
}

export function same(a: ParamValue, b: ParamValue): boolean {
  return JSON.stringify(a) === JSON.stringify(b)
}

export const isExpression = (value: ParamValue | undefined): value is string =>
  typeof value === 'string' && value.startsWith('=')
