// An interactive venue and its surroundings: real footprints, heights and ground, lit by the sun where it is right now at the venue.
import * as THREE from 'three'
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js'
import { EffectComposer } from 'three/examples/jsm/postprocessing/EffectComposer.js'
import { SMAAPass } from 'three/examples/jsm/postprocessing/SMAAPass.js'
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import { N8AOPass } from 'n8ao'
import { finish, stand, studio } from './look.js'
import { FRONT, SOIL, gardens, lamps, setting, town as neighbours } from './town.js'
import { Kit, fitout } from './fitout.js'
import { Blocks, areaOf, ccw, flatten, groundOf, inset, pairs, shapeOf, inside, sightline } from './geo.js'
import { breeze, crowns, grove } from './trees.js'
import { dress } from './venue.js'
import { shoreline } from './water.js'
import { focus } from './focus.js'
import { weatherfx } from './weatherfx.js'
import { clouds } from './clouds.js'
import { life } from './life/index.js'
import { swims } from './life/people.js'
import { even } from './life/roads.js'
import { carriage, corner, corners, draw as strokes, street } from './world/street.js'
import { overhead, poleLines } from './world/wires.js'
import { QUALITY, qualityName, resolution, configure, samples } from './world/quality.js'
import { buildingFrame, cutaway, walkIn } from './world/framing.js'
import { dome } from './film/photography.js'
import { lighting } from './world/lighting.js'
import { earthView } from './world/earth.js'
import { liveWorld } from './world/detail.js'
import { OPEN, openness } from './world/openness.js'
import * as shots from './shots.js'

const UP_AXIS = new THREE.Vector3(0, 1, 0)
const C = (h) => new THREE.Color(h), V3 = (x, y, z) => new THREE.Vector3(x, y, z), AMBER = '#f0b429'

// Which way the sun is, as seen from a place on Earth at a real instant (ms), good to about a hundredth of a degree. Follows the low-precision method in Meeus's Astronomical Algorithms.
// Near the horizon the air bends light upwards, so the sun shows a little before it has risen.
export function sun(lat, lng, ms) {
  const R = Math.PI / 180, d = ms / 864e5 + 2440587.5 - 2451545, T = d / 36525, M = (357.52911 + T * 35999.05029) * R, node = (125.04 - 1934.136 * T) * R
  const lam = (280.46646 + T * 36000.76983 + (1.914602 - 0.004817 * T) * Math.sin(M) + (0.019993 - 0.000101 * T) * Math.sin(2 * M) + 0.000289 * Math.sin(3 * M) - 0.00569 - 0.00478 * Math.sin(node)) * R, tilt = (23.4392911 - 0.0130042 * T + 0.00256 * Math.cos(node)) * R
  const dec = Math.asin(Math.sin(tilt) * Math.sin(lam)), ha = (280.46061837 + 360.98564736629 * d + lng) * R - Math.atan2(Math.cos(tilt) * Math.sin(lam), Math.cos(lam)), la = lat * R
  const h = Math.asin(Math.sin(la) * Math.sin(dec) + Math.cos(la) * Math.cos(dec) * Math.cos(ha)), east = -Math.cos(dec) * Math.sin(ha), north = Math.cos(la) * Math.sin(dec) - Math.sin(la) * Math.cos(dec) * Math.cos(ha)
  const deg = Math.max(-1, h / R), seen = h + (h / R > -4 ? 1.02 / Math.tan((deg + 10.3 / (deg + 5.11)) * R) / 60 * R * Math.min(1, (h / R + 4) / 3) : 0), k = Math.cos(seen) / Math.hypot(east, north)
  return V3(east * k, Math.sin(seen), -north * k)
}
const RISE = Math.sin(-0.267 * Math.PI / 180)  // the top edge of the sun on the horizon

// From outside, a building standing between you and the venue ducks to just under your line of sight, and rises again as you move round it.
// Neighbours in the way of an open room are lowered to the height of the cut, whole, so they read as solid blocks and never as empty shells.
// Shadows are still cast at full height, so a lowered roof looks up its own where it really stands: that keeps each shadow at the foot of what throws it.
const LOWER = 'attribute vec4 mid; uniform vec4 slice; uniform vec4 look; uniform vec3 lookAt; uniform float lookW, lookL; float lowTo(){ if (slice.w > 0.) return distance(mid.xy, slice.xz) - mid.z < slice.w ? max(slice.y, mid.w + 1.4) : 1e5; vec2 d = mid.xy - lookAt.xz; float on = dot(d, look.xy), off = abs(d.x * look.y - d.y * look.x) - mid.z * .8, k = look.w * smoothstep(0., 14., on) * (1. - smoothstep(lookW, lookW + 22., off)) * (1. - smoothstep(lookL - 4., lookL + 6., on - mid.z)); return k <= 0. ? 1e5 : max(mid.w + 1.4, lookAt.y + max(0., on - mid.z) * look.z) + (1. - k) * 160.; } bool lowered(vec3 p){ return p.y > lowTo(); }\n'
const windows = (night, slice, sight, facades) => (sh) => {
  sh.uniforms.night = night; sh.uniforms.slice = slice; Object.assign(sh.uniforms, sight)
  sh.vertexShader = LOWER + FRONT.vertex + sh.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nvWall = wall; vSort = sort; vUpY = position.y; if (lowered(position)) { float y = lowTo(); y += (position.y - y) * .002; if (wall.x >= 0.) { vWall.y -= position.y - y; vSort.y = 1e4; } transformed.y = y; }').replace('#include <beginnormal_vertex>', '#include <beginnormal_vertex>\nif (wall.x < 0. && lowered(position)) objectNormal = vec3(0., 1., 0.);').replace('#include <shadowmap_vertex>', '#ifdef USE_SHADOWMAP\nif (wall.x < 0. && lowered(position)) worldPosition = modelMatrix * vec4(position, 1.);\n#endif\n#include <shadowmap_vertex>')
  if (facades) {
    sh.vertexShader = 'attribute vec4 profile; varying vec4 vProfile;\n' + sh.vertexShader.replace('vWall = wall;', 'vProfile = profile; vWall = wall;')
    sh.fragmentShader = 'varying vec4 vProfile;\n' + sh.fragmentShader.replace('#include <common>', '#include <common>\n' + facades.pars)
  }
  const colour = facades?.city || FRONT.colour()
  const glow = facades ? '#include <emissivemap_fragment>\ntotalEmissiveRadiance += roomLight;' : FRONT.glow
  sh.fragmentShader = FRONT.pars + sh.fragmentShader.replace('#include <color_fragment>', colour).replace('#include <roughnessmap_fragment>', facades?.rough || FRONT.rough).replace('#include <emissivemap_fragment>', glow)
}
const CLOSE = 125, contours = (sh, detail) => {
  sh.vertexShader = 'varying float vUp; varying float vOut; varying vec2 vXZ;\n' + sh.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nvUp = position.y; vOut = length(position.xz); vXZ = position.xz;')
  sh.fragmentShader = 'varying float vUp; varying float vOut; varying vec2 vXZ; uniform vec4 pit; uniform float pitT; uniform float stepM; uniform float inner; uniform float shade; uniform vec2 blow;\n' + (detail ? 'uniform sampler2D fine;\n' : '') + shoreline(sh.fragmentShader).replace('#include <map_fragment>', detail ? `vec4 sampled = texture2D(map, vMapUv); { vec2 a = abs(vXZ) / ${CLOSE}.; float k = 1. - smoothstep(.9, .98, max(a.x, a.y)); if (k > 0.) sampled = mix(sampled, texture2D(fine, vec2(vXZ.x, -vXZ.y) / ${CLOSE * 2}. + .5), k); } diffuseColor *= sampled;` : '#include <map_fragment>').replace('#include <color_fragment>', `vec2 pd = vXZ - pit.xy; if (pit.z > 0. && all(lessThan(abs(vec2(pd.x * cos(pitT) - pd.y * sin(pitT), pd.x * sin(pitT) + pd.y * cos(pitT))), pit.zw))) discard;
      #include <color_fragment>
      float k = vUp / stepM, e = abs(fract(k - .5) - .5) / max(fwidth(k), 1e-4), big = abs(fract(k / 5. - .5) - .5) / max(fwidth(k / 5.), 1e-4);
      float ln = max((1. - smoothstep(.5, 1.5, e)) * .16, (1. - smoothstep(.8, 1.9, big)) * .3) * smoothstep(inner * .8, inner * 1.05, vOut) * step(.6, vUp) * (1. - smoothstep(.35, .8, fwidth(k)));
      diffuseColor.rgb *= 1. - ln;
      vec2 cq = (vXZ - blow) / 95.; float cs = sin(cq.x + sin(cq.y * 1.3) * 1.2) + sin(cq.y * 1.1 + sin(cq.x * .8 + 2.) * 1.3) + .5 * sin(cq.x * 2.3 - cq.y * 1.9) + .25 * sin(cq.x * 4.1 + cq.y * 4.7); diffuseColor.rgb *= 1. - shade * smoothstep(.35, 1.15, cs);`)
}

// Streets, parks and water, drawn flat and laid over the ground: once in detail near the venue, once wider. The second picture says where it's water, which shines.
function paint(m, half, detail, soil, garden, marks = []) {
  const ROAD = soil.road || '#8f8d8a', FOOT = soil.kerb || '#d9d3c5'
  const S = detail ? 4096 : 2048, make = () => { const c = document.createElement('canvas'); c.width = c.height = S; return c.getContext('2d') }, x = make(), w = make(), k = S / (2 * half), X = (v) => S / 2 + v * k, Y = (v) => S / 2 - v * k
  x.fillStyle = soil.land; x.fillRect(0, 0, S, S); w.fillStyle = '#fff'; w.fillRect(0, 0, S, S)
  const trace = (c, rings) => { c.beginPath(); for (const r of rings) { for (let i = 0; i < r.length; i += 2) (i ? c.lineTo(X(r[i]), Y(r[i + 1])) : c.moveTo(X(r[i]), Y(r[i + 1]))); c.closePath() } }
  const fill = (list, color, edge, c = x) => { for (const rings of list) { trace(c, rings); c.fillStyle = color; c.fill('evenodd'); if (edge) { c.strokeStyle = edge[0]; c.lineWidth = edge[1] * k; c.lineJoin = 'round'; c.stroke() } } }
  const line = (l, color, wide) => { x.strokeStyle = color; x.lineCap = x.lineJoin = 'round'; for (const r of l) { x.lineWidth = Math.max(0.8, wide(r[0]) * k); x.beginPath(); for (let i = 1; i < r.length; i += 2) (i > 1 ? x.lineTo(X(r[i]), Y(r[i + 1])) : x.moveTo(X(r[i]), Y(r[i + 1]))); x.stroke() } }
  const A = m.area, D = m.wide, blue = soil.lake || '#7fb1bf', shore = [soil.wash || '#c9dcd9', 9], round = (q, more, color) => { x.fillStyle = color; corner(x, q, more, X, Y) }, roads = (l, edge, near) => {
    const q = [...l].sort((a, b) => a[0] - b[0]), W = near ? carriage : (v) => v, C = near ? corners(q, W, half) : []; const f = near ? 2.5 : 1.1; line(q, near ? '#a9a498' : edge, (v) => W(v) + f * 2 + (near ? 0.24 : 0)); for (const c of C) round(c, f + 0.12, '#a9a498'); if (near) { line(q, FOOT, (v) => W(v) + f * 2); for (const c of C) round(c, f, FOOT); line(q, '#c9c5ba', (v) => W(v) + 0.34); for (const c of C) round(c, 0.17, '#c9c5ba') } line(q, near ? ROAD : '#aaa69d', W); for (const c of C) round(c, 0, ROAD)
    if (near) strokes(x, marks, X, Y, k, (tint) => (tint === 'yellow' ? '#d8a93a' : '#dddcd8'))
  }
  fill(D.green, '#94a574'); line(D.stream, soil.wash || blue, (v) => v); fill(D.water, blue, shore); fill(D.water, blue)
  const core = () => { if (soil.yard) { const q = m.buildings.filter((b) => Math.hypot(b[3], b[4]) < half * 1.5).map((b) => [b.slice(3)]); fill(q, soil.yard, [soil.yard, 2.6]); fill(m.hero.map((h) => [h.ring]), soil.yard, [soil.yard, 7]) } fill(A.green, '#90a76d'); fill(A.wood, '#7f9862'); fill(A.sand, '#e8d3a2'); fill(A.pitch, '#86ae62', ['#e4ecd6', 0.5]); fill(A.plaza, '#ddd6c6'); fill(A.water, blue); line(m.road.filter((r) => r[0] < 3), soil.path || '#dcd4c1', (v) => v) }
  if (detail) core()
  roads(D.road, '#bcb7ab')
  if (detail) { roads(m.road.filter((r) => r[0] >= 3), '#bcb7ab', true); line(m.rail, '#6f6a62', () => 1.5); line(m.rail, '#a9a49a', () => 0.5); fill(A.pool, '#3fa9c4', ['#fbf8ee', 1.4]) }
  fill(D.water, '#4a4a4a', null, w); fill(A.water, '#4a4a4a', null, w); fill(A.pool, '#303030', null, w)
  garden?.shade(x, half, w)
  return [x, w].map((c, i) => { const t = new THREE.CanvasTexture(c.canvas); if (!i) t.colorSpace = THREE.SRGBColorSpace; t.anisotropy = 8; return t })
}

