// Cars, drawn from a side outline: hatch, sedan, SUV, ute and van. Forward is +z.
import * as THREE from 'three'
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js'
import { THIN, send } from './people.js'

// lower body and cabin as [along, up] points from the back, in metres; wheels at ±axle
export const KIND = {
  hatch: { L: 4, W: 1.76, axle: 1.24, r: 0.31, body: [[-1.98, 0.3], [-2, 0.72], [-1.9, 0.92], [0.85, 0.94], [1.75, 0.76], [2, 0.6], [2, 0.28]], cab: [[-1.84, 0.92], [-1.5, 1.42], [0.1, 1.46], [0.98, 0.93]], bars: [-0.45] },
  sedan: { L: 4.7, W: 1.82, axle: 1.42, r: 0.33, body: [[-2.33, 0.3], [-2.35, 0.8], [-2.2, 0.94], [0.95, 0.92], [2.1, 0.76], [2.35, 0.6], [2.35, 0.28]], cab: [[-1.75, 0.93], [-0.95, 1.4], [0.25, 1.43], [1.15, 0.91]], bars: [-0.3] },
  suv: { L: 4.6, W: 1.9, axle: 1.36, r: 0.37, body: [[-2.28, 0.38], [-2.3, 0.95], [-2.2, 1.06], [0.9, 1.07], [2, 0.96], [2.3, 0.78], [2.3, 0.36]], cab: [[-2.12, 1.05], [-1.86, 1.65], [0.15, 1.69], [1, 1.06]], bars: [-1.05, -0.2] },
  ute: { L: 5.2, W: 1.9, axle: 1.58, r: 0.38, body: [[-2.58, 0.44], [-2.6, 1.02], [-0.65, 1.04], [1.15, 1.06], [2.3, 0.95], [2.6, 0.78], [2.6, 0.38]], cab: [[-0.7, 1.04], [-0.55, 1.68], [0.6, 1.7], [1.35, 1.05]], bars: [0.02], tray: true },
  van: { L: 4.5, W: 1.8, axle: 1.24, r: 0.33, body: [[-2.23, 0.32], [-2.25, 1.02], [-2.2, 1.12], [1.9, 1.12], [2.2, 0.9], [2.25, 0.3]], cab: [[-2.18, 1.12], [-2.05, 1.8], [1.35, 1.84], [1.9, 1.12]], bars: [-1.1, 0.05, 0.95], two: true },
}
// slot: 0 paint, 1 glass, 2 tyre, 3 front light, 4 back light, 5 trim, 6 roof (white on two-tone vans), 7 wheel. hub: the wheel's middle, and 1 for a back wheel or 2 for a front one.
function shape(q, body, small = false) {
  const parts = [], add = (g, slot, hub = [0, 0, 0, 0]) => { g = g.index ? g.toNonIndexed() : g; g.deleteAttribute('uv'); const n = g.attributes.position.count; g.setAttribute('slot', new THREE.Float32BufferAttribute(new Float32Array(n).fill(slot), 1)); g.setAttribute('hub', new THREE.Float32BufferAttribute(Array.from({ length: n }, () => hub).flat(), 4)); parts.push(g) }
  if (body) {
    body.build(q, add, body.cabin, body.driverSide)
    if (!body.cabin) return mergeGeometries(parts)
    // Draw the interior and paint first. Each model adds just one glass
    // draw, sharing the same instance transforms, suspension and visibility.
    const glass = [], opaque = []
    for (const g of parts) (g.attributes.slot.getX(0) === 1 ? glass : opaque).push(g)
    const geometry = mergeGeometries([...opaque,...glass])
    const n = opaque.reduce((sum,g) => sum+g.attributes.position.count,0)
    geometry.addGroup(0,n,0)
    geometry.addGroup(n,geometry.attributes.position.count-n,1)
    return geometry
  }
  const slab = (s, w, bevel, slot, x = 0) => { const g = new THREE.ExtrudeGeometry(s, { depth: w - bevel * 2, bevelEnabled: bevel > 0, bevelThickness: bevel, bevelSize: bevel * 0.6, bevelSegments: small ? 1 : 2, curveSegments: small ? 3 : 8 }); g.translate(0, 0, -(w - bevel * 2) / 2); g.rotateY(-Math.PI / 2); if (x) g.translate(x, 0, 0); add(g, slot) }, box = (x, y, z, w, h, d, slot) => { const g = new THREE.BoxGeometry(w, h, d); g.translate(x, y, z); add(g, slot) }
  const s = new THREE.Shape(), b = q.body, lo = b[0][1], R = q.r + 0.07; s.moveTo(...b[0]); for (const p of b.slice(1)) s.lineTo(...p); for (const a of [q.axle, -q.axle]) { const h = lo - q.r, k = Math.sqrt(R * R - h * h), e = Math.asin(h / R); s.lineTo(a + k, lo); s.absarc(a, q.r, R, e, Math.PI - e, false) } s.closePath(); slab(s, q.W, 0.07, 0)
  const cab = (f, dy = 0) => { const m = [(q.cab[0][0] + q.cab[3][0]) / 2, 0], o = new THREE.Shape(); q.cab.forEach(([x, y], i) => o[i ? 'lineTo' : 'moveTo'](m[0] + (x - m[0]) * f, y + dy)); o.closePath(); return o }; slab(cab(1), q.W - 0.3, 0.04, 1)
  const [A, B, D, F] = q.cab, rib = (p, r, t, ends) => { const o = new THREE.Shape(); o.moveTo(p[0] - t, p[1]); o.lineTo(r[0] - t, r[1] + 0.02); o.lineTo(r[0] + t, r[1] + 0.02); o.lineTo(p[0] + t, p[1]); o.closePath(); if (ends) for (const x of [-1, 1]) slab(o, 0.12, 0, q.two ? 6 : 0, x * (q.W / 2 - 0.18)); else slab(o, q.W - 0.24, 0, q.two ? 6 : 0) }; rib([A[0] + 0.02, A[1]], [B[0] + 0.02, B[1]], 0.07, true); rib([F[0] - 0.03, F[1]], [D[0], D[1]], 0.045, true); for (const x of q.bars) rib([x, A[1]], [x, B[1] + (D[1] - B[1]) * ((x - B[0]) / (D[0] - B[0]))], 0.045)
  { const o = new THREE.Shape(); o.moveTo(B[0] - 0.06, B[1] - 0.01); o.lineTo(B[0] + 0.05, B[1] + 0.06); o.lineTo(D[0] - 0.05, D[1] + 0.06); o.lineTo(D[0] + 0.06, D[1] - 0.01); o.closePath(); slab(o, q.W - 0.22, 0.04, q.two ? 6 : 0) }
  if (q.tray) box(0, 1.03, (A[0] - q.L / 2) / 2 - 0.02, q.W - 0.3, 0.05, q.L / 2 + A[0] - 0.22, 5)
  for (const x of [-1, 1]) { for (const z of [-q.axle, q.axle]) { const X = x * (q.W / 2 - 0.12), hub = [X, q.r, z, z > 0 ? 2 : 1], w = new THREE.CylinderGeometry(q.r, q.r, 0.2, small ? 10 : 22).rotateZ(Math.PI / 2); w.translate(X, q.r, z); add(w, 2, hub)
    if (small) {
      const disc = new THREE.CircleGeometry(q.r*.56, 9).rotateY(x*Math.PI/2)
      add(disc.translate(X+x*.108,q.r,z),7,hub)
      continue
    }
    const c = new THREE.CylinderGeometry(q.r * 0.16, q.r * 0.16, 0.03, 8).rotateZ(Math.PI / 2); c.translate(X + x * 0.105, q.r, z); add(c, 7, hub); const rim = new THREE.TorusGeometry(q.r * 0.6, q.r * 0.06, 4, 18).rotateY(Math.PI / 2); rim.translate(X + x * 0.1, q.r, z); add(rim, 7, hub); for (let i = 0; i < 5; i++) { const s = new THREE.BoxGeometry(0.025, q.r * 0.6, q.r * 0.15); s.translate(0, q.r * 0.3, 0); s.rotateX((i / 5) * 2 * Math.PI); s.translate(X + x * 0.1, q.r, z); add(s, 7, hub) } } const top = b.at(-2)[1]; box(x * (q.W / 2 - 0.3), top - 0.02, q.L / 2 + 0.02, 0.36, 0.13, 0.12, 3); box(x * (q.W / 2 - 0.24), b[1][1] - 0.1, -q.L / 2 - 0.02, 0.3, 0.16, 0.1, 4); box(x * (q.W / 2 + 0.06), A[1] + 0.06, F[0] - 0.12, 0.16, 0.11, 0.09, 0) }
  for (const e of [-1, 1]) box(0, lo + 0.24, e * (q.L / 2 + 0.03), 0.46, 0.11, 0.04, 6); box(0, lo + 0.08, q.L / 2 + 0.01, q.W - 0.5, 0.14, 0.06, 5); box(0, lo + 0.08, -q.L / 2 - 0.01, q.W - 0.5, 0.12, 0.06, 5); return mergeGeometries(parts.map((g) => { g.computeVertexNormals(); return g }))
}
// Wheels roll and the front ones steer; the body leans on its springs and the wheels stay down.
const TURN = `attribute float slot; attribute vec4 paint, move, hub; attribute vec2 seen; varying float vS; varying vec4 vP; varying vec3 vSeen;
  void rx(inout vec3 v, float a){ float c = cos(a), s = sin(a); v.yz = vec2(v.y * c - v.z * s, v.y * s + v.z * c); }
  void ride(inout vec3 p, inout vec3 n){
    if (hub.w > .5) { p -= hub.xyz; rx(p, move.x); rx(n, move.x); if (hub.w > 1.5) { float c = cos(move.y), s = sin(move.y); p.xz = vec2(p.x * c + p.z * s, p.z * c - p.x * s); n.xz = vec2(n.x * c + n.z * s, n.z * c - n.x * s); } p += hub.xyz; return; }
    p.y -= .35; rx(p, move.w); float c = cos(move.z), s = sin(move.z); p.xy = vec2(p.x * c - p.y * s, p.x * s + p.y * c); p.y += .35;
  }\n`
