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
  failure(new Error('The graphics context was lost. Reload to rebuild the scene.'))
})

// Landscapes and venues each have a renderer, and each renderer changes the
// shaders inside three.js. Load only the one this world needs.
const pages = { landscape: () => import('./landscape.js'), venue: () => import('./venue.js') }

async function start() {
  const id = q.get('world') || 'teven'
  if (!Object.hasOwn(recipes, id))
    throw new Error('Unknown world. Available worlds include ' + Object.keys(recipes).join(', '))
  const site = sites[id]
  const [recipe, page] = await Promise.all([recipes[id](), pages[site.kind || 'landscape']()])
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
  await page.open({ canvas, id, site, recipe, settings, q, number, failure })
  veil.classList.add('gone')
  window.ready = true
}
start().catch(failure)
