// Furniture, tableware, food and fittings, modelled once and used by every venue. Each is drawn from photos of the kind of thing the venues really have.
// Metres; x across, y up from what it stands on, z towards whoever it faces. Colours A and B are chosen where it's placed.
import * as THREE from 'three'
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js'
import { MAT, read } from './surface.js'
import { laptop, till, monitor } from './world/devices.js'
import { consoleCase } from './world/cardio.js'
import { axle } from './life/exercise.js'
import { wood } from './world/oldtree.js'

const V = (x, y, z) => new THREE.Vector3(x, y, z), M4 = new THREE.Matrix4(), Q = new THREE.Quaternion(), E = new THREE.Euler(), NM = new THREE.Matrix3(), T1 = V(), PI = Math.PI
// A: takes the first colour given, B the second. A number after it darkens or lightens: 'A.8'
class Mold {
  constructor() { this.parts = { solid: this.bag(), clear: this.bag() }; this.to = this.parts.solid; this.seed = 5 }
  bag() { return { p: [], n: [], c: [], k: [], i: [] } }
  rnd(a = 0, b = 1) { this.seed = (this.seed * 16807) % 2147483647; return a + (this.seed / 2147483647) * (b - a) }
  add(g, col, m) { const b = this.to, at = b.p.length / 3, P = g.attributes.position, N = g.attributes.normal, tint = col[0] === 'A' ? 1 : col[0] === 'B' ? 2 : 0, o = tint ? null : read(col), s = tint ? +(col.slice(1).split('|')[0] || 1) : 1, mat = tint ? -1 : o.m; if (m) NM.getNormalMatrix(m); for (let i = 0; i < P.count; i++) { T1.fromBufferAttribute(P, i); if (m) T1.applyMatrix4(m); b.p.push(T1.x, T1.y, T1.z); T1.fromBufferAttribute(N, i); if (m) T1.applyMatrix3(NM).normalize(); b.n.push(T1.x, T1.y, T1.z); if (tint) b.c.push(s, s, s); else b.c.push(o.c.r, o.c.g, o.c.b); b.k.push(mat, tint) } if (g.index) for (let i = 0; i < g.index.count; i++) b.i.push(at + g.index.getX(i)); else for (let i = 0; i < P.count; i++) b.i.push(at + i); g.dispose(); return this }
  place(x, y, z, { rx = 0, ry = 0, rz = 0, sx = 1, sy = 1, sz = 1 } = {}) { return new THREE.Matrix4().compose(V(x, y, z), Q.setFromEuler(E.set(rx, ry, rz, 'YXZ')).clone(), V(sx, sy, sz)) }
  // a box with soft edges, y its underside
  box(x, y, z, w, h, d, col, o = {}) { const r = Math.min(o.r ?? 0.008, w * 0.48, h * 0.48, d * 0.48); return this.add(r < 0.004 ? new THREE.BoxGeometry(w, h, d) : new RoundedBoxGeometry(w, h, d, o.n || 1, r), col, this.place(x, y + h / 2, z, o)) }
  // turned on a lathe: [radius, height] from the bottom up
  turn(x, y, z, L, col, o = {}) { return this.add(new THREE.LatheGeometry(L.map(([r, h]) => new THREE.Vector2(Math.max(r, 0.0001), h)), o.n || 16), col, this.place(x, y, z, o)) }
  // a bent rod through the points given
  rod(L, r, col, o = {}) { const c = new THREE.CatmullRomCurve3(L.map((p) => V(...p)), false, 'catmullrom', o.bend ?? 0.5); return this.add(new THREE.TubeGeometry(c, o.n || Math.max(2, (L.length - 1) * 4), r, o.k || 6), col) }
  leg(x0, y0, z0, x1, y1, z1, r0, r1, col, n = 7) { const a = V(x0, y0, z0), b = V(x1, y1, z1), d = b.clone().sub(a), g = new THREE.CylinderGeometry(r1, r0, d.length(), n, 1); return this.add(g, col, new THREE.Matrix4().compose(a.add(b).multiplyScalar(0.5), new THREE.Quaternion().setFromUnitVectors(V(0, 1, 0), d.normalize()), V(1, 1, 1))) }
  ball(x, y, z, a, b, c, col, o = {}) { return this.add(new THREE.SphereGeometry(1, o.n || 10, o.m || 7), col, this.place(x, y, z, { ...o, sx: a, sy: b, sz: c })) }
  // something bent round an arc and rounded off: chair backs, tub chairs. a0 to a1 in radians, 0 pointing at the back
  arc(R, a0, a1, y, h, t, col, { n = 12, lean = 0, z = 0, squash = 1, drop = 0, x = 0 } = {}) {
    const S = [[-0.5, 0.06], [-0.5, 0.94], [-0.25, 1], [0.25, 1], [0.5, 0.94], [0.5, 0.06], [0.25, 0], [-0.25, 0]], P = [], I = [], k = S.length
    for (let i = 0; i <= n; i++) { const a = a0 + ((a1 - a0) * i) / n, e = Math.abs((i / n) * 2 - 1), H = h * (1 - drop * e * e); for (const [s, q] of S) { const r = R + s * t + lean * q * h; P.push(x + Math.sin(a) * r, y + q * H, z - Math.cos(a) * r * squash) } }
    for (let i = 0; i < n; i++) for (let j = 0; j < k; j++) { const a = i * k + j, b = i * k + ((j + 1) % k); I.push(a, b, a + k, b, b + k, a + k) } for (const [q, f] of [[0, 1], [n * k, 0]]) for (let j = 1; j < k - 1; j++) I.push(...(f ? [q, q + j + 1, q + j] : [q, q + j, q + j + 1]))
    const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); g.setIndex(I); g.computeVertexNormals(); return this.add(g, col)
  }
  // a stuffed cushion filling the box given
  pad(x, y, z, w, h, d, col, o = {}) { const g = new THREE.SphereGeometry(1, o.n || 20, o.m || 12), p = g.attributes.position, e = o.e || 0.42, f = (v) => Math.sign(v) * Math.abs(v) ** e; for (let i = 0; i < p.count; i++) { const a = p.getX(i), b = p.getY(i), c = p.getZ(i), l = Math.max(Math.hypot(a, c), 1e-6), s = f(l); p.setXYZ(i, (f(a / l) * s) / Math.max(Math.abs(f(a / l)), Math.abs(f(c / l)), 0.72), Math.sign(b) * Math.abs(b) ** 0.6, (f(c / l) * s) / Math.max(Math.abs(f(a / l)), Math.abs(f(c / l)), 0.72)) } g.computeVertexNormals(); return this.add(g, col, this.place(x, y + h / 2, z, { ...o, sx: w / 2, sy: h / 2, sz: d / 2 })) }
  ring(x, y, z, R, r, col, o = {}) { return this.add(new THREE.TorusGeometry(R, r, o.k || 6, o.n || 20), col, this.place(x, y, z, { rx: PI / 2, ...o })) }
  see(f) { this.to = this.parts.clear; f(); this.to = this.parts.solid; return this }
}

const DARK = '#1d1d1f', IRON = '#26272a|steel', CHROME = '#c9cdd0|steel', GOLD = '#c79a4a|brass', CHINA = '#f4f1ea|glaze', CLEAR = '#dfe9ea'
const four = (f) => { for (const s of [-1, 1]) for (const t of [-1, 1]) f(s, t) }
const wine = (m, y = 0) => m.turn(0, y, 0, [[0.034, 0], [0.034, 0.003], [0.005, 0.008], [0.004, 0.085], [0.024, 0.1], [0.038, 0.13], [0.036, 0.165], [0.03, 0.195]], CLEAR, { n: 14 })
const bottle = (m, col, cap, label, H = 0.3, R = 0.037) => { m.turn(0, 0, 0, [[0, 0], [R, 0.004], [R, H * 0.6], [R * 0.85, H * 0.68], [0.014, H * 0.78], [0.014, H]], col, { n: 12 }); m.turn(0, H * 0.9, 0, [[0.016, 0], [0.016, H * 0.1], [0, H * 0.1 + 0.001]], cap, { n: 10 }); if (label) m.turn(0, H * 0.18, 0, [[R + 0.0008, 0], [R + 0.0008, H * 0.28]], label, { n: 12 }) }
const leafy = (m, n, R, H, cols, s = 0.05) => { for (let i = 0; i < n; i++) { const a = m.rnd(0, 6.3), r = Math.sqrt(m.rnd()) * R; m.ball(Math.cos(a) * r, H * (0.35 + 0.65 * m.rnd()) * (1 - (r / R) ** 2 * 0.6), Math.sin(a) * r, s * m.rnd(0.6, 1), s * 0.16, s * 0.55, cols[Math.floor(m.rnd() * cols.length)], { rx: m.rnd(-0.7, 0.7), ry: a, rz: m.rnd(-0.6, 0.6), n: 6, m: 4 }) } }
const GREENS = ['#6f9a45|food', '#4f7f3a|food', '#8fb35c|food', '#3f6a35|food']

