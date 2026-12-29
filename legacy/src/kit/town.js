// The neighbourhood, built the way a model-maker would: painted fronts, tiled and tin roofs with eaves and chimneys, parapets and plant on flat ones, street lamps that come on at dusk.
// Everything is worked out from the map: footprint, height, whether the roof is pitched, and what sort of place it is.
import * as THREE from 'three'
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import { Blocks, areaOf, ccw, dice, groundOf, inset, inside, pairs } from './geo.js'
import { along, beside, measure } from './life/roads.js'
import { LAMP, wires } from './world/wires.js'
import { forecourt, roof as tiled, roofing, rooftop, streetside } from './world/houses.js'
import { NAMES } from './world/street.js'

const C = (h) => new THREE.Color(h), S = THREE.MathUtils.smoothstep, NEAR = 330
// city: tall or packed; dry: desert; garden: houses with yards
export function setting(m, kinds = {}) {
  if (kinds.saguaro || kinds.mesquite) return 'dry'
  let a = 0, h = 0, n = 0; for (const [q, , , ...f] of m.buildings) if (Math.hypot(f[0], f[1]) < 300) { a += Math.abs(areaOf(pairs(f))); h += q; n++ } return n && (h / n > 11 || a / (Math.PI * 9e4) > 0.38) ? 'city' : 'garden'
}
// what the ground is made of between everything the map names
export const SOIL = { city: { land: '#bfbaaf', yard: '#c8c3b8' }, garden: { land: '#9ba486', yard: '#d2cab7' }, dry: { land: '#d8bf9b', yard: '#dfcdb0' } }

const LOOK = {
  city: { walls: ['#e6dbc6', '#dccfb6', '#c79a7c', '#b57d63', '#ebe6db', '#ccd3d3', '#a3b0b6', '#e0c9a6', '#b5a08c', '#d6d9d1'], flat: ['#b7b3a8', '#a3a29b', '#c5bfb1', '#93958f', '#aeb0a4'], pitched: ['#8c6a58', '#6f7a80', '#9a5b45', '#7d8078'] },
  garden: { walls: ['#efe9dc', '#e6dcc6', '#d9c3a3', '#b8785c', '#c9d1cc', '#dfe3e0', '#c7b79c', '#a96a50', '#e9d9c4', '#b9c4b4', '#d5b8a4'], flat: ['#c2beb3', '#aaa9a1', '#cfc9ba', '#9da19c'], pitched: ['#b5614a', '#a3543f', '#c07a5c', '#6d7880', '#59646b', '#8f9896', '#7a5a4b', '#a8aca6'] },
  dry: { walls: ['#d9b99a', '#cda582', '#e3cfb2', '#c08f70', '#e8dcc8'], flat: ['#d8cbb6', '#cbbba2', '#c2b09a'], pitched: ['#b06f50', '#a4634a', '#8f6a55'] },
}

