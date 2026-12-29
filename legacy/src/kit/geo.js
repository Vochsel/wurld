import * as THREE from 'three'
export const pairs = (f) => { const o = []; for (let i = 0; i < f.length; i += 2) o.push([f[i], f[i + 1]]); return o }
export const areaOf = (r) => r.reduce((s, [x, y], i) => { const [a, b] = r[(i + 1) % r.length]; return s + x * b - a * y }, 0) / 2
export const ccw = (r) => (areaOf(r) < 0 ? [...r].reverse() : r)
export const inside = (x, y, r) => { let c = false; for (let i = 0, j = r.length - 1; i < r.length; j = i++) if (r[i][1] > y !== r[j][1] > y && x < ((r[j][0] - r[i][0]) * (y - r[i][1])) / (r[j][1] - r[i][1]) + r[i][0]) c = !c; return c }
// the same outline moved in by d metres (out, if negative)
export const inset = (r, d) => r.map(([x, y], i) => { const p = r[(i + r.length - 1) % r.length], q = r[(i + 1) % r.length], a = Math.hypot(x - p[0], y - p[1]) || 1, b = Math.hypot(q[0] - x, q[1] - y) || 1, n = [-(y - p[1]) / a, (x - p[0]) / a], m = [-(q[1] - y) / b, (q[0] - x) / b], k = Math.max(0.45, 1 + n[0] * m[0] + n[1] * m[1]); return [x + ((n[0] + m[0]) / k) * d, y + ((n[1] + m[1]) / k) * d] })
export const shapeOf = (ring, holes = []) => { const s = new THREE.Shape(ring.map(([x, y]) => new THREE.Vector2(x, y))); s.holes = holes.map((h) => new THREE.Path(h.map(([x, y]) => new THREE.Vector2(x, y)))); return s }
export const flatten = (g, y) => { g.rotateX(-Math.PI / 2); g.translate(0, y, 0); return g }  // x east, y up, north is -z
// the height of the ground anywhere, from the same rings the ground is drawn with
export const groundOf = (m) => { const n = m.heights[0].length; return (x, y) => { const r = Math.hypot(x, y), a = ((Math.atan2(y, x) / (2 * Math.PI)) * n + n) % n, j = Math.floor(a), f = a - j; let i = 1; while (i < m.rings.length - 1 && m.rings[i] < r) i++; const k = Math.min(1, (r - m.rings[i - 1]) / (m.rings[i] - m.rings[i - 1] || 1)), h = (q) => m.heights[q][j % n] * (1 - f) + m.heights[q][(j + 1) % n] * f; return h(i - 1) * (1 - k) + h(i) * k - (m.dip ? m.dip(x, y) : 0) } }
// Ground opened up over a room below street level: anything standing on it is left out. pit: middle (x, z) and half its width and depth; pitT: its turn; pitY: how high counts as above ground.
export const PIT = 'uniform vec4 pit; uniform float pitT, pitY; bool opened(vec3 p){ if (pit.z <= 0. || p.y < pitY) return false; vec2 d = p.xz - pit.xy; return all(lessThan(abs(vec2(d.x * cos(pitT) - d.y * sin(pitT), d.x * sin(pitT) + d.y * cos(pitT))), pit.zw)); }\n'
// a number from the first n letters of a venue's id, for whatever should differ from place to place. Ids are hex, or plain words.
export const numberOf = (id, n) => { const v = parseInt(id.slice(0, n), 16); return Number.isNaN(v) ? [...id].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7) : v }
export const dice = (s) => () => ((s = (s * 16807) % 2147483647) / 2147483647)

// Walls carry how far along and how high they are, so windows can be drawn on them; roofs carry -1.
// Can you see from one point to another over a set of buildings, each a footprint and the height of its top? Far quicker than testing every wall: only footprints the line crosses are looked at.
export function sightline(blocks) {
  const L = blocks.map(([r, top]) => { const X = r.map((p) => p[0]), Y = r.map((p) => p[1]); return { r, top, a: Math.min(...X), b: Math.max(...X), c: Math.min(...Y), d: Math.max(...Y) } })
  // e, g: points in the scene (north is -z); short: stop this many metres before g
  return (e, g, short = 0) => {
    const l = e.distanceTo(g), k = Math.max(0, 1 - short / (l || 1)), x = e.x, y = -e.z, dx = (g.x - e.x) * k, dy = (e.z - g.z) * k, h = e.y, dh = (g.y - e.y) * k, low = Math.min(h, h + dh)
    for (const q of L) {
      if (q.top <= low || Math.max(x, x + dx) < q.a || Math.min(x, x + dx) > q.b || Math.max(y, y + dy) < q.c || Math.min(y, y + dy) > q.d) continue
      const at = [0, 1]; for (let i = 0, j = q.r.length - 1; i < q.r.length; j = i++) { const [ax, ay] = q.r[j], ux = q.r[i][0] - ax, uy = q.r[i][1] - ay, det = dx * uy - dy * ux; if (Math.abs(det) < 1e-9) continue; const t = ((ax - x) * uy - (ay - y) * ux) / det, u = ((ax - x) * dy - (ay - y) * dx) / det; if (t > 0 && t < 1 && u >= 0 && u <= 1) at.push(t) }
      at.sort((a, b) => a - b); for (let i = 1; i < at.length; i++) { const a = at[i - 1], b = at[i], m = (a + b) / 2; if (Math.min(h + dh * a, h + dh * b) < q.top && inside(x + dx * m, y + dy * m, q.r)) return false }
    }
    return true
  }
}

