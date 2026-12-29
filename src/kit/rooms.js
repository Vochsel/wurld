// Furnished rooms for each kind of zone, in metres. u runs across the room, v from the front (minus) to the back (plus), y up from the floor.
// What's in them comes from photos of the real venues; the models are in props.js, and what people can do with things is marked with k.use and k.stand.
import { cycleGear, trainer } from './life/exercise.js'
import { of, PICS } from './surface.js'

const TAU = 6.283, PI = Math.PI, turn = (u, v, r, a, b) => { const c = Math.cos(r), s = Math.sin(r); return [u + a * c - b * s, v + a * s + b * c] }, range = (n) => Array.from({ length: Math.max(0, n) }, (_, i) => i)
const BOTTLES = [['wine_bottle'], ['spirit', '#b8792c'], ['tall_bottle', '#d8dde0'], ['squat', '#9a4a1e'], ['spirit', '#e6e2d2'], ['wine_bottle'], ['tall_bottle', '#4c8a6a'], ['spirit', '#5b8fb0'], ['squat', '#d8a23e']], STEEL = '#c4c8c9|steel', DARK = '#232326', CREAM = '#f2ede2'

// ---- seating
const sofa = (k, u, v, r, L, col, { y = 0, base = col, scatter = ['#d8a23e', '#e9e0cf'], tufted, legs = '#3a2a20' } = {}) => {
  const p = (a, b) => turn(u, v, r, a, b), n = Math.max(1, Math.round(L / 0.8)), w = (L - 0.36) / n; for (let i = 0; i < n; i++) k.seat(...p(-L / 2 + 0.18 + (i + 0.5) * w, -0.05), y, r, 0.46, 'sit', 0.37, 0.24)
  k.prop('block', u, v, y + 0.1, r, { s: [L, 0.2, 0.84], a: base }); for (const s of [-1, 1]) { k.prop('block', ...p(s * (L / 2 - 0.09), 0), y + 0.12, r, { s: [0.18, 0.5, 0.84], a: col }); for (const t of [-1, 1]) k.prop('leg', ...p(s * (L / 2 - 0.12), t * 0.33), y, 0, { s: [1, 0.12, 1], a: legs }) }
  for (let i = 0; i < n; i++) { const x = -L / 2 + 0.18 + (i + 0.5) * w; k.prop('pad', ...p(x, -0.06), y + 0.28, r, { s: [w * 1.01, 0.18, 0.7], a: col }); if (tufted) k.prop('tuft', ...p(x, 0.3), y + 0.4, r, { s: [w / 0.6, 0.75, 1.1], a: col, tilt: -0.12 }); else k.prop('pad', ...p(x, 0.29), y + 0.4, r, { s: [w, 0.44, 0.22], a: col, tilt: -0.16 }) }
  if (scatter) for (const [s, c] of [[-1, scatter[0]], [1, scatter[1]]]) k.prop('scatter', ...p(s * (L / 2 - 0.34), 0.14), y + 0.44, r - s * 0.35, { a: c, tilt: -0.35, s: 0.9 }); k.body(u, v, r, L, 0.85, y, y + 0.82)
}
const arm = (k, u, v, r, col, kind = k.arms || 'arm_tub', y = 0) => { k.seat(u, v, y, r, 0.44, 'sit', 0.33, 0.16); k.prop(kind, u, v, y, r, { a: col, b: k.legs }) }
const round = (k, u, v, R, h, col, { base = h > 0.6 ? k.base || 'pedestal' : 'tulip', leg, y = 0, bare } = {}) => { k.prop('round', u, v, y + h - 0.035, 0, { s: [R, 0.035, R], a: of(col, 'wood') }); k.prop(base === 'legs' ? 'pedestal' : base, u, v, y, 0, { s: [Math.max(0.6, R * 2), h - 0.035, Math.max(0.6, R * 2)], a: leg || (base === 'tulip' ? '#b98f4a' : DARK) }); k.body(u, v, 0, R * 1.7, R * 1.7, y, y + h); k.tops.push({ u, v, y: y + h, r: 0, w: R * 2, d: R * 2, R, bare }) }
const ringOf = (k, u, v, R, n, f, a0 = 0) => { for (let i = 0; i < n; i++) { const a = a0 + (i / n) * TAU; f(u + Math.cos(a) * R, v + Math.sin(a) * R, a - PI / 2) } }
const cafe = (k, u, v, R, n, wood, seat, a0 = 0.4) => { round(k, u, v, R, 0.74, wood); ringOf(k, u, v, R + 0.24, n, (a, b, r) => k.chair(a, b, 0.03, r, seat), a0) }
// a long upholstered bench, its back on the plus side if s is 1. style: channels, buttons, a chesterfield's deep diamonds, or plain cushions
const bank = (k, u0, u1, v, col, s = 1, style = k.banks || 'channel', y = 0) => {
  const L = u1 - u0, r = s > 0 ? 0 : PI, n = Math.max(1, Math.floor(L / 0.95)); col = of(col, 'leather'); for (let i = 0; i < n; i++) { const u = u0 + ((i + 0.5) * L) / n; k.seat(u, v - s * 0.04, y, r, 0.45, 'sit', 0.24, 0.08); k.prop('pad', u, v - s * 0.02, y + 0.29, r, { s: [(L / n) * 1.01, 0.17, 0.52], a: col }) }
  k.rect(u0 + 0.02, v - 0.2, u1 - 0.02, v + 0.2, y, 0.1, '#2b2320|wood'); k.rect(u0, v - 0.24, u1, v + 0.24, y + 0.1, 0.24, col); const b = v + s * 0.25
  if (style === 'channel') { const m = Math.round(L / 0.17); for (let i = 0; i < m; i++) k.prop('pad', u0 + ((i + 0.5) * L) / m, b, y + 0.4, r, { s: [(L / m) * 1.05, 0.6, 0.15], a: col }) } else if (style === 'chester') { const m = Math.max(1, Math.round(L / 1.15)); for (let i = 0; i < m; i++) k.prop('chester', u0 + ((i + 0.5) * L) / m, v + s * 0.27, y + 0.43, r, { s: [L / m, 1.16, 1.15], a: col }) } else { const m = Math.max(1, Math.round(L / (style === 'button' ? 0.6 : 0.8))); for (let i = 0; i < m; i++) k.prop(style === 'button' ? 'tuft' : 'pad', u0 + ((i + 0.5) * L) / m, b, y + 0.4, r, { s: style === 'button' ? [L / m / 0.6, 1.05, 1] : [L / m, 0.56, 0.17], a: col }) }
  k.rect(u0, s > 0 ? v + 0.27 : v - 0.33, u1, s > 0 ? v + 0.33 : v - 0.27, y, 1.02, '#4a3426|wood')
}
const rug = (k, u, v, w, d, col, edge) => { k.rect(u - w / 2, v - d / 2, u + w / 2, v + d / 2, 0.03, 0.012, of(edge, 'carpet')); k.rect(u - w / 2 + 0.14, v - d / 2 + 0.14, u + w / 2 - 0.14, v + d / 2 - 0.14, 0.042, 0.006, of(col, 'carpet')) }
const pot = (k, u, v, r, kind = 'bird', col = '#d9d3c6') => { k.prop('planter', u, v, 0, 0, { s: [0.95, 1, 0.95], a: col }); k.plant(kind, u, v, 0.38, r) }
const curtains = (k, w, d, col, S) => { const a = w / 2, b = d / 2; if (S[0] === 'g' || S[0] === 'glazed') for (const u of [-a + 0.4, a - 0.4]) k.prop('curtain', u, -b + 0.24, 0.05, 0, { s: [0.62, 2.72, 0.16], a: col }) }

// ---- shelves and counters
const row = (k, u0, u1, v, y, gap = 0.115, seed = 0, every = 9, r = 0) => { for (let i = 0, n = Math.floor(Math.abs(u1 - u0) / gap); i < n; i++) if ((i * 7 + seed * 3) % every) { const [m, c] = BOTTLES[(((i / 3) | 0) * 5 + seed) % BOTTLES.length]; k.prop(m, u0 + (i + 0.5) * gap, v, y, i, { a: c, solid: false }) } }
const shelf = (k, u0, u1, v, y, col, n = 3, gap = 0.44) => { for (let j = 0; j < n; j++) { k.rect(u0, v - 0.13, u1, v + 0.13, y + j * gap, 0.03, col); k.rect(u0 + 0.02, v - 0.128, u1 - 0.02, v - 0.118, y + j * gap - 0.012, 0.01, '#ffd9a0', { bag: k.glow }); row(k, u0, u1, v, y + 0.03 + j * gap, 0.115, j) } }
// a bar along u; guests on the minus side
const bar = (k, u0, u1, v, { face, top, seat, back, rib = 0.14, stools = true, lights, pendant = 2, lamp = 'dome', stool, gantry = '#1f1f21|steel', brick, way }) => {
  const L = u1 - u0, at = (x) => u0 + L * x, big = L > 5; face = of(face, 'wood'); top = of(top, 'marble'); back = of(back, 'wood')
  if (big) { k.stand(at(0.22), v + 1.16, 0.03, 0, { use: 'pull', item: 'beer' }); k.stand(at(0.78), v + 1.16, 0.03, 0, { use: 'shake', item: 'shaker' }) } k.stand(at(0.5), v + 1.22, 0.03, PI, { use: 'coffee' })
  k.rect(u0 + 0.04, v + 0.06, u1 - 0.04, v + 0.56, 0, 0.1, '#1c1a19'); k.rect(u0, v, u1, v + 0.6, 0.1, 0.95, face, brick ? {} : { rib }); k.rect(u0 - 0.08, v - 0.16, u1 + 0.08, v + 0.66, 1.05, 0.045, top); k.top((u0 + u1) / 2, v + 0.1, 1.095, 0, L, 0.5); k.tops.at(-1).bare = true
  k.pole(u0 + 0.05, v - 0.13, 0.2, u1 - 0.05, v - 0.13, 0.2, 0.018, '#c79a4a|brass'); for (const i of range(Math.round(L / 1.4) + 1)) k.pole(u0 + 0.1 + (i * (L - 0.2)) / Math.round(L / 1.4), v - 0.13, 0.2, u0 + 0.1 + (i * (L - 0.2)) / Math.round(L / 1.4), v + 0.02, 0.2, 0.012, '#c79a4a|brass')
  // the back bar: fridges below, a lit gantry of bottles above
  k.rect(u0, v + 1.75, u1, v + 2.4, 0, 0.9, back); k.rect(u0 - 0.02, v + 1.7, u1 + 0.02, v + 2.42, 0.9, 0.04, top); for (const i of range(Math.floor(L / 0.7))) if (i % 3 < 2) { const x = u0 + 0.35 + i * 0.7; k.rect(x - 0.29, v + 1.735, x + 0.29, v + 1.75, 0.1, 0.72, '#17181a'); k.rect(x - 0.25, v + 1.728, x + 0.25, v + 1.736, 0.14, 0.64, '#ffe2b0', { bag: k.glow }); for (const y of [0.15, 0.47]) for (const q of range(5)) k.prop(q % 2 ? 'wine_bottle' : 'tall_bottle', x - 0.2 + q * 0.1, v + 1.7, y, 0, { a: ['#d8a23e', '#4c8a6a'][i % 2], solid: false, s: 0.85 }) }
  k.rect(u0 + 0.05, v + 2.42, u1 - 0.05, v + 2.45, 0.94, 1.75, '#8d9698|steel'); shelf(k, u0 + 0.1, u1 - 0.1, v + 2.26, 1.2, back); for (const i of range(Math.round(L / 1.6) + 1)) k.box(u0 + 0.08 + (i * (L - 0.16)) / Math.round(L / 1.6), v + 2.26, 0.94, 0.035, 0.26, 1.75, gantry)
  // on the counter and behind it
  k.prop('espresso', at(0.5), v + 2.06, 0.94, 0, { a: '#a8322b', solid: false }); k.prop('grinder', at(0.5) + 0.55, v + 2.02, 0.94, 0, { solid: false }); if (big) { k.prop('taps', at(0.22), v + 0.4, 1.095, 0, { solid: false }); k.prop('shaker', at(0.78) + 0.24, v + 0.5, 1.095, 0); k.prop('bucket', at(0.92), v + 0.28, 1.095, 0); k.prop('till', at(0.36), v + 0.5, 1.095, PI); k.use('order', at(0.36), v - 0.62, 0.03, PI); k.prop('glasses', at(0.66), v + 0.5, 1.095, 0); k.prop('tumblers', at(0.12), v + 0.5, 1.095, 0) }
  k.prop('glasses', at(0.5) - 0.75, v + 2, 0.94, 0); k.prop('tumblers', at(0.5) - 1.2, v + 2, 0.94, 0); k.prop('bowl', at(0.6), v + 0.46, 1.095, 0); k.prop('fruit', at(0.6), v + 0.46, 1.11, 0); k.prop('posy', at(0.05), v + 0.35, 1.095, 0, { s: 1.4 })
  if (stools) { const n = Math.floor(L / 0.75); for (let i = 0; i < n; i++) if (!(big && Math.abs(u0 + ((i + 0.5) * L) / n - at(0.36)) < 0.4) && !(way != null && Math.abs(u0 + ((i + 0.5) * L) / n - way) < 0.7)) k.stool(u0 + ((i + 0.5) * L) / n, v - 0.44, 0.03, seat, 0.66, PI, stool) }
  for (let i = 0, n = Math.max(2, Math.round(L / 1.8)); i < n; i++) k.hang(lamp, u0 + ((i + 0.5) * L) / n, v + 0.2, pendant, lamp === 'dome' ? 0.17 : lamp === 'globe' ? 0.11 : lamp === 'drop' ? 0.14 : 0.13, lights, 2.8 - pendant)
}
// A shallow cocktail bar needs a single work aisle and a clear route to
// the door. Keep the footprint of the front counter and backbar distinct.
function smallBar(k, a, b, o) {
  const end = a-.52, v = b-2.04, lip = v-.063
  const oak = of(o.wood,'wood'), brass = '#ba904e|brass'
  k.rect(-end+.03,v+.05,end-.03,v+.46,.03,.11,'#322522|wood')
  k.rect(-end,v,end,v+.5,.14,.88,of(o.face,'wood'),{ rib:.086 })
  k.rect(-end-.04,lip,end+.04,v+.56,1.02,.057,of(o.top,'marble'))
  k.pole(-end,lip,.24,end,lip,.24,.017,brass)
  for (const x of [-end,0,end]) k.pole(x,lip,.24,x,v+.03,.24,.012,brass)
  k.rect(-a+.23,b-.51,a-.23,b-.1,0,.9,oak)
  k.rect(-a+.21,b-.546,a-.21,b-.094,.9,.041,of(o.top,'marble'))
  shelf(k,-end,end,b-.26,1.22,oak,3,.424)
  k.stand(-end*.42,v+1.06,.03,0,{ use:'shake', item:'shaker' })
  k.stand(end*.53,v+1.06,.03,Math.PI,{ use:'coffee' })
  k.prop('espresso',end*.53,b-.316,.941,0,{a:'#284b49',s:.83,solid:false})
  k.prop('glasses',-end*.44,b-.32,.941,0)
  k.prop('posy',-end+.14,v+.2,1.077,0)
  k.prop('till',end-.26,v+.25,1.077,Math.PI,{solid:false})
  k.prop('tumblers',end*.25,v+.26,1.077,0)
  const entry = o.door ?? 0, places = Math.floor((2*end-.2)/.77)
  for (const i of range(places)) {
    const x = -end+.1+(2*end-.2)*(i+.5)/places
    if (Math.abs(x-entry) > .73) k.stool(x,v-.415,.03,o.seat,.68,Math.PI,'stool_back')
  }
  for (const x of [-end*.74,0,end*.74]) k.hang('globe',x,v+.23,1.94,.135,brass,.84)
}

