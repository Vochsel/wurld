// The survey gives us roofs and centrelines but no property entrances.
// Work in the local frame of each kerb, x from the house to the gutter.
import * as THREE from 'three'
import { Blocks, areaOf, ccw, dice, groundOf, inside, pairs } from '../geo.js'
import { cars } from '../life/cars.js'
import { vehicles } from './vehicles.js'

const circle = [6.46, -32.96]
const fromIsland = (x, y) => Math.hypot(x - circle[0], y - circle[1])
const local = (x, y, c, s) => (u, v) => [x + u * c - v * s, y + u * s + v * c]

function plots(m) {
  const random = dice(141067),
    lots = [],
    edges = []
  const streets = m.road.filter(([w]) => w > 4)
  for (const [w, ...q] of streets)
    for (let i = 2; i < q.length; i += 2) {
      const x = q[i - 2],
        y = q[i - 1],
        dx = q[i] - x,
        dy = q[i + 1] - y
      const length = Math.hypot(dx, dy)
      if (length > 2) edges.push({ x, y, c: dx / length, s: dy / length, length, kerb: w / 2 + (w >= 6 && w < 14 ? 1.2 : 0) })
    }
  const houses = m.buildings.filter((b) => Math.hypot(b[3], b[4]) < 321).map(([height, , , ...q]) => ({ height, ring: ccw(pairs(q)) }))
  const avoid = houses
    .map((b) => b.ring)
    .concat(
      m.hero.map((h) => pairs(h.ring)),
      m.area.pool.map((g) => pairs(g[0]))
    )
  const clear = (x, y) => fromIsland(x, y) > 16.6 && Math.hypot(x - 1, y - 3) > 16.6 && !avoid.some((r) => inside(x, y, r))
  for (const { height, ring } of houses) {
    if (height > 7.8 || areaOf(ring) < 49 || areaOf(ring) > 490 || Math.hypot(...ring[0]) > 258) continue
    let best
    for (let j = 0; j < ring.length; j++) {
      const [a, b] = ring[j],
        [u, v] = ring[(j + 1) % ring.length]
      const len = Math.hypot(u - a, v - b)
      if (len < 4.81) continue
      const along = 0.5 + (random() < 0.5 ? 1 : -1) * Math.max(0, 0.5 - 2.21 / len)
      const x = a + (u - a) * along,
        y = b + (v - b) * along
      for (const road of edges) {
        const dx = road.x - x,
          dy = road.y - y
        const position = -dx * road.c - dy * road.s
        if (position < -0.65 || position > road.length + 0.65) continue
        const d = dx * road.s - dy * road.c
        const run = Math.abs(d) - road.kerb
        const c = Math.sign(d) * road.s,
          s = -Math.sign(d) * road.c
        const facing = ((v - b) * c - (u - a) * s) / len
        if (facing < 0.72 || run < 3.34 || run > 31) continue
        const score = run + 12 * (1 - facing)
        if (score >= best?.score) continue
        best = { score, run, x, y, c, s, len, along, at: local(x, y, c, s) }
      }
    }
    if (!best) continue
    const { run, at, x, y } = best
    const free = (u, v) => {
      const [a, b] = at(u, v)
      if (!clear(a, b)) return false
      return !lots.some((t) => {
        const dx = a - t.x,
          dy = b - t.y,
          length = dx * t.c + dy * t.s
        return length > -0.5 && length < t.run + 0.1 && Math.abs(dx * t.s - dy * t.c) < 1.64
      })
    }
    const available = (side) => {
      for (let u = 1.4; u < run; u += 1.36) if (!free(u, side)) return false
      return true
    }
    if (![-1.45, 0, 1.45].every(available)) continue
    const side = best.along < 0.5 ? 1 : -1
    // No two houses own the same piece of footpath.
    const w = Math.min(11.93, best.len - 2.92)
    let frontage = 1.86
    while (frontage < w && free(run - 3.17, side * frontage)) frontage += 0.46
    lots.push({
      ...best,
      side,
      frontage,
      verge: run - 3.17,
      car: run > 9.64 && random() > 0.39,
      tint: ['#7e874c66', '#4f6a3766', '#a6965d61', '#57824772', '#6b823b69'][Math.floor(random() * 5)],
      pave: ['#b2aa96', '#b69880', '#938c7d', '#a8a398'][Math.floor(random() * 4)],
    })
  }
  return lots
}

