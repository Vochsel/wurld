// Overhead power, as it still runs down most Australian suburban streets: timber poles along one side,
// each carrying the street lamp, with bare high-voltage wires on the main roads, a twisted low-voltage
// cable below them, a phone cable, and thinner lines looping off to the houses.
import * as THREE from 'three'
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import { dice, inside, numberOf, pairs } from '../geo.js'
import { along, measure, network } from '../life/roads.js'
import { carriage } from './street.js'

const TOP = 9.3 // how tall a pole stands
export const LAMP = 1.36 // how much higher its lamp is than one on a steel post

// whether a district has its wires overhead. City centres and newer resorts have them underground.
export const overhead = (country, site) => site === 'garden' && ['AU', 'NZ', 'Australia', 'New Zealand'].includes(country)

// Where the poles stand. Streets that run straight on through a junction are one line, with its poles on one side.
// clear(x, y): nothing stands there. fixed: poles we know about, [east, north] each. [east, north, 'lone'] is one that only holds up a lamp, tied by a single wire to the line on the other side of the road.
export function poleLines(m, clear, reach = 250, fixed = []) {
  const [ox, oy] = m.centre, roads = m.road.filter((r) => r[0] >= 5), net = network(roads, ([x, y]) => Math.hypot(x - ox, y - oy) < reach), next = new Map(), key = (e, d) => `${net.edges.indexOf(e)},${d}`
  const seg = roads.map((r) => [carriage(r[0]) / 2, pairs(r.slice(1))]), off = (x, y) => { let d = 1e9; for (const [h, p] of seg) for (let i = 1; i < p.length; i++) { const [ax, ay] = p[i - 1], ex = p[i][0] - ax, ey = p[i][1] - ay, t = Math.max(0, Math.min(1, ((x - ax) * ex + (y - ay) * ey) / (ex * ex + ey * ey || 1))); d = Math.min(d, Math.hypot(ax + ex * t - x, ay + ey * t - y) - h) } return d }
  for (const n of net.nodes.values()) {
    const A = n.out.map(([e, d]) => { const l = net.line(e, d), q = along(l, Math.min(6, l.len)), L = Math.hypot(q[0] - n.p[0], q[1] - n.p[1]) || 1; return { e, d, u: [(q[0] - n.p[0]) / L, (q[1] - n.p[1]) / L] } }), P = []
    A.forEach((a, i) => A.slice(i + 1).forEach((b) => P.push([a.u[0] * b.u[0] + a.u[1] * b.u[1], a, b])))
    for (const [c, a, b] of P.sort((s, t) => s[0] - t[0])) if (c < -0.8 && !next.has(key(a.e, -a.d)) && !next.has(key(b.e, -b.d))) { next.set(key(a.e, -a.d), [b.e, b.d]); next.set(key(b.e, -b.d), [a.e, a.d]) }
  }
  // next: arriving along an edge in this direction, which edge the street carries on into
  const used = new Set(), out = [], single = []
  for (const e0 of net.edges) {
    if (used.has(e0)) continue
    let at = [e0, 1]; for (let i = 0; i < 200; i++) { const q = next.get(key(at[0], -at[1])); if (!q || q[0] === e0) break; at = [q[0], -q[1]] }
    const pts = [], w = []; let q = at
    while (q && !used.has(q[0])) { used.add(q[0]); const l = net.line(...q); l.pts.forEach((p, i) => { if (i || !pts.length) { pts.push(p); w.push(q[0].w) } }); q = next.get(key(...q)) }
    const l = measure(pts); if (l.len < 45) continue
    const width = (s) => { let i = 1; while (i < l.cum.length - 1 && l.cum[i] < s) i++; return w[i] }, spot = (s, side) => { const [x, y, hx, hy] = along(l, s), o = side * (carriage(width(s)) / 2 + 0.62); return { x: x - hy * o, y: y + hx * o, a: Math.atan2(hy * side, hx * side), w: width(s) } }
    const good = (p) => off(p.x, p.y) > 0.3 && clear(p.x, p.y), near = fixed.map(([x, y, lone]) => { let best = null; for (let s = 0; s < l.len; s += 0.5) for (const side of [-1, 1]) { const p = spot(s, side), d = Math.hypot(p.x - x, p.y - y); if (d < 3.5 && (!best || d < best.d)) best = { d, s, side, lone } } return best }).filter(Boolean), known = near.filter((q) => !q.lone), alone = near.filter((q) => q.lone)
    // the side with more room for poles, unless we know
    const lay = (side) => { const P = [], from = known.find((q) => q.side === side)?.s ?? 9 + ((Math.abs(pts[0][0] * 7.3 + pts[0][1] * 3.1) | 0) % 17); for (let s = from - Math.floor(from / 35) * 35; s < l.len; s += 35) for (const d of [0, 3, -3, 6, -6, 9, -9]) { const p = s + d > 1 && s + d < l.len - 1 && spot(s + d, side); if (p && good(p)) { P.push(p); break } } return P }
    const sides = known.length ? [lay(known[0].side)] : alone.length ? [lay(-alone[0].side)] : [lay(1), lay(-1)], line = sides.sort((a, b) => b.length - a.length)[0].filter((p) => Math.hypot(p.x - ox, p.y - oy) < reach)
    if (line.length > 1) out.push(line); for (const q of alone) single.push({ ...spot(q.s, q.side), lone: true, lean: 0.035 })
  }
  // a pole at a corner serves both streets
  const all = []; for (const line of out) line.forEach((p, i) => { const q = all.find((o) => Math.hypot(o.x - p.x, o.y - p.y) < 9); if (q) line[i] = q; else all.push(p) })
  for (const p of single) p.tie = all.reduce((a, q) => (!a || Math.hypot(q.x - p.x, q.y - p.y) < Math.hypot(a.x - p.x, a.y - p.y) ? q : a), null)
  return { lines: out, poles: [...all, ...single] }
}

