// The larger venues: real outline and height, a front drawn from photos, and a furnished room for each zone at its floor.
// Opening a zone slices the building off just above that room. Positions are metres east / north of the venue point; turn 0 means a room's front faces south.
import { pool } from './water.js'
import * as THREE from 'three'
import { Blocks, LIP, lipOf, ccw, dice, flatten, inset, inside, numberOf, pairs, shapeOf } from './geo.js'
import { Kit, mount } from './fitout.js'
import { ROOM } from './rooms.js'
import { hatched, infill } from './infill.js'
import { auto } from './auto.js'

const C = (h) => new THREE.Color(h), RAD = Math.PI / 180, facing = (dx, dy) => Math.atan2(dx, -dy)
const STONE = '#ddd2bf', HOTEL = { floor: '#d8cfc0', plank: 0.6, walls: '#f0ebe1', wood: '#8d6a4a', top: '#ece6da', rug: '#d9d2c4', rugEdge: '#b9ae9b', lights: '#c9a35e' }
// a run of shopfront awning from a to b (outside on the right-hand side going a -> b)
const awning = (k, a, b, y, out, col, face = col) => { const L = Math.hypot(b[0] - a[0], b[1] - a[1]), n = [(b[1] - a[1]) / L, -(b[0] - a[0]) / L], r = Math.atan2(b[1] - a[1], b[0] - a[0]), m = [(a[0] + b[0]) / 2 + (n[0] * out) / 2, (a[1] + b[1]) / 2 + (n[1] * out) / 2]; k.box(...m, y, L, out, 0.12, col, { r }); k.box(m[0] + (n[0] * out) / 2, m[1] + (n[1] * out) / 2, y - 0.14, L, 0.08, 0.42, face, { r }) }
const label = (k, text, p, d, y, w, h, ink, back, o = {}) => k.sign(text, p[0] + d[0] * 0.12, p[1] + d[1] * 0.12, y, w, h, 0, { ink, back, rot: facing(...d), ...o })