// Small pitched caps, palings and rails follow the terrain under each lot.
function scenery(m, scene, keep, night, lots, batches) {
  const ground = groundOf(m),
    blocks = new Blocks(),
    random = dice(2974)
  const autos = new THREE.Group(),
    lot = cars(autos, keep, night, lots.length || 1, batches ? { ...vehicles, cabin:true } : vehicles)
  lot.begin()
  function post(at, x, y, w, d, base, h, colour) {
    const ring = [
      [x - w, y - d],
      [x + w, y - d],
      [x + w, y + d],
      [x - w, y + d],
    ].map(([p, q]) => at(p, q))
    const foot = ground(...at(x, y)) + base
    blocks.walls(ring, foot, foot + h, colour)
    blocks.cap(ring, foot + h, colour)
  }
  const palette = ['#7b8980', '#a69379', '#f4ede3', '#6a5540', '#6d7565', '#bebeb2'].map((h) => new THREE.Color(h).toArray())
  const choose = (L) => L[Math.floor(random() * L.length)]
  for (const item of lots) {
    const { at, c, s, x, y, side, verge, frontage } = item
    if (item.car) {
      const [X, Y] = at(3.9, 0.05)
      const a = Math.atan2(c, -s) + (random() < 0.5 ? Math.PI : 0)
      const h = ground(X, Y)
      const slope = h - ground(X + Math.sin(a), Y - Math.cos(a))
      const across = h - ground(X + Math.cos(a), Y + Math.sin(a))
      if (Math.abs(slope) < 0.137 && Math.abs(across) < 0.078) {
        const paint = new THREE.Color(choose(['#a2adb4', '#f0ede4', '#3a4449', '#a73d35', '#86857d', '#233d57']))
        lot.draw({ kind: choose(['sedan', 'hatch', 'suv', 'ute']), paint }, X, h + 0.014, -Y, a, { on: 0, pitch: slope })
      } else item.car = false
    }
    if (frontage < 3.45) continue
    const tone = choose(palette)
    const near = Math.hypot(x, y) < 113
    const height = 0.76 + random() * 0.43
    const count = Math.max(1, Math.round((frontage - 2) / 1.96))
    const pitch = (frontage - 2) / count
    const full = random() < 0.54
    for (let z = 0; z <= count; z++) {
      const v = (2 + z * pitch) * side
      post(at, verge, v, 0.072, 0.072, -0.15, height + 0.257, tone)
      if (z === count) break
      for (const h of [0.17, height - 0.12]) post(at, verge - 0.024, v + side * pitch * 0.5, 0.037, pitch * 0.51, h, 0.107, tone)
      if (full || !near) post(at, verge, v + side * pitch * 0.5, 0.046, pitch * 0.501, -0.155, height + 0.173, tone)
      else
        for (let i = 1; i < 11; i++) post(at, verge + 0.048, v + (side * pitch * i) / 11, 0.031, pitch * 0.032, -0.04, height + 0.053, tone)
    }
    if (near) {
      post(at, verge + 0.16, side * 2, 0.172, 0.171, 0.763, 0.279, choose(palette))
      post(at, verge + 0.336, side * 2, 0.008, 0.13, 0.931, 0.045, [0.043, 0.047, 0.052])
    }
  }
  const [cx, cy] = circle
  const g = ground(cx, cy)
  function disc(radius, h, colour) {
    const ring = Array.from({ length: 56 }, (_, i) => [
      cx + radius * Math.cos((i * Math.PI) / 28),
      cy + radius * Math.sin((i * Math.PI) / 28),
    ])
    blocks.walls(ring, g - 0.31, g + h, colour)
    blocks.cap(ring, g + h, colour)
  }
  disc(2.14, 0.18, [0.52, 0.48, 0.42])
  disc(1.988, 0.19, [0.091, 0.072, 0.049])
  lot.end()
  for (const mesh of autos.children) {
    keep(mesh)
    mesh.castShadow = true
  }
  lot.park(batches)
  scene.add(autos)
  const works = new THREE.Mesh(keep(blocks.geometry()), keep(new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.76 })))
  works.castShadow = works.receiveShadow = true
  scene.add(works)
}