function timepiece(k, x, v, h, angle) {
  k.prop('dial',x,v,h,angle,{ solid:false })
  k.hands = [720,60].map((period,i) => {
    const off = i ? .124 : .099
    const p = k.prop('hand',x+Math.sin(angle)*off,v-Math.cos(angle)*off,h,angle,
      { s:i ? [.88,1,1] : [1.25,.692,1], solid:false })
    return { p,period }
  })
}

// a line of steel benches with a stove, along the back at v
const range_ = (k, u0, u1, v) => { const L = u1 - u0; k.rect(u0, v - 0.65, u1, v, 0.1, 0.8, STEEL); k.rect(u0 + 0.05, v - 0.55, u1 - 0.05, v, 0, 0.1, '#1c1a19'); k.rect(u0 - 0.02, v - 0.68, u1 + 0.02, v, 0.9, 0.035, STEEL); for (const i of range(Math.floor(L / 0.9))) { const x = u0 + 0.45 + i * 0.9; k.rect(x - 0.38, v - 0.665, x + 0.38, v - 0.65, 0.2, 0.55, i % 2 ? '#1d1e20|glaze' : STEEL); k.pole(x - 0.3, v - 0.7, 0.7, x + 0.3, v - 0.7, 0.7, 0.01, STEEL); if (i % 2) { k.rect(x - 0.3, v - 0.672, x + 0.3, v - 0.664, 0.28, 0.3, '#f0a050', { bag: k.glow }); k.rect(x - 0.36, v - 0.6, x + 0.36, v - 0.08, 0.935, 0.02, '#1b1b1d|steel'); k.prop('pan', x - 0.16, v - 0.42, 0.955, 0.3); k.prop('pot', x + 0.18, v - 0.25, 0.955, 0.4) } else k.prop(i % 4 ? 'plates' : 'bowl', x, v - 0.3, 0.935, 0) } k.rect(u0, v - 0.02, u1, v, 0.94, 0.62, '#eceae3|tile'); k.rect(u0 + 0.1, v - 0.36, u1 - 0.1, v - 0.02, 1.72, 0.03, STEEL); for (const i of range(Math.floor((L - 0.4) / 0.4))) k.prop(['pot', 'plates', 'bowl'][i % 3], u0 + 0.4 + i * 0.4, v - 0.2, 1.75, i, { s: 0.8 }) }
const PLATED = ['steak', 'salad', 'fish', 'pasta', 'roast', 'pizza']
const dish = (k, u, v, y, i) => { k.prop('plate', u, v, y, 0, { solid: false }); k.prop(PLATED[i % 6], u, v, y + 0.011, i, { solid: false }) }
const fire = (k, u, v, r) => { const p = (a, b) => turn(u, v, r, a, b), M = '#efe9dc|marble'; for (const s of [-1, 1]) { k.box(...p(s * 0.68, 0), 0.03, 0.26, 0.32, 1.05, M, { r }); k.prop('candle', ...p(s * 0.55, -0.02), 1.21, 0); k.prop('candle', ...p(s * 0.42, 0.03), 1.21, 0, { s: [1, 1.7, 1] }) } k.box(...p(0, 0), 1.08, 1.9, 0.42, 0.08, M, { r }); k.box(...p(0, 0), 0.86, 1.1, 0.3, 0.22, M, { r }); k.box(...p(0, 0.08), 0.03, 1.1, 0.126, 0.83, '#141212|brick', { r }); k.box(...p(0, -0.02), 0.06, 0.7, 0.1, 0.26, '#f08a35', { r, bag: k.glow }); for (const i of range(4)) k.pole(...p(-0.3, -0.07 + i * 0.04), 0.09 + (i % 2) * 0.06, ...p(0.3, -0.05 + i * 0.03), 0.1 + (i % 2) * 0.06, 0.035, '#4a3020|wood'); k.box(...p(0, -0.4), 0.03, 1.9, 0.5, 0.03, M, { r }) }

// shell: which sides are solid, glass or open: front, right, back, left. glazed: the front is the building's own outer wall, drawn with its real windows in venue.js. shut: sides with solid building behind them, never glass
function shell(k, w, d, { floor, plank = 0.18, walls, sides = 'gwww', frame = '#3d3a36', H = 3, tone, glazed, shut, clad, cladCol, beams, leaf, door, dado, ceiling }) {
  k.clad = clad; const a = w / 2, b = d / 2, C = [[-a, -b, a, -b], [a, -b, a, b], [a, b, -a, b], [-a, b, -a, -b]]; k.rect(-a, -b, a, b, -0.02, 0.05, of(floor, plank ? (plank < 0.45 ? 'wood' : 'slab') : 'concrete'), { deck: plank && plank < 0.45 ? plank : undefined })
  const S = C.map((c, i) => (glazed && !i ? 'glazed' : sides[i] === 'g' && shut?.[i] ? 'w' : sides[i])); k.panes = S.map((s) => +(s === 'g')); k.closed = S.slice(1).every((s) => s === 'w')  // closed: nothing next door can be seen from inside
  C.forEach((c, i) => { const L = i % 2 ? d : w, s = S[i], at = (x, off) => (i % 2 ? [c[0] + (i === 1 ? -off : off), x] : [x, c[1] + (i ? -off : off)]), R = [PI, -PI / 2, 0, PI / 2][i]; if (s === 'glazed') { if (leaf) { const [x0, x1, h] = leaf; if (x1 - x0 > 1.5) for (const e of [0, 1]) k.door(e ? x1 - 0.06 : x0 + 0.06, -b - 0.14, 0.03, e ? PI : 0, (x1 - x0) / 2 - 0.08, h - 0.1, { kind: 'door_glass', a: frame, way: e ? 1 : -1 }); else k.door(x0 + 0.09, -b - 0.14, 0.03, 0, x1 - x0 - 0.18, h - 0.1, { kind: 'door_glass', a: frame, way: -1 }) } return } if (s === 'o') return
    if (s === 'g') k.wall(...c, 0.03, H, frame, { t: 0.1, holes: Array.from({ length: Math.max(1, Math.round(L / 3)) }, (_, j, n = Math.max(1, Math.round(L / 3))) => [(j * L) / n + 0.05, ((j + 1) * L) / n - 0.05, 0.05, H - 0.2, frame]) }); else if (s === 'd') { k.wall(...c, 0.03, H, walls, { holes: [[L / 2 - 1, L / 2 + 1, 0, 2.3, frame, true]] }); const [p, q] = [at(-0.9, 0), at(0.9, 0)], r = i % 2 ? PI / 2 : 0; k.door(...p, 0.03, r, 0.89, 2.18, { way: -1 }); k.door(...q, 0.03, r + PI, 0.89, 2.18, { way: 1 }) } else k.wall(...c, 0.03, H, i === 2 && tone ? tone : walls, { inset: i % 2 ? .078 : 0 })
    for (const e of s === 'd' ? [-1, 1] : [0]) { const l = e ? L / 2 - 1.1 : L, m = e ? e * (L / 2 + 1.1) / 2 : 0; k.box(i % 2 ? c[0] : m, i % 2 ? m : c[1], 0.285, i % 2 ? (s === 'g' ? 0.2 : 0.14) : l, i % 2 ? l-.2 : s === 'g' ? 0.2 : 0.14, 0.015, s === 'g' ? frame : '#4b4438', { bare: true })  // the top of the wall when it's cut right down
      if (s !== 'g') { const g = l - 0.2, box = (y, h, t, col, o) => k.box(...at(m, 0.08 + t / 2), y, i % 2 ? t : g, i % 2 ? g : t, h, col, o); box(0.03, 0.11, 0.018, '#f1ece0'); const kind = clad?.[i]
        if (kind === 'batten') { box(0.14, H - 0.2, 0.014, of(cladCol, 'wood')); for (const j of range(Math.floor(g / 0.16))) k.box(...at(m - g / 2 + 0.08 + j * 0.16, 0.108), 0.14, i % 2 ? 0.028 : 0.05, i % 2 ? 0.05 : 0.028, H - 0.2, of(cladCol, 'wood')) }
        else if (kind === 'panel') { box(0.14, 0.96, 0.014, of(cladCol, 'wood')); box(1.1, 0.045, 0.04, of(cladCol, 'wood')); for (const j of range(Math.floor(g / 0.75))) k.box(...at(m - g / 2 + 0.375 + j * 0.75, 0.1), 0.26, i % 2 ? 0.016 : 0.56, i % 2 ? 0.56 : 0.016, 0.72, of(cladCol, 'wood')) }
        else if (kind) box(0.14, H - 0.2, 0.02, of(cladCol, kind)) } } })
  if (ceiling) return S
  // the ceiling: lights on a track and vents, seen from inside
  for (const v of [-d * 0.24, d * 0.24]) { k.rect(-a + 0.8, v - 0.02, a - 0.8, v + 0.02, H - 0.16, 0.03, '#1f2022|steel'); for (const i of range(Math.floor((w - 2) / 1.7))) k.prop('spot', -a + 1.4 + i * 1.7, v, H - 0.25, (i % 4) * 1.57, { solid: false }) }
  if (beams) for (const i of range(Math.floor(w / 1.1))) k.box(-a + 0.55 + i * 1.1, 0, H - 0.14, 0.12, d - 0.3, 0.13, of(beams, 'wood')); else for (const u of [-w * 0.3, w * 0.3]) k.prop('vent', u, 0, H - 0.03, 0, { solid: false }); return S
}
// pictures along a side: 0 front, 1 right, 2 back, 3 left. at: how far along; low enough to be seen when the walls are cut
const hangArt = (k, w, d, side, at, list, { h = 0.62, y = 0.95, wide = 1, frame, big } = {}) => { const off = k.clad?.[side] ? 0.148 : 0.1, a = w / 2 - off, b = d / 2 - off, r = [PI, -PI / 2, 0, PI / 2][side]; list.forEach((n, i) => { const x = at + (i - (list.length - 1) / 2) * (h * wide + 0.22), p = side % 2 ? [side === 1 ? a : -a, x] : [x, side ? b : -b]; k.art(PICS[n] ?? 0, ...p, big ? 1.15 : y, h * wide, h, r, { frame, view: i === ((list.length - 1) >> 1) }) }) }
const solidSide = (S, i) => S[i] === 'w'

