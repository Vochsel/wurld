// The stills and their destinations are the same Three.js scenes. Only start
// the separate Rust engine when the editable oak reaches the viewport.
const hero = document.getElementById('hero')!
const picker = hero.querySelector<HTMLElement>('.worlds')!
const buttons = [...picker.querySelectorAll('button')]
const images = [...hero.querySelectorAll<HTMLImageElement>('.panorama img')]
const visit = hero.querySelector<HTMLAnchorElement>('#visit')!
const tour = hero.querySelector<HTMLAnchorElement>('#tour')!
const rust = hero.querySelector<HTMLAnchorElement>('#rust-view')!
let index = 0

function select(next: number) {
  index = (next + buttons.length) % buttons.length
  const selected = buttons[index]
  const { world, region, hour, view } = selected.dataset
  const params = new URLSearchParams({ world: world! })
  if (view) params.set('view', view)
  if (hour) params.set('hour', hour)
  buttons.forEach((button, i) => {
    button.setAttribute('aria-pressed', String(i === index))
    images[i].setAttribute('aria-hidden', String(i !== index))
  })
  hero.querySelector('#scene-title')!.textContent = selected.textContent!.trim()
  hero.querySelector('#region')!.textContent = region!
  visit.setAttribute('href', 'explore/index.html?' + params)
  tour.setAttribute('href', 'explore/index.html?' + params + '&fly')
  tour.querySelector('span')!.textContent = selected.dataset.tour!
  rust.setAttribute('href', 'viewer.html?world=' + world)
}

buttons.forEach((button, i) => button.addEventListener('click', () => select(i)))
picker.hidden = false
picker.addEventListener('keydown', (e) => {
  if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return
  e.preventDefault()
  select(buttons.indexOf(document.activeElement as HTMLButtonElement) + (e.key === 'ArrowRight' ? 1 : -1))
  buttons[index].focus({ preventScroll: true })
})

let swipe: { x: number; y: number } | null = null
hero.addEventListener('pointerdown', (e) => {
  if (e.pointerType === 'touch' && e.isPrimary) swipe = { x: e.clientX, y: e.clientY }
})
hero.addEventListener('pointercancel', () => (swipe = null))
hero.addEventListener('pointerup', (e) => {
  if (!swipe || !e.isPrimary) return
  const dx = e.clientX - swipe.x
  const dy = e.clientY - swipe.y
  swipe = null
  if (Math.abs(dx) > Math.max(50, Math.abs(dy) * 2)) select(index + (dx < 0 ? 1 : -1))
})

const observer = new IntersectionObserver((entries) => {
  if (!entries.some((entry) => entry.isIntersecting)) return
  observer.disconnect()
  import('./main').catch(() => {
    document.getElementById('status')!.textContent = 'The oak preview could not load. Reload this page to try again.'
  })
})
observer.observe(document.getElementById('stage')!)
