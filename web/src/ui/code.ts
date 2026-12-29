// The code editor: the script that makes the graph. CodeMirror 6, with
// completions and hover documentation from the node catalogue, and the
// script's and the cook's errors shown on the lines they belong to.

import { autocompletion, type Completion, type CompletionContext, type CompletionResult } from '@codemirror/autocomplete'
import { indentWithTab } from '@codemirror/commands'
import { javascript, javascriptLanguage } from '@codemirror/lang-javascript'
import { HighlightStyle, syntaxHighlighting, syntaxTree } from '@codemirror/language'
import { type Diagnostic, lintGutter, setDiagnostics } from '@codemirror/lint'
import { EditorState, type TransactionSpec } from '@codemirror/state'
import { EditorView, hoverTooltip, keymap } from '@codemirror/view'
import { tags as t } from '@lezer/highlight'
import { basicSetup } from 'codemirror'
import type { NodeType, ParamDef } from '../engine/types'
import type { Store } from '../state'
import { h } from './dom'

export interface Problem {
  /** 1-based; 0 puts the problem on the first line. */
  line: number
  column: number
  message: string
}

/** `copy_to_points` is `copyToPoints` in scripts. Mirrors `script_name` in wurld-script. */
const RESERVED = ['null', 'switch', 'asset', 'place', 'graph', 'node', 'params', 'expr', 'random', 'rand', 'color', 'ch', 'set', 'as', 'note', 'ui', 'lerp', 'clamp', 'smoothstep', 'fit', 'radians', 'degrees', 'round']
export function scriptName(type: string): string {
  const name = type.replace(/_([a-z0-9])/g, (_, c: string) => c.toUpperCase())
  return RESERVED.includes(name) ? `${name}_` : name
}

/** What `wurld.js` exports besides the node types. */
const LIBRARY: [string, string, string][] = [
  ['place', 'place({ id, name, licence, params, scene, environment, cameras, routes, stories })', 'A place: a graph whose output is a scene. `scene` is a scene node, or a list of geometry; `environment` then sets the sun, sky and main camera; `cameras` and `routes` add named views.'],
  ['asset', 'asset("category/name", { ...params }) or asset({ id, name, licence, params, output })', 'With an id: a node that instances a library asset. With an object: defines an asset.'],
  ['graph', 'graph({ params, output })', 'A plain graph.'],
  ['params', 'params({ hour: { default: 8, min: 0, max: 24, doc } })', 'Declares the graph\'s own parameters (the sliders). Returns a reference to each, usable as any value and inside expr`...`.'],
  ['expr', 'expr`max(2, ${p.hour} * 15)`', 'An expression the engine evaluates when it cooks: it can read parameters, $F, $T and loop variables.'],
  ['ch', 'ch("../name")', 'Reads another parameter by path.'],
  ['node', 'node("type", { ... })', 'A node of any type by its catalogue name.'],
  ['random', 'random(seed)', 'A seeded random sequence: r(), r.range(a, b), r.int(n), r.pick(list). Math.random is not available.'],
  ['rand', 'rand(seed, index)', 'A random number in 0..1 for a seed and an index.'],
  ['color', 'color("#c8a064")', 'A linear colour from sRGB hex.'],
  ['lerp', 'lerp(a, b, t)', ''],
  ['clamp', 'clamp(x, low, high)', ''],
  ['smoothstep', 'smoothstep(a, b, x)', ''],
  ['fit', 'fit(x, a, b, c, d)', 'Maps x from a..b to c..d.'],
  ['radians', 'radians(degrees)', ''],
  ['degrees', 'degrees(radians)', ''],
  ['round', 'round(x, places)', 'Rounds to `places` decimals.'],
  ['$F', '$F', 'The frame being cooked.'],
  ['$T', '$T', 'Seconds: $F / $FPS.'],
  ['$ITER', '$ITER', 'Inside a foreach: the iteration, from 0.'],
  ['$NITER', '$NITER', 'Inside a foreach: the number of iterations.'],
  ['$SEED', '$SEED', 'The world seed.'],
]