export const SPEC = {
  // The Albert Park Hotel: outline from the aerial, look from Six Degrees' own photos
  '2435975d': {
    note: 'Outline from an aerial, look from Six Degrees’ photos. The table layout is a guess.', trees: { plane: 5, broad: 3, gum: 2 }, ring: [[-4.5, 12.6], [-6.3, 9.8], [-12, 8.6], [-11.3, -8], [-2.8, -9.8], [0.5, -23.2], [12, -21.5], [1, 11.2]], h: 10.2,
    look: [{ wall: '#f3f1ea', glass: '#6f7f86', cell: [4.1, 4.6], pane: [0.36, 0.64, 0.3, 0.74], base: 4.4, shop: [0.3, 0.72, 0.2, 0.72], shopW: 3.6, roof: '#3d4a5c', para: 1 }],
    rooms: { '8ab8fcef': { type: 'pub', at: [-1, 0.2], turn: 109.6, w: 15.2, d: 10.6, floor: '#9b6b45', face: '#8a5230', top: '#c08a56', seat: '#6b3f26', back: '#5b3420', lights: '#faf8f0' } },
    extra(k, { plants }) { label(k, 'ALBERT PARK HOTEL', [1.6, 9.4], [0.94, 0.34], 6.9, 5.4, 0.8, '#b3392c', null, { upright: true }); k.cyl(-1.6, 12.2, 7.2, 0.5, 0.05, '#51606a'); for (const [t, c] of [[0.12, '#b8482f'], [0.34, '#4f7a5c'], [0.56, '#b8482f'], [0.78, '#4f7a5c']]) { const p = (q) => [12 - 11 * q, -21.5 + 32.7 * q]; awning(k, p(t), p(t + 0.1), 2.75, 1.2, c) } k.outside(() => { for (const [x, y] of [[8, 2], [9.4, -2], [10.8, -6], [6.4, 6.4]]) { k.picnic(x, y, 0.05, 1.7, -1.22); k.umbrella(x, y, 0.05, 1.35, '#c9493a', '#fbf6ea') } }); for (const p of [['plane', 9.5, 8.5, 3], ['plane', 12.6, 2.5, 3.2], ['plane', 14.8, -6, 2.6], ['plane', -9, 17, 3.2], ['broad', 2, 21, 3], ['broad', 15.5, -14, 2.6], ['shrub', 13.4, -19, 1], ['plane', 28, 8, 3.4], ['plane', 27, -6, 3]]) plants.push(p) },
  },
  // Toni&Guy: two-storey block with a dark shopfront band, pale timber and lit mirrors inside
  '4f47a018': {
    note: 'Building from its street number, look from Toni&Guy photos. Which of the building’s shops it is isn’t confirmed.', trees: { plane: 6, broad: 3, gum: 1 },
    look: [{ wall: '#dcd7cb', glass: '#5f7078', cell: [3.4, 3.6], pane: [0.08, 0.92, 0.22, 0.78], base: 3.9, shop: [0.04, 0.96, 0.08, 0.76], shopW: 3.4, roof: '#cfcabd', para: 0.7 }],
    rooms: { '155cde5c': { type: 'salon', at: [11.4, -61], turn: 137, w: 8, d: 11.6, floor: '#cbae88', walls: '#f6f4ee', desk: '#efece6|marble', top: '#c9a679|wood', seat: '#1f2123', accent: '#c9b48a', shelf: '#c7a277', frame2: '#1f2123', bench: '#1f2123', slats: true } },
    extra(k, { plants }) { awning(k, [19.2, -60], [7.2, -48.8], 3.5, 1.4, '#6b6e70', '#2f3235'); label(k, 'TONI&GUY', [16.4, -55.8], [0.68, 0.73], 3.75, 4.2, 0.6, '#ffffff', '#24262a'); for (const p of [['plane', -42.5, -12, 3.6], ['plane', -19, -11, 4], ['plane', -7, -17.5, 3.4], ['plane', 5, -34, 3], ['plane', -43, -52, 3.6], ['plane', -19, -56, 4], ['broad', -34, -2, 2], ['plane', 27, -46, 3.8], ['plane', 23.5, -55, 3.4], ['plane', 25, -66, 3.4], ['plane', 27, -76, 3.8], ['plane', 2, -82, 3], ['plane', -17, -58, 3.8], ['shrub', 12, -50.5, 1], ['shrub', 14, -53, 0.9]]) plants.push(p) },
  },
  '5796baa8': {
    note: 'Outline and height are real. Front and rooms are typical of the hotel’s published look, not a floor plan.', trees: { plane: 5, broad: 3, gum: 2, palm: 1 },
    look: [{ wall: '#d9d6cd', glass: '#4f7387', cell: [1.7, 3.45], pane: [0.07, 0.93, 0.08, 0.9], base: 6.9, shop: [0.04, 0.96, 0.05, 0.92], shopW: 3.6, roof: '#b6b3aa', para: 2, fin: [3.4, 0.45, '#efece2'], crown: ['#3f4a50', 4] }],
    rooms: {
      '7e65a7ec': { type: 'restaurant', at: [10, -8], turn: 184.9, w: 21, d: 12, ...HOTEL, floor: '#33565c|carpet', plank: 0, face: '#84553a|wood', bench: '#1c6668|velvet', seat: '#3f5f80|cloth', seat2: '#8a8e94|cloth', wood: '#84553a', cellar: true, chairs: 'chair_tub', top: '#e9e4da|marble', lamp: 'wicker', lights: '#c79a4a|brass', napkin: '#efe9dc', clad: [undefined, 'batten', undefined, 'batten'], cladCol: '#7a5036', beams: '#1d1d1f' },
      '359b6f84': { type: 'lounge', at: [10, -21], turn: 4.9, w: 17, d: 9.5, ...HOTEL, floor: '#7d5a40', plank: 0.18, books: true, bench: '#2c5650|velvet', seat: '#a5452f|velvet', seat2: '#c79a5b', rug: '#c9b99a', rugEdge: '#6b4a35', chairs: 'chair_tub', arms: 'arm_wing', clad: [undefined, 'panel', undefined, 'panel'], cladCol: '#5b3b2a' },
    },
    extra(k) { label(k, 'MÖVENPICK', [11, -28.2], [0.08, -1], 62.5, 15, 2.6, '#c9302c', null); awning(k, [23.7, -0.1], [-5.7, -2.6], 4.6, 2.6, '#33393c') },
  },
  '5fa9d5e8': {
    note: 'Levels from Hilton’s fact sheet, looks from its photos. Room positions within each floor are guesses.', trees: { plane: 5, fig: 3, broad: 2, palm: 1 }, starts: [0, 22],
    look: [{ wall: '#cfc2ae', glass: '#50646c', cell: [5.2, 5.5], pane: [0.12, 0.88, 0.16, 0.8], base: 5.5, shop: [0.04, 0.96, 0.05, 0.86], shopW: 5.2, roof: '#a9a598', para: 1.1 }, { wall: '#e3dccd', glass: '#667c86', cell: [2.4, 2.53], pane: [0.16, 0.84, 0.2, 0.82], base: 0, roof: '#a5a196', para: 2.4 }],
    rooms: {
      'bc99f613': { type: 'lounge', at: [2, -4], turn: 90, w: 20, d: 11, ...HOTEL, floor: '#cdc1b2|carpet', plank: 0, walls: '#ead9cd', buffet: true, face: '#e6d8cb|marble', bench: '#b8a798', seat: '#8b9198', seat2: '#9c6b45|wood', arm2: '#a89a8c|cloth', rug: '#e6ddcb', rugEdge: '#bfae93', top: '#8f9498|marble', chairs: 'chair_mid', sofa: '#8b9198', scatter: ['#c9a35e', '#efe6da'], arms: 'arm_tub' },
      '6336bb9f': { type: 'bar', at: [-71, -9], turn: -90, w: 26, d: 13, ...HOTEL, floor: '#5d4636', plank: 0.16, walls: '#4e4039', sides: 'gwww', face: '#2f2624|wood', back: '#3d2e27', seat: '#26262a|leather', rib: 0.3, green: true, sofa: '#1d1c1f|leather', rug: '#7a3b34', rugEdge: '#c9a87a', beams: '#6b4a33', clad: [undefined, 'panel', undefined, 'panel'], cladCol: '#3d2c25', arms: 'arm_wing' },
      '74f8463b': { type: 'restaurant', at: [-69, -8], turn: -90, w: 28, d: 17, ...HOTEL, floor: '#7d5c42', plank: 0.22, face: '#4a3a30|wood', bench: '#393b40|cloth', seat: '#4a3d38|leather', seat2: '#4a3d38|leather', wood: '#33261f', cellar: true, chairs: 'chair_pad', banks: 'plain', napkin: '#ffffff', lamp: 'drum', lights: '#f1e8d6|cloth', chandelier: true, linen: true, mural: 'flow', wineGlow: '#9fdca8', walls: '#d9c7a8' },
      '794a929b': { type: 'lobby', at: [-69, -6], turn: -90, w: 24, d: 14, ...HOTEL, floor: '#cfc2ac', plank: 0.9, desk: '#cdb894|marble', feature: '#a97c52', sofa: '#c4932f', seat: '#8a6546|leather', seat2: '#e6e0d3', columns: '#d0b78f', sculpture: true, arms: 'arm_open', legs: '#5b3d2b', scatter: ['#3f4e58', '#efe6d4'], hang: 'drum' },
      '3e29b70b': { type: 'marble', deep: true, at: [-30, -14], turn: 0, w: 21, d: 11.5, floor: '#e9dcc2', plank: 0, walls: '#5a2f22', face: '#5b3020', top: '#d9b98a', back: '#4a2619', seat: '#2f5a48', lights: '#e2b45a', rib: 0.3 },
    },
    extra(k) { for (const [x, y] of [[-64.5, -3.6], [-0.4, -6.6]]) k.box(x, y, 22, 2.2, 17.6, 112, '#eae4d7', { r: -0.035, board: 3.5 }); for (const x of [-48, -32, -16]) for (const s of [5.2, -14.6]) k.box(x, s - (x + 32) * 0.035, 22, 1.1, 1, 111, '#eae4d7'); label(k, 'HILTON', [-65.7, -3.6], [-1, 0.03], 124, 11, 3.2, '#2b3f63', null); awning(k, [-79.6, 15.3], [-78.9, -26.2], 5.1, 3.2, '#4a4f52'); },
  },
  'c507028f': {
    note: 'Roofs, pools and planting from an aerial and resort photos. Where the spa and lobby sit is a guess.', trees: { paperbark: 5, coconut: 3, bangalow: 3, fig: 1, broad: 1 }, h: 9.4,
    look: [{ wall: '#e4dcc8', glass: '#5d5a4e', cell: [4.4, 3.1], pane: [0.1, 0.9, 0.05, 0.78], base: 0, roof: '#a9a981', para: 0.6, balcony: ['#e9e2d0', 1.3, '#4b443a'] }],
    rooms: {
      'cd2d84bf': { type: 'spa', at: [-21, 1], turn: -90, w: 13, d: 10.5, floor: '#9c7f60', plank: 0.2, walls: '#efe6d3', wood: '#6e4a30', top: '#d9cdb5', accent: '#f4efe2' },
      '76a08acc': { type: 'lobby', at: [-8.5, -3], turn: 90, w: 19, d: 15, ...HOTEL, sides: 'owww', floor: '#d6ccb8', plank: 0.7, walls: '#efe6d3', desk: '#5b3a26', deskRib: 0.12, feature: '#6b4730', sofa: '#b9552c', seat: '#b9552c|cloth', seat2: '#b9552c|cloth', rug: '#cbb894', rugEdge: '#6e5a43', arms: 'arm_open', legs: '#3f2718', hang: 'fan', columns: '#f1e9da', flowers: '#d9472f', scatter: ['#efe3cb', '#3f6f6a'], palm: 'bird' },
      'c72c9a96': { type: 'pool', out: true, at: [25, 17.5], turn: 0, w: 22, d: 9, towel: '#c9462f', shade: '#efe9da', shade2: '#b8c6bb', roof: '#55504a', hut: [2, 0.2, 3.14159], tables: [[-6, 0.6], [-6.6, -2.6], [7.27, -2.89]] },
    },
    extra(k, { plants, film }) {
      const hue = film ? '#675e55|shingle' : '#5b5650'; for (const [x, y, r] of [[-23, 38, 5], [-26.5, 22, 7], [-5, 25, 6], [-25.6, 1.2, 7.6], [-3.7, 7.5, 7.4], [-17, -2.5, 4], [-16.6, -18.5, 5], [-2.4, -17.5, 5.6], [-21, -26.5, 7], [-3.3, -40, 6.6]]) { k.box(x, y, 8.6, r * 1.7, r * 1.7, 1.9, '#e4dcc8'); k.hip(x, y, 0, r * 2.05, r * 2.02, 10.4, 2.9, hue)
        if (film) { k.sliced = true; for(const i of [-1,1]) for(const j of [-1,1]) k.pole(x+i*r*1.02,y+j*r*1.01,10.4,x,y,13.29,.076,'#756656|concrete'); k.sliced = false }
      }
      k.outside(() => { if (!film) for (const [x, y, n, r] of [[10.5, 43.4, 6, 0], [40, 36, 4, -1.6], [44.6, 5, 5, 1.5], [33.5, 8, 4, 1.5]]) for (let i = 0; i < n; i++) k.box(x + Math.cos(r) * i * 1.4, y + Math.sin(r) * i * 1.4, 0.1, 0.65, 1.7, 0.28, '#4d6a86', { r }); k.box(16.5, -18.5, 3.2, 14, 15, 0.12, '#cdbfa4') })
      for (const [x, y, k2, r] of [[6, 33, 'coconut', 2.6], [7, 24, 'bangalow', 1.9], [8, 17, 'coconut', 2.8], [13, 15.5, 'bangalow', 1.8], [20, 13.5, 'coconut', 2.7], [33, 14, 'paperbark', 2.6], [40, 30, 'bangalow', 2], [42, 20, 'coconut', 2.6], [12, 45, 'coconut', 2.6], [22, 46, 'bangalow', 1.9], [30, 46, 'coconut', 2.7], [9.5, 4, 'paperbark', 2.7], [12, -4, 'paperbark', 2.5], [21, 2, 'paperbark', 2.8], [28, 5, 'coconut', 2.5], [8, -30, 'bangalow', 1.9]]) plants.push([k2, x, y, r]); for (let i = 0; i < 26; i++) plants.push([['fern', 'bird', 'shrub'][i % 3], 7 + (i * 1.45), i % 2 ? 43.3 : 15 + (i % 5) * 0.4, 0.9])
    },
  },
  '574f3d08': {
    note: 'Front, pool and Galley terrace from the hotel’s photos and an aerial. Lobby, Mezze and gym positions are guesses.', trees: { date: 4, coconut: 5, broad: 2 },
    look: [{ wall: '#f2f1ec', glass: '#2f4a63', cell: [3.1, 3.5], pane: [0.22, 0.78, 0.1, 0.9], base: 6, shop: [0.05, 0.95, 0.06, 0.86], shopW: 3.8, roof: '#e6e4de', para: 1, jitter: 0.34, crown: ['#22405c', 3.2, 1.7] }],
    rooms: {
      'ded025f9': { type: 'pool', out: true, at: [-10, -44], turn: 0, w: 46, d: 36, towel: '#e8e0d0', shade: '#fbf8ee', lines: [[-15, 2, 5, -0.78], [16.8, 6.1, 5, -2.355], [16, -8.6, 5, 1.57], [-14, -12, 3, 0.78], [-3, 14, 5, 0]], cabanas: [[21, 9, -1.5708], [21, 3.5, -1.5708], [21, -2, -1.5708], [21, -7.5, -1.5708]], tables: [[-19, -13], [-15.5, -15.5], [16, 14]] },
      'ce394195': { type: 'lobby', at: [17.6, -7.6], turn: 133, w: 19, d: 15, ...HOTEL, floor: '#e4dfd4|marble', plank: 0.9, desk: '#5e3c2a', feature: '#cdb48c', sofa: '#ede3cc', seat: '#efe9dc|cloth', seat2: '#c9a35e|velvet', rug: '#e6e0d3', rugEdge: '#8ea4ae', hang: 'chandelier', arms: 'arm_open', legs: '#1f1f21', scatter: ['#c9a35e', '#7d9aa8'], lampCol: '#c9a35e', palm: 'palm' },
      'bff9a585': { type: 'restaurant', at: [31.4, -21.6], turn: 133, w: 17, d: 13, ...HOTEL, floor: '#c9a27a', plank: 0.2, face: '#3f6f8a|tile', bench: '#2f5f7a', seat: '#9a5f3c|leather', seat2: '#efe6d3|leather', wood: '#a8764a', chairs: 'chair_pad', lamp: 'wicker', beams: '#a8764a' },
      '40bb877b': { type: 'terrace', out: true, at: [-6.4, -11.8], turn: -47, w: 15, d: 9.5 },
      'd89166e3': { type: 'gym', at: [13, 1], turn: 133, w: 15, d: 11, floor: '#b7966f', walls: '#eceae4', accent: '#2f6f9a' },
    },
    extra(k, { plants, film }) { label(k, 'HILTON', [27, -4], [0.73, 0.68], 34, 9, 2.2, '#22405c', null); k.outside(() => { k.slab([[-29, -6], [-9, -6.4], [6, -24], [9, -30], [18, -36], [18, -60], [-29, -60]], -0.4, 0.045, film ? '#d6d0bd|paver' : '#eee8da'); k.slab([[-14, -70], [7, -70], [7, -91], [-14, -91]], 0, 0.05, '#7f9f58') }); for (const [x, y] of [[-20, -13], [-17, -21], [-11, -20], [-20.5, -27], [-21, -33], [-16, -28], [-6, -24.5], [-23, -45], [-19, -60], [-11, -61], [-7, -64], [6.2, -41.45], [7, -46], [11, -61], [6, -66], [-23, -70], [3, -31], [10, -39], [-25, -52], [0, -22], [-12, -37.5], [12, -52]]) plants.push(['date', x, y, 2.5]); for (let i = 0; i < 30; i++) plants.push([i % 3 ? 'shrub' : 'bird', -30.5 + (i % 2) * 0.7, -8 - i * 1.75, 1]) },
  },
  'a28e3a49': {
    note: 'Outline and pool from an aerial, stepped stone front from photos. Except the pool, zone positions are guesses.', trees: { mesquite: 6, sage: 2, saguaro: 1.4, prickly: 0.6 },
    look: [{ wall: '#b9947a', glass: '#4e4038', cell: [4.3, 3.7], pane: [0.13, 0.87, 0.08, 0.74], base: 0, roof: '#eadbc6', para: 1, balcony: ['#c7a48a', 1.5, '#b9947a'], rib: 1 }],
    rooms: {
      '2f75efd4': { type: 'banquet', at: [80, -50.5], turn: 0, w: 34, d: 19, floor: '#a58a72', plank: 0.8, walls: '#eadfcb', tone: '#c9a27a', cloth: '#f7f1e3', accent: '#c65b46', seat: '#c9a35e', note: 'Function rooms, exact spot not confirmed' },
      '83e01fbc': { type: 'gym', at: [2, 30], turn: 90, w: 16, d: 17, floor: '#9a7a5c', walls: '#eadfcb', accent: '#c65b46' },
      'f247c272': { type: 'lobby', at: [18, -22.5], turn: 135, w: 25, d: 17, ...HOTEL, floor: '#ab8c70', plank: 0.8, walls: '#c9a98c', desk: '#7d573a', feature: '#9a7355|brick', sofa: '#efe3cc', seat: '#7a8b6d|cloth', seat2: '#c98a5e|leather', rug: '#d9b48c', rugEdge: '#8f4f3a', note: 'Main building, big windows to the pool. Exact spot not confirmed', columns: '#a88a6d', lampCol: '#2f6f9a', beams: '#7d573a', arms: 'arm_tub', scatter: ['#b5563a', '#5f7f8a'] },
      '2bbc4449': { type: 'spa', at: [2, 52], turn: 90, w: 18, d: 16, floor: '#b9a084', plank: 0.3, walls: '#eee3cf', wood: '#84603f', top: '#d9c6a8', accent: '#a9b98f' },
      '7a951567': { type: 'pool', out: true, at: [58, 0], turn: 0, w: 38, d: 34, towel: '#f3ede0', shade: '#fbf8ee', lines: [[-16, 8, 6, 1.2], [12, 6, 6, -1.57], [-13, -9, 5, -0.8], [-2, 15.5, 6, 0]], hut: [3, -15, 3.14159], face: '#a57a5c', roof: '#8a6248', tables: [[-7, -14.5], [-10, -12], [11, -13]] },
      '923af483': { type: 'restaurant', at: [28.5, -70.6], turn: 48.7, w: 19, d: 14, ...HOTEL, floor: '#7f5c42', plank: 0.2, walls: '#c9b39a', face: '#8f6236|brass', bench: '#8a4a30', seat: '#efe3cc|leather', seat2: '#efe3cc|leather', wood: '#7a4f33', kitchen: false, back: '#4a3024', note: 'Main building, exact spot not confirmed', clad: [undefined, 'concrete', undefined, 'concrete'], cladCol: '#ab9b8a|concrete', beams: '#9a6b45', chairs: 'chair_tub', lamp: 'cone', lights: '#c79a4a|brass', top: '#3a302a|marble', palm: 'broad' },
    },
    extra(k, { plants, film }) { if (!film) k.outside(() => { k.box(14, -93.5, 4.4, 26, 14, 1.2, '#b9947a', { rib: 0.5 }); for (const x of [3, 14, 25]) k.box(x, -99, 0, 1.4, 1.4, 4.4, '#a98268') }); const r = dice(5); for (let i = 0; i < 150; i++) { const x = 24 + r() * 150, y = 30 + r() * 180; if (Math.hypot(x - 58, y) > 28) plants.push([['sage', 'mesquite', 'saguaro', 'prickly', 'sage'][i % 5], x, y, [0.8, 2.2, 0.9, 0.8, 1][i % 5]]) } for (let i = 0; i < 18; i++) plants.push([i % 4 ? 'agave' : 'date', 58 + Math.cos(i * 0.35) * (17 + (i % 3)), Math.sin(i * 0.35) * (18 + (i % 2) * 2), i % 4 ? 0.8 : 2.2]) },
  },
  // INNSiDE: a dark bronze tower whose pierced metal skirt flares out at the street, and a tall arch beside the rooftop pool
  '7cced6bf': {
    note: 'Tower, pierced skirt and rooftop arch from photos; the restaurant from Meliá’s. Lobby, gym and meeting floors are guesses.', trees: { broad: 4, palm: 2, fig: 1 }, open: 11,
    look: [{ wall: '#5a4b42', glass: '#2f3a42', cell: [2.2, 3.47], pane: [0.2, 0.8, 0.12, 0.9], base: 0, roof: '#b9b3a6', para: 1.4, fin: [2.2, 0.35, '#6e5b4e'], flare: [38, 3.6, '#6a5648'] }],
    rooms: {
      '5b5c1b62': { type: 'restaurant', at: [-4.9, -1.2], turn: 26, w: 30, d: 14.5, ...HOTEL, sides: 'gggg', floor: '#ddd6c8', plank: 0.5, face: '#c79a4a|brass', top: '#f3f0ea|marble', bench: '#c9c4b8', seat: '#e9e7e1', seat2: '#d5cfc3', wood: '#efece4|marble', lights: '#e2b45a|brass', chairs: 'chair_shell', base: 'tulip', mural: 'city', lamp: 'globe' },
      '40a53ce2': { type: 'gym', at: [-4.9, -1.2], turn: 26, w: 24, d: 14, floor: '#8f8a80', walls: '#e6e2d8', accent: '#d8a23a', sides: 'gwgw' },
      'cd600d9c': { type: 'lobby', at: [-4.9, -1.2], turn: 26, w: 25, d: 14.5, ...HOTEL, floor: '#cbb79a', plank: 0.25, walls: '#bcd3cd', desk: '#efece4|marble', feature: '#9cc3bb', sofa: '#4d565c', seat: '#bf3526|cloth', seat2: '#dcae2f|cloth', rug: '#e9e4d8', rugEdge: '#4d565c', arms: 'arm_tub', mural: 'city', scatter: ['#dcae2f', '#bf3526'], hang: 'globe' },
      '3c66a8b1': { type: 'lobby', at: [-4.9, -1.2], turn: 26, w: 18, d: 13, ...HOTEL, floor: '#b3aca0', plank: 0.9, walls: '#6a5648', desk: '#efece4', feature: '#8d6a4a', sofa: '#e6e0d3', seat: '#a88a6a', seat2: '#a88a6a', rug: '#d9d2c4', rugEdge: '#6a5648', mural: 'city', arms: 'arm_open' },
      '8df20a53': { type: 'meeting', at: [-4.9, -1.2], turn: 26, w: 15, d: 9, ...HOTEL, floor: '#74787a|carpet', plank: 0, seat: '#232528', wood: '#a9794f', rug: '#77838a', rugEdge: '#5d676d', mural: 'face' },
    },
    extra(k, { plants, basins }) {
      const p = (a, b) => [-4.9 + a * Math.cos(26 * RAD) - b * Math.sin(26 * RAD), -1.2 + a * Math.sin(26 * RAD) + b * Math.cos(26 * RAD)], r = 26 * RAD, y = 118.1
      k.box(...p(4, -5.4), y, 25, 4.6, 0.5, '#e9e4d8', { r }); basins.push([[p(-8, -7.25), p(16, -7.25), p(16, -3.55), p(-8, -3.55)], y + 0.5]); for (let i = 0; i < 18; i++) for (const s of [0, 1]) { const a0 = (i / 18) * 3.1416, a1 = ((i + 1) / 18) * 3.1416, q = (t, R) => [...p(-13.5 + Math.cos(t) * R, -3 + s * 2.4), y + 9 + Math.sin(t) * R]; k.to.quad(q(a0, 3), q(a1, 3), q(a1, 4.1), q(a0, 4.1), '#c98a4e') } for (const s of [-3.55, 3.55]) k.box(...p(-13.5 + s, -1.8), y, 1.1, 2.4, 9, '#c98a4e', { r }); for (let i = 0; i < 8; i++) k.box(...p(-6 + i * 2.4, -1.4), y + 0.1, 0.7, 1.7, 0.3, '#f3efe6', { r }); k.box(...p(9, 4.4), y, 15, 6, 3.4, '#5a4b42', { r })
      label(k, 'INNSiDE', p(9, -9.1), [0.44, -0.9], 30, 9, 1.9, '#f6e6c8', null); k.outside(() => { k.slab([p(-27, -17), p(27, -17), p(27, -9), p(-27, -9)], 0, 0.06, '#b9b3a6') }); for (let i = 0; i < 9; i++) if (i !== 4) plants.push([i % 2 ? 'palm' : 'broad', ...p(-22 + i * 5.5, -15.5), 1.9]); for (let i = 0; i < 20; i++) plants.push([i % 2 ? 'shrub' : 'bird', ...p(-22 + i * 2.3, -13.6), 0.9])
    },
  },
  '7b6df8e1': {
    note: 'Outline and height are real; stone front from photos. The white-tile salon look is from Blow Bar Co’s photos, its spot on level 2 is a guess.', mix: 'store', trees: { fig: 5, plane: 3, palm: 1, broad: 2 },
    look: [{ wall: STONE, glass: '#4d5a5e', cell: [4.3, 4.2], pane: [0.24, 0.76, 0.14, 0.84], base: 5, shop: [0.05, 0.95, 0.06, 0.7], shopW: 5, roof: '#a7a498', para: 1.6, bands: [5, 29.4, 37.6] }],
    rooms: { '35d1a3db': 'blow', at: [10.4, 22], turn: 95.8, w: 8.5, d: 10 },
    extra(k) { awning(k, [13.6, -7.7], [21.1, 60.4], 4.4, 3, '#4b5552', '#39423f'); awning(k, [-26.8, -14.6], [7, -13.8], 4.4, 3, '#4b5552', '#39423f'); label(k, 'DAVID JONES', [17.4, 26], [0.994, -0.11], 6.2, 13, 1.5, '#1f1f1f', null) },
  },
  // Blow Bar Co Balmain: the small black corner shop, missing from the maps, traced from the aerial and its shopfront photo
  '85d74c02': {
    solar: true,
    note: 'Shop traced from an aerial. Black shopfront and white-tile salon from Blow Bar Co’s photos.', trees: { broad: 4, gum: 3, fig: 1, plane: 2 },
    look: [{ wall: '#33373b', glass: '#7d929a', cell: [3.4, 4], pane: [0.34, 0.66, 0.35, 0.7], base: 0, roof: '#b9bcbc', para: 0.8 }],
    rooms: { '35d1a3db': 'blow', at: [1.55, 5.6], turn: -61.8, w: 5.1, d: 11.1, front: [[-2.35, -0.95, 0.7, 2.6], [-0.7, 0.7, 0, 2.5], [0.95, 2.35, 0.7, 2.6]], frame: '#24282b' },
    extra(k, { plants, film }) { const p = (t, o = 0) => [-5 + 2.6 * t - 0.88 * o, 5.3 - 5.3 * t - 0.48 * o], r = -1.115; awning(k, p(0), p(1), 2.95, 2.2, '#2b2f33', '#24282b'); for (const t of [0.02, 0.98]) k.box(...p(t, 0.08), 0.1, 0.1, 0.1, 2.7, '#24282b', { r }); label(k, 'BLOW BAR CO', p(0.5, 0.1), [-0.88, -0.48], 3.5, 3.4, 0.55, '#fbfaf5', '#24282b'); if (!film?.rooftop) for (let i = 0; i < 8; i++) { const a = [-1.6 + i * 1.05, 7.6 + i * 0.62]; k.box(...a, 5, 0.95, 5, 0.06, '#1f2c44', { r: 0.51 }) } for (const q of [['broad', -5.6, 7.6, 1.9], ['shrub', 4.6, 1.6, 1.4], ['shrub', 6.6, 2.7, 1.2], ['broad', 10.4, 8, 1.9], ['broad', 18.5, 8.6, 2.2], ['fig', 32.5, -24, 2.8], ['gum', 7.5, -39, 3.2], ['fig', 17, -41, 3.8], ['broad', 8, 32, 2.8], ['gum', 48, -21, 3.2], ['palm', 5, -45, 2.4]]) plants.push(q) },
  },
  '9b26edc8': {
    note: 'Row of shops from an aerial. Number 281 sits between 279 and 283 on the map. White-tile salon from Blow Bar Co’s photos.', trees: { broad: 4, gum: 3, norfolk: 1, plane: 2 },
    look: [{ wall: '#ece5d8', glass: '#5f7078', cell: [3.2, 3.2], pane: [0.28, 0.72, 0.22, 0.74], base: 3.7, shop: [0.06, 0.94, 0.12, 0.8], shopW: 5, roof: '#e6e5e0', para: 0.9 }],
    rooms: { '35d1a3db': 'blow', at: [-1.9, -14.6], turn: 102.3, w: 7, d: 11 },
    extra(k, { plants }) { const p = (t) => [0.5 + 11 * t, 1.5 - 50.5 * t]; ['#33413d', '#8c3b2d', '#e9e3d6', '#3d5a70', '#c9a35e', '#33413d'].forEach((c, i) => awning(k, p((i + 0.96) / 6), p((i + 0.04) / 6), 3, 2.4, c)); for (let i = 1; i < 6; i++) k.box(p(i / 6)[0] - 0.5, p(i / 6)[1] - 0.1, 7, 1, 0.3, 1.5, '#ddd5c6', { r: -1.355 }); label(k, 'BLOW BAR CO', p(0.31), [0.977, 0.213], 3.5, 5, 0.7, '#1d1d1d', '#fbfaf5'); for (const p of [['fig', -16, -34.5, 3.8], ['shrub', -20, -22, 1], ['broad', -24, -20, 1.8]]) plants.push(p) },
  },
  // the Novotel at Brighton Le Sands: a white stepped block with balconies on every floor
  '5912456c': {
    note: 'Outline and steps are real; white balconied front and white-tile salon from photos. Which Bay Street shopfront is a guess.', trees: { norfolk: 5, palm: 2, broad: 2 }, stack: true,
    look: [{ wall: '#d6d0c4', glass: '#4d6472', cell: [4.4, 4], pane: [0.06, 0.94, 0.2, 0.78], base: 4, shop: [0.04, 0.96, 0.08, 0.8], shopW: 4.4, roof: '#c9c4b8', para: 1 }, ...Array(4).fill({ wall: '#f4f2ec', glass: '#5c7787', cell: [3.9, 3.4], pane: [0.12, 0.88, 0.04, 0.76], base: 0, roof: '#e2dfd6', para: 1, balcony: ['#ffffff', 1.5, '#f4f2ec'] })],
    rooms: { '35d1a3db': 'blow', at: [14.3, -39.6], turn: -27.4, w: 8, d: 10.4 },
    extra(k, { plants }) { awning(k, [-51.7, -11.2], [24.9, -50.8], 3.5, 2.4, '#5d6b72'); label(k, 'BLOW BAR CO', [12, -44.2], [-0.46, -0.89], 3.9, 5, 0.7, '#1d1d1d', '#fbfaf5'); for (const p of [['norfolk', 20, 24, 2.6], ['norfolk', 26, 10, 2.8], ['norfolk', 31, -4, 2.6], ['palm', 14, 14, 2.2], ['palm', 16, 4, 2.2]]) plants.push(p) },
  },
}
const BLOW = { type: 'salon', floor: '#d6b48c', plank: 0.16, walls: '#f7f6f1', tone: '#23262a', desk: '#fbfaf5', tiles: true, top: '#2a2c2e', seat: '#1f2123', accent: '#d9a6a0', shelf: '#1f2123', frame2: '#1f2123', bench: '#3a3d40', hang: true }
for (const s of Object.values(SPEC)) for (const [k, r] of Object.entries(s.rooms)) if (r === 'blow') { const { [k]: _, ...own } = s.rooms; s.rooms = { [k]: { ...BLOW, ...own } } }

