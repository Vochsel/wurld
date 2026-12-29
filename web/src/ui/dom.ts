// Small helpers for building DOM without a framework.

type Attrs = Record<string, unknown>
type Child = Node | string | number | null | undefined | false | Child[]

function append(parent: Node, child: Child) {
  if (child == null || child === false) return
  if (Array.isArray(child)) for (const c of child) append(parent, c)
  else parent.appendChild(child instanceof Node ? child : document.createTextNode(String(child)))
}

/** Creates an element: `h('button.primary', { title: 'Save', onclick }, 'Save')`. */
export function h<K extends keyof HTMLElementTagNameMap>(
  spec: K | `${K}.${string}`,
  attrs?: Attrs | Child,
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const [tag, ...classes] = (spec as string).split('.')
  const element = document.createElement(tag) as HTMLElementTagNameMap[K]
  if (classes.length) element.className = classes.join(' ')
  const plain =
    attrs != null && typeof attrs === 'object' && !(attrs instanceof Node) && !Array.isArray(attrs)
  if (plain) {
    for (const [key, value] of Object.entries(attrs as Attrs)) {
      if (value == null || value === false) continue
      if (key.startsWith('on') && typeof value === 'function') {
        element.addEventListener(key.slice(2), value as EventListener)
      } else if (key === 'class') {
        element.className += (element.className ? ' ' : '') + String(value)
      } else if (key === 'style' && typeof value === 'object') {
        Object.assign(element.style, value)
      } else if (key === 'dataset' && typeof value === 'object') {
        Object.assign(element.dataset, value)
      } else if (key in element && key !== 'list') {
        ;(element as unknown as Attrs)[key] = value
      } else {
        element.setAttribute(key, value === true ? '' : String(value))
      }
    }
  } else {
    append(element, attrs as Child)
  }
  append(element, children)
  return element
}

const SVG = 'http://www.w3.org/2000/svg'

export function svg<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string | number> = {}): SVGElementTagNameMap[K] {
  const element = document.createElementNS(SVG, tag)
  for (const [key, value] of Object.entries(attrs)) element.setAttribute(key, String(value))
  return element
}

/** Replaces an element's children; nulls and nested lists are fine. */
export function set(element: Element, ...children: Child[]) {
  clear(element)
  append(element, children)
}

export function clear(element: Element) {
  while (element.firstChild) element.removeChild(element.firstChild)
}

export const clamp = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value))

/** A number as people write it: no trailing zeros, at most `digits` decimals. */
export function tidy(value: number, digits = 4): string {
  if (!Number.isFinite(value)) return String(value)
  const text = value.toFixed(digits)
  return text.includes('.') ? text.replace(/\.?0+$/, '') : text
}

export function duration(seconds: number): string {
  if (seconds < 0.001) return `${Math.round(seconds * 1e6)} µs`
  if (seconds < 1) return `${tidy(seconds * 1000, seconds < 0.01 ? 1 : 0)} ms`
  return `${tidy(seconds, seconds < 10 ? 2 : 1)} s`
}

export function count(value: number): string {
  if (value >= 1e9) return `${tidy(value / 1e9, 2)}B`
  if (value >= 1e6) return `${tidy(value / 1e6, value >= 1e7 ? 1 : 2)}M`
  if (value >= 1e4) return `${tidy(value / 1e3, value >= 1e5 ? 0 : 1)}k`
  return String(Math.round(value))
}

/** Is the keyboard focus somewhere that takes typing? */
export function typing(target: EventTarget | null = document.activeElement): boolean {
  const element = target as HTMLElement | null
  if (!element || !element.tagName) return false
  return element.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(element.tagName)
}

export function download(name: string, data: BlobPart, type: string) {
  const url = URL.createObjectURL(new Blob([data], { type }))
  const link = h('a', { href: url, download: name })
  document.body.appendChild(link)
  link.click()
  link.remove()
  setTimeout(() => URL.revokeObjectURL(url), 2000)
}

export function pickFile(accept: string): Promise<File | null> {
  return new Promise((resolve) => {
    const input = h('input', { type: 'file', accept, style: { display: 'none' } })
    input.addEventListener('change', () => {
      resolve(input.files?.[0] ?? null)
      input.remove()
    })
    input.addEventListener('cancel', () => {
      resolve(null)
      input.remove()
    })
    document.body.appendChild(input)
    input.click()
  })
}