const M = new THREE.Matrix4(), Q = new THREE.Quaternion(), E = new THREE.Euler(0, 0, 0, 'YXZ'), P = new THREE.Vector3(), S = new THREE.Vector3()
export function cars(scene, keep, night, max = 130, body) {
  const make = (k, q, small) => {
    const g = keep(shape(q, small ? null : body, small)), paint = new THREE.InstancedBufferAttribute(new Float32Array(max * 4), 4); paint.setUsage(THREE.DynamicDrawUsage); g.setAttribute('paint', paint); const move = new THREE.InstancedBufferAttribute(new Float32Array(max * 4), 4), seen = new THREE.InstancedBufferAttribute(new Float32Array(max * 2), 2); for (const [k, v] of [['move', move], ['seen', seen]]) { v.setUsage(THREE.DynamicDrawUsage); g.setAttribute(k, v) }
    const mt = keep(new THREE.MeshStandardMaterial({ roughness: 0.3, metalness: 0.05 })); mt.defines.MOVING = ''; mt.onBeforeCompile = (sh) => { sh.uniforms.night = night; sh.vertexShader = TURN + sh.vertexShader.replace('#include <beginnormal_vertex>', 'vec3 bp = position, objectNormal = normal; ride(bp, objectNormal);').replace('#include <begin_vertex>', 'vec3 transformed = bp;\nvS = slot; vP = paint; vSeen = vec3(seen, sign(position.x));'); sh.fragmentShader = 'uniform float night; varying float vS; varying vec4 vP; varying vec3 vSeen;\n' + THIN + sh.fragmentShader.replace('#include <color_fragment>', '#include <color_fragment>\nif (vSeen.x < .995 && thinned(gl_FragCoord.xy) > vSeen.x) discard; diffuseColor.rgb = vS < .5 ? vP.rgb : vS < 1.5 ? vec3(.075, .1, .115) : vS < 2.5 ? vec3(.03) : vS < 3.5 ? vec3(.9, .9, .84) : vS < 4.5 ? vec3(.55, .03, .03) : vS < 5.5 ? vec3(.17, .175, .18) : vS < 6.5 ? vec3(.93, .92, .87) : vec3(.55, .57, .59);').replace('#include <roughnessmap_fragment>', '#include <roughnessmap_fragment>\nroughnessFactor = vS > .5 && vS < 1.5 ? .12 : vS > 1.5 && vS < 2.5 ? .95 : roughnessFactor;').replace('#include <emissivemap_fragment>', '#include <emissivemap_fragment>\nif (vS > 2.5 && vS < 4.5) { float back = step(3.5, vS), stop_ = step(1.5, vP.a) * step(vP.a, 2.5), rev = step(2.5, vP.a); totalEmissiveRadiance += (vS < 3.5 ? vec3(1., .9, .68) * 2.4 : mix(vec3(1., .06, .03) * (1.1 + stop_ * 2.), vec3(1., .97, .9) * 1.5, rev)) * min(1., vP.a) * max(night, max(stop_, rev) * back * .7); if (vSeen.y * vSeen.z > .5) { diffuseColor.rgb = vec3(.95, .5, .08); totalEmissiveRadiance = vec3(1., .42, .03) * 1.6; } }') }
    const init = mt.onBeforeCompile
    const full = !!body?.cabin && !small
    if (body) mt.onBeforeCompile = sh => { init(sh); body.finish(sh,full) }
    mt.customProgramCacheKey = () => full ? 'car-cabin' : body ? 'car-detail' : 'car'
    let materials = mt
    if (full) {
      const glass = keep(mt.clone())
      glass.transparent = true
      glass.depthWrite = false
      glass.side = THREE.DoubleSide
      glass.onBeforeCompile = mt.onBeforeCompile
      glass.customProgramCacheKey = () => 'car-windows'
      materials = [mt,glass]
    }
    const mesh = new THREE.InstancedMesh(g, materials, max); mesh.frustumCulled = false; mesh.receiveShadow = true; mesh.count = 0; scene.add(mesh)
    if (body?.dynamic || small) keep(mesh)
    return { mesh, paint, move, seen, n: 0 }
  }
  const all = small => Object.fromEntries(Object.entries(KIND).map(([k,q]) => [k, make(k,q,small)]))
  const sets = all(false), distant = body?.dynamic && all(true)
  const buckets = [...Object.values(sets), ...Object.values(distant || {})]
  const near = new WeakSet()
  return {
    // Fixed cars in driveways and parking rows use the same visibility
    // partition as the trees. Preserve car paint when reordering them.
    park(batches) {
      if (!batches) return
      for (const [k,s] of Object.entries(sets)) {
        if (s.n) batches.batch(s.mesh, make(k,KIND[k],true).mesh, 2.25, 32)
      }
    },
    begin() { for (const s of buckets) s.n = 0 },
    // on: 0 parked, 1 driving, 2 braking, 3 reversing. steer, lean and dip in radians; roll: how far the wheels have turned; blink: 1 left, -1 right.
    draw(c, x, y, z, a, { k = 1, on = 1, pitch = 0, bank = 0, steer = 0, roll = 0, lean = 0, dip = 0, blink = 0, pixels = Infinity } = {}) {
      const reduced = distant && pixels < (near.has(c) ? 51 : 61)
      if (distant) { if (reduced) near.delete(c); else near.add(c) }
      const s = (reduced ? distant : sets)[c.kind], i = s.n; if (i >= max || k < 0.02) return; s.mesh.setMatrixAt(i, M.compose(P.set(x, y, z), Q.setFromEuler(E.set(pitch, a, bank)), S.set(1, 1, 1))); s.paint.setXYZW(i, c.paint.r, c.paint.g, c.paint.b, on); s.move.setXYZW(i, roll % 6.283185, steer, lean, dip); s.seen.setXY(i, k, blink); s.n++ },
    end() { for (const s of buckets) { s.mesh.count = s.n; s.mesh.visible = s.n > 0; send(s.n, s.mesh.instanceMatrix, s.paint, s.move, s.seen) } },
  }
}