// What grows around the two venues modelled by hand; the rest say so in venue.js.
const TREES = { '55182e4b': { broad: 4, gum: 3, fig: 2, palm: 1.5, bangalow: 1.5, norfolk: 0.4 }, '61f7f2eb': { gum: 6, broad: 1, sage: 3 } }

// The most dots worth drawing: past this a big, sharp screen costs far more than the eye gets back. settled: how finely this computer turned out to manage, kept for the next venue.
let settled = 9

// hand: { ratio } for film: nothing moves on its own, whoever's filming asks for each frame
// canvas: one of the page's own to draw on, already named for screen readers. ratio: dots per CSS pixel, instead of what this computer manages.
export function build(box, m, { onPick, onHover, onMode, onEarth, onLost, still, country, ruled, start, quality, hand, canvas, ratio }) {
  m = { ...m, road: even(m.road) }
  const focal = { value: 1, open: { value: 0 } }  // how far off the thing being looked at is, and whether it's an opened room: then nothing on the street stands in front of it
  const rd = new THREE.WebGLRenderer({ canvas, antialias: false, powerPreference: 'high-performance' })
  rd.debug.checkShaderErrors = /[?&]check/.test(location.search)
  let mode = qualityName(quality), clean = !!hand, best = 1, heldFov = 0
  const chooseRatio = (w, h) => {
    if (ratio) return best = ratio
    best = hand?.ratio || resolution(mode, w, h, devicePixelRatio, rd.capabilities.maxTextureSize)
    return hand?.resolveFilm ? 1 : !hand && mode === 'auto' ? Math.min(best, settled) : best
  }
  rd.setPixelRatio(chooseRatio(box.clientWidth || 1, box.clientHeight || 1))
  rd.shadowMap.enabled = true; rd.shadowMap.type = THREE.PCFSoftShadowMap; rd.shadowMap.autoUpdate = false; rd.toneMapping = THREE.NeutralToneMapping; box.prepend(rd.domElement); if (!canvas) rd.domElement.setAttribute('aria-hidden', 'true')
  const scene = new THREE.Scene(), cam = new THREE.PerspectiveCamera(32, 1, 1, 30000), night = { value: 0 }, bin = [], keep = (o) => { bin.push(o); return o }, G = m.ground; rd.localClippingEnabled = true
  // Only the N8AO beauty target draws geometry. Multisampling the
  // full-screen post passes would waste memory without covering any edges.
  const world = hand || liveWorld()
  if (!hand) { world.quality = mode; world.msaa = samples(rd, mode) }
  if (world.immersion) world.water = world.immersion(rd, cam, scene, keep, night)
  if (hand?.resolveFilm) hand.msaa = Math.min(hand.msaa, rd.capabilities.maxSamples)
  const air = { ...breeze(), drift: { value: new THREE.Vector2() }, rain: { value: 0 }, film: world, mirror: world.reflectionUniforms() }, slice = { value: new THREE.Vector4(0, 0, 0, 0) }, fit = ruled ? null : fitout(m.id, G, scene, keep, night, AMBER, air, world), suit = fit ? null : dress(m, G, scene, keep, night, air, ruled, world)
  // streets we know better than the map does: a point on each, and how wide it is there
  if (suit?.roads) { const near = (r, x, y) => Math.min(...r.slice(1).flatMap((_, i, p) => { if (i % 2 || i + 3 >= p.length) return []; const [a, b, c, d] = p.slice(i), ex = c - a, ey = d - b, t = Math.max(0, Math.min(1, ((x - a) * ex + (y - b) * ey) / (ex * ex + ey * ey || 1))); return [Math.hypot(a + ex * t - x, b + ey * t - y)] })); m = { ...m, road: m.road.map((r) => { const q = r[0] >= 5 && suit.roads.find(([x, y]) => near(r, x, y) < 2.5); return q ? [q[2], ...r.slice(1)] : r }) } }
  // a venue on a slope keeps it: the ground close by is drawn more finely and laid to the heights it was measured at
  if (suit?.lie) { const was = groundOf(m), n = m.heights[0].length, rings = [...Array.from({ length: 16 }, (_, i) => i * 4), ...m.rings.filter((r) => r > 62)]; m = { ...m, rings, heights: rings.map((r) => Array.from({ length: n }, (_, j) => { const t = (j / n) * 2 * Math.PI; return was(r * Math.cos(t), r * Math.sin(t)) })) } }
  if (suit) m = { ...m, trees: m.trees.filter(([x, y]) => !suit.hits(x, y, 1)), zones: m.zones.map((z) => { const q = suit.rooms[z.zone]; return q ? { ...z, x: q.r.at[0], y: q.r.at[1], inside: !q.r.out, note: q.r.note || z.note, sure: q.r.note ? false : z.sure } : z }), heights: m.heights.map((r, i) => r.map((h, j) => { const t = (j / r.length) * 2 * Math.PI, x = m.rings[i] * Math.cos(t), y = m.rings[i] * Math.sin(t); if (m.rings[i] > 420) return h; const k = Math.min(...suit.level.map(([a, b, q]) => THREE.MathUtils.smoothstep(Math.hypot(x - a, y - b), q, q + 34))); return h * k + (G - 0.05 + (suit.lie?.(x, y) || 0)) * (1 - k) })) }; if (fit) { m = { ...m, trees: m.trees.filter(([x, y]) => !fit.inside(x, y)), heights: m.heights.map((r, i) => r.map((h, j) => { const t = (j / r.length) * 2 * Math.PI, q = Math.hypot(m.rings[i] * Math.cos(t) - fit.mid.x, m.rings[i] * Math.sin(t) + fit.mid.z), k = THREE.MathUtils.smoothstep(q, 52, 85); return h * k + (G - 0.05) * (1 - k) })) } }
  const add = (g, mat, { cast = true, take = true, to = scene } = {}) => { const o = new THREE.Mesh(keep(g), keep(mat)); o.castShadow = cast; o.receiveShadow = take; if (mat && !mat.transparent) o.renderOrder = 3; to.add(o); return o }

  const site = setting(m, TREES[m.id.slice(0, 8)] || suit?.trees)

  const garden = world.landscape(m, site, fit, suit, scene, keep, night)
  const soil = garden?.soil || SOIL[site]
  // from here on the road lies a kerb's height below the footpath, for everything that asks how high the ground is
  const kerbs = street(m, { country, keep, coarse: mode === 'smooth', bays: fit?.bays, extra: suit?.marks, own: suit?.kerbside, tar: soil.road })

  // ground, in rings
  const n = m.heights[0].length, pos = [], uv = [], uw = [], col = [], idx = [], hi = C('#fff6df'), top = Math.max(...m.heights.flat()), low = Math.min(...m.heights.flat()), one = C('#fff'), tint = new THREE.Color(), R = m.rings.at(-1), rise = Math.max(80, top - G)
  m.rings.forEach((r, i) => { for (let j = 0; j <= n; j++) { const a = (j / n) * 2 * Math.PI, x = r * Math.cos(a), y = r * Math.sin(a), h = m.heights[i][j % n], f = Math.min(1, Math.max(0, (h - G) / rise)); pos.push(x, h, -y); uv.push(x / (2 * m.r) + 0.5, y / (2 * m.r) + 0.5); uw.push(x / (2 * R) + 0.5, y / (2 * R) + 0.5); tint.copy(one).lerp(hi, f).multiplyScalar(1 - f * 0.14); col.push(tint.r, tint.g, tint.b) } })
  const inner = m.rings.findIndex((r) => r >= m.r - 1), near = [], far = []
  for (let i = 0; i < m.rings.length - 1; i++) for (let j = 0; j < n; j++) { const a = i * (n + 1) + j, b = a + n + 1; (i < inner ? near : far).push(a, b, a + 1, a + 1, b, b + 1) }
  const relief = { stepM: { value: top - low > 250 ? 25 : 5 }, inner: { value: m.r }, pit: air.pit, pitT: air.pitT, shade: { value: 0 }, blow: air.drift, rain: air.rain, tide: air.time, night, skyC: air.sky }
  const land = (ix, u, half, detail) => { const g = new THREE.BufferGeometry(), a = (k, v, q) => g.setAttribute(k, new THREE.Float32BufferAttribute(v, q)); a('position', pos, 3); a('uv', u, 2); a('color', col, 3); g.setIndex(ix); g.computeVertexNormals(); const maps = paint(m, half, detail, soil, garden, kerbs.paint.out).map(keep); add(g, groundSkin(maps, detail), { cast: !detail && top - low > 60 }); return maps }
  // the ground's look, and the same with a road laid on it
  const groundSkin = ([map, wet], detail, road) => { const mat = new THREE.MeshStandardMaterial({ map, roughnessMap: wet, vertexColors: true }); mat.onBeforeCompile = (sh) => { Object.assign(sh.uniforms, relief, detail && { fine: { value: fine } }); contours(sh, detail); garden?.surface(sh, detail); if (detail) kerbs.pave?.(sh, road) }; mat.defines.FLOCK = ''; mat.customProgramCacheKey = () => `land${detail}${road ? 'road' : ''}`; return mat }
  let fine
  function groundMaps() {
    fine = keep(paint(m, CLOSE, true, soil, garden, kerbs.paint.out)[0])
    const maps = land(near, uv, m.r, true); land(far, uw, R, false)
    if (kerbs.road) { add(kerbs.road((x, y) => [x / (2 * m.r) + 0.5, y / (2 * m.r) + 0.5]), groundSkin(maps, true, true), { cast: false }); const o = kerbs.kerb(relief); if (o) scene.add(o) }
  }
  if (!garden) groundMaps()
  const base = low - Math.max(45, R * 0.05), sp = [], sc = [], si = [], bands = [[0, '#8f8a66'], [0.035, '#8f8a66'], [0.035, '#a98c66'], [0.3, '#a98c66'], [0.3, '#93765a'], [1, '#93765a']]
  for (let j = 0; j <= n; j++) { const a = (j / n) * 2 * Math.PI, h = m.heights.at(-1)[j % n]; bands.forEach(([f, c]) => { const q = C(c); sp.push(R * Math.cos(a), h + (base - h) * f, -R * Math.sin(a)); sc.push(q.r, q.g, q.b) }) }
  for (let j = 0; j < n; j++) for (const b of [0, 2, 4]) { const a = j * 6 + b, c = a + 6; si.push(a, a + 1, c, c, a + 1, c + 1) }
  const sg = new THREE.BufferGeometry(); sg.setAttribute('position', new THREE.Float32BufferAttribute(sp, 3)); sg.setAttribute('color', new THREE.Float32BufferAttribute(sc, 3)); sg.setIndex(si); sg.computeVertexNormals(); add(sg, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 1, side: THREE.DoubleSide }), { cast: false, take: false })

  // the neighbourhood. Where a neighbour's mapped outline overlaps the venue's own, its corners are pushed back to the shared wall
  const own = suit ? suit.parts.filter((p) => !(p.y0 > 0)).map((p) => p.ring) : [], apart = (q) => q.map(([x, y]) => { for (const R of own) if (inside(x, y, R)) { let best = [1e9, x, y]; R.forEach((p, i) => { const n = R[(i + 1) % R.length], ex = n[0] - p[0], ey = n[1] - p[1], L = Math.hypot(ex, ey) || 1, t = Math.max(0, Math.min(1, ((x - p[0]) * ex + (y - p[1]) * ey) / L / L)), a = p[0] + ex * t, b = p[1] + ey * t, d = Math.hypot(x - a, y - b); if (d < best[0]) best = [d, a + (ey / L) * 0.15, b - (ex / L) * 0.15] }); return [best[1], best[2]] } return [x, y] })
  const sight = { look: { value: new THREE.Vector4(0, 1, 0, 0) }, lookAt: { value: new THREE.Vector3() }, lookW: { value: 20 }, lookL: { value: 1e5 } }  // level direction to the eye, how steeply it looks down, how much to duck; how wide a gap to leave; how far off the eye is, as nothing behind it is in the way
  const wallMat = () => { const w = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.86 }); w.onBeforeCompile = windows(night, slice, sight, world.facades); return w }
  const town = m.buildings.length ? add(neighbours(m, site, apart, world.equipment, world.facades?.frontage, country), wallMat()) : null
  // trees: kinds that grow there, in full near the venue and simpler further out
  const kinds = Object.entries(TREES[m.id.slice(0, 8)] || suit?.trees || { broad: 1 }), total = kinds.reduce((a, [, w]) => a + w, 0), pick = (i) => { let q = (((i * 7919) % 997) / 997) * total; for (const [k, w] of kinds) { if (q < w) return k; q -= w } return kinds[0][0] }
  const ground = groundOf(m), wayIn = m.road.filter((r) => r[0] >= 5).flatMap((r) => { const p = pairs(r.slice(1)), o = []; for (let i = 1; i < p.length; i++) o.push([p[i - 1], p[i], r[0] / 2 + 0.5]); return o }), clearOf = ([x, y]) => !wayIn.some(([a, b, w]) => { const ex = b[0] - a[0], ey = b[1] - a[1], t = Math.max(0, Math.min(1, ((x - a[0]) * ex + (y - a[1]) * ey) / (ex * ex + ey * ey || 1))); return Math.hypot(x - a[0] - ex * t, y - a[1] - ey * t) < w })
  const busyAt = [...m.buildings.map((q) => pairs(q.slice(3))), ...m.hero.map((h) => pairs(h.ring))], ours = (x, y, pad) => (fit ? fit.inside(x, y) || Math.hypot(x - fit.mid.x, y + fit.mid.z) < 26 : !!suit?.hits(x, y, pad + 1.5)), yard = gardens(m, site, ours, TREES[m.id.slice(0, 8)] || suit?.trees || { broad: 1 }).map((p) => ({ ...p, y: ground(p.x, p.y), z: -p.y }))
  let green = [...yard, ...m.trees.filter(clearOf).map(([x, y, , r], i) => { const k = pick(i), small = k === 'sage' || k === 'saguaro' || k === 'prickly'; return { k, x, y: ground(x, y), z: -y, r: small ? Math.min(1.1, r * 0.5) : Math.max(1.5, r * (k === 'palm' || k === 'date' || k === 'coconut' ? 0.85 : 1.05)), near: Math.hypot(x - m.centre[0], y - m.centre[1]) < 150 } }), ...(suit?.plants || []).map(([k, x, y, r, h, own]) => ({ k, x, y: ground(x, y), z: -y, r, h, own }))]
  if (garden) { green = garden.plant(green); groundMaps() }
  scene.add(grove(green, keep, air, world.batches))
  const leafy = crowns([...green, ...(fit ? fit.kit.plants.map((p) => { const q = fit.spot(p.u, p.v, p.y); return { ...p, x: q.x, y: q.y, z: q.z } }) : [])]).filter((c) => c[4] - c[3] > 1)

  // street lamps, kept off crossings, buildings and drives
  const vacant = (x, y) => !garden?.covered(x, y) && !(fit ? fit.inside(x, y) : suit?.hits(x, y, 1)) && !busyAt.some((q) => inside(x, y, q))
  const posts = lamps(m, (x, y) => clearOf([x, y]) && vacant(x, y), keep, night, focal, world.streetLights, overhead(country, site) && poleLines(m, vacant, 250, suit?.poles)); scene.add(posts.group)

  // people and traffic: guests and staff from the furniture, everyone else from the street map
  const hero = m.hero.map((h) => ccw(pairs(h.ring))), doors = fit ? fit.doors : suit ? Object.values(suit.rooms).filter((q) => !q.r.out && q.z.floor === 0 && suit.ahead(q) < 3).map((q) => { const t = q.r.turn * Math.PI / 180, o = q.r.d / 2 + 1.6, u = q.r.door || 0; return [q.r.at[0] + Math.sin(t) * o + Math.cos(t) * u, q.r.at[1] - Math.cos(t) * o + Math.sin(t) * u] }) : [], wet = [...m.area.water, ...m.area.pool].map((r) => pairs(r[0]))
  const still_ = scene.children.length, alive = life(scene, keep, night, m, { G, density: world.density, vehicles: world.vehicles, own: suit ? own : hero, film: world, doors, bays: fit?.bays, dodge: [...(suit?.kerbside?.beds || []), ...posts.at.map((p) => [p.x, p.y, 0.24])], country, smart: /hotel|hilton|resort|pullman|loews|melia/i.test(m.name), blocked: (x, y) => (fit ? inside(x, y, fit.ring) : false) || wet.some((r) => inside(x, y, r)) }), crowds = []
  if (fit) alive.add({ kit: fit.kit, at: fit.at, y: G, turn: fit.rot, kind: fit.kind, box: fit.box, door: fit.door, staff: fit.staff, always: true, id: m.zones[0]?.zone })
  if (suit) {
    if (suit.kit.seats.length) alive.add({ kit: suit.kit, at: [0, 0], y: G, turn: 0, kind: 'pub', walk: false, always: true })
    for (const q of suit.yards) if (q.kit.seats.length) alive.add({ ...q, y: G, kind: 'pub', walk: false, always: true })
    // each pool goes with the terrace it's nearest to; one on its own still has swimmers
    const home = new Map(), decks = Object.values(suit.rooms).filter((q) => q.r.out); for (const w of suit.pools) { const u = w[0].reduce((a, p) => a + p[0], 0) / w[0].length, v = w[0].reduce((a, p) => a + p[1], 0) / w[0].length, near = decks.map((q) => [Math.hypot(q.r.at[0] - u, q.r.at[1] - v) - Math.max(q.r.w, q.r.d) / 2, q]).sort((a, b) => a[0] - b[0])[0]; if (near && near[0] < 4) home.set(near[1], [...(home.get(near[1]) || []), w]); else alive.add({ kit: new Kit([]), at: [0, 0], y: G, turn: 0, kind: 'pool', walk: false, always: true, wet: [[w[0], G + w[1]]] }) }
    for (const q of Object.values(suit.rooms)) crowds.push([q, alive.add({ kit: q.kit, wet: (home.get(q) || []).map(([r, h]) => [r, G + h]), at: q.r.at, y: G + q.y, turn: q.r.turn * Math.PI / 180, kind: q.r.type, box: [-q.r.w / 2, -q.r.d / 2, q.r.w / 2, q.r.d / 2], door: q.r.entry || [q.r.door || 0, -q.r.d / 2 + 0.7], always: !!q.r.out, id: q.z.zone })])
    suit.watch = (q, lots) => lots.forEach((l) => crowds.push([q, alive.add({ ...l, y: G + q.y }), true]))
  }

  const moving = scene.children.slice(still_)

  // the venue: every floor as a plate inside clear walls
  const plates = [], skin = new Blocks(), lines = [], tall = Math.max(...m.hero.map((h) => h.h)), parts = m.hero.map((h) => ({ ...h, ring: ccw(pairs(h.ring)), holes: h.holes.map(pairs) }))
  if (!fit && !suit) for (const p of parts) {
    const fh = p.h / p.floors, sh = shapeOf(p.ring, p.holes)
    for (let i = 0; i <= p.floors; i++) plates.push(flatten(new THREE.ExtrudeGeometry(sh, { depth: i === p.floors ? 0.7 : 0.4, bevelEnabled: false }), G + i * fh - (i ? 0.2 : 0)))
    skin.walls(p.ring, G, G + p.h, 1); p.ring.forEach(([x, y], i) => { const a = p.ring[(i + p.ring.length - 1) % p.ring.length], b = p.ring[(i + 1) % p.ring.length], t = Math.abs(Math.atan2(b[1] - y, b[0] - x) - Math.atan2(y - a[1], x - a[0])); if (t > 0.35 && t < 5.9) lines.push(x, G, -y, x, G + p.h, -y); lines.push(x, G + p.h + 0.7, -y, b[0], G + p.h + 0.7, -b[1]) })
  }
  const plate = fit || suit ? null : add(mergeGeometries(plates), new THREE.MeshStandardMaterial({ color: '#fff8e8', roughness: 0.8, emissive: '#ffb84d', emissiveIntensity: 0 })); plates.forEach((g) => g.dispose())
  if (!fit && !suit) { const glass = add(skin.geometry(), new THREE.MeshStandardMaterial({ color: '#f7c04a', transparent: true, opacity: 0.34, roughness: 0.25, depthWrite: false, side: THREE.DoubleSide }), { cast: false, take: false }); glass.renderOrder = 2
  const lg = keep(new THREE.BufferGeometry()); lg.setAttribute('position', new THREE.Float32BufferAttribute(lines, 3)); scene.add(new THREE.LineSegments(lg, keep(new THREE.LineBasicMaterial({ color: '#7a5a10' })))) }

  // zones
  const Z = m.zones.map((z) => {
    const room = suit?.rooms[z.zone], host = parts.find((p) => p.floors >= 30 && z.floor > 6) || parts[0], fh = z.inside || z.floor ? host.h / host.floors : 3, small = Math.abs(areaOf(host.ring)) < 420 && z.inside, y = G + z.floor * fh, h = Math.max(2.4, fh * 0.8), mat = keep(new THREE.MeshStandardMaterial({ color: AMBER, emissive: AMBER, emissiveIntensity: 0.6, roughness: 0.5 })); let g
    if (fit) { g = flatten(new THREE.ExtrudeGeometry(shapeOf(ccw(fit.ring)), { depth: 0.015, bevelEnabled: false }), G + fit.floor); mat.transparent = true; mat.opacity = 0.38; mat.depthWrite = false }
    else if (room) { g = new THREE.BoxGeometry(room.r.w, 2.8, room.r.d); g.rotateY((room.r.turn * Math.PI) / 180); g.translate(room.r.at[0], G + room.y + 1.45, -room.r.at[1]); mat.transparent = true; mat.opacity = 0; mat.depthWrite = false }
    else if (small && m.zones.length < 4) { const cx = host.ring.reduce((a, p) => a + p[0], 0) / host.ring.length, cy = host.ring.reduce((a, p) => a + p[1], 0) / host.ring.length; g = flatten(new THREE.ExtrudeGeometry(shapeOf(host.ring.map(([a, b]) => [cx + (a - cx) * 0.93, cy + (b - cy) * 0.93])), { depth: h, bevelEnabled: false }), y + 0.45) }
    else { g = z.inside ? new THREE.BoxGeometry(13, h, 13) : new THREE.CylinderGeometry(6.5, 6.5, h, 8); g.translate(z.x, y + 0.5 + h / 2, -z.y) }
    const mesh = add(g, mat, { cast: false }); mesh.userData.z = z; const ghost = new THREE.Mesh(g, keep(new THREE.MeshBasicMaterial({ color: AMBER, transparent: true, opacity: 0.45, depthTest: false, depthWrite: false, toneMapped: false }))); ghost.renderOrder = 5; ghost.visible = !fit; if (room) mesh.visible = false; scene.add(ghost); g.computeBoundingBox(); const at = g.boundingBox.getCenter(V3()), rings = [0, 1, 2].map(() => { const o = new THREE.Mesh(keep(new THREE.RingGeometry(0.984, 1, 96)), keep(new THREE.MeshBasicMaterial({ color: AMBER, transparent: true, side: THREE.DoubleSide, depthWrite: false, toneMapped: false }))); o.rotation.x = -Math.PI / 2; o.position.copy(at); o.visible = false; scene.add(o); return o })
    return { z, mesh, mat, ghost, at, rings, room, top: V3(at.x, g.boundingBox.max.y, at.z) }
  })

  const INDOORS = C('#f1e8d8'), below = C('#cbbf9f')
  const hemi = new THREE.HemisphereLight('#ffffff', '#cbbf9f', 1), key = new THREE.DirectionalLight('#fff', 3), wideKey = new THREE.DirectionalLight('#000', 0); [[key, 4096], [wideKey, 2048]].forEach(([l, n]) => { l.castShadow = true; l.shadow.mapSize.set(n, n); Object.assign(l.shadow.camera, { left: -m.r, right: m.r, top: m.r, bottom: -m.r, near: 10, far: 4200 }) }); wideKey.shadow.bias = -0.0004; wideKey.shadow.normalBias = 0.9; scene.add(hemi, key, key.target, wideKey, wideKey.target); wideKey.target.position.set(m.centre[0], G, -m.centre[1]); key.target.position.set(m.centre[0], G, -m.centre[1])
  const aim = fit ? fit.aim : V3(m.centre[0], G + Math.min(tall * 0.42, 60), -m.centre[1]), wide = Math.max(...parts.flatMap((p) => p.ring.map(([x, y]) => Math.hypot(x - m.centre[0], y - m.centre[1])))), dist = fit ? fit.dist : Math.max(120, tall * 3.1, wide * (suit ? 2.7 : 3.6), m.buildings.filter((b) => b[0] > 30).length > 20 ? 230 : 0), ctl = new OrbitControls(cam, rd.domElement)
  const UP = m.buildings.some((b) => b[0] > 30) ? 0.62 : 0.5
  function eye([to, d, up], a = angle) { return V3(to.x + d * Math.cos(up) * Math.sin(a), to.y + d * Math.sin(up), to.z + d * Math.cos(up) * Math.cos(a)) }
  const over = sightline(m.buildings.map((q) => [pairs(q.slice(3)), q[2] + q[0]]))
  function clearest() {
    const y = Math.max(...parts.map((p) => p.h)), goals = [...m.zones.map((z) => V3(z.x, G + 2 + Math.max(0, z.floor) * (parts[0].h / parts[0].floors), -z.y)), aim, V3(aim.x, G + y * 0.8, aim.z)], south = m.lat < 0 ? 0 : Math.PI; let best = [-1, 0.6, UP]
    if (!town) return best; town.geometry.computeBoundingSphere()
    for (const lift of [0, 0.22]) for (let i = 0; i < 20; i++) { const a = (i / 20) * 2 * Math.PI, e = eye([aim, dist, UP + lift], a); let k = 0.12 * Math.cos(a - south + Math.PI) - lift * 2; for (const [j, g] of goals.entries()) { if (over(e, g, 4)) k += j < m.zones.length ? 2 / m.zones.length + 0.5 : 0.6 } if (k > best[0]) best = [k, a, UP + lift] }
    return best
  }
  // the side of the building where this zone's lit wall can be seen
  const sides = {}; function facing(zone) {
    const q = suit?.rooms[zone]; if (!q || !town) return [angle, lift]; if (sides[zone]) return sides[zone]
    const t = q.r.turn * Math.PI / 180, c = Math.cos(t), n = Math.sin(t), out = q.r.d / 2 + 0.8, y = G + Math.max(0, q.y) + 2, spots = [-0.4, 0, 0.4].map((u) => V3(q.r.at[0] + c * u * q.r.w + n * out, y, -(q.r.at[1] + n * u * q.r.w - c * out))); let best = [-9, angle, lift]
    for (const up of [UP - 0.12, UP, UP + 0.2, UP + 0.4, UP + 0.6]) for (let i = -5; i <= 5; i++) { const a = t + i * 0.24, e = eye([aim, dist, up], a); let k = Math.cos(i * 0.24 - 0.35) * 1.4 - Math.abs(up - UP) * 0.8; for (const g of spots) if (over(e, g, 0.5)) k += 0.7; if (k > best[0]) best = [k, a, up] }
    return (sides[zone] = [best[1], best[2], q.r.out ? null : { angle:t, spots }])
  }
  const [, angle, lift] = fit ? [0, fit.from, fit.up] : clearest(); let shown = null, side = null, where = 'close', inn = false, view = fit?.near
  // fit venues are open or closed in place; the others open one zone's room
  const room = () => (shown && suit ? suit.rooms[shown] : null), narrow = () => (W < 600 ? 1.4 : 1)
  const frameOf = () => {
    const q = room()
    if (where === 'street') return [V3(aim.x, G + 10, aim.z), 1050, .6, angle]
    if (where === 'land') return [V3(0, low, 0), R * 3.1, .5, angle]
    if (q) return !hand && !q.r.out ? cutaway(q,W,H,leafy) : [q.aim, q.dist*narrow(), .86, q.angle]
    if (fit) return inn ? [view[0].clone(), view[1]*narrow(), .82, angle] : [aim, dist*1.12*narrow(), fit.up*.9, angle]
    const [a,u,front] = side ? facing(side) : [angle,lift]
    return hand ? [aim,dist*narrow(),u,a] : buildingFrame(aim,G,suit?.parts||parts,a,u,W,H,see,front)
  }
  Object.assign(ctl, { enableDamping: true, dampingFactor: 0.06, maxPolarAngle: 1.52, minDistance: fit ? 7 : suit ? 7 : 40, maxDistance: R * 5, autoRotate: !still, autoRotateSpeed: 0.35, zoomToCursor: true })
  // the plain view of wherever we are: straight there, no flight
  const rest = () => { ctl.enableDamping = false; ctl.update(0); ctl.enableDamping = true }  // the spin left over from a drag, which would otherwise carry on from the next spot
  const LOWEST = ctl.maxPolarAngle; let posed = null  // the lens of a camera put at a chosen spot, from the picture's shape
  const settleOn = () => { rest(); posed = null; ctl.maxPolarAngle = LOWEST; const [to, d, up, a] = frameOf(); cam.position.copy(eye([to, d, up], a)); ctl.target.copy(to); ctl.autoRotate = !still; if (W && H) { cam.fov = W < 600 ? 46 : 32 } ctl.update(0) }

  const comp = new EffectComposer(rd, new THREE.WebGLRenderTarget(1, 1, { type: THREE.HalfFloatType })), ao = new N8AOPass(scene, cam, 1, 1); Object.assign(ao.configuration, { aoRadius: 9, distanceFalloff: 1, intensity: 3.2, color: C('#4a3a2a'), gammaCorrection: false, halfRes: devicePixelRatio > 1 }); if (hand) ao.setQualityMode('High'); ao.autoDetectTransparency = false; ao.configuration.transparencyAware = false;  // what's see-through here is shadows, glows and glass: shading them separately meant drawing the scene three times
  if (!hand) configure(rd, scene, ao, world, mode)
  else if (world.msaa > 1) ao.beautyRenderTarget.samples = world.msaa
  comp.addPass(ao); const lens = focus(cam, ao, !!hand); lens.uniforms.at = focal; comp.addPass(lens); const vapour = clouds(cam, ao, keep, { G, R, tall, aim, dist, girth: fit ? 19 : wide * 0.95 }); comp.addPass(vapour); const film_ = finish(cam, ao, lens, vapour, !!hand); comp.addPass(film_); const antialias = hand?.resolveFilm ? hand.resolveFilm(hand.ratio) : new SMAAPass(); comp.addPass(antialias); const glint = studio(rd, scene, true)
  const photo = (hand ? hand.photography : lighting)({ rd, scene, cam, keep, air, night, fit, suit, G, glint, venue:m.id })
  // how much sky each spot near the venue can see: worked out once, before the first picture that shows the building closed
  const shade = hand ? null : (() => {
    const span = Math.min(240, Math.max(96, wide * 2 + 56)), x = aim.x, y = -aim.z, by = span / 12, spots = Array.from({ length: 169 }, (_, i) => ground(x + (i % 13 - 6) * by, y + (Math.floor(i / 13) - 6) * by)), floor = Math.min(...spots) - 0.6
    const tops = m.buildings.filter((b) => Math.hypot(b[3] - x, b[4] - y) < span * 0.6).map((b) => b[2] + b[0]), high = Math.min(150, Math.max(22, G + tall + 3 - floor, ...tops.map((h) => h + 3 - floor))), small = mode === 'smooth'
    return openness({ rd, scene, keep, at: [x, -y], floor, span, high, moving, ...(small && { ways: 48, fine: 128, tall: 48 }) })
  })(), shut = () => (fit ? !inn : !room() || !!room().r.out), shaded = () => { if (shade && !shade.done && shut()) shade.work() }
  let W = 1, H = 1, plinth = null; const grain = () => { const r = hand?.ratio || rd.getPixelRatio(); rd.setSize(W, H); comp.setPixelRatio(r); comp.setSize(W, H); plinth?.size(H * r); lens.uniforms.px.value.set(1 / (W * r), 1 / (H * r)) }, size = () => { W = box.clientWidth || 1; H = box.clientHeight || 1; rd.setPixelRatio(chooseRatio(W, H)); grain(); cam.aspect = W / H; cam.fov = posed ? posed(W / H) : W < 600 ? 46 : 32; cam.updateProjectionMatrix() }, ro = new ResizeObserver(size); size(); ro.observe(box)

  const SKY = [[-0.32, '#1a2236'], [-0.1, '#4d5479'], [-0.01, '#c4959a'], [0.07, '#efc9a4'], [0.18, '#ece3d0'], [0.32, '#e0e8e7']].map(([a, c]) => [a, C(c)]), bg = new THREE.Color(); plinth = hand ? hand.dome(scene, keep, air) : stand(scene, keep, { R, low, base, angle, name: m.name })
  const skyDome = hand ? plinth : dome(scene, keep, air)
  const sky = weatherfx(scene, keep, air, still, { relief, sky: vapour }), grey = new THREE.Color(); scene.fog = new THREE.Fog('#fff', 1e6, 2e6); let kept = null, bolt = 0
  // snow lying on everything that faces up, only added to the materials the first time it snows. Not while a roof is off.
  const lying = { value: 0 }; let snowy = false
  const settle = () => {
    lying.value = inn ? 0 : 0.9 * Math.min(1, (sky.now?.snow || 0) * 1.6); if (!lying.value || snowy) return; snowy = true
    const all = new Set(); scene.traverse((o) => [o.material].flat().forEach((q) => q?.isMeshStandardMaterial && !q.transparent && all.add(q)))
    for (const q of all) { const was = q.onBeforeCompile, key = q.customProgramCacheKey(); q.onBeforeCompile = (sh, x) => { was.call(q, sh, x); sh.uniforms.lying = lying; sh.fragmentShader = 'uniform float lying;\n' + sh.fragmentShader.replace('#include <lights_physical_fragment>', 'diffuseColor.rgb = mix(diffuseColor.rgb, vec3(.93, .95, .98), lying * smoothstep(.45, .85, inverseTransformDirection(normal, viewMatrix).y));\n#include <lights_physical_fragment>') }; q.customProgramCacheKey = () => key + 'snow'; q.needsUpdate = true }
  }
  plinth.size(H * (hand?.ratio || rd.getPixelRatio()))
  const cost = { life: 0, draw: 0, all: 0 }  // milliseconds a frame, for checking
  let hour = null, want = null, state = { on: null, playing: new Set(), hot: null }
  // when: the real instant at the venue. Sunlight starts at sunrise and ends at sunset; dusk, lamps and moonlight follow once it's down.
  // a sharp shadow map round what's being looked at, and how far shadows blur
  let haze_ = 1, tight = null; const spread = () => { for (const l of [key, wideKey]) l.shadow.radius = 4190 * 0.036 * haze_ / (l.shadow.camera.right * 2) }
  const cast = (q, at) => { if (q === tight) return; tight = q; const c = key.shadow.camera; Object.assign(c, { left: -q, right: q, top: q, bottom: -q }); c.updateProjectionMatrix(); key.shadow.normalBias = q / 1100; key.shadow.bias = -0.00002 - q * 3e-7; const d = key.position.clone().sub(key.target.position); key.target.position.copy(at); key.target.updateMatrixWorld(); key.position.copy(at).add(d); spread(); rd.shadowMap.needsUpdate = true }
  const light = (when) => {
    kept = [when]; const w = sky.now, dull = w ? Math.min(1, Math.max(0, w.cloud - 0.25) * 0.85 + (w.rain || w.snow ? 0.35 : 0) + (w.fog ? 0.4 : 0)) : 0; const v = sun(m.lat, m.lng, when), up = v.y, day = up > RISE, beam = Math.min(1, Math.max(0, (up - RISE) / 0.06)), moonlit = THREE.MathUtils.smoothstep(-up, 0.04, 0.14), low = day ? (1 - THREE.MathUtils.smoothstep(up, 0.08, 0.42)) * beam : 0,  // low: the eye opens up as the sun sinks, so its long light stays bright and warm on the ground
      d = THREE.MathUtils.smoothstep(up, -0.12, 0.22), glow = Math.max(0, 1 - Math.abs(up - 0.04) / 0.22)
    if (want && want.distanceTo(v) < 0.004) return; want = v
    const at = SKY.findIndex(([a]) => a > up); if (at < 0) bg.copy(SKY.at(-1)[1]); else if (!at) bg.copy(SKY[0][1]); else bg.copy(SKY[at - 1][1]).lerp(SKY[at][1], (up - SKY[at - 1][0]) / (SKY[at][0] - SKY[at - 1][0])); const lum = bg.r * 0.3 + bg.g * 0.59 + bg.b * 0.11; bg.lerp(grey.setRGB(lum * 0.86, lum * 0.9, lum * 0.95), dull * 0.85); if (w) bg.multiplyScalar(1 - 0.2 * (w.rain || 0) - (w.storm ? 0.1 : 0)); if (w?.fog || w?.snow) bg.lerp(grey.setRGB(lum * 1.02, lum * 1.05, lum * 1.09), 0.6); scene.fog.color.copy(bg); air.sky.value.copy(bg); night.value = 1 - THREE.MathUtils.smoothstep(up, -0.105, 0.035); const from = day ? v.clone() : V3(-0.5, 0.75, 0.45).normalize(); from.y = Math.max(from.y, 0.05); from.normalize()
    for (const l of [key, wideKey]) l.position.copy(l.target.position).addScaledVector(from, 2000)
    key.intensity = day ? (3.35 + low * .36) * beam * (1 - dull * .77) : .72 * moonlit
    key.color.copy(day ? C('#fff4dd').lerp(C('#ffb574'), glow * .86) : C('#9ebafa'))
    haze_ = .41 + dull * (hand ? 3 : 2.26)
    spread()
    plinth.set(bg, from, .4 * (1 - dull * .7) * (day ? 1 : .4))
    if (!hand) skyDome.set(bg, v)
    skyDome.weather(night.value, w?.cloud || 0)
    hemi.color.copy(C('#728abd')).lerp(C('#c8dbff'), d).lerp(C('#e8e8e8'), dull * d * .67)
    hemi.userData.outdoor = hemi.intensity = .31 + .19*d + dull*.26*d
    scene.environmentIntensity = .34 + .08*night.value
    if (hand) {
      hemi.color.set(day ? '#c8dbff' : '#728abd')
      hemi.userData.outdoor = hemi.intensity = day ? .5 : .31
      scene.environmentIntensity = day ? .34 : .42
    }
    glint.set({ sky: bg, sun: from, color: key.color.clone().multiplyScalar(key.intensity), ground: C(SOIL[site].land), night: night.value, dull }); film_.night.value = night.value; posts.dusk?.(night.value); hemi.userData.base = hemi.intensity; vapour.sun(from, key.color, bg, night.value, dull); alive.sun(v, day ? dull : 1); suit?.dusk(night.value); if (plate) plate.material.emissiveIntensity = 0.1 + night.value * 0.3; fit?.dusk(night.value); rd.shadowMap.needsUpdate = true; box.dataset.night = night.value > 0.5 ? '1' : ''
  }
  let earth = null, destination = null
  const paintZones = () => {
    const markers = !clean && !earth?.phase && !(film && shot && !shot.plain)
    fit?.clean(!markers)
    Z.forEach((k) => { const cur = k.z.profile === state.on, hot = k.z.zone === state.hot, play = state.playing.has(k.z.zone); k.mat.color.set(cur ? AMBER : '#5f93c9'); k.mat.emissive.set(cur ? AMBER : '#3f7fc4'); k.base = (cur ? 0.75 : 0.35) + (hot ? 0.5 : 0); k.mat.emissiveIntensity = k.base; k.ghost.material.color.set(cur ? AMBER : '#5f93c9'); k.ghost.material.opacity = cur ? 0.55 : hot ? 0.6 : 0.3; if (k.room) { k.ghost.visible = false; suit.mark(k.z.zone, cur ? AMBER : '#4f8fd6', cur ? 0.9 : hot ? 0.75 : 0.4, !markers, hot) }
    k.mesh.visible = markers && !k.room
    k.ghost.visible = markers && !k.room && !fit
    k.rings.forEach((r) => { r.visible = markers && play && cur && !(k.room && shown && shown !== k.z.zone) }) })
  }

  // pointing and picking
  const ray = new THREE.Raycaster(), pt = new THREE.Vector2(); let down = null
  const hit = (e) => { if (clean || earth?.phase) return; const b = rd.domElement.getBoundingClientRect(); pt.set(((e.clientX - b.left) / b.width) * 2 - 1, 1 - ((e.clientY - b.top) / b.height) * 2); ray.setFromCamera(pt, cam); return ray.intersectObjects(Z.map((k) => k.mesh))[0]?.object.userData.z }
  const move = (e) => { if (e.buttons) return; const z = hit(e); rd.domElement.style.cursor = z ? 'pointer' : 'grab'; onHover(z?.zone || null) }, press = (e) => { down = [e.clientX, e.clientY] }, up = (e) => { if (down && Math.hypot(e.clientX - down[0], e.clientY - down[1]) < 5) { const z = hit(e); if (z) onPick(z) } down = null }
  rd.domElement.addEventListener('pointermove', move); rd.domElement.addEventListener('pointerdown', press); rd.domElement.addEventListener('pointerup', up)

  // labels are ordinary buttons kept to the left and right of the venue, pushed apart when they'd overlap
  const P = V3(), right = V3(), above = V3(), corners = parts.flatMap((p) => { const x = p.ring.map((q) => q[0]), y = p.ring.map((q) => q[1]); return [Math.min(...x), Math.max(...x)].flatMap((a) => [Math.min(...y), Math.max(...y)].flatMap((b) => [G, G + p.h].map((h) => V3(a, h, -b)))) }), sx = (p) => (p.x + 1) * W / 2, sy = (p) => (1 - p.y) * H / 2
  const pins = new Map(); let measured = 0
  const place = () => {
    if (clean || earth?.phase) return
    const fresh = measured++ % 20 === 0
    let x0 = 1e9, x1 = -1e9; for (const c of corners) { P.copy(c).project(cam); if (P.z < 1) { x0 = Math.min(x0, sx(P)); x1 = Math.max(x1, sx(P)) } } x0 = Math.max(x0, W * 0.2); x1 = Math.min(x1, W * 0.8)
    const away = cam.position.distanceTo(ctl.target) > 1600
    const mid = (x0+x1)/2, sides = [[],[]], off = []
    // At narrow widths the weather moves below the zone buttons and
    // camera controls wrap. Reserve both rows before packing the pins.
    const compact = window.innerWidth <= 820
    const top = compact ? 88 : 58, bottom = W < 430 ? 110 : W < 740 ? 88 : 58
    const full = [[0,0,W,top-9], [0,H-bottom+9,W,H]]
    cam.updateMatrixWorld(); right.setFromMatrixColumn(cam.matrixWorld, 0); above.setFromMatrixColumn(cam.matrixWorld, 1)
    for (const k of Z) {
      let pin = pins.get(k); if (!pin?.el?.isConnected || !pin.stem?.isConnected) pins.set(k, pin = { el: box.querySelector(`[data-pin="${k.z.zone}"]`), stem: box.querySelector(`[data-stem="${k.z.zone}"]`) }); const { el, stem } = pin; if (!el || !stem) continue; if (fresh || !pin.w) { pin.w = el.offsetWidth; pin.h = el.offsetHeight }  // reading sizes makes the browser lay the page out, so not every frame
      const on = !away || k.z.profile === state.on; P.copy(k.at).project(cam); const x = sx(P), y = sy(P), seen = P.z < 1 && x > 0 && x < W && y > 0 && y < H && (!shown || shown === k.z.zone); el.style.visibility = on ? 'visible' : 'hidden'; stem.style.visibility = on && seen ? 'visible' : 'hidden'; el.classList.toggle('far', on && !seen); if (!on) continue
      if (seen && (shown || (fit && inn))) { stem.style.visibility = 'hidden'; const x = W - pin.w - 12, y = top; el.style.transform = `translate(${x}px,${y}px)`; full.push([x, y, W, y + pin.h]); continue }  // inside a room its name needs no line to it
      if (seen) sides[Z.length > 1 && x < mid ? 0 : 1].push({ el, stem, x, y, w: pin.w, h: pin.h })
      else { P.copy(k.at).sub(ctl.target); off.push({ el, a: Math.atan2(-P.dot(above), P.dot(right)), w: pin.w, h: pin.h }) }
    }
    if (sides[1].length > sides[0].length + 1 && Z.length > 1) { sides[1].sort((a, b) => a.x - b.x); sides[0].push(...sides[1].splice(0, Math.floor((sides[1].length - sides[0].length) / 2))) }
    sides.forEach((L, side) => { L.sort((a, b) => a.y - b.y); const all = L.reduce((a, o) => a + o.h + 8, -8), c = L.reduce((a, o) => a + o.y, 0) / (L.length || 1); let y = Math.min(Math.max(top, c - all / 2), Math.max(top, H - bottom - all)); for (const o of L) { const lx = Math.round(side ? Math.min(W - o.w - 10, x1 + 34) : Math.max(10, x0 - 34 - o.w)), ey = y + Math.min(o.h / 2, 20), ex = side ? lx : lx + o.w; o.el.style.transform = `translate(${lx}px,${Math.round(y)}px)`; o.stem.setAttribute('d', `M${o.x} ${o.y}L${ex + (side ? -14 : 14)} ${ey}L${ex} ${ey}`); full.push([lx, y, lx + o.w, y + o.h]); y += o.h + 8 } })
    // A zone that can't be seen from here is only a direction: its name sits at the edge of the view with an arrow, sliding along the edge to a free spot.
    off.sort((a, b) => a.a - b.a); for (const o of off) {
      const c = Math.cos(o.a), s = Math.sin(o.a), l = 10, r = W - 10 - o.w, t = top, b = H - bottom - o.h, cx = (l + r) / 2, cy = (t + b) / 2, kx = Math.abs(c) < 1e-4 ? 1e9 : (r - l) / 2 / Math.abs(c), ky = Math.abs(s) < 1e-4 ? 1e9 : (b - t) / 2 / Math.abs(s), f = Math.min(kx, ky), wall = kx < ky, x = cx + c * f, y = cy + s * f; let X = x, Y = y
      for (let i = 0; i < 480; i++) { const j = i % 160, d = Math.ceil(j / 2) * 8 * (j % 2 ? 1 : -1), row = Math.floor(i / 160) * (o.h + 8), u = wall ? x - Math.sign(c) * row : x + d, v = wall ? y + d : y - Math.sign(s) * row; if (u < l - 1 || u > r + 1 || v < t - 1 || v > b + 1 || full.some(([p, q, m, n]) => u < m + 8 && u + o.w + 8 > p && v < n + 8 && v + o.h + 8 > q)) continue; X = u; Y = v; break }
      full.push([X, Y, X + o.w, Y + o.h]); o.el.style.transform = `translate(${Math.round(X)}px,${Math.round(Y)}px)`; o.el.style.setProperty('--way', `${o.a}rad`)
    }
  }
  const lipT = new THREE.Vector4(); let level_ = 0, frame, last = performance.now(), run = 0, frames = 0

  // one picture fading into the next: the last frame is held over the canvas while the new one plays underneath
  let veil = box.querySelector('canvas.veil'); if (!veil) { veil = document.createElement('canvas'); veil.className = 'veil'; veil.setAttribute('aria-hidden', 'true') } rd.domElement.after(veil)
  function drawEarth() {
    earth.draw(want || UP_AXIS,run,box.querySelector('.earth-pin'),sky.now?.cloud)
  }
  const hold = () => {
    if (!frames || hand) return false
    if (!earth?.phase || earth.opacity < 1) comp.render(0)
    if (earth?.phase) drawEarth()
    const c = rd.domElement
    veil.width = c.width
    veil.height = c.height
    veil.getContext('2d').drawImage(c, 0, 0)
    veil.style.transition = 'none'
    veil.style.opacity = 1
    return true
  }
  const reveal = ms => requestAnimationFrame(() => requestAnimationFrame(() => {
    veil.style.transition = `opacity ${ms}ms ease-in-out`
    veil.style.opacity = 0
  }))
  const cut = (f, ms = 420) => { const held = hold(); f(); lensNow = true; if (held) reveal(still ? 0 : ms) }; let lensNow = true

  // cinematic: starts on the plain view, then moves through slow shots. Dragging hands the camera over.
  let film = false, likes = !!start?.film && !still, shot = null, reel = [], turnNo = 0, whole = false
  // a crown near the middle of the picture, or one the camera is standing in
  const leaves = (e, to, wide) => { const x = to.x - e.x, z = to.z - e.z, L = Math.hypot(x, z) || 1; return leafy.some(([a, b, r, lo, hi]) => { const t = ((a - e.x) * x + (b - e.z) * z) / L; if (t < -r || t > L + r * 0.3) return false; const off = Math.abs((a - e.x) * z - (b - e.z) * x) / L, y = e.y + (to.y - e.y) * Math.max(0, Math.min(1, t / L)), slack = wide * Math.max(0, t); return off < r * 1.05 + 0.4 + slack && y > lo - 0.3 - slack && y < hi + 0.4 + slack }) }
  const see = (e, to) => over(e, to, 5) && !leaves(e, to, 0), open_ = (e, to) => !leaves(e, to, 0.1), solidly = sightline(parts.map((p) => [p.ring, G + p.h])), blocks = [...m.buildings.map((q) => [pairs(q.slice(3)), q[2] + q[0]]), ...parts.map((p) => [p.ring, G + p.h])], own_ = (e) => { if (!fit) return false; const x = e.x - fit.at[0], y = -e.z - fit.at[1], c = Math.cos(fit.rot), n = Math.sin(fit.rot), u = x * c + y * n, v = -x * n + y * c, b = fit.box; return e.y < G + 11 && u > b[0] - 2 && u < b[2] + 2 && v > b[1] - 2 && v < b[3] + 2 }, free = (e) => !own_(e) && e.y > alive.ground(e.x, -e.z) + 1.5 && !blocks.some(([r, h]) => e.y < h + 1.5 && inside(e.x, -e.z, r))
  const sitters = () => alive.groups.filter((g) => g.show && !g.far).flatMap((g) => g.list.filter((p) => p.seat && !p.path && p.k > 0.9 && p.seat.pose !== 'lie' && p.seat.pose !== 'recline').map((p) => { const [x, y] = g.out([p.u, p.v]); return { x, y: g.y + p.seat.y, z: -y, a: g.turn + p.a, head: p.seat.stand ? 1.66 : (p.seat.h || 0.45) + 0.78, who: p } })).filter((p) => { const q = room(); return !q || Math.hypot(p.x - q.aim.x, p.z - q.aim.z) < Math.hypot(q.r.w, q.r.d) / 2 }).map((p) => ({ ...p, less: (p.who.seat.stand ? 2 : 0) + swims(p.who.look.id) })).sort((a, b) => a.less - b.less).filter((p, i, L) => p.less === L[0].less)
  const bush = (p) => [p.u, p.v, 0, p.r * 1.7, p.r * 1.7, p.y, p.y + p.r * 2.6]  // a pot plant is something to stand clear of and look past
  const folk = () => alive.groups.filter((g) => g.show && !g.far).flatMap((g) => g.list.filter((p) => p.k > 0.5).map((p) => { const [x, y] = g.out([p.u, p.v]); return { x, z: -y, y: g.y } }))
  // nothing standing between the camera and someone in an open-air zone: no table, bar, plant or other person
  const past = (q) => (e, to) => { const t = q.r.turn * Math.PI / 180, c = Math.cos(t), n = Math.sin(t), D = e.distanceTo(to), boxes = [...q.kit.solids, ...q.kit.plants.map(bush)], P = V3(0, 0, 0), others = folk(); for (let d = 0; d < D - 0.7; d += 0.15) { P.copy(e).lerp(to, d / D); const x = P.x - q.r.at[0], y = -P.z - q.r.at[1], u = x * c + y * n, v = -x * n + y * c, h = P.y - G - q.y, pad = d < 0.3 ? 0.45 : 0.06; if (boxes.some(([a, b, r, w, l, lo, hi]) => { if (h < lo - pad || h > hi + pad) return false; const X = u - a, Z = v - b, C = Math.cos(r), S = Math.sin(r); return Math.abs(X * C + Z * S) < w / 2 + pad && Math.abs(-X * S + Z * C) < l / 2 + pad }) || (h < 1.9 && others.some((f) => Math.hypot(f.x - P.x, f.z - P.z) < 0.4))) return false } return true }
  // for film: how good a view it is, from 0 to 1, by looking out along rays. Nothing right in front of the lens, and whoever it's about not hidden
  const look_ = new THREE.Raycaster(), rate = (s) => { const L = []; scene.traverseVisible((o) => { if (o.isMesh && !o.isSkinnedMesh && o.geometry?.attributes.position && !o.material?.uniforms && o.material?.side !== undefined && !(o.material.transparent && o.material.opacity < 0.95) && !o.userData.folk) L.push(o) }); let bad = 0, n = 0; for (const k of [0, 0.5, 1]) { const [e, to] = s.at(k, 0), D = e.distanceTo(to), F = to.clone().sub(e).normalize(), X = V3(-F.z, 0, F.x).normalize(), Y = X.clone().cross(F); for (const x of [-0.45, 0, 0.45]) for (const y of [-0.22, 0, 0.22]) { look_.set(e, F.clone().addScaledVector(X, x).addScaledVector(Y, y).normalize()); const want = !x && !y ? D * 0.72 : Math.min(D > 14 ? D * 0.35 : 1.3, D * 0.4); look_.far = want; n++; if (look_.intersectObjects(L, false).length) bad += !x && !y ? 4 : 1 } } return Math.max(0, 1 - bad / n) }
  const plan = () => {
    turnNo = 0; const q = room(); if (where !== 'close') { const [to, d, up, a] = frameOf(); reel = [[0.55, 1, 0.5], [0.3, 0.7, 0.35], [0.9, 0.8, 0.6]].map(([u, z, da]) => () => ({ len: 12, at: (k) => [eye([to, d * z, u], a + da * (k - 0.5)), to] })); return }
    if (q?.r.out && (hand || !walkIn(q))) reel = shots.terrace({ aim: q.aim, w: q.r.w, d: q.r.d, angle: q.angle, floor: G + q.y, ok: (e, to) => free(e) && over(e, to, 1) && solidly(e, to, 1) && !leaves(e, to, 0.08), clear: past(q), people: () => sitters().filter((p) => Math.abs(p.y - G - q.y) < 2) })
    else if (q) { const t = q.r.turn * Math.PI / 180, c = Math.cos(t), n = Math.sin(t); reel = shots.inside({ kit:q.kit, rect: [-q.r.w / 2, -q.r.d / 2, q.r.w / 2, q.r.d / 2], floor: 0, solids: [...q.kit.solids, ...q.kit.plants.map(bush)], folk: () => folk().filter((p) => Math.abs(p.y - G - q.y) < 2), people: () => sitters().map((p) => ({ ...p, y: p.y - G - q.y })), put: (u, v, y) => V3(q.r.at[0] + u * c - v * n, G + q.y + y, -(q.r.at[1] + u * n + v * c)), back: (p) => { const x = p.x - q.r.at[0], y = -p.z - q.r.at[1]; return [x * c + y * n, -x * n + y * c] } }) }
    else if (fit && inn) { const U = fit.zone.map((p) => p[0]), V = fit.zone.map((p) => p[1]), c = Math.cos(fit.rot), n = Math.sin(fit.rot), up = view === fit.upper ? 3.65 : fit.floor; reel = shots.inside({ kit:fit.kit, rect: [Math.min(...U), Math.min(...V), Math.max(...U), Math.max(...V)], floor: up, solids: [...fit.kit.solids, ...fit.kit.plants.map(bush)], within: (u, v) => inside(u, v, fit.zone), folk, people: () => sitters().map((p) => ({ ...p, y: p.y - G })), put: fit.spot, back: (p) => { const x = p.x - fit.at[0], y = -p.z - fit.at[1]; return [x * c + y * n, -x * n + y * c] } }) }
    else reel = shots.outside({ open: open_, aim: V3(aim.x, G + Math.min(tall * 0.4, 40), aim.z), dist: fit ? fit.dist * 0.95 : dist, angle: frameOf()[3], tall, girth: fit ? Math.max(fit.box[2] - fit.box[0], fit.box[3] - fit.box[1]) * 0.5 : wide, see, free, legs: alive.cars.legs, cars: () => alive.cars.list, ground: alive.ground, faces: suit ? Object.values(suit.rooms).filter((o) => !o.r.out && o.z.floor >= 0).map((o) => ({ at: V3(o.r.at[0], G + o.y + 2, -o.r.at[1]), a: facing(o.z.zone)[0] })) : [] })
  }
  const roll = () => { for (let i = 0; i < reel.length; i++) { const s = reel[turnNo++ % reel.length](); if (s) { shot = { ...s, t: 0 }; return } } shot = null }
  // Inside a room the cinematic camera stands on the floor, so the walls and ceiling go back up. They're only cut for the view from above.
  // from outside, people show through the windows of the first few rooms
  const seenIn = () => {
    const q = shown ? suit.rooms[shown] : null
    let few = 5
    for (const [o,group,lot] of crowds) {
      group.show = lot ? o === q && !suit.alone : o === q || (o.box.visible && (!!q || few-- > 0))
      if (group.show && !group.far) alive.folk.prepare(group.list)
    }
  }
  const wallsUp = () => { const q = room(), on = film && where === 'close' && (q ? !q.r.out : !!fit && inn); if (on === whole) return; whole = on; if (fit) fit.open(level_, true, on); else { suit.open(shown, true, on); slice.value.w = on ? 0 : q ? Math.max(70, q.dist * 1.5) : 0; if (town) town.castShadow = on || !q; seenIn() } rd.shadowMap.needsUpdate = true }
  // the view you asked for comes first and turns slowly for a few seconds. A room starts straight away from inside
  const open = () => { settleOn(); shot = null; film = likes; onMode?.(film); if (film) { plan(); if (where === 'close' && (fit ? inn : walkIn(room())) && reel.length) { roll(); if (shot) { wallsUp(); return } } const to = ctl.target.clone(), r = cam.position.clone().sub(to), v = V3(0, 0, 0); shot = { plain: true, len: 8, t: 0, at: (k) => [v.copy(r).applyAxisAngle(V3(0, 1, 0), k * 0.2).multiplyScalar(1 - 0.05 * k).add(to).clone(), to] } } }
  const direct = (dt) => {
    shot.t += dt; if (!hand && (shot.t > shot.len || shot.over?.())) { hold(); roll(); lensNow = true; reveal(1300); if (!shot) { film = false; wallsUp(); onMode?.(false); settleOn(); return } }
    const [e, to] = shot.at(Math.min(1, shot.t / shot.len), dt); cam.position.copy(e); cam.lookAt(to); ctl.target.copy(to); cam.fov = (shot.fov || 32) * (W < 600 ? 1.35 : 1)
  }
  const orbit = () => { if (!film) return; const off = () => { film = false; shot = null; cam.fov = W < 600 ? 46 : 32; onMode?.(false) }; if (whole || walkIn(room())) cut(() => { off(); wallsUp(); settleOn() }); else off() }
  ctl.addEventListener('start', () => { ctl.autoRotate = false }); const grabbed = () => { if (film && !earth?.phase) orbit() }; rd.domElement.addEventListener('pointerdown', grabbed, true); rd.domElement.addEventListener('wheel', grabbed, { capture: true, passive: true })

  const level = { to: 0 }
  // whether something r metres across is on screen (0 if not), and how far off it looks, so distant people can be drawn more simply
  const frustum = new THREE.Frustum(), PV = new THREE.Matrix4(), dot = new THREE.Sphere()
  const inView = (x, y, z, r) => {
    dot.center.set(x, y, z)
    dot.radius = r
    if (frustum.intersectsSphere(dot)) return cam.position.distanceTo(dot.center) * Math.tan(cam.fov * Math.PI / 360) / .287
    // Actors outside the main frustum can still appear in a wall mirror.
    if (inView.reflections && cam.position.distanceToSquared(dot.center) < 24 ** 2) return 19
    return 0
  }
  inView.lens = cam.position
  // when frames come slowly the picture is drawn a little less finely, down to one dot per pixel, so it always moves smoothly
  const beat = { ms: 16, n: 0, back: 0 }
  const steady = (gap) => { if (mode !== 'auto' || ratio || gap > 250 || frames < 20) return; beat.ms += (gap - beat.ms) * 0.05; if (++beat.n < 50) return; const r = rd.getPixelRatio(), to = beat.ms > 23 ? Math.max(Math.min(1, best), r * 0.8) : beat.ms < 17.5 && beat.n > 400 && r < best && beat.back < 2 ? (beat.back++, Math.min(best, r * 1.25)) : r; if (Math.abs(to - r) > 0.01) { settled = to >= best - 0.01 ? 9 : to; rd.setPixelRatio(to); grain(); beat.n = 0; beat.ms = 18 } }
  const loop = (now) => {
    frame = requestAnimationFrame(loop); steady(now - last); const dt = Math.max(0, Math.min(0.05, (now - last) / 1000)); last = now; tick(dt, now)  // the first frame can be stamped earlier than the build ended: time must never run backwards
  }
  const tick = (dt, now, render = true) => {
    run += dt
    if (earth?.phase) {
      earth.advance(dt,cam,ctl.target,W,H,film,!!heldFov)
      if (!earth.phase) {
        finishLanding()
      } else {
        if (box.dataset.space !== earth.phase) {
          box.dataset.space = earth.phase
          onEarth?.(earth.phase)
        }
        if (earth.opacity === 1) {
          sky.advance(dt)
          if (render) drawEarth()
          return
        }
      }
    } else if (film && shot) {
      // Preserve the lens and exact viewpoint even if the subject walks
      // away. Everything below, including lighting and life, still ticks.
      if (heldFov) cam.fov=heldFov
      else direct(dt)
    } else {
      ctl.update(dt)
      // From a spot on the street, turning can bring the camera round to where the ground is higher.
      const e = cam.position, low = posed ? ground(e.x, -e.z) + 1.2 : -1e6
      if (e.y < low) { e.y = low; cam.lookAt(ctl.target) }
    }
    const roving = film && shot && !shot.plain ? '1' : ''; if (box.dataset.roving !== roving) { box.dataset.roving = roving; paintZones() }  // names are only in the way once the camera wanders
    // how near and far the camera can see is kept as tight as possible, so surfaces close together never flicker
    { const d = cam.position.distanceTo(ctl.target), up = Math.max(1, cam.position.y - G); cam.near = Math.min(120, Math.max(.09, Math.min(d, up * 1.6) * .035)); cam.far = d + R * 2.4 + 600; cam.updateProjectionMatrix() }
    { const e = cam.position, x = e.x - aim.x, z = e.z - aim.z, L = Math.hypot(x, z) || 1, k = shown || fit || (film && shot && turnNo) ? 0 : 1 - THREE.MathUtils.smoothstep(Math.hypot(L, e.y - aim.y), dist * 1.3, dist * 1.9); sight.look.value.set(x / L, z / L, Math.max(0.05, (e.y - G - 2) / L) * 0.92, k); sight.lookAt.value.set(aim.x, G + 2, aim.z); sight.lookW.value = Math.min(45, wide * 0.8); sight.lookL.value = L }
    ao.configuration.intensity = hand ? (whole ? 3.5 : 4.15) : whole ? 3.14 : 3.67
    if (shade) { OPEN.openLight.value.set(shade.done ? 1 : 0, 0.16, 0.42); OPEN.openRoom.value.set(aim.x, aim.z, wide + 2, shut() ? 0 : wide + 9) }
    focal.open.value += ((shown && !whole && !(film && shot) ? 1 : 0) - focal.open.value) * (lensNow ? 1 : Math.min(1, dt * 5))
    // the open room's walls on the camera's side come down
    if (suit) { const q = room(), w = lipT; if (q && !q.r.out && !whole) { const t = q.r.turn * Math.PI / 180, c = Math.cos(t), n = Math.sin(t), x = cam.position.x - q.aim.x, y = q.aim.z - cam.position.z, u = (x * c + y * n) / (q.r.w / 2), v = (y * c - x * n) / (q.r.d / 2), S = THREE.MathUtils.smoothstep; air.lipA.value.set(q.r.at[0], q.r.at[1], c, n); air.lipB.value.set(q.r.w / 2, q.r.d / 2, G + q.y, q.gap); w.set(S(-v, 0.55, 0.9), S(u, 0.55, 0.9), S(v, 0.55, 0.9), S(-u, 0.55, 0.9)); const ease = lensNow ? 1 : Math.min(1, dt * 7); air.lipS.value.lerp(w, ease); air.lipN.value = q.edges?.length || 0; q.edges?.forEach((e, i) => { const o = (cam.position.x - e.a[0]) * e.n[0] - (cam.position.z + e.a[1]) * e.n[1], K = air.lipK.value[i]; air.lipE.value[i].set(...e.a, ...e.b); K.set(K.x + (S(o / e.h + 1, 0.55, 0.9) - K.x) * ease, e.reach, e.deep) }) } else air.lipB.value.set(0, 0, 0, 0) }
    const near = cam.position.distanceTo(ctl.target); if (suit && suit.step(dt)) rd.shadowMap.needsUpdate = true; bolt = sky.step(dt, cam.position, ctl.target, night.value, !!(fit ? inn : shown && !room().r.out)); hemi.groundColor.copy(whole ? INDOORS : below); const haze = sky.now?.fog ? 1 : sky.now?.rain > 0.5 || sky.now?.snow ? 0.4 : 0; scene.fog.near = haze ? near * (sky.now.fog ? 0.55 : 0.9) : 1e6; scene.fog.far = haze ? near * 1.35 + (sky.now.fog ? 60 : 700) : 2e6; if (fit?.step(dt)) rd.shadowMap.needsUpdate = true; { const t = fit ? near < 190 : !!shown, q = t ? 42 : Math.round(Math.min(280, Math.max(110, dist * 0.62))); cast(q, t ? (fit ? fit.aim : suit.rooms[shown].aim) : aim) }
    if (hand) {
      const dark = night.value
      hemi.intensity = whole ? .27 : hemi.userData.base
      scene.environmentIntensity = whole ? .56 : .34 + .08 * dark
      if (!haze) {
        scene.fog.color.set(dark > .5 ? '#313251' : site === 'dry' ? '#ccc2b8' : '#bccfda')
        scene.fog.near = Math.max(12, near * .68)
        scene.fog.far = near * 1.45 + (dark > .5 ? 1310 : site === 'dry' ? 1660 : 670)
      }
      ao.configuration.aoRadius = Math.min(60, Math.max(fit || suit ? 0.9 : 7, near * 0.028))
      vapour.enabled = false
    } else {
      const dark = night.value
      hemi.intensity = (whole ? .32 : hemi.userData.base) * (1 + bolt)
      scene.environmentIntensity = whole ? .57 : .34 + .08 * dark
      film_.exposure.value = whole ? 1.03 + dark * .09 : .87 + dark * .46
      if (!haze) {
        // Distance haze remains in world units as the camera moves. On a clear day you can see right across the suburb; cloud and dusk thicken the air.
        scene.fog.color.copy(bg).lerp(grey.set('#313a60'), dark*.68)
        const map = THREE.MathUtils.smoothstep(near, 135, 1650)
        const thick = Math.min(1, (sky.now?.cloud || 0) * .7)
        scene.fog.near = Math.max(12, near * (.74 + .23 * map))
        scene.fog.far = near * (1.68 + map * 1.53) + (site === 'dry' ? 2300 - 640 * thick : 1900 - 900 * thick - 320 * dark)
      }
      // Ground-level sky gives way to the map backdrop at altitude.
      skyDome.sky.visible = near < 730 && cam.position.y - G < 485
      if (earth?.phase || near < 470 || mode === 'smooth') vapour.enabled = false
      ao.configuration.aoRadius = whole ? .62 : Math.min(38, Math.max(.85, near * .039))
    }
    for (const k of Z) if (k.rings[0].visible) k.rings.forEach((r, i) => { const f = still ? (i + 1) / 3.2 : (run * 0.32 + i / 3) % 1; r.scale.setScalar(fit ? 5 + f * 17 : k.room && shown ? 3 + f * 13 : 9 + f * 46); r.material.opacity = (1 - f) * (roving ? 0 : fit ? 0.6 : shown ? 0.3 : 0.85) })
    { const z = Z.find((k) => k.z.profile === state.on) || Z[0], q = room(), on = film && shot && turnNo, at = on ? ctl.target : q ? q.aim : fit ? (inn ? fit.near[0] : fit.aim) : z ? z.at : aim; lens.aim(at, on && shot.focus ? shot.focus : q ? Math.max(q.r.w, q.r.d) * 0.62 : fit ? (inn ? 9 : 17) : 20, H * (hand?.ratio || rd.getPixelRatio()), still || lensNow || run < 0.2 ? 1 : Math.min(1, dt * 4)); lensNow = false }
    world.water?.begin()
    inView.reflections = !hand && whole && mode !== 'smooth' && !!room()?.kit.mirrors
    inView.height = Math.max(640, H) * QUALITY[mode].detail
    const t0 = performance.now(); if (near < 1900) { alive.step(dt, still); if (!render) return; cam.updateMatrixWorld(); frustum.setFromProjectionMatrix(PV.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse)); alive.draw(fit ? fit.cut : 99, night.value, inView) }
    if (!render) return; const t1 = performance.now(); if (world.batches) {
      cam.updateMatrixWorld()
      world.batches.update(cam, inView.height, rd.shadowMap.needsUpdate, !hand && !fit && !room())
      if (garden.horizon) garden.horizon.visible = near < 760 && cam.position.y - G < 420
    }
    photo.render(room(), whole, near, level_)
    world.water?.render(ao.beautyRenderTarget.width, ao.beautyRenderTarget.height, hand ? undefined : mode === 'smooth' ? 630 : mode === 'high' ? 1920 : 1080)
    comp.render(dt)
    if (earth?.phase) drawEarth()
    if (++frames === 3) { veil.style.transition = `opacity ${still ? 0 : 500}ms ease-in-out`; veil.style.opacity = 0 } const t2 = performance.now(); place(); cost.life += (t1 - t0 - cost.life) * 0.05; cost.draw += (t2 - t1 - cost.draw) * 0.05; cost.all += (performance.now() - now - cost.all) * 0.05
  }
  // Use the same footprint for cutaways and interior cameras. A roof
  // hidden for the floor plan still keeps the rain off the tables.
  function shelter(q) {
    if (fit && level_ > 0) {
      const u = fit.zone.map(p => p[0]), v = fit.zone.map(p => p[1])
      const a = Math.min(...u), b = Math.max(...u), c = Math.min(...v), d = Math.max(...v)
      const at = fit.spot((a+b)/2, (c+d)/2, 0)
      sky.dry([at.x, at.z, fit.rot, (b-a)/2+.75, (d-c)/2+.75])
    } else if (q && !q.r.out) {
      sky.dry([q.aim.x, q.aim.z, q.r.turn*Math.PI/180, q.r.w/2+.1, q.r.d/2+.3])
    } else sky.dry(null)
  }
  // shows one zone's room, or with none the whole building. Everything jumps to its end state: the crossfade covers it
  const reach = (n, zone) => {
    air.roomPose.value.set(1,0,0,0)
    whole = false; level_ = n; if (fit) { shelter(); inn = n > 0; view = n > 1 && fit.upper || fit.near; Z.forEach((k) => { k.mat.opacity = inn ? 0.12 : 0.38 }); fit.open(n, true); settle(); rd.shadowMap.needsUpdate = true; if (frames) shaded(); return } if (!suit) return
    const q = n ? suit.rooms[zone] : null, o = q?.hole?.userData; side = zone; inn = !!q; shown = q ? zone : null; shelter(q); tight = null; suit.open(shown, true); settle()
    slice.value.set(q ? q.aim.x : 0, q ? G + (q.cut ?? q.y + 2) : 0, q ? q.aim.z : 0, q ? Math.max(70, q.dist * 1.5) : 0); level.to = slice.value.y
    seenIn()
    if (q && !q.r.out) {
      const {at,w,d,turn,H} = q.r
      const angle = THREE.MathUtils.degToRad(turn)
      air.roomBounds.value.set(at[0],-at[1],w/2+.055,d/2+.055)
      air.roomPose.value.set(Math.cos(angle),Math.sin(angle),G+q.y-.03,G+q.y+(H || 3.24)+.12)
    }
    air.pitT.value = q ? q.r.turn * Math.PI / 180 : 0; air.pit.value.set(o ? o.at[0] : 0, o ? -o.at[1] : 0, o ? o.w / 2 : 0, o ? o.d / 2 : 0); air.pitY.value = o ? G - 0.6 : 1e6
    if (o) { const c = Math.cos(air.pitT.value), n = Math.sin(air.pitT.value); alive.hole = (x, y) => { const a = x - o.at[0], b = y - o.at[1]; return Math.abs(a * c + b * n) < o.w / 2 && Math.abs(-a * n + b * c) < o.d / 2 } } else alive.hole = null
    if (town) town.castShadow = !q; rd.shadowMap.needsUpdate = true; paintZones(); if (frames) shaded()
  }
  function leaveEarth() {
    earth?.dispose()
    earth = null
    ctl.enabled = true
    delete box.dataset.space
    destination = null
    measured = 0
  }
  function arrive(n,zone,at) {
    onEarth?.('')
    leaveEarth()
    where = at
    reach(n,zone)
    open()
  }
  // the camera at a chosen spot, looking at the closed building or its street. eye and aim are metres east, north and up from the venue's floor
  function pose({ eye: e, aim: to, fov }) {
    cut(() => {
      onEarth?.('')
      leaveEarth()
      where = 'close'
      reach(0, null)
      shot = null
      if (film) onMode?.(false)
      film = likes = false
      rest()
      cam.position.set(e[0], G + e[2], -e[1])
      ctl.target.set(to[0], G + to[2], -to[1])
      ctl.maxPolarAngle = Math.max(LOWEST, cam.position.clone().sub(ctl.target).angleTo(UP_AXIS))  // it can look up from the footpath, and no lower than it starts
      posed = (shape) => fov * (1 + THREE.MathUtils.clamp((1.17 - shape) * .64, 0, .38))  // a tall, narrow screen sees a little more to either side
      cam.fov = posed(W / H)
      ctl.autoRotate = false
      ctl.update(0)
    })
  }
  function finishLanding() {
    const { n,zone,at } = destination
    if (n || at !== 'close') cut(() => arrive(n,zone,at),720)
    else arrive(n,zone,at)
  }
  async function depart(zone) {
    onEarth?.('loading')
    let planet
    try {
      planet = earthView(rd,m,site,night,mode,() => {
        if (film) { film = false; onMode?.(false) }
      },air)
      earth = planet
      await planet.prepare()
      if (gone || planet !== earth) return
      if (planet.mode !== mode) planet.quality(mode)
      onEarth?.('out')
      cut(() => {
        where = 'close'
        reach(0,zone)
        shot = null
        film = likes
        onMode?.(film)
        ctl.enabled = false
        planet.start(true,frameOf(),W,H)
        if (still) planet.skip()
        box.dataset.space = 'out'
        paintZones()
      },310)
    } catch (err) {
      if (gone || (planet && earth !== planet)) return
      leaveEarth()
      onEarth?.('error')
      console.warn('Could not open Earth',err)
    }
  }
  function go(n,zone,at='close') {
    if (!hand && at === 'earth') {
      if (earth?.phase === 'in') {
        // Reverse a descent requested from the clean camera controls.
        destination = null
        earth.start(true,frameOf(),W,H)
      } else if (!earth) depart(zone)
      return
    }
    if (earth?.phase && !still && at === 'close') {
      destination = { n,zone,at }
      if (earth.phase !== 'in') earth.start(false,frameOf(),W,H)
      return
    }
    cut(() => arrive(n,zone,at))
  }
  if (start) {
    where = start.at === 'earth' ? 'close' : start.at || 'close'
    reach(start.zone ? (fit?.levels.length > 2 ? start.floor || 1 : 1) : 0,start.zone || start.side)
  }
  settle()
  open()
  // Shaders are prepared off to the side before the first frame, so opening a venue doesn't freeze the page. See-through surfaces are drawn in one go rather than back then front, which would prepare them again every frame.
  let gone = false; scene.traverse((o) => [o.material].flat().forEach((q) => { if (q?.transparent) q.forceSinglePass = true })); rd.setRenderTarget(ao.beautyRenderTarget); rd.compile(scene, cam); rd.setRenderTarget(null); const asked = performance.now()
  const begin = () => { if (gone || hand) return; if (performance.now() - asked < 4000 && !rd.info.programs.every((q) => q.isReady())) { setTimeout(begin, 40); return } shaded(); last = performance.now(); frame = requestAnimationFrame(loop) }; begin()
  // Uploaded model bitmaps have been released, so restoring this context
  // in place would leave black textures. The host can rebuild the selected
  // room in a new canvas with smaller render targets.
  const lost = event => {
    event.preventDefault()
    gone = true
    cancelAnimationFrame(frame)
    ro.disconnect()
    onLost()
  }
  if (onLost) rd.domElement.addEventListener('webglcontextlost', lost)
  if (start?.at === 'earth') go(0,start.side,'earth')
  return {
    fit: fit ? { levels: fit.levels, note: fit.note } : suit && { levels: suit.levels, note: suit.note },
    go, pose,
    // later: from the next place on, leaving this one as it is
    film(on, later) { if (still) return; likes = on; if (later || on === film) return; if (earth?.phase) { film=on; onMode?.(on); return } cut(() => { film = on; onMode?.(on); if (on) { plan(); roll(); if (!shot) { film = false; onMode?.(false) } else wallsUp() } else { shot = null; wallsUp(); settleOn() } }, 700) },
    weather(w) { sky.set(w); settle(); want = null; if (kept) light(...kept); if (hour) alive.clock(hour[0], sky.now, hour[1]) },
    // the venue's own day and time, in minutes from Monday; quiet: zones with nothing scheduled
    clock(t, quiet) { hour = [t, quiet]; alive.clock(t, sky.now, quiet) },
    get tally() { return { ...alive.tally, quality: mode, clean, earth: earth && (earth.phase || 'loading'), altitude: earth?.altitude, samples: ao.beautyRenderTarget.samples, sharp: +rd.getPixelRatio().toFixed(2), cost: Object.fromEntries(Object.entries(cost).map(([k, v]) => [k, +v.toFixed(1)])) } },
    light, set(s) { Object.assign(state, s); paintZones() },
    quality(value) {
      const next = qualityName(value)
      if (hand || next === mode) return
      mode = next
      if (earth?.phase) earth.quality(mode)
      configure(rd, scene, ao, world, mode)
      Object.assign(beat, { ms: 16, n: 0, back: 0 })
      size()
      rd.shadowMap.needsUpdate = true
    },
    clean(value) {
      if (hand || clean === value) return
      clean = value
      heldFov = 0
      state.hot = null
      paintZones()
      veil.style.opacity = 0
      measured = 0
    },
    holdCamera(on) {
      heldFov=on && clean && film ? cam.fov : 0
    },
    shade, perf: { rd, comp, scene, ao, lens, vapour, key },  // for measuring
    // ---- for film. Whether everything needed for a true first frame has arrived; one frame, dt seconds on; and a chosen kind of shot: n, zone and at as in go()
    ready: () => (!earth || !!earth.phase) && rd.info.programs.every((q) => q.isReady()) && !alive.folk.waiting,
    frame(dt, offset) {
      if (offset) cam.setViewOffset(W, H, offset[0], offset[1], W, H)
      tick(dt, performance.now())
      if (offset) cam.clearViewOffset()
      return rd.domElement
    },
    settle(secs) { for (let i = 0; i < secs * 20; i++) alive.step(0.05) },
    advance(dt) { tick(dt, 0, false) },
    prepare(zone) { reach(zone ? 1 : 0, zone) },
    take(n, zone, at, kind, secs, camera) {
      where = at; reach(n, zone); film = likes = true; if (camera) reel = []; else plan(); turnNo = 1; const make = reel.make, from = (k) => { let best = null, top = 0.55; for (let i = 0; i < 10; i++) { const q = make?.(k), r = q ? rate(q) : 0; if (r > top) { best = q; top = r } if (top > 0.99) break } return best }; let s = null
      if (camera) {
        const q = room()
        // Tracks are specified in local metres, east/right, north/back, height.
        const atPoint = ([u, v, h]) => {
          if (fit) return fit.spot(u, v, h)
          if (!q) return V3(u, G + h, -v)
          return V3(u, h, -v).applyAxisAngle(UP_AXIS, q.r.turn * Math.PI / 180).add(V3(q.r.at[0], G + q.y, -q.r.at[1]))
        }
        s = shots.track(camera, atPoint, kind, secs)
      } else if (kind === 'down' || kind === 'up') { // between high over the land and a clear view of the building
        const q = from('frame') || from('wide'); if (q) { const [e, to] = q.at(0), d = e.distanceTo(to), a = Math.atan2(e.x - to.x, e.z - to.z), u = Math.asin((e.y - to.y) / d), far = Math.min(R * 2.1, d * 11), v = V3(0, 0, 0), ease = (k) => k * k * k * (k * (6 * k - 15) + 10); s = { focus: d, at: (k) => { const g = kind === 'down' ? 1 - (1 - k) ** 2.6 * (1 - 0.15 * k) : ease(k) ** 1.15, h = kind === 'down' ? 1 - g : g, D = d * (far / d) ** h, U = u + (1.12 - u) * Math.min(1, h * 1.25), A = a + (kind === 'down' ? -0.9 : 0.7) * h; return [v.set(to.x + D * Math.cos(U) * Math.sin(A), to.y + D * Math.sin(U), to.z + D * Math.cos(U) * Math.cos(A)).clone(), to] } } }
      } else s = make ? from(kind) : reel[kind === 'low' ? 1 : kind === 'high' ? 2 : 0]?.()
      if (!s) return null
      if (s.who) s.who.until = Math.max(s.who.until || 0, secs + 4)
      if (camera?.service) alive.groups.find(g => g.id === zone)?.direct(camera.service, secs)
      for (const group of alive.groups) shots.sightline(group, s, zone, !!camera, cam.aspect)
      shot = { ...s, t: 0, len: secs }
      wallsUp()
      photo?.reset()
      lensNow = true
      veil.style.opacity = 0
      return kind
    },
    get shot() { return shot && { t: +shot.t.toFixed(1), len: shot.len, no: turnNo } }, next(i) { if (earth?.phase) { earth.skip(); return } if (i != null) turnNo = i; if (shot) shot.t = shot.len }, cam, ctl,
    end() {
      rd.domElement.removeEventListener('webglcontextlost', lost)
      if (!gone) try { hold() } catch { /* the picture's gone */ }
      gone = true
      leaveEarth()
      cancelAnimationFrame(frame)
      ro.disconnect()
      vapour.end()
      ctl.dispose()
      bin.forEach(o => o.dispose())
      glint.end()
      shade?.end()
      film_.dispose()
      antialias.dispose()
      lens.dispose()
      ao.dispose?.()
      comp.dispose()
      rd.dispose()
      if (!rd.getContext().isContextLost()) rd.forceContextLoss()
      rd.domElement.remove()
    }
  }
}