// Treatment rooms share the same bay width as their sliding partitions.
// Keep the side used for getting on the bed clear of furniture.
function treatment(k, u, v, b, width, o, i) {
  const timber = of(o.wood,'wood'), left = u-width/2, right = u+width/2
  const dry = width < 4, stone = dry ? '#c9ad8d|sandstone' : '#e3d7bd|terrazzo'
  const trim = dry ? '#895c3c|brass' : '#b28850|brass'
  const bed = k.seat(u,v+.1,.03,0,.68,'lie')
  bed.station = k.seats.length
  k.stand(u+.667,v+.455,.03,-PI/2,{ use:'massage',station:bed.station })
  k.prop('massage',u,v+.1,.03,0,{ a:o.accent,b:o.wood })
  rug(k,u,v+.1,Math.min(2.21,width-.88),2.76,dry ? '#c1a580' : '#d8ceba',dry ? '#96744e' : '#ab987b')

  // A recessed ledge, fluted timber and a continuous wash of light.
  const x = right-.148, length = b-.66
  k.box(x,v,.032,.088,length,1.07,timber,{ rib:.056 })
  k.box(x-.058,v,1.026,.038,length,.039,'#ffdb9a',{bag:k.glow})
  k.box(x-.041,v,1.072,.182,length,.056,stone)
  k.box(x-.073,v,.052,.047,length,.074,timber)
  for (const sign of [-1,1]) {
    const end = u + sign*(width*.5-.527)
    k.box(end,b-.174,.039,.716,.073,2.64,timber,{rib:.058})
    k.box(end+sign*.36,b-.22,.04,.021,.032,2.63,trim)
    k.box(end-sign*.351,b-.217,.041,.012,.023,2.626,'#ffddab',{bag:k.glow})
  }
  const niche = right-.678
  k.box(niche,b-.491,.055,.75,.515,.738,timber,{rib:.12})
  k.box(niche,b-.49,.792,.8,.559,.044,stone)
  k.prop('stones',niche-.219,b-.522,.836,0)
  k.prop('bowl',niche+.046,b-.601,.836,.15)
  k.prop('candle',niche+.213,b-.421,.836,0)
  k.prop('candle',niche+.229,b-.54,.836,0,{s:.73})
  k.prop('product',niche-.043,b-.383,.836,0,{a:'#73452b'})
  k.prop('product',niche-.13,b-.371,.836,0,{a:'#b29064',s:.84})
  const bench = left+.596
  k.box(bench,b-.495,.03,.717,.48,.464,timber)
  k.box(bench,b-.495,.494,.753,.51,.055,stone)
  k.prop('towels',bench-.111,b-.543,.549,0,{s:.9})
  k.prop('orchid',bench+.201,b-.439,.549,.39)
  k.box(bench,b-.363,1.55,.743,.29,.042,timber)
  k.box(bench,b-.387,1.543,.69,.018,.008,'#ffe2a2',{bag:k.glow})
  for (let j=0;j<3;j++)
    k.prop('folded',bench-.124,b-.366,1.592+.05*j,(i-j)*.031,{a:j===1 ? o.accent : '#f2ede2',s:[1,1,.93]})
  k.prop('tub_jar',bench+.207,b-.4,1.592,0,{a:stone})
  const leaves = i%2 ? 'bird' : 'fern'
  pot(k,left+.552,b-1.365,dry ? .413 : .46,leaves,dry ? '#ad7554' : '#ddd6bd')
  if (b>6) pot(k,right-.645,1.201,.39,'bird','#b89275')
  const art = ['palm','dunes','bloom','sea','contour'][i%5]
  hangArt(k,width,b*2,2,u,[art],{h:.863,y:1.013,wide:1.19,frame:trim})
  k.hang(dry ? 'wicker' : 'globe',u-.798,v+.771,1.86,dry ? .219 : .133,trim,.98)
  if (!dry) k.hang('globe',u-1.073,v+.611,2.104,.089,trim,.74)
}

function salonDisplay(k,a,b,o) {
  const shelf = of(o.shelf,'wood')
  const trim = o.lights || '#25262a|steel'
  if (o.wordmark) {
    k.box(-.3,-b+.893,.354,1.438,.017,.308,'#f1ede5|marble')
    k.sign(o.wordmark,-.3,-b+.878,.425,1.193,.171,1,{ink:'#1f2225',font:'700 90px Arial, sans-serif'})
    k.box(-.3,-b+.894,.057,1.994,.018,.056,trim)
  }
  const seed = o.seed || 11
  const rows = [.45,.82,1.19,1.72,2.1]
  for (const [j,y] of rows.entries()) {
    k.rect(-a*.75,b-.32,a*.75,b-.09,y,.03,shelf)
    if (j>0) k.box(0,b-.305,y-.01,a*1.48,.016,.009,'#ffdfac',{bag:k.glow})
    if (o.hang && !j) { const was = k.sliced; k.sliced = true; for (const s of [-1,0,1]) k.pole(s*a*.74,b-.31,.03,s*a*.74,b-.31,2.7,.016,trim); k.sliced = was }
    const count = Math.floor((a*1.44)/.103)
    for(let i=0;i<count;i++) {
      const family = Math.floor((i+(seed%3)+j)/5)
      const variety = (family*13+j*19+seed)%11
      const u = (i-(count-1)/2)*.103
      const roll = Math.sin((i+j*33+seed)*2.475)
      if (roll > .946 || (i+2*j)%13===0) continue
      const col = ['#f2efe6','#292725',o.accent,'#aa8569','#c9c4bf','#b8b7a0'][variety%6]
      const jar = variety===2 || variety===7 || variety===8
      const height = jar ? 1.02 : .83+variety*.032
      k.prop(jar ? 'tub_jar':'product',u,b-.208+.024*roll,y+.03,.235*roll,{a:col,s:[.952,height,.952]})
    }
  }
  k.use('pick',a*.62,b-.92,.03,PI,{item:'product'})
  if (o.hang) for (const s of [-1,1]) {
    k.pole(s*a*.45,-b+1,2.6,s*a*.45,b-1,2.6,.02,trim)
    for (let i=0; i<Math.floor((b*2-2)/1.05); i++) {
      const fullness = .62+.535*(.5+.5*Math.sin((i+seed)*3.523+s))
      k.prop('trail',s*a*.45,-b+1.5+i*1.05,2.6,PI/2+.086*s,{s:[.953,fullness,1],solid:false})
    }
  }
  const pendant = o.lamp || (o.hang ? 'cone':'globe')
  const radius = {globe:.122,cone:.15,dome:.211,drop:.133}[pendant] || .13
  const count = Math.max(2,Math.floor(b*2/2.2))
  for (let i=0;i<count;i++) {
    const height = 2.08+(i%2)*.085
    k.hang(pendant,0,-b+1.51+(b*2-3)*i/(count-1),height,radius,trim,2.94-height)
  }
}

