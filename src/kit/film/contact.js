// Bake the occlusion of fixed furniture once in room space. Screen-space AO
// alone loses chair legs and the unseen part of a table when they leave frame.
// The green channel stores the soft pools of light below pendants and lamps.
import * as THREE from 'three'

export function floorLighting(keep, uniforms, G, budget = Infinity) {
  const saved = [new WeakMap(), new WeakMap()]
  return function select(room, upper = false) {
    const basis = uniforms.floorBasis.value
    const offset = uniforms.floorOrigin.value
    uniforms.floorLight.value = null
    offset.w = 0
    if (!room?.kit) return
    const { kit, r } = room
    const cafe = !r, mezzanine = cafe && room.upper, floor = upper ? 3.65 : room.floor ?? 0
    const turn = cafe ? room.rot : (r.turn * Math.PI) / 180
    const x0 = mezzanine ? 18 : cafe ? 4 : 0,
      v0 = mezzanine ? -11 : cafe ? -8 : 0
    const span = mezzanine ? 42 : cafe ? 35 : r.type === 'pool' ? Math.max(62, r.w + 8) : Math.max(r.w, r.d) + 4
    const cos = Math.cos(turn),
      sin = Math.sin(turn)
    const center = cafe ? room.spot(x0, v0, floor) : room.aim
    basis.set(cos, -sin, -sin, -cos)
    offset.set(center.x, center.z, cafe ? center.y : G + room.y + 0.03, 1 / span)
    const cache = saved[+upper]
    if (!cache.has(kit)) cache.set(kit, keep(bake(kit, x0, v0, span, floor, budget)))
    uniforms.floorLight.value = cache.get(kit)
  }
}

function bake(kit, x0, v0, span, floor, budget) {
  const n = Math.min(budget, span > 40 ? 2048 : 1280)
  const here = y => y > floor - .4 && y < floor + 1.8
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = n
  const c = canvas.getContext('2d', { alpha: false })
  c.setTransform(n / span, 0, 0, -n / span, n * 0.5 - (x0 * n) / span, n * 0.5 + (v0 * n) / span)
  c.globalCompositeOperation = 'lighter'
  const falloff = (channel) => {
    const ramp = c.createRadialGradient(0, 0, 0, 0, 0, 1)
    for (const [d, k] of [
      [0, 1],
      [0.31, 0.78],
      [0.63, 0.26],
      [0.82, 0.056],
      [1, 0],
    ])
      ramp.addColorStop(d, 'rgba(' + channel + ',' + k + ')')
    return ramp
  }
  const dark = falloff('255,0,0'),
    light = falloff('0,255,0')
  const spot = (u, v, w, d, r, power, colour = dark) => {
    c.save()
    c.translate(u, v)
    c.rotate(r)
    c.scale(w, d)
    c.fillStyle = colour
    c.globalAlpha = power
    c.fillRect(-1, -1, 2, 2)
    c.restore()
  }
  for (const t of kit.tops) {
    if (!here(t.y)) continue
    const w = t.R ?? t.w * 0.5,
      d = t.R ?? t.d * 0.5
    spot(t.u, t.v, w + 0.57, d + 0.54, t.r, 0.23)
    if (t.R || w < 0.62) spot(t.u, t.v, 0.29, 0.29, t.r, 0.39)
  }
  for (const q of kit.seats) {
    if (!here(q.y)) continue
    const bed = q.pose === 'recline'
    spot(q.u, q.v, bed ? 0.69 : 0.59, bed ? 1.47 : 0.56, q.r, bed ? 0.59 : 0.34)
  }
  for (const q of kit.plants) if (here(q.y)) spot(q.u, q.v, 0.25 + q.r * 0.48, 0.25 + q.r * 0.48, 0, 0.43)
  for (const [u, v, r, w, d, low, high] of kit.solids) {
    if (low > floor + 0.31 || high < floor + 0.19 || high - low < 0.079 || Math.max(w, d) < 0.11 || w * d > 22 || Math.min(w, d) < 0.05) continue
    const nx = Math.max(1, Math.ceil(w / 0.46)),
      ny = Math.max(1, Math.ceil(d / 0.46))
    const sx = Math.sin(r),
      cx = Math.cos(r)
    for (let i = 0; i < nx; i++)
      for (let j = 0; j < ny; j++) {
        const a = w * ((i + 0.5) / nx - 0.5),
          b = d * ((j + 0.5) / ny - 0.5)
        spot(u + cx * a - sx * b, v + sx * a + cx * b, w / nx + 0.24, d / ny + 0.24, r, low < floor + 0.08 ? 0.316 : 0.19)
      }
  }
  for (const q of kit.props) {
    if (q.y < floor || q.y > floor + 4) continue
    if (q.name === 'floor_lamp' || q.name === 'table_lamp') spot(q.u, q.v, 1.7, 1.7, 0, 0.52, light)
    if (q.y > floor + 1.45 && ['globe', 'dome', 'drum', 'cone', 'wicker', 'chandelier'].includes(q.name))
      spot(q.u, q.v, 1.61, 1.61, 0, q.name === 'chandelier' ? 0.69 : 0.42, light)
    if (q.name === 'spot') spot(q.u, q.v, 1.7, 1.7, 0, 0.23, light)
  }
  const texture = new THREE.CanvasTexture(canvas)
  texture.anisotropy = 4
  return texture
}
