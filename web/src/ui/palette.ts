// The add-node search: type a few letters, Enter adds the node.

import type { NodeType } from '../engine/types'
import { clamp, h } from './dom'

export interface PaletteOptions {
  types: NodeType[]
  /** Page coordinates to open at. */
  x: number
  y: number
  /** Only offer node types that have an input (the node will be wired). */
  needsInput?: boolean
  onPick: (type: NodeType) => void
  onClose?: () => void
}

function score(type: NodeType, words: string[]): number {
  const name = type.name.toLowerCase()
  const short = name.replace(/^asset:/, '')
  let total = 0
  for (const word of words) {
    if (short === word) total += 100
    else if (short.startsWith(word)) total += 60
    else if (short.split(/[_/:-]/).some((part) => part.startsWith(word))) total += 45
    else if (name.includes(word)) total += 30
    else if (type.category.toLowerCase().startsWith(word)) total += 18
    else if (type.doc.toLowerCase().includes(word)) total += 6
    else return -1
  }
  return total - short.length * 0.05
}

let open: HTMLElement | null = null

export function closePalette() {
  open?.remove()
  open = null
}

export function openPalette(options: PaletteOptions) {
  closePalette()
  const types = options.needsInput ? options.types.filter((t) => t.inputs.length) : options.types
  const input = h('input', { type: 'text', placeholder: 'Add node…', spellcheck: false, 'aria-label': 'Search node types' })
  const list = h('div.palette-list', { role: 'listbox' })
  const doc = h('div.palette-doc')
  const panel = h('div.palette', { role: 'dialog', 'aria-label': 'Add node' }, input, list, doc)
  let shown: NodeType[] = []
  let active = 0

  const close = () => {
    if (open !== panel) return
    closePalette()
    document.removeEventListener('pointerdown', outside, true)
    options.onClose?.()
  }
  const outside = (event: Event) => {
    if (!panel.contains(event.target as Node)) close()
  }
  const pick = (type: NodeType | undefined) => {
    if (!type) return
    close()
    options.onPick(type)
  }
  const mark = () => {
    ;[...list.children].forEach((row, i) => row.classList.toggle('active', i === active))
    list.children[active]?.scrollIntoView({ block: 'nearest' })
    const type = shown[active]
    doc.textContent = type ? type.doc : 'No node type matches.'
  }
  const refresh = () => {
    const words = input.value.toLowerCase().split(/\s+/).filter(Boolean)
    shown = types
      .map((type) => ({ type, s: score(type, words) }))
      .filter((entry) => entry.s >= 0)
      .sort((a, b) => b.s - a.s || a.type.category.localeCompare(b.type.category) || a.type.name.localeCompare(b.type.name))
      .slice(0, 80)
      .map((entry) => entry.type)
    active = 0
    list.replaceChildren(
      ...shown.map((type, i) =>
        h('div.palette-row', {
          role: 'option',
          onpointerenter: () => {
            active = i
            mark()
          },
          onclick: () => pick(type),
        }, h('span.palette-name', type.name.replace(/^asset:/, '')), h('span.palette-cat', type.category)),
      ),
    )
    mark()
  }
  input.addEventListener('input', refresh)
  input.addEventListener('keydown', (event) => {
    if (event.key === 'ArrowDown') active = Math.min(active + 1, shown.length - 1)
    else if (event.key === 'ArrowUp') active = Math.max(active - 1, 0)
    else if (event.key === 'PageDown') active = Math.min(active + 8, shown.length - 1)
    else if (event.key === 'PageUp') active = Math.max(active - 8, 0)
    else if (event.key === 'Enter') return pick(shown[active])
    else if (event.key === 'Escape' || event.key === 'Tab') {
      event.preventDefault()
      event.stopPropagation()
      return close()
    } else return
    event.preventDefault()
    mark()
  })

  document.body.appendChild(panel)
  open = panel
  const width = Math.min(300, window.innerWidth - 16)
  panel.style.width = `${width}px`
  panel.style.left = `${clamp(options.x, 8, window.innerWidth - width - 8)}px`
  panel.style.top = `${clamp(options.y, 8, Math.max(8, window.innerHeight - 340))}px`
  refresh()
  input.focus()
  setTimeout(() => document.addEventListener('pointerdown', outside, true))
}