export const ROOM = {
  // Zeta Bar, from its photos: a fireplace with candles, black leather chesterfields on patterned rugs, dark timber
  bar(k, w, d, o) {
    k.lay = 'bar'; const S = shell(k, w, d, { ...o, sides: o.sides || 'dwww' }), a = w / 2, b = d / 2
    if (d < 5.2 && w > 3.6) return smallBar(k,a,b,o)
    bar(k, -a * .72, a * .72, b - 2.6, o)
    for (let i=0, n=Math.floor(w/2.9); i<n; i++) {
      const u = -a + (i+.5)*w/n
      for (let v=-b+1.5, j=0; v<b-4.1; v+=2.7, j++) {
        if (!j && o.door != null && Math.abs(u-o.door)<1.5) continue
        // A sofa back can trap the next row of bar stools against the
        // counter. Turn a pair of armchairs across the aisle instead.
        if (v > b-5.6) {
          const z = Math.min(v,b-4.6)
          round(k,u,z,.35,.5,o.top)
          for (const side of [-1,1]) arm(k,u+side*.91,z,-side*PI/2,o.seat)
        } else if ((i+j)%2) {
          rug(k,u,v,2.7,2.4,o.rug,o.rugEdge)
          sofa(k,u,v+.92,0,1.75,o.sofa || '#1f1e20|leather',{ tufted:true, scatter:['#8c6a3a','#5a2f2a'] })
          round(k,u,v,.4,.42,o.top)
          arm(k,u-.45,v-.95,PI-.2,o.seat)
          arm(k,u+.5,v-.95,PI+.2,o.seat)
        } else {
          round(k,u,v,.4,.5,o.top)
          for (const s of [0,2.1,4.2]) arm(k,u+Math.cos(s+j)*.98,v+Math.sin(s+j)*.98,s+j-PI/2,o.seat)
        }
      }
    }
    if (o.dial && solidSide(S,3)) {
      timepiece(k,-a+.128,-.4,1.793,PI/2)
      for (const side of [-1,1]) {
        k.prop('sconce',-a+.128,-.4+side*1.42,1.688,PI/2,{ a:'#ba8d49', s:1.45 })
        for (const m of [.86,.926]) k.box(-a+.13,-.4+side*m,.14,.022,.021,(o.H || 3)-.21,'#ae7d45|brass')
      }
    } else if (solidSide(S, 3)) { fire(k, -a + 0.3, -0.4, PI / 2); hangArt(k, w, d, 3, -0.4, ['flow'], { h: 0.8, wide: 1.4, y: 1.35, frame: '#b98f4a|brass' }) } if (solidSide(S, 1)) hangArt(k, w, d, 1, -0.6, ['shapes', 'contour', 'face'], { h: 0.52 })
    pot(k, -a + 0.6, b - 0.7, 0.8); pot(k, a - 0.6, b - 0.7, 0.8)
  },
  // Marble Bar, from its photos: carved arches on coloured marble columns with gilt capitals, globe lamps in clusters, chesterfields, teal tub chairs, gilt-framed paintings
  marble(k, w, d, o) {
    k.lay = 'bar'; k.legs = '#3a2018'; shell(k, w, d, { ...o, sides: 'wwww', beams: '#c29a4c|brass', clad: [, 'panel', 'panel', 'panel'], cladCol: '#5b2f1f' }); const a = w / 2, b = d / 2; for (let i = 0; i < 22; i++) for (let j = 0; j < 12; j++) if ((i + j) % 2) k.rect(-a + (i * w) / 22, -b + (j * d) / 12, -a + ((i + 1) * w) / 22, -b + ((j + 1) * d) / 12, 0.03, 0.006, '#7a3f2c|marble')
    bar(k, -a + 3, a - 3, b - 2.6, { ...o, lamp: 'globe', stool: 'stool_back', gantry: '#c79a4a|brass' })
    for (const v of [-b + 0.45, b - 3.9]) for (let i = 0; i <= 5; i++) { const u = -a + 0.8 + (i * (w - 1.6)) / 5; if (v > 0 && i % 5) continue; k.box(u, v, 0, 0.66, 0.66, 0.5, '#2f1d16|marble'); k.prop('column', u, v, 0.5, 0, { s: [0.95, 2.05, 0.95], a: i % 2 ? '#5f7f5c|marble' : '#8f4636|marble' }); k.body(u, v, 0, 0.5, 0.5, 0.5, 2.5); k.box(u, v, 2.55, 0.66, 0.66, 0.14, '#c79a4a|brass'); if (v < 0 && i < 5) { const x = u + (w - 1.6) / 10, R = (w - 1.6) / 10 - 0.1; for (const j of range(9)) { const t0 = (j / 9) * PI, t1 = ((j + 1) / 9) * PI; k.pole(x - R * Math.cos(t0), v, 2.68 + 0.26 * Math.sin(t0), x - R * Math.cos(t1), v, 2.68 + 0.26 * Math.sin(t1), 0.05, '#d2a650|brass') } hangArt(k, w, d, 0, x, [['bloom', 'desert', 'flow', 'citrus', 'sea'][i]], { h: 0.72, wide: 0.8, y: 0.86, frame: '#c79a4a|brass' }); k.prop('cluster', u, v + 0.34, 1.42, PI, { solid: false }) } }
    for (let i = 0; i < 5; i++) { const u = -a + 2.6 + i * ((w - 5.2) / 4); round(k, u, -b + 2.25, 0.42, 0.62, i % 2 ? '#1c1b1c|marble' : '#efeae0|marble', { base: 'tulip' }); if (i % 2) for (const s of [0, 1.57, 3.14, 4.71]) arm(k, u + Math.cos(s) * 0.92, -b + 2.25 + Math.sin(s) * 0.92, s - PI / 2, '#1f5a5c|velvet'); else { sofa(k, u, -b + 3.12, 0, 1.75, '#5a2a1c|leather', { tufted: true, scatter: null }); arm(k, u - 0.5, -b + 1.38, PI - 0.2, o.seat); arm(k, u + 0.5, -b + 1.38, PI + 0.2, o.seat) } }
    for (let i = 0; i < 6; i++) { const u = -a + 2 + i * ((w - 4) / 5); round(k, u, 1.05, 0.32, 1.05, '#efeae0|marble', { leg: '#c79a4a|brass' }); for (const s of [-1, 1]) k.stool(u + s * 0.55, 1.05, 0.03, '#7a2f2a', 0.66, -s * PI / 2, 'stool_back') }
  },
  // Hotel lobbies: a fluted desk with flowers and screens, a feature wall behind, sofas in groups round low tables, lamps, columns where the photos have them
  lobby(k, w, d, o) {
    k.lay = 'quiet'; k.arms = o.arms || 'arm_tub'; k.legs = o.legs; const S = shell(k, w, d, { ...o, sides: o.sides || 'gwww' }), a = w / 2, b = d / 2, D = Math.min(3, Math.floor(w / 4.4)), face = of(o.desk, 'wood'), top = of(o.top, 'marble')
    for (let i = 0; i < D; i++) { const u = (i - (D - 1) / 2) * 2.9; k.stand(u - 0.2, b - 1.425, 0.03, 0, { use: 'till' }); k.rect(u - 1.1, b - 2.55, u + 1.1, b - 1.95, 0, 0.1, '#211d1a'); k.rect(u - 1.15, b - 2.6, u + 1.15, b - 1.9, 0.1, 0.93, face); for (const j of range(23)) k.cyl(u - 1.1 + j * 0.1, b - 2.6, 0.1, 0.038, 0.93, face, { n: 10 }); k.rect(u - 1.22, b - 2.7, u + 1.22, b - 1.86, 1.03, 0.045, top); k.prop('monitor', u - 0.2, b - 2.12, 1.075, PI, { solid: false, s: 0.85 }); k.prop(i % 2 ? 'orchid' : 'posy', u + 0.8, b - 2.25, 1.075, 0, { s: i % 2 ? 1 : 1.9, a: ['#f4f0e6', '#d9596b', '#f0c25b'][i], solid: false }); k.prop('book', u + 0.35, b - 2.45, 1.075, 0.2, { a: '#2c3a4a' }); k.rect(u - 1.1, b - 2.72, u + 1.1, b - 2.705, 0.98, 0.02, '#ffd9a0', { bag: k.glow }); k.use('order', u + 0.15, b - 3.25, 0.03, PI) }
    for (let i = 0, n = Math.floor(w / 0.32); i < n; i++) k.box(-a + 0.2 + (i * (w - 0.4)) / (n - 1), b - 0.2, 0.05, 0.13, 0.1, 2.85, of(o.feature, 'wood')); k.rect(-a + 0.1, b - 0.12, a - 0.1, b - 0.1, 0.05, 2.85, of(o.feature, 'wood')); k.rect(-1.3, b - 0.31, 1.3, b - 0.26, 1.62 + 0.05, 0.03, '#ffd9a0', { bag: k.glow }); k.art(PICS[o.mural || 'flow'], 0, b - 0.3, 1.72, 2.6, 1.1, 0, { view: false, frame: '#b98f4a|brass' })
    const G = Math.max(1, Math.floor(w / 7)); for (let i = 0; i < G; i++) { const u = -a + ((i + 0.5) * w) / G, v = -b * 0.25; rug(k, u, v, 5, 3.8, o.rug, o.rugEdge); sofa(k, u, v + 1.35, 0, 2.6, o.sofa, { scatter: o.scatter }); round(k, u - 0.35, v, 0.55, 0.38, o.top, { base: 'tulip' }); round(k, u + 0.62, v + 0.2, 0.34, 0.46, o.wood, { base: 'tulip', bare: true }); arm(k, u - 1.1, v - 1.3, PI - 0.25, o.seat); arm(k, u + 1.1, v - 1.3, PI + 0.25, o.seat2 || o.seat); k.prop('floor_lamp', u + 1.85, v + 1.5, 0.03, 0); round(k, u - 1.75, v + 1.35, 0.24, 0.52, o.wood, { base: 'tulip', bare: true }); k.prop('table_lamp', u - 1.75, v + 1.35, 0.52, 0, { a: o.lampCol, solid: false }); if (i === 0) k.prop('bag', u - 1.65, v - 1.2, 0.03, 0.4, { a: '#4a3426' }); k.hang(o.hang || 'hoop', u, v, o.pendant ?? 2.1, o.radius ?? (o.hang === 'chandelier' || o.hang === 'fan' ? 1 : 0.55), undefined, 2.9 - (o.pendant ?? 2.1)) }
    if (o.columns) for (const i of range(G + 1)) { if (o.timberPosts && (!i || i === G)) continue; const u = -a + 0.7 + (i * (w - 1.4)) / G; k.box(u, -b * 0.25 + 3, 0.03, 0.72, 0.72, 2.95, of(o.columns, 'slab')); k.box(u, -b * 0.25 + 3, 0.03, 0.82, 0.82, 0.16, of(o.columns, 'marble')) }
    if (o.sculpture) { k.cyl(a - 1.9, -b * 0.25, 0.03, 0.75, 0.3, '#2b2a2c|marble'); k.prop('sculpture', a - 1.9, -b * 0.25, 0.33, 0, { s: [1.3, 2.5, 1.3] }); k.use('look', a - 3.4, -b * 0.25 + 0.6, 0.03, PI / 2 + 0.3) } else { round(k, 0, b - 4.5 > v0(b) ? b - 4.5 : b - 4, 0.5, 0.74, o.wood, { base: 'tulip', bare: true }); k.prop('arrangement', 0, b - 4.5 > v0(b) ? b - 4.5 : b - 4, 0.74, 0, { s: 0.62, a: o.flowers, solid: false }) }
    if (solidSide(S, 1)) hangArt(k, w, d, 1, -b * 0.3, ['shapes', 'contour'], { h: 0.66 }); if (solidSide(S, 3)) hangArt(k, w, d, 3, -b * 0.3, ['sea', 'dunes', 'palm'], { h: 0.6 }); curtains(k, w, d, '#e9e0cd', S)
    pot(k, -a + 0.7, -b + 0.8, 1.1, o.palm); pot(k, a - 0.7, -b + 0.8, 1.1, o.palm)
  },
  restaurant(k, w, d, o) {
    k.lay = o.lay || 'dine'; k.chairs = o.chairs || 'chair_mid'; k.napkin = o.napkin; k.legs = o.legs; k.base = o.base; k.banks = o.banks
    const S = shell(k, w, d, { ...o, sides: o.sides || 'gwww' }), a = w / 2, b = d / 2, lamp = o.lamp || 'dome', wood = of(o.wood, 'wood')
    // open kitchen or bar along the back
    if (o.kitchen !== false) {
      const u1 = a * 0.55; k.stand(-u1 * 0.6, b - 1.45, 0.03, PI, { use: 'cook', item: 'pan' }); k.stand(0, b - 1.85, 0.03, 0, { use: 'plate', item: 'knife' }); k.stand(u1 * 0.6, b - 1.45, 0.03, PI, { use: 'cook', item: 'pan' }); k.stand(-u1 - 0.7, b - 3.2, 0.03, 0.4)
      k.rect(-u1 + 0.04, b - 2.95, u1 - 0.04, b - 2.4, 0, 0.1, '#1c1a19'); k.rect(-u1, b - 3, u1, b - 2.35, 0.1, 0.98, of(o.face, 'tile')); k.rect(-u1 - 0.08, b - 3.1, u1 + 0.08, b - 2.3, 1.08, 0.045, of(o.top, 'marble')); range_(k, -u1, u1, b - 0.12); k.rect(-u1, b - 0.75, u1, b - 0.2, 2.35, 0.5, STEEL)
      k.rect(-u1, b - 2.72, u1, b - 2.44, 1.7, 0.03, STEEL); for (const s of range(Math.floor(u1))) { const x = -u1 + 1 + s * 2; for (const y of [-1, 1]) k.pole(x + y * 0.85, b - 2.58, 1.125, x + y * 0.85, b - 2.58, 1.7, 0.012, STEEL); k.prop('plates', x, b - 2.58, 1.73, 0); k.prop('plates', x + 0.35, b - 2.58, 1.73, 0); k.prop('bowl', x - 0.4, b - 2.58, 1.73, 0) }
      for (const i of range(Math.floor(u1 * 2 / 0.55))) { const x = -u1 + 0.35 + i * 0.55; if (Math.abs(x) < 0.4) continue; if (i % 3 === 0) k.prop('plates', x, b - 2.55, 1.125, 0); else if (i % 3 === 1) dish(k, x, b - 2.85, 1.125, i) } k.box(0, b - 2.5, 1.125, 0.5, 0.32, 0.03, '#b98a55|wood'); k.prop('loaf', 0.06, b - 2.5, 1.155, 0.3); k.prop('basket', u1 - 0.25, b - 2.62, 1.125, 0)
      for (let i = 0, n = Math.round(u1 * 1.1); i < n; i++) k.hang(lamp === 'drum' ? 'cone' : lamp, -u1 + ((i + 0.5) * 2 * u1) / n, b - 2.95, 1.95, 0.13, o.lights, 0.8); if (o.mural) k.art(PICS[o.mural], 0, b - 2.4, 2.22, 4.4, 0.7, 0, { view: false, frame: '#1f1f21|steel' })
      if (o.cellar) { const x0 = u1 + 0.6, x1 = a - 0.3, n = Math.floor((x1 - x0 - 0.2) / 0.115); k.rect(x0, b - 0.62, x1, b - 0.3, 0.03, 2.5, '#17140f|wood'); k.rect(x0 + 0.06, b - 0.635, x1 - 0.06, b - 0.625, 0.12, 2.3, o.wineGlow || '#ffd9a0', { bag: k.glow }); for (const j of range(12)) { k.rect(x0, b - 0.88, x1, b - 0.64, 0.1 + j * 0.19, 0.012, '#2a2320|wood'); for (const i of range(n)) if ((i * 5 + j * 7) % 11) k.prop('wine_bottle', x0 + 0.15 + i * 0.115, b - 0.66, 0.15 + j * 0.19, 0, { tilt: PI / 2, solid: false }) } for (const i of range(Math.round((x1 - x0) / 0.9) + 1)) k.box(x0 + (i * (x1 - x0)) / Math.round((x1 - x0) / 0.9), b - 0.78, 0.03, 0.05, 0.34, 2.5, '#1f1f21|steel'); k.rect(x0, b - 0.96, x1, b - 0.94, 0.05, 2.45, '#bfd8d0', { bag: k.glass }); k.use('look', (x0 + x1) / 2, b - 1.75, 0.03, PI) }
    } else bar(k, -a * 0.6, a * 0.6, b - 2.6, { ...o, lamp })
    const table = (u, v, i) => { round(k, u, v, 0.5, 0.74, wood); if (o.linen && i % 2) { k.prop('drape', u, v, 0.3, 0, { s: [0.56, 0.45, 0.56], a: '#fbf8f0' }); k.tops.at(-1).y = 0.754 } ringOf(k, u, v, 0.74, 4, (p, q, r) => k.chair(p, q, 0.03, r, i % 3 ? o.seat : o.seat2 || o.seat), 0.4) }
    for (const [p, q] of o.door == null ? [[-a + 0.6, a - 0.6]] : [[-a + 0.6, o.door - 0.85], [o.door + 0.85, a - 0.6]]) if (q - p > 0.9) bank(k, p, q, -b + 0.55, o.bench, -1); for (let i = 0, n = Math.floor((w - 1.2) / 1.7); i < n; i++) { const u = -a + 0.6 + ((i + 0.5) * (w - 1.2)) / n; if (o.door != null && Math.abs(u - o.door) < 1.2) continue; k.table(u, -b + 1.25, 0.03, 0.75, 0.75, { col: wood }); k.chair(u, -b + 1.85, 0.03, 0, o.seat); if (i % 2) k.hang(lamp, u, -b + 1.25, 1.95, lamp === 'drum' ? 0.3 : 0.16, o.lights, 0.8) }
    for (let v = -b + 3.5, j = 0; v < b - 4; v += 2.3, j++) for (let i = 0, n = Math.floor(w / (o.tableSpacing?.[j % 2] || (j % 2 ? 3.4 : 2.7))); i < n; i++) { const u = -a + ((i + 0.5) * w) / n; if (j % 2) { k.table(u, v, 0.03, 1.9, 0.85, { side: 2, ends: 1, col: wood, chairs: o.seat }); k.hang(lamp, u, v, 1.95, lamp === 'drum' ? 0.38 : 0.2, o.lights, 0.8) } else table(u, v, i) }
    if (o.chandelier) k.hang('chandelier', 0, -b * 0.15, 2, 1.1, undefined, 0.2)
    // a waiter's sideboard, and somewhere to be met
    if (o.door != null) { const u = o.door + (o.door > 0 ? -1.25 : 1.25), v = -b + 1.85; k.box(u, v + 0.5, 0.03, 0.5, 0.36, 1.05, wood); k.prop('menu', u, v + 0.47, 1.09, 0.1); k.prop('posy', u + 0.16, v + 0.55, 1.08, 0); k.stand(u, v + 1.05, 0.03, 0) }
    if (solidSide(S, 1)) hangArt(k, w, d, 1, -b * 0.25, o.art || ['citrus', 'shapes', 'palm'], { h: 0.6 }); if (solidSide(S, 3)) { hangArt(k, w, d, 3, -b * 0.35, o.art2 || ['contour', 'flow', 'bloom'], { h: 0.6 }); const v = b - 2.3; k.box(-a + 0.34, v, 0.03, 0.42, 1.5, 0.9, wood); k.prop('glasses', -a + 0.34, v - 0.5, 0.93, PI / 2); k.prop('water', -a + 0.34, v - 0.15, 0.93, 0); k.prop('water', -a + 0.36, v - 0.02, 0.93, 0); k.prop('plates', -a + 0.34, v + 0.25, 0.93, 0); k.prop('basket', -a + 0.34, v + 0.55, 0.93, 0, { s: 0.9 }) }
    curtains(k, w, d, '#e6dcc8', S); pot(k, -a + 0.7, b - 0.9, 1, o.palm); if (!o.cellar) pot(k, a - 0.7, b - 0.9, 1, o.palm)
  },
  // Albert Park Hotel, from Six Degrees' photos: a long bar under a black steel gantry, a glazed court with a tree, green leather booths, blue carpet, bentwood chairs, white drop pendants
  pub(k, w, d, o) {
    k.lay = 'pub'; k.chairs = 'chair_bent'; const a = w / 2, b = d / 2; k.rect(-a, -b, a, b, -0.02, 0.05, of(o.floor, 'wood'), { deck: 0.16 }); for (let i = 0; i < 6 && !o.glazed; i++) { const s = i % 2 ? '#b8482f' : '#4f7a5c'; k.wall(-a + (i * w) / 6, -b, -a + ((i + 1) * w) / 6, -b, 0.03, 3.4, '#f1efe8', { t: 0.2, holes: i === 3 ? [[0.8, 2.4, 0, 2.6, s, true]] : [[0.7, 1.4, 0.9, 2.5, '#5a4030|wood'], [1.9, 2.6, 0.9, 2.5, '#5a4030|wood']] }) }
    if (!o.glazed) { const x = -a + w / 2; k.door(x + 0.89, -b, 0.03, 0, 0.71, 2.48, { kind: 'door_glass', a: '#b8482f', way: -1 }); k.door(x + 2.31, -b, 0.03, PI, 0.71, 2.48, { kind: 'door_glass', a: '#b8482f' }) }
    k.wall(a, -b, a, b, 0.03, 3.4, '#efece3'); k.wall(a, b, -a, b, 0.03, 3.4, '#a9593c|brick'); k.wall(-a, b, -a, -b, 0.03, 3.4, '#efece3')
    if (!o.glazed) for (const e of [-1, 1]) k.rect(e < 0 ? -a : 1.7, -b - 0.09, e < 0 ? 0.6 : a, -b + 0.09, 0.285, 0.015, '#4b4438'); k.rect(a - 0.07, -b, a + 0.07, b, 0.285, 0.015, '#4b4438'); k.rect(-a - 0.07, -b, -a + 0.07, b, 0.285, 0.015, '#4b4438')
    k.rect(-a + 0.12, -b + 0.35, -2.75, 1.55, 0.03, 0.008, '#2f4a68|carpet')
    // court
    k.rect(-2.6, -1.5, 2.6, 1.9, 0.03, 0.02, '#a9614a|brick'); for (const [u0, v0, u1, v1] of [[-2.6, -1.5, 2.6, -1.5], [2.6, -1.5, 2.6, 1.9], [2.6, 1.9, -2.6, 1.9], [-2.6, 1.9, -2.6, -1.5]]) k.wall(u0, v0, u1, v1, 0.03, 2.9, '#7a4a2b|wood', { t: 0.09, holes: [[0.1, Math.hypot(u1 - u0, v1 - v0) - 0.1, 0.4, 2.7, '#7a4a2b|wood']] }); k.cyl(0, 0.2, 0, 0.75, 0.5, '#a9614a|brick'); k.plant('broad', 0, 0.2, 0.4, 1.35); bank(k, -2.3, 2.3, 1.5, '#8a5a38|leather'); for (const u of [-1.7, 1.7]) round(k, u, 0.8, 0.35, 0.7, '#d9d3c4|slab')
    bar(k, -a + 0.9, a * 0.42, b - 2.55, { ...o, rib: 0.12, top: '#8c3b2d|tile', lamp: 'drop', stool: 'stool_ring' }); for (let i = 0; i < 4; i++) { const u = a - 0.4, v = -b + 1.5 + i * 2.05; k.rect(u - 2.2, v - 0.95, u, v - 0.85, 0, 1.25, '#5b3420|wood'); bank(k, u - 2.1, u - 0.1, v - 0.52, '#2f5a44', -1, 'button'); k.table(u - 1.05, v + 0.2, 0, 1.9, 0.52, { col: '#a8693f', base: 'pedestal' }); k.hang('drop', u - 1.05, v + 0.2, 1.75, 0.13, undefined, 1.1) }
    hangArt(k, w, d, 1, -b + 3, ['poster'], { h: 0.6, y: 1.35 }); hangArt(k, w, d, 3, -b + 2.6, ['surf', 'face', 'shapes'], { h: 0.56 }); hangArt(k, w, d, 3, 1.4, ['field', 'contour'], { h: 0.56 })
    for (const [u, v] of [[-a + 1.4, -b + 1.5], [-a + 1.4, -b + 4], [-a + 1.4, 0.8], [-3.9, -b + 1.6], [-1.3, -b + 1.6], [1.4, -b + 1.6], [-4.4, -b + 4.2], [3.9, 0.9]]) cafe(k, u, v, 0.45, 4, '#a8693f', '#6b3f26', 0.78); for (const u of [-6, -2, 2, 5.5]) k.hang('drop', u, -b + 2.2, 2.1, 0.22, undefined, 0.8)
  },
  lounge(k, w, d, o) {
    k.lay = o.buffet ? 'cafe' : 'bar'; k.chairs = o.chairs || 'chair_shell'; k.arms = o.arms || 'arm_tub'; k.legs = o.legs; const S = shell(k, w, d, { ...o, sides: o.sides || 'gwww' }), a = w / 2, b = d / 2
    if (o.buffet) {
      const x = a * 0.35, top = of(o.top, 'marble'); k.rect(-x + 0.05, 0.66, x - 0.05, 1.64, 0, 0.1, '#1c1a19'); k.rect(-x, 0.6, x, 1.7, 0.1, 0.85, of(o.face, 'marble')); k.rect(-x - 0.08, 0.5, x + 0.08, 1.8, 0.95, 0.045, top); const T = 0.995; k.prop('chafer', -x + 0.45, 1.15, T, 0, { a: '#e2b04a' }); k.prop('chafer', -x + 1.15, 1.15, T, 0, { a: '#b5552f' }); k.prop('basket', -x + 1.8, 0.95, T, 0); k.prop('cake_stand', x - 0.5, 1.2, T, 0); k.prop('cake', x - 0.5, 1.2, T + 0.14, 0.4, { s: 0.9 }); k.prop('plates', x - 0.12, 0.8, T, 0); k.prop('plates', x - 0.12, 1.45, T, 0)
      for (const [i, m] of ['croissant', 'muffin', 'doughnut', 'fruit'].entries()) { const u = -x + 2.35 + i * 0.42; if (u > x - 0.8) break; k.box(u, 1.2, T, 0.38, 0.5, 0.025, '#b98a55|wood'); for (const j of range(6)) k.prop(m, u - 0.1 + (j % 2) * 0.19, 1.04 + ((j / 2) | 0) * 0.16, T + 0.025, j) } k.prop('orchid', 0, 1.45, T, 0)
      for (const u of [-x + 0.6, 0, x - 0.7]) k.use('buffet', u, 0.02, 0.03, PI, { item: 'plate' }); k.stand(0.3, 2.22, 0.03, 0, { use: 'plate', item: 'tongs' }); for (let i = 0; i < 4; i++) k.hang('cone', -x * 0.8 + i * x * 0.53, 1.15, 2, 0.12, o.lights, 0.8)
      k.box(a - 0.5, -0.5, 0.03, 0.6, 1.6, 0.9, of(o.face, 'wood')); k.prop('espresso', a - 0.52, -0.6, 0.93, PI / 2, { a: '#2a2b2d', solid: false }); k.prop('cup_stack', a - 0.45, 0.05, 0.93, 0); k.prop('cup_stack', a - 0.45, 0.16, 0.93, 0); k.use('coffee', a - 1.2, -0.6, 0.03, PI / 2)
    }
    if (o.books) { for (let i = 0, n = Math.floor(w / 1.25); i < n; i++) { const u = -a + 0.1 + ((i + 0.5) * (w - 0.2)) / n; k.box(u, b - 0.24, 0.03, 1.2, 0.26, 2.5, '#2b1d15|wood'); for (const s of [-1, 1]) k.box(u + s * 0.59, b - 0.42, 0.03, 0.05, 0.36, 2.5, of(o.wood, 'wood')); for (let j = 0; j < 6; j++) { k.box(u, b - 0.45, 0.12 + j * 0.46, 1.14, 0.28, 0.03, of(o.wood, 'wood')); if (j === 5) continue; if ((i + j) % 4 === 1) { k.prop('posy', u - 0.2, b - 0.46, 0.15 + j * 0.46, 0, { s: 1.2 }); k.prop('books', u + 0.2, b - 0.46, 0.15 + j * 0.46, 0, { a: '#a5563f', b: '#c9a35e' }) } else for (let q = 0; q < 14; q++) if ((q * 3 + j + i) % 8) k.box(u - 0.5 + q * 0.076, b - 0.46, 0.15 + j * 0.46, 0.05 + ((q + i) % 3) * 0.009, 0.19, 0.25 + ((q * 5 + j) % 4) * 0.03, ['#8a3b2a|cloth', '#2f5262|cloth', '#cdb682|cloth', '#4d5f3a|cloth', '#6a2f40|cloth', '#ddd6c4|cloth', '#23303a|cloth'][(q * 5 + j + i) % 7]) } } for (const u of [-w * 0.2, w * 0.2]) k.use('pick', u, b - 1.02, 0.03, PI, { item: 'book' }) }
    const g = o.books ? b - 2.05 : b - 0.45; if (o.books) for (const s of [-1, 1]) bank(k, s > 0 ? 1.4 : -a + 0.6, s > 0 ? a - 0.6 : -1.4, g, o.bench, 1); else bank(k, -a + 0.4, a - 0.4, g, o.bench); for (let i = 0, n = Math.floor(w / 2.1); i < n; i++) { const u = -a + ((i + 0.5) * w) / n, v = g - 0.75; if (o.books && Math.abs(u) < 1.8) continue; round(k, u, v, 0.36, 0.7, o.top); k.chair(u - 0.36, v - 0.58, 0.03, PI + 0.35, o.seat2 || o.seat); k.chair(u + 0.36, v - 0.58, 0.03, PI - 0.35, o.seat2 || o.seat) }
    for (let i = 0, n = Math.max(2, Math.floor(w / 4)); i < n; i++) { const u = -a + ((i + 0.5) * w) / n, v = -b + 1.9; rug(k, u, v, 3.2, 2.7, o.rug, o.rugEdge); round(k, u, v, 0.48, 0.42, o.top, { base: 'tulip' }); if (i % 2) for (const s of [0.5, 2.6, 4.7]) arm(k, u + Math.cos(s) * 1.08, v + Math.sin(s) * 1.08, s - PI / 2, o.arm2 || o.seat2 || o.seat); else { sofa(k, u, v + 1.02, 0, 1.8, o.sofa || o.seat, { scatter: o.scatter }); arm(k, u - 0.55, v - 1, PI - 0.25, o.seat); arm(k, u + 0.55, v - 1, PI + 0.25, o.seat) } k.prop('floor_lamp', u + 1.42, v + 1.15, 0.03, 0) }
    if (solidSide(S, 1)) hangArt(k, w, d, 1, -b * 0.5, ['contour', 'sea', 'shapes'], { h: 0.6 }); if (solidSide(S, 3)) hangArt(k, w, d, 3, -b * 0.4, ['dunes', 'flow'], { h: 0.66 }); curtains(k, w, d, '#ddd3bd', S)
    pot(k, -a + 0.6, -b + 0.7, 0.9); pot(k, a - 0.6, -b + 0.7, 0.9)
  },
  gym(k, w, d, o) {
    k.lay = 'none'; const S = shell(k, w, d, { ...o, plank: o.plank || 0, sides: o.sides || 'gwww' }), a = w / 2, b = d / 2, R = '#1f2123|leather'; k.rect(-a + 0.2, 0.4, a - 0.2, b - 0.2, 0.03, 0.015, '#2c2f32|concrete')
    for (let i=0, n=Math.floor((w-1)/1.25); i<n; i++) {
      const u = -a+.5+(i+.5)*(w-1)/n, v = -b+1.6
      if (o.door != null && Math.abs(u-o.door)<1.05) continue
      if (i%3 < 2) {
        const seat = k.seat(u,v+.15,.03,0,.167,'run')
        // Include the belt on the approach and retreat, as well as at speed.
        k.floors.push([[[u-.38,v-.86],[u+.38,v-.86],[u+.38,v+.89],[u-.38,v+.89]],.197])
        trainer(k,seat,k.prop('treadmill',u,v,.03,0))
      } else {
        const seat = k.seat(u,v+.32,.03,0,.92,'bike')
        cycleGear(k,seat)
        trainer(k,seat,k.prop('bike',u,v,.03,0))
      }
    }
    // dumbbells on a rack in front of the mirror, with room to use them
    const m0 = -a + 0.5, m1 = -0.1; k.mirror((-a + .7) / 2, b - .115, .35, a + .1, 1.9, 0, .03, '#dfe6e8|steel'); for (const j of [0, 1, 2]) { k.box((m0 + m1) / 2, b - 0.62 + j * 0.13, 0.22 + j * 0.3, m1 - m0, 0.34, 0.035, '#3a3d40|steel'); for (const i of range(Math.floor((m1 - m0) / 0.17))) k.prop('dumbbell', m0 + 0.1 + i * 0.17, b - 0.62 + j * 0.13, 0.3 + j * 0.3, 0, { s: 0.75 + i * 0.012 + (2 - j) * 0.12 }) } for (const u of [m0 + 0.05, m1 - 0.05]) k.box(u, b - 0.45, 0.03, 0.06, 0.5, 0.86, '#26282b|steel')
    for (const x of [0.25, 0.55, 0.85]) k.use('curl', m0 + (m1 - m0) * x, b - 1.65, 0.045, PI, { item: 'dumbbell' }); k.stand(0.4, 1.9, 0.045, -PI / 2)
    for (let i = 0; i < 2; i++) { const u = 1.4 + i * (a - 2.4), v = b - 1.6; k.use('press', u, v - 1.05, 0.045, PI, {}); for (const s of [-1, 1]) for (const t of [-0.6, 0.6]) k.box(u + s * 0.62, v + t, 0.03, 0.07, 0.07, 2.3, '#1f2224|steel'); for (const t of [-0.6, 0.6]) k.box(u, v + t, 2.25, 1.32, 0.07, 0.07, '#1f2224|steel'); k.prop('barbell', u, v - 0.68, 1.12, 0, { a: o.accent, solid: false }); k.prop('bench', u, v + 0.05, 0.03, 0, { s: [1, 1, 0.95] }); for (const j of [0, 1]) k.prop('weight', u + 0.72, v + 0.35 - j * 0.6, 0.35, 0, { tilt: PI / 2, roll: 0, a: j ? o.accent : undefined }) }
    for (let i = 0; i < 3; i++) { k.box(-a + 1.5 + i * 1.5, 1.4, 0.045, 0.65, 1.8, 0.012, of([o.accent, '#8aa79a', '#d8c9a8'][i], 'cloth')); k.use('stretch', -a + 1.5 + i * 1.5, 1.5, 0.057, 0, {}) } for (let i = 0; i < 2; i++) k.prop('swiss', 0.0 + i * 0.85, 1.1, 0.045, 0, { a: i ? '#8aa79a' : o.accent }); for (const i of range(4)) k.prop('kettlebell', 1.9 + i * 0.32, 0.75, 0.045, 0.4 * i, { a: ['#c0392f', '#d8a23a', '#2f6f9a', '#2b2c2e'][i], s: 0.85 + i * 0.07 }); k.use('swing', 2.5, 1.45, 0.045, PI * 0.5, { item: 'kettlebell' })
    if (solidSide(S, 3)) { k.box(-a + 0.35, -0.35, 0.03, 0.45, 1.2, 0.95, of('#d9c7a8', 'wood')); for (const j of [0, 1]) k.prop('towels', -a + 0.35, -0.6 + j * 0.45, 0.98, PI / 2); k.prop('water', -a + 0.35, 0.12, 0.98, 0); k.art(PICS.menu, -a + 0.1, 0.9, 1.0, 0.55, 0.55, PI / 2, { view: false }) } if (solidSide(S, 1)) hangArt(k, w, d, 1, -b * 0.35, ['field', 'surf'], { h: 0.62 })
  },
  spa(k, w, d, o) {
    k.lay = 'quiet'; k.arms = 'arm_open'; const wood = of(o.wood, 'wood'), S = shell(k, w, d, { ...o, sides: o.sides || 'dwww', clad: [, , , 'brick'], cladCol: '#b9ad97|brick' }), a = w / 2, b = d / 2, n = Math.max(2, Math.floor(w / 3.6)), R = w / n
    for (let i = 0; i < n; i++) {
      const u = -a + (i + 0.5) * R; if (i) k.wall(u - R / 2, 0.3, u - R / 2, b, 0.03, 2.8, o.walls, { t: 0.1 }); k.wall(u - R / 2, 0.3, u + R / 2, 0.3, 0.03, 2.8, wood, { t: 0.09, rib: 0.12, holes: [[R / 2 - 0.5, R / 2 + 0.5, 0, 2.1, wood, true]] }); k.door(u - 0.41, 0.3, 0.03, 0, 0.82, 2, { a: o.wood, way: -1 })
      const v = 0.3 + (b - 0.3) / 2
      treatment(k,u,v,b,R,o,i)
    }
    // reception, with a lit wall of products beside it
    const c = -a * 0.12; k.stand(c, -b + 3.2, 0.03, 0, { use: 'till' }); k.rect(-a * 0.3, -b + 2.2, a * 0.05, -b + 2.8, 0, 1.05, of('#efe6d3', 'marble')); k.rect(-a * 0.3 - 0.06, -b + 2.12, a * 0.05 + 0.06, -b + 2.86, 1.05, 0.045, wood); k.prop('monitor', c + 0.1, -b + 2.62, 1.095, PI, { solid: false, s: 0.8 }); k.prop('orchid', -a * 0.3 + 0.25, -b + 2.4, 1.095, 0); k.prop('stones', c + 0.6, -b + 2.35, 1.095, 0); k.use('order', c + 0.2, -b + 1.6, 0.03, PI)
    for (const j of [0, 1, 2]) { const y = 0.35 + j * 0.42; k.box(a - 0.25, -b * 0.55, y, 0.26, 2.2, 0.03, wood); k.box(a - 0.13, -b * 0.55, y + 0.05, 0.012, 2.1, 0.3, '#ffe2b0', { bag: k.glow }); for (const i of range(13)) k.prop(i % 4 === 3 ? 'tub_jar' : 'product', a - 0.25, -b * 0.55 - 0.98 + i * 0.163, y + 0.03, 0, { a: ['#c9b48a', '#7f9a7a', '#efe6d3', '#8a6a50'][(i + j) % 4] }) } k.use('pick', a - 0.85, -b * 0.55, 0.03, PI / 2, { item: 'product' })
    for (let i = 0; i < 3; i++) lounger(k, a * 0.32 + i * 1.05, -b + 1.8, 0, '#f4efe4'); k.cyl(-a + 1.3, -b + 1.4, 0, 0.75, 0.35, '#8f8a7c|brick'); k.cyl(-a + 1.3, -b + 1.4, 0.35, 0.62, 0.02, '#4d9aa8|glaze', { n: 24 }); for (const i of range(5)) k.prop('candle', -a + 1.3 + Math.cos(i * 1.26) * 0.68, -b + 1.4 + Math.sin(i * 1.26) * 0.68, 0.35, 0); pot(k, -a + 0.6, -0.5, 0.8, 'fern', '#8f8a7c'); pot(k, a - 0.6, -0.5, 0.9, 'bird', '#8f8a7c'); for (let i = 0; i < 5; i++) k.cyl(-a + 2.8 + i * 0.5, -b + 0.7, 0, 0.17, 0.05, '#a9a494|concrete')
  },
  meeting(k, w, d, o) {
    k.lay = 'work'; const wood = of(o.wood, 'wood'), S = shell(k, w, d, { ...o, sides: o.sides || 'gwww' }), a = w / 2, b = d / 2; rug(k, 0, 0.1, w - 1.4, d - 1.6, o.rug, o.rugEdge); const L = Math.min(w - 4, 9); k.chairs = 'desk_chair'; k.table(0, 0.1, 0.045, L, 1.5, { side: Math.floor(L / 0.95), ends: 1, col: wood, chairs: o.seat })
    for (let i = 0, n = Math.floor(L / 0.95); i < n; i++) for (const s of [-1, 1]) { const x = ((i + 0.5) / n - 0.5) * L; if ((i + (s > 0)) % 2) k.prop('laptop', x, 0.1 + s * 0.515, 0.785, s > 0 ? PI : 0, { solid: false }); else { k.prop('menu', x + 0.05, 0.1 + s * 0.5, 0.785, s > 0 ? 0.1 : PI); k.prop('book', x - 0.22, 0.1 + s * 0.5, 0.785, 0.1, { a: '#2c3a4a', s: 0.8 }) } } for (const x of [-0.3, 0, 0.3]) { k.prop('water', x * L, 0.1, 0.785, 0); k.prop('tumblers', x * L + 0.35, 0.1, 0.785, 0) }
    k.stand(-a + 0.9, 1.5, 0.03, PI / 2 + 0.4); k.box(-a + 0.13, 0.1, 0.9, 0.05, 2.4, 1.35, '#17191b|glaze'); k.box(-a + 0.165, 0.1, 0.95, 0.012, 2.3, 1.24, '#5f8fae', { bag: k.glow }); k.rect(-a + 1, b - 0.75, a - 1, b - 0.25, 0.08, 0.77, wood); k.rect(-a + 1.05, b - 0.7, a - 1.05, b - 0.25, 0, 0.08, '#1c1a19'); k.prop('espresso', -a + 2.2, b - 0.5, 0.85, 0, { a: '#e9e6df', s: 0.8, solid: false }); k.use('coffee', -a + 2.2, b - 1.25, 0.03, PI); for (const i of range(3)) { k.prop('cup_stack', -a + 2.9 + i * 0.13, b - 0.45, 0.85, 0); k.prop(['croissant', 'muffin', 'fruit'][i], -a + 3.7 + i * 0.35, b - 0.5, 0.86, i) } k.prop('orchid', a - 1.6, b - 0.5, 0.85, 0)
    k.art(PICS[o.mural || 'city'], 0.6, b - 0.1, 1.02, 2.6, 1.1, 0, { view: true }); for (const u of [-L * 0.3, 0, L * 0.3]) k.hang('hoop', u, 0.1, 2.2, 0.42, undefined, (o.H || 3) - 2.2); if (solidSide(S, 1)) hangArt(k, w, d, 1, 0, ['shapes', 'contour'], { h: 0.62 }); curtains(k, w, d, '#cfc8ba', S); pot(k, a - 0.6, b - 0.6, 0.9)
  },
  banquet(k, w, d, o) {
    k.lay = 'dine'; k.chairs = 'chair_gold'; k.napkin = o.accent; shell(k, w, d, { ...o, sides: o.sides || 'wwgw' }); const a = w / 2, b = d / 2; k.rect(a - 4, -4, a - 0.4, 4, 0, 0.45, '#2b2420|carpet', { top: '#7a5b41|wood' }); k.box(a - 0.5, 0, 0.9, 0.06, 4.4, 1.8, '#f7f5ee'); k.box(a - 0.545, 0, 0.98, 0.012, 4.2, 1.64, '#8fb4cc', { bag: k.glow }); k.box(a - 3, 2.4, 0.45, 0.5, 0.55, 1.1, '#5d4130|wood'); k.prop('laptop', a - 2.95, 2.4, 1.56, -PI / 2, { solid: false, s: 0.9 }); k.stand(a - 2.4, 2.4, 0.45, -PI / 2); k.stand(-a + 0.8, -1.2, 0.03, PI / 2); k.stand(-a + 0.8, 2.4, 0.03, PI / 2); for (const v of [-3.19, 3.19]) k.prop('curtain', a - 0.48, v, 0.45, PI / 2, { s: [1.59, 2.276, 0.18], a: of(o.fabric || '#6b2f2c', 'velvet') })
    const nu = Math.floor((w - 6) / 3.7), nv = Math.floor((d - 1.6) / 3.6); for (let i = 0; i < nu; i++) for (let j = 0; j < nv; j++) { const u = -a + 1.9 + (i * (w - 7.6)) / Math.max(1, nu - 1), v = -b + 2 + (j * (d - 4)) / Math.max(1, nv - 1); if (nv > 2 && j === (nv - 1) / 2 && i === nu - 1) { k.rect(u - 1.9, v - 1.9, u + 1.9, v + 1.9, 0.035, 0.01, '#a87a52|wood', { deck: 0.3 }); continue } k.prop('drape', u, v, 0.03, 0, { s: [0.92, 0.72, 0.92], a: o.cloth }); k.body(u, v, 0, 1.55, 1.55, 0, 0.75); k.tops.push({ u, v, y: 0.756, r: 0, w: 1.7, d: 1.7, R: 0.84, bare: true }); k.prop('posy', u, v, 0.756, i + j, { s: 2.1, a: o.accent, b: '#c79a4a|brass' }); for (const s of [0, 2.1, 4.2]) k.prop('candle', u + Math.cos(s) * 0.24, v + Math.sin(s) * 0.24, 0.756, 0); ringOf(k, u, v, 1.15, 8, (x, y, r) => k.chair(x, y, 0.03, r, '#f3ecdc')); if ((i + j) % 2) k.hang('hoop', u, v, 2.3, 0.75, undefined, (o.H || 3) - 2.3) }
  },
  salon(k, w, d, o) {
    k.lay = 'none'; k.arms = 'arm_tub'; const S = shell(k, w, d, { ...o, sides: o.sides || 'gwww', clad: o.tiles ? [, 'tile', , 'tile'] : o.slats ? [, , 'batten'] : undefined, cladCol: o.tiles ? '#f7f6f1' : o.shelf }), a = w / 2, b = d / 2, n = Math.max(3, Math.floor((d - 4.6) / 1.45)), top = of(o.top, 'marble'), fr = of(o.frame2 || '#24211f', 'steel')
    for (const s of o.both === false ? [-1] : [-1, 1]) for (let i = 0; i < n; i++) {
      if (a<2.9 && i===0 && s<0) continue // leave space for the till and receptionist
      const v = -b + 2 + i * 1.45, u = s * (a - 0.3), W = s * (a - 0.12), c = s * (a - 1.18); k.box(u, v, 0.78, 0.38, 1.2, 0.045, top); k.box(u, v, 0.5, 0.32, 0.5, 0.28, fr); k.box(W, v, 0.9, 0.035, 0.82, 1.36, fr); k.mirror(W - s * 0.022, v, 0.94, 0.74, 1.28, s); for (const t of [-0.49, 0.49]) k.box(W - s * 0.02, v + t, 1.0, 0.03, 0.035, 1.1, '#ffe9c4', { bag: k.glow })
      const q = k.seat(c, v, 0.03, s * PI / 2, 0.5, 'sit', 0.38); q.styled = true; k.prop('salon_chair', c, v, 0.03, s * PI / 2, { a: o.seat });
      // A station belongs to this particular chair. The stylist faces the
      // same direction from just behind the client, clear of the backrest.
      q.station = k.seats.length
      k.stand(c - s * .502, v + s * .06, .03, q.r, { use: 'dry', station: q.station })
      if (i%2) k.cyl(u-s*.05,v+.34,.825,.047,.026,'#333333|steel')
      k.prop('brushes', u, v - 0.42, 0.825, 0); k.prop('product', u, v - 0.24, 0.825, 0, { a: o.accent }); k.prop('product', u + s * 0.07, v - 0.16, 0.825, 0, { a: '#24211f' }); k.prop('tub_jar', u - s * 0.05, v - 0.14, 0.825, 0, { a: '#f2efe6' }); if (i % 2) k.prop('dryer', u - s * 0.05, v + 0.34, 0.965, s * PI / 2 + 1.2, { solid: false }); else k.prop('flat_white', u - s * 0.06, v + 0.34, 0.825, 0) }
    // reception, with the till and a shelf to choose from
    const L = [-1.3, 0.7]; k.stand(-0.3, -b + 2, 0.03, 0, { use: 'till' }); k.rect(L[0], -b + 0.9, L[1], -b + 1.5, 0, 1.02, of(o.desk, o.tiles ? 'tile' : 'marble')); k.rect(L[0] - 0.08, -b + 0.84, L[1] + 0.08, -b + 1.56, 1.02, 0.045, top); k.prop('till', -0.1, -b + 1.44, 1.065, PI, { solid: false }); k.prop('orchid', L[0] + 0.25, -b + 1.15, 1.065, 0); for (const i of range(4)) k.prop('product', L[1] - 0.1 - i * 0.1, -b + 1.02, 1.065, 0, { a: ['#f2efe6', o.accent, '#24211f', '#cfcabd'][i] }); k.use('order', -0.2, -b + 0.38, 0.03, PI)
    // washing: the client leans back over the bowl and someone stands behind it
    for (let i = 0, m = Math.max(2, Math.min(4, Math.floor((w - 2.6) / 1.05))); i < m; i++) { const u = (i - (m - 1) / 2) * 1.05, v = b - 2; k.prop('basin', u, v, 0.03, 0, { a: o.seat });
      const q = k.seat(u, v - .06, .03, 0, .42, 'sit', .33)
      q.back = -1.1
      q.station = k.seats.length
      k.stand(u, b - .87, .03, 0, { use: 'wash', station: q.station })
    }
    salonDisplay(k,a,b,o)
    if (o.bench) { bank(k, 1.1, a - 0.2, -b + 0.5, o.bench, -1, 'plain'); round(k, a - 1.4, -b + 1.25, 0.28, 0.45, o.top, { bare: true }); k.prop('books', a - 1.4, -b + 1.25, 0.45, 0.3, { a: '#d9a6a0', b: '#23262a' }) } if (o.face_ !== false && !o.tiles) hangArt(k, w, d, 2, 0, ['face'], { h: 1.0, y: 1.74 }); pot(k, -a + 0.45, -b + 0.5, 0.75)
  },
  boutique(k, w, d, o) {
    k.lay = 'none'; const wood = of(o.wood, 'wood'); shell(k, w, d, { ...o, sides: o.sides || 'gwww' }); const a = w / 2, b = d / 2; k.browse = 3; const cloth = Array.isArray(o.cloth) ? o.cloth : ['#d79c94', '#7f9db4', '#efe6d4', '#5f7c5b', '#c0793f', '#26313e', '#e9d3c0']
    for (const s of [-1, 1]) for (let i = 0, n = Math.floor((d - 2.6) / 1.9); i < n; i++) { const v = -b + 1.7 + i * 1.9, u = s * (a - 0.42), rail = []; k.pole(u, v - 0.8, 1.56, u, v + 0.8, 1.56, 0.014, '#c79a4a|brass'); for (const t of [-0.78, 0.78]) { k.pole(u, v + t, 0.03, u, v + t, 1.56, 0.014, '#c79a4a|brass'); k.box(u, v + t, 0.03, 0.45, 0.04, 0.03, '#c79a4a|brass') } k.body(u, v, 0, 0.45, 1.6, 0.03, 1.5); for (let q = 0; q < 15; q++) rail.push(k.prop('hanger', u, v - 0.66 + q * 0.094, 1.405, (q % 3) * 0.05 - 0.05, { a: cloth[(((q / 2) | 0) * 5 + i * 3 + (s > 0 ? 1 : 0)) % cloth.length], s: [1, 0.82 + ((q * 3 + i) % 4) * 0.08, 1], solid: false })); k.use('browse', u - s * 0.62, v, 0.03, s * PI / 2, { rail }) }
    for (let i = 0, n = Math.max(1, Math.floor((d - 4) / 2.6)); i < n; i++) { const v = -b + 2.2 + i * 2.6; k.rect(-0.75, v - 0.5, 0.75, v + 0.5, 0.74, 0.045, of(o.top, 'wood')); k.body(0, v, 0, 1.5, 1, 0, 0.78); for (const s of [-1, 1]) for (const t of [-1, 1]) k.prop('leg', s * 0.66, v + t * 0.42, 0.03, 0, { a: wood, s: [1.2, 0.71, 1.2] }); for (let q = 0; q < 6; q++) for (const j of range(2 + ((q * 3 + i) % 3))) k.prop(q === 4 && !j ? 'handbag' : 'folded', -0.5 + (q % 3) * 0.5, v - 0.24 + (q > 2) * 0.48, 0.785 + (q === 4 ? 0 : j * 0.048), 0.05 * (j - 1), { a: q === 4 && j ? undefined : cloth[(q * 2 + i + j) % cloth.length], s: q === 4 && j ? 0.01 : 1 }); k.use('fold', 0, v + 0.95, 0.03, 0, {}) }
    k.rect(-1.1, b - 1.7, 1.1, b - 1.1, 0, 0.96, wood, { rib: 0.16 }); k.rect(-1.16, b - 1.76, 1.16, b - 1.06, 0.96, 0.045, of(o.top, 'marble')); k.prop('till', 0.4, b - 1.3, 1.005, PI, { solid: false }); k.prop('posy', -0.8, b - 1.4, 1.005, 0, { s: 1.6 }); k.stand(0.3, b - 0.62, 0.03, 0, { use: 'till' }); k.use('order', 0.3, b - 2.25, 0.03, PI); for (const y of [0.5, 0.95, 1.35]) { k.rect(-a + 0.3, b - 0.36, -1.3, b - 0.1, y, 0.03, wood); for (const i of range(Math.floor((a - 1.7) / 0.42))) k.prop(['handbag', 'shoes', 'folded'][(i + Math.round(y * 2)) % 3], -a + 0.55 + i * 0.42, b - 0.23, y + 0.03, 0, { a: cloth[(i * 3 + Math.round(y * 4)) % cloth.length] }) }
    k.box(a - 0.85, b - 0.14, 0.1, 0.8, 0.04, 1.9, '#b98f4a|brass'); k.mirror(a - .85, b - .165, .14, .72, 1.82); k.use('mirror', a - 0.85, b - 1.05, 0.03, PI, { item: 'hanger', tone: cloth[0] })
  },
  grocer(k, w, d, o) {
    k.lay = 'none'; shell(k, w, d, { ...o, sides: o.sides || 'gwww' }); const a = w / 2, b = d / 2, fruit = ['#d8623a', '#e7b13b', '#7fa34a', '#b8433a', '#5d8a4c', '#e9d9a0']; k.browse = 4
    for (let i = 0, n = Math.max(1, Math.floor((w - 1.6) / 2.1)); i < n; i++) { const u = -a + 1.6 + i * 2.1; if (u > a - 0.8) break; const v0 = -b + 2.6, v1 = b - 2.2; k.rect(u - 0.03, v0, u + 0.03, v1, 0.03, 1.45, '#efece4'); k.body(u, (v0 + v1) / 2, 0, 0.8, v1 - v0, 0, 1.4); for (const j of range(4)) { k.rect(u - 0.4, v0, u + 0.4, v1, 0.12 + j * 0.36, 0.025, '#e8e4da'); if (j > 2) break; for (const s of [-1, 1]) for (let q = 0, m = Math.floor((v1 - v0) / 0.115); q < m; q++) if ((q * 7 + j + i) % 9) { const g = ((q / 4) | 0) + j * 2 + i; k.prop(['tin', 'carton', 'product'][g % 3], u + s * 0.3, v0 + 0.08 + q * 0.115, 0.145 + j * 0.36, PI / 2, { a: ['#d95f43', '#f0e4c8', '#3f7a8c', '#e7b13b', '#7a9a5a', '#c7cdd0'][g % 6], s: g % 3 === 1 ? [0.75, 1, 1] : 1 }) } } for (const s of [-1, 1]) k.use('pick', u + s * 0.95, 0, 0.03, -s * PI / 2, { item: 'carton' }) }
    for (let i = 0, n = Math.floor((w - 1) / 0.75); i < n; i++) { const u = -a + 0.75 + i * 0.75; if (o.door != null && Math.abs(u - o.door) < 0.9) continue; k.box(u, -b + 1, 0, 0.7, 0.8, 0.5, '#a77b4c|wood'); for (const [p, q, e, f] of [[0, -0.38, 0.7, 0.03], [0, 0.38, 0.7, 0.03], [-0.335, 0, 0.03, 0.8], [0.335, 0, 0.03, 0.8]]) k.box(u + p, -b + 1 + q, 0.5, e, f, 0.12, '#b98a55|wood'); k.prop('crate_fruit', u, -b + 1, 0.51, i, { a: fruit[(i * 5) % 6], s: [1.15, 1.3, 1.3] }); if (i % 3 === 1) k.use('fold', u, -b + 1.75, 0.03, 0, {}) }
    k.rect(-a + 0.2, b - 0.25, a - 0.2, b - 0.1, 0, 2.05, '#dfe5e6'); for (const j of range(4)) { k.rect(-a + 0.25, b - 0.66, a - 0.25, b - 0.25, 0.1 + j * 0.45, 0.025, '#cdd5d7|steel'); if (j < 3) for (const i of range(Math.floor((w - 0.6) / 0.12))) if (i % 8) k.prop(((i / 5) | 0) % 2 ? 'juice' : 'tall_bottle', -a + 0.36 + i * 0.12, b - 0.45, 0.125 + j * 0.45, 0, { a: ['#e8a33a', '#d9596b', '#7fae5a'][((i / 5) | 0) % 3], s: 0.95 }) } k.rect(-a + 0.2, b - 0.7, a - 0.2, b - 0.68, 0.08, 1.85, '#cfe0e4', { bag: k.glass })
    k.rect(a - 2.4, b - 1.95, a - 0.5, b - 1.4, 0, 0.92, of(o.wood, 'wood')); k.rect(a - 2.45, b - 2, a - 0.45, b - 1.35, 0.92, 0.04, of(o.top, 'marble')); k.prop('till', a - 1.3, b - 1.6, 0.96, PI, { solid: false }); k.prop('basket', a - 2.1, b - 1.7, 0.96, 0); k.stand(a - 1.4, b - 1.05, 0.03, 0, { use: 'till' }); k.use('order', a - 1.4, b - 2.5, 0.03, PI)
  },
  office(k, w, d, o) {
    k.lay = 'none'; k.chairs = 'desk_chair'; shell(k, w, d, { ...o, sides: o.sides || 'gwww' }); const a = w / 2, b = d / 2; for (let i = 0, n = Math.max(1, Math.floor((w - 0.8) / 3)); i < n; i++) for (let j = 0, q = Math.max(1, Math.floor((d - 1.4) / 2.7)); j < q; j++) { const u = -a + 0.4 + ((i + 0.5) * (w - 0.8)) / n, v = -b + 0.7 + ((j + 0.5) * (d - 1.4)) / q; k.box(u, v, 0.7, 2.6, 1.4, 0.035, of(o.top, 'wood')); k.box(u, v, 0.735, 2.4, 0.03, 0.3, '#8fa09a|cloth'); for (const s of [-1, 1]) for (const t of [-0.62, 0.62]) { k.prop('monitor', u + t, v + s * 0.24, 0.735, s > 0 ? PI : 0, { solid: false }); k.prop(t > 0 ? 'flat_white' : 'paper_cup', u + t + 0.36, v + s * 0.42, 0.735, 0); k.chair(u + t, v + s * 0.98, 0.03, s > 0 ? 0 : PI, o.seat) } for (const s of [-1.2, 1.2]) for (const t of [-0.6, 0.6]) k.prop('leg', u + s, v + t, 0.03, 0, { a: '#b9bdbd|steel', s: [1, 0.67, 1] }) } pot(k, a - 0.5, b - 0.6, 0.8); hangArt(k, w, d, 2, 0, ['shapes', 'sea', 'contour'], { h: 0.55 })
  },
  bedroom(k, w, d, o) {
    k.lay = 'none'; const wood = of(o.wood, 'wood'), S = shell(k, w, d, { ...o, sides: o.sides || 'gwww' }), a = w / 2, b = d / 2; rug(k, 0, 0.1, Math.min(3, w - 0.8), 2.6, o.rug, o.rugEdge); k.box(0, b - 1.25, 0.12, 1.8, 2.08, 0.26, wood); k.prop('block', 0, b - 1.22, 0.36, 0, { s: [1.76, 0.26, 2.02], a: '#fbf9f3' }); k.prop('block', 0, b - 1.72, 0.46, 0, { s: [1.86, 0.18, 1.05], a: o.seat }); for (const s of [-1, 1]) { k.prop('pad', s * 0.42, b - 0.44, 0.6, 0, { s: [0.7, 0.2, 0.42], a: '#ffffff', tilt: -0.5 }); k.prop('scatter', s * 0.3, b - 0.72, 0.6, 0, { a: s > 0 ? '#d8a23e' : o.seat, tilt: -0.6, s: 0.85 }); k.box(s * 1.17, b - 0.4, 0.05, 0.42, 0.4, 0.45, wood); k.prop('table_lamp', s * 1.17, b - 0.4, 0.5, 0, { solid: false }); k.seat(s * 0.42, b - 1.15, 0, 0, 0.6, 'lie') } k.box(0, b - 0.12, 0.03, 2.4, 0.08, 1.2, of(o.seat, 'cloth')); for (const i of range(6)) k.prop('pad', -1 + i * 0.4, b - 0.19, 0.6, 0, { s: [0.4, 0.6, 0.1], a: o.seat })
    k.box(-a + 0.35, -b * 0.35, 0.5, 0.45, 1.5, 0.05, wood); for (const t of [-0.68, 0.68]) k.box(-a + 0.35, -b * 0.35 + t, 0.03, 0.4, 0.04, 0.47, wood); k.box(-a + 0.12, -b * 0.35, 0.8, 0.04, 1.15, 0.66, '#17191b|glaze'); k.prop('posy', -a + 0.35, -b * 0.35 + 0.55, 0.55, 0); arm(k, a - 0.8, -b + 0.9, 0.5, o.seat, 'arm_wing'); k.art(PICS.dunes, 0, b - 0.1, 1.72, 1.1, 0.7, 0, { view: false }); curtains(k, w, d, '#e6dcc8', S)
  },
  kitchen(k, w, d, o) {
    k.lay = 'none'; shell(k, w, d, { ...o, sides: o.sides || 'wwww', walls: '#e9edec', floor: '#a59f92|slab', plank: 0.4 }); const a = w / 2, b = d / 2; range_(k, -a + 0.2, a - 0.2, b - 0.12); k.rect(-a + 1.2, -0.45, a - 1.2, 0.45, 0.82, 0.05, STEEL); k.rect(-a + 1.3, -0.38, a - 1.3, 0.38, 0.25, 0.03, STEEL); k.body(0, 0, 0, w - 2.4, 0.9, 0, 0.87); for (const s of [-1, 1]) for (const t of [-0.38, 0.38]) k.pole(s * (a - 1.26), t, 0.03, s * (a - 1.26), t, 0.82, 0.02, STEEL)
    for (let i = 0; i < 6; i++) { const u = -a + 1.7 + i * ((w - 3.4) / 5); if (i % 2) dish(k, u, -0.15, 0.87, i); else { k.box(u, 0.12, 0.87, 0.42, 0.3, 0.025, '#b98a55|wood'); k.prop(i % 4 ? 'loaf' : 'crate_fruit', u, 0.12, 0.895, 0, { a: '#c8412f', s: i % 4 ? 0.9 : 0.42 }) } k.prop(['pot', 'plates'][i % 2], u, 0.05, 0.28, 0) } k.rect(-a + 0.2, -b + 0.2, a * 0.2, -b + 0.8, 0, 1.9, STEEL, { rib: 0.8 }); for (const [x, use, item] of [[-0.5, 'plate', 'knife'], [0.05, 'plate', 'tongs']]) k.stand(x * a, 0.98, 0.03, 0, { use, item }); k.stand(0.55 * a, b - 1.42, 0.03, PI, { use: 'cook', item: 'pan' })
  },
  // a pool terrace. o.at lists cabanas, o.lines lists rows of loungers: [u, v, how many, direction]
  pool(k, w, d, o) {
    k.lay = 'bar'; k.chairs = 'chair_shell'; k.legs = '#c79a68|wood'
    for (const [u, v, n, r] of o.lines || []) for (let i = 0; i < n; i++) { const [x, y] = turn(u, v, r, i * 1.25, 0); lounger(k, x, y, r, o.towel); if (i % 2) { const q = turn(u, v, r, i * 1.25 - 0.62, -0.1); round(k, ...q, 0.2, 0.36, '#c79c68', { base: 'pedestal', bare: true }); k.prop(['spritz', 'juice', 'smoothie'][i % 3], ...q, 0.36, 0) } if (i % 4 === 1) k.umbrella(...turn(u, v, r, i * 1.25 + 0.62, 0.5), 0, 1.35, o.shade, o.shade2 || o.shade) }
    for (const [u, v, r] of o.cabanas || []) { const p = (a, b) => turn(u, v, r, a, b); k.box(u, v, 0, 3.3, 2.9, 0.12, '#cdb693|wood', { r, deck: 0.18 }); for (const a of [-1.55, 1.55]) for (const b of [-1.35, 1.35]) k.box(...p(a, b), 0.1, 0.12, 0.12, 2.4, '#fbf8ef', { r }); k.box(u, v, 2.5, 3.5, 3.1, 0.16, '#fbf8ef|cloth', { r }); for (const a of [-1.42, 1.42]) k.prop('curtain', ...p(a, -1.3), 0.12, r, { s: [0.3, 2.36, 0.14], a: '#fbf8ef' }); k.box(...p(0, 1.32), 0.1, 3.1, 0.05, 2.4, '#f3ead8|cloth', { r }); sofa(k, ...p(0, 0.75), r, 2.5, o.towel, { y: 0.12, scatter: ['#3f6f8a', '#e0a63f'] }); round(k, ...p(0, -0.25), 0.36, 0.4, '#c79c68', { y: 0.12, base: 'tulip', bare: true }); k.prop('fruit', ...p(0, -0.25), 0.535, 0); k.prop('bowl', ...p(0, -0.25), 0.52, 0) }
    if (o.hut) { const [u, v, r] = o.hut, p = (a, b) => turn(u, v, r, a, b), face = of(o.face || '#8a6a4c', 'wood'); k.box(u, v, 0, 6.4, 3.4, 0.1, '#b9a88c|wood', { r, deck: 0.18 }); k.stand(...p(-1.3, 0.1), 0.1, r, { use: 'shake', item: 'shaker' }); k.stand(...p(1.1, 0.1), 0.1, r, { use: 'pour', item: 'wine_bottle' }); k.box(...p(0, -1), 0.1, 5.4, 0.6, 1, face, { r, rib: 0.14 }); k.box(...p(0, -1), 1.1, 5.7, 0.85, 0.05, of(o.top || '#e9e2d2', 'marble'), { r }); k.top(...p(0, -1.1), 1.15, r, 5.6, 0.6); k.tops.at(-1).bare = true; k.box(...p(0, 1.2), 0.1, 5.4, 0.4, 2, '#6e5139|wood', { r }); for (const y of [1.15, 1.6]) { k.box(...p(0, 0.92), y - 0.03, 5.2, 0.2, 0.03, '#8a6a4c|wood', { r }); for (let i = 0; i < 40; i++) if (i % 8) { const [m, c] = BOTTLES[(((i / 3) | 0) * 5) % 9]; k.prop(m, ...p(-2.45 + i * 0.125, 0.92), y, 0, { a: c }) } } for (const [m, x] of [['bucket', -0.2], ['glasses', 2.1], ['tumblers', -2.3], ['taps', 0.5]]) k.prop(m, ...p(x, -0.82), 1.15, r, { solid: false }); k.prop('fruit', ...p(-0.7, -0.85), 1.15, 0)
      for (let i = 0; i < 7; i++) k.stool(...p(-2.4 + i * 0.8, -1.75), 0.05, '#b98a5a', 0.66, r + PI); for (const a of [-2.9, 2.9]) for (const b of [-1.5, 1.5]) k.box(...p(a, b), 0.1, 0.14, 0.14, 2.4, '#6e5139|wood', { r }); for (const x of [-1.8, 0, 1.8]) k.hang('wicker', ...p(x, -1), 1.95, 0.17, undefined, 0.5); k.hip(u, v, r, 7.6, 4.8, 2.5, 1.5, o.roof || '#4b4742') }
    for (const [u, v] of o.tables || []) { cafe(k, u, v, 0.5, 4, '#c79c68', o.seat || '#efe8d8'); k.umbrella(u, v, 0, 1.4, o.shade, o.shade2 || o.shade) }
  },
  // West Palm Beach's Galley terrace, from the hotel's photos: white pergola, tiled bar front, oak tables, woven pendants, flowering columns
  terrace(k, w, d, o) {
    k.lay = 'dine'; k.chairs = 'chair_shell'; const a = w / 2, b = d / 2; k.rect(-a, -b, a, b, 0, 0.06, '#f0eee6|slab'); for (let i = -14; i < 15; i++) for (const s of [-1, 1]) { const u = i * 1.5; k.lineOn(u, -b, u + s * d, b, 0.07, 0.1, '#5d7896', a) }
    for (const u of [-a + 0.3, -a / 3, a / 3, a - 0.3]) for (const v of [-b + 0.3, b - 0.3]) { k.box(u, v, 0, 0.28, 0.28, 3.1, '#fbfaf5'); k.box(u, v, 0, 0.95, 0.95, 0.5, '#efe9da|slab'); for (const [a, b] of [[-0.24, 0], [0.24, 0], [0, -0.24], [0, 0.24]]) k.plant('shrub', u + a, v + b, 0.42, 0.42, { h: 1.5 }) } for (const v of [-b + 0.3, 0, b - 0.3]) k.box(0, v, 3.1, w, 0.16, 0.2, '#fbfaf5'); for (let i = 0, n = Math.floor(w / 1.1); i <= n; i++) k.box(-a + (i * w) / n, 0, 3.3, 0.09, d + 0.6, 0.14, '#fbfaf5')
    bar(k, -a * 0.6, a * 0.6, b - 2.5, { face: '#ffffff|lattice', brick: true, top: '#efeae0', seat: '#8a4a2c', back: '#5b3b26', lamp: 'wicker', stool: 'stool_back' }); for (let i = 0; i < 4; i++) for (let j = 0; j < 2; j++) { const u = -a + 2 + (i * (w - 4)) / 3, v = -b + 1.8 + j * 2.7; k.table(u, v, 0.06, 1.3, 0.85, { side: 2, col: '#c9975c', chairs: '#f6f2e8' }); if (!j) k.hang('wicker', u, v, 2, 0.24, undefined, 0.8) }
  },
}
const v0 = (b) => -b * 0.25 + 2.3
// Colours without a material get the usual one for what they're used on
for (const [t, f] of Object.entries(ROOM)) ROOM[t] = (k, w, d, o) => { f(k, w, d, { ...o, sofa: of(o.sofa, 'cloth'), wood: of(o.wood, 'wood'), top: of(o.top, 'marble'), bench: of(o.bench, 'leather') }); k.set() }
export function lounger(k, u, v, r, towel = '#e9e2d2') {
  const p = (a,b) => turn(u,v,r,a,b)
  const timber = '#aa7949|wood', linen = of(towel,'cloth')
  const hinge = .123, angle = .52, length = .926
  const sn = Math.sin(angle), cs = Math.cos(angle)
  k.seat(...p(0,.017),0,r,.365,'recline')
  for (const s of [-1,1]) {
    const x = s*.278
    k.box(...p(x,0),.2,.05,1.84,.076,timber,{r})
    for (const z of [-.822,.773]) k.box(...p(x,z),0,.053,.054,.204,timber,{r})
    k.pole(...p(x,hinge),.25,...p(x,hinge+cs*length),.25+sn*length,.023,timber)
    k.pole(...p(x,.806),.252,...p(x,.713),.25+.59*sn/cs,.015,'#a28351|brass')
  }
  for (let i=0;i<10;i++) k.box(...p(0,-.819+i*.102),.245,.511,.079,.028,timber,{r})
  k.body(u,v,r,.644,1.886,.19,.36)
  k.prop('block',...p(0,-.408),.275,r,{s:[.584,.09,1.046],a:linen})
  k.prop('block',...p(0,hinge+.5*length*cs),.275+.5*length*sn,r,{s:[.584,.09,length],a:linen,tilt:angle})
  k.prop('pad',...p(0,hinge+.668*cs-.09*sn),.275+.668*sn+.09*cs,r,{s:[.465,.065,.252],a:'#fcf9ee',tilt:angle})
}