// What the inside of a wall looks like where a building is sliced open: one plain colour, never the outside's windows.
const WITHIN = 'bool within(vec2 p){ bool c = false; for (int i = 0, j = hullN - 1; i < hullN; j = i++) { vec2 a = hull[i], b = hull[j]; if ((a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x) c = !c; } return c; }'
const SOLID = '#a2978a', solid = C(SOLID).toArray().map((x) => x.toFixed(4)).join()
const skin = (s, night, mark, facades) => (sh) => {
  Object.assign(sh.uniforms, { night, ...mark, cell: { value: new THREE.Vector2(...s.cell) }, pane: { value: new THREE.Vector4(...s.pane) }, shop: { value: new THREE.Vector4(...(s.shop || s.pane)) }, low: { value: new THREE.Vector2(s.shopW || 3, s.base || 0) }, glassC: { value: C(s.glass) }, jit: { value: s.jitter || 0 }, rib: { value: s.rib || 0 }, holes: { value: s.holes || 0 }, tall: { value: s.tall || 1e4 } })
  sh.vertexShader = 'attribute vec2 wall; varying vec2 vWall; varying vec3 vAt, vWo;\n' + sh.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nvWall = wall; vAt = position; vWo = (modelMatrix * vec4(transformed, 1.)).xyz;')
  if (facades) sh.fragmentShader = sh.fragmentShader.replace('#include <common>', '#include <common>\n' + facades.pars)
  const n = mark.zA.value.length; sh.fragmentShader = LIP + `varying vec2 vWall; varying vec3 vAt, vWo; uniform vec4 zA[${n}]; uniform vec4 zB[${n}]; uniform vec4 zC[${n}]; uniform float zG[${n}]; uniform vec4 zS[${n}]; uniform vec4 zO[${n}]; uniform vec4 zR[${n * 3}]; uniform vec2 see; uniform float night, jit, rib, holes, tall, own, host; uniform int hullN; uniform vec2 hull[64]; ` + WITHIN + ' uniform vec2 cell, low; uniform vec4 pane, shop; uniform vec3 glassC; float hsh(vec2 p){ return fract(sin(dot(p, vec2(41.3, 289.1))) * 43758.5453); } float band(float a, float b, float x, float w){ return smoothstep(a - w, a + w, x) * (1. - smoothstep(b - w, b + w, x)); }\n' + sh.fragmentShader
    .replace('#include <color_fragment>', `#include <color_fragment>
      vec3 roomLight = vec3(0.), accentLight=vec3(0.); float win = 0., lit = 0., raw = 0.; vec2 w0 = vec2(1.); vec3 bare = diffuseColor.rgb; if (lipped(vWo)) discard; if (host >= 0. && host != own && within(vec2(vAt.x, -vAt.z))) discard;
      if (vWall.x >= 0.) {
        float lo = step(vWall.y, low.y); vec2 cs = mix(cell, vec2(low.x, max(low.y, .1)), lo), q = vec2(vWall.x, mix(vWall.y - low.y, vWall.y, lo)) / cs, id = floor(q), f = fract(q), w = fwidth(q); vec4 b = mix(pane, shop, lo); if (lo < .5 && low.y + cs.y * (id.y + b.w) > tall) b.zw = vec2(9.);  // no windows cut short by the roof
        if (holes > 0.) { q = vWall / vec2(.95, 1.5); q.x += mod(floor(q.y), 2.) * .5; id = floor(q); f = abs(fract(q) - .5); w = w0 = fwidth(q); float d = mix(.8, .1, smoothstep(6., holes, vWall.y)); win = step(hsh(id), d) * (1. - smoothstep(.3 - w.x, .3 + w.x, f.x * .8 + f.y * .62)); win = mix(win, d * .35, smoothstep(.35, .8, w.x)); lit = step(hsh(id), d); }
        else { float j = (hsh(id + 3.7) - .5) * jit * (1. - lo); b.xy += vec2(j, j * .4 + abs(j) * .5); win = band(b.x, b.y, f.x, w.x) * band(b.z, b.w, f.y, w.y); float mull = 1. - band(.485, .515, (f.x - b.x) / max(.01, b.y - b.x), w.x * 1.5) * .8; raw = max(w.x, w.y) < .4 ? win : 0.; win *= mull; win = mix(win, (b.y - b.x) * (b.w - b.z), smoothstep(.3, .75, max(w.x, w.y))); lit = lo > .5 ? 1. : step(.6, hsh(id)); }
        vec3 gl = glassC * (.8 + .45 * f.y + .22 * hsh(id + 9.)); diffuseColor.rgb = mix(diffuseColor.rgb * (1. - rib * .1 * step(.5, fract(vWall.x * 1.7)) * (1. - smoothstep(.3, .7, fwidth(vWall.x * 1.7)))), gl, win);
        ${facades?.hotel || ''}
      }
      // pierced metal really is, and the wall is open behind every glass side of a room that's showing
      if (holes > 0. && win > .6 && max(w0.x, w0.y) < .3) discard;
      for (int i = 0; i < ${n}; i++) if (dot(zO[i], vec4(1.)) > 0. && vAt.y > zB[i].z + .12 && vAt.y < zB[i].z + 2.86) {
        vec2 d = vec2(vAt.x, -vAt.z) - zA[i].xy, s = vec2(dot(d, zB[i].xy), dot(d, vec2(-zB[i].y, zB[i].x))), h = zA[i].zw, k = h - .12; vec4 far = vec4(-h.y - s.y, s.x - h.x, s.y - h.y, -h.x - s.x), near = step(vec4(-.4), far) * step(far, vec4(1.1)) * zO[i];
        if (max(near.x, near.z) * step(abs(s.x), k.x) + max(near.y, near.w) * step(abs(s.y), k.y) > 0.) discard;
      }
      // real openings: the open floor's windows, and those in front of a zone's room, with its door
      if (vWall.x >= 0. && raw > .5 && own == host && vAt.y > see.x - .4 && vAt.y < see.y) { if (vAt.y > see.x) discard; win = raw = 0.; diffuseColor.rgb = bare; }
      for (int i = 0; i < ${n}; i++) if (zS[i].y > zS[i].x) {
        vec2 d = vec2(vAt.x, -vAt.z) - zA[i].xy, s = vec2(dot(d, zB[i].xy), dot(d, vec2(-zB[i].y, zB[i].x))), q = abs(s);
        if (q.x < zA[i].z + 1. && s.y > -zA[i].w && q.y < zA[i].w + 1. && vAt.y > zB[i].z && vAt.y < zB[i].w) { win = raw = 0.; diffuseColor.rgb = bare; }  // no windows where the room has a plain wall
        if (q.x > zA[i].z + (zS[i].z > zS[i].w ? 3. : 1.) || q.y > zA[i].w + 1. || vWall.x < zS[i].x || vWall.x > zS[i].y) continue;
        if (zS[i].z > zS[i].w) { win = raw = 0.; diffuseColor.rgb = bare; } else if (raw > .5 && vAt.y > zS[i].z - .4 && vAt.y < zS[i].w) { if (vAt.y > zS[i].z) discard; win = raw = 0.; diffuseColor.rgb = bare; }
        for (int j = 0; j < 3; j++) { vec4 o = zR[i * 3 + j]; if (vWall.x > o.x && vWall.x < o.y && vAt.y > o.z && vAt.y < o.w) discard; }
      }
      if (!gl_FrontFacing) { diffuseColor.rgb = holes > 0. ? bare * .7 : vec3(${solid}); win = raw = lit = 0.; }  // its inner side: plain, but open wherever there's a window
      // a zone's own stretch of wall: as wide as its room, from its floor to its ceiling
      vec3 glowC = vec3(0.);
      for (int i = 0; i < ${n}; i++) if (zC[i].w > 0. && vWall.x >= 0. && gl_FrontFacing) {
        vec2 d = vec2(vAt.x, -vAt.z) - zA[i].xy, q = abs(vec2(dot(d, zB[i].xy), dot(d, vec2(-zB[i].y, zB[i].x)))); vec2 h = zA[i].zw; float w = fwidth(vAt.y) + .001;
        float side = q.x < h.x && q.y < h.y + zG[i] ? (q.y > h.y - .8 ? h.x - q.x : min(h.x - q.x, h.y - q.y)) : q.y < h.y && q.x < h.x + zG[i] ? h.y - q.y : -1.;
        float e = min(side, min(vAt.y - zB[i].z, zB[i].w - vAt.y)); if (e < 0.) continue;
        float rim = 1. - smoothstep(.12, .12 + w * 1.5 + .03, e); diffuseColor.rgb = mix(diffuseColor.rgb, zC[i].rgb, (.3 + .7 * rim) * min(1., zC[i].w * 1.4)); glowC += zC[i].rgb * (win * .55 + rim * .6 + .1) * zC[i].w;
      }`)
    .replace('#include <roughnessmap_fragment>', '#include <roughnessmap_fragment>\nroughnessFactor = mix(roughnessFactor, .28, win);')
    .replace('#include <emissivemap_fragment>', '#include <emissivemap_fragment>\ntotalEmissiveRadiance += glowC + win * ' + (facades ? 'roomLight + accentLight;' : 'vec3(1., .7, .36) * lit * night * .95;'))
}