const theme = EditorView.theme(
  {
    '&': { height: '100%', fontSize: '12.5px', backgroundColor: 'var(--bg)', color: 'var(--text)' },
    '.cm-scroller': { fontFamily: 'var(--mono)', lineHeight: '1.55' },
    '.cm-content': { caretColor: 'var(--accent)', padding: '8px 0' },
    '.cm-gutters': { backgroundColor: 'var(--bg)', color: 'var(--faint)', border: 'none' },
    '.cm-activeLine': { backgroundColor: 'rgba(255,255,255,0.03)' },
    '.cm-activeLineGutter': { backgroundColor: 'transparent', color: 'var(--dim)' },
    '&.cm-focused': { outline: 'none' },
    '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, ::selection': { backgroundColor: 'rgba(106,169,255,0.25)' },
    '.cm-cursor': { borderLeftColor: 'var(--accent)' },
    '.cm-tooltip': { backgroundColor: 'var(--raised)', border: '1px solid var(--line)', color: 'var(--text)', borderRadius: '5px', maxWidth: 'min(460px, 92vw)' },
    '.cm-tooltip-autocomplete ul li[aria-selected]': { backgroundColor: 'rgba(233,162,59,0.22)', color: 'var(--text)' },
    '.cm-tooltip-autocomplete ul': { fontFamily: 'var(--mono)', maxHeight: '15em' },
    '.cm-completionDetail': { color: 'var(--dim)', fontStyle: 'normal', marginLeft: '1em' },
    '.cm-completionInfo': { padding: '6px 9px', fontFamily: 'var(--sans)', lineHeight: '1.45', whiteSpace: 'pre-wrap' },
    '.cm-doc': { padding: '6px 9px', fontFamily: 'var(--sans)', lineHeight: '1.45', whiteSpace: 'pre-wrap' },
    '.cm-doc b': { fontFamily: 'var(--mono)', fontWeight: '600', color: 'var(--accent)' },
    '.cm-diagnostic': { fontFamily: 'var(--sans)', padding: '4px 8px' },
    '.cm-diagnostic-error': { borderLeft: '3px solid var(--bad)' },
    '.cm-lintRange-error': { backgroundImage: 'none', borderBottom: '2px solid var(--bad)', backgroundColor: 'rgba(239,107,98,0.13)' },
    '.cm-panels': { backgroundColor: 'var(--panel)', color: 'var(--text)' },
    '.cm-matchingBracket': { backgroundColor: 'rgba(255,255,255,0.1)', outline: 'none' },
    '.cm-foldPlaceholder': { backgroundColor: 'var(--raised)', border: 'none', color: 'var(--dim)' },
  },
  { dark: true },
)

const colours = HighlightStyle.define([
  { tag: [t.keyword, t.operatorKeyword, t.modifier], color: '#c58fd6' },
  { tag: [t.string, t.special(t.string), t.regexp], color: '#9fd6a2' },
  { tag: [t.number, t.bool, t.null], color: '#e9a23b' },
  { tag: [t.comment], color: '#6b737e', fontStyle: 'italic' },
  { tag: [t.function(t.variableName), t.function(t.propertyName)], color: '#6aa9ff' },
  { tag: [t.propertyName], color: '#c9d1da' },
  { tag: [t.definition(t.variableName)], color: '#e6e9ee' },
  { tag: [t.punctuation, t.bracket, t.operator], color: '#8a929d' },
])

function paramDetail(param: ParamDef): string {
  const value = JSON.stringify(param.default)
  const range = param.min !== undefined && param.max !== undefined ? `, ${param.min}..${param.max}` : ''
  return `${param.type === 'enum' ? (param.choices ?? []).map((c) => `"${c}"`).join(' | ') : param.type} = ${value}${range}`
}

export class CodeEditor {
  readonly element: HTMLElement
  readonly view: EditorView
  /** Called with the text after every change made by typing (not by `setText`). */
  onChange: (text: string) => void = () => {}
  private quiet = false
  private byScriptName = new Map<string, NodeType>()

  constructor(private store: Store) {
    this.element = h('section.script', { 'aria-label': 'Script' })
    this.view = new EditorView({
      parent: this.element,
      state: EditorState.create({
        doc: '',
        extensions: [
          basicSetup,
          keymap.of([indentWithTab]),
          javascript(),
          javascriptLanguage.data.of({ autocomplete: (context: CompletionContext) => this.complete(context) }),
          autocompletion({ icons: false }),
          hoverTooltip((_, pos) => this.hover(pos)),
          lintGutter(),
          theme,
          syntaxHighlighting(colours),
          EditorState.tabSize.of(2),
          EditorView.updateListener.of((update) => {
            if (update.docChanged && !this.quiet) this.onChange(update.state.doc.toString())
          }),
        ],
      }),
    })
  }