export class Blocks {
  constructor() { this.p = []; this.n = []; this.w = []; this.c = [] }
  // tone: a shade, or red, green and blue
  tri(a, b, c, w, tone) {
    const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]], n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]], l = Math.hypot(...n) || 1
    this.p.push(...a, ...b, ...c); for (let i = 0; i < 3; i++) { this.n.push(n[0] / l, n[1] / l, n[2] / l); this.w.push(...(w ? w[i] : [-1, -1])); this.c.push(...(tone.length ? tone : [tone, tone, tone])) }
  }
  walls(ring, y0, y1, tone, foot = y0, up = ring) {
    let along = 0
    ring.forEach(([x, y], i) => {
      const [a, b] = ring[(i + 1) % ring.length], t = up[i], v = up[(i + 1) % ring.length], d = Math.hypot(a - x, b - y), p = [x, foot, -y], q = [a, foot, -b], r = [v[0], y1, -v[1]], s = [t[0], y1, -t[1]], lo = foot - y0, hi = y1 - y0
      this.tri(p, q, r, [[along, lo], [along + d, lo], [along + d, hi]], tone); this.tri(p, r, s, [[along, lo], [along + d, hi], [along, hi]], tone); along += d
    })
  }
  cap(ring, y, tone, holes = []) {
    const pts = [...ring, ...holes.flat()], f = THREE.ShapeUtils.triangulateShape(ring.map(([x, z]) => new THREE.Vector2(x, z)), holes.map((h) => h.map(([x, z]) => new THREE.Vector2(x, z))))
    for (const t of f) { const [a, b, c] = t.map((i) => [pts[i][0], y, -pts[i][1]]), up = (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2]) > 0; if (up) this.tri(a, b, c, null, tone); else this.tri(a, c, b, null, tone) }
  }
  geometry() { const g = new THREE.BufferGeometry(), a = (k, v, s) => g.setAttribute(k, new THREE.Float32BufferAttribute(v, s)); a('position', this.p, 3); a('normal', this.n, 3); a('wall', this.w, 2); a('color', this.c, 3); return g }
}

// The open room's walls nearest the camera are cut down to ankle height, so nothing in front of them is hidden.
// lipA: room's middle (x, z) and its turn (cos, sin); lipB: half its width and depth, floor height, distance to the outer wall in front; lipS: how far down the front, right, back and left walls are, 0 to 1
// lipN: for a room of any other shape, how many stretches of wall it has; lipE: where each runs, outside on its right; lipK: how far down it is, and how far out from it things go down with it
export const LIPS = 12
export const LIP = `uniform vec4 lipA, lipB, lipS, lipE[${LIPS}]; uniform vec3 lipK[${LIPS}]; uniform int lipN; bool lipped(vec3 p){ if (lipB.x <= 0. || p.y < lipB.z + .32) return false; if (lipN > 0) { float g = 0.; for (int i = 0; i < ${LIPS}; i++) { if (i >= lipN) break; vec2 t = lipE[i].zw - lipE[i].xy, c = vec2(p.x, -p.z) - lipE[i].xy; float L = length(t); t /= L; float s = dot(c, t), o = c.x * t.y - c.y * t.x; if (s > -.1 && s < L + .1 && o > -lipK[i].z && o < lipK[i].y) g = max(g, lipK[i].x); } return g > 0. && p.y > lipB.z + mix(1.75, .32, g); } vec2 d = vec2(p.x, -p.z) - lipA.xy, q = vec2(d.x * lipA.z + d.y * lipA.w, -d.x * lipA.w + d.y * lipA.z), e = abs(q) - lipB.xy; if (e.x > .22 || (q.y > 0. ? e.y > .22 : e.y > lipB.w)) return false; float k = 0.; if (e.x > -.205) k = q.x > 0. ? lipS.y : lipS.w; if (e.y > -.205) k = max(k, q.y > 0. ? lipS.z : lipS.x); return k > 0. && p.y > lipB.z + mix(1.75, .32, k); }\n`
export const lipOf = (air) => ({ lipA: air.lipA, lipB: air.lipB, lipS: air.lipS, lipN: air.lipN, lipE: air.lipE, lipK: air.lipK })