// Everything a kind of room needs if nobody has chosen its materials, and roughly how big it is.
const BASE = { floor: '#cdb492', plank: 0.2, walls: '#f1ece1', wood: '#8d6a4a', top: '#ece6da', rug: '#d9d2c4', rugEdge: '#b9ae9b', seat: '#5f7480', seat2: '#c9a27a', sofa: '#6d7f78', face: '#6d5846', back: '#4c3b30', bench: '#7d8a76', accent: '#7fb0ad', desk: '#7b5f49', feature: '#a98d6b', cloth: '#f7f3ea', shelf: '#8d6a4a', shade: '#f2ead9', towel: '#f4efe4' }
export const STYLE = Object.fromEntries(Object.entries({ bar: { size: [13, 9] }, lobby: { size: [16, 10] }, restaurant: { size: [15, 11] }, lounge: { size: [13, 9] }, gym: { size: [13, 9], floor: '#8b9094' }, spa: { size: [14, 9] }, meeting: { size: [12, 8] }, banquet: { size: [22, 13], rug: '#b7a58c' }, salon: { size: [8, 10], tone: '#23262a', top: '#2a2c2e', seat: '#1f2123' }, pool: { size: [22, 14], out: true, lines: [[-8, -4, 7, 0], [1, -4, 6, 0]], tables: [[-6, 3], [0, 3.4], [6, 3]] }, terrace: { size: [16, 9], out: true }, boutique: { size: [7, 9], cloth: undefined }, grocer: { size: [9, 10] }, office: { size: [9, 8], floor: '#b9b6ae', plank: 0 }, bedroom: { size: [5, 6.5] }, kitchen: { size: [8, 6] } }).map(([k, v]) => [k, { type: k, ...BASE, ...v }]))

export { range_ as stoves, dish, row, bank, sofa, arm, round }