  get text(): string {
    return this.view.state.doc.toString()
  }

  /** Replaces the whole text without reporting a change. */
  setText(text: string) {
    this.quiet = true
    this.view.dispatch({ changes: { from: 0, to: this.view.state.doc.length, insert: text }, selection: { anchor: 0 } })
    this.quiet = false
  }

  /** Replaces the text as if typed: undoable, and reported. */
  type(text: string) {
    this.view.dispatch({ changes: { from: 0, to: this.view.state.doc.length, insert: text } })
  }

  insert(text: string) {
    const line = this.view.state.doc.lineAt(this.view.state.selection.main.head)
    this.view.dispatch({ changes: { from: line.to, insert: `\n${text}` }, selection: { anchor: line.to + 1 + text.length }, scrollIntoView: true })
    this.view.focus()
  }

  reveal(line: number) {
    const doc = this.view.state.doc
    if (line < 1 || line > doc.lines) return
    const at = doc.line(line)
    this.view.dispatch({ selection: { anchor: at.from }, effects: EditorView.scrollIntoView(at.from, { y: 'center' }) })
  }

  /** Marks problems on their lines; an empty list clears them. */
  show(problems: Problem[]) {
    const doc = this.view.state.doc
    const diagnostics: Diagnostic[] = problems.map((problem) => {
      const line = doc.line(Math.min(Math.max(problem.line, 1), doc.lines))
      const from = Math.min(line.from + Math.max(problem.column - 1, 0), line.to)
      // From the column to the end of the line, or the whole line if that is nothing.
      const start = from < line.to && problem.line > 0 ? from : line.from + (line.text.length - line.text.trimStart().length)
      return { from: Math.min(start, line.to), to: line.to, severity: 'error', message: problem.message }
    })
    this.view.dispatch(setDiagnostics(this.view.state, diagnostics))
  }

  /** Where the text first fails to parse as JavaScript, if it does. */
  syntaxError(): { line: number; column: number } | null {
    let found: { line: number; column: number } | null = null
    syntaxTree(this.view.state).iterate({
      enter: (node) => {
        if (found) return false
        if (node.type.isError) {
          const line = this.view.state.doc.lineAt(node.from)
          found = { line: line.number, column: node.from - line.from + 1 }
          return false
        }
        return undefined
      },
    })
    return found
  }

  private types() {
    if (this.byScriptName.size !== this.store.types.size) {
      this.byScriptName.clear()
      for (const type of this.store.types.values()) {
        if (!type.name.startsWith('asset:')) this.byScriptName.set(scriptName(type.name), type)
      }
    }
    return this.byScriptName
  }

