import { settleFrame } from './engine/frames.js'
import { listenAlong } from './engine/listener.js'
import { startViewer } from './viewer/viewer.js'
import { world } from './engine/world.js'
import { shot } from './engine/track.js'
import { recipes, sites } from './worlds.js'

const canvas = document.getElementById('stage'),
  veil = document.getElementById('veil'),
  status = document.getElementById('say')
const q = new URLSearchParams(location.search)
const number = (key, otherwise, low, high) => {
  const value = Number(q.get(key))
  return q.get(key) && Number.isFinite(value) && value >= low && value <= high ? value : otherwise
}

function failure(error) {
  window.loadError = error?.message || String(error)
  console.error(error)
  veil.classList.remove('gone')
  status.textContent = window.loadError
  const refresh = document.createElement('button')
  refresh.textContent = 'Reload'
  refresh.onclick = () => location.reload()
  status.append(' ', refresh)
}
canvas.addEventListener('webglcontextlost', (e) => {
  e.preventDefault()
  failure(new Error('The graphics context was lost. Reload to rebuild the landscape.'))
})

async function start() {
  const id = q.get('world') || 'teven'
  if (!Object.hasOwn(recipes, id))
    throw new Error('Unknown world. Available worlds include ' + Object.keys(recipes).join(', '))
  const site = sites[id],
    recipe = await recipes[id]()
  document.title = site.name + ' · wurld'
  const smooth = matchMedia('(pointer:coarse)').matches
  const settings = {
    film: q.has('film'),
    people: q.get('people') !== '0',
    legacy: q.get('people') === 'legacy',
    seed: Math.trunc(number('seed', site.seed ?? 1, -2147483648, 2147483647)),
    quality: ['auto', 'smooth', 'high'].includes(q.get('quality'))
      ? q.get('quality')
      : smooth
        ? 'smooth'
        : 'auto',
    day: q.get('day'),
    weather: q.get('weather'),
    tees: q.get('tees'),
    fstop: number('fstop', undefined, 0, 32),
    ratio: number('ratio', undefined, 0.33, 3),
    say: async (text) => {
      status.textContent = text
      await new Promise((resolve) => setTimeout(resolve, 16))
    },
  }
  const W = (window.W = await world(canvas, id, recipe, settings))
  W.time = number('at', W.time, 0, 86400)
  const size = () => W.size(innerWidth, innerHeight)
  size()
  addEventListener('resize', size)
  W.setHour(number('hour', W.plan.start.hour, 0, 24))
  const views = recipe.views?.(W) ?? {
    places: [{ key: 'overview', name: site.name, pose: shot(W, 80, 70, 126, 0, 1, 0, 48) }],
    stops: [],
  }
  if (!q.has('still')) window.app = startViewer(W, site, views, q, failure)
  else {
    window.views = views
    if (settings.film) {
      const { planFilm, filmPoses } = await import('./engine/film.js')
      window.filmPoses = filmPoses
      window.planFilm = (shots, cuts, fps) =>
        planFilm(W, views, shots, cuts, fps, new URLSearchParams(location.search))
    }
    window.sampleListener = (take, duration) => listenAlong(W, take, duration)
    window.settleFrame = (count) => settleFrame(W, count)
    if (site.earth)
      window.prepareGlobe = async () => {
        const { makeOrbit } = await import('./engine/orbit.js')
        return makeOrbit(W, null)
      }
    const requested = q.get('hole') || q.get('view')
    const { pose } = [...views.places, ...views.stops].find((s) => s.key === requested) || views.places[0]
    W.cam.position.copy(pose.eye)
    W.cam.fov = pose.fov
    W.cam.focus = pose.eye.distanceTo(pose.aim)
    W.cam.lookAt(pose.aim)
    W.cam.updateProjectionMatrix()
    W.frame(0)
    if (W.crowd) {
      while (W.crowd.waiting) await new Promise((resolve) => setTimeout(resolve, 40))
      W.frame(0)
    }
  }
  veil.classList.add('gone')
  window.ready = true
}
start().catch(failure)