// Uniform area on a disc, with the tallest plants towards its centre.
export function plantIsland(plants, ground) {
  const [x, y] = circle,
    height = ground(x, y) + 0.177
  for (let j = 0; j < 36; j++) {
    const radius = 1.7 * Math.sqrt(j / 36)
    const k = j % 3 === 0 ? 'agave' : j % 3 === 1 ? 'shrub' : 'fern'
    plants.push({
      k,
      x: x + radius * Math.cos(2.4 * j),
      z: -y - radius * Math.sin(2.4 * j),
      y: height,
      r: 0.69 - 0.194 * radius,
      h: 0.78,
      near: true,
    })
  }
}

// The mapped traffic circle has a diameter of 17 m. Repaint the crowned
// apron in one pass so the ink from six individual road ends can't cross it.
function island(ctx) {
  ctx.save()
  ctx.translate(...circle)
  ctx.beginPath()
  ctx.arc(0, 0, 13.06, 0, 2 * Math.PI)
  ctx.fillStyle = '#7a7975'
  ctx.fill()
  function ring(r, w, col, a = 0, b = Math.PI * 2) {
    ctx.beginPath()
    ctx.arc(0, 0, r, a, b)
    ctx.strokeStyle = col
    ctx.lineWidth = w
    ctx.stroke()
  }
  for (const r of [6.66, 8.14, 10.65, 12.14]) ring(r, 0.64, '#44332a13')
  for (let i = 0; i < 15; i++) ring(4.46, 0.197, '#efe5d6d6', i * 0.4189, i * 0.4189 + 0.27)
  ring(2.616, 2.79, '#ad907c')
  ring(3.854, 0.308, '#d1c4ae')
  for (let j = 0; j < 43; j++) {
    ctx.rotate((Math.PI * 2) / 43)
    ctx.fillStyle = '#42362b68'
    ctx.fillRect(1.41, 0, 2.35, 0.036)
  }
  ring(1.16, 2.19, '#544f3e')
  // Give-way bars on the approaches, perpendicular to arriving traffic.
  for (const [x, y, angle] of [
    [17.7, -23.5, 0.97],
    [-8, -24.7, 3.024],
    [5.24, -47.5, -1.45],
  ]) {
    ctx.save()
    ctx.translate(x - circle[0], y - circle[1])
    ctx.rotate(angle)
    ctx.fillStyle = '#f2ecdfd5'
    for (let i = 0; i < 5; i++) ctx.fillRect(-0.12, -2.14 + i * 0.89, 0.262, 0.558)
    ctx.restore()
  }
  ctx.restore()
}

export function yards(m, scene, keep, night, batches) {
  if (!m.id.startsWith('55182e4b')) return
  const lots = plots(m)
  scenery(m, scene, keep, night, lots, batches)
  return (ctx, mask) => {
    for (const item of lots) {
      ctx.save()
      const { x, y, s, c, run, side, frontage, verge, car } = item
      ctx.translate(x, y)
      ctx.rotate(Math.atan2(s, c))
      ctx.scale(1, side)
      if (mask) {
        ctx.fillStyle = '#000'
        ctx.fillRect(0.25, -1.81, run, 3.62)
        ctx.fillRect(verge - 0.34, 1.74, 0.68, frontage - 1.65)
      } else {
        ctx.fillStyle = item.tint
        ctx.fillRect(1.17, 1.57, Math.max(0, verge - 1.17), frontage - 1.57)
        ctx.fillStyle = '#89974027'
        for (let v = 2; v < frontage - 0.7; v += 1.36) ctx.fillRect(1.17, v, Math.max(0, verge - 1.17), 0.68)
        ctx.fillStyle = '#241a1776'
        if (frontage >= 3.45) ctx.fillRect(verge - 0.426, 1.92, 0.655, frontage - 1.92)
        ctx.fillStyle = item.pave
        ctx.fillRect(-0.2, -1.493, run + 0.15, 2.986)
        for (const v of [-0.847, 0.847]) {
          ctx.fillStyle = '#65574c48'
          ctx.fillRect(0, v - 0.14, run - 0.13, 0.29)
        }
        ctx.fillStyle = '#645745ad'
        for (let i = run - 2.5; i > 0; i -= 2.71) ctx.fillRect(i, -1.5, 0.051, 3)
        if (car) {
          ctx.fillStyle = '#2925187f'
          ctx.fillRect(1.36, -1.068, 5.08, 2.25)
        }
      }
      ctx.restore()
    }
    if (!mask) island(ctx)
  }
}