  /**
   * The node type whose `{ ... }` of parameters the position is directly
   * inside, if any: found by walking back over balanced brackets.
   */
  private callAt(before: string): NodeType | null {
    let depth = 0
    for (let i = before.length - 1; i >= 0; i--) {
      const c = before[i]
      if (c === '}' || c === ')' || c === ']') depth++
      else if (c === '[' || c === '(') {
        if (depth === 0) return null
        depth--
      } else if (c === '{') {
        if (depth > 0) {
          depth--
          continue
        }
        const head = before.slice(0, i).trimEnd()
        const asset = /\basset\(\s*["']([^"']+)["']\s*,$/.exec(head)
        if (asset) return this.store.types.get(`asset:${asset[1]}`) ?? null
        const call = /([\w$]+)\s*\((?:[^(){}]*,)?$/.exec(head)
        return call ? (this.types().get(call[1]) ?? null) : null
      }
    }
    return null
  }

  /** Adds `name` to the script's `import { ... } from "wurld"`, or adds the import. */
  private importing(state: EditorState, name: string): TransactionSpec['changes'] {
    const text = state.doc.toString()
    const match = /import\s*\{([^}]*)\}\s*from\s*["']wurld["']/.exec(text)
    if (!match) return { from: 0, insert: `import { ${name} } from "wurld"\n` }
    const names = match[1].split(',').map((n) => n.trim()).filter(Boolean)
    if (names.includes(name)) return []
    const close = match.index + match[0].indexOf('}')
    const lead = text.slice(0, close).trimEnd()
    return { from: lead.length, to: close, insert: `${lead.endsWith(',') || lead.endsWith('{') ? '' : ','} ${name}${match[1].includes('\n') ? ',\n' : ' '}` }
  }

  private complete(context: CompletionContext): CompletionResult | null {
    const word = context.matchBefore(/[\w$]*/)
    if (!word) return null
    const before = context.state.sliceDoc(Math.max(0, word.from - 6000), word.from)
    const last = before.trimEnd().slice(-1)
    // After a dot: the node types that take an input chain from a node.
    if (last === '.') {
      if (/[\d\s]\.$/.test(before.trimEnd()) || /\b(Math|p|JSON|Object|Array)\.$/.test(before.trimEnd())) return null
      const options: Completion[] = [...this.types()]
        .filter(([, type]) => type.inputs.length > 0)
        .map(([name, type]) => ({ label: name, type: 'method', detail: type.category, info: `${type.doc}\nThis node becomes the input "${type.inputs[0].name}".` }))
      options.push(
        { label: 'as', type: 'method', detail: 'name', info: 'Names the node: .as("ground")', boost: 2 },
        { label: 'note', type: 'method', detail: 'text', info: 'A note for people reading the graph.' },
      )
      return { from: word.from, options, validFor: /^[\w$]*$/ }
    }
    // At a key inside a node's { ... }: its parameters and inputs.
    const type = last === '{' || last === ',' ? this.callAt(before) : null
    if (type) {
      const options: Completion[] = [
        ...type.inputs.map((input): Completion => ({ label: input.name, type: 'property', detail: `input: ${input.type}${input.kind === 'multi' ? ' (several)' : ''}`, apply: `${input.name}: `, boost: 1 })),
        ...type.params.map((param): Completion => ({ label: param.name, type: 'property', detail: paramDetail(param), info: param.doc, apply: `${param.name}: ` })),
      ]
      return { from: word.from, options, validFor: /^[\w$]*$/ }
    }
    if (!word.text && !context.explicit) return null
    if (last === ':' && !word.text) return null
    const pick = (name: string) => (view: EditorView, _: Completion, from: number, to: number) => {
      const added = this.importing(view.state, name)
      view.dispatch({ changes: [{ from, to, insert: name }, ...(Array.isArray(added) ? added : [added])] as never, selection: undefined, userEvent: 'input.complete' })
      // The cursor belongs after the name, wherever the import pushed it.
      const at = view.state.doc.toString().indexOf(name, from)
      if (at >= 0) view.dispatch({ selection: { anchor: at + name.length } })
    }
    const options: Completion[] = [
      ...[...this.types()].map(([name, type]): Completion => ({ label: name, type: 'function', detail: type.category, info: type.doc, apply: pick(name) })),
      ...LIBRARY.map(([name, usage, doc]): Completion => ({ label: name, type: 'keyword', detail: 'wurld', info: `${usage}\n${doc}`, apply: pick(name), boost: 1 })),
    ]
    return { from: word.from, options, validFor: /^[\w$]*$/ }
  }

  private hover(pos: number) {
    const state = this.view.state
    const line = state.doc.lineAt(pos)
    let from = pos
    let to = pos
    while (from > line.from && /[\w$]/.test(line.text[from - line.from - 1])) from--
    while (to < line.to && /[\w$]/.test(line.text[to - line.from])) to++
    if (from === to) return null
    const word = state.sliceDoc(from, to)
    const after = state.sliceDoc(to, Math.min(to + 2, state.doc.length)).trimStart()
    let title = ''
    let body = ''
    const type = this.types().get(word)
    const library = LIBRARY.find(([name]) => name === word)
    if (after.startsWith(':')) {
      const owner = this.callAt(state.sliceDoc(Math.max(0, from - 6000), from))
      const param = owner?.params.find((p) => p.name === word)
      const input = owner?.inputs.find((i) => i.name === word)
      if (param) [title, body] = [`${word}: ${paramDetail(param)}`, param.doc ?? '']
      else if (input) [title, body] = [`${word}: input`, `Takes ${input.kind === 'multi' ? 'several nodes' : 'a node'} that make${input.kind === 'multi' ? '' : 's'} ${input.type}.`]
    } else if (type && after.startsWith('(')) {
      const inputs = type.inputs.map((i) => i.name).join(', ')
      ;[title, body] = [`${word}(${inputs ? `${inputs}, ` : ''}{ … })`, `${type.doc}\nMakes ${type.output}.`]
    } else if (library) [title, body] = [library[1], library[2]]
    if (!title) return null
    return { pos: from, end: to, above: true, create: () => ({ dom: h('div.cm-doc', [h('b', title), body ? `\n${body}` : '']) }) }
  }
}
