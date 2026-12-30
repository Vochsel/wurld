// The viewer's controls, laid over the picture: the bar, the place card, the
// flight transport, the map, and one panel open at a time. Built once from a
// template for the place; the app fills and drives it.

const paths: Record<string, string> = {
  sound: '<path d="M3 9h4l5-4v14l-5-4H3ZM15.5 8.7a5 5 0 0 1 0 6.6M18.4 5.8a9 9 0 0 1 0 12.4"/>',
  muted: '<path d="M3 9h4l5-4v14l-5-4H3Zm13.4.3 5.3 5.4m0-5.4-5.3 5.4"/>',
  brand:
    '<g transform="rotate(-24 12 12)"><circle cx="12" cy="12" r="10.5"/><ellipse cx="12" cy="12" rx="5" ry="10.5"/><ellipse cx="12" cy="12" rx="10.5" ry="3.8"/></g>',
  globe:
    '<circle cx="12" cy="12" r="9.5"/><path d="M2.5 12h19M4.8 5.9q7.2 3 14.4 0M4.8 18.1q7.2-3 14.4 0"/><ellipse cx="12" cy="12" rx="4.1" ry="9.5"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  up: '<path d="m6 15 6-6 6 6"/>',
  prev: '<path d="m14.5 5.5-6.5 6.5 6.5 6.5"/>',
  next: '<path d="m9.5 5.5 6.5 6.5-6.5 6.5"/>',
  play: '<path fill="currentColor" d="M6.5 4.5a1 1 0 0 1 1.5-.86l12 7.5a1 1 0 0 1 0 1.72l-12 7.5a1 1 0 0 1-1.5-.86Z"/>',
  pause: '<path stroke-width="4.3" d="M7.5 5v14m9-14v14"/>',
  pin: '<path d="M20 9.5c0 5.1-8 12.5-8 12.5S4 14.6 4 9.5a8 8 0 0 1 16 0Z"/><circle cx="12" cy="9.5" r="2.8"/>',
  sun: '<circle cx="12" cy="12" r="4.4"/><path d="M12 1.5v3m0 15v3M1.5 12h3m15 0h3M4.6 4.6l2.1 2.1m10.6 10.6 2.1 2.1m0-14.8-2.1 2.1M6.7 17.3l-2.1 2.1"/>',
  moon: '<path d="M20.5 14.2A8.6 8.6 0 0 1 9.8 3.5a8.6 8.6 0 1 0 10.7 10.7Z"/>',
  full: '<path d="M4 9V4h5m6 0h5v5M4 15v5h5m6 0h5v-5"/>',
  exit: '<path d="M9 4v5H4m11-5v5h5M9 20v-5H4m11 5v-5h5"/>',
  help: '<circle cx="12" cy="12" r="9.4"/><path d="M9.2 8.7c.3-3.5 5.7-3.5 5.7-.1 0 2.7-2.9 2.4-2.9 5m0 3.65v.02" stroke-width="2"/>',
  close: '<path d="m6 6 12 12M18 6 6 18"/>',
  check: '<path d="m4 12 5 5L20 6"/>',
  reset: '<path d="M3 9a9 9 0 1 1 1.7 9M3 4v5h5"/>',
  view: '<path d="M2 12c5-9.6 15-9.6 20 0-5 9.6-15 9.6-20 0Z"/><circle cx="12" cy="12" r="3.25"/>',
  shuffle:
    '<path d="M3 6h3.2c5.9 0 5.9 12 11.8 12h3m-3-3 3 3-3 3M3 18h3.2c1.8 0 2.9-1 4.1-3M14 8.4C15.2 7 16.5 6 18 6h3m-3-3 3 3-3 3"/>',
  walk: '<circle cx="13" cy="4.2" r="1.9"/><path d="m9.5 21.5 2.2-6.2-2.4-2.6 1.3-5.2 3.2 1.1 1.5 3 3.2 1.2M10.6 7.5l-3.4 2-.9 3.6m5.5 2.2 2.9 2.4 1.2 3.8"/>',
  link: '<path d="M10 14a4.5 4.5 0 0 0 6.4 0l3-3a4.5 4.5 0 0 0-6.4-6.4l-1.2 1.2M14 10a4.5 4.5 0 0 0-6.4 0l-3 3a4.5 4.5 0 0 0 6.4 6.4l1.2-1.2"/>',
  code: '<path d="m8.5 7-5 5 5 5m7-10 5 5-5 5"/>',
}