const tag = (g, col, lit = 0) => { g = g.index ? g.toNonIndexed() : g; g.deleteAttribute('uv'); const n = g.attributes.position.count, c = new THREE.Color(col); g.setAttribute('color', new THREE.Float32BufferAttribute(Array.from({ length: n * 3 }, (_, i) => c.toArray()[i % 3]), 3)); g.setAttribute('lit', new THREE.Float32BufferAttribute(new Float32Array(n).fill(lit), 1)); return g }
const box = (x, y, z, w, h, d, col, lit) => { const g = new THREE.BoxGeometry(w, h, d); g.translate(x, y, z); return tag(g, col, lit) }
const rod = (r0, r1, a, b, col, n = 9) => { const A = new THREE.Vector3(...a), d = new THREE.Vector3(...b).sub(A), g = new THREE.CylinderGeometry(r1, r0, d.length(), n); g.translate(0, d.length() / 2, 0); g.applyQuaternion(new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 1, 0), d.normalize())); g.translate(...A); return tag(g, col) }

// Pole kinds: a plain one, one with high voltage on a crossarm, that with a transformer, and a plain one people paste bills on. The road is towards +z.
function poleShape(kind) {
  const wood = '#7d7267', steel = '#8d9294', pot = '#5d4034', P = [rod(0.17, 0.115, [0, -0.3, 0], [0, TOP, 0], wood, 11), box(0, TOP + 0.01, 0, 0.17, 0.03, 0.17, steel)]
  // the lamp on its curved arm, where the light in the lamp's own shader is
  const y = 6.08 * LAMP, arm = [[0.1, y - 0.95], [0.32, y - 0.62], [0.62, y - 0.3], [1, y - 0.08], [1.32, y + 0.03]]
  arm.slice(1).forEach(([z, h], i) => P.push(rod(0.028, 0.028, [0, arm[i][1], arm[i][0]], [0, h, z], steel, 6)))
  P.push(rod(0.02, 0.02, [0, y - 0.5, 0.12], [0, y - 0.34, 0.56], steel, 5), box(0, y + 0.03, 1.55, 0.26, 0.1, 0.6, '#a9adae'), box(0, y - 0.035, 1.56, 0.2, 0.035, 0.42, '#e8e6df', 1))
  // the fuse box, the cable guard up from the ground, and bands
  P.push(box(0.14, 6.35, 0.06, 0.2, 0.34, 0.16, steel), rod(0.032, 0.032, [0.13, -0.1, -0.08], [0.12, 2.9, -0.06], '#6b6f70', 6))
  for (const h of [2.4, 7.35]) P.push(rod(0.158 - h * 0.0055, 0.157 - h * 0.0055, [0, h, 0], [0, h + 0.06, 0], steel, 11))
  if (kind === 1 || kind === 2) {
    P.push(box(0.14, 8.85, 0, 0.1, 0.12, 2.3, '#6d6256')); for (const s of [-1, 1]) P.push(rod(0.016, 0.016, [0.14, 8.2, 0], [0.14, 8.82, s * 0.68], steel, 5))
    for (const z of HV) P.push(rod(0.055, 0.035, [0.14, 8.91, z], [0.14, 9.08, z], pot, 8), rod(0.07, 0.07, [0.14, 8.97, z], [0.14, 8.995, z], pot, 8))
  }
  if (kind === 2) { P.push(rod(0.3, 0.3, [-0.44, 6.55, 0], [-0.44, 7.55, 0], '#9aa19f', 14), rod(0.31, 0.31, [-0.44, 7.5, 0], [-0.44, 7.56, 0], '#8c9391', 14), box(-0.2, 7.35, 0, 0.24, 0.07, 0.4, steel), box(-0.2, 6.75, 0, 0.24, 0.07, 0.4, steel)); for (const z of [-0.14, 0, 0.14]) P.push(rod(0.03, 0.02, [-0.44, 7.55, z], [-0.44, 7.78, z], pot, 6)) }
  // a bill pasted round it, with the scraps of older ones, and the power company's tag
  if (kind === 3) { const wrap = (y0, y1, mid, wide, col, r = 0) => { const g = new THREE.CylinderGeometry(0.1712 + r - y1 * 0.0064, 0.1712 + r - y0 * 0.0064, y1 - y0, 10, 1, true, mid - wide / 2, wide); g.translate(0, (y0 + y1) / 2, 0); P.push(tag(g, col)) }
    wrap(1.62, 1.86, -0.45, 1.3, '#c9c4b6'); wrap(0.72, 0.94, -1.2, 0.9, '#bdb7a8'); wrap(0.94, 1.72, -0.78, 1.62, '#15171b', 0.002); wrap(1.58, 1.66, -0.78, 1.36, '#ece8dc', 0.004); wrap(1.23, 1.52, -0.78, 1.18, '#d8402f', 0.004); for (const i of [0, 1, 2]) wrap(1.27 + i * 0.045, 1.285 + i * 0.045, -0.78, 1.18, '#15171b', 0.006); wrap(1.09, 1.18, -0.78, 1.36, '#ece8dc', 0.004); for (const i of [0, 1]) wrap(0.99 + i * 0.035, 1.004 + i * 0.035, -0.78, 1.1 - i * 0.2, '#bfbbb0', 0.004); wrap(3.22, 3.33, -0.5, 1.2, '#e2ae1c', 0.002) }
  // a parking sign now and then
  if (kind !== 1) P.push(box(0, 2.62, 0.158, 0.225, 0.32, 0.006, '#e9e9e6'), box(0, 2.71, 0.163, 0.2, 0.1, 0.004, '#b3262a'))
  return mergeGeometries(P)
}
const HV = [-1.02, 0.42, 1.02]

