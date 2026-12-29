import { clamp } from '../engine/curves.js'
import { daylight } from './daylight.js'
import { change, hud } from './hud.js'
import { icon } from './icons.js'
import { widgets } from './widgets.js'

const el = (id) => document.getElementById(id)
const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches

const controls = (rooms) => [
  ['Orbit', 'Drag'],
  ['Zoom', 'Scroll or pinch'],
  ['Pan', 'Shift + drag or two fingers'],
  ['Outside / other views', '0 / 1 – ' + rooms],
  ['Play / stop', 'Space'],
  ['Reset view', 'R'],
  ['Hide / show controls', 'H'],
  ['Close / return', 'Esc'],
]

// The controls for a building. Its rooms open from the views list, and the
// play button hands the camera to the kit's own moving shots.
export function startVenue(W, site, views, q) {
  const { places } = views,
    home = places[0],
    { scene } = W
  const ui = widgets(W, site, { ...views, controls: controls(places.length - 1) })
  const page = hud(ui, W.rd.domElement)
  const sky = daylight(W, change, { night: true })
  el('sound').hidden = true
  let current = home,
    playing = false

  function details() {
    const outside = current === home
    el('region').textContent = outside ? site.region : site.name
    ui.querySelector('h1').textContent = outside ? site.name : current.name
    el('facts').textContent = current.facts || ''
    const label = playing ? 'Stop' : current.room ? 'Walk through' : 'Fly round'
    el('fly').innerHTML = icon(playing ? 'pause' : 'play') + '<span>' + label + '</span>'
    el('fly').hidden = reduced()
    for (const b of ui.querySelectorAll('[data-view]'))
      b.setAttribute('aria-pressed', b.dataset.view === current.key)
  }
  // The kit ends its own shots when you take hold of the picture.
  W.onMode((filming) => {
    if (playing === filming) return
    playing = filming
    change('fly', filming ? '1' : null)
    details()
  })
  function go(s, focus = true) {
    if (!s) return
    page.panel(null)
    current = s
    scene.film(false, true)
    W.show(s)
    el('reset').hidden = true
    change('view', s === home ? null : s.key)
    details()
    if (focus) page.focus()
  }
  function play() {
    if (el('fly').hidden) return
    page.panel(null)
    el('reset').hidden = true
    // A fixed camera has nowhere to go back to, so stopping returns to its spot.
    if (playing && current.pose) go(current)
    else scene.film(!playing)
    page.focus()
  }
  ui.querySelectorAll('[data-view]').forEach(
    (b) => (b.onclick = () => go(places.find((s) => s.key === b.dataset.view))),
  )
  el('fly').onclick = play
  el('reset').onclick = () => go(current)
  scene.ctl.addEventListener('start', () => {
    if (page.menu) page.panel(null)
    el('reset').hidden = false
  })
  addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey || e.repeat) return
    const key = e.key.toLowerCase(),
      typing = e.target.matches('input,textarea,select,[contenteditable]')
    if ((key === 'escape' || !typing) && page.shortcut(e)) return
    if (key === 'escape') {
      if (playing) play()
      return
    }
    if (typing) return
    if (key === 'r') go(current)
    else if (/^\d$/.test(key)) go(places[+key])
    else if (key === ' ' && !e.target.closest('button,a')) {
      e.preventDefault()
      play()
    }
  })

  const requested = q.get('view')
  go(places.find((s) => s.key === requested) || home, false)
  if (q.has('fly')) play()
  // The kit draws every frame itself. This keeps its clock and the weather going.
  let last = performance.now()
  function tick(now) {
    if (window.loadError) return
    W.time += clamp((now - last) / 1000, 0, 0.07)
    last = now
    W.air()
    sky(now)
    requestAnimationFrame(tick)
  }
  requestAnimationFrame(tick)
  return {
    get phase() {
      return playing ? 'playing' : 'ground'
    },
    get current() {
      return current
    },
    views,
  }
}
