// The node graph editor. Data flows downward: inputs are on a node's top
// edge and its output on the bottom, as in Houdini. Nodes are DOM elements
// in a panned and zoomed layer; wires are SVG paths drawn beneath them.

import type { GraphNode, InputDef, NodeType } from '../engine/types'
import { NODE_H, NODE_W, layout } from '../layout'
import type { Store } from '../state'
import { clamp, clear, duration, h, svg } from './dom'
import { closePalette, openPalette } from './palette'

const HUES: Record<string, number> = {}
function hue(category: string): number {
  if (HUES[category] === undefined) {
    let x = 7
    for (const c of category) x = (x * 31 + c.charCodeAt(0)) % 360
    HUES[category] = x
  }
  return HUES[category]
}

interface Port {
  name: string
  def?: InputDef
}

/** The inputs to draw on a node: its schema's, then any the file wires besides. */
function portsOf(node: GraphNode, type: NodeType | undefined): Port[] {
  const ports: Port[] = (type?.inputs ?? []).map((def) => ({ name: def.name, def }))
  for (const name of Object.keys(node.inputs ?? {})) if (!ports.some((p) => p.name === name)) ports.push({ name })
  return ports
}

type Drag =
  | { kind: 'pan'; x: number; y: number; moved: boolean }
  | { kind: 'box'; x0: number; y0: number; add: boolean }
  | { kind: 'nodes'; x: number; y: number; start: Map<string, [number, number]>; moved: boolean; name: string; shift: boolean }
  | { kind: 'wire'; from: string; x: number; y: number }
  | { kind: 'wire-back'; node: string; input: string; x: number; y: number }

export class GraphEditor {
  readonly element: HTMLElement
  private world: HTMLElement
  private wires: SVGSVGElement
  private rubber: SVGPathElement
  private box: HTMLElement
  private empty: HTMLElement
  private nodes = new Map<string, HTMLElement>()
  private pan: [number, number] = [0, 0]
  private zoom = 1
  private drag: Drag | null = null
  private pointers = new Map<number, { x: number; y: number }>()
  private pinch = 0
  private cursor: [number, number] = [0, 0]
  private fitted = false
  private clipboard: Record<string, GraphNode> | null = null

  constructor(private store: Store) {
    this.wires = svg('svg', { class: 'wires' })
    this.rubber = svg('path', { class: 'wire rubber' })
    this.world = h('div.graph-world', [this.wires as unknown as Node])
    this.box = h('div.graph-box')
    this.empty = h('div.graph-empty', [
      h('p', 'This graph is empty.'),
      h('p', [h('kbd', 'Tab'), ' or double-click to add a node. Pick a place or an asset from the library to start from.']),
    ])
    this.element = h('div.graph', { tabIndex: 0, 'aria-label': 'Node graph' }, [
      this.world,
      this.box,
      this.empty,
      h('div.graph-tools', [
        h('button.ghost', { title: 'Add a node (Tab)', onclick: (e: MouseEvent) => this.add(e.clientX, e.clientY + 18) }, '+ Node'),
        h('button.ghost', { title: 'Frame all nodes (F)', onclick: () => this.fit() }, 'Fit'),
        h('button.ghost', { title: 'Lay the graph out again (L)', onclick: () => this.relayout() }, 'Tidy'),
      ]),
    ])
    this.bind()
    store.on((changes) => {
      if (changes.has('doc') || changes.has('display')) this.render()
      else if (changes.has('positions')) this.place()
      else if (changes.has('selection') || changes.has('cook')) this.decorate()
    })
    new ResizeObserver(() => {
      if (!this.fitted && this.element.clientWidth > 0) this.fit(undefined, true)
    }).observe(this.element)
  }

  // ---- geometry -----------------------------------------------------------

  private at(name: string): [number, number] {
    return this.store.doc.nodes[name]?.ui ?? [0, 0]
  }