export function town(m, place, apart, equipment, frontage, country) {
  country = NAMES[country] || country
  // shops line the main road where that's the custom; m.fronts is the ground in front of the houses that's taken up
  const profiles = [], ground = groundOf(m), facing = streetside(m), trades = place !== 'dry' && { AU: 10, NZ: 10, GB: 10, IE: 10, TH: 8 }[country]; m.fronts = []
  // a low building between towers is a shop or a workshop with a flat roof, not a cottage
  if (place === 'city') { const mid = (f) => { const p = pairs(f); return [p.reduce((a, q) => a + q[0], 0) / p.length, p.reduce((a, q) => a + q[1], 0) / p.length] }, tall = m.buildings.filter((b) => b[0] > 24).map((b) => mid(b.slice(3))); for (const b of m.buildings) if (b[1]) { const [x, y] = mid(b.slice(3)); if (tall.filter(([a, c]) => Math.hypot(a - x, c - y) < 95).length > 1) b[1] = 0 } }
  const B = new Blocks(), mids = [], tops = [], rnd = dice(7), L = LOOK[place], pick = (l) => C(l[Math.floor(rnd() * l.length)]), paper = C('#ddd8cc'), [ox, oy] = m.centre
  for (const [h, pitch, low, ...f] of m.buildings) {
    const ring = inset(ccw(apart(pairs(f))), 0.02 + rnd() * 0.07), extra = rnd() * 0.25, from = B.p.length, lean = 0.9 + rnd() * 0.14, a1 = pick(L.walls), a2 = pick(pitch ? L.pitched : L.flat), kind = rnd(), r = [0, 0, 0, 0, 0].map(rnd); if (ring.length < 3) continue
    const cx = ring.reduce((a, p) => a + p[0], 0) / ring.length, cy = ring.reduce((a, p) => a + p[1], 0) / ring.length, off = Math.hypot(cx - ox, cy - oy), pale = 0.12 + 0.4 * S(off, 90, 620), area = Math.abs(areaOf(ring)), near = off < NEAR
    // further out the paint is thinner, so the eye stays with the venue
    const paint = (c, k = 1) => c.clone().lerp(paper, pale).multiplyScalar(lean * k).toArray(), wall = paint(a1), roof = paint(a2), rim = paint(a1.clone().lerp(C('#fff'), 0.25)), style = pitch ? 0 : h > 26 ? (kind < 0.22 ? 3 : kind < 0.5 ? 2 : 1) : h > 9 && place === 'city' ? (kind < 0.3 ? 2 : 1) : kind < 0.2 ? 2 : 1
    const side = ring.map((p, i) => Math.hypot(ring[(i + 1) % ring.length][0] - p[0], ring[(i + 1) % ring.length][1] - p[1])), sound = area > 45 && Math.min(...side) > 0.9
    const close = off < 135, front = near && sound && (pitch || place !== 'city') ? facing(ring) : null; if (front) { front.bays = Math.max(1, Math.round(front.len / 3.4)); front.door = 0; front.shop = !!trades && front.w >= trades && front.gap > 1.2 && front.gap < 6.5 && front.len < 60 && h < 8.6 && r[4] < 0.82 }
    // the map's floor is the lowest ground under the building. On a hill the street door is higher than that, so the floor goes there and the base shows on the low side
    let g = low; if (front) { const p = ring[front.i], q = ring[(front.i + 1) % ring.length], dx = q[0] - p[0], dy = q[1] - p[1], lv = [0.1, 0.3, 0.5, 0.7, 0.9].map((t) => ground(p[0] + dx * t + dy / front.len * 1.2, p[1] + dy * t - dx / front.len * 1.2)), mean = lv.reduce((a, b) => a + b, 0) / 5; g = Math.max(low, Math.min(low + 3, (front.shop ? (mean + Math.min(...lv)) / 2 : mean) + 0.14)) } const y1 = g + h + extra, foot = low - 4; let eave = 0
    if (pitch) {
      // a shop of two floors carries its walls up higher, to a parapet
      const e = g + (front?.shop && h > 5.6 ? h * 0.86 : h * 0.68), [kind, tone] = roofing(country, place, rnd), o = { e, top: y1, over: near && sound && !front?.shop ? 0.45 : 0, near, close, kind, age: Math.floor(r[2] * 10), tone: paint(C(tone)), trim: rim, wall, gabled: r[3] < 0.4 && !front?.shop }; o.top = Math.max(y1, e + h * 0.2); eave = e - g; B.walls(ring, g, e, wall, foot)
      const top = tiled(B, ring, o); if (top && near && sound && area > 60) rooftop(B, block, ring, top, o, rnd, { country, paint })
    } else if (near && sound) {
      const para = h > 26 ? 1.3 : 0.75, inn = inset(ring, 0.38), ok = areaOf(inn) > area * 0.45 && inn.every(([x, y]) => inside(x, y, ring)); B.walls(ring, g, y1 + (ok ? para : 0), wall, foot)
      if (!ok) B.cap(ring, y1, roof); else {
        ring.forEach((p, i) => { const j = (i + 1) % ring.length, q = ring[j], a = inn[i], b = inn[j], t = y1 + para; B.tri([p[0], t, -p[1]], [q[0], t, -q[1]], [b[0], t, -b[1]], null, rim); B.tri([p[0], t, -p[1]], [b[0], t, -b[1]], [a[0], t, -a[1]], null, rim); B.tri([a[0], y1, -a[1]], [b[0], t, -b[1]], [b[0], y1, -b[1]], null, rim); B.tri([a[0], y1, -a[1]], [a[0], t, -a[1]], [b[0], t, -b[1]], null, rim) }); B.cap(inn, y1, roof)
        // plant on the roof: air conditioning, a lift room, a tank or a skylight
        if (!equipment || area <= 240) {
          const safe = inset(ring, 1.6), X = safe.map((p) => p[0]), Y = safe.map((p) => p[1]), x0 = Math.min(...X), y0 = Math.min(...Y), w = Math.max(...X) - x0, d = Math.max(...Y) - y0, turn = Math.atan2(ring[1][1] - ring[0][1], ring[1][0] - ring[0][0]), set = []; for (let i = 0, want = Math.min(7, 1 + Math.floor(area / 160)); i < want * 5 && set.length < want; i++) {
            const x = x0 + rnd() * w, y = y0 + rnd() * d, k = rnd(), big = h > 20 && !set.length, q = big ? [5 + k * 3, 4 + k * 2, 2.8] : k < 0.6 ? [1.5, 1.1, 1] : [2.8, 1.3, 0.35], R = Math.hypot(q[0], q[1]) / 2; if (set.some(([a, b, c]) => Math.hypot(a - x, b - y) < c + R + 0.4) || ![0, 1.57, 3.14, 4.71].every((a) => inside(x + Math.cos(a) * R, y + Math.sin(a) * R, safe))) continue
            set.push([x, y, R]); block(B, x, y, y1, ...q, turn, paint(C(big ? '#c9c4b8' : k < 0.6 ? '#d5d5cf' : '#7f949c')))
          }
        }
      }
    } else { B.walls(ring, g, y1, wall, foot); B.cap(ring, y1, roof) }
    if (equipment && !pitch && area > 240 && off < 412) equipment(B, block, ring, side, area, y1, h, off)
    frontage?.(B, block, profiles, from, ring, side, {pitch, h:pitch ? eave / 0.68 : y1-g, g, cx, cy, area, off, city:place==='city', front})
    if (front && off < (front.shop ? 230 : 150)) m.fronts.push(...forecourt(B, block, ring, front, { g, e: pitch ? g + eave : y1, pitch, ground, tone: wall, trim: rim, door: front.door, country }, rnd, paint))
    if (frontage) while (profiles.length < (B.p.length / 3) * 4) profiles.push(0, 0, 1, 1)
    const far = Math.max(...ring.map((p) => Math.hypot(p[0] - cx, p[1] - cy))); for (let i = from; i < B.p.length; i += 3) { mids.push(cx, -cy, far, g); tops.push(style, pitch ? eave / 0.68 : y1 - g) }
  }
  const o = B.geometry()
  if (frontage) o.setAttribute('profile', new THREE.Float32BufferAttribute(profiles, 4))
  o.setAttribute('mid', new THREE.Float32BufferAttribute(mids, 4)); o.setAttribute('sort', new THREE.Float32BufferAttribute(tops, 2)); return o
}
// Shrubs against the houses and a few small trees in the open ground between them. Not surveyed: the map has no gardens, so these only dress the set. Trees from the map are drawn separately.
export function gardens(m, place, hits, kinds) {
  if (place === 'city') return []; const rnd = dice(31), out = [], [ox, oy] = m.centre, homes = m.buildings.map((b) => pairs(b.slice(3))).filter((r) => Math.hypot(r[0][0] - ox, r[0][1] - oy) < 260).map((r) => ({ r: ccw(r), x: r[0][0], y: r[0][1] })), A = m.area, no = [...A.water, ...A.pool, ...A.sand, ...A.pitch, ...A.plaza].map((q) => pairs(q[0])).concat(m.fronts || []), dry = place === 'dry'
  const lanes = m.road.flatMap((r) => { const p = pairs(r.slice(1)); return p.slice(1).map((b, i) => [p[i], b, r[0] / 2 + (r[0] < 3 ? 1 : 3.4)]) }).filter(([a]) => Math.hypot(a[0] - ox, a[1] - oy) < 420), open = (x, y, pad) => !hits(x, y, pad) && !no.some((r) => inside(x, y, r)) && !lanes.some(([a, b, w]) => { const ex = b[0] - a[0], ey = b[1] - a[1], t = Math.max(0, Math.min(1, ((x - a[0]) * ex + (y - a[1]) * ey) / (ex * ex + ey * ey || 1))); return Math.hypot(x - a[0] - ex * t, y - a[1] - ey * t) < w + pad }), apart = (x, y, d) => !homes.some((h) => Math.hypot(h.x - x, h.y - y) < 60 && [[0, 0], [d, 0], [-d, 0], [0, d], [0, -d]].some(([a, b]) => inside(x + a, y + b, h.r)))
  for (const { r } of homes) for (let n = 0; n < 5; n++) { const i = Math.floor(rnd() * r.length), a = r[i], b = r[(i + 1) % r.length], L = Math.hypot(b[0] - a[0], b[1] - a[1]); if (L < 4) continue; const t = 0.1 + rnd() * 0.5, run = 1 + Math.floor(rnd() * 4), R = 0.65 + rnd() * 0.5; for (let j = 0; j < run; j++) { const u = t + (j * R * 1.5) / L; if (u > 0.95) break; const x = a[0] + (b[0] - a[0]) * u + ((b[1] - a[1]) / L) * (R + 0.55), y = a[1] + (b[1] - a[1]) * u - ((b[0] - a[0]) / L) * (R + 0.55); if (open(x, y, 0.3) && apart(x, y, R * 0.5)) out.push({ k: dry ? 'sage' : 'shrub', x, y, r: R, near: Math.hypot(x - ox, y - oy) < 90 }) } }
  const soft = Object.keys(kinds).filter((k) => !['sage', 'prickly'].includes(k)); for (let i = 0, n = 0; i < 700 && n < (dry ? 60 : 130); i++) { const a = rnd() * 6.283, d = 24 + Math.sqrt(rnd()) * 215, x = ox + Math.cos(a) * d, y = oy + Math.sin(a) * d; if (!open(x, y, 1) || !apart(x, y, 2.6)) continue; n++; const small = rnd() < 0.4; out.push({ k: small ? (dry ? 'sage' : 'shrub') : soft[Math.floor(rnd() * soft.length)], x, y, r: small ? 0.9 + rnd() * 0.7 : 1.7 + rnd() * 1.2, near: d < 90 }) }
  return out
}
// a box standing at height y, with no windows on it
function block(B, x, y, z, w, d, h, r, side, top = side) {
  const c = Math.cos(r), s = Math.sin(r), q = [[-w / 2, -d / 2], [w / 2, -d / 2], [w / 2, d / 2], [-w / 2, d / 2]].map(([a, b]) => [x + a * c - b * s, y + a * s + b * c]); q.forEach((p, i) => { const n = q[(i + 1) % 4]; B.tri([p[0], z, -p[1]], [n[0], z, -n[1]], [n[0], z + h, -n[1]], null, side); B.tri([p[0], z, -p[1]], [n[0], z + h, -n[1]], [p[0], z + h, -p[1]], null, side) }); B.cap(q, z + h, top)
}

