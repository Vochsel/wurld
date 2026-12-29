// The map: the place from above, drawn from the scene's own ground, cover and
// water grids. North is up. Everything but the little bearing arrow is drawn
// once, so moving the camera never redraws it.

import type { Grid } from './ground'
import { el } from './ui'

export interface Pin {
  key: string
  label: string
  name: string
  x: number
  z: number
}

const mixc = (a: number[], b: number[], t: number) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]

/** The grids as a picture, a pixel a cell: tinted by height, shaded from the north-west. */
function paint(grid: Grid): HTMLCanvasElement {
  const n = grid.n
  const paper = document.createElement('canvas')
  paper.width = paper.height = n
  const context = paper.getContext('2d')!
  const image = context.createImageData(n, n)
  let low = Infinity
  let high = -Infinity
  for (let i = 0; i < n * n; i++) {
    low = Math.min(low, grid.height[i])
    high = Math.max(high, grid.height[i])
  }
  const range = Math.max(1, high - low)
  const cellX = grid.sizeX / n
  const cellZ = grid.sizeZ / n
  const LOW = [52, 84, 62]
  const HIGH = [150, 172, 118]
  const TREES = [38, 68, 52]
  const BUILT = [222, 214, 188]
  const WATER = [112, 164, 172]
  for (let j = 0; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const at = j * n + i
      const h = grid.height[at]
      const east = grid.height[j * n + Math.min(n - 1, i + 1)] - grid.height[j * n + Math.max(0, i - 1)]
      const south = grid.height[Math.min(n - 1, j + 1) * n + i] - grid.height[Math.max(0, j - 1) * n + i]
      // Slopes that face north-west are lit.
      const shade = Math.max(0.62, Math.min(1.3, 1 + 0.9 * (east / (2 * cellX) + south / (2 * cellZ))))
      let colour = mixc(LOW, HIGH, Math.pow((h - low) / range, 0.8)).map((c) => c * shade)
      const cover = grid.cover[at]
      if (cover > 0) colour = mixc(colour, TREES, Math.min(0.78, 0.25 + cover / 22))
      else if (cover < 0) colour = mixc(colour, BUILT, 0.82)
      if (grid.water[at] > h + 0.01) colour = WATER
      image.data[4 * at] = colour[0]
      image.data[4 * at + 1] = colour[1]
      image.data[4 * at + 2] = colour[2]
      image.data[4 * at + 3] = 255
    }
  }
  context.putImageData(image, 0, 0)
  return paper
}

export function makeMap(
  grid: Grid,
  pins: Pin[],
  routes: [number, number][][],
  go: { pin: (key: string) => void; point: (x: number, z: number) => void },
) {
  const mini = el<HTMLCanvasElement>('mini')
  const sheet = el<HTMLCanvasElement>('sheet')
  const bearing = el('bearing')
  const here = el('here')
  const holder = el('map-pins')
  const paper = paint(grid)
  const u = (x: number) => (x - grid.minX) / grid.sizeX
  const v = (z: number) => (z - grid.minZ) / grid.sizeZ

  for (const old of holder.querySelectorAll('button')) old.remove()
  const labels = pins.map((pin) => {
    const b = document.createElement('button')
    b.dataset.pin = pin.key
    b.setAttribute('aria-label', pin.name)
    b.title = pin.name
    b.textContent = pin.label
    b.onclick = (e) => {
      e.stopPropagation()
      go.pin(pin.key)
    }
    holder.appendChild(b)
    return b
  })
  holder.onclick = (e) => {
    if ((e.target as Element).closest('button')) return
    const box = holder.getBoundingClientRect()
    go.point(grid.minX + ((e.clientX - box.x) / box.width) * grid.sizeX, grid.minZ + ((e.clientY - box.y) / box.height) * grid.sizeZ)
  }

  // Two views close together would put one button on top of the other.
  // Spread the labels apart without moving the map.
  function layout() {
    if (!holder.clientWidth || !labels.length) return
    const gap = (labels[0].offsetWidth + 4) / holder.clientWidth
    const points = pins.map((pin, i) => ({ b: labels[i], x: u(pin.x), z: v(pin.z) }))
    for (let step = 0; step < 8; step++)
      for (const [i, p] of points.entries())
        for (const q of points.slice(i + 1)) {
          const dx = p.x - q.x
          const dz = p.z - q.z
          const d = Math.hypot(dx, dz)
          if (d >= gap) continue
          const x = ((d ? dx / d : 1) * (gap - d)) / 2
          const z = ((d ? dz / d : 0) * (gap - d)) / 2
          p.x += x
          p.z += z
          q.x -= x
          q.z -= z
        }
    for (const { b, x, z } of points) {
      b.style.left = 100 * Math.min(0.96, Math.max(0.04, x)) + '%'
      b.style.top = 100 * Math.min(0.96, Math.max(0.04, z)) + '%'
    }
  }
  new ResizeObserver(layout).observe(holder)

  function select(key: string | null) {
    for (const b of labels) b.setAttribute('aria-pressed', String(b.dataset.pin === key))
    for (const canvas of [mini, sheet]) {
      const g = canvas.getContext('2d')!
      g.imageSmoothingQuality = 'high'
      g.clearRect(0, 0, canvas.width, canvas.height)
      g.drawImage(paper, 0, 0, canvas.width, canvas.height)
      g.save()
      g.scale(canvas.width, canvas.height)
      g.lineCap = g.lineJoin = 'round'
      g.strokeStyle = 'rgba(255,249,230,.82)'
      g.lineWidth = canvas === mini ? 0.012 : 0.0055
      g.setLineDash(canvas === mini ? [0.03, 0.03] : [0.014, 0.012])
      for (const line of routes) {
        g.beginPath()
        line.forEach(([x, z], i) => (i ? g.lineTo(u(x), v(z)) : g.moveTo(u(x), v(z))))
        g.stroke()
      }
      // The little map has no buttons: mark the views with dots.
      if (canvas === mini) {
        g.setLineDash([])
        for (const pin of pins) {
          g.fillStyle = pin.key === key ? '#fffdf1' : 'rgba(255,253,241,.55)'
          g.beginPath()
          g.arc(u(pin.x), v(pin.z), pin.key === key ? 0.026 : 0.016, 0, 2 * Math.PI)
          g.fill()
        }
      }
      g.restore()
    }
  }

  let last = ''
  /** Moves the bearing arrows to where the camera is and the way it looks. */
  function update(x: number, z: number, yaw: number) {
    // On the round map the arrow stops at the rim when the camera is beyond it.
    const dx = u(x) - 0.5
    const dz = v(z) - 0.5
    const s = Math.min(1, 0.4 / (Math.hypot(dx, dz) || 1))
    const style = [(50 + 100 * dx * s).toFixed(2), (50 + 100 * dz * s).toFixed(2), yaw.toFixed(3), u(x).toFixed(4), v(z).toFixed(4)]
    if (last === String(style)) return
    last = String(style)
    bearing.style.left = style[0] + '%'
    bearing.style.top = style[1] + '%'
    bearing.style.transform = `translate(-50%,-50%) rotate(${style[2]}rad)`
    here.style.left = 100 * Math.min(1, Math.max(0, u(x))) + '%'
    here.style.top = 100 * Math.min(1, Math.max(0, v(z))) + '%'
    here.style.transform = `translate(-50%,-50%) rotate(${style[2]}rad)`
  }
  select(null)
  return { layout, select, update }
}
