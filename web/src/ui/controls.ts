// Parameter controls, built from a parameter's schema. Every control can show
// a literal value or an expression (text that starts with `=`), and reports
// edits through `onChange`; `undefined` means "back to the default".

import type { ParamDef, ParamValue } from '../engine/types'
import { isExpression, same } from '../state'
import { clamp, h, tidy } from './dom'

export interface Control {
  element: HTMLElement
  /** Shows a value that changed elsewhere (undo, another panel). */
  update(value: ParamValue | undefined): void
}

type Change = (value: ParamValue | undefined) => void

const toSrgb = (v: number) => {
  v = clamp(v, 0, 1)
  return v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055
}
const toLinear = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
const hex = (rgb: number[]) => '#' + rgb.map((v) => Math.round(toSrgb(v) * 255).toString(16).padStart(2, '0')).join('')
const unhex = (text: string) => [1, 3, 5].map((i) => Number(toLinear(parseInt(text.slice(i, i + 2), 16) / 255).toFixed(4)))

function parseNumber(text: string, int: boolean): number | null {
  const value = Number(text.trim())
  if (text.trim() === '' || !Number.isFinite(value)) return null
  return int ? Math.round(value) : value
}

/** A field for one number: type, step with the arrow keys, or drag sideways to scrub. */
function numberField(options: { int: boolean; step: number; min?: number; commit: (value: number | string) => void; label?: string }) {
  const input = h('input.num', { type: 'text', inputMode: 'decimal', spellcheck: false, autocomplete: 'off', 'aria-label': options.label })
  let shown: number | string = 0
  const show = (value: number | string) => {
    shown = value
    input.value = typeof value === 'number' ? tidy(value, options.int ? 0 : 4) : value
    input.classList.toggle('expr', typeof value === 'string')
  }
  const commit = () => {
    const text = input.value.trim()
    if (text.startsWith('=')) {
      if (text !== shown) options.commit(text)
      return show(text)
    }
    const value = parseNumber(text, options.int)
    if (value === null) return show(shown)
    if (value !== shown) options.commit(value)
    show(value)
  }
  input.addEventListener('change', commit)
  input.addEventListener('focus', () => input.select())
  input.addEventListener('keydown', (event) => {
    if (event.key === 'Enter') {
      commit()
      input.select()
    } else if (event.key === 'Escape') {
      show(shown)
      input.blur()
    } else if ((event.key === 'ArrowUp' || event.key === 'ArrowDown') && typeof shown === 'number') {
      const scale = event.shiftKey ? 10 : event.altKey ? 0.1 : 1
      const next = shown + (event.key === 'ArrowUp' ? 1 : -1) * options.step * scale
      const value = options.int ? Math.round(next) : Number(next.toFixed(6))
      show(value)
      options.commit(value)
      event.preventDefault()
    }
  })
  // Drag sideways on the field to scrub, as in Blender and Houdini's ladder.
  let scrub: { x: number; start: number; moved: boolean } | null = null
  input.addEventListener('pointerdown', (event) => {
    if (document.activeElement === input || typeof shown !== 'number' || event.button !== 0) return
    scrub = { x: event.clientX, start: shown, moved: false }
    input.setPointerCapture(event.pointerId)
  })
  input.addEventListener('pointermove', (event) => {
    if (!scrub) return
    const dx = event.clientX - scrub.x
    if (!scrub.moved && Math.abs(dx) < 4) return
    if (!scrub.moved) {
      scrub.moved = true
      input.blur()
      document.body.classList.add('scrubbing')
    }
    const scale = event.shiftKey ? 0.1 : event.ctrlKey ? 10 : 1
    let value = scrub.start + dx * options.step * 0.5 * scale
    if (options.min !== undefined && scrub.start >= options.min) value = Math.max(options.min, value)
    value = options.int ? Math.round(value) : Number(value.toFixed(4))
    if (value !== shown) {
      show(value)
      options.commit(value)
    }
    event.preventDefault()
  })
  const end = (event: PointerEvent) => {
    if (!scrub) return
    const moved = scrub.moved
    scrub = null
    document.body.classList.remove('scrubbing')
    input.releasePointerCapture(event.pointerId)
    if (moved) event.preventDefault()
  }
  input.addEventListener('pointerup', end)
  input.addEventListener('pointercancel', end)
  input.addEventListener('click', (event) => {
    if (document.body.classList.contains('scrubbing')) event.preventDefault()
  })
  return { input, show }
}

