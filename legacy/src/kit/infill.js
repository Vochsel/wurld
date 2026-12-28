// The rest of the floor a zone is on. Its neighbours are laid out and furnished to suit the building; whatever's left is filled solid, so nothing is ever an empty shell.
import * as THREE from 'three'
import { Blocks, dice, inset, inside } from './geo.js'
import { Kit, mount } from './fitout.js'
import { ROOM, STYLE } from './rooms.js'
import { clash } from './venue.js'

const RAD = Math.PI / 180, MIX = { hotel: ['restaurant', 'lounge', 'boutique', 'meeting', 'office', 'kitchen', 'gym'], rooms: ['bedroom'], shops: ['cafe', 'boutique', 'grocer', 'salon', 'boutique', 'office'], store: ['boutique', 'boutique', 'grocer', 'boutique'], pub: ['restaurant', 'kitchen', 'lounge'] }
const LOOKS = { cafe: { type: 'restaurant', kitchen: false, face: '#5d7a6d', bench: '#a9693c' } }

// A flat top for whatever the cut goes through: hatched, the way plans show solid parts. open: [rectangle, [x, y, cos, sin]] to leave out.
export function hatched(keep, color, open = []) {
  const N = Math.max(1, open.length), full = open.length ? open : [[[9e4, 9e4, 9e4, 9e4], [0, 0, 1, 0]]], mt = keep(new THREE.MeshStandardMaterial({ color, roughness: 1 })), rects = { value: full.map(([q]) => new THREE.Vector4(q[0], q[1], q[2], q[3])) }, frames = { value: full.map(([, f]) => new THREE.Vector4(...f)) }
  mt.onBeforeCompile = (sh) => { Object.assign(sh.uniforms, { rects, frames }); sh.vertexShader = 'varying vec3 vAt;\n' + sh.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nvAt = position;'); sh.fragmentShader = `varying vec3 vAt; uniform vec4 rects[${N}]; uniform vec4 frames[${N}];\n` + sh.fragmentShader.replace('#include <color_fragment>', `#include <color_fragment>\nfor (int i = 0; i < ${N}; i++) { vec2 d = vec2(vAt.x, -vAt.z) - frames[i].xy, q = vec2(d.x * frames[i].z + d.y * frames[i].w, -d.x * frames[i].w + d.y * frames[i].z); if (q.x > rects[i].x && q.x < rects[i].z && q.y > rects[i].y && q.y < rects[i].w) discard; } float hl = (vAt.x + vAt.z) / .62, hw = fwidth(hl); diffuseColor.rgb *= 1. - .1 * (1. - smoothstep(.07, .07 + hw * 1.5, abs(fract(hl) - .5))) * (1. - smoothstep(.25, .7, hw));`); }
  mt.customProgramCacheKey = () => `lid${N}`; return mt
}

// room: { at, turn, w, d }; ring: the building's outline; y: floor height; mix: what kind of neighbours; taken: other zones on this floor
export function infill({ room: r, ring, holes = [], y, cut, mix = 'shops', taken = [], seed = 1, group, plane, keep, air, solid, gap }) {
  const rnd = dice(seed), c = Math.cos(r.turn * RAD), s = Math.sin(r.turn * RAD), out = (u, v) => [r.at[0] + u * c - v * s, r.at[1] + u * s + v * c], a = r.w / 2, b = r.d / 2, wall = inset(ring, 0.18), fits = (u0, v0, u1, v1) => { for (let i = 0; i <= 6; i++) for (const p of [[u0 + ((u1 - u0) * i) / 6, v0], [u0 + ((u1 - u0) * i) / 6, v1], [u0, v0 + ((v1 - v0) * i) / 6], [u1, v0 + ((v1 - v0) * i) / 6]]) { const q = out(...p); if (!inside(...q, wall) || holes.some((h) => inside(...q, h))) return false } return true }
  const hits = (u0, v0, u1, v1) => taken.some((t) => clash(t, { at: out((u0 + u1) / 2, (v0 + v1) / 2), turn: r.turn, w: u1 - u0, d: v1 - v0 })), kinds = MIX[mix] || MIX.shops, deep = mix === 'rooms' ? 6.5 : Math.min(11, Math.max(7, r.d)), wide = mix === 'rooms' ? 4.6 : mix === 'hotel' ? 9 : 7
  const cells = [], halls = [], take = (u0, v0, u1, v1, back) => { let k = 0; for (; k < 4; k++) { if (u1 - u0 < 3.6 || v1 - v0 < 4) return false; if (fits(u0, v0, u1, v1) && !hits(u0, v0, u1, v1)) break; const f = k % 2 ? 0 : 1.3; if (f) { if (u0 >= a - 0.01) u1 -= f; else if (u1 <= -a + 0.01) u0 += f; else if (back) v1 -= f; else v0 += f } else if (back) v1 -= 1.3; else v1 -= 1.3 } if (k > 3) return false; cells.push([u0, v0, u1, v1, back]); return true }
  // along the same front, both ways, then a corridor and a row behind it
  for (const q of [1, -1]) for (let i = 0, u = a + 0.12; i < 3; i++) { const w = wide * (0.85 + rnd() * 0.4); if (!(q > 0 ? take(u, -b, u + w, -b + deep) : take(-u - w, -b, -u, -b + deep))) break; u += w + 0.12 }
  const top = Math.max(b, ...cells.map((q) => q[3])), left = Math.min(-a, ...cells.map((q) => q[0])), right = Math.max(a, ...cells.map((q) => q[2])); if (fits(left, top + 0.12, right, top + 2.1) && !hits(left, top, right, top + 2.1)) halls.push([left, top + 0.12, right, top + 2.1]); else if (fits(-a, b + 0.12, a, b + 2.1)) halls.push([-a, top + 0.12, a, top + 2.1])
  if (halls.length) { const [h0, , h1, h2] = halls[0], n = Math.max(1, Math.round((h1 - h0) / wide)), w = (h1 - h0) / n; for (let i = 0; i < n && cells.length < 12; i++) take(h0 + i * w + 0.06, h2 + 0.12, h0 + (i + 1) * w - 0.06, h2 + 0.12 + deep, true) }

  const all = new Kit([1.62]), lots = []; cells.forEach(([u0, v0, u1, v1, back], i) => {
    const kind = kinds[(i + Math.floor(rnd() * 2)) % kinds.length], look = { ...STYLE[LOOKS[kind]?.type || kind], ...LOOKS[kind], sides: back ? 'dwww' : 'owww', plank: 0.3 }, w = u1 - u0, d = v1 - v0, k = new Kit([1.62]); ROOM[look.type](k, w, d, look); k.mute('#d9d0c0', 0.3)
    all.join(k, (u0 + u1) / 2, (v0 + v1) / 2, 0); lots.push({ kit: k, kind: kind === 'cafe' ? 'cafe' : look.type, at: out((u0 + u1) / 2, (v0 + v1) / 2), turn: r.turn * RAD, box: [-w / 2, -d / 2, w / 2, d / 2], door: [0, -d / 2 + 0.7] })
  })
  for (const [u0, v0, u1, v1] of halls) { all.rect(u0, v0, u1, v1, -0.02, 0.05, '#d6cbb9|carpet'); for (let i = 0, n = Math.floor((u1 - u0) / 4); i < n; i++) all.box(u0 + 2 + i * 4, (v0 + v1) / 2, 0.035, 2.6, 1.1, 0.008, '#c2b39b|carpet') }
  const box = new THREE.Group(); box.position.set(r.at[0], y, -r.at[1]); box.rotation.y = r.turn * RAD; group.add(box); const made = mount(all, box, plane, keep, air)
  // the solid part: a lid over the whole floor with the rooms left out, and sides where it meets them. Hatched, the way plans show what's cut through.
  const own = [...r.at, c, s], open = [[-a, -b - gap, a, b, gap > 0], ...cells.map(([u0, v0, u1, v1, back]) => [u0, back ? v0 : v0 - gap, u1, v1, !back && gap > 0]), ...halls].map((q) => [q, own]).concat(taken.map((t) => [[-t.w / 2, -t.d / 2 - t.gap, t.w / 2, t.d / 2, t.gap > 0], [...t.at, Math.cos(t.turn * RAD), Math.sin(t.turn * RAD)]])), lid = hatched(keep, solid, open)

  const B = new Blocks(); B.cap(ring, cut - 0.012, 1, holes); const top_ = new THREE.Mesh(keep(B.geometry()), lid); top_.receiveShadow = true
  const F = new Blocks(); for (const [[u0, v0, u1, v1, wide], [ox, oy, fc, fs]] of open) for (const [p, q, front] of [[[u0, v0], [u1, v0], true], [[u1, v0], [u1, v1]], [[u1, v1], [u0, v1]], [[u0, v1], [u0, v0]]]) { if (front && wide) continue; const at = ([u, v]) => [ox + u * fc - v * fs, oy + u * fs + v * fc], m = at(p), n = at(q); for (const [x, z] of [[m, n]]) { F.tri([x[0], y - 0.05, -x[1]], [z[0], y - 0.05, -z[1]], [z[0], cut - 0.012, -z[1]], null, 1); F.tri([x[0], y - 0.05, -x[1]], [z[0], cut - 0.012, -z[1]], [x[0], cut - 0.012, -x[1]], null, 1) } }
  const sides = new THREE.Mesh(keep(F.geometry()), keep(new THREE.MeshStandardMaterial({ color: solid, roughness: 1, side: THREE.DoubleSide }))); sides.receiveShadow = true; group.add(top_, sides)
  // whether a point on this floor is in a room rather than the solid part
  const clear = (x, z) => open.some(([[u0, v0, u1, v1], [ox, oy, fc, fs]]) => { const p = x - ox, q = z - oy, u = p * fc + q * fs, v = -p * fs + q * fc; return u > u0 && u < u1 && v > v0 && v < v1 })
  return { lots, made, box, clear,
    // the solid part comes down with the slice
    move(high) { const f = y - 0.05, k = (high - f) / (cut - f); top_.position.y = high - cut; sides.scale.y = k; sides.position.y = f * (1 - k) },
    show(on, settled) { box.visible = top_.visible = sides.visible = on; made.caps.forEach((m) => { if (m) m.visible = on && settled }) } }
}