// a flat picture-frame, `t` metres thick, around a w by d room
function frame(w, d, t) { const q = (x, y) => [new THREE.Vector2(-x, -y), new THREE.Vector2(x, -y), new THREE.Vector2(x, y), new THREE.Vector2(-x, y)], s = new THREE.Shape(q(w / 2, d / 2)); s.holes.push(new THREE.Path(q(w / 2 - t, d / 2 - t))); return new THREE.ShapeGeometry(s).rotateX(-Math.PI / 2) }

// the same round a room of any shape
const framed = (ring, t) => { const s = shapeOf(ring); s.holes.push(new THREE.Path(inset(ring, t).map((p) => new THREE.Vector2(...p)))); return new THREE.ShapeGeometry(s).rotateX(-Math.PI / 2) }

// whether you could walk in at u along a room's front: nothing standing in the first 70 cm
export const wayIn = (solids, u, d) => !solids.some(([x, y, r, w, l, lo, hi]) => { if (hi < 0.15 || lo > 1.9) return false; const c = Math.cos(r), n = Math.sin(r); for (let i = -2; i <= 2; i++) for (let j = 0; j <= 2; j++) { const a = u + i * 0.2 - x, b = -d / 2 + 0.3 + j * 0.2 - y; if (Math.abs(a * c + b * n) < w / 2 && Math.abs(-a * n + b * c) < l / 2) return true } return false })
// how far a room's nearest side is from the outer wall, looking straight out of that side
export function gaps(r, ring) {
  const c = Math.cos(r.turn * RAD), n = Math.sin(r.turn * RAD)
  return [[0, -1, r.d / 2], [1, 0, r.w / 2], [0, 1, r.d / 2], [-1, 0, r.w / 2]].map(([a, b, h]) => { let best = 99; const dx = a * c - b * n, dy = a * n + b * c; ring.forEach((p, i) => { const q = ring[(i + 1) % ring.length], ex = q[0] - p[0], ey = q[1] - p[1], det = dx * ey - dy * ex; if (Math.abs(det) < 1e-6) return; const px = p[0] - r.at[0], py = p[1] - r.at[1], t = (px * ey - py * ex) / det, u = (px * dy - py * dx) / det; if (t > 0 && u >= 0 && u <= 1) best = Math.min(best, t - h) }); return Math.max(0, best) })  // front, right, back, left
}
export const gap = (r, ring) => Math.min(...gaps(r, ring))