// [what it looks like, what it takes up: width, depth, height (for walking round)]
export const LIB = {
  // A two-metre trestle scales along the boards to fit smaller patios.
  // Keep seating and tabletop heights identical to the contact surfaces.
  picnic: [(m) => {
    const sides = [-1,1]
    const plank = (z,y,d) => {
      m.box(0,y,z,2,.045,d,'A'+m.rnd(.865,1.13).toFixed(2),{ r:.006 })
      for (const e of sides)
        m.leg(e*.72,y+.041,z,e*.72,y+.046,z,.009,.009,'#57524c|steel',7)
    }
    for (let i=-2;i<=2;i++) plank(i*.15,.7,.144)
    for (const s of sides) {
      for (const q of [-.073,.073]) plank(s*.72+q,.42,.139)
      const x = s*.72
      m.box(x,.626,0,.087,.074,.712,'A.84')
      m.box(x-s*.081,.323,0,.075,.097,1.674,'A.76')
      m.box(s*.348,.48,0,.832,.062,.076,'A.84',{ rz:-s*.39 })
      for (const e of sides) {
        m.box(x,.352-.746/2,e*.414,.083,.746,.099,'A.93',{ rx:-e*.505 })
        for (const [h,z] of [[.37,.404],[.654,.246]]) {
          m.leg(x+s*.039,h,e*z,x+s*.046,h,e*z,.022,.022,'#49413a|steel',10)
          m.leg(x+s*.046,h,e*z,x+s*.054,h,e*z,.013,.013,'#99958c|steel',6)
        }
      }
    }
    m.box(0,.631,0,1.38,.066,.086,'A.78')
  }],
  parasol_frame: [(m) => {
    const oak = '#ae845a|wood', brass = '#96734f|brass'
    m.turn(0,2.246,0,[[.027,0],[.046,.016],[.047,.098],[.029,.112]],brass)
    for (let i=0;i<8;i++) {
      const x = Math.cos(i*Math.PI/4), z = Math.sin(i*Math.PI/4)
      m.rod([[0,2.653,0],[.454*x,2.508,.454*z],[.74*x,2.301,.74*z],[x,2.064,z]],.012,oak,{ n:6 })
      m.leg(x*.025,2.277,z*.025,x*.454,2.508,z*.454,.01,.01,oak)
      m.ball(.454*x,2.508,.454*z,.016,.018,.016,brass,{ n:6, m:4 })
    }
  }],
  // ---- chairs. Seat at 0.48
  // Three Blue Ducks: a curved back rail on raked timber legs
  chair_mid: [(m) => { four((s, t) => m.leg(s * 0.2, 0, t * 0.2, s * 0.16, t < 0 ? 0.76 : 0.45, t * (t < 0 ? 0.21 : 0.16), 0.013, 0.018, 'A.92')); m.pad(0, 0.44, 0, 0.45, 0.045, 0.43, 'A', { e: 0.62 }); m.arc(0.235, -1.02, 1.02, 0.66, 0.125, 0.022, 'A', { lean: 0.12, squash: 0.85, drop: 0.3, z: 0.01 }) }, 0.44, 0.44, 0.78],
  // Albert Park Hotel: bentwood with a cane seat
  chair_bent: [(m) => { four((s, t) => m.leg(s * 0.19, 0, t * 0.19, s * 0.155, 0.45, t * 0.155, 0.011, 0.016, 'A')); m.turn(0, 0.44, 0, [[0.2, 0], [0.215, 0.012], [0.215, 0.028], [0.195, 0.036]], 'A', { n: 20 }); m.turn(0, 0.468, 0, [[0.196, 0], [0, 0.003]], '#cfae78|cane', { n: 20 }); m.ring(0, 0.2, 0, 0.165, 0.007, 'A'); m.rod([[-0.17, 0.46, -0.13], [-0.19, 0.7, -0.19], [-0.12, 0.88, -0.22], [0, 0.92, -0.23], [0.12, 0.88, -0.22], [0.19, 0.7, -0.19], [0.17, 0.46, -0.13]], 0.012, 'A', { n: 22 }); m.rod([[-0.1, 0.47, -0.17], [-0.11, 0.66, -0.2], [0, 0.78, -0.215], [0.11, 0.66, -0.2], [0.1, 0.47, -0.17]], 0.008, 'A', { n: 16 }) }, 0.43, 0.43, 0.9],
  // hotel dining: an upholstered tub on slim legs
  chair_tub: [(m) => { four((s, t) => m.leg(s * 0.21, 0, t * 0.19, s * 0.16, 0.36, t * 0.15, 0.009, 0.014, 'B')); m.pad(0, 0.35, 0.02, 0.48, 0.14, 0.46, 'A'); m.arc(0.235, -1.9, 1.9, 0.4, 0.42, 0.055, 'A', { lean: 0.09, drop: 0.36, n: 16 }) }, 0.5, 0.48, 0.8],
  // Glass: square, dark and padded
  chair_pad: [(m) => { four((s, t) => m.leg(s * 0.19, 0, t * 0.19, s * 0.18, 0.42, t * 0.18, 0.012, 0.017, 'B')); m.pad(0, 0.4, 0, 0.44, 0.1, 0.44, 'A'); m.pad(0, 0.5, -0.2, 0.44, 0.38, 0.07, 'A', { rx: -0.1 }) }, 0.44, 0.44, 0.86],
  // a plain timber cafe chair
  chair_cafe: [(m) => { four((s, t) => m.leg(s * 0.19, 0, t * 0.19, s * 0.17, t < 0 ? 0.84 : 0.44, t * (t < 0 ? 0.22 : 0.17), 0.013, 0.016, 'A')); m.box(0, 0.435, 0, 0.42, 0.03, 0.42, 'A', { r: 0.012 }); for (const y of [0.58, 0.72]) m.box(0, y, -0.21, 0.36, 0.055, 0.018, 'A', { r: 0.006, rx: -0.08 }) }, 0.42, 0.42, 0.84],
  chair_shell: [(m) => { four((s, t) => m.leg(s * 0.22, 0, t * 0.2, s * 0.1, 0.42, t * 0.1, 0.008, 0.011, 'B')); m.pad(0, 0.42, 0.01, 0.46, 0.05, 0.44, 'A', { e: 0.55 }); m.arc(0.23, -1.25, 1.25, 0.45, 0.36, 0.024, 'A', { lean: 0.16, drop: 0.5 }) }, 0.46, 0.46, 0.8],
  chair_gold: [(m) => { four((s, t) => m.leg(s * 0.18, 0, t * 0.18, s * 0.17, t < 0 ? 0.9 : 0.43, t * (t < 0 ? 0.2 : 0.17), 0.011, 0.012, 'A')); m.pad(0, 0.42, 0, 0.4, 0.07, 0.4, 'B'); for (const y of [0.56, 0.86]) m.box(0, y, -0.195, 0.35, 0.02, 0.018, 'A'); for (let i = -2; i < 3; i++) m.leg(i * 0.06, 0.57, -0.19, i * 0.06, 0.87, -0.198, 0.006, 0.006, 'A', 5) }, 0.4, 0.4, 0.9],
  desk_chair: [(m) => { for (let i = 0; i < 5; i++) { const a = i * 1.257; m.leg(0, 0.09, 0, Math.sin(a) * 0.28, 0.05, Math.cos(a) * 0.28, 0.02, 0.012, IRON); m.ball(Math.sin(a) * 0.28, 0.03, Math.cos(a) * 0.28, 0.028, 0.028, 0.028, DARK, { n: 8, m: 5 }) } m.leg(0, 0.08, 0, 0, 0.42, 0, 0.022, 0.018, CHROME); m.pad(0, 0.41, 0, 0.48, 0.09, 0.46, 'A'); m.arc(0.27, -0.72, 0.72, 0.56, 0.42, 0.035, 'A', { lean: 0.1, z: 0.05, drop: 0.12 }); for (const s of [-1, 1]) m.rod([[s * 0.23, 0.44, 0], [s * 0.28, 0.6, -0.02], [s * 0.27, 0.65, 0.14]], 0.012, IRON) }, 0.5, 0.5, 0.98],
  // ---- stools. Seat at 0.71
  stool_ring: [(m) => { for (let i = 0; i < 4; i++) { const a = 0.785 + i * 1.571; m.leg(Math.sin(a) * 0.2, 0, Math.cos(a) * 0.2, Math.sin(a) * 0.12, 0.67, Math.cos(a) * 0.12, 0.009, 0.01, 'B') } m.ring(0, 0.24, 0, 0.172, 0.008, 'B'); m.turn(0, 0.665, 0, [[0.14, 0], [0.18, 0.012], [0.182, 0.034], [0.165, 0.045], [0, 0.036]], 'A', { n: 22 }) }, 0.36, 0.36, 0.71],
  stool_back: [(m) => { four((s, t) => m.leg(s * 0.21, 0, t * 0.2, s * 0.16, 0.65, t * 0.15, 0.011, 0.014, 'B')); for (const s of [-1, 1]) m.leg(s * 0.19, 0.24, -0.185, s * 0.19, 0.24, 0.185, 0.008, 0.008, 'B', 5); m.leg(-0.19, 0.28, 0.185, 0.19, 0.28, 0.185, 0.008, 0.008, 'B', 5); m.pad(0, 0.63, 0, 0.42, 0.1, 0.41, 'A'); m.arc(0.21, -1.45, 1.45, 0.74, 0.24, 0.04, 'A', { lean: 0.08, drop: 0.35 }) }, 0.42, 0.42, 0.98],
  stool_drum: [(m) => { m.turn(0, 0, 0, [[0.16, 0], [0.18, 0.02], [0.165, 0.3], [0.18, 0.66], [0.175, 0.7], [0, 0.705]], 'A', { n: 20 }) }, 0.36, 0.36, 0.7],
  // a pub's bar stool: turned legs, a square studded pad
  stool_turned: [(m) => {
    const at = (s, t, y) => [s * (0.185 - y * 0.115), y, t * (0.185 - y * 0.115)]
    four((s, t) => { for (const [a, b, p, q] of [[0, 0.17, 0.011, 0.016], [0.17, 0.2, 0.021, 0.021], [0.2, 0.4, 0.015, 0.019], [0.4, 0.43, 0.024, 0.024], [0.43, 0.64, 0.018, 0.014]]) m.leg(...at(s, t, a), ...at(s, t, b), p, q, 'B', 9) })
    for (const [y, a, b] of [[0.15, [-1, 1], [1, 1]], [0.15, [-1, -1], [1, -1]], [0.23, [-1, -1], [-1, 1]], [0.23, [1, -1], [1, 1]]]) m.leg(...at(...a, y), ...at(...b, y), 0.009, 0.009, 'B', 7)
    m.box(0, 0.625, 0, 0.3, 0.03, 0.3, 'B'); m.pad(0, 0.645, 0, 0.36, 0.075, 0.36, 'A', { e: 0.36 })
  }, 0.38, 0.38, 0.72],
  // Teddy's: a plank on black steel, for the window ledge
  stool_board: [(m) => {
    four((s, t) => m.leg(s * 0.19, 0, t * 0.14, s * 0.155, 0.665, t * 0.105, 0.011, 0.011, 'B', 6)); for (const t of [-1, 1]) m.leg(-0.178, 0.23, t * 0.128, 0.178, 0.23, t * 0.128, 0.008, 0.008, 'B', 6)
    m.box(0, 0.665, 0, 0.44, 0.038, 0.31, 'A', { r: 0.01 })
  }, 0.44, 0.32, 0.71],
  // Teddy's: a round leather seat, an oval timber back on a brass strap
  stool_oval: [(m) => {
    four((s, t) => m.leg(s * 0.205, 0, t * 0.205, s * 0.125, 0.645, t * 0.125, 0.011, 0.016, 'B', 8)); m.ring(0, 0.25, 0, 0.236, 0.006, '#1b1b1c|steel', { n: 26 })
    m.turn(0, 0.64, 0, [[0.17, 0], [0.2, 0.012], [0.208, 0.04], [0.19, 0.068], [0.1, 0.076], [0, 0.074]], 'A', { n: 24 })
    m.box(0, 0.6, -0.2, 0.05, 0.34, 0.012, '#b98546|brass', { r: 0.004, rx: -0.12 }); m.arc(0.25, -0.86, 0.86, 0.8, 0.17, 0.02, 'B', { lean: 0.1, drop: 0.3, n: 14 })
  }, 0.45, 0.45, 0.98],
  // Teddy's: the bar's own, with no back
  stool_disc: [(m) => {
    four((s, t) => m.leg(s * 0.2, 0, t * 0.2, s * 0.12, 0.645, t * 0.12, 0.011, 0.016, 'B', 8)); m.ring(0, 0.25, 0, 0.232, 0.006, '#1b1b1c|steel', { n: 26 })
    m.turn(0, 0.64, 0, [[0.17, 0], [0.2, 0.012], [0.208, 0.04], [0.19, 0.068], [0.1, 0.076], [0, 0.074]], 'A', { n: 24 })
  }, 0.42, 0.42, 0.72],
  // Teddy's dining: a velvet shell held in a thin brass hoop. Seat at 0.48
  chair_hoop: [(m) => {
    for (const s of [-1, 1]) { m.rod([[s * 0.255, 0, 0.215], [s * 0.262, 0.42, 0.2], [s * 0.268, 0.69, 0.13], [s * 0.21, 0.755, -0.12], [0, 0.785, -0.262]], 0.009, 'B', { n: 18 }); m.leg(s * 0.21, 0, -0.23, s * 0.17, 0.5, -0.19, 0.008, 0.01, 'B', 7) }
    m.pad(0, 0.38, 0.015, 0.49, 0.11, 0.47, 'A', { e: 0.55 }); m.arc(0.238, -1.72, 1.72, 0.46, 0.3, 0.045, 'A', { lean: 0.05, drop: 0.3, n: 18 })
  }, 0.56, 0.52, 0.8],
  // ---- lounge seating. Seat at 0.44
  // Teddy's lounge: a fat curl of a back carried on two arms, over a drum of a seat
  arm_curl: [(m) => {
    m.turn(0, 0, 0.02, [[0.2, 0], [0.23, 0.02], [0.225, 0.2], [0.2, 0.24]], 'A.8', { n: 24 }); m.pad(0, 0.22, 0.03, 0.62, 0.22, 0.6, 'A', { e: 0.62 })
    for (const s of [-1, 1]) { m.leg(s * 0.29, 0, 0.02, s * 0.3, 0.55, 0, 0.055, 0.07, 'A.92', 14) } m.arc(0.31, -1.95, 1.95, 0.46, 0.27, 0.13, 'A', { lean: 0.02, drop: 0.06, n: 22, squash: 0.94 })
  }, 0.76, 0.66, 0.73],
  arm_tub: [(m) => { four((s, t) => m.leg(s * 0.24, 0, t * 0.23, s * 0.21, 0.17, t * 0.2, 0.012, 0.018, 'B')); m.pad(0, 0.15, 0, 0.68, 0.18, 0.64, 'A.9', { e: 0.6 }); m.pad(0, 0.28, 0.05, 0.54, 0.17, 0.54, 'A'); m.arc(0.31, -2, 2, 0.24, 0.5, 0.105, 'A', { lean: 0.06, drop: 0.3, n: 18 }) }, 0.72, 0.68, 0.74],
  // timber frame with loose cushions
  arm_open: [(m) => { for (const s of [-1, 1]) { m.leg(s * 0.33, 0, 0.3, s * 0.32, 0.56, 0.27, 0.014, 0.018, 'B'); m.leg(s * 0.33, 0, -0.34, s * 0.32, 0.52, -0.22, 0.014, 0.018, 'B'); m.box(s * 0.325, 0.54, 0.02, 0.055, 0.025, 0.6, 'B', { r: 0.01 }); m.box(s * 0.31, 0.24, 0, 0.03, 0.05, 0.56, 'B') } m.pad(0, 0.28, 0.02, 0.58, 0.16, 0.6, 'A'); m.pad(0, 0.4, -0.25, 0.58, 0.46, 0.15, 'A', { rx: -0.22 }) }, 0.7, 0.72, 0.8],
  arm_wing: [(m) => { four((s, t) => m.leg(s * 0.26, 0, t * 0.24, s * 0.24, 0.16, t * 0.22, 0.012, 0.018, 'B')); m.box(0, 0.15, 0, 0.7, 0.16, 0.66, 'A.92', { r: 0.05, n: 2 }); m.pad(0, 0.28, 0.05, 0.52, 0.17, 0.54, 'A'); m.pad(0, 0.3, -0.27, 0.62, 0.72, 0.15, 'A', { rx: -0.13 }); for (const s of [-1, 1]) { m.pad(s * 0.31, 0.28, 0.02, 0.12, 0.32, 0.6, 'A', { e: 0.55 }); m.pad(s * 0.3, 0.6, -0.2, 0.09, 0.36, 0.24, 'A', { ry: s * 0.2 }) } }, 0.74, 0.72, 1],
  // parts sofas and benches are made up from, each filling one metre each way before it's sized
  pad: [(m) => m.pad(0, 0, 0, 1, 1, 1, 'A')], block: [(m) => m.box(0, 0, 0, 1, 1, 1, 'A', { r: 0.09, n: 2 })],
  scatter: [(m) => m.pad(0, 0, 0, 0.42, 0.42, 0.15, 'A', { e: 0.6 })],
  // the back of a chesterfield, a metre wide: deep buttons, the leather folded into diamonds between them, a roll along the top
  chester: [(m) => {
    const X = 48, Y = 16, R = 7, P = [], I = []
    for (let j = 0; j <= Y + R; j++) for (let i = 0; i <= X; i++) {
      const seam = Math.min(1, 0.25 + Math.min(i, X - i) / 2.5), a = (i + j) / 8, b = (i - j) / 8, puff = Math.sqrt(Math.abs(Math.sin(PI * a) * Math.sin(PI * b))), t = -0.9 + ((j - Y) / R) * 4
      if (j <= Y) P.push(i / X - 0.5, 0.015 + (j / Y) * 0.385, 0.026 + 0.062 * puff * seam); else P.push(i / X - 0.5, 0.437 + 0.047 * Math.sin(t), 0.034 + 0.06 * Math.cos(t) * seam)
    }
    // folds run corner to corner, so each square is split along whichever fold crosses it
    for (let j = 0; j < Y + R; j++) for (let i = 0; i < X; i++) { const a = j * (X + 1) + i, b = a + 1, c = a + X + 1, d = c + 1; I.push(...((i - j) % 8 ? [a, b, c, b, d, c] : [a, b, d, a, d, c])) }
    const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); g.setIndex(I); g.computeVertexNormals(); m.add(g, 'A')
    for (const j of [4, 8, 12]) for (let i = j % 8; i <= X; i += 8) if (i && i < X) m.ball(i / X - 0.5, 0.015 + (j / Y) * 0.385, 0.034, 0.011, 0.011, 0.008, 'A.6', { n: 7, m: 5 })
  }],
  tuft: [(m) => { m.pad(0, 0, 0, 0.6, 0.55, 0.18, 'A', { e: 0.36 }); for (const [x, y] of [[-0.15, 0.17], [0.15, 0.17], [0, 0.29], [-0.15, 0.41], [0.15, 0.41]]) m.ball(x, y, 0.083, 0.014, 0.014, 0.008, 'A.55', { n: 7, m: 5 }) }],
  pouf: [(m) => m.turn(0, 0, 0, [[0.2, 0], [0.23, 0.03], [0.235, 0.36], [0.2, 0.42], [0, 0.43]], 'A', { n: 24 }), 0.44, 0.44, 0.43],
  // ---- table parts
  pedestal: [(m) => m.turn(0, 0, 0, [[0.24, 0], [0.24, 0.012], [0.06, 0.035], [0.032, 0.07], [0.03, 0.9], [0.09, 0.97], [0.09, 1]], 'A', { n: 20 })],
  tulip: [(m) => m.turn(0, 0, 0, [[0.27, 0], [0.26, 0.015], [0.1, 0.05], [0.045, 0.2], [0.04, 0.6], [0.1, 0.95], [0.16, 1]], 'A', { n: 24 })],
  leg: [(m) => m.leg(0, 0, 0, 0, 1, 0, 0.018, 0.03, 'A', 10)],
  round: [(m) => m.turn(0, 0, 0, [[0.9, 0], [0.985, 0.25], [1, 0.6], [0.985, 0.9], [0.95, 1], [0, 1]], 'A', { n: 36 })],
  drape: [(m) => { const n = 72, P = [], I = []; for (let j = 0; j < 5; j++) for (let i = 0; i < n; i++) { const a = (i / n) * 2 * PI, q = j / 4, r = 0.9 + 0.1 * q + Math.sin(a * 12) * 0.035 * q; P.push(Math.cos(a) * r, 1 - q, Math.sin(a) * r) } for (let j = 0; j < 4; j++) for (let i = 0; i < n; i++) { const a = j * n + i, b = j * n + ((i + 1) % n); I.push(a, b, a + n, b, b + n, a + n) } const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); g.setIndex(I); g.computeVertexNormals(); m.add(g, 'A'); m.turn(0, 1, 0, [[0.905, -0.01], [0.89, 0.008], [0, 0.008]], 'A', { n: 36 }) }],
  // ---- on the table
  setting: [(m) => { m.box(-0.19, 0, 0, 0.1, 0.006, 0.2, 'A', { r: 0.003 }); for (const x of [-0.2, -0.175]) { m.box(x, 0.006, -0.02, 0.009, 0.003, 0.13, CHROME, { r: 0 }); m.box(x, 0.006, 0.065, 0.02, 0.004, 0.05, CHROME, { r: 0 }) } m.box(0.175, 0, 0.02, 0.013, 0.003, 0.2, CHROME, { r: 0 }) }],
  napkin: [(m) => m.box(0, 0, 0, 0.11, 0.012, 0.22, 'A', { r: 0.005 })],
  plate: [(m) => m.turn(0, 0, 0, [[0.07, 0], [0.085, 0.004], [0.128, 0.018], [0.134, 0.02], [0.13, 0.023], [0.09, 0.011], [0, 0.01]], CHINA, { n: 28 })],
  bowl: [(m) => m.turn(0, 0, 0, [[0.045, 0], [0.06, 0.006], [0.1, 0.035], [0.112, 0.056], [0.108, 0.057], [0.09, 0.034], [0.05, 0.014], [0, 0.013]], '#e6dfd0|glaze', { n: 26 })],
  menu: [(m) => { m.box(0, 0, 0, 0.21, 0.004, 0.297, '#efe9da', { r: 0 }); for (let i = 0; i < 9; i++) m.box(-0.02 - (i % 3) * 0.008, 0.0042, -0.11 + i * 0.026, 0.13 - (i % 3) * 0.016, 0.0006, 0.005, '#6d675e', { r: 0 }) }],
  candle: [(m) => { m.turn(0, 0, 0, [[0, 0], [0.025, 0], [0.025, 0.045], [0, 0.046]], '#fff0cf|glow', { n: 10 }); m.see(() => m.turn(0, 0, 0, [[0.036, 0], [0.04, 0.05], [0.036, 0.085]], CLEAR, { n: 14 })) }],
  posy: [(m) => { m.turn(0, 0, 0, [[0.026, 0], [0.036, 0.03], [0.03, 0.075], [0.018, 0.1], [0.021, 0.108]], 'B', { n: 14 }); for (let i = 0; i < 9; i++) { const a = i * 2.4, r = 0.02 + 0.05 * m.rnd(), h = 0.17 + 0.09 * m.rnd(); m.leg(0, 0.09, 0, Math.sin(a) * r, h, Math.cos(a) * r, 0.0018, 0.0014, '#5f7f4c', 4); m.ball(Math.sin(a) * r, h, Math.cos(a) * r, 0.02, 0.016, 0.02, i % 3 ? 'A' : '#6d9156|food', { n: 6, m: 4 }) } }],
  orchid: [(m) => { m.turn(0, 0, 0, [[0.05, 0], [0.062, 0.03], [0.058, 0.09], [0.05, 0.1], [0, 0.095]], 'B', { n: 16 }); for (const s of [-1, 1]) { m.rod([[0, 0.09, 0], [s * 0.02, 0.3, 0.02], [s * 0.09, 0.44, 0.03], [s * 0.19, 0.44, 0.04]], 0.003, '#5d7446', { k: 5 }); for (let i = 0; i < 5; i++) { const x = s * (0.05 + i * 0.034), y = 0.4 + 0.045 * Math.sin((i + 1) * 0.6), z = 0.045; for (let j = 0; j < 5; j++) m.ball(x + Math.cos(j * 1.257) * 0.016, y + Math.sin(j * 1.257) * 0.016, z, 0.015, 0.011, 0.004, '#fbf8f4', { rz: j * 1.257, n: 6, m: 4 }); m.ball(x, y, z + 0.005, 0.005, 0.005, 0.005, '#d2789a', { n: 5, m: 4 }) } } for (let i = 0; i < 5; i++) m.ball(Math.sin(i * 1.26) * 0.055, 0.115, Math.cos(i * 1.26) * 0.055, 0.02, 0.006, 0.06, '#4d7343', { ry: i * 1.26, rx: -0.3, n: 7, m: 5 }) }],
  shakers: [(m) => { for (const [x, c] of [[-0.022, '#f3f0e8'], [0.022, '#4a4038']]) { m.turn(x, 0, 0, [[0.015, 0], [0.018, 0.02], [0.012, 0.05]], c, { n: 10 }); m.turn(x, 0.05, 0, [[0.0125, 0], [0.012, 0.012], [0, 0.017]], CHROME, { n: 10 }) } }],
  water: [(m) => { m.see(() => m.turn(0, 0, 0, [[0.042, 0], [0.045, 0.05], [0.042, 0.17], [0.02, 0.22], [0.021, 0.28]], '#bcd8d4', { n: 14 })) }],
  book: [(m) => { m.box(0, 0, 0, 0.17, 0.028, 0.24, 'A', { r: 0.003 }); m.box(0.004, 0.003, 0, 0.166, 0.022, 0.234, '#f3eee0', { r: 0 }) }],
  books: [(m) => { let y = 0; for (const [c, r, w] of [['A', 0.1, 0.24], ['#e9e2d2', -0.12, 0.21], ['B', 0.05, 0.18]]) { m.box(0, y, 0, w, 0.03, w * 1.3, c, { r: 0.003, ry: r }); y += 0.031 } }],
  phone: [(m) => { m.box(0, 0, 0, 0.074, 0.009, 0.15, '#1b1c1f|glaze', { r: 0.004 }); m.box(0, 0.0091, 0, 0.066, 0.0008, 0.138, '#a9cbe0|glow', { r: 0 }) }],
  laptop: [laptop],
  // ---- drinks, as they'd be put down. Each stands on y = 0
  flat_white: [(m) => { m.turn(0, 0, 0, [[0.04, 0], [0.07, 0.01], [0.074, 0.013], [0.04, 0.006], [0, 0.006]], CHINA, { n: 20 }); m.turn(0, 0.007, 0, [[0.022, 0], [0.034, 0.012], [0.042, 0.05], [0.039, 0.05], [0.032, 0.02]], CHINA, { n: 18 }); m.turn(0, 0.05, 0, [[0.039, 0], [0, 0.0015]], '#b98652|glaze', { n: 18 }); m.ball(0, 0.0515, 0, 0.016, 0.001, 0.02, '#f3e3c8', { n: 8, m: 4 }); m.ring(0.048, 0.034, 0, 0.014, 0.0035, CHINA, { rx: 0, n: 10 }) }],
  paper_cup: [(m) => { m.turn(0, 0, 0, [[0.028, 0], [0.04, 0.105]], 'A', { n: 16 }); m.turn(0, 0.103, 0, [[0.043, 0], [0.043, 0.007], [0.036, 0.013], [0, 0.013]], '#2b2826', { n: 16 }) }],
  latte: [(m) => { m.turn(0, 0.004, 0, [[0.026, 0], [0.034, 0.075], [0, 0.075]], '#bd8a5a|glaze', { n: 14 }); m.turn(0, 0.079, 0, [[0.034, 0], [0.034, 0.014], [0, 0.016]], '#f2e6d2', { n: 14 }); m.see(() => m.turn(0, 0, 0, [[0.028, 0], [0.0385, 0.11]], CLEAR, { n: 14 })) }],
  red: [(m) => { m.turn(0, 0.096, 0, [[0.012, 0], [0.03, 0.02], [0.0365, 0.036], [0, 0.036]], '#5a1526|bottle', { n: 14 }); m.see(() => wine(m)) }],
  white: [(m) => { m.turn(0, 0.096, 0, [[0.012, 0], [0.03, 0.02], [0.0365, 0.036], [0, 0.036]], '#e3cf7d|bottle', { n: 14 }); m.see(() => wine(m)) }],
  empty: [(m) => { m.see(() => wine(m)) }],
  spritz: [(m) => { m.turn(0, 0.098, 0, [[0.014, 0], [0.036, 0.02], [0.0425, 0.056], [0, 0.056]], '#e8702a|bottle', { n: 14 }); m.turn(0.02, 0.15, 0.012, [[0.022, 0], [0.022, 0.005], [0, 0.005]], '#f3a33a|food', { n: 12, rx: 1.2 }); m.see(() => m.turn(0, 0, 0, [[0.036, 0], [0.036, 0.003], [0.005, 0.008], [0.004, 0.085], [0.028, 0.1], [0.045, 0.135], [0.042, 0.185]], CLEAR, { n: 14 })) }],
  martini: [(m) => { m.turn(0, 0.1, 0, [[0.004, 0], [0.043, 0.04], [0, 0.041]], '#5a3a26|bottle', { n: 16 }); m.turn(0, 0.141, 0, [[0.044, 0], [0, 0.004]], '#e0c69c', { n: 16 }); m.see(() => m.turn(0, 0, 0, [[0.034, 0], [0.004, 0.006], [0.0035, 0.096], [0.052, 0.152]], CLEAR, { n: 16 })) }],
  beer: [(m) => { m.turn(0, 0.005, 0, [[0.027, 0], [0.036, 0.125], [0, 0.125]], '#dc9a2c|bottle', { n: 14 }); m.turn(0, 0.13, 0, [[0.036, 0], [0.0375, 0.016], [0, 0.021]], '#fbf5e6', { n: 14 }); m.see(() => m.turn(0, 0, 0, [[0.03, 0], [0.041, 0.155]], CLEAR, { n: 14 })) }],
  tumbler: [(m) => { m.turn(0, 0.004, 0, [[0.028, 0], [0.031, 0.05], [0, 0.05]], '#cfe3e6|bottle', { n: 12 }); m.see(() => m.turn(0, 0, 0, [[0.031, 0], [0.036, 0.09]], CLEAR, { n: 14 })) }],
  juice: [(m) => { m.turn(0, 0.004, 0, [[0.028, 0], [0.034, 0.11], [0, 0.11]], '#f0a02c|food', { n: 14 }); m.leg(0.005, 0.02, 0, 0.022, 0.18, 0, 0.003, 0.003, '#f4f1ea', 5); m.see(() => m.turn(0, 0, 0, [[0.031, 0], [0.038, 0.13]], CLEAR, { n: 14 })) }],
  smoothie: [(m) => { m.turn(0, 0.004, 0, [[0.028, 0], [0.035, 0.12], [0, 0.128]], '#c65d7f|food', { n: 14 }); m.leg(0.005, 0.02, 0, 0.022, 0.2, 0, 0.003, 0.003, '#f4f1ea', 5); m.see(() => m.turn(0, 0, 0, [[0.031, 0], [0.039, 0.14]], CLEAR, { n: 14 })) }],
  // ---- food, sitting on a plate or in a bowl
  burger: [(m) => { m.turn(-0.03, 0, 0, [[0.045, 0], [0.052, 0.008], [0.05, 0.02], [0, 0.021]], '#c98a45|food', { n: 16 }); for (let i = 0; i < 9; i++) m.ball(-0.03 + Math.cos(i * 0.7) * 0.045, 0.024, Math.sin(i * 0.7) * 0.045, 0.02, 0.003, 0.014, '#7ba84c|food', { ry: -i * 0.7, rz: 0.3 * (i % 2 ? 1 : -1), n: 6, m: 4 }); m.turn(-0.03, 0.025, 0, [[0.05, 0], [0.054, 0.007], [0.05, 0.016], [0, 0.016]], '#5b3322|food', { n: 16 }); m.box(-0.03, 0.04, 0, 0.088, 0.003, 0.088, '#f0b23c', { r: 0, ry: 0.5 }); m.turn(-0.03, 0.043, 0, [[0.045, 0], [0.045, 0.006], [0, 0.006]], '#c8412f|food', { n: 14 }); m.turn(-0.03, 0.049, 0, [[0.052, 0], [0.054, 0.01], [0.044, 0.03], [0.02, 0.04], [0, 0.041]], '#d0924a|food', { n: 18 }); for (let i = 0; i < 9; i++) m.ball(-0.03 + Math.cos(i * 2.4) * 0.011 * Math.sqrt(i), 0.088 - i * 0.0011, Math.sin(i * 2.4) * 0.011 * Math.sqrt(i), 0.003, 0.0015, 0.002, '#f5ead0', { n: 4, m: 3 }); for (let i = 0; i < 16; i++) m.box(0.07 + m.rnd(-0.022, 0.022), 0.002 + (i / 16) * 0.032, m.rnd(-0.045, 0.045), 0.062, 0.009, 0.009, i % 3 ? '#e2ab4c|food' : '#d3963a|food', { r: 0, ry: m.rnd(0, 3.1), rz: m.rnd(-0.3, 0.3) }) }],
  eggs: [(m) => { for (const s of [-1, 1]) { m.box(s * 0.034, 0, 0.012, 0.085, 0.016, 0.1, '#b97f45|food', { r: 0.006, ry: s * 0.25 }); m.ball(s * 0.034, 0.019, 0.012, 0.036, 0.008, 0.036, '#fbf7ec', { n: 10, m: 6 }); m.ball(s * 0.034, 0.026, 0.012, 0.014, 0.009, 0.014, '#f2a324|glaze', { n: 9, m: 6 }) } for (let i = 0; i < 5; i++) m.ball(-0.06 + i * 0.013, 0.012 + i * 0.002, -0.062, 0.006, 0.014, 0.028, i % 2 ? '#9dbb5a|food' : '#c3d283|food', { rz: 0.5, n: 7, m: 5 }); m.ball(0.062, 0.012, -0.055, 0.016, 0.014, 0.016, '#cf4a34|glaze', { n: 9, m: 6 }); leafy(m, 6, 0.03, 0.03, GREENS, 0.03) }],
  salad: [(m) => { leafy(m, 34, 0.085, 0.045, [...GREENS, '#6f3450|food'], 0.045); for (let i = 0; i < 6; i++) { const a = i * 1.1; m.ball(Math.cos(a) * 0.05, 0.034, Math.sin(a) * 0.05, 0.012, 0.009, 0.012, '#d24a35|glaze', { n: 8, m: 5 }); m.box(Math.cos(a + 0.5) * 0.036, 0.036, Math.sin(a + 0.5) * 0.036, 0.014, 0.011, 0.014, '#f7f3e8|food', { r: 0.002, ry: a }) } }],
  steak: [(m) => { m.turn(0, 0, 0, [[0.09, 0], [0.085, 0.003], [0, 0.004]], '#5a2a1c|glaze', { n: 20, sx: 0.8 }); m.pad(-0.02, 0.002, 0.012, 0.115, 0.034, 0.078, '#6a3a26|food', { e: 0.75, ry: 0.4 }); for (let i = 0; i < 4; i++) m.box(-0.045 + i * 0.02, 0.035, 0.012 + (i - 1.5) * 0.004, 0.004, 0.002, 0.056, '#2d1a14', { r: 0, ry: 0.4 }); m.ball(0.062, 0.01, 0.034, 0.032, 0.02, 0.028, '#eed9a0|food'); for (let i = 0; i < 6; i++) m.leg(0.02 + i * 0.006, 0.008 + (i % 2) * 0.007, -0.075, 0.066 + i * 0.005, 0.012 + (i % 2) * 0.007, 0, 0.0045, 0.0035, i % 2 ? '#5d8c40|food' : '#72a34d|food', 6) }],
  roast: [(m) => { for (let i = 0; i < 13; i++) { const a = i * 2.4, r = 0.022 * Math.sqrt(i); m.ball(Math.cos(a) * r, 0.018 + m.rnd(0, 0.014), Math.sin(a) * r, 0.022, 0.015, 0.018, ['#c9853c|food', '#a4542c|food', '#d9a550|food', '#7c3f52|food'][i % 4], { ry: a, n: 8, m: 5 }) } leafy(m, 9, 0.06, 0.05, GREENS, 0.026) }],
  pasta: [(m) => { for (let i = 0; i < 13; i++) m.ring(m.rnd(-0.03, 0.03), 0.012 + i * 0.0022, m.rnd(-0.03, 0.03), 0.038 - i * 0.0012, 0.0034, i % 3 ? '#ecc878|food' : '#e0b560|food', { rx: PI / 2 + m.rnd(-0.35, 0.35), ry: m.rnd(-0.35, 0.35), n: 14, k: 5 }); m.ball(0, 0.04, 0, 0.042, 0.016, 0.04, '#b5371f|food'); leafy(m, 5, 0.024, 0.066, GREENS, 0.026); for (let i = 0; i < 9; i++) m.box(m.rnd(-0.03, 0.03), 0.053, m.rnd(-0.03, 0.03), 0.009, 0.0015, 0.004, '#faf0d4', { r: 0, ry: i }) }],
  pizza: [(m) => { m.turn(0, 0, 0, [[0.105, 0], [0.122, 0.006], [0.12, 0.018], [0.106, 0.014], [0, 0.01]], '#d59a52|food', { n: 26 }); m.turn(0, 0.0105, 0, [[0.105, 0.003], [0, 0.002]], '#c2412a|food', { n: 26 }); for (let i = 0; i < 12; i++) { const a = i * 2.4, r = 0.027 * Math.sqrt(i); m.ball(Math.cos(a) * r, 0.014, Math.sin(a) * r, 0.017, 0.004, 0.015, '#fbf1d6|food', { n: 8, m: 4 }) } leafy(m, 8, 0.085, 0.02, GREENS, 0.03) }],
  fish: [(m) => { m.turn(0, 0, 0, [[0.085, 0], [0.08, 0.003], [0, 0.004]], '#e4c36a|glaze', { n: 20 }); m.pad(0, 0.004, 0, 0.135, 0.026, 0.056, '#e8a27c|food', { e: 0.8, ry: 0.5 }); for (let i = 0; i < 5; i++) m.leg(-0.05 + i * 0.012, 0.006, -0.055, -0.03 + i * 0.012, 0.01, 0.0, 0.004, 0.003, '#6d9a48|food', 6); m.turn(0.055, 0.008, 0.035, [[0.02, 0], [0.02, 0.01], [0, 0.01]], '#f0d440|food', { n: 12, rx: 0.5 }); leafy(m, 5, 0.03, 0.05, GREENS, 0.024) }],
  fruit: [(m) => { ['#e0503f|food', '#f0a63a|food', '#86b04c|food', '#7a4f8c|glaze', '#f3e2a8|food'].forEach((c, j) => { for (let i = 0; i < 4; i++) { const a = j * 1.257 + i * 0.28; m.ball(Math.cos(a) * (0.035 + (i % 2) * 0.03), 0.014 + (i > 2) * 0.012, Math.sin(a) * (0.035 + (i % 2) * 0.03), 0.017, 0.013, 0.015, c, { ry: a, n: 8, m: 5 }) } }) }],
  croissant: [(m) => { for (let i = -3; i <= 3; i++) { const a = i * 0.32, s = 1 - Math.abs(i) * 0.17; m.ball(Math.sin(a) * 0.075, 0.024 * s, 0.03 - Math.cos(a) * 0.05, 0.02, 0.027 * s, 0.031 * s, i % 2 ? '#c98638|food' : '#d99a48|food', { ry: -a, n: 9, m: 6 }) } }],
  muffin: [(m) => { m.turn(0, 0, 0, [[0.024, 0], [0.034, 0.035]], '#7a5136', { n: 14 }); m.ball(0, 0.036, 0, 0.042, 0.027, 0.042, '#c08a4e|food', { n: 12, m: 8 }); for (let i = 0; i < 6; i++) m.ball(Math.cos(i * 1.9) * 0.022, 0.056 - (i % 2) * 0.004, Math.sin(i * 1.9) * 0.022, 0.006, 0.005, 0.006, '#43385f', { n: 6, m: 4 }) }],
  doughnut: [(m) => { m.ring(0, 0.018, 0, 0.032, 0.018, '#cf9350|food', { n: 18, k: 9 }); m.ring(0, 0.0225, 0, 0.032, 0.0165, '#ee9fb8|glaze', { n: 18, k: 8 }) }],
  cake: [(m) => { const s = new THREE.Shape(); s.moveTo(0, 0); s.lineTo(0.035, 0.1); s.quadraticCurveTo(0, 0.112, -0.035, 0.1); s.closePath(); for (const [y, h, c] of [[0, 0.022, '#6b3d28|food'], [0.022, 0.008, '#f5e7d2'], [0.03, 0.022, '#6b3d28|food'], [0.052, 0.01, '#f7eadb']]) m.add(new THREE.ExtrudeGeometry(s, { depth: h, bevelEnabled: false }).rotateX(-PI / 2), c, m.place(0, y, 0.05)); m.ball(0, 0.066, -0.035, 0.01, 0.01, 0.01, '#c22f3d|glaze', { n: 8, m: 6 }) }],
  loaf: [(m) => { m.pad(0, 0, 0, 0.26, 0.11, 0.13, '#b87a3f|food', { e: 0.7 }); for (let i = -1; i < 2; i++) m.box(i * 0.06, 0.1, 0, 0.01, 0.008, 0.07, '#ead0a0', { r: 0.003, ry: 0.5 }) }],
  // ---- behind the counter
  // a two-group espresso machine; A is its enamel
  espresso: [(m) => { m.box(0, 0.09, -0.02, 0.76, 0.33, 0.44, 'A', { r: 0.035, n: 2 }); four((s, t) => m.leg(s * 0.31, 0, t * 0.16 - 0.02, s * 0.31, 0.1, t * 0.16 - 0.02, 0.02, 0.016, CHROME)); m.box(0, 0.1, 0.24, 0.72, 0.035, 0.16, CHROME, { r: 0.008 }); m.box(0, 0.42, -0.02, 0.72, 0.012, 0.4, CHROME); for (const s of [-1, 1]) { m.rod([[s * 0.35, 0.43, -0.2], [s * 0.35, 0.47, -0.2], [s * 0.35, 0.47, 0.16], [s * 0.35, 0.43, 0.16]], 0.006, CHROME, { bend: 0.1 }); m.turn(s * 0.17, 0.27, 0.24, [[0.04, 0], [0.04, 0.06], [0.03, 0.075]], CHROME, { n: 16 }); m.leg(s * 0.17, 0.262, 0.25, s * 0.17, 0.25, 0.42, 0.011, 0.015, DARK); m.turn(s * 0.17, 0.235, 0.24, [[0.012, 0], [0.035, 0.012], [0.035, 0.034]], CHROME, { n: 14 }); m.rod([[s * 0.33, 0.34, 0.2], [s * 0.35, 0.33, 0.28], [s * 0.345, 0.17, 0.3]], 0.006, CHROME); m.turn(s * 0.17, 0.136, 0.24, [[0.02, 0], [0.033, 0.045], [0.03, 0.046], [0.02, 0.008]], CHINA, { n: 12 }) } for (let i = 0; i < 9; i++) m.turn(-0.28 + (i % 5) * 0.14 + (i > 4) * 0.07, 0.432, -0.12 + (i > 4) * 0.12, [[0.022, 0], [0.04, 0.05], [0.037, 0.05], [0.02, 0.006]], CHINA, { n: 12 }) }, 0.78, 0.5, 0.5],
  grinder: [(m) => { m.box(0, 0, 0, 0.17, 0.3, 0.2, 'A', { r: 0.02, n: 2 }); m.leg(0, 0.2, 0.09, 0, 0.17, 0.16, 0.022, 0.014, DARK); m.turn(0, 0.3, 0, [[0.045, 0], [0.085, 0.08], [0.085, 0.09], [0, 0.092]], '#4a2d1c|food', { n: 14 }); m.see(() => m.turn(0, 0.3, 0, [[0.05, 0], [0.092, 0.085], [0.092, 0.17]], CLEAR, { n: 16 })) }],
  till: [till],
  monitor: [monitor],
  taps: [(m) => { for (const s of [-1, 1]) m.leg(s * 0.24, 0, 0, s * 0.24, 0.34, 0, 0.026, 0.026, 'A', 12); m.leg(-0.3, 0.34, 0, 0.3, 0.34, 0, 0.032, 0.032, 'A', 14); for (let i = 0; i < 4; i++) { const x = -0.21 + i * 0.14; m.rod([[x, 0.34, -0.03], [x, 0.33, -0.1], [x, 0.25, -0.11]], 0.009, CHROME); m.leg(x, 0.36, -0.03, x, 0.5, -0.045, 0.01, 0.017, ['#2c3a4a', '#b8452f', '#d8b04a', '#3f5f46'][i], 10) } }],
  wine_bottle: [(m) => bottle(m, '#1f2f22|bottle', '#5a1a24', '#e9e2d0')], spirit: [(m) => bottle(m, 'A', '#2a2622', '#e6dcc4', 0.27, 0.042)], tall_bottle: [(m) => bottle(m, 'A', '#c8a24c|brass', null, 0.33, 0.033)], squat: [(m) => bottle(m, 'A', '#6b4a32', '#d9c69a', 0.21, 0.05)],
  glasses: [(m) => m.see(() => { for (let i = 0; i < 5; i++) for (const z of [-0.045, 0.045]) m.turn(-0.17 + i * 0.085, 0, z, [[0.03, 0], [0.004, 0.006], [0.004, 0.08], [0.034, 0.12], [0.03, 0.185]], CLEAR, { n: 8 }) })],
  tumblers: [(m) => m.see(() => { for (let i = 0; i < 5; i++) for (let j = 0; j < 2; j++) m.turn(-0.17 + i * 0.085, j * 0.092, 0, [[0.03, 0], [0.036, 0.09]], CLEAR, { n: 8 }) })],
  bucket: [(m) => { m.turn(0, 0, 0, [[0.07, 0], [0.085, 0.01], [0.105, 0.2], [0.112, 0.205], [0.1, 0.19], [0, 0.17]], CHROME, { n: 20 }); for (const [x, z, r] of [[-0.03, 0.02, 0.25], [0.04, -0.01, -0.3]]) { m.leg(x, 0.1, z, x - r * 0.24, 0.34, z, 0.036, 0.03, '#20331f|bottle', 12); m.leg(x - r * 0.24, 0.34, z, x - r * 0.35, 0.44, z, 0.016, 0.014, GOLD, 10) } }],
  shaker: [(m) => m.turn(0, 0, 0, [[0.034, 0], [0.043, 0.13], [0.04, 0.15], [0.03, 0.2], [0.02, 0.205], [0.018, 0.235], [0, 0.238]], CHROME, { n: 14 })],
  plates: [(m) => { for (let i = 0; i < 9; i++) m.turn(0, i * 0.012, 0, i < 8 ? [[0.08, 0], [0.13, 0.013], [0.128, 0.017], [0.08, 0.0125]] : [[0.08, 0], [0.13, 0.013], [0.128, 0.017], [0.08, 0.007], [0, 0.007]], CHINA, { n: 16 }) }],
  bags: [(m) => { for (let i = 0; i < 4; i++) for (let j = 0; j < 2; j++) m.box(-0.33 + i * 0.22, j * 0.25, 0, 0.2, 0.24, 0.11, '#c39a66', { r: 0.008, ry: (i - j) * 0.06 }) }],
  cup_stack: [(m) => { for (let i = 0; i < 12; i++) m.turn(0, i * 0.02, 0, [[0.029, 0], [0.041, 0.1], [0.043, 0.103]], 'A', { n: 12 }) }],
  pan: [(m) => { m.turn(0, 0, 0, [[0.1, 0], [0.13, 0.045], [0.127, 0.045], [0.098, 0.006], [0, 0.006]], '#232426|steel', { n: 20 }); m.leg(0, 0.035, 0.12, 0, 0.065, 0.32, 0.01, 0.012, '#3a3c3e|steel') }],
  pot: [(m) => { m.turn(0, 0, 0, [[0.12, 0], [0.125, 0.01], [0.125, 0.17], [0.13, 0.172], [0.12, 0.17], [0.118, 0.14], [0, 0.14]], CHROME, { n: 20 }); for (const s of [-1, 1]) m.rod([[s * 0.125, 0.14, -0.03], [s * 0.165, 0.145, -0.02], [s * 0.165, 0.145, 0.02], [s * 0.125, 0.14, 0.03]], 0.006, CHROME) }],
  chafer: [(m) => { m.box(0, 0.12, 0, 0.56, 0.1, 0.36, CHROME, { r: 0.02, n: 2 }); four((s, t) => m.leg(s * 0.24, 0, t * 0.14, s * 0.24, 0.13, t * 0.14, 0.009, 0.009, CHROME)); m.box(0, 0.214, 0, 0.5, 0.012, 0.3, 'A', { r: 0 }); for (let i = 0; i < 26; i++) m.ball(m.rnd(-0.22, 0.22), 0.228, m.rnd(-0.12, 0.12), 0.035, 0.018, 0.028, 'A', { ry: i, n: 7, m: 5 }); m.arc(0.18, -1.57, 1.57, 0, 0.54, 0.008, CHROME, { n: 10 }) ; }],
  cake_stand: [(m) => { m.turn(0, 0, 0, [[0.07, 0], [0.02, 0.02], [0.018, 0.11], [0.15, 0.125], [0.155, 0.135], [0, 0.135]], CHINA, { n: 24 }); m.see(() => m.turn(0, 0.136, 0, [[0.14, 0], [0.14, 0.12], [0.1, 0.18], [0.012, 0.2], [0.012, 0.22]], CLEAR, { n: 24 })) }],
  basket: [(m) => { m.turn(0, 0, 0, [[0.13, 0], [0.17, 0.1], [0.176, 0.105], [0.16, 0.098], [0, 0.05]], '#a87a48|cane', { n: 22 }); for (let i = 0; i < 6; i++) m.ball(Math.cos(i * 1.05) * 0.08, 0.1, Math.sin(i * 1.05) * 0.08, 0.05, 0.035, 0.036, '#c08a4a|food', { ry: i, n: 9, m: 6 }); m.ball(0, 0.14, 0, 0.055, 0.04, 0.04, '#cf9a58|food') }],
  // ---- lights. Hung ones: y = 0 is the bottom of the shade
  dome: [(m) => { m.turn(0, 0, 0, [[0.98, 0], [1, 0.02], [0.96, 0.2], [0.72, 0.5], [0.34, 0.72], [0.16, 0.8], [0.14, 0.95], [0, 0.97]], 'A', { n: 28 }); m.turn(0, 0.03, 0, [[0.96, 0], [0.7, 0.4], [0, 0.62]], '#fff3da', { n: 28 }); m.ball(0, 0.18, 0, 0.26, 0.26, 0.26, '#ffe6b4|glow') }],
  drum: [(m) => { m.turn(0, 0, 0, [[1, 0], [1, 1]], 'A|glow', { n: 32 }); m.turn(0, 0.02, 0, [[0.97, 0], [0, 0]], '#fff0d2|glow', { n: 32 }); m.turn(0, 0.98, 0, [[0.97, 0], [0, 0]], '#e9dcc0', { n: 32 }) }],
  globe: [(m) => { m.ball(0, 1, 0, 1, 1, 1, '#ffedc9|glow', { n: 20, m: 14 }); m.turn(0, 1.86, 0, [[0.4, 0], [0.4, 0.22], [0, 0.24]], 'A', { n: 14 }) }],
  drop: [(m) => m.turn(0, 0, 0, [[0, 0], [0.55, 0.12], [0.95, 0.5], [1, 0.8], [0.72, 1.3], [0.24, 2], [0.1, 2.5], [0, 2.52]], '#fff6e4|glow', { n: 26 })],
  wicker: [(m) => { m.turn(0, 0, 0, [[0.7, 0], [0.98, 0.35], [1, 0.7], [0.7, 1.15], [0.2, 1.4]], 'A|cane', { n: 26 }); for (const y of [0, 0.7, 1.15]) m.ring(0, y, 0, y === 0.7 ? 1.01 : 0.71, 0.03, 'A.7', { n: 28 }); m.ball(0, 0.6, 0, 0.3, 0.3, 0.3, '#ffe6b4|glow') }],
  // a wide shallow shade that flares out like a trumpet, white inside
  flare: [(m) => { m.turn(0, 0, 0, [[1, 0], [1, 0.045], [0.7, 0.11], [0.42, 0.24], [0.2, 0.5], [0.11, 0.86], [0, 0.88]], 'A', { n: 36 }); m.turn(0, 0.03, 0, [[0.97, 0], [0, 0.02]], '#ffe8bd|glow', { n: 30 }); m.ball(0, 0.03, 0, 0.13, 0.08, 0.13, '#b98a42|brass') }],
  cone: [(m) => { m.turn(0, 0, 0, [[1, 0], [0.96, 0.05], [0.3, 1.9], [0.16, 2.3], [0, 2.32]], 'A', { n: 24 }); m.turn(0, 0.04, 0, [[0.95, 0], [0.3, 1.7], [0, 1.72]], '#d9a24a|brass', { n: 24 }); m.ball(0, 0.35, 0, 0.36, 0.36, 0.36, '#ffe6b4|glow') }],
  // rows of hung gold leaves, like Glass and the lobby at West Palm Beach
  chandelier: [(m) => { m.box(0, 1.1, 0, 2.6, 0.03, 0.5, GOLD); for (let i = 0; i < 90; i++) { const x = m.rnd(-1.25, 1.25), z = m.rnd(-0.22, 0.22), y = m.rnd(0, 0.85) * (0.55 + 0.45 * Math.cos(x * 1.1)); m.leg(x, y + 0.12, z, x, 1.1, z, 0.0016, 0.0016, '#8a7040', 3); m.box(x, y, z, 0.075, 0.13, 0.006, i % 3 ? '#f1cf86|glow' : GOLD, { r: 0, ry: m.rnd(0, 3) }) } }],
  hoop: [(m) => { m.ring(0, 0, 0, 1, 0.022, 'A', { n: 48, k: 6 }); m.ring(0, -0.012, 0, 1, 0.014, '#fff0cf|glow', { n: 48, k: 5 }) }],
  dial: [(m) => {
    const gold = '#c08d4e|brass', ink = '#2c201b|steel'
    m.leg(0,0,0,0,0,.066,.698,.68,ink,84)
    m.leg(0,0,.066,0,0,.076,.584,.58,'#e9d4a7|marble',84)
    for (const r of [.668,.607,.434,.197]) m.ring(0,0,.077,r,r>.5?.015:.005,gold,{rx:0,n:80})
    for (let i=0;i<60;i++) {
      const x = Math.sin(PI*i/30), y = Math.cos(PI*i/30), hour = !(i%5)
      const d = hour ? .466 : .54
      m.leg(x*d,y*d,.082,x*.566,y*.566,.082,hour?.014:.004,hour?.018:.004,ink,6)
      if (hour) m.leg(x*.233,y*.233,.079,x*.395,y*.395,.079,.002,.005,gold,6)
    }
    m.leg(0,0,.078,0,0,.15,.038,.029,gold,18)
  }],
  hand: [(m) => {
    m.leg(0,-.114,0,0,.49,0,.025,.007,'#251c19|steel',8)
    m.leg(0,-.092,.021,0,.32,.012,.006,.003,'#cb9655|brass')
  }],
  table_lamp: [(m) => { m.turn(0, 0, 0, [[0.06, 0], [0.075, 0.02], [0.085, 0.12], [0.05, 0.22], [0.014, 0.27], [0.014, 0.32]], 'A', { n: 20 }); m.turn(0, 0.31, 0, [[0.16, 0], [0.12, 0.2]], '#ffeccb|glow', { n: 24 }) }, 0.2, 0.2, 0.5],
  floor_lamp: [(m) => { m.turn(0, 0, 0, [[0.15, 0], [0.15, 0.015], [0.014, 0.03], [0.012, 1.34]], 'A', { n: 20 }); m.turn(0, 1.28, 0, [[0.2, 0], [0.15, 0.24]], '#ffeccb|glow', { n: 26 }) }, 0.3, 0.3, 1.5],
  // on a wall: its back at z = 0
  sconce: [(m) => { m.box(0, -0.06, 0.012, 0.07, 0.12, 0.022, 'A'); m.rod([[0, 0, 0.02], [0, 0, 0.1], [0, 0.05, 0.12]], 0.008, 'A'); m.ball(0, 0.12, 0.12, 0.065, 0.065, 0.065, '#ffedc9|glow', { n: 14, m: 10 }) }],
  cluster: [(m) => { m.box(0, -0.1, 0.012, 0.08, 0.24, 0.022, GOLD); for (const [x, y] of [[-0.13, 0.08], [0.13, 0.08], [0, 0.2], [-0.08, -0.1], [0.08, -0.1]]) { m.rod([[0, 0, 0.02], [x * 0.6, y - 0.05, 0.12], [x, y - 0.05, 0.15]], 0.007, GOLD); m.ball(x, y + 0.02, 0.15, 0.062, 0.062, 0.062, '#ffe9c0|glow', { n: 12, m: 9 }) } }],
  tube: [(m) => { m.box(0, 0, 0.02, 0.06, 0.5, 0.03, 'A'); m.box(0, 0.04, 0.038, 0.03, 0.42, 0.02, '#fff0cf|glow') }],
  fan: [(m) => { m.leg(0, 0, 0, 0, 0.35, 0, 0.012, 0.012, 'A'); m.turn(0, -0.08, 0, [[0, 0], [0.08, 0.02], [0.09, 0.07], [0.05, 0.1]], 'A', { n: 16 }); for (let i = 0; i < 4; i++) m.box(Math.sin(i * 1.571) * 0.4, -0.04, Math.cos(i * 1.571) * 0.4, 0.13, 0.01, 0.6, 'B', { r: 0.004, ry: i * 1.571, rz: 0.16 }) }],
  spot: [(m) => { m.leg(0, 0, 0, 0, 0.09, 0, 0.008, 0.008, 'A'); m.leg(0, 0.03, 0, 0.03, -0.1, 0.05, 0.035, 0.03, 'A', 12); m.ball(0.031, -0.104, 0.052, 0.027, 0.01, 0.027, '#fff0cf|glow', { n: 10, m: 6 }) }],
  // ---- salons, gyms, spas
  salon_chair: [(m) => { m.turn(0, 0, 0, [[0.27, 0], [0.26, 0.02], [0.05, 0.035], [0.035, 0.05], [0.035, 0.36]], CHROME, { n: 26 }); m.pad(0, 0.36, 0.02, 0.52, 0.15, 0.5, 'A'); m.arc(0.27, -0.95, 0.95, 0.46, 0.42, 0.06, 'A', { lean: 0.1, drop: 0.18, z: 0.03 }); for (const s of [-1, 1]) { m.rod([[s * 0.25, 0.42, -0.12], [s * 0.3, 0.6, -0.1], [s * 0.3, 0.63, 0.16]], 0.013, CHROME); m.pad(s * 0.3, 0.62, 0.04, 0.06, 0.035, 0.26, 'A') } m.box(0, 0.12, 0.33, 0.34, 0.02, 0.1, CHROME); m.leg(0, 0.2, 0.1, 0, 0.14, 0.3, 0.014, 0.014, CHROME) }, 0.6, 0.6, 0.9],
  basin: [(m) => { m.box(0, 0, -0.62, 0.34, 0.72, 0.3, '#2b2c2e', { r: 0.03, n: 2 }); m.turn(0, 0.68, -0.6, [[0.1, 0], [0.24, 0.1], [0.27, 0.19], [0.25, 0.19], [0.2, 0.09], [0, 0.05]], 'B', { n: 26, sz: 1.05 }); m.pad(0,.854,-.369,.245,.054,.129,'#28272a|leather')
    m.rod([[-.162,.846,-.804],[-.162,.99,-.763],[-.149,.975,-.681]],.012,CHROME)
    m.leg(-.162,.839,-.804,-.162,.884,-.804,.023,.018,CHROME)
     m.pad(0, 0.3, 0.08, 0.56, 0.15, 0.62, 'A'); m.pad(0, 0.42, -0.3, 0.54, 0.5, 0.15, 'A', { rx: -0.42 }); for (const s of [-1, 1]) m.pad(s * 0.3, 0.3, 0, 0.1, 0.32, 0.6, 'A', { e: 0.55 }); m.box(0, 0, 0.05, 0.46, 0.3, 0.5, '#1d1e20', { r: 0.02 }) }, 0.7, 1.3, 0.88],
  dryer: [(m) => {
    const trim = '#bf8764|brass', barrel = { rx:PI/2,n:20 }
    m.turn(0,0,0,[[.029,-.064],[.036,-.061],[.039,-.053],[.039,.004],[.031,.054],[.028,.066],[.023,.067],[.021,.051]],'A',barrel)
    m.turn(0,0,0,[[.0394,-.049],[.0394,-.042]],trim,barrel)
    m.turn(0,0,0,[[0,-.062],[.0295,-.062],[.0295,-.061]],IRON,barrel)
    for (let i=-4;i<=4;i++) {
      const y=i*.006, w=Math.sqrt(.029**2-y*y)
      m.leg(-w,y,-.063,w,y,-.063,.001,.001,'#545253|steel',6)
    }
    m.turn(0,0,0,[[.025,.061],[.024,.077],[.022,.116],[.021,.12],[.018,.12],[.018,.094],[0,.092]],IRON,{ ...barrel,sz:.63,sx:1.13 })
    m.leg(0,-.013,-.03,0,-.14,-.05,.0175,.014,'A',14)
    m.box(0,-.066,-.02,.012,.022,.008,trim,{rx:.15})
  }],
  brush: [(m) => {
    m.turn(0,0,0,[[0,0],[.007,0],[.011,.006],[.008,.079],[.011,.107],[.01,.123]],'#573320|wood',{n:12})
    const gold='#b58b5d|brass'
    m.turn(0,0,0,[[.009,.105],[.016,.11],[.016,.116],[.012,.119],[.012,.203],[.016,.204],[.015,.21],[0,.211]],gold,{n:14})
    for (let i=0;i<12;i++) {
      const y=.117+i*.0072
      m.turn(0,y,0,[[.011,0],[.021,.001],[.021,.005],[.011,.006]],i%2 ? '#302421' : '#493830',{n:14})
    }
  }],
  brushes: [(m) => { m.turn(0, 0, 0, [[0.045, 0], [0.05, 0.11], [0.046, 0.11], [0.04, 0.02]], 'A', { n: 16 }); for (let i = 0; i < 5; i++) { const a = i * 1.26, x = Math.cos(a) * 0.022, z = Math.sin(a) * 0.022; m.leg(x, 0.02, z, x * 2, 0.2, z * 2, 0.006, 0.005, i % 2 ? '#1c1c1e' : '#b98a5a', 6); m.ball(x * 2.1, 0.215, z * 2.1, 0.014, 0.034, 0.014, i % 2 ? '#d8cfc2' : '#2b2826', { n: 7, m: 5 }) } }],
  product: [(m) => { m.turn(0, 0, 0, [[0.028, 0], [0.03, 0.01], [0.03, 0.13], [0.014, 0.15], [0.012, 0.165]], 'A', { n: 12 }); m.turn(0, 0.165, 0, [[0.013, 0], [0.013, 0.02], [0, 0.022]], '#232325', { n: 10 }); m.turn(0, 0.04, 0, [[0.0306, 0], [0.0306, 0.06]], '#f0ece2', { n: 12 }) }],
  tub_jar: [(m) => { m.turn(0, 0, 0, [[0.034, 0], [0.036, 0.045]], 'A', { n: 14 }); m.turn(0, 0.045, 0, [[0.037, 0], [0.037, 0.018], [0, 0.019]], '#26262a', { n: 14 }) }],
  belt_seam: [(m) => {
    m.box(0,0,0,.485,.001,.009,'#242629|cloth',{r:0})
    for (const side of [-1,1]) m.box(side*.219,0,.032,.028,.001,.023,'#777e83|cloth',{r:0})
  }],
  treadmill: [(m) => { m.box(0, 0.03, 0, 0.78, 0.13, 1.85, '#222427', { r: 0.03, n: 2 }); m.box(0, 0.161, -0.03, 0.52, 0.006, 1.6, '#3a3d40|cloth', { r: 0 }); for (const s of [-1, 1]) { m.box(s * 0.33, 0.15, -0.03, 0.1, 0.05, 1.62, '#8f959a|steel', { r: 0.01 }); m.rod([[s * 0.34, 0.12, 0.82], [s * 0.34, 0.75, 0.74], [s * 0.33, 1.18, 0.66]], 0.028, '#b9bec2|steel'); m.rod([[s * 0.33, 1.02, 0.7], [s * 0.33, 0.98, 0.5], [s * 0.33, 0.98, 0.18]], 0.02, '#1c1d20') } consoleCase(m,true) }, 0.78, 1.8, 1.35],
  crank: [(m) => {
    m.leg(0,0,0,0,0,axle.radius,.02,.014,'#979a9a|steel',12)
    m.leg(-.013,0,0,.013,0,0,.026,.026,'#34363b|steel',16)
  }],
  pedal: [(m) => {
    m.leg(-.077,0,0,.077,0,0,.007,.007,'#84878b|steel',10)
    m.box(0,-.012,0,.117,.022,.107,'#26282a',{r:.006})
    for (const z of [-.043,0,.043]) m.box(0,.01,z,.106,axle.pad-.01,.012,'#44474a|steel',{r:.002})
    for (const z of [-.054,.054]) m.box(0,-.005,z,.063,.009,.005,'#c37621',{r:.002})
  }],
  bike: [(m) => { for (const z of [-0.45, 0.5]) m.leg(-0.27, 0.03, z, 0.27, 0.03, z, 0.028, 0.028, '#25272a', 10); m.rod([[0, 0.05, -0.45], [0, 0.32, -0.1], [0, 0.34, 0.2], [0, 0.05, 0.5]], 0.035, '#25272a'); m.turn(0.05, 0.3, 0.3, [[0, 0], [0.24, 0.006], [0.24, 0.05], [0, 0.056]], '#9aa0a5|steel', { n: 28, rz: PI / 2 }); m.leg(0, 0.3, -0.2, 0, 0.884, -0.3, 0.024, 0.02, '#aeb4b8|steel'); m.pad(0, 0.87, -0.32, 0.2, 0.07, 0.28, '#1a1b1d', { e: 0.75 }); m.leg(0, 0.32, 0.28, 0, 1.1, 0.4, 0.026, 0.022, '#25272a'); m.rod([[-0.22, 1.14, 0.18], [-0.2, 1.16, 0.38], [0, 1.12, 0.42], [0.2, 1.16, 0.38], [0.22, 1.14, 0.18]], 0.016, '#1a1b1d'); consoleCase(m,false) }, 0.5, 1.2, 1.2],
  dumbbell: [(m) => { m.leg(0, 0, -0.08, 0, 0, 0.08, 0.014, 0.014, CHROME, 10); for (const s of [-1, 1]) m.leg(0, 0, s * 0.07, 0, 0, s * 0.145, 0.052, 0.052, '#1f2022', 6) }],
  kettlebell: [(m) => { m.ball(0, 0.095, 0, 0.1, 0.095, 0.1, 'A', { n: 14, m: 10 }); m.rod([[-0.06, 0.16, 0], [-0.07, 0.24, 0], [0, 0.27, 0], [0.07, 0.24, 0], [0.06, 0.16, 0]], 0.014, '#2a2b2e') }],
  weight: [(m) => { m.turn(0, 0, 0, [[0.03, 0], [0.2, 0], [0.222, 0.012], [0.222, 0.034], [0.2, 0.046], [0.1, 0.04], [0.03, 0.05]], 'A', { n: 26 }) }],
  bench: [(m) => { m.pad(0, 0.4, 0, 0.3, 0.09, 1.2, 'A', { e: 0.4 }); for (const z of [-0.45, 0.45]) { m.leg(0, 0.03, z, 0, 0.42, z * 0.8, 0.03, 0.03, IRON); m.leg(-0.24, 0.03, z, 0.24, 0.03, z, 0.025, 0.025, IRON) } }, 0.34, 1.2, 0.48],
  swiss: [(m) => { m.ball(0, 0.33, 0, 0.34, 0.33, 0.34, 'A|glaze', { n: 24, m: 16 }) }, 0.6, 0.6, 0.66],
  mat_roll: [(m) => m.leg(-0.3, 0.06, 0, 0.3, 0.06, 0, 0.06, 0.06, 'A', 14)],
  massage: [(m) => {
    const cotton = '#faf7ef|cloth'
    m.box(0,.13,0,.584,.06,1.682,'B.8')
    m.box(0,.496,0,.734,.062,1.96,'B.82',{ r:.016 })
    for (const s of [-1,1]) {
      m.box(0,.046,s*.793,.574,.46,.041,'B')
      m.box(s*.286,.407,0,.051,.098,1.754,'B')
      m.box(s*.286,.553,0,.015,.015,1.78,GOLD)
      for (const t of [-1,1]) {
        m.box(s*.26,0,t*.806,.079,.504,.08,'B.9')
        m.box(s*.26,0,t*.806,.082,.028,.083,GOLD)
        m.pad(s*.097,.191,t*.556,.218,.057,.344,cotton)
        m.pad(s*.097,.244,t*.556,.216,.047,.335,'A')
      }
    }
    m.pad(0,.544,0,.789,.136,1.983,cotton,{e:.237,n:32})
    m.box(0,.667,.397,.792,.018,.847,'A')
    for (const s of [-1,1]) {
      // Weighted folds of the runner over each long edge.
      m.box(s*.39,.482,.397,.022,.199,.846,'A.94',{rx:.008,rz:s*.05})
      m.box(s*.396,.487,.397,.016,.019,.848,'A.72',{rx:.008})
      m.box(0,.683,.397+s*.389,.774,.003,.017,'A.79')
    }
    m.pad(0,.663,-.702,.481,.083,.33,cotton,{e:.53})
    m.pad(0,.672,-.682,.47,.08,.274,cotton,{e:.58})
    m.pad(0,.68,.713,.553,.064,.184,'A.94',{e:.71})
  }, .8,1.985,.694],
  towels: [(m) => { for (let i = 0; i < 3; i++) for (let j = 0; j < 3 - i; j++) { const x = (j - (2 - i) / 2) * 0.13, y = 0.06 + i * 0.105; m.leg(x, y, -0.16, x, y, 0.16, 0.06, 0.06, 'A', 14); m.ring(x, y, 0.161, 0.033, 0.005, '#e4dccd', { rx: 0, n: 14, k: 4 }) } }],
  stones: [(m) => { let y = 0; for (const s of [0.07, 0.055, 0.04]) { m.ball(0, y + s * 0.4, 0, s, s * 0.42, s * 0.86, '#4d4c4a', { n: 12, m: 8 }); y += s * 0.8 } }],
  // ---- shops
  hanger: [(m) => { const s = new THREE.Shape(); s.moveTo(-0.19, 0); s.quadraticCurveTo(-0.06, 0.07, 0, 0.07); s.quadraticCurveTo(0.06, 0.07, 0.19, 0); s.lineTo(0.22, -0.24); s.lineTo(0.15, -0.25); s.lineTo(0.165, -0.78); s.quadraticCurveTo(0, -0.83, -0.165, -0.78); s.lineTo(-0.15, -0.25); s.lineTo(-0.22, -0.24); s.closePath(); m.add(new THREE.ExtrudeGeometry(s, { depth: 0.022, bevelEnabled: true, bevelSize: 0.008, bevelThickness: 0.012, bevelSegments: 1, curveSegments: 3 }), 'A', m.place(0, 0, -0.011)); m.rod([[0, 0.06, 0], [0, 0.12, 0], [0.025, 0.145, 0], [0.012, 0.165, 0], [-0.012, 0.155, 0]], 0.0035, CHROME, { k: 4 }) }],
  folded: [(m) => { m.pad(0, 0, 0, 0.32, 0.05, 0.26, 'A', { e: 0.4 }) }],
  handbag: [(m) => { m.box(0, 0, 0, 0.3, 0.2, 0.12, 'A', { r: 0.03, n: 2 }); m.rod([[-0.09, 0.19, 0], [-0.08, 0.31, 0], [0.08, 0.31, 0], [0.09, 0.19, 0]], 0.008, 'A.8'); m.box(0, 0.12, 0.062, 0.05, 0.025, 0.006, GOLD) }],
  shoes: [(m) => { for (const s of [-1, 1]) { m.pad(s * 0.055, 0, 0.04, 0.09, 0.07, 0.24, 'A', { e: 0.7 }); m.pad(s * 0.055, 0.03, -0.05, 0.075, 0.08, 0.1, 'A.8', { e: 0.6 }) } }],
  tin: [(m) => { m.turn(0, 0, 0, [[0.036, 0], [0.037, 0.004], [0.037, 0.1], [0.035, 0.104], [0, 0.102]], 'A', { n: 14 }) }], carton: [(m) => m.box(0, 0, 0, 0.13, 0.21, 0.06, 'A', { r: 0.003 })],
  crate_fruit: [(m) => { for (let i = 0; i < 26; i++) m.ball(m.rnd(-0.24, 0.24), 0.035 + m.rnd(0, 0.05), m.rnd(-0.24, 0.24), 0.045, 0.042, 0.045, i % 6 ? 'A' : 'A.85', { n: 9, m: 7 }) }],
  // ---- bits and pieces
  arrangement: [(m) => { m.turn(0, 0, 0, [[0.13, 0], [0.17, 0.05], [0.13, 0.62], [0.17, 0.72], [0.15, 0.71], [0, 0.65]], 'B', { n: 20 }); for (let i = 0; i < 34; i++) { const a = i * 2.4, r = 0.1 + 0.42 * m.rnd(), h = 0.95 + 0.6 * m.rnd() - r * 0.5; m.rod([[0, 0.66, 0], [Math.sin(a) * r * 0.5, h * 0.8, Math.cos(a) * r * 0.5], [Math.sin(a) * r, h, Math.cos(a) * r]], 0.004, '#50713f', { k: 4, n: 4 }); if (i % 3) m.ball(Math.sin(a) * r, h, Math.cos(a) * r, 0.03, 0.1, 0.03, i % 2 ? 'A' : '#e0a63f|food', { rx: Math.cos(a) * 0.7, rz: -Math.sin(a) * 0.7, n: 8, m: 6 }); else m.ball(Math.sin(a) * r * 1.15, h - 0.08, Math.cos(a) * r * 1.15, 0.05, 0.012, 0.2, '#4b7a44|food', { ry: a, rx: 0.5, n: 8, m: 5 }) } }, 0.4, 0.4, 1.5],
  planter: [(m) => m.turn(0, 0, 0, [[0.17, 0], [0.2, 0.02], [0.27, 0.4], [0.275, 0.43], [0.25, 0.42], [0.24, 0.37], [0, 0.37]], 'A', { n: 26 }), 0.5, 0.5, 0.42],
  trail: [(m) => { for (let i = 0; i < 15; i++) { const x = m.rnd(-0.5, 0.5), z = m.rnd(-0.08, 0.1), l = m.rnd(0.14, 0.5); m.rod([[x, 0, z], [x + 0.02, -l * 0.5, z + 0.04], [x, -l, z + 0.03]], 0.0025, '#4a6a3c', { k: 3, n: 4 }); for (let j = 0; j < 7; j++) m.ball(x + m.rnd(-0.035, 0.035), -l * (j / 7), z + 0.03 + m.rnd(-0.03, 0.03), 0.026, 0.009, 0.036, ['#5a8a48|food', '#72a158|food', '#46743b|food'][j % 3], { rx: 0.9, ry: m.rnd(0, 6), n: 6, m: 4 }) } }],
  bag: [(m) => { m.pad(0, 0, 0, 0.34, 0.34, 0.17, 'A', { e: 0.55 }); m.rod([[-0.08, 0.32, 0], [-0.06, 0.42, 0], [0.06, 0.42, 0], [0.08, 0.32, 0]], 0.009, 'A.7') }],
  vent: [(m) => { m.box(0, 0, 0, 0.6, 0.012, 0.6, '#e4e1da', { r: 0 }); for (let i = 0; i < 6; i++) m.box(0, -0.004, -0.2 + i * 0.08, 0.5, 0.004, 0.02, '#8d8a83', { r: 0 }) }],
  // ---- in the hand
  fork: [(m) => { m.leg(0, 0, 0, 0, 0, 0.12, 0.004, 0.0028, CHROME, 6); m.box(0, -0.0015, 0.145, 0.02, 0.003, 0.05, CHROME, { r: 0 }) }],
  knife: [(m) => { m.box(0, -0.008, 0.02, 0.016, 0.022, 0.12, '#2a2523'); m.box(0, -0.01, 0.17, 0.003, 0.034, 0.2, CHROME, { r: 0 }) }],
  tongs: [(m) => { for (const s of [-1, 1]) m.leg(s * 0.004, 0, 0, s * 0.02, -0.02, 0.22, 0.005, 0.006, CHROME, 5) }],
  // what staff clean and tidy with: a broom held by its middle, a watering can by its handle, a cloth
  broom: [(m) => { m.leg(0, -0.75, 0, 0, 0.6, 0, 0.011, 0.011, '#b98a55|wood', 8); m.box(0, -0.82, 0, 0.3, 0.05, 0.05, '#7a4a2f|wood'); m.box(0, -0.92, 0, 0.32, 0.11, 0.06, '#d9b56a|cane', { r: 0.02 }) }],
  can: [(m) => { m.turn(0, -0.24, 0, [[0.085, 0], [0.09, 0.01], [0.08, 0.16], [0.05, 0.18], [0.045, 0.185]], '#5f7f6d|steel', { n: 20 }); m.rod([[0, -0.07, -0.05], [0, 0, -0.06], [0, 0.005, 0.03], [0, -0.07, 0.05]], 0.008, '#5f7f6d|steel'); m.leg(0, -0.19, 0.07, 0, -0.06, 0.25, 0.013, 0.009, '#5f7f6d|steel', 10); m.ball(0, -0.055, 0.255, 0.025, 0.02, 0.012, '#5f7f6d|steel') }],
  cloth: [(m) => m.pad(0, 0, 0, 0.17, 0.035, 0.13, '#e8ecea|cloth')],
  jug: [(m) => { m.turn(0, 0, 0, [[0.038, 0], [0.044, 0.01], [0.036, 0.075], [0.041, 0.1], [0.038, 0.1], [0.034, 0.08], [0, 0.078]], CHROME, { n: 16 }); m.rod([[0.042, 0.09, 0], [0.072, 0.075, 0], [0.066, 0.03, 0], [0.044, 0.022, 0]], 0.005, CHROME) }],
  // ---- parts of rooms, a metre each way before they're sized
  rod: [(m) => m.leg(0, -0.5, 0, 0, 0.5, 0, 1, 1, 'A', 10)],
  rod_cut: [(m) => m.leg(0, -0.5, 0, 0, 0.5, 0, 1, 1, 'A', 10)],
  // clear roofing, a metre square
  sheet_clear: [(m) => m.see(() => m.box(0, 0, 0, 1, 0.012, 1, 'A', { r: 0 }))],
  old_tree: [(m) => wood(m, 'A')],
  column: [(m) => { m.box(0, 0, 0, 0.62, 0.035, 0.62, 'B', { r: 0 }); m.turn(0, 0.035, 0, [[0.29, 0], [0.3, 0.012], [0.25, 0.03], [0.22, 0.045]], 'B', { n: 26 }); m.turn(0, 0.075, 0, [[0.215, 0], [0.218, 0.3], [0.185, 0.8]], 'A', { n: 26 }); m.turn(0, 0.87, 0, [[0.2, 0], [0.21, 0.012], [0.19, 0.02], [0.22, 0.05], [0.29, 0.085], [0.27, 0.09]], 'B', { n: 26 }); m.box(0, 0.955, 0, 0.62, 0.045, 0.62, 'B', { r: 0 }); for (let i = 0; i < 12; i++) m.ball(Math.sin(i * 0.524) * 0.23, 0.915, Math.cos(i * 0.524) * 0.23, 0.045, 0.028, 0.03, 'B', { ry: i * 0.524, n: 7, m: 5 }) }],
  curtain: [(m) => { const n = 60, P = [], I = []; for (let j = 0; j < 2; j++) for (let i = 0; i <= n; i++) P.push(i / n - 0.5, j, Math.sin(i * 0.95) * 0.5 * (0.85 + 0.15 * Math.sin(i * 0.31))); for (let i = 0; i < n; i++) I.push(i, i + 1, i + n + 1, i + 1, i + n + 2, i + n + 1); const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3)); g.setIndex(I); g.computeVertexNormals(); m.add(g, 'A') }],
  // hinged at x = 0, reaching to x = 1
  door: [(m) => { m.box(0.5, 0, 0, 0.99, 1, 0.045, 'A', { r: 0.004 }); for (const y of [0.08, 0.55]) m.box(0.5, y, 0, 0.7, 0.36, 0.056, 'A.86', { r: 0.004 }); for (const z of [-1, 1]) m.leg(0.9, 0.36, z * 0.065, 0.9, 0.54, z * 0.065, 0.012, 0.012, 'B', 8) }],
  door_glass: [(m) => { for (const x of [0.035, 0.965]) m.box(x, 0, 0, 0.07, 1, 0.045, 'A', { r: 0.004 }); m.box(0.5, 0, 0, 0.87, 0.09, 0.045, 'A', { r: 0.004 }); m.box(0.5, 0.955, 0, 0.87, 0.045, 0.045, 'A', { r: 0.004 }); for (const z of [-1, 1]) m.leg(0.9, 0.3, z * 0.06, 0.9, 0.62, z * 0.06, 0.014, 0.014, 'B', 8); m.see(() => m.box(0.5, 0.09, 0, 0.87, 0.865, 0.008, CLEAR, { r: 0 })) }],
  sculpture: [(m) => { for (const [w, q] of [[0, 1], [2.1, 0.85], [4.2, 0.92]]) m.rod(Array.from({ length: 15 }, (_, i) => { const t = i / 14, a = w + t * 7.5; return [Math.cos(a) * 0.42 * Math.sin(t * 2.7 + 0.35), t * q, Math.sin(a) * 0.42 * Math.sin(t * 2.7 + 0.35)] }), 0.045, CHROME, { n: 90, k: 9 }) }],
  barbell: [(m) => { m.leg(-1.05, 0, 0, 1.05, 0, 0, 0.014, 0.014, CHROME, 10); for (const s of [-1, 1]) { m.leg(s * 0.72, 0, 0, s * 0.78, 0, 0, 0.225, 0.225, 'A', 24); m.leg(s * 0.79, 0, 0, s * 0.83, 0, 0, 0.16, 0.16, '#1f2022', 20) } }],
  sink: [(m) => { m.turn(0, 0, 0, [[0.12, 0], [0.2, 0.05], [0.225, 0.13], [0.21, 0.13], [0.17, 0.05], [0, 0.03]], CHINA, { n: 26 }); m.rod([[0, 0, -0.24], [0, 0.26, -0.24], [0, 0.29, -0.16], [0, 0.24, -0.1]], 0.011, CHROME) }],
  // a gas log fire, a metre across: a few logs on embers. The flames are painted by whichever room has one.
  flames: [(m) => {
    for (const [x, z, r] of [[-0.25, 0.05, 0.16], [0.2, 0.06, -0.14], [-0.02, -0.04, 0.05], [0.02, 0.12, 0.3]]) m.leg(x - 0.2, 0.05 - r * 0.2, z - r * 0.2, x + 0.2, 0.05 + r * 0.2, z + r * 0.2, 0.034, 0.028, '#2c1d14|wood', 9)
    for (let i = 0; i < 22; i++) { const x = -0.42 + i * 0.04, z = 0.02 + 0.07 * Math.sin(i * 2.3); m.ball(x, 0.03, z, 0.018, 0.012, 0.016, ['#ff6a1c|glow', '#c9380c|glow', '#3a1a10|wood'][i % 3], { n: 6, m: 4 }) }
  }],
  // a gaming machine: a tall cabinet, two lit screens, a shelf of buttons
  machine: [(m) => { m.box(0, 0, -0.06, 0.62, 1.2, 0.5, '#17181b|glaze', { r: 0.02 }); m.box(0, 1.16, -0.1, 0.62, 0.52, 0.32, '#17181b|glaze', { r: 0.02 }); m.box(0, 0.6, 0.24, 0.6, 0.07, 0.2, '#2a2b30|glaze', { r: 0.015, rx: 0.14 }); for (let i = 0; i < 5; i++) m.leg(-0.2 + i * 0.1, 0.672, 0.27, -0.2 + i * 0.1, 0.682, 0.27, 0.02, 0.02, ['#ff9b54|glow', '#6fd1ff|glow'][i % 2], 10); m.box(0, 0.78, 0.192, 0.5, 0.33, 0.01, 'A'); m.box(0, 1.24, 0.062, 0.5, 0.34, 0.01, 'B'); m.box(0, 1.66, -0.09, 0.56, 0.05, 0.3, 'A') }, 0.64, 0.66, 1.7],
  keg: [(m) => m.turn(0, 0, 0, [[0.17, 0], [0.195, 0.01], [0.195, 0.05], [0.185, 0.07], [0.2, 0.1], [0.203, 0.2], [0.196, 0.21], [0.203, 0.22], [0.203, 0.38], [0.196, 0.39], [0.203, 0.4], [0.2, 0.5], [0.185, 0.53], [0.195, 0.55], [0.195, 0.6], [0.18, 0.6], [0.17, 0.55], [0, 0.545]], CHROME, { n: 22 }), 0.4, 0.4, 0.6],
  extinguisher: [(m) => { m.turn(0, 0, 0, [[0.07, 0], [0.075, 0.02], [0.075, 0.36], [0.05, 0.42], [0.02, 0.44], [0.02, 0.48], [0, 0.49]], '#b32a25|glaze', { n: 16 }) }],
}
// what each is made of unless its colour says otherwise, and the colours it comes in if none are given
const W = 'wood', S = 'steel', L = 'leather', CL = 'cloth', VE = 'velvet', GZ = 'glaze', BR = 'brass', DW = '#2b2624', WALNUT = '#6a4630'
export const MADE = {
  picnic: [W],
  massage: [CL,W,'#b3b498',WALNUT],
  chair_mid: [W, W], chair_bent: [W], chair_tub: [VE, W, , WALNUT], chair_pad: [L, W, , DW], chair_cafe: [W], chair_shell: [CL, BR, , '#b98f4a'], chair_gold: [BR, CL, , '#f3ecdc'], desk_chair: [CL], stool_ring: [W, S, , DW], stool_back: [L, W, , DW], stool_drum: [W], stool_turned: [L, W, '#1d1c1d', '#4a2a1c'], stool_board: [W, S, '#b98a55', '#1c1d1f'], stool_oval: [L, W, '#39452f', '#3a241a'], stool_disc: [L, W, '#8d8872', '#5a3822'], chair_hoop: [VE, BR, '#15493c', '#b08a4e'],
  arm_tub: [VE, W, , WALNUT], arm_curl: [VE, , '#b8401f'], arm_open: [CL, W, , WALNUT], arm_wing: [CL, W, , WALNUT], pad: [CL], block: [CL], scatter: [CL], tuft: [L], chester: [L], machine: ['glow', 'glow', '#8a3fb8', '#e0a02c'], pouf: [VE], pedestal: [S], tulip: [BR], leg: [W], round: [W], drape: [CL], setting: [CL], napkin: [CL], posy: ['food', GZ, '#e58fa2', '#d9d2c4'], orchid: ['paint', GZ, , '#efe9dc'], menu: [], book: [], books: [],
  espresso: [GZ], grinder: [GZ, , '#2a2b2d'], taps: ['steel', , '#c3c8ca'], spirit: ['bottle'], tall_bottle: ['bottle'], squat: ['bottle'], chafer: ['food', , '#c9853c'], paper_cup: ['paint', , '#d9b48a'], cup_stack: ['paint', , '#f2ede2'],
  dome: [S], globe: [BR, , '#c79a4a'], wicker: ['cane', , '#c39a62'], cone: [BR, , '#b98a42'], flare: [S, , '#1d1b19'], drum: ['glow', , '#f6e3bd'], hoop: [BR, , '#b98a42'], table_lamp: [GZ, , '#3f6f8a'], floor_lamp: [BR, , '#8d7040'], sconce: [BR, , '#c79a4a'], tube: [BR, , '#8d7040'], fan: [S, W, '#3a3632', WALNUT], spot: [S, , '#1f2022'],
  salon_chair: [L, , '#1f2123'], basin: [L, GZ, '#1f2123', '#26282a'], dryer: ['glaze', , '#1c1d1f'], brushes: ['glaze', , '#1f2123'], product: ['glaze'], tub_jar: ['glaze'], treadmill: ['paint', , '#c9cdd0'], bike: ['glow', , '#8cc6dc'], kettlebell: ['paint'], weight: ['paint', , '#232426'], barbell: ['paint', , '#232426'], bench: [L, , '#1f2123'], swiss: ['glaze'], mat_roll: [CL], massage: [CL, W, '#cfe0d6', '#8a6a50'], towels: ['velvet', , '#faf6ec'],
  hanger: [CL], folded: [CL], handbag: [L], shoes: [L], tin: ['glaze'], carton: ['paint'], crate_fruit: ['food'], arrangement: ['food', GZ, '#d8462f', '#2b2a2c'], planter: ['concrete', , '#d9d3c6'], bag: [L], rod: [S, , '#2a2826'], rod_cut: [S, , '#2a2826'], sheet_clear: ['glaze', , '#dfe8e6'], old_tree: ['bark', , '#6a5746'], column: ['marble', BR, , '#c79a4a'], curtain: [CL], door: [W, BR, '#7a5338', '#c79a4a'], door_glass: ['paint', BR, '#3d3a36', '#c79a4a'],
}
// cut through along with the walls; everything else is either all there or not there
export const SLICED = new Set(['door', 'door_glass', 'column', 'curtain', 'sculpture', 'rod_cut'])
// too small to bother casting a shadow
export const SMALL = new Set(['setting', 'phone', 'napkin', 'plate', 'bowl', 'menu', 'candle', 'shakers', 'fork', 'knife', 'tongs', 'broom', 'can', 'cloth', 'jug', 'vent', 'spot', 'tube', 'dumbbell', 'brush', 'product', 'tub_jar', 'tin', 'squat', 'spirit', 'tall_bottle', 'wine_bottle', 'glasses', 'tumblers', 'cup_stack', 'croissant', 'muffin', 'doughnut', 'cake', 'burger', 'eggs', 'salad', 'steak', 'roast', 'pasta', 'pizza', 'fish', 'fruit', 'posy', 'book', 'books'])
export const names = Object.keys(LIB)