// fade: the uniforms that melt a post standing in the way of what's being looked at
export function wires(m, { lines, poles }, { ground, night, focus, keep }) {
  const g = new THREE.Group(), rnd = dice(1 + (numberOf(m.id, 6) % 99991)), open = focus.open || { value: 0 }, o = new THREE.Object3D()
  const main = new Set(lines.filter((l) => l.reduce((a, p) => a + p.w, 0) / l.length >= 9).flat())
  poles.forEach((p, i) => { p.kind = p.lone ? 3 : main.has(p) ? (i % 6 === 3 ? 2 : 1) : 0; p.h = ground(p.x, p.y); o.position.set(p.x, p.h, -p.y); o.rotation.set((rnd() - 0.5) * 0.03, p.a, (rnd() - 0.5) * 0.03 + (p.lean || 0)); o.scale.setScalar(1); o.updateMatrix(); p.m = o.matrix.clone() })
  const mt = keep(new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.86, side: THREE.DoubleSide })); mt.defines.MOVING = ''
  mt.onBeforeCompile = (sh) => {
    Object.assign(sh.uniforms, { night, focus, open })
    sh.vertexShader = 'attribute float lit; varying float vLit, vGone; varying vec3 vLo; uniform float focus, open;\n' + sh.vertexShader.replace('#include <begin_vertex>', `#include <begin_vertex>
      vLit = lit; vLo = position + instanceMatrix[3].xyz; { vec4 c = modelViewMatrix * instanceMatrix[3]; float z = max(.1, -c.z); vGone = smoothstep(.62 + .42 * open, .5 + .38 * open, z / focus) * smoothstep(.46 + .2 * open, .36 + .2 * open, abs(c.x) / z); }`)
    sh.fragmentShader = 'uniform float night; varying float vLit, vGone; varying vec3 vLo;\n' + sh.fragmentShader
      .replace('#include <clipping_planes_fragment>', '#include <clipping_planes_fragment>\nif (vGone > fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(.06711056, .00583715))))) discard;')
      .replace('#include <color_fragment>', `#include <color_fragment>
      { float wood = smoothstep(.005, .02, diffuseColor.r - diffuseColor.b), a = 1. - smoothstep(.02, .1, length(fwidth(vLo)));
        float streak = grain(vec3(vLo.x * 34., vLo.y * .8, vLo.z * 34.)), split = smoothstep(.62, .7, grain(vec3(vLo.x * 19. + 7., vLo.y * .35, vLo.z * 19.)));
        diffuseColor.rgb *= mix(1., (.7 + .55 * streak) * (1. - .5 * split * a) * (.84 + .3 * grain(vLo * vec3(1.1, .5, 1.1))), wood); }`)
      .replace('#include <emissivemap_fragment>', '#include <emissivemap_fragment>\nif (vLit > .5) totalEmissiveRadiance += vec3(1., .8, .52) * 5. * night;')
  }
  mt.customProgramCacheKey = () => 'pole'
  for (const kind of [0, 1, 2, 3]) {
    const P = poles.filter((p) => p.kind === kind); if (!P.length) continue
    const mesh = new THREE.InstancedMesh(keep(poleShape(kind)), mt, P.length); P.forEach((p, i) => mesh.setMatrixAt(i, p.m)); mesh.castShadow = mesh.receiveShadow = true; mesh.frustumCulled = false; mesh.renderOrder = 3; g.add(mesh)
  }

  // ---- wires. Each is a ribbon turned to face the eye, never thinner than a dot: past that it fades instead of breaking up.
  const pos = [], dir = [], side = [], idx = [], v = new THREE.Vector3(), at = (p, x, y, z) => v.set(x, y, z).applyMatrix4(p.m).toArray()
  function hang(a, b, r, sag) {
    const L = Math.hypot(a[0] - b[0], a[2] - b[2]), n = Math.max(5, Math.round(L / 2.6)), base = pos.length / 3, d = L * sag
    for (let i = 0; i <= n; i++) { const t = i / n, p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t - d * 4 * t * (1 - t), a[2] + (b[2] - a[2]) * t], q = [b[0] - a[0], b[1] - a[1] - d * 4 * (1 - 2 * t), b[2] - a[2]]; for (const s of [-1, 1]) { pos.push(...p); dir.push(...q); side.push(s, r) } if (i) { const k = base + i * 2; idx.push(k - 2, k - 1, k, k, k - 1, k + 1) } }
  }
  for (const line of lines) for (let i = 1; i < line.length; i++) {
    const a = line[i - 1], b = line[i], L = Math.hypot(a.x - b.x, a.y - b.y); if (L > 62 || L < 6) continue
    const same = Math.cos(a.a - b.a) > 0 ? 1 : -1, s = 0.02 + rnd() * 0.006
    if (a.kind && b.kind) for (const z of HV) hang(at(a, 0.14, 9.12, z), at(b, 0.14 * same, 9.12, z * same), 0.008, s * 0.8)
    hang(at(a, 0, 7.42, 0.17), at(b, 0, 7.42, 0.17), 0.021, s * 1.15) // the twisted cable
    hang(at(a, 0, 6.02, -0.15), at(b, 0, 6.02, -0.15), 0.013, s * 1.4) // phone
    if (rnd() < 0.5) hang(at(a, 0, 5.72, -0.15), at(b, 0, 5.72, -0.15), 0.019, s * 1.6)
  }
  // service lines to the nearest walls, over the road if need be
  const [ox, oy] = m.centre, homes = m.buildings.filter((b) => Math.hypot(b[3] - ox, b[4] - oy) < 260).map((b) => ({ h: b[0], ring: pairs(b.slice(3)) }))
  for (const p of poles) {
    if (p.lone) { if (p.tie) hang(at(p, 0, 7.7, 0.1), at(p.tie, 0, 7.42, 0.17), 0.012, 0.022); continue }
    const near = []; for (const q of homes) { let best = [1e9]; q.ring.forEach(([x, y], i) => { const [u, w] = q.ring[(i + 1) % q.ring.length], ex = u - x, ey = w - y, t = Math.max(0.12, Math.min(0.88, ((p.x - x) * ex + (p.y - y) * ey) / (ex * ex + ey * ey || 1))), d = Math.hypot(x + ex * t - p.x, y + ey * t - p.y); if (d < best[0]) best = [d, x + ex * t, y + ey * t, q.h] }); if (best[0] > 4 && best[0] < 27) near.push(best) }
    near.sort((a, b) => a[0] - b[0]); for (const [d, x, y, h] of near.slice(0, 2 + (rnd() < 0.5 ? 1 : 0))) { if (homes.some((q) => inside((x + p.x) / 2, (y + p.y) / 2, q.ring))) continue; hang(at(p, 0, 7.2, 0.1), [x, ground(x, y) + Math.min(6.6, Math.max(3, h - 0.5)), -y], 0.009, 0.03) }
  }
  if (!idx.length) return g
  const geo = keep(new THREE.BufferGeometry()); geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); geo.setAttribute('dir', new THREE.Float32BufferAttribute(dir, 3)); geo.setAttribute('side', new THREE.Float32BufferAttribute(side, 2)); geo.setIndex(idx)
  const tall = { value: 1000 }, view = new THREE.Vector4()
  const line = new THREE.Mesh(geo, keep(new THREE.ShaderMaterial({
    transparent: true, depthWrite: false, side: THREE.DoubleSide, fog: true, uniforms: { ...THREE.UniformsUtils.clone(THREE.UniformsLib.fog), night, focus, open, tall },
    vertexShader: /* glsl */ `
      #include <common>
      #include <fog_pars_vertex>
      attribute vec3 dir; attribute vec2 side; uniform float focus, open, tall; varying float vA;
      void main() {
        vec4 mvPosition = modelViewMatrix * vec4(position, 1.); float z = max(.05, -mvPosition.z), dot_ = 2. * z / (projectionMatrix[1][1] * tall), w = max(side.y, .62 * dot_);
        vec3 t = normalize((modelViewMatrix * vec4(dir, 0.)).xyz), n = cross(t, normalize(mvPosition.xyz)); float l = length(n);
        vA = min(1., side.y / w) * smoothstep(.02, .12, l) * (1. - open * (1. - smoothstep(.95, 1.25, z / focus))) * (1. - smoothstep(190., 250., z));
        mvPosition.xyz += n / max(l, 1e-4) * side.x * w; gl_Position = projectionMatrix * mvPosition;
        #include <fog_vertex>
      }`,
    fragmentShader: /* glsl */ `
      #include <common>
      #include <fog_pars_fragment>
      uniform float night; varying float vA;
      void main() { if (vA < .01) discard; gl_FragColor = vec4(mix(vec3(.022, .023, .026), vec3(.006, .007, .01), night), vA);
        #include <fog_fragment>
      }`,
  })))
  line.frustumCulled = false; line.renderOrder = 4; line.onBeforeRender = (rd) => { rd.getCurrentViewport(view); tall.value = view.w || 1000 }; g.add(line)
  return g
}