// Sills never start lower than the height the nearest walls drop to.
// The row of windows a floor looks out of, from the same pattern the building's outside is drawn with: how high it starts and ends, how wide each bay is and where the glass sits in it.
export function rowOf(L, y0, y, most) {
  const R = [], base = L.base || 0, q = L.shop || L.pane, tall = L.tall || 1e4; if (base) R.push([q[2] * base, q[3] * base, L.shopW || 3, q[0], q[1]]); for (let k = 0; k < 200 && y0 + base + L.cell[1] * k < y + most && base + L.cell[1] * (k + L.pane[3]) <= tall; k++) R.push([base + L.cell[1] * (k + L.pane[2]), base + L.cell[1] * (k + L.pane[3]), L.cell[0], L.pane[0], L.pane[1]])
  const over = (r) => Math.min(y0 + r[1], y + 2.6) - Math.max(y0 + r[0], y + 0.2), r = R.sort((a, b) => over(b) - over(a))[0]; if (!r || over(r) < 0.3) return null
  return { lo: Math.max(y0 + r[0], y + 0.36), hi: Math.min(y0 + r[1], y + most), w: r[2], a: r[3], b: r[4] }
}
// where the glass is along one side of a building, between x0 and x1 metres from its corner; s: how far round the building that corner is
export function bays(row, s, x0, x1) { const out = []; for (let k = Math.floor((s + x0) / row.w); k * row.w - s < x1; k++) { const a = Math.max(x0 + 0.06, (k + row.a) * row.w - s), b = Math.min(x1 - 0.06, (k + row.b) * row.w - s); if (b - a > 0.3) out.push([a, b]) } return out }
const sidesOf = (ring) => { let s = 0; return ring.map((a, i) => { const b = ring[(i + 1) % ring.length], len = Math.hypot(b[0] - a[0], b[1] - a[1]), e = { a, b, len, s, t: [(b[0] - a[0]) / len, (b[1] - a[1]) / len] }; s += len; return e }) }
// A stretch of outer wall with the building's real windows in it. The wall is 28 cm thick and just inside the drawn outside.
function outer(k, e, x0, x1, holes, H, col) { const at = (x) => [e.a[0] + e.t[0] * x - e.t[1] * 0.16, e.a[1] + e.t[1] * x + e.t[0] * 0.16], p = Math.max(0.02, x0), q = Math.min(e.len - 0.02, x1); if (q - p > 0.05) k.wall(...at(p), ...at(q), 0.0, H, col, { t: 0.28, holes: holes.map(([a, b, ...r]) => [a - p, b - p, ...r]) }) }

// Squares a room up to the outer wall in front of it and slides it flush, unless it's meant to stand deep inside.
export function snap(r, ring) {
  if (r.out || r.deep) return r
  const c = Math.cos(r.turn * RAD), n = Math.sin(r.turn * RAD); let hit = [99]; ring.forEach((p, i) => { const q = ring[(i + 1) % ring.length], ex = q[0] - p[0], ey = q[1] - p[1], det = n * ey + c * ex; if (Math.abs(det) < 1e-6) return; const px = p[0] - r.at[0], py = p[1] - r.at[1], t = (px * ey - py * ex) / det, u = (-px * c - py * n) / det; if (t > 0 && u >= 0 && u <= 1 && t < hit[0]) hit = [t, p, [ex, ey]] })
  if (!hit[1]) return r
  let a = Math.atan2(hit[2][1], hit[2][0]) / RAD - r.turn; a = ((((a + 90) % 180) + 180) % 180) - 90; if (Math.abs(a) > 20) return r
  const turn = r.turn + a, d = [Math.sin(turn * RAD), -Math.cos(turn * RAD)], off = (hit[1][0] - r.at[0]) * d[0] + (hit[1][1] - r.at[1]) * d[1] - r.d / 2 - 0.3; return { ...r, turn, at: [r.at[0] + d[0] * off, r.at[1] + d[1] * off] }
}

const turned = (r, u, v) => { const c = Math.cos(r.turn * RAD), n = Math.sin(r.turn * RAD); return [r.at[0] + u * c - v * n, r.at[1] + u * n + v * c] }
// How far the ground is opened around a room below street level: up to 8 m a side so the edge never hides the room, stopping short of the neighbours.
function opening(r, buildings) {
  const near = buildings.map((q) => pairs(q.slice(3))).filter((q) => q.some(([x, y]) => Math.hypot(x - r.at[0], y - r.at[1]) < 60)), o = [-r.w / 2 - 1, -r.d / 2 - 1, r.w / 2 + 1, r.d / 2 + 1], free = () => { for (let i = 0; i <= 12; i++) for (const p of [[o[0] + ((o[2] - o[0]) * i) / 12, o[1]], [o[0] + ((o[2] - o[0]) * i) / 12, o[3]], [o[0], o[1] + ((o[3] - o[1]) * i) / 12], [o[2], o[1] + ((o[3] - o[1]) * i) / 12]]) if (near.some((q) => inside(...turned(r, ...p), q))) return false; return true }
  if (free()) for (let i = 0; i < 4; i++) for (let k = 0; k < 4; k++) { o[i] += i < 2 ? -0.5 : 0.5; if (!free()) { o[i] -= i < 2 ? -0.5 : 0.5; break } } return o
}
// how far it is from a room's front to the outer wall
const ahead = (r, ring) => { const c = Math.cos(r.turn * RAD), n = Math.sin(r.turn * RAD); let best = 99; ring.forEach((p, i) => { const q = ring[(i + 1) % ring.length], ex = q[0] - p[0], ey = q[1] - p[1], det = n * ey + c * ex; if (Math.abs(det) < 1e-6) return; const px = p[0] - r.at[0], py = p[1] - r.at[1], t = (px * ey - py * ex) / det, u = (-px * c - py * n) / det; if (t > 0 && u >= 0 && u <= 1) best = Math.min(best, t - r.d / 2) }); return best }
// whether two rooms on a floor overlap
const local = (r, x, y) => { const c = Math.cos(r.turn * RAD), n = Math.sin(r.turn * RAD), a = x - r.at[0], b = y - r.at[1]; return [a * c + b * n, -a * n + b * c] }
export const clash = (p, q) => [[p, q], [q, p]].some(([a, b]) => { const c = Math.cos(a.turn * RAD), n = Math.sin(a.turn * RAD); for (let i = -4; i <= 4; i++) for (let j = -4; j <= 4; j++) { const u = (i * a.w) / 8, v = (j * a.d) / 8, [x, y] = local(b, a.at[0] + u * c - v * n, a.at[1] + u * n + v * c); if (Math.abs(x) < b.w / 2 + 0.1 && Math.abs(y) < b.d / 2 + 0.1) return true } return false })
const thin = (r, most) => { if (r.length <= most) return r; const k = r.length / most; return Array.from({ length: most }, (_, i) => r[Math.floor(i * k)]) }
// a plain shopfront for a venue nobody has drawn: an awning and its name over the door
const front = (k, a, b, look, name) => { const L = Math.hypot(b[0] - a[0], b[1] - a[1]), n = [(b[1] - a[1]) / L, -(b[0] - a[0]) / L], y = look.base || 3.8, w = Math.min(L * 0.7, name.length * 0.5 + 2), p = (t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]; awning(k, p(0.5 - w / L / 2), p(0.5 + w / L / 2), Math.max(2.6, y - 0.7), 1.8, look.glass); label(k, name.toUpperCase(), p(0.5), n, Math.max(3.1, y + 0.1), w, 0.7, '#1f2326', '#f6f2e8') }

// How high each storey is. A low building's are fitted to its wall, so there's never half a row of windows under the roof.
// Towers keep the height they were measured at, and any part storey left over is blank.
export function storeys(L, h, y0, ruled) {
  const base = L.base || 0, tall = h - y0 + 0.05, H = h - y0 - base, n = H / L.cell[1]
  return H > 1.5 && (ruled || n < 3.6) && Math.abs(n - Math.round(n)) > 0.08 ? { ...L, tall, cell: [L.cell[0], H / Math.max(1, Math.round(n))] } : { ...L, tall }
}

