// The parameters panel. With one node selected it shows that node: its
// documentation, wires, parameters and last cook. With none selected it shows
// the graph itself: header, promoted parameters and what the scene holds.

import type { NodeType, ParamDef, ParamValue } from '../engine/types'
import type { Store } from '../state'
import { type Control, paramRow } from './controls'
import { count, duration, h, set } from './dom'

export class ParamsPanel {
  readonly element: HTMLElement
  private subject = ''
  private controls = new Map<string, Control>()
  private status: HTMLElement | null = null
  /** Called to reveal a node in the graph editor. */
  onReveal: (name: string) => void = () => {}

  constructor(private store: Store) {
    this.element = h('div.params', { 'aria-label': 'Parameters' })
    store.on((changes) => {
      if (changes.has('selection') || changes.has('doc') || changes.has('display')) this.render()
      else if (changes.has('cook')) this.cooked()
    })
    this.render()
  }

  private key(): string {
    const { store } = this
    const name = store.current
    if (name) {
      const node = store.doc.nodes[name]
      return `node ${name} ${node?.type} ${JSON.stringify(node?.inputs ?? {})} ${store.display === name} ${store.doc.output === name}`
    }
    if (store.selection.size > 1) return `many ${[...store.selection].join(' ')}`
    return `graph ${store.fileName} ${JSON.stringify(store.doc.params ?? [])} ${store.doc.meta?.name} ${Object.keys(store.doc.nodes).length}`
  }

  render() {
    const key = this.key()
    if (key === this.subject) return this.sync()
    this.subject = key
    this.controls.clear()
    this.status = null
    const { store } = this
    const name = store.current
    if (name && store.doc.nodes[name]) this.node(name)
    else if (store.selection.size > 1) this.many()
    else this.graph()
    this.cooked()
  }

  /** Brings the controls up to date with the document without rebuilding them. */
  private sync() {
    const { store } = this
    const name = store.current
    for (const [param, control] of this.controls) {
      control.update(name ? store.doc.nodes[name]?.params?.[param] : store.overrides[param])
    }
  }

  private node(name: string) {
    const { store } = this
    const node = store.doc.nodes[name]
    const type: NodeType | undefined = store.typeOf(node)
    const title = h('input.params-title', {
      type: 'text',
      value: name,
      spellcheck: false,
      'aria-label': 'Node name',
      onchange: () => {
        const problem = store.rename(name, title.value)
        if (problem) {
          title.value = name
          window.dispatchEvent(new CustomEvent('wurld-toast', { detail: problem }))
        }
      },
      onkeydown: (event: KeyboardEvent) => {
        if (event.key === 'Enter') title.blur()
      },
    })
    const isDisplay = store.display === name
    const isOutput = store.doc.output === name
    const note = h('textarea.params-note', {
      placeholder: 'Note…',
      rows: 1,
      value: node.note ?? '',
      'aria-label': 'Note',
      onchange: () =>
        store.edit((doc) => {
          if (note.value.trim()) doc.nodes[name].note = note.value.trim()
          else delete doc.nodes[name].note
        }),
    })
    note.rows = Math.min(6, Math.max(1, Math.ceil((node.note ?? '').length / 44)))
    this.status = h('div.params-status')
    const wires = Object.entries(node.inputs ?? {})
    set(this.element,
      h('div.params-head', [
        h('div.params-row', [
          title,
          h('button.chip', { class: isDisplay ? 'on display' : '', title: 'Show this node in the viewport (D)', onclick: () => store.setDisplay(name) }, 'Display'),
          h('button.chip', { class: isOutput ? 'on output' : '', title: 'Make this node the result of the graph (O)', onclick: () => store.setOutput(name) }, 'Output'),
        ]),
        h('div.params-type', [
          h('span.mono', node.type),
          type ? h('span.dim', ` · ${type.category} · → ${type.output}`) : h('span.bad', ' · unknown node type'),
        ]),
        type?.doc ? h('p.params-doc', type.doc) : null,
        this.status,
      ]),
      wires.length || type?.inputs.length
        ? h('div.params-section', [
            h('h3', 'Inputs'),
            (type?.inputs ?? []).map((input) => {
              const wire = node.inputs?.[input.name]
              const sources = wire === undefined ? [] : Array.isArray(wire) ? wire : [wire]
              return h('div.input-row', [
                h('span.input-name', { title: `${input.type}${input.kind ? `, ${input.kind}` : ''}` }, input.name),
                h('span.input-val', sources.length
                  ? sources.map((source) => h('button.link', { onclick: () => this.go(source) }, source))
                  : h('span.dim', input.kind === 'required' ? 'not connected' : '—')),
              ])
            }),
          ])
        : null,
      h('div.params-section', [
        h('h3', 'Parameters'),
        type
          ? type.params.length
            ? type.params.map((def) => this.row(def, node.params?.[def.name], (value) => store.setParam(name, def, value)))
            : h('p.dim', 'This node has no parameters.')
          : // Without a schema, show what the file sets so it can still be edited.
            Object.entries(node.params ?? {}).map(([param, value]) =>
              this.row({ name: param, type: 'string', default: '' }, typeof value === 'string' ? value : JSON.stringify(value), (next) =>
                store.edit((doc) => {
                  const params = doc.nodes[name].params ?? (doc.nodes[name].params = {})
                  if (next === undefined) delete params[param]
                  else params[param] = next
                }),
              ),
            ),
        this.extras(name, type),
      ]),
      h('div.params-section', [h('h3', 'Note'), note]),
    )
  }

