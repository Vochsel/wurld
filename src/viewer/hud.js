import { icon } from './icons.js'

const el = (id) => document.getElementById(id)

// Keep the address in step with the view, so a link opens the same thing.
export function change(key, value) {
  const url = new URL(location.href)
  if (value == null) url.searchParams.delete(key)
  else url.searchParams.set(key, value)
  history.replaceState(null, '', url)
}

// What every page's controls share. One panel opens at a time, and the whole
// HUD can be put away. onPanel hears which panel opened, onTap gets a tap on
// the scene once the HUD is showing.
export function hud(ui, canvas, { onPanel, onTap } = {}) {
  let menu = null
  const focus = () => canvas.focus({ preventScroll: true })

  function panel(name, keyboard = false) {
    for (const b of ui.querySelectorAll('[aria-controls]')) {
      const id = b.getAttribute('aria-controls')
      el(id).hidden = id !== name
      b.setAttribute('aria-expanded', id === name)
    }
    menu = name
    onPanel?.(name)
    if (name && keyboard) el(name).querySelector('input,button:not([data-close]),a')?.focus()
  }
  panel(null)
  ui.querySelectorAll('[aria-controls]').forEach(
    (b) =>
      (b.onclick = (e) => {
        const name = b.getAttribute('aria-controls')
        panel(menu === name ? null : name, e.detail === 0)
      }),
  )
  ui.querySelectorAll('[data-close]').forEach(
    (b) =>
      (b.onclick = () => {
        panel(null)
        focus()
      }),
  )
  document.addEventListener(
    'pointerdown',
    (e) => {
      if (menu && !e.target.closest('.panel,[aria-controls]')) panel(null)
    },
    true,
  )
  document.addEventListener('focusin', (e) => {
    if (menu && !e.target.closest('.panel,[aria-controls]')) panel(null)
  })
  const hide = (hidden) => {
    panel(null)
    el('hud').hidden = hidden
    el('restore').hidden = !hidden
    focus()
  }
  el('restore').onclick = () => hide(false)
  el('hide').onclick = () => hide(true)
  // A tap on the empty scene restores the HUD. Ignore drags and pinches.
  let tap
  canvas.addEventListener('pointerdown', (e) => {
    tap = e.isPrimary && e.button === 0 ? [e.clientX, e.clientY] : null
  })
  canvas.addEventListener('pointerup', (e) => {
    if (tap && Math.hypot(tap[0] - e.clientX, tap[1] - e.clientY) < 5) {
      if (el('hud').hidden) hide(false)
      else onTap?.(tap)
    }
    tap = null
  })
  let messageTimer
  function notify(text) {
    const note = el('notice')
    note.textContent = text
    note.hidden = false
    clearTimeout(messageTimer)
    messageTimer = setTimeout(() => {
      note.hidden = true
    }, 4600)
  }
  const fullscreen = async () => {
    if (!document.fullscreenEnabled) return
    try {
      if (document.fullscreenElement) await document.exitFullscreen()
      else await document.documentElement.requestFullscreen()
    } catch {
      notify('Fullscreen is unavailable in this window.')
    }
  }
  const full = el('full')
  full.hidden = !document.fullscreenEnabled
  full.onclick = fullscreen
  document.addEventListener('fullscreenchange', () => {
    const exit = !!document.fullscreenElement
    full.innerHTML = icon(exit ? 'exit' : 'full')
    full.title = exit ? 'Exit fullscreen' : 'Enter fullscreen'
    full.setAttribute('aria-label', full.title)
  })
  // Shortcuts every page has. Returns true once a key has been dealt with.
  function shortcut(e) {
    const key = e.key.toLowerCase()
    if (key === 'escape') {
      if (menu) {
        panel(null)
        focus()
      } else if (el('hud').hidden) hide(false)
      else return false
      return true
    }
    if (key === 'h') hide(!el('hud').hidden)
    else if (key === 'f') fullscreen()
    else if (key === '?') {
      hide(false)
      panel('guide')
    } else return false
    return true
  }
  return {
    panel,
    focus,
    notify,
    shortcut,
    get menu() {
      return menu
    },
  }
}
