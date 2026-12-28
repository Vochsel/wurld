import { frameQueue } from '../engine/frames.js'
import { navigation } from './navigation.js'
import { icon } from './icons.js'
import { widgets, cardTotals } from './widgets.js'
import { courseMap } from './map.js'
import { daylight } from './daylight.js'
import { listen } from './listen.js'
import { clamp } from '../engine/shared.js'

const el = (id) => document.getElementById(id)
const elapsed = (s) => Math.floor(s / 60) + ':' + String(Math.floor(s % 60)).padStart(2, '0')
const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches
const change = (key, value) => {
  const url = new URL(location.href)
  if (value == null) url.searchParams.delete(key)
  else url.searchParams.set(key, value)
  history.replaceState(null, '', url)
}
function dissolve(canvas) {
  const snap = document.createElement('canvas')
  snap.id = 'still'
  canvas.after(snap)
  const context = snap.getContext('2d', { alpha: false })
  let animation
  return () => {
    if (reduced()) return
    animation?.cancel()
    snap.width = canvas.width
    snap.height = canvas.height
    context.drawImage(canvas, 0, 0)
    animation = snap.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 520, easing: 'ease-out' })
  }
}

// Keep the ground navigator, the course tour and the Earth camera mutually
// exclusive. A drag during a flight takes control where the camera is now.
export function startViewer(W, site, views, q, failure) {
  const { places, tees } = views
  const stops = views.stops.slice()
  const find = (key) => places.find((v) => v.key === key) ?? stops.find((v) => v.key === key)
  const home = places[0],
    hasCourse = stops.length > 0
  const ui = widgets(W, site, views)
  const canvas = W.rd.domElement,
    fade = dissolve(canvas)
  let current = home,
    menu = null,
    orbit = null,
    loading = false,
    tour = null
  const map = hasCourse ? courseMap(W, stops) : null
  const sky = daylight(W, change)
  const busy = () => loading || !!orbit?.phase
  const nav = navigation(W, manual, busy)
  const focus = () => canvas.focus({ preventScroll: true })

  function panel(name, keyboard = false) {
    for (const b of ui.querySelectorAll('[aria-controls]')) {
      const id = b.getAttribute('aria-controls')
      el(id).hidden = id !== name
      b.setAttribute('aria-expanded', id === name)
    }
    menu = name
    if (name === 'atlas') map?.layout()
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
      else if (!busy() && !tour) {
        const b = canvas.getBoundingClientRect()
        W.water.userData.ripple(
          W.cam,
          (2 * (tap[0] - b.x)) / b.width - 1,
          1 - (2 * (tap[1] - b.y)) / b.height,
          W.floor,
          W.sound,
        )
      }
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
  listen(W, el('sound'), notify)
  function details(s) {
    current = s
    const overview = s === home
    el('region').textContent = overview ? site.region : site.name
    ui.querySelector('h1').textContent = overview ? site.name : s.name
    el('facts').textContent = s.hole
      ? 'Par ' +
        s.hole.par +
        ' · ' +
        s.metres +
        ' m' +
        (tees && views.active !== 'black' ? ' · ' + tees[views.active].name : '')
      : overview && site.seed != null
        ? 'Seed ' + W.settings.seed
        : ''
    el('arrows').hidden = !s.hole
    ui.querySelector('#fly span').textContent =
      s.replay?.label ?? (s.hole ? 'Fly hole' : hasCourse ? 'Fly course' : 'Fly through')
    el('fly').hidden = !s.replay && !s.route && !home.route && !hasCourse
    for (const b of ui.querySelectorAll('[data-view]'))
      b.setAttribute('aria-pressed', b.dataset.view === s.key)
    map?.select(s)
  }
  function setPose(pose, cut = false) {
    // Give narrow mobile screens some additional context either side.
    const extra = clamp((1.17 - W.cam.aspect) * 0.64, 0, 0.38)
    nav.set({ ...pose, fov: pose.fov * (1 + extra) }, cut)
  }
  function stop() {
    if (tour) change('fly', null)
    if (tour?.segment?.route.action) W.crowd.action = undefined
    tour = null
    el('transport').hidden = true
    el('place').hidden = false
  }
  function locationFor(s) {
    change('view', s.hole || s === home ? null : s.key)
    change('hole', s.hole ? s.key : null)
  }
  function manual() {
    if (tour) {
      stop()
      locationFor(current)
    }
    if (menu) panel(null)
    el('reset').hidden = false
  }
  function go(s, animate = true) {
    if (!s || busy()) return
    panel(null)
    stop()
    if (animate) fade()
    details(s)
    setPose(s.pose, true)
    el('reset').hidden = true
    locationFor(s)
    if (animate) focus()
  }
  const adjacent = (dir) => stops[(stops.indexOf(current) + dir + stops.length) % stops.length]
  ui.querySelectorAll('[data-view]').forEach((b) => (b.onclick = () => go(find(b.dataset.view))))
  // Keep selection, keyboard shortcuts, flights and the map on the same
  // playing line. Switching tees leaves the chooser open for another hole.
  const buttons = ui.querySelectorAll('[data-tees]')
  for (const button of buttons)
    button.onclick = () => {
      const key = button.dataset.tees
      if (busy() || tour || key === views.active) return
      views.active = key
      views.stops = tees[key].stops
      stops.splice(0, stops.length, ...tees[key].stops)
      for (const b of buttons) b.setAttribute('aria-pressed', b === button)
      for (const b of ui.querySelectorAll('#holes [data-view]')) {
        const s = find(b.dataset.view)
        b.querySelector('small').textContent = 'Par ' + s.hole.par + ' · ' + s.metres + ' m'
        b.setAttribute('aria-label', s.name + ', par ' + s.hole.par + ', ' + s.metres + ' metres')
      }
      ui.querySelector('.summary').textContent = cardTotals(stops)
      change('tees', key)
      if (current.hole) {
        fade()
        details(find(current.key))
        setPose(current.pose, true)
        el('reset').hidden = true
      }
      map?.layout()
    }
  el('reset').onclick = () => go(current)
  el('prev').onclick = () => go(adjacent(-1))
  el('next').onclick = () => go(adjacent(1))

  function playback() {
    const active = !tour.paused
    const label = active ? 'Pause' : tour.time === tour.duration ? 'Replay' : 'Resume'
    const btn = el('toggle')
    btn.innerHTML = icon(active ? 'pause' : label === 'Replay' ? 'reset' : 'play')
    btn.setAttribute('aria-label', label)
    btn.title = label
  }
  function seek(seconds, step = 0) {
    const t = (tour.time = clamp(seconds, 0, tour.duration))
    const i = tour.segments.findIndex(({ end }) => t < end)
    const segment = tour.segments[i < 0 ? tour.segments.length - 1 : i]
    const { s, start, route } = segment
    const cut = tour.segment !== segment
    if (cut) {
      if (tour.segment?.route.action) W.crowd.action = undefined
      fade()
      tour.segment = segment
      details(s)
      el('playing').textContent = s.hole ? s.name + ' · Par ' + s.hole.par : s.name
      el('skip').hidden = !s.hole
    }
    if (route.action) W.crowd.action = { ...route.action, clock: route.action.clock + (t - start), step }
    setPose(route.frame((t - start) / route.duration), cut || step === 0)
    const pct = t / tour.duration
    el('seek').value = Math.round(pct * 1000)
    el('seek').style.setProperty('--pct', 100 * pct + '%')
    const label = elapsed(t) + ' / ' + elapsed(tour.duration)
    if (label !== el('counter').textContent) {
      el('counter').textContent = label
      el('seek').setAttribute('aria-valuetext', label)
    }
    if (t === tour.duration) {
      tour.paused = true
      playback()
    }
  }
  function play() {
    if (busy() || el('fly').hidden) return
    panel(null)
    if (!tour) {
      const list = current.replay || current.route ? [current] : hasCourse ? stops : [home]
      const origin = current
      let duration = 0
      const segments = list.map((s) => {
        const start = duration
        const route = s.replay ?? s.route
        duration += route.duration
        return { s, start, end: duration, route }
      })
      tour = { origin, duration, segments, time: 0, paused: false }
      change('fly', '1')
      el('transport').hidden = false
      el('place').hidden = true
      seek(0)
    } else if (tour.time >= tour.duration) {
      tour.segment = null
      seek(0)
      tour.paused = false
    } else tour.paused = !tour.paused
    playback()
    focus()
  }
  el('fly').onclick = el('toggle').onclick = play
  el('seek').oninput = (e) => {
    if (!tour) return
    // Form the fraction first so the last tick is exactly the end, even
    // for durations which do not round-trip through a product by 1000.
    seek(tour.duration * (Number(e.target.value) / 1000))
    playback()
  }
  el('skip').onclick = () => {
    if (!tour) return
    if (tour.segments.length === 1) {
      go(adjacent(1))
      play()
    } else seek(tour.segment.end === tour.duration ? 0 : tour.segment.end)
    focus()
  }
  el('end').onclick = () => go(tour?.origin)

  function space() {
    const phase = orbit?.phase
    ui.classList.toggle('orbit', !!phase)
    el('space').hidden = !phase
    el('finish').hidden = phase === 'orbit'
    el('back').hidden = phase === 'in'
    if (!phase) el('marker').hidden = true
  }
  async function globe() {
    if (!site.earth || loading) return
    panel(null)
    focus()
    // Return to the same landmark even if a moving group has walked on
    // while the viewer was in orbit. Reset rejoins it at the new time.
    if (tour || current.follow) manual()
    sky(performance.now(), true)
    if (!orbit?.phase && orbit?.lightVersion !== W.lightVersion) {
      loading = true
      el('globe').classList.add('loading')
      el('globe').disabled = true
      el('clock').disabled = true
      try {
        orbit?.dispose()
        orbit = null
        const { makeOrbit } = await import('../engine/orbit.js')
        orbit = await makeOrbit(W, el('marker'))
      } catch (error) {
        console.warn(error)
        notify('Earth imagery could not load. Try Globe again.')
        return
      } finally {
        loading = false
        el('globe').classList.remove('loading')
        el('globe').disabled = false
        el('clock').disabled = false
      }
    }
    const out = !orbit.phase || orbit.phase === 'in'
    orbit.start(out, nav.focus, innerWidth, innerHeight)
    if (reduced()) orbit.skip()
    change('globe', out ? '1' : null)
    space()
  }
  if (site.earth) el('globe').onclick = globe
  el('back').onclick = el('marker').onclick = globe
  el('finish').onclick = () => orbit?.skip()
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
  addEventListener('keydown', (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey || e.repeat) return
    const key = e.key.toLowerCase()
    if (key === 'escape') {
      if (menu) {
        panel(null)
        focus()
      } else if (el('hud').hidden) hide(false)
      else if (orbit?.phase === 'in') orbit.skip()
      else if (orbit?.phase) globe()
      else if (tour) go(tour.origin)
      return
    }
    if (e.target.matches('input,textarea,select,[contenteditable]')) return
    if (key === 'h') hide(!el('hud').hidden)
    else if (key === 'm' && !el('sound').hidden) el('sound').click()
    else if (key === 'f') fullscreen()
    else if (key === '?') {
      hide(false)
      panel('guide')
    } else if (key === 'g') globe()
    else if (!busy()) {
      if (key === 'r') go(current)
      else if (key === '0') go(home)
      else if (/^[1-9]$/.test(key)) go(stops[+key - 1])
      else if (key === ' ' && !e.target.closest('button,a')) {
        e.preventDefault()
        play()
      }
    }
  })

  addEventListener('resize', () => {
    if (busy()) return
    if (tour) seek(tour.time)
    else if (el('reset').hidden) setPose(current.pose, true)
  })
  const requested = q.get('hole') || q.get('view')
  go(find(requested) || home, false)
  W.frame(0)
  if (q.has('globe') && site.earth) {
    change('fly', null)
    globe()
  } else {
    change('globe', null)
    if (q.has('fly')) play()
  }
  const queue = frameQueue(W.rd.getContext())
  queue.submit()
  let last = performance.now()
  function render(t) {
    if (window.loadError) return
    try {
      if (!queue.ready()) {
        requestAnimationFrame(render)
        return
      }
      const dt = clamp((t - last) * 0.001, 0, 0.07)
      last = t
      const phase = orbit?.phase
      if (!phase) {
        if (!loading) sky(t)
        // Load the golfer before advancing off the tee. A held camera
        // also holds the stroke without freezing the rest of the world.
        const waiting = tour?.time === 0 && tour.segment.route.action && W.crowd.waiting
        if (tour && !tour.paused && !waiting) seek(tour.time + dt, dt)
        else if (!tour && current.follow && el('reset').hidden && !reduced())
          setPose(current.follow(W.time + dt))
        else {
          if (tour?.segment?.route.action) W.crowd.action.step = 0
          nav.step(dt)
        }
      }
      if (!orbit?.tick(dt, innerWidth, innerHeight, !reduced())) W.frame(dt)
      W.sound?.frame(orbit?.phase ? orbit.opacity : 0)
      if (phase) {
        if (phase !== orbit.phase) space()
        const h = orbit.altitude
        el('distance').textContent =
          h > 2000 ? Math.round(h / 1000).toLocaleString('en-AU') + ' km' : Math.round(h) + ' m'
      } else map?.update(nav.focus)
      queue.submit()
      requestAnimationFrame(render)
    } catch (err) {
      failure(err)
    }
  }
  requestAnimationFrame(render)
  return {
    get phase() {
      return orbit?.phase || (loading ? 'loading' : tour ? (tour.paused ? 'paused' : 'playing') : 'ground')
    },
    get current() {
      return current
    },
    get focus() {
      return nav.focus
    },
    views,
  }
}