// Fronts for all of them, drawn on the walls. sort: 0 a house, 1 windows in a wall, 2 strips of glass, 3 all glass; then how tall.
export const FRONT = {
  vertex: 'attribute vec2 wall, sort; varying vec2 vWall, vSort; varying float vUpY;\n',
  pars: 'varying vec2 vWall, vSort; varying float vUpY; uniform float night; float hsh(vec2 p){ return fract(sin(dot(p, vec2(41.3, 289.1))) * 43758.5453); }\n',
  colour: () => `#include <color_fragment>
    float pane = 0., lamp = 0.; if (vWall.x >= 0.) {
      float shop = vSort.x > .5 ? step(vWall.y, 3.9) : 0.; vec2 cs = vSort.x < .5 ? vec2(3.5, 3.) : vSort.x < 1.5 ? vec2(3.1, 3.4) : vSort.x < 2.5 ? vec2(5.2, 3.6) : vec2(1.9, 3.6); vec4 b = vSort.x < .5 ? vec4(.3, .7, .34, .8) : vSort.x < 1.5 ? vec4(.24, .76, .24, .82) : vSort.x < 2.5 ? vec4(.03, .97, .34, .84) : vec4(.05, .95, .07, .93);
      if (shop > .5) { cs = vec2(4.6, 3.9); b = vec4(.07, .93, .06, .74); }
      vec2 q = vec2(vWall.x, shop > .5 ? vWall.y : vWall.y - step(.5, vSort.x) * 3.9) / cs, id = floor(q), f = fract(q), w = fwidth(q) + 1e-4; float fade = smoothstep(.3, .8, max(w.x, w.y)), top = step(vWall.y, vSort.y - .5), low = step(.2, vWall.y);
      vec2 e = min(f - b.xz, b.yw - f), in2 = smoothstep(-w * .6, w * .6, e); pane = in2.x * in2.y; vec2 m = e * cs; float frame = pane * (1. - smoothstep(.09, .13 + w.x * cs.x, min(m.x, m.y))) * (1. - smoothstep(.02, .09, w.x)); float mull = pane * (1. - smoothstep(.03, .05 + w.x * cs.x, abs(f.x - .5) * cs.x)) * (1. - smoothstep(.02, .09, w.x)) * step(vSort.x, 2.5);
      pane = mix(pane, (b.y - b.x) * (b.w - b.z), fade) * top * low; float edge = max(frame, mull) * top * low;
      // each window sits back in its wall, so its head is in shade; a ledge under it catches the light
      float shade = mix(1., .5, smoothstep(.55, 0., m.y > 0. ? (b.w - f.y) * cs.y : 1.) * (1. - fade)), sill = smoothstep(.16, .1, abs((f.y - b.z) * cs.y + .1)) * in2.x * (1. - fade) * top * (1. - shop) * step(vSort.x, 1.5) * (1. - smoothstep(.02, .09, w.y));
      vec3 glass = mix(vec3(.09, .125, .14), vec3(.25, .34, .37), .2 + .55 * hsh(id + 9.) + .25 * f.y) * shade; diffuseColor.rgb = mix(diffuseColor.rgb, glass, pane); diffuseColor.rgb = mix(diffuseColor.rgb, vec3(.72, .71, .67) * (vSort.x > 2.5 || shop > .5 ? .32 : 1.), edge * .85); diffuseColor.rgb *= 1. + sill * .32;
      float line = vSort.x > .5 ? smoothstep(.2, .12, abs(vWall.y - 3.95)) : 0.; diffuseColor.rgb *= 1. + line * .2 * (1. - smoothstep(.05, .3, w.y)); pane *= 1. - edge; lamp = pane * step(shop > .5 ? .45 : .62, hsh(id + floor(vWall.x * .003))); }
    else { float sl = 1. - abs(normalize(vNormal * mat3(viewMatrix)).y); if (sl > .02 && sl < .8 && vSort.x < .5) { float r = vUpY / .3, wr = fwidth(r); diffuseColor.rgb *= 1. - .22 * smoothstep(.55, 1., fract(r)) * (1. - smoothstep(.25, .8, wr)); } }`,
  rough: '#include <roughnessmap_fragment>\nroughnessFactor = mix(roughnessFactor, .13, pane);',
  glow: '#include <emissivemap_fragment>\ntotalEmissiveRadiance += vec3(1., .68, .33) * lamp * night * (.55 + .6 * hsh(floor(vWall / 3.)));',
}