  /** Parameters the file sets that the node type does not have. */
  private extras(name: string, type: NodeType | undefined) {
    if (!type) return null
    const node = this.store.doc.nodes[name]
    const unknown = Object.keys(node.params ?? {}).filter((param) => !type.params.some((def) => def.name === param))
    if (!unknown.length) return null
    return h('p.bad', `Not parameters of ${type.name}: ${unknown.join(', ')}`)
  }

  private row(def: ParamDef, value: ParamValue | undefined, onChange: (value: ParamValue | undefined) => void) {
    const control = paramRow(def, value, onChange)
    this.controls.set(def.name, control)
    return control.element
  }

  private go(name: string) {
    this.store.select([name])
    this.onReveal(name)
  }

  private many() {
    const { store } = this
    const names = [...store.selection]
    set(this.element,
      h('div.params-head', [h('div.params-name', `${names.length} nodes selected`), h('p.dim', 'Select one node to edit its parameters.')]),
      h('div.params-section', names.map((name) => h('div.input-row', [h('button.link', { onclick: () => this.go(name) }, name), h('span.dim', store.doc.nodes[name]?.type ?? '')]))),
      h('div.params-section', [h('button', { onclick: () => store.deleteNodes(names) }, 'Delete selected')]),
    )
  }

  private graph() {
    const { store } = this
    const { doc } = store
    const meta = doc.meta ?? {}
    this.status = h('div.params-status')
    const params = doc.params ?? []
    set(this.element,
      h('div.params-head', [
        h('div.params-name', meta.name || store.fileName.replace(/\.json$/, '')),
        h('div.params-type', [h('span.mono', doc.kind ?? 'graph'), meta.id ? h('span.dim', ` · ${meta.id}`) : null, h('span.dim', ` · ${Object.keys(doc.nodes).length} node${Object.keys(doc.nodes).length === 1 ? '' : 's'}`)]),
        meta.description ? h('p.params-doc.clamp', { title: 'Click to read all', onclick: (e: MouseEvent) => (e.currentTarget as HTMLElement).classList.toggle('clamp') }, meta.description) : null,
        (meta.tags?.length ?? 0) > 0 ? h('div.tags', meta.tags!.map((tag) => h('span.tag', tag))) : null,
        this.status,
      ]),
      h('div.params-section', [
        h('h3', doc.kind === 'asset' ? 'Asset parameters' : doc.kind === 'place' ? 'Place parameters' : 'Graph parameters'),
        params.length
          ? params.map((def) =>
              this.row(def, store.overrides[def.name], (value) => store.setOverride(def.name, value)),
            )
          : h('p.dim', 'This graph promotes no parameters. Select a node to edit it.'),
      ]),
      h('div.params-section', [h('h3', 'Scene'), h('div.scene-info')]),
      meta.licence || meta.author || meta.source
        ? h('div.params-section', [
            h('h3', 'Credits'),
            meta.author ? h('div.input-row', [h('span.input-name', 'author'), h('span', meta.author)]) : null,
            meta.licence ? h('div.input-row', [h('span.input-name', 'licence'), h('span', meta.licence)]) : null,
            meta.source ? h('p.dim.small', meta.source) : null,
          ])
        : null,
    )
  }

  /** Shows the last cook: the node's time and result, or the error. */
  private cooked() {
    const { store } = this
    const name = store.current
    const error = store.cook.error
    if (this.status) {
      if (name) {
        const cooked = store.nodeCook.get(name)
        const mine = error && (error.top === name || (!error.top && error.node === name))
        set(this.status,
          mine
            ? h('div.status.bad', [h('strong', error.param ? `${error.param}: ` : error.input ? `input ${error.input}: ` : ''), error.message, error.node && error.node !== name ? h('div.dim', `in ${error.node}`) : null])
            : cooked
              ? h('div.status', [h('span.mono', duration(cooked.seconds)), ` · ${cooked.summary}`])
              : h('div.status.dim', 'Not cooked: nothing shown depends on it.'),
        )
      } else {
        set(this.status,
          error
            ? h('div.status.bad', [error.top ? h('button.link', { onclick: () => this.go(error.top!) }, error.top) : null, ' ', error.message])
            : store.cook.output
              ? h('div.status', store.cook.output)
              : null,
        )
      }
    }
    const info = this.element.querySelector('.scene-info')
    if (info) {
      const scene = store.cook.scene
      const line = (label: string, value: string) => h('div.input-row', [h('span.input-name', label), h('span.mono.input-val', value)])
      set(info,
        ...(scene
          ? [
              line('polygons', count(scene.polygons)),
              line('instances', `${count(scene.instances)} of ${scene.meshes} meshes`),
              line('materials', String(scene.materials)),
              line('views', scene.cameras.map((c) => c.name).join(', ') || '—'),
              scene.routes.length ? line('routes', scene.routes.map((r) => r.name).join(', ')) : null,
              scene.lights || scene.water || scene.volumes ? line('also', [scene.lights && `${scene.lights} lights`, scene.water && `${scene.water} water`, scene.volumes && `${scene.volumes} volumes`].filter(Boolean).join(', ')) : null,
              scene.bounds ? line('size', scene.bounds.max.map((v, i) => `${count(v - scene.bounds!.min[i])}`).join(' × ') + ' m') : null,
            ].filter((x): x is HTMLDivElement => !!x)
          : [h('p.dim', 'Nothing to show yet.')]),
      )
    }
  }
}