function stepFor(def: ParamDef, value: unknown): number {
  if (def.type === 'int') return 1
  if (def.min !== undefined && def.max !== undefined) return (def.max - def.min) / 100
  const size = Math.abs(typeof value === 'number' ? value : typeof def.default === 'number' ? def.default : 1)
  return size > 0 ? 10 ** Math.floor(Math.log10(size)) / 10 : 0.01
}

function scalar(def: ParamDef, onChange: Change): Control {
  const int = def.type === 'int'
  const ranged = def.min !== undefined && def.max !== undefined
  const fallback = typeof def.default === 'number' ? def.default : 0
  const field = numberField({
    int,
    step: stepFor(def, fallback),
    min: def.min,
    label: def.name,
    commit: (value) => {
      onChange(value)
      sync(value)
    },
  })
  const slider = ranged
    ? h('input.slider', {
        type: 'range',
        min: def.min,
        max: def.max,
        step: int ? 1 : (def.max! - def.min!) / 500,
        tabIndex: -1,
        'aria-label': `${def.name} slider`,
        oninput: () => {
          const value = int ? Math.round(Number(slider!.value)) : Number(Number(slider!.value).toFixed(5))
          field.show(value)
          onChange(value)
          fill(value)
        },
      })
    : null
  const fill = (value: number) => {
    if (!slider) return
    const t = clamp((value - def.min!) / (def.max! - def.min! || 1), 0, 1)
    slider.style.setProperty('--fill', `${t * 100}%`)
  }
  const sync = (value: number | string) => {
    if (!slider) return
    slider.disabled = typeof value === 'string'
    if (typeof value === 'number') {
      slider.value = String(value)
      fill(value)
    } else fill(def.min!)
  }
  const element = h('div.ctl.ctl-number', field.input, slider)
  const update = (value: ParamValue | undefined) => {
    const shown = isExpression(value) ? value : typeof value === 'number' ? value : fallback
    if (document.activeElement !== field.input) field.show(shown)
    sync(shown)
  }
  return { element, update }
}

function vector(def: ParamDef, onChange: Change): Control {
  const color = def.type === 'color'
  const fallback = Array.isArray(def.default) ? (def.default as number[]) : [0, 0, 0]
  let current: (number | string)[] = [...fallback]
  let whole: string | null = null
  const fields = [0, 1, 2].map((i) =>
    numberField({
      int: false,
      step: color ? 0.01 : stepFor(def, fallback[i]),
      min: color ? 0 : undefined,
      label: `${def.name} ${'xyz'[i]}`,
      commit: (value) => {
        current[i] = value
        onChange([...current] as ParamValue)
        paint()
      },
    }),
  )
  const swatch = color
    ? h('input.swatch', {
        type: 'color',
        'aria-label': `${def.name} colour`,
        oninput: () => {
          current = unhex(swatch!.value)
          current.forEach((v, i) => fields[i].show(v))
          onChange([...current] as ParamValue)
        },
      })
    : null
  // A vector can also be one expression for all three components.
  const expression = h('input.text.expr', {
    type: 'text',
    spellcheck: false,
    onchange: () => {
      const text = expression.value.trim()
      onChange(text.startsWith('=') ? text : undefined)
    },
  })
  const paint = () => {
    if (swatch && current.every((v) => typeof v === 'number')) swatch.value = hex(current as number[])
  }
  const row = h('div.ctl-vec', swatch, fields.map((f) => f.input))
  const element = h('div.ctl', row, expression)
  const update = (value: ParamValue | undefined) => {
    whole = isExpression(value) ? value : null
    row.style.display = whole ? 'none' : ''
    expression.style.display = whole ? '' : 'none'
    if (whole) {
      if (document.activeElement !== expression) expression.value = whole
      return
    }
    const list = Array.isArray(value) && value.length === 3 ? (value as (number | string)[]) : fallback
    current = [...list]
    current.forEach((v, i) => {
      if (document.activeElement !== fields[i].input) fields[i].show(typeof v === 'number' || isExpression(v) ? v : 0)
    })
    paint()
  }
  return { element, update }
}

function toggle(def: ParamDef, onChange: Change): Control {
  const box = h('input', { type: 'checkbox', 'aria-label': def.name, onchange: () => onChange(box.checked) })
  const expression = h('span.ctl-note')
  return {
    element: h('div.ctl.ctl-bool', box, expression),
    update(value) {
      box.checked = typeof value === 'boolean' ? value : def.default === true
      expression.textContent = isExpression(value) ? value : ''
      box.disabled = isExpression(value)
    },
  }
}