  private inPort(name: string, input: string): [number, number] {
    const node = this.store.doc.nodes[name]
    const ports = portsOf(node, this.store.typeOf(node))
    const index = Math.max(0, ports.findIndex((p) => p.name === input))
    const [x, y] = this.at(name)
    return [x + (NODE_W * (index + 1)) / (ports.length + 1), y]
  }

  private outPort(name: string): [number, number] {
    const [x, y] = this.at(name)
    return [x + NODE_W / 2, y + NODE_H]
  }

  /** Page coordinates to graph coordinates. */
  private local(clientX: number, clientY: number): [number, number] {
    const box = this.element.getBoundingClientRect()
    return [(clientX - box.left - this.pan[0]) / this.zoom, (clientY - box.top - this.pan[1]) / this.zoom]
  }

  private transform() {
    this.world.style.transform = `translate(${this.pan[0]}px, ${this.pan[1]}px) scale(${this.zoom})`
    this.element.style.setProperty('--grid', `${24 * this.zoom}px`)
    this.element.style.backgroundPosition = `${this.pan[0]}px ${this.pan[1]}px`
    this.element.classList.toggle('far', this.zoom < 0.45)
  }

  fit(names?: string[], legible = false) {
    const all = names?.length ? names : Object.keys(this.store.doc.nodes)
    const width = this.element.clientWidth
    const height = this.element.clientHeight
    if (!width || !height) return
    this.fitted = true
    if (!all.length) {
      this.pan = [width / 2, height / 2]
      this.zoom = 1
      return this.transform()
    }
    let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity]
    for (const name of all) {
      const [x, y] = this.at(name)
      x0 = Math.min(x0, x)
      y0 = Math.min(y0, y)
      x1 = Math.max(x1, x + NODE_W)
      y1 = Math.max(y1, y + NODE_H)
    }
    const margin = 48
    this.zoom = clamp(Math.min((width - margin * 2) / (x1 - x0), (height - margin * 2) / (y1 - y0)), 0.08, 1.25)
    this.pan = [width / 2 - ((x0 + x1) / 2) * this.zoom, height / 2 - ((y0 + y1) / 2) * this.zoom]
    // A graph too big to read whole opens on its output instead; F shows it all.
    const output = this.store.doc.nodes[this.store.display]
    if (legible && this.zoom < 0.42 && output?.ui) {
      this.zoom = 0.42
      this.pan = [width / 2 - (output.ui[0] + NODE_W / 2) * this.zoom, height * 0.8 - output.ui[1] * this.zoom]
    }
    this.transform()
  }

  /** Scrolls a node into view without changing the zoom more than needed. */
  reveal(name: string) {
    if (!this.store.doc.nodes[name]) return
    const [x, y] = this.at(name)
    const width = this.element.clientWidth
    const height = this.element.clientHeight
    if (this.zoom < 0.5) this.zoom = 0.8
    const sx = x * this.zoom + this.pan[0]
    const sy = y * this.zoom + this.pan[1]
    if (sx < 20 || sy < 20 || sx > width - NODE_W * this.zoom - 20 || sy > height - NODE_H * this.zoom - 20) {
      this.pan = [width / 2 - (x + NODE_W / 2) * this.zoom, height / 2 - (y + NODE_H / 2) * this.zoom]
    }
    this.transform()
  }

  /** Frames the whole graph the next time it is drawn: for a newly opened document. */
  refit() {
    this.fitted = false
  }

  relayout() {
    this.store.edit((doc) => {
      for (const node of Object.values(doc.nodes)) delete node.ui
      layout(doc)
    })
    this.fit()
  }

  // ---- drawing ------------------------------------------------------------

  render() {
    const { doc } = this.store
    layout(doc)
    for (const element of this.nodes.values()) element.remove()
    this.nodes.clear()
    for (const [name, node] of Object.entries(doc.nodes)) {
      const type = this.store.typeOf(node)
      const ports = portsOf(node, type)
      const element = h('div.node', { dataset: { name }, style: { '--hue': String(hue(type?.category ?? 'unknown')) } as never }, [
        ports.map((port, i) =>
          h('span.port.in', {
            dataset: { input: port.name },
            class: [port.def?.kind === 'multi' ? 'multi' : '', port.def?.kind === 'optional' ? 'optional' : '', node.inputs?.[port.name] ? 'wired' : ''].join(' '),
            style: { left: `${(100 * (i + 1)) / (ports.length + 1)}%` },
            title: `${port.name}${port.def ? `: ${port.def.type}${port.def.kind === 'multi' ? ' (any number)' : port.def.kind === 'optional' ? ' (optional)' : ''}` : ' (not an input of this node type)'}`,
          }),
        ),
        h('span.node-name', name),
        h('span.node-type', node.type.replace(/^asset:/, '◆ ')),
        h('span.node-flag', { title: 'Show this node in the viewport (D)', dataset: { flag: '1' } }),
        h('span.node-time'),
        h('span.node-error'),
        h('span.port.out', { title: type ? `output: ${type.output}` : 'output' }),
      ])
      element.style.setProperty('--hue', String(hue(type?.category ?? 'unknown')))
      if (!type) element.classList.add('unknown')
      if (node.note) element.title = node.note
      this.nodes.set(name, element)
      this.world.appendChild(element)
    }
    this.empty.classList.toggle('show', !this.nodes.size)
    this.place()
    this.decorate()
    if (!this.fitted) this.fit(undefined, true)
  }

  /** Moves node elements to their positions and redraws the wires. */
  private place() {
    for (const [name, element] of this.nodes) {
      const [x, y] = this.at(name)
      element.style.left = `${x}px`
      element.style.top = `${y}px`
    }
    this.drawWires()
  }

  private static curve(a: [number, number], b: [number, number]): string {
    const bend = Math.max(22, Math.min(120, Math.abs(b[1] - a[1]) * 0.5 + Math.abs(b[0] - a[0]) * 0.12))
    return `M${a[0]},${a[1]} C${a[0]},${a[1] + bend} ${b[0]},${b[1] - bend} ${b[0]},${b[1]}`
  }

  private drawWires() {
    clear(this.wires)
    const { doc, selectedWire } = this.store
    for (const [name, node] of Object.entries(doc.nodes)) {
      for (const [input, wire] of Object.entries(node.inputs ?? {})) {
        for (const source of Array.isArray(wire) ? wire : [wire]) {
          if (!doc.nodes[source]) continue
          const d = GraphEditor.curve(this.outPort(source), this.inPort(name, input))
          const chosen = selectedWire?.node === name && selectedWire.input === input && selectedWire.source === source
          const lit = this.store.selection.has(name) || this.store.selection.has(source)
          this.wires.appendChild(svg('path', { class: `wire${chosen ? ' chosen' : lit ? ' lit' : ''}`, d }))
          const hit = svg('path', { class: 'wire-hit', d })
          hit.dataset.node = name
          hit.dataset.input = input
          hit.dataset.source = source
          this.wires.appendChild(hit)
        }
      }
    }
    this.wires.appendChild(this.rubber)
  }

  /** Updates what does not change the layout: selection, flags, times, errors. */
  private decorate() {
    const { store } = this
    const error = store.cook.error
    for (const [name, element] of this.nodes) {
      element.classList.toggle('selected', store.selection.has(name))
      element.classList.toggle('display', store.display === name)
      element.classList.toggle('output', store.doc.output === name)
      const bad = !!error && (error.top === name || (!error.top && error.node === name))
      element.classList.toggle('error', bad)
      const cooked = store.nodeCook.get(name)
      const time = element.querySelector('.node-time') as HTMLElement
      time.textContent = cooked ? duration(cooked.seconds) : ''
      time.title = cooked ? cooked.summary : ''
      time.classList.toggle('fresh', !!cooked && cooked.cook === store.cook.number)
      time.classList.toggle('slow', !!cooked && cooked.seconds > 0.25)
      ;(element.querySelector('.node-error') as HTMLElement).textContent = bad ? error!.message : ''
    }
    this.drawWires()
  }

  // ---- interaction --------------------------------------------------------

  /** Opens the add-node search. A dragged wire, if any, is joined to the new node. */
  add(clientX?: number, clientY?: number, wireFrom?: string) {
    const box = this.element.getBoundingClientRect()
    const x = clientX ?? box.left + this.cursor[0]
    const y = clientY ?? box.top + this.cursor[1]
    const from = wireFrom ?? (this.store.current && !clientX ? this.store.current : undefined)
    openPalette({
      types: [...this.store.types.values()],
      x,
      y,
      onPick: (type) => {
        const [gx, gy] = this.local(x, y)
        let at: [number, number] = [gx - NODE_W / 2, gy - NODE_H / 2]
        const source = from && this.store.doc.nodes[from] ? from : undefined
        // With a node selected and no place pointed at, put the new one below it.
        if (source && !wireFrom && clientX === undefined) {
          const [sx, sy] = this.at(source)
          at = [sx, sy + NODE_H + 44]
        }
        const name = this.store.addNode(type.name, at, source)
        this.reveal(name)
        this.element.focus({ preventScroll: true })
      },
      onClose: () => this.element.focus({ preventScroll: true }),
    })
  }

  private target(event: Event) {
    const element = event.target as HTMLElement
    const node = element.closest?.('.node') as HTMLElement | null
    return {
      node: node?.dataset.name,
      input: (element.closest?.('.port.in') as HTMLElement | null)?.dataset.input,
      out: !!element.closest?.('.port.out'),
      flag: !!element.closest?.('.node-flag'),
      wire: element.classList?.contains('wire-hit') ? (element as unknown as SVGElement).dataset : null,
    }
  }

  private bind() {
    const el = this.element
    el.addEventListener('contextmenu', (event) => event.preventDefault())

    el.addEventListener('pointerdown', (event) => {
      if ((event.target as HTMLElement).closest('.graph-tools, input')) return
      closePalette()
      el.focus({ preventScroll: true })
      el.setPointerCapture(event.pointerId)
      this.pointers.set(event.pointerId, { x: event.clientX, y: event.clientY })
      if (this.pointers.size === 2) {
        const [a, b] = [...this.pointers.values()]
        this.pinch = Math.hypot(a.x - b.x, a.y - b.y)
        this.drag = { kind: 'pan', x: event.clientX, y: event.clientY, moved: true }
        this.rubber.setAttribute('d', '')
        return
      }
      const hit = this.target(event)
      const { store } = this
      if (event.button === 1 || event.button === 2 || (!hit.node && !hit.wire && !event.shiftKey)) {
        this.drag = { kind: 'pan', x: event.clientX, y: event.clientY, moved: false }
      } else if (hit.wire) {
        store.selection.clear()
        store.selectedWire = { node: hit.wire.node!, input: hit.wire.input!, source: hit.wire.source! }
        store.emit('selection')
      } else if (hit.node && hit.flag) {
        store.setDisplay(hit.node)
      } else if (hit.node && hit.out) {
        this.drag = { kind: 'wire', from: hit.node, x: event.clientX, y: event.clientY }
      } else if (hit.node && hit.input) {
        const wire = store.doc.nodes[hit.node].inputs?.[hit.input]
        const sources = wire === undefined ? [] : Array.isArray(wire) ? wire : [wire]
        if (sources.length) {
          // Pull the newest wire off the input and carry on dragging it.
          const source = sources[sources.length - 1]
          store.disconnect(hit.node, hit.input, source)
          this.drag = { kind: 'wire', from: source, x: event.clientX, y: event.clientY }
        } else {
          this.drag = { kind: 'wire-back', node: hit.node, input: hit.input, x: event.clientX, y: event.clientY }
        }
      } else if (hit.node) {
        if (!store.selection.has(hit.node)) {
          if (event.shiftKey) store.toggle(hit.node)
          else store.select([hit.node])
        }
        const start = new Map<string, [number, number]>()
        for (const name of store.selection) start.set(name, [...this.at(name)] as [number, number])
        this.drag = { kind: 'nodes', x: event.clientX, y: event.clientY, start, moved: false, name: hit.node, shift: event.shiftKey }
      } else {
        const [x0, y0] = [event.clientX, event.clientY]
        this.drag = { kind: 'box', x0, y0, add: true }
      }
      event.preventDefault()
    })

    el.addEventListener('pointermove', (event) => {
      const box = el.getBoundingClientRect()
      this.cursor = [event.clientX - box.left, event.clientY - box.top]
      const last = this.pointers.get(event.pointerId)
      if (!last || !this.drag) return
      this.pointers.set(event.pointerId, { x: event.clientX, y: event.clientY })
      const drag = this.drag
      if (this.pointers.size === 2) {
        const [a, b] = [...this.pointers.values()]
        const spread = Math.hypot(a.x - b.x, a.y - b.y)
        if (this.pinch > 0 && spread > 0) this.zoomAt((a.x + b.x) / 2, (a.y + b.y) / 2, spread / this.pinch)
        this.pinch = spread
        this.pan[0] += (event.clientX - last.x) / 2
        this.pan[1] += (event.clientY - last.y) / 2
        return this.transform()
      }
      if (drag.kind === 'pan') {
        this.pan[0] += event.clientX - drag.x
        this.pan[1] += event.clientY - drag.y
        if (Math.abs(event.clientX - drag.x) + Math.abs(event.clientY - drag.y) > 0) drag.moved = true
        drag.x = event.clientX
        drag.y = event.clientY
        this.transform()
      } else if (drag.kind === 'nodes') {
        const dx = (event.clientX - drag.x) / this.zoom
        const dy = (event.clientY - drag.y) / this.zoom
        if (!drag.moved && Math.hypot(dx, dy) * this.zoom < 3) return
        drag.moved = true
        // Positions change in place while dragging; the edit is recorded on release.
        for (const [name, [x, y]] of drag.start) {
          const node = this.store.doc.nodes[name]
          if (node) node.ui = [Math.round(x + dx), Math.round(y + dy)]
        }
        this.place()
      } else if (drag.kind === 'wire' || drag.kind === 'wire-back') {
        const to = this.local(event.clientX, event.clientY)
        const d = drag.kind === 'wire' ? GraphEditor.curve(this.outPort(drag.from), to) : GraphEditor.curve(to, this.inPort(drag.node, drag.input))
        this.rubber.setAttribute('d', d)
        el.classList.add('wiring')
      } else if (drag.kind === 'box') {
        const x = Math.min(drag.x0, event.clientX) - box.left
        const y = Math.min(drag.y0, event.clientY) - box.top
        Object.assign(this.box.style, {
          display: 'block',
          left: `${x}px`,
          top: `${y}px`,
          width: `${Math.abs(event.clientX - drag.x0)}px`,
          height: `${Math.abs(event.clientY - drag.y0)}px`,
        })
      }
    })

    const up = (event: PointerEvent) => {
      this.pointers.delete(event.pointerId)
      this.pinch = 0
      const drag = this.drag
      if (this.pointers.size || !drag) return
      this.drag = null
      this.rubber.setAttribute('d', '')
      el.classList.remove('wiring')
      const { store } = this
      const under = document.elementFromPoint(event.clientX, event.clientY)
      const hit = under ? this.target({ target: under } as unknown as Event) : { node: undefined, input: undefined, out: false, flag: false, wire: null }
      if (drag.kind === 'pan') {
        if (!drag.moved && event.button === 0) store.select([])
      } else if (drag.kind === 'nodes') {
        if (drag.moved) {
          const end = new Map<string, [number, number]>()
          for (const name of drag.start.keys()) end.set(name, [...this.at(name)] as [number, number])
          // Put the start back, then record the move as one undoable edit.
          for (const [name, ui] of drag.start) if (store.doc.nodes[name]) store.doc.nodes[name].ui = ui
          store.edit((doc) => {
            for (const [name, ui] of end) if (doc.nodes[name]) doc.nodes[name].ui = ui
          }, { positions: true })
        } else if (drag.shift) {
          // A shift-click on a selected node that did not drag takes it out.
        } else {
          store.select([drag.name])
        }
      } else if (drag.kind === 'wire') {
        if (hit.node && hit.node !== drag.from) {
          const node = store.doc.nodes[hit.node]
          const ports = portsOf(node, store.typeOf(node))
          // On a port: that input. On the body: the first free input, else the first.
          const input = hit.input ?? (ports.find((p) => !node.inputs?.[p.name]) ?? ports.find((p) => p.def?.kind === 'multi') ?? ports[0])?.name
          if (input) store.connect(drag.from, hit.node, input)
        } else if (!hit.node && Math.hypot(event.clientX - drag.x, event.clientY - drag.y) > 24) {
          this.add(event.clientX, event.clientY, drag.from)
        }
      } else if (drag.kind === 'wire-back') {
        if (hit.node && hit.node !== drag.node) store.connect(hit.node, drag.node, drag.input)
      } else if (drag.kind === 'box') {
        this.box.style.display = 'none'
        const a = this.local(Math.min(drag.x0, event.clientX), Math.min(drag.y0, event.clientY))
        const b = this.local(Math.max(drag.x0, event.clientX), Math.max(drag.y0, event.clientY))
        const inside = Object.keys(store.doc.nodes).filter((name) => {
          const [x, y] = this.at(name)
          return x + NODE_W > a[0] && x < b[0] && y + NODE_H > a[1] && y < b[1]
        })
        store.select(inside, true)
      }
    }
    el.addEventListener('pointerup', up)
    el.addEventListener('pointercancel', up)

    el.addEventListener('dblclick', (event) => {
      if ((event.target as HTMLElement).closest('.graph-tools')) return
      const hit = this.target(event)
      if (hit.node) this.renameInline(hit.node)
      else this.add(event.clientX, event.clientY)
    })

    el.addEventListener(
      'wheel',
      (event) => {
        event.preventDefault()
        this.zoomAt(event.clientX, event.clientY, Math.exp(-clamp(event.deltaY, -240, 240) * (event.ctrlKey ? 0.012 : 0.0022)))
      },
      { passive: false },
    )

    el.addEventListener('keydown', (event) => this.key(event))
  }

  private zoomAt(clientX: number, clientY: number, factor: number) {
    const box = this.element.getBoundingClientRect()
    const x = clientX - box.left
    const y = clientY - box.top
    const zoom = clamp(this.zoom * factor, 0.08, 2.5)
    const k = zoom / this.zoom
    this.pan = [x - (x - this.pan[0]) * k, y - (y - this.pan[1]) * k]
    this.zoom = zoom
    this.transform()
  }

  /** Handles a key. Returns true if it was used. */
  key(event: KeyboardEvent): boolean {
    if ((event.target as HTMLElement).tagName === 'INPUT') return false
    const { store } = this
    const mod = event.ctrlKey || event.metaKey
    const selected = [...store.selection]
    let used = true
    if (event.key === 'Tab' && !mod) this.add()
    else if (event.key === 'Delete' || event.key === 'Backspace') {
      if (store.selectedWire) store.disconnect(store.selectedWire.node, store.selectedWire.input, store.selectedWire.source)
      else store.deleteNodes(selected)
    } else if (mod && event.key.toLowerCase() === 'a') store.select(Object.keys(store.doc.nodes))
    else if (mod && event.key.toLowerCase() === 'c') this.copy()
    else if (mod && event.key.toLowerCase() === 'v') this.paste()
    else if (mod && event.key.toLowerCase() === 'd') {
      this.copy()
      this.paste()
    } else if (mod) used = false
    else if (event.key === 'f' || event.key === 'F') this.fit(event.shiftKey ? undefined : selected)
    else if (event.key === 'l' || event.key === 'L') this.relayout()
    else if ((event.key === 'd' || event.key === 'D') && store.current) store.setDisplay(store.current)
    else if ((event.key === 'o' || event.key === 'O') && store.current) store.setOutput(store.current)
    else if ((event.key === 'F2' || event.key === 'Enter') && store.current) this.renameInline(store.current)
    else if (event.key === 'Escape') store.select([])
    else if (event.key.startsWith('Arrow')) this.walk(event.key)
    else used = false
    if (used) event.preventDefault()
    return used
  }

  /** Moves the selection along the wires (up, down) or across a row (left, right). */
  private walk(key: string) {
    const { store } = this
    const from = store.current ?? store.display
    const node = store.doc.nodes[from]
    if (!node) return
    if (!store.current) {
      store.select([from])
      return this.reveal(from)
    }
    const [x, y] = this.at(from)
    let candidates: string[] = []
    if (key === 'ArrowUp') candidates = Object.values(node.inputs ?? {}).flatMap((w) => (Array.isArray(w) ? w : [w]))
    else if (key === 'ArrowDown')
      candidates = Object.entries(store.doc.nodes)
        .filter(([, n]) => Object.values(n.inputs ?? {}).some((w) => (Array.isArray(w) ? w.includes(from) : w === from)))
        .map(([name]) => name)
    else {
      const side = key === 'ArrowLeft' ? -1 : 1
      candidates = Object.keys(store.doc.nodes).filter((name) => {
        const [nx, ny] = this.at(name)
        return name !== from && Math.abs(ny - y) < NODE_H && (nx - x) * side > 0
      })
    }
    candidates = candidates.filter((name) => store.doc.nodes[name])
    if (!candidates.length) return
    candidates.sort((a, b) => Math.hypot(this.at(a)[0] - x, this.at(a)[1] - y) - Math.hypot(this.at(b)[0] - x, this.at(b)[1] - y))
    store.select([candidates[0]])
    this.reveal(candidates[0])
  }

  private copy() {
    const { store } = this
    if (!store.selection.size) return
    this.clipboard = {}
    for (const name of store.selection) this.clipboard[name] = structuredClone(store.doc.nodes[name])
  }

  private paste() {
    const { store } = this
    if (!this.clipboard) return
    const names = new Map<string, string>()
    const taken = new Set(Object.keys(store.doc.nodes))
    for (const name of Object.keys(this.clipboard)) {
      const base = name.replace(/\d+$/, '')
      let fresh = name
      for (let i = 2; taken.has(fresh); i++) fresh = `${base}${i}`
      taken.add(fresh)
      names.set(name, fresh)
    }
    store.edit((doc) => {
      for (const [name, source] of Object.entries(this.clipboard!)) {
        const node = structuredClone(source)
        // Wires between copied nodes follow the copies; others stay on the originals.
        for (const [input, wire] of Object.entries(node.inputs ?? {})) {
          const mapped = (Array.isArray(wire) ? wire : [wire]).map((s) => names.get(s) ?? s).filter((s) => doc.nodes[s] || names.has(s) || [...names.values()].includes(s))
          if (mapped.length) node.inputs![input] = Array.isArray(wire) ? mapped : mapped[0]
          else delete node.inputs![input]
        }
        if (node.ui) node.ui = [node.ui[0] + 28, node.ui[1] + 28]
        doc.nodes[names.get(name)!] = node
      }
    })
    store.select([...names.values()])
  }

  renameInline(name: string) {
    const element = this.nodes.get(name)
    const label = element?.querySelector('.node-name') as HTMLElement | null
    if (!element || !label) return
    const input = h('input.node-rename', { type: 'text', value: name, spellcheck: false })
    let done = false
    const finish = (commit: boolean) => {
      if (done) return
      done = true
      const problem = commit ? this.store.rename(name, input.value) : null
      input.remove()
      if (problem) window.dispatchEvent(new CustomEvent('wurld-toast', { detail: problem }))
      this.element.focus({ preventScroll: true })
    }
    input.addEventListener('keydown', (event) => {
      event.stopPropagation()
      if (event.key === 'Enter') finish(true)
      else if (event.key === 'Escape') finish(false)
    })
    input.addEventListener('blur', () => finish(true))
    input.addEventListener('pointerdown', (event) => event.stopPropagation())
    input.addEventListener('dblclick', (event) => event.stopPropagation())
    element.appendChild(input)
    input.select()
  }
}