// drawn as if a little nearer the eye, so a kerb or a bump never hides part of it
export const LAID = 'vec4 laid = modelViewMatrix * vec4(position, 1.); gl_Position = projectionMatrix * laid; vec4 nearer = projectionMatrix * vec4(laid.xy, min(laid.z * .985 + .3, -.05), 1.); gl_Position.z = nearer.z / nearer.w * gl_Position.w;'

// Street lamps down the wider streets near the venue, each with a pool of light under it after dark.
// A post standing between the camera and what it's looking at melts away.
// timber: power poles, which carry the lamps on their side of the street
export function lamps(m, clear, keep, night, focus, streetLights, timber) {
  const ground = groundOf(m), at = [], g = new THREE.Group(), [ox, oy] = m.centre, wooden = (timber?.poles || []).map((p) => ({ ...p, tall: LAMP }))
  for (const r of m.road) { if (r[0] < 6 || r[0] > 16) continue; const l = measure(pairs(r.slice(1))); if (l.len < 20) continue; for (const [n, side] of [[0, 1], [1, -1]]) { const b = beside(l, side * (r[0] / 2 + (r[0] < 14 ? 1.5 : 0.8)), 8, 8); for (let s = 6 + n * 15; s < b.len - 4; s += 30) { const [x, y, hx, hy] = along(b, s); if (Math.hypot(x - ox, y - oy) > 270 || !clear(x, y, side) || at.some((p) => Math.hypot(p.x - x, p.y - y) < 14) || wooden.some((p) => { const d = Math.hypot(p.x - x, p.y - y); return d < (r[0] < 9 ? 38 : 13) || (d < 30 && Math.cos(p.a - Math.atan2(hy * side, hx * side)) > 0.9 && Math.abs((p.x - x) * hy - (p.y - y) * hx) < 3) })) continue;  // none on the side the power poles are on
      at.push({ x, y, a: Math.atan2(hy * side, hx * side) }) } } }
  const steel = at.length; at.push(...wooden)
  if (!at.length) return { group: g, at }
  const tube = (r0, r1, h, x, y, z) => { const c = new THREE.CylinderGeometry(r1, r0, h, 7); c.translate(x, y, z); return c.toNonIndexed() }, tag = (o, v) => { o.deleteAttribute('uv'); o.setAttribute('lit', new THREE.Float32BufferAttribute(new Float32Array(o.attributes.position.count).fill(v), 1)); return o }, arm = new THREE.BoxGeometry(0.07, 0.07, 1.5).toNonIndexed(), head = new THREE.BoxGeometry(0.26, 0.09, 0.62).toNonIndexed(), bulb = new THREE.BoxGeometry(0.36, 0.06, 0.74).toNonIndexed(); arm.translate(0, 6.1, 0.7); head.translate(0, 6.12, 1.55); bulb.translate(0, 6.05, 1.55)
  const post = keep(mergeGeometries([tag(tube(0.16, 0.13, 0.5, 0, 0.2, 0), 0), tag(tube(0.075, 0.05, 6, 0, 3.1, 0), 0), tag(arm, 0), tag(head, 0), tag(bulb, 1)])), mt = keep(new THREE.MeshStandardMaterial({ color: '#3b4244', roughness: 0.45, metalness: 0.2 })); mt.defines.MOVING = ''; mt.onBeforeCompile = (sh) => { sh.uniforms.night = night; sh.uniforms.focus = focus; sh.uniforms.open = focus.open || { value: 0 }; sh.vertexShader = 'attribute float lit; varying float vLit, vGone; uniform float focus, open;\n' + sh.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nvLit = lit; { vec4 o = modelViewMatrix * instanceMatrix[3]; float z = max(.1, -o.z); vGone = smoothstep(.62 + .42 * open, .5 + .38 * open, z / focus) * smoothstep(.46 + .2 * open, .36 + .2 * open, abs(o.x) / z); }'); sh.fragmentShader = 'uniform float night; varying float vLit, vGone;\n' + sh.fragmentShader.replace('#include <clipping_planes_fragment>', '#include <clipping_planes_fragment>\nif (vGone > fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(.06711056, .00583715))))) discard;').replace('#include <emissivemap_fragment>', '#include <emissivemap_fragment>\nif (vLit > .5) { diffuseColor.rgb = vec3(.85); totalEmissiveRadiance += vec3(1., .74, .42) * 5. * night; }') }; mt.customProgramCacheKey = () => 'lamp'
  // Each pool of light is laid over the ground, rising and falling with it: a flat sheet would sink into any street that slopes. spot: metres from the middle of the pool, along the kerb and towards the road.
  const wide = streetLights?.reach || [7.5, 7.5], NU = 10, NV = 8, P = [], spots = [], roots = [], idx = []
  for (const p of at) {
    const c = Math.cos(p.a), s = Math.sin(p.a), x0 = p.x + s * 1.5, y0 = p.y - c * 1.5, n = P.length / 3
    for (let j = 0; j <= NV; j++) for (let i = 0; i <= NU; i++) { const u = (i / NU * 2 - 1) * wide[0], v = (j / NV * 2 - 1) * wide[1], x = x0 + u * c + v * s, y = y0 + u * s - v * c; P.push(x, ground(x, y) + 0.12, -y); spots.push(u, v); roots.push(x0, -y0) }
    for (let j = 0; j < NV; j++) for (let i = 0; i < NU; i++) { const k = n + j * (NU + 1) + i; idx.push(k, k + NU + 1, k + 1, k + 1, k + NU + 1, k + NU + 2) }
  }
  const sheet = keep(new THREE.BufferGeometry()); sheet.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); sheet.setAttribute('spot', new THREE.Float32BufferAttribute(spots, 2)); sheet.setAttribute('root', new THREE.Float32BufferAttribute(roots, 2)); sheet.setIndex(idx)
  const wash = keep(new THREE.ShaderMaterial({ transparent: true, depthWrite: false, blending: THREE.AdditiveBlending, polygonOffset: true, polygonOffsetFactor: -4, polygonOffsetUnits: -8, uniforms: { night, radiance: { value: .3 } }, vertexShader: `attribute vec2 spot; varying vec2 vP; void main(){ vP = spot / 7.5; ${LAID} }`, fragmentShader: 'varying vec2 vP; uniform float night, radiance; void main(){ float d = 1. - min(1., length(vP)); gl_FragColor = vec4(vec3(1., .66, .32) * d * d * radiance * night, 1.); }' }))
  const posts = new THREE.InstancedMesh(post, mt, at.length), pools = new THREE.Mesh(sheet, wash), o = new THREE.Object3D(); at.forEach((p, i) => { o.position.set(p.x, ground(p.x, p.y), -p.y); o.rotation.y = p.a; o.scale.y = p.tall || 1; o.updateMatrix(); posts.setMatrixAt(i, o.matrix) })
  posts.castShadow = posts.receiveShadow = true; posts.frustumCulled = pools.frustumCulled = false; pools.renderOrder = 1; g.add(posts, pools)
  const glow = streetLights?.({ group: g, wash, posts, night, focus, keep }); posts.count = steel
  if (timber) g.add(wires(m, timber, { ground, night, focus, keep }))
  return { group: g, at, dusk(n) {
    pools.visible = n > .02
    if (glow) glow.visible = pools.visible
  } }
}
