// The last four kilometres of the approach. Bake a nadir view of the
// same outlines, in metres east and north, that the street scene uses.
import * as THREE from 'three'
import { dice } from '../geo.js'

export function aerial(m, site, size = 4096) {
  const { night, desert, urban } = site
  const city = urban > 0.5
  const rand = dice(91201),
    pick = (a) => a[Math.floor(rand() * a.length)]
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = size
  const c = canvas.getContext('2d', { alpha: false })
  c.setTransform(size/4096, 0, 0, -size/4096, size/2, size/2)
  c.lineCap = c.lineJoin = 'round'
  c.fillStyle = night ? '#151c2c' : desert ? '#a07c5c' : city ? '#6a7263' : '#435941'
  c.fillRect(-2048, -2048, 4096, 4096)

  const path = (p, i = 0) => {
    c.moveTo(p[i], p[i + 1])
    for (let j = i + 2; j < p.length; j += 2) c.lineTo(p[j], p[j + 1])
  }
  function plots(group, ink, edge, width) {
    c.fillStyle = ink
    if (edge) {
      c.strokeStyle = edge
      c.lineWidth = width
    }
    for (const shape of group) {
      c.beginPath()
      for (const ring of shape) {
        path(ring)
        c.closePath()
      }
      if (edge) c.stroke()
      c.fill('evenodd')
    }
  }
  function lines(group, ink, scale = 1, margin = 0, min = 0) {
    c.strokeStyle = ink
    for (const line of group) {
      if (line[0] < min) continue
      c.beginPath()
      path(line, 1)
      c.lineWidth = line[0] * scale + margin
      c.stroke()
    }
  }
  const { wide, area } = m
  const green = night ? '#0f1b21' : desert ? '#726f43' : '#354e32'
  plots(wide.green, green)
  plots(area.green, green)
  plots(area.wood, night ? '#0a151b' : '#233e2c')
  plots(area.pitch, night ? '#202f31' : '#758354')
  plots(area.sand, night ? '#353343' : '#c8b68f')
  plots(area.plaza, night ? '#302936' : '#999485')
  const water = night ? '#061328' : desert ? '#35565b' : '#215565'
  plots(wide.water, water, night ? '#222637' : city ? '#919681' : '#a0a487', 8)
  plots(area.water, water)
  plots(area.pool, night ? '#107a9f' : '#52aabe')
  for (const group of [wide.stream, m.stream]) lines(group, desert ? '#be9b71' : water, 1.2, 1)
  lines(wide.road, night ? '#342f393b' : '#948b7861', 2.7, 12, 4)
  if (night) {
    lines(wide.road, '#f7913609', 2.2, 15, 7)
    lines(wide.road, '#dc925a0d', 1.06, 4, 5)
    lines(wide.road, '#ffdca61d', 0.48, 1)
    lines(m.road, '#ffbe851c', 0.79, 2, 5)
    lines(wide.road, '#ffc57641', 0.124, 0.7, 11)
  } else {
    lines(wide.road, desert ? '#776457' : '#878682', 1, 1)
    lines(m.road, desert ? '#705e53' : '#6c6866', 1, 1)
    lines(m.road, '#b8b29e', 0.06, 1, 8)
  }
  lines(m.rail, night ? '#182031' : '#514841')
  const buildings = m.buildings.map((b) => ({ ring: b.slice(3), h: b[0] })).concat(m.hero)
  if (!night) {
    c.fillStyle = '#0a142757'
    for (const { ring, h } of buildings) {
      c.save()
      c.translate(h * 0.63, -h * 0.36)
      c.beginPath()
      path(ring)
      c.fill()
      c.restore()
    }
  }
  for (const { ring, h } of buildings) {
    c.beginPath()
    path(ring)
    c.closePath()
    c.fillStyle = night
      ? pick(['#181f32', '#1c253c', '#242944', '#202740', '#32354a'])
      : pick(desert ? ['#aa8975', '#be9e7c', '#805843', '#c1ad91'] : ['#999d95', '#b5b7ad', '#737979', '#90604c', '#ceccc1', '#505356'])
    c.fill()
    c.lineWidth = Math.min(3, h * 0.031 + 1)
    c.strokeStyle = night ? pick(['#ffa33844', '#47627f', '#936343', '#293243', '#ffe09755']) : '#ead9b375'
    c.stroke()
    if (night && (rand() < 0.28 || h > 25)) {
      c.fillStyle = pick(['#fdd18e', '#ffeca6', '#8cdafa', '#fbac57'])
      const j = Math.floor(rand() * ring.length * 0.5) * 2
      c.fillRect(ring[j], ring[j + 1], 4, 4)
    }
  }
  if (night) {
    c.globalCompositeOperation = 'screen'
    for (const p of [...wide.road, ...m.road]) {
      if (p[0] < 4) continue
      const cool = rand() < 0.41
      const lamp = () => (cool ? pick(['#71acde', '#ede9dc', '#aff5ff']) : pick(['#efa057', '#fce0a2', '#ffcca2']))
      for (let i = 3; i < p.length; i += 2) {
        const x = p[i - 2],
          y = p[i - 1],
          dx = p[i] - x,
          dy = p[i + 1] - y
        const steps = Math.hypot(dx, dy) / (18 + rand() * 24)
        for (let j = rand(); j < steps; j++) {
          const a = x + (dx * j) / steps,
            b = y + (dy * j) / steps
          const size = 1.58 + rand() * 2.8
          c.globalAlpha = 0.44 + 0.51 * rand()
          c.fillStyle = lamp()
          c.fillRect(a - size / 2, b - size / 2, size, size)
          c.fillStyle = cool ? '#aad5ff25' : '#ff924b2b'
          c.beginPath()
          c.arc(a, b, 6.9, 0, 2 * Math.PI)
          c.fill()
          if (rand() < 0.51) {
            const cycle = ((rand() < 0.5 ? -1 : 1) * (p[0] * 0.51 + 3 + rand() * 18)) / Math.hypot(dx, dy)
            c.fillStyle = lamp()
            c.fillRect(a - 2 + dy * cycle, b - 2 - dx * cycle, 3 + rand() * 2, 2 + rand() * 3)
          }
        }
      }
    }
  } else {
    for (const [x, y, , r] of m.trees) {
      c.fillStyle = '#121b2280'
      c.beginPath()
      c.arc(x + r, y - r, r * 1.4, 0, 2 * Math.PI)
      c.fill()
      c.fillStyle = pick(desert ? ['#51502c', '#646340'] : ['#243f29', '#3e552d', '#4d6339'])
      c.beginPath()
      c.arc(x, y, r * 1.29, 0, 2 * Math.PI)
      c.fill()
    }
  }
  return new THREE.CanvasTexture(canvas)
}