function choice(def: ParamDef, onChange: Change): Control {
  const select = h('select', { 'aria-label': def.name, onchange: () => onChange(select.value) })
  const expression = h('span.ctl-note')
  return {
    element: h('div.ctl', select, expression),
    update(value) {
      const current = typeof value === 'string' && !isExpression(value) ? value : String(def.default)
      const choices = [...(def.choices ?? [])]
      if (!choices.includes(current)) choices.push(current)
      select.replaceChildren(...choices.map((c) => h('option', { value: c }, c)))
      select.value = current
      expression.textContent = isExpression(value) ? value : ''
    },
  }
}

function text(def: ParamDef, onChange: Change): Control {
  const input = h('input.text', {
    type: 'text',
    spellcheck: false,
    'aria-label': def.name,
    onchange: () => onChange(input.value),
    onkeydown: (event: KeyboardEvent) => {
      if (event.key === 'Enter') input.blur()
    },
  })
  return {
    element: h('div.ctl', input),
    update(value) {
      if (document.activeElement === input) return
      input.value = typeof value === 'string' ? value : String(def.default ?? '')
      input.classList.toggle('expr', isExpression(value))
    },
  }
}

function code(def: ParamDef, onChange: Change): Control {
  const area = h('textarea.code', {
    spellcheck: false,
    'aria-label': def.name,
    rows: 4,
    onchange: () => onChange(area.value),
    onkeydown: (event: KeyboardEvent) => {
      // Ctrl+Enter applies the code without leaving the editor.
      if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
        onChange(area.value)
        event.preventDefault()
      } else if (event.key === 'Tab') {
        event.preventDefault()
        area.setRangeText('  ', area.selectionStart, area.selectionEnd, 'end')
      }
    },
  })
  const fit = () => {
    area.rows = clamp(area.value.split('\n').length + 1, 3, 16)
  }
  area.addEventListener('input', fit)
  return {
    element: h('div.ctl.ctl-wide', area),
    update(value) {
      if (document.activeElement === area) return
      // One statement per line reads better than the file's single line.
      const source = typeof value === 'string' ? value : String(def.default ?? '')
      area.value = source.includes('\n') ? source : source.replace(/;\s+(?=\S)/g, ';\n')
      fit()
    },
  }
}

/** One labelled row for a parameter. */
export function paramRow(def: ParamDef, initial: ParamValue | undefined, onChange: Change): Control {
  const make = { float: scalar, int: scalar, bool: toggle, vec3: vector, color: vector, enum: choice, string: text, code }[def.type] ?? text
  let value = initial
  const label = h('label.param-label', { title: def.doc || def.name }, def.name.replace(/_/g, ' '))
  const reset = h('button.param-reset', {
    title: 'Back to the default',
    'aria-label': `Reset ${def.name}`,
    tabIndex: -1,
    onclick: () => {
      value = undefined
      onChange(undefined)
      control.update(undefined)
      mark()
    },
  })
  // `ƒ` swaps a number for an expression and back.
  const fx = ['float', 'int', 'vec3', 'color'].includes(def.type)
    ? h('button.param-fx', {
        title: 'Switch between a value and an expression',
        'aria-label': `Expression for ${def.name}`,
        tabIndex: -1,
        onclick: () => {
          const next: ParamValue | undefined = isExpression(value) ? undefined : `=${JSON.stringify(value ?? def.default)}`.replace(/^="(.*)"$/, '=$1')
          value = next
          onChange(next)
          control.update(next)
          mark()
          ;(control.element.querySelector('input:not([type=range]):not([type=color]):not([style*="none"])') as HTMLInputElement | null)?.focus()
        },
      }, 'ƒ')
    : null
  const control = make(def, (next) => {
    value = next
    onChange(next)
    mark()
  })
  const element = h('div.param', { class: def.type === 'code' ? 'wide' : '', dataset: { param: def.name } }, h('div.param-head', reset, label, fx), control.element)
  const mark = () => {
    const changed = value !== undefined && !same(value, def.default)
    element.classList.toggle('changed', changed)
    element.classList.toggle('has-expr', isExpression(value) || (Array.isArray(value) && value.some(isExpression)))
  }
  control.update(value)
  mark()
  return {
    element,
    update(next) {
      value = next
      control.update(next)
      mark()
    },
  }
}