// ---- built once, kept for the life of the page
const built = new Map()
export function model(name, recipe = LIB[name]?.[0]) {
  if (!recipe) throw new Error(`no such model: ${name}`)
  if (built.has(recipe)) return built.get(recipe)
  const m = new Mold(), o = {}
  recipe(m)
  for (const [k, b] of Object.entries(m.parts)) { if (!b.i.length) continue; const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(b.p, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(b.n, 3)); g.setAttribute('color', new THREE.Float32BufferAttribute(b.c, 3)); g.setAttribute('kind', new THREE.Float32BufferAttribute(b.k, 2)); g.setIndex(b.i); g.computeBoundingSphere(); o[k] = g } built.set(recipe, o); return o
}
export const size = (name) => LIB[name]?.slice(1)
// the vertex half of a model's material: which colour and which stuff each point is
export const TINTS = { decl: 'attribute vec2 kind; attribute vec4 tintA, tintB;\nvarying vec4 vEdge; varying float vMat; varying vec3 vLo;\n', color: '#include <color_vertex>\nvEdge = vec4(0.); vLo = position * vec3(length(instanceMatrix[0].xyz), length(instanceMatrix[1].xyz), length(instanceMatrix[2].xyz)) + instanceMatrix[3].xyz * 1.7; vMat = kind.x + .5; if (kind.y > 1.5) { vColor = color * tintB.rgb; vMat = (kind.x < 0. ? tintB.a : kind.x) + .5; } else if (kind.y > .5) { vColor = color * tintA.rgb; vMat = (kind.x < 0. ? tintA.a : kind.x) + .5; }' }
export const GLOW = MAT.glow