export const icon = (name: string) =>
  `<svg class="icon i-${name}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths[name]}</svg>`

/** Text from a library file, safe inside markup. */
export const esc = (text: string) => text.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`)

export const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T

const circle = (id: string, label: string, name: string, css = '') =>
  `<button id="${id}" class="circle ${css}" aria-label="${label}" title="${label}">${icon(name)}</button>`
const panel = (name: string, title: string, body: string) =>
  `<section id="${name}" class="panel glass" aria-label="${title}" hidden>
    <div class="panel-head"><h2>${title}</h2>
    <button data-close aria-label="Close ${title.toLowerCase()}">${icon('close')}</button></div>
    ${body}
  </section>`

export interface PlaceLink {
  id: string
  name: string
  region: string
  href: string
  current: boolean
}

export interface Template {
  name: string
  places: PlaceLink[]
  /** A link to another seed, for places grown from one. */
  shuffle: string | null
  explore: string | null
  studio: string
  weathers: [string, string][]
  hasClock: boolean
  hasWalk: boolean
  hasGlobe: boolean
  credit: string
}

export function build(ui: HTMLElement, t: Template) {
  const places = t.places
    .map(
      (p) => `
    <a class="option" href="${esc(p.href)}" ${p.current ? 'aria-current="page"' : ''}>
      <span>${esc(p.name)}<small>${esc(p.region)}</small></span>
      ${icon(p.current ? 'check' : 'next')}
    </a>`,
    )
    .join('')
  const controls: [string, string][] = [
    ['Orbit', 'Drag'],
    ['Zoom', 'Scroll or pinch'],
    ['Pan', 'Shift + drag or two fingers'],
    ['Go somewhere', 'Double-click, or click the map'],
    ['Move', 'W A S D'],
    ['Down / up', 'Q / E'],
    ['Travel faster', 'Hold Shift'],
    ...(t.hasWalk ? ([['Walk / fly', 'T']] as [string, string][]) : []),
    ['Home / views', '0 / 1 – 9'],
    ['Play / pause', 'Space'],
    ['Make ripples', 'Tap nearby water'],
    ['Sound on / off', 'M'],
    ['Reset view, rejoin a flight', 'R'],
    ...(t.hasGlobe ? ([['Globe', 'G']] as [string, string][]) : []),
    ['Hide / show controls', 'H'],
    ['Full screen', 'F'],
    ['Close / return', 'Esc'],
  ]
  ui.innerHTML = `
    <div id="hud">
      <div id="bar">
        <button id="brand" aria-controls="worlds" aria-label="Choose place" title="Choose place">${icon('brand')}<span>wurld</span>${icon('down')}</button>
        <div class="right">
          ${t.hasGlobe ? `<button id="globe" class="pill glass ground" aria-label="Globe" title="Globe (G)">${icon('globe')}<span>Globe</span></button>` : ''}
          <button id="clock" class="pill glass ground" aria-controls="day" aria-label="Time and weather" title="Time and weather" ${t.hasClock ? '' : 'hidden'}>${icon('sun')}<time></time>${icon('down')}</button>
          ${circle('sound', 'Environmental sound', 'muted', 'glass')}
          ${circle('full', 'Enter full screen', 'full', 'glass')}
          <button id="help" class="circle glass" aria-controls="guide" aria-label="Controls" title="Controls (?)">${icon('help')}</button>
        </div>
      </div>
      <div id="place" class="ground">
        <div class="eyebrow">${icon('pin')}<span id="region"></span></div>
        <div id="heading"><h1></h1><span id="facts"></span></div>
        <div id="actions">
          <button id="fly" class="pill primary">${icon('play')}<span></span></button>
          <button id="choose" class="pill glass" aria-controls="chooser">${icon('view')}Views${icon('up')}</button>
          ${t.hasWalk ? circle('walk', 'Walk on the ground (T)', 'walk', 'glass') : ''}
          ${circle('reset', 'Reset view (R)', 'reset', 'glass')}
        </div>
      </div>
      <div id="transport" class="glass ground" hidden>
        ${circle('toggle', 'Pause', 'pause', 'primary')}
        <div id="playline"><div><span id="playing"></span><span id="counter"></span></div>
          <input id="seek" aria-label="Flight position" type="range" min="0" max="1000" step="1" value="0">
        </div>
        ${circle('skip', 'Next flight', 'next')}${circle('end', 'End flight', 'close')}
      </div>
      <aside id="chart" class="ground">
        <button id="map" class="glass" aria-label="Map" title="Map" aria-controls="atlas">
          <canvas id="mini" width="400" height="400"></canvas><span class="north">N</span>
          <svg id="bearing" viewBox="0 0 20 20" aria-hidden="true"><path fill="#fffcf0" stroke="#233423" stroke-width="1.35" d="m10 1 8 17-8-3-8 3Z"/></svg>
        </button>
        ${panel(
          'atlas',
          'Map',
          `<div id="map-pins"><canvas id="sheet" width="920" height="920"></canvas><span class="north">N</span>
             <svg id="here" viewBox="0 0 20 20" aria-hidden="true"><path fill="#fffcf0" stroke="#233423" stroke-width="1.35" d="m10 1 8 17-8-3-8 3Z"/></svg></div>
           <p class="hint">Choose a numbered view, or click anywhere to go there.</p>`,
        )}
      </aside>
      <div id="space" hidden>
        <p class="eyebrow" id="distance"></p>
        <button id="back" class="pill primary">${icon('pin')}Return to ${esc(t.name)}</button>
      </div>
      <button id="marker" class="glass" hidden>${esc(t.name)}</button>
      <a id="credits" href="./credits.html" target="_blank" rel="noopener">${esc(t.credit)}Credits</a>
      ${panel(
        'worlds',
        'Places',
        `${places}
        ${t.shuffle ? `<a id="shuffle" class="option shuffle" href="${esc(t.shuffle)}">New landscape ${icon('shuffle')}</a>` : ''}
        <button id="share" class="option shuffle">Copy a link to this view ${icon('link')}</button>
        ${t.explore ? `<a class="option" href="${esc(t.explore)}">View in Three.js ${icon('next')}</a>` : ''}
        <a id="studio" class="option shuffle" href="${esc(t.studio)}">Open in Studio ${icon('code')}</a>`,
      )}
      ${panel(
        'day',
        'Time and weather',
        `<output for="hour"></output>
        <input id="hour" aria-label="Local time" type="range" min="0" max="1439" step="1">
        <div id="times"><button>Morning</button><button>Midday</button><button>Evening</button></div>
        <div class="conditions">
          <label>Date<input id="calendar" type="date" min="1900-01-01" max="2100-12-31" required></label>
          <label>Weather<select id="weather">
            ${t.weathers.map(([key, label]) => `<option value="${esc(key)}">${esc(label)}</option>`).join('')}
          </select></label>
          <small id="conditions" title="Where the sun stands"><span id="sunline"></span><span id="skyline"></span></small>
        </div>`,
      )}
      ${panel(
        'guide',
        'Controls',
        `<dl>${controls.map(([what, how]) => `<dt>${what}</dt><dd>${how}</dd>`).join('')}</dl>
        <div class="quality" role="group" aria-label="Picture quality">
          <button data-quality="smooth">Smooth</button><button data-quality="auto">Auto</button><button data-quality="high">High</button>
        </div>
        <button id="hide" class="option">Hide controls <small>Tap scene to show</small></button>
        <a class="option" href="./credits.html" target="_blank" rel="noopener">Sources and credits ${icon('next')}</a>
        <a id="about" class="option" href="./">About WURLD ${icon('next')}</a>`,
      )}
      ${panel('chooser', 'Views', '<div class="places" id="views"></div>')}
      <div id="notice" class="glass" role="status" hidden></div>
    </div>
    <button id="restore" aria-label="Show controls" title="Show controls (H)" class="circle glass" hidden>${icon('view')}</button>
  `
}

/** Keeps the address in step with what is on show, so a link opens the same thing. */
export function change(key: string, value: string | number | null) {
  const url = new URL(location.href)
  if (value == null) url.searchParams.delete(key)
  else url.searchParams.set(key, String(value))
  history.replaceState(null, '', url)
}

/**
 * What every panel shares. One opens at a time, and the whole interface can
 * be put away. `onPanel` hears which panel opened; `onTap` gets a tap on the
 * scene and `onDouble` a double tap, once the interface is showing.
 */
export function hud(
  ui: HTMLElement,
  canvas: HTMLCanvasElement,
  hooks: { onPanel?: (name: string | null) => void; onTap?: (at: [number, number]) => void; onDouble?: (at: [number, number]) => void },
) {
  let menu: string | null = null
  const focus = () => canvas.focus({ preventScroll: true })

  function panel(name: string | null, keyboard = false) {
    for (const b of ui.querySelectorAll('[aria-controls]')) {
      const id = b.getAttribute('aria-controls')!
      el(id).hidden = id !== name
      b.setAttribute('aria-expanded', String(id === name))
    }
    menu = name
    hooks.onPanel?.(name)
    if (name && keyboard) el(name).querySelector<HTMLElement>('input,button:not([data-close]),a')?.focus()
  }
  panel(null)
  ui.querySelectorAll<HTMLElement>('[aria-controls]').forEach((b) => {
    b.onclick = (e) => {
      const name = b.getAttribute('aria-controls')
      panel(menu === name ? null : name, e.detail === 0)
    }
  })
  ui.querySelectorAll<HTMLElement>('[data-close]').forEach((b) => {
    b.onclick = () => {
      panel(null)
      focus()
    }
  })
  document.addEventListener(
    'pointerdown',
    (e) => {
      if (menu && !(e.target as Element).closest('.panel,[aria-controls]')) panel(null)
    },
    true,
  )
  document.addEventListener('focusin', (e) => {
    if (menu && !(e.target as Element).closest('.panel,[aria-controls]')) panel(null)
  })
  const hide = (hidden: boolean) => {
    panel(null)
    el('hud').hidden = hidden
    el('restore').hidden = !hidden
    focus()
  }
  el('restore').onclick = () => hide(false)
  el('hide').onclick = () => hide(true)
  // A tap on the empty scene restores the interface. Drags and pinches are not taps.
  let tap: [number, number] | null = null
  let last = { time: 0, at: [0, 0] as [number, number] }
  canvas.addEventListener('pointerdown', (e) => {
    tap = e.isPrimary && e.button === 0 ? [e.clientX, e.clientY] : null
  })
  canvas.addEventListener('pointerup', (e) => {
    if (tap && Math.hypot(tap[0] - e.clientX, tap[1] - e.clientY) < 5) {
      if (el('hud').hidden) hide(false)
      else if (e.timeStamp - last.time < 380 && Math.hypot(tap[0] - last.at[0], tap[1] - last.at[1]) < 24) {
        last.time = 0
        hooks.onDouble?.(tap)
      } else {
        last = { time: e.timeStamp, at: tap }
        hooks.onTap?.(tap)
      }
    }
    tap = null
  })
  let messageTimer: ReturnType<typeof setTimeout>
  function notify(text: string, seconds = 4.6) {
    const note = el('notice')
    note.textContent = text
    note.hidden = !text
    clearTimeout(messageTimer)
    if (text && seconds > 0) messageTimer = setTimeout(() => (note.hidden = true), seconds * 1000)
  }
  const fullscreen = async () => {
    if (!document.fullscreenEnabled) return
    try {
      if (document.fullscreenElement) await document.exitFullscreen()
      else await document.documentElement.requestFullscreen()
    } catch {
      notify('Full screen is unavailable in this window.')
    }
  }
  const full = el('full')
  full.hidden = !document.fullscreenEnabled
  full.onclick = fullscreen
  document.addEventListener('fullscreenchange', () => {
    const exit = !!document.fullscreenElement
    full.innerHTML = icon(exit ? 'exit' : 'full')
    full.title = exit ? 'Exit full screen' : 'Enter full screen'
    full.setAttribute('aria-label', full.title)
  })
  /** Keys every page has. Returns true once a key has been dealt with. */
  function shortcut(e: KeyboardEvent) {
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
    else if (key === 'f') void fullscreen()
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
    hide,
    get menu() {
      return menu
    },
  }
}