// A venue can bring its own description as m.venue, in the same form as the entries above. One with neither builds itself by rule from its map outline and its zones' names.
export function dress(m, G, scene, keep, night, air, ruled, film) {
  const known = !ruled && (m.venue || SPEC[m.id.slice(0, 8)]), s = known || auto(m), roomOf = (z) => s.rooms[z.zone] || s.rooms[z.profile?.slice(0, 8)]
  const g = new THREE.Group(); g.position.y = G; scene.add(g)
  const parts = m.hero.map((h, i) => ({ h: s.h && !i ? s.h : h.h, floors: h.floors, ring: i ? inset(ccw(pairs(h.ring)), 0.03 * i) : ccw(s.ring || pairs(h.ring)), holes: i || !s.ring ? h.holes.map(pairs) : [], y0: s.starts?.[i] ?? (s.stack && i ? m.hero[i - 1].h : 0), look: s.look[i] || s.look.at(-1) })).map((p) => ({ ...p, look: storeys(p.look, p.h, p.y0, !known) })), top = Math.max(...parts.map((p) => p.h)), HIGH = top + 24
  const plane = new THREE.Plane(new THREE.Vector3(0, -1, 0), G + HIGH), cutMat = (o) => keep(new THREE.MeshStandardMaterial({ roughness: 0.85, side: THREE.DoubleSide, clippingPlanes: [plane], clipShadows: true, vertexColors: true, ...o })), put = (geo, mat, to = g, cast = true) => { const o = new THREE.Mesh(keep(geo), mat); o.castShadow = cast; o.receiveShadow = true; if (mat && !mat.transparent) o.renderOrder = 2; to.add(o); return o }
  // Vector4 defaults w to one. An uninitialised outdoor room would cut a
  // door-height gap all the way around the building. Start every side closed.
  const k = new Kit([]), rnd = dice(11), plants = [], six = (f) => ({ value: Array.from({ length: Math.max(1, m.zones.length) }, f) }), mark = { ...lipOf(air), zA: six(() => new THREE.Vector4(0, 0, 0, 0)), zB: six(() => new THREE.Vector4(0, 0, 0, 0)), zC: six(() => new THREE.Vector4(0, 0, 0, 0)), zG: six(() => 0), zS: six(() => new THREE.Vector4(0, 0, 0, 0)), zO: six(() => new THREE.Vector4(0, 0, 0, 0)), zR: { value: Array.from({ length: Math.max(1, m.zones.length) * 3 }, () => new THREE.Vector4()) }, see: { value: new THREE.Vector2(1, 0) }, host: { value: -1 }, hullN: { value: 0 }, hull: { value: Array.from({ length: 64 }, () => new THREE.Vector2()) } }
  // walls cleared out of the open floor mustn't leave their shadows behind
  const ghost = (own) => { const mt = keep(new THREE.MeshDepthMaterial({ depthPacking: THREE.RGBADepthPacking })); mt.onBeforeCompile = (sh) => { Object.assign(sh.uniforms, { ...mark, own }); sh.vertexShader = 'varying vec3 vAt;\n' + sh.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nvAt = position;'); sh.fragmentShader = 'varying vec3 vAt; uniform float own, host; uniform int hullN; uniform vec2 hull[64]; ' + WITHIN + '\n' + sh.fragmentShader.replace('#include <clipping_planes_fragment>', '#include <clipping_planes_fragment>\nif (host >= 0. && host != own && within(vec2(vAt.x, -vAt.z))) discard;') }; return mt }
  // rooms up on a roof, which rooftop machinery keeps clear of
  const decks = m.zones.filter((z) => z.floor > 0 && roomOf(z) && !roomOf(z).out).map((z) => ({ f: z.floor, r: roomOf(z) })), busy = (x, y, p) => decks.some(({ f, r }) => { if (f < p.floors) return false; const q = snap(r, p.ring), c = Math.cos(q.turn * RAD), n = Math.sin(q.turn * RAD), dx = x - q.at[0], dy = y - q.at[1]; return Math.abs(dx * c + dy * n) < q.w / 2 + 5 && Math.abs(-dx * n + dy * c) < q.d / 2 + 5 })
  for (const p of s.own ? [] : parts) {
    const L = p.look, B = new Blocks(), roof = new Blocks(), fh = L.cell[1], fl = L.flare; B.walls(p.ring, p.y0, p.h + (L.para || 0), 1); for (const h of p.holes) B.walls(ccw(h).reverse(), p.y0, p.h, 1)
    const wm = cutMat({ color: L.wall }); const own = { value: parts.indexOf(p) }; wm.onBeforeCompile = skin(L, night, { ...mark, own }, film?.facades); put(B.geometry(), wm).customDepthMaterial = ghost(own); roof.cap(p.ring, p.h, 1, p.holes); const finish = cutMat({ color: L.roof }); if (film) finish.onBeforeCompile = film.roof; put(roof.geometry(), finish);
    const edges = p.ring.map((a, i) => { const b = p.ring[(i + 1) % p.ring.length], len = Math.hypot(b[0] - a[0], b[1] - a[1]); return { a, b, len, n: [(b[1] - a[1]) / len, -(b[0] - a[0]) / len], r: Math.atan2(b[1] - a[1], b[0] - a[0]) } }).filter((e) => e.len > 0.6)
    const on = (e, t, o) => [e.a[0] + (e.b[0] - e.a[0]) * t + e.n[0] * o, e.a[1] + (e.b[1] - e.a[1]) * t + e.n[1] * o]
    // coping, bands, fins, crown and balconies stand out from the wall
    for (const e of edges) {
      k.box(...on(e, 0.5, 0), p.h + (L.para || 0), e.len + 0.4, 0.5, 0.18, L.wall, { r: e.r }); for (const y of L.bands || []) k.box(...on(e, 0.5, 0.3), y, e.len + 0.9, 0.9, 0.55, L.wall, { r: e.r })
      if (L.fin) for (let i = 1, c = Math.round(e.len / L.fin[0]); i < c; i++) k.box(...on(e, i / c, L.fin[1] / 2), p.y0 + (L.base || (fl ? fl[0] - 6 : 0)), 0.14, L.fin[1], p.h - p.y0 - (L.base || (fl ? fl[0] - 6 : 0)), L.fin[2], { r: e.r })
      if (L.crown) { const [c, h, out = 0.5] = L.crown; k.box(...on(e, 0.5, out / 2), p.h + (L.para || 0), e.len + out * 2, out + 0.4, 0.4, c, { r: e.r }); for (let i = 0, q = Math.round(e.len / 1.5); i <= q; i++) k.box(...on(e, i / q, out * 0.6), p.h - h, 0.18, out * 0.8, h + (L.para || 0), c, { r: e.r }) }
      if (L.balcony && e.len > 5) { const [c, out, wall] = L.balcony, n = Math.floor(e.len / L.cell[0]); for (let y = p.y0 + (p.y0 ? 0 : fh); y < p.h - 1; y += fh) { k.box(...on(e, 0.5, out / 2), y - 0.12, e.len - 0.6, out, 0.24, c, { r: e.r }); k.box(...on(e, 0.5, out - 0.05), y + 0.12, e.len - 0.6, 0.09, 0.85, c, { r: e.r }); for (let i = 0; i <= n; i++) k.box(...on(e, (0.3 + (i * (e.len - 0.6)) / n) / e.len, out / 2 - 0.03), y, 0.16, out - 0.08, fh - 0.2, wall, { r: e.r }) } }
    }
    if (fl) { const F = new Blocks(); F.walls(inset(p.ring, -fl[1]), 0, fl[0] * 0.45, 1, 0, inset(p.ring, -fl[1] * 0.42)); F.walls(inset(p.ring, -fl[1] * 0.42), fl[0] * 0.45, fl[0], 1, fl[0] * 0.45, inset(p.ring, -0.5)); for (let i = 0; i < F.w.length / 2; i++) F.w[i * 2 + 1] = F.p[i * 3 + 1]; const fm = cutMat({ color: fl[2] }); fm.onBeforeCompile = skin({ ...L, holes: fl[0] }, night, { ...mark, own }, film?.facades); put(F.geometry(), fm).customDepthMaterial = ghost(own) }
    // Balcony resorts and stepped towers have their own roof layouts.
    if (s.stack || L.balcony || fl) continue
    if (film?.rooftop) {
      film.rooftop(k,p,edges,parts,busy,s.solar && p === parts[0])
      continue
    }
    const X = p.ring.map((q) => q[0]), Y = p.ring.map((q) => q[1]), later = parts.slice(parts.indexOf(p) + 1), safe = inset(p.ring, 2.5), lowest = m.zones.some((z) => z.floor > 0 && Math.abs(z.floor * fh - p.h) < fh / 2) ? 1.5 : 9; for (let i = 0, made = 0, set = []; i < 90 && made < Math.min(14, Math.abs(X.length + (Math.max(...X) - Math.min(...X)) / 4)); i++) { const x = Math.min(...X) + rnd() * (Math.max(...X) - Math.min(...X)), y = Math.min(...Y) + rnd() * (Math.max(...Y) - Math.min(...Y)), w = 1.2 + rnd() * (top > 30 ? 5 : 1.6), d = 1.2 + rnd() * (top > 30 ? 4 : 1.2); if (![[-1, -1], [1, -1], [1, 1], [-1, 1]].every(([a, b]) => inside(x + (a * w) / 2, y + (b * d) / 2, safe)) || busy(x, y, p) || set.some(([a, b, r]) => Math.hypot(x - a, y - b) < r + Math.hypot(w, d) / 2 + 0.3) || later.some((q) => inside(x, y, inset(q.ring, -4)))) continue; made++; set.push([x, y, Math.hypot(w, d) / 2]); k.box(x, y, p.h, w, d, Math.min(lowest, 0.7 + rnd() * (top > 30 ? 2.2 : 0.7)), ['#c9c6bc', '#b5b3aa', '#dcd9cf'][i % 3], { r: edges[0].r, rib: 0.3 }) }
  }
  const basins = []; s.extra?.(k, { plants, basins, front, film })  // basins: pools up on a roof
  // pools: a pale edge and water that glows a little after dark
  const pools = m.area.pool.map((r) => ccw(pairs(r[0]))).filter((r) => r.every(([x, y]) => Math.hypot(x - m.centre[0], y - m.centre[1]) < 170)), wet = []
  film?.exterior(k, m, parts, plants, pools)
  k.outside(() => { for (const r of pools) { const o = inset(r, -0.7); k.slab(o, -0.5, 0.1, film ? '#928479|concrete' : '#efe9da'); wet.push([r, flatten(new THREE.ExtrudeGeometry(shapeOf(r), { depth: 0.02, bevelEnabled: false }), 0.1)]) } })
  wet.forEach(([r, w]) => put(w, keep(pool(r, air, night, air.sky)), g, false)); basins.forEach(([r, y]) => { const mt = keep(pool(r, air, night, air.sky)); mt.clippingPlanes = [plane]; put(flatten(new THREE.ExtrudeGeometry(shapeOf(r), { depth: 0.02, bevelEnabled: false }), y), mt, g, false) })
  const made = [mount(k, g, plane, keep, air, SOLID, true)]
  // A building drawn wall by wall (own) stands in the frame of its street front. Its shell is sliced like everything else; what's outside in the open isn't.
  const yards = [], shell = s.own && (() => { const { at, turn, cuts } = s.own, o = new THREE.Group(), put = (cuts, draw) => { const q = new Kit(cuts); draw(q, film); const it = mount(q, o, plane, keep, air, SOLID, true); made.push(it); yards.push({ kit: q, at, turn: turn * RAD }); return it }; o.position.set(at[0], 0, -at[1]); o.rotation.y = turn * RAD; g.add(o); const it = put(cuts, s.own.shell); put([], s.own.yard); return { it, cuts } })()
  // Lids: every other part of the building the cut goes through is filled in, except where it overlaps the open floor.
  const fill = () => { const mt = keep(new THREE.MeshStandardMaterial({ color: SOLID, roughness: 1, side: THREE.DoubleSide })); return mt }, lids = (s.own ? [] : parts).map((p, i) => { const B = new Blocks(), mt = fill(); B.cap(p.ring, 0, 1, p.holes); mt.onBeforeCompile = (sh) => { Object.assign(sh.uniforms, mark); sh.vertexShader = 'varying vec3 vAt;\n' + sh.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nvAt = position;'); sh.fragmentShader = 'varying vec3 vAt; uniform int hullN; uniform vec2 hull[64]; ' + WITHIN + '\n' + sh.fragmentShader.replace('#include <color_fragment>', '#include <color_fragment>\nif (hullN > 0 && within(vec2(vAt.x, -vAt.z))) discard;') }; const o = put(B.geometry(), mt, g, false); o.visible = false; return { o, p, i } })
  for (const [q, y0, y1] of k.posts) { const B = new Blocks(); B.cap(q, 0, 1); const o = put(B.geometry(), fill(), g, false); o.visible = false; lids.push({ o, p: { y0, h: y1 }, i: -2 }) }
  // how far a flared skirt stands out at height y
  const skirt = ([h, w], y) => (y < h * 0.45 ? w * (1 - 0.58 * (y / (h * 0.45))) : w * 0.42 + (0.5 - w * 0.42) * ((y - h * 0.45) / (h * 0.55)))

  // each zone's room, plus the floor of the building it stands on
  // one pair of lamps, moved to whichever room is open: were each room to bring its own, every surface would have to be prepared again whenever one opened
  const lamps = [-0.225, 0.225].map(() => { const l = new THREE.PointLight('#ffdcb4', 0, 26, 1.5); g.add(l); return l })
  const rooms = {}, tower = parts.find((p) => p.floors >= 30) || parts[0]
  const FRAME = '#3d3a36', INNER = '#e9e2d5', eyes = (q) => (q ? [q.lo, q.hi] : [1, 0])
  for (const [n, z] of m.zones.entries()) {
    if (!roomOf(z)) continue
    const host = tower.floors >= 30 && z.floor > 6 ? tower : parts[0], r = { ...snap(roomOf(z), host.ring) }, fh = host.h / host.floors, y = r.out ? 0.04 : z.floor * fh + 0.06
    film?.design(r, m, z)
    if (!r.out) r.shut = gaps(r, host.ring).map((g, i) => z.floor < 0 || (i > 0 && g > 0.6))  // glass only where there's something to look out on
    // which side of the building the room looks out of, and its windows and door there. A room that draws its own walls needs none of it
    const look = host.look, most = Math.max(3, fh - 0.3), row = r.draw || r.out || z.floor < 0 || z.floor >= host.floors || (look.flare && y < look.flare[0]) || look.holes ? null : rowOf(look, host.y0, y, most), sides = sidesOf(host.ring); let view = null
    if (row && r.windowInset) { row.a = r.windowInset; row.b = 1 - r.windowInset }
    if (row) { const c = Math.cos(r.turn * RAD), q = Math.sin(r.turn * RAD), at = turned(r, 0, -r.d / 2), e = sides.find((e) => { const dx = at[0] - e.a[0], dy = at[1] - e.a[1], x = dx * e.t[0] + dy * e.t[1], v = -dx * e.t[1] + dy * e.t[0]; return e.t[0] * c + e.t[1] * q > 0.999 && Math.abs(v - 0.3) < 0.12 && x > 0 && x < e.len })
      if (e) { const mid = (at[0] - e.a[0]) * e.t[0] + (at[1] - e.a[1]) * e.t[1], x0 = Math.max(0, mid - r.w / 2), x1 = Math.min(e.len, mid + r.w / 2), lo = row.lo - y, hi = row.hi - y; let H = Math.max(3, hi + 0.15), holes, rects = []
        if (r.front) { r.door = r.front.filter((q) => !q[2]).map((q) => (q[0] + q[1]) / 2)[0]; holes = r.front.map(([a, b, s, h]) => [mid + a, mid + b, s, h, r.frame || FRAME, !s, b - a > 1.6 ? 2 : 1]); { const q = r.front.find((q) => !q[2]); if (q) r.leaf = [q[0], q[1], q[3]] } rects = r.front.map(([a, b, s, h]) => [e.s + mid + a, e.s + mid + b, y + s, y + h]) }
        else { holes = bays(row, e.s, x0, x1).map(([a, b]) => [a, b, lo, hi, r.frame || FRAME, false, 2])
          // at street level the pane nearest the middle that isn't furnished across is the way in; restaurants, bars and gyms leave out whatever would stand in it
          if (z.floor === 0 && holes.length) { const trial = new Kit([1.62]); ROOM[r.type](trial, r.w, r.d, { ...r, glazed: true }); const j = holes.map((h, i) => { const u = (h[0] + h[1]) / 2 - mid; return [Math.abs(u) + (['restaurant', 'bar', 'gym'].includes(r.type) || wayIn(trial.solids, u, r.d) ? 0 : 99), i] }).sort((p, q) => p[0] - q[0])[0][1], [a, b] = holes[j], m0 = (a + b) / 2, h = hi, wide = Math.min(0.62, (b - a) / 2); r.door = m0 - mid; r.leaf = [r.door - wide, r.door + wide, h > 2.75 ? 2.3 : h]; rects = [[e.s + m0 - wide, e.s + m0 + wide, y - 0.03, y + h]]; holes.splice(j, 1, ...[[a, m0 - wide, lo, hi], [m0 - wide, m0 + wide, 0, h], [m0 + wide, b, lo, hi]].filter((q) => q[1] - q[0] > 0.12).map((q) => [...q, r.frame || FRAME, !q[2], 1])) } }
        if (holes.length) { view = { e, bars: r.front || z.floor || hi < 2.75 ? [] : holes.filter((q) => q[2] === 0), x0, x1, holes, H, rects, s: r.front ? [e.s, e.s + e.len, 1, 0] : [e.s + x0 + 0.05, e.s + x1 - 0.05, row.lo, row.hi] }; r.glazed = true; r.H = H } } }
    const box = new THREE.Group(), kit = new Kit(r.out ? [] : [1.62]), H = new Kit([]); box.position.set(r.at[0], y, -r.at[1]); box.rotation.y = r.turn * RAD; g.add(box)
    if (r.out) kit.to = kit.out; if (r.draw) { r.draw(kit, r.w, r.d, r); view = { drawn: true, H: r.H } } else { ROOM[r.type](kit, r.w, r.d, r); film?.furnish(kit, r, m) } if (view && !r.draw) kit.rect(-r.w / 2, -r.d / 2 - 0.27, r.w / 2, r.d / 2, view.H + 0.03, 0.05, '#efeae0'); const it = mount(kit, box, plane, keep, air, !!r.out); made.push(it)
    const a = r.w / 2, b = r.d / 2, line = new THREE.LineLoop(keep(new THREE.BufferGeometry().setFromPoints((r.outline ? inset(r.outline, 0.38) : [[-a, -b], [a, -b], [a, b], [-a, b]]).map(([u, v]) => new THREE.Vector3(u, 0.09, -v)))), keep(new THREE.LineBasicMaterial({ color: '#f0b429', transparent: true, toneMapped: false }))); box.add(line)
    // floor plate and the cut edge of the outer wall
    const deck = new THREE.Group(); g.add(deck)
    if (!r.out) {
      const F = new Blocks(), ring = inset(host.ring, 0.05), cut = y + 1.6, S = [], q = inset(host.ring, r.draw ? 0.35 : 0.32), shell = z.floor >= 0 && !(z.floor >= host.floors); if (z.floor < 0) { F.cap([[-a, -b], [a, -b], [a, b], [-a, b]].map(([u, v]) => turned(r, u, v)), y - 0.05, 1) } else F.cap(ring, y - 0.05, 1, [...host.holes, ...(r.voids || [])]); put(F.geometry(), keep(new THREE.MeshStandardMaterial({ color: z.floor < 0 ? '#8d8272' : '#dbd6ca', roughness: 0.95, side: THREE.DoubleSide, vertexColors: true })), deck, false)
      if (shell) { { const L = [], h = y + (r.draw ? 0.28 : 0.29); host.ring.forEach((A, i) => { const n = (i + 1) % host.ring.length, D = host.ring[n], E = q[i], K = q[n]; L.push(A[0], h, -A[1], D[0], h, -D[1], K[0], h, -K[1], A[0], h, -A[1], K[0], h, -K[1], E[0], h, -E[1]) }); const lg = new THREE.BufferGeometry(); lg.setAttribute('position', new THREE.Float32BufferAttribute(L, 3)); lg.computeVertexNormals(); put(lg, keep(new THREE.MeshStandardMaterial({ color: SOLID, roughness: 1, side: THREE.DoubleSide })), deck, false) } const top = []; for (const p of parts) { const f = p.look.flare; if (f && cut < f[0] && cut > 0) { const R = new Blocks(); R.cap(inset(p.ring, -skirt(f, cut)), cut - 0.01, 1, [p.ring]); top.push(put(R.geometry(), fill(), deck, false)) } } deck.userData.edge = top }
    }
    if (!r.out && z.floor >= 0) { const c = Math.cos(r.turn * RAD), q = Math.sin(r.turn * RAD); mark.zA.value[n].set(...r.at, a, b); mark.zB.value[n].set(c, q, z.floor * fh, (z.floor + 1) * fh); mark.zG.value[n] = gap(r, host.ring) + 0.5 }
    // seen from outside: the room's footprint, drawn through the walls so it can be found from any side
    const rim = Math.max(0.22, Math.min(0.7, tower.h * 0.007)), foot = new THREE.Mesh(keep(r.outline ? framed(r.outline, rim) : frame(r.w, r.d, rim)), keep(new THREE.MeshBasicMaterial({ color: '#f0b429', depthTest: false, depthWrite: false, transparent: true, opacity: 0.8, side: THREE.DoubleSide, toneMapped: false }))), pad = r.out || z.floor < 0 ? new THREE.Mesh(keep(new THREE.PlaneGeometry(r.w, r.d).rotateX(-Math.PI / 2)), keep(new THREE.MeshBasicMaterial({ color: '#f0b429', transparent: true, opacity: 0.3, depthWrite: false, toneMapped: false }))) : null; foot.renderOrder = 6; foot.position.copy(box.position); foot.rotation.copy(box.rotation); g.add(foot); if (pad) { pad.position.y = z.floor < 0 ? -y + 0.12 : 0.12; foot.add(pad); if (z.floor < 0) { foot.position.y = 0.1; pad.position.y = 0.02 } }
    // the wall in front of the room, always there: from outside you look in through it
    let pane = null; if (view && !r.draw) { const k2 = new Kit([1.62]); pane = new THREE.Group(); pane.position.y = y; g.add(pane); outer(k2, view.e, view.x0, view.x1, view.holes, view.H, r.walls && r.walls !== '#e9edec' ? r.walls : INNER); for (const [a, b] of view.bars) { const x = (a + b) / 2, { e } = view; k2.box(e.a[0] + e.t[0] * x - e.t[1] * 0.16, e.a[1] + e.t[1] * x + e.t[0] * 0.16, 2.3, b - a - 0.1, 0.2, 0.08, r.frame || FRAME, { r: Math.atan2(e.t[1], e.t[0]) }) } pane.userData.it = mount(k2, pane, plane, keep, air); made.push(pane.userData.it); view.rects.forEach((q, i) => mark.zR.value[n * 3 + i].set(...q)) }
    box.visible = !!r.out; deck.visible = line.visible = false; let hole = null; if (!r.out && z.floor < 0) { const o = opening(r, m.buildings), w = o[2] - o[0], d = o[3] - o[1], at = turned(r, (o[0] + o[2]) / 2, (o[1] + o[3]) / 2), low = y + 0.25, B = new Blocks(), c = Math.cos(r.turn * RAD), n = Math.sin(r.turn * RAD); hole = new THREE.Group(); hole.visible = false; hole.userData = { at, w, d }; g.add(hole); const earth = keep(new THREE.MeshStandardMaterial({ color: '#b39a78', roughness: 1, side: THREE.BackSide })), none = keep(new THREE.MeshBasicMaterial({ visible: false })), sides = new THREE.Mesh(keep(new THREE.BoxGeometry(w, 0.02 - low + 0.05, d)), [earth, earth, none, none, earth, earth]); sides.position.set(at[0], (low - 0.05 + 0.02) / 2, -at[1]); sides.rotation.y = r.turn * RAD; sides.receiveShadow = true; B.cap([[o[0], o[1]], [o[2], o[1]], [o[2], o[3]], [o[0], o[3]]].map(([u, v]) => turned(r, u, v)), low, 1); const top = new THREE.Mesh(keep(B.geometry()), hatched(keep, SOLID, [[[-a, -b, a, b], [...r.at, c, n]]])); top.receiveShadow = true; hole.add(sides, top) }
    const edges = r.outline?.map((p, i) => { const a = turned(r, ...p), b = turned(r, ...r.outline[(i + 1) % r.outline.length]), L = Math.hypot(b[0] - a[0], b[1] - a[1]), n = [(b[1] - a[1]) / L, -(b[0] - a[0]) / L]; return { a, b, n, h: Math.max(3, (a[0] - r.at[0]) * n[0] + (a[1] - r.at[1]) * n[1]), reach: r.reach?.[i] ?? 0.42, deep: r.inward?.[i] ?? 0.45 } })
    rooms[z.zone] = { z, n, edges, row, view, pane, sides, most, gap: r.out ? 0 : z.floor < 0 ? 0.22 : gap(r, host.ring) + 1.4, host, kit, hole, foot, pad, r, y, box, deck, line, it, cut: r.out ? null : y + 1.62, aim: new THREE.Vector3(r.at[0], G + y + 0.6, -r.at[1]), dist: Math.max(r.w * 1.5, r.d * 2, 15) * (r.out ? 1.15 : 1.08) + 5, angle: r.turn * RAD + 0.42 }
  }
  // the rest of the floor around a room, built the first time that room is opened
  let watch = null; const around = (q) => {
    if (q.more !== undefined) return; q.more = null; q.also = []; if (q.r.draw || q.r.out || q.z.floor < 0 || q.z.floor >= q.host.floors) return
    for (const o of Object.values(rooms)) if (o !== q && !o.r.out && o.host === q.host && o.z.floor === q.z.floor && ![q, ...q.also].some((p) => clash(p.r, o.r))) q.also.push(o)
    const big = q.host.floors > 5 || m.zones.length > 2, mix = s.mix || (big ? (q.z.floor > 3 && q.z.floor < q.host.floors - 2 && !['restaurant', 'bar', 'marble', 'lounge'].includes(q.r.type) ? 'rooms' : 'hotel') : ['pub', 'bar'].includes(q.r.type) ? 'pub' : 'shops'), reach = (o) => { const t = ahead(o.r, o.host.ring); return t < 3 ? t : 0 }
    q.more = infill({ room: q.r, ring: q.host.ring, holes: q.host.holes, y: q.y, cut: q.y + 1.62, mix, taken: q.also.map((o) => ({ ...o.r, gap: reach(o) })), seed: 7 + q.n * 31 + (numberOf(m.id, 5) % 997), group: g, plane, keep, air, solid: SOLID, gap: reach(q) }); made.push(q.more.made); q.more.made.dusk(dark)
    // the rest of this floor's outer wall: real windows where there's a room behind, dark glass against the solid part
    // where a room with its own glass front meets this wall
    const fore = (o, e) => { if (o.view || !o.kit.panes?.[0]) return null; const c = Math.cos(o.r.turn * RAD), n = Math.sin(o.r.turn * RAD), p = turned(o.r, 0, -o.r.d / 2), dx = p[0] - e.a[0], dy = p[1] - e.a[1], x = dx * e.t[0] + dy * e.t[1], v = -dx * e.t[1] + dy * e.t[0]; return e.t[0] * c + e.t[1] * n > 0.999 && Math.abs(v) < 1.1 && x > 0 && x < e.len ? [Math.max(0, x - o.r.w / 2), Math.min(e.len, x + o.r.w / 2)] : null }
    { const k = new Kit([1.62]), H = q.view?.H || 3, group = new THREE.Group(); group.position.y = q.y; q.deck.add(group)
      for (const e of q.sides) {
        const gone = [q, ...q.also].filter((o) => o.view && o.view.e.s === e.s).map((o) => [o.view.x0, o.view.x1]).concat([q, ...q.also].map((o) => fore(o, e)).filter(Boolean)).sort((a, b) => a[0] - b[0]), at = (x) => { const p = [e.a[0] + e.t[0] * x - e.t[1] * 0.75, e.a[1] + e.t[1] * x + e.t[0] * 0.75]; return q.more.clear(...p) && ![q, ...q.also].some((o) => { const [u, v] = local(o.r, ...p); return Math.abs(u) < o.r.w / 2 && Math.abs(v) < o.r.d / 2 }) }; let x = 0
        for (const [a, b] of [...gone, [e.len, e.len]]) { while (a - x > 0.05) { const on = at(x + 0.06); let u = x + 0.06; while (u < a && at(u) === on) u += 0.12; u = Math.min(a, u); outer(k, e, x, u, on && q.row ? bays(q.row, e.s, x, u).map(([p, r]) => [p, r, q.row.lo - q.y, q.row.hi - q.y, FRAME, false, 2]) : [], H, on || !q.row ? INNER : q.host.look.glass); x = u } x = Math.max(x, b) }
      }
      q.walls = mount(k, group, plane, keep, air); made.push(q.walls); q.walls.dusk(dark) }
    watch?.(q, q.more.lots)
  }
  let high = HIGH, want = HIGH, cur = null, dark = 0, whole = false  // whole: walls and ceiling left standing, for a camera inside the room
  const lid = () => lids.forEach(({ o, p, i }) => { o.visible = i !== mark.host.value && mark.host.value >= 0 && high > p.y0 + 0.02 && high < p.h; o.position.y = high - 0.012 }), sink = () => cur?.more?.move(Math.min(high, cur.host.h))
  // the open floor's outline: other parts of the building are cleared out of it
  const clear = () => { const h = cur && cur.cut != null ? cur.host : null; if (h) { const R = thin(inset(h.ring, 0.35), 64); mark.host.value = parts.indexOf(h); mark.hullN.value = R.length; R.forEach(([x, y], i) => mark.hull.value[i].set(x, y)) } else if (high === HIGH) { mark.host.value = -1; mark.hullN.value = 0 } lid() }
  const alone = () => whole && !!cur?.kit.closed  // standing inside a room with solid sides, whatever is next door is left out
  let unlined = false; const settle = () => { clear(); shell?.it.street(!cur); for (const q of Object.values(rooms)) q.pane?.userData.it.street(!cur); shell?.it.caps.forEach((c, i) => { if (c) c.visible = !!cur && !whole && high === want && Math.abs(cur.cut - shell.cuts[i]) < 0.02 }); mark.see.value.set(...(cur && cur.cut != null && mark.host.value >= 0 ? eyes(cur.row) : [1, 0])); for (const q of Object.values(rooms)) { const on = q === cur, seen = on || !!cur?.also?.includes(q), peek = !!q.view && (seen || !cur || q.y < cur.y - 1); if (!q.r.out) { q.box.visible = alone() ? on : seen || peek; mark.zO.value[q.n].set(...(q.box.visible && q.kit.panes || [0, 0, 0, 0])) } if (q.pane) { q.pane.visible = peek; q.pane.userData.it.caps.forEach((c) => { if (c) c.visible = seen && high === want && !whole }); mark.zS.value[q.n].set(...(peek ? q.view.s : [0, 0, 0, 0])) } const flat = high === want && !whole; q.walls?.caps.forEach((c) => { if (c) c.visible = on && flat }); q.more?.show(on && !alone(), flat); q.deck.visible = on; q.line.visible = on && !unlined && !q.hole && !whole; q.deck.userData.edge?.forEach((o) => { o.visible = on && flat }); q.it.caps.forEach((c) => { if (c) c.visible = seen && flat }); if (q.top) q.top.visible = on && whole } lamps.forEach((l, i) => { l.intensity = cur ? (5 + 33 * dark) * (cur.r.out ? 0.45 : whole ? 0.42 : 1) : 0; if (cur) { const [x, y] = turned(cur.r, (i ? 0.225 : -0.225) * cur.r.w, 0); l.position.set(x, cur.y + (cur.r.out ? 4.4 : whole ? 1.95 : 3), -y) } }) }; settle()
  const hits = (x, y, pad) => parts.some((p) => inside(x, y, inset(p.ring, -pad))) || (s.own?.clear || []).some((q) => inside(x, y, inset(q, -pad))) || pools.some((r) => inside(x, y, inset(r, -pad))) || Object.values(rooms).some(({ r }) => { if (!r.out) return false; const c = Math.cos(r.turn * RAD), n = Math.sin(r.turn * RAD), dx = x - r.at[0], dy = y - r.at[1]; return Math.abs(dx * c + dy * n) < r.w / 2 - 2 && Math.abs(-dx * n + dy * c) < r.d / 2 - 2 })
  return {
    lamps, note: s.note, trees: s.trees, marks: s.marks, poles: s.poles, roads: s.roads, clear: s.own?.clear, kerbside: s.kerbside, grow: s.grow, evening: s.evening, yards, lie: s.lie, pools: [...pools.map((q) => [q, 0.12]), ...basins.map(([q, h]) => [q.map((p) => [p[0], p[1]]), h + 0.02])], levels: ['Outside', 'Zone'], rooms, plants, hits, parts, kit: k, set watch(f) { watch = f }, get alone() { return alone() }, ahead: (q) => ahead(q.r, q.host.ring),
    level: [...Object.values(rooms).map(({ r }) => [...r.at, Math.hypot(r.w, r.d) / 2 + 6]), ...Object.values(rooms).filter((q) => q.hole).map((q) => [...q.hole.userData.at, Math.hypot(q.hole.userData.w, q.hole.userData.d) / 2 + 3]), ...parts.flatMap((p) => p.ring.flatMap(([x, y], i) => { const [a, b] = p.ring[(i + 1) % p.ring.length], n = Math.max(1, Math.ceil(Math.hypot(a - x, b - y) / 16)); return Array.from({ length: n }, (_, j) => [x + ((a - x) * j) / n, y + ((b - y) * j) / n, 14]) }))],  // where the ground is made flat
    // lights up a zone's walls (or its patch of ground) while looking at the outside
    mark(zone, color, k, plain, hot = false) { const q = rooms[zone]; if (!q) return; unlined = !!plain; q.line.visible = q === cur && !unlined && !q.hole && !whole; const c = C(color), on = !cur && !plain; if (q.pad) q.pad.visible = !plain && (hot || !q.r.out); mark.zC.value[q.n].set(c.r, c.g, c.b, on ? k : 0); q.foot.visible = on; q.foot.material.color.copy(c); q.foot.material.opacity = 0.25 + k * 0.6; if (q.pad) { q.pad.material.color.copy(c); q.pad.material.opacity = k * (q.r.out ? .079 : .24) } },
    open(zone, now, all) { cur = rooms[zone] || null; whole = !!all && cur?.cut != null; if (cur) around(cur); for (const q of Object.values(rooms)) for (const it of [q.it, q.pane?.userData.it]) it?.within(whole && q === cur); if (whole && !cur.view && !cur.top) { const t = new THREE.Mesh(keep(new THREE.BoxGeometry(cur.r.w + 0.3, 0.06, cur.r.d + 0.3)), keep(new THREE.MeshStandardMaterial({ color: '#efeae0', roughness: 0.95 }))); t.position.y = 3.07; t.castShadow = t.receiveShadow = true; cur.box.add(t); cur.top = t } for (const q of Object.values(rooms)) if (q.hole) q.hole.visible = q === cur; want = cur && cur.cut != null ? (whole ? cur.y + (cur.view?.H || 3) + 0.4 : cur.cut) : HIGH; if (now) high = want; else if (cur && cur.cut != null && high > top + 3) high = top + 3; plane.constant = G + high; settle(); sink() },
    step(dt) { if (high === want) return false; const d = want - high; high = Math.abs(d) < 0.03 ? want : high + d * Math.min(1, dt * 4) + Math.sign(d) * dt * 0.8; if (Math.sign(want - high) !== Math.sign(d)) high = want; plane.constant = G + high; lid(); sink(); if (high === want) settle(); return true },
    dusk(n) { dark = n; made.forEach((x) => x.dusk(n)); settle() },
  }
}
