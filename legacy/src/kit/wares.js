// Puts models from props.js into the scene. Furniture stays where a room put it, though chairs, doors and clothes on a rail can move a little; food, drinks and tools come and go with the people using them.
import * as THREE from 'three'
import { dashboards } from './world/cardio.js'
import { reflectSurface } from './film/reflection.js'
import { LIP, PIT, lipOf } from './geo.js'
import { BEVEL, PATTERN, pictures, surface } from './surface.js'
import { SLICED, SMALL, TINTS, MADE, model } from './props.js'
import { of, read } from './surface.js'

export const lit = { value: 0.75 }  // how brightly lamps and screens shine: more after dark
const M = new THREE.Matrix4(), N = new THREE.Matrix4(), Q = new THREE.Quaternion(), E = new THREE.Euler(0, 0, 0, 'YXZ'), P = new THREE.Vector3(), S = new THREE.Vector3(), pics = { get value() { return pictures() } }

// The colour part of every surface, whether drawn by a kit or a model: patterns first, then lines between boards, then the plain colour things show where they're cut through
export function painted(sh, air, solid) {
  if (air) Object.assign(sh.uniforms, lipOf(air), { pit: air.pit, pitT: air.pitT, pitY: air.pitY }); surface(sh, { lit, pictures: pics, rainfall: air?.rain })
  reflectSurface(sh, air?.mirror)
  sh.fragmentShader = (air ? PIT + LIP : '') + 'varying vec2 vSt; varying vec3 vWo;\n' + sh.fragmentShader.replace('#include <color_fragment>', '#include <color_fragment>\n' + (air ? 'if (opened(vWo) || lipped(vWo)) discard;\n' : '') + PATTERN + 'float sw = fwidth(vSt.x), sl = smoothstep(.84 - sw, .94, fract(vSt.x)); diffuseColor.rgb *= 1. - vSt.y * mix(sl, .14, smoothstep(.25, .7, sw));' + (solid ? `\nif (!gl_FrontFacing) { diffuseColor.rgb = vec3(${new THREE.Color(solid).toArray().map((x) => x.toFixed(4)).join()}); sMetal = 0.; sRough = 1.; }` : ''))
}
// Glass: clear when you look straight at it, with a sheen at a glancing angle and where light catches it
export const SHEEN = (most, base, edge, extra = '') => `float graze = 1. - abs(dot(normal, normalize(vViewPosition))); diffuseColor.a = min(${most}, ${base} + ${edge} * pow(graze, 3.) ${extra} + .3 * dot(reflectedLight.directSpecular + reflectedLight.indirectSpecular, vec3(.33)));\n#include <opaque_fragment>`

const HIDE = 'if ((modelMatrix * vec4(instanceMatrix[3].xyz, 1.)).y > high - .03) transformed *= 0.;'
// plane: what hides or slices the things in a room; roof: what slices the poles of a building that has nothing else to hide
function materials(keep, air, plane, roof, pantry = air?.film?.pantry) {
  const high = { get value() { return plane ? plane.constant : 1e5 } }, made = {}
  const make = (kind) => {
    const clear = kind === 'clear' || kind === 'clearcut', cut = kind === 'cut' || kind === 'clearcut' || kind === 'sliced', at = kind === 'sliced' ? roof : plane, mt = keep(new THREE.MeshStandardMaterial({ vertexColors: true, roughness: clear ? 0.06 : 0.82, side: THREE.DoubleSide, ...(clear ? { transparent: true, depthWrite: false } : {}), ...(cut && at ? { clippingPlanes: [at], clipShadows: true } : {}) })); if (!air) mt.defines.MOVING = ''
    mt.onBeforeCompile = (sh) => { sh.uniforms.high = high; sh.vertexShader = TINTS.decl + 'varying vec2 vSt; varying vec3 vWo; uniform float high;\n' + sh.vertexShader.replace('#include <color_vertex>', TINTS.color).replace('#include <begin_vertex>', `#include <begin_vertex>\nvSt = vec2(0.); ${cut || !plane ? '' : HIDE} vWo = (modelMatrix * instanceMatrix * vec4(transformed, 1.)).xyz;`)
      painted(sh, air, cut && !clear ? '#6b5f52' : null)
      if (clear) {
        sh.fragmentShader = sh.fragmentShader.replace('#include <opaque_fragment>', pantry ? SHEEN('.65', '.022', '.56') : SHEEN('.7', '.1', '.55'))
        pantry?.crystal(sh)
      } else pantry?.finish(sh)
    }
    mt.customProgramCacheKey = () => `ware ${kind} ${!!air} ${!!plane} ${!!pantry}`; return mt
  }
  // the shadow has to go when the thing does
  const shade = () => { const mt = keep(new THREE.MeshDepthMaterial({ depthPacking: THREE.RGBADepthPacking })); mt.onBeforeCompile = (sh) => { sh.uniforms.high = high; sh.vertexShader = 'uniform float high;\n' + sh.vertexShader.replace('#include <begin_vertex>', `#include <begin_vertex>\n${HIDE}`) }; mt.customProgramCacheKey = () => 'ware shade'; return mt }
  return (kind) => (made[kind] ??= kind === 'shade' ? shade() : make(kind))
}
// one mesh for all copies of one part of a model
function copies(name, part, n, mt, keep, moving, recipe) {
  const src = model(name, recipe)[part], g = keep(new THREE.BufferGeometry()); for (const [k, a] of Object.entries(src.attributes)) g.setAttribute(k, new THREE.BufferAttribute(a.array, a.itemSize)); g.setIndex(new THREE.BufferAttribute(src.index.array, 1)); g.boundingSphere = src.boundingSphere
  for (const k of ['tintA', 'tintB']) { const a = new THREE.InstancedBufferAttribute(new Float32Array(n * 4), 4); if (moving) a.setUsage(THREE.DynamicDrawUsage); g.setAttribute(k, a) } const m = new THREE.InstancedMesh(g, mt, n); if (moving) m.instanceMatrix.setUsage(THREE.DynamicDrawUsage); keep(m); return m
}
const tint = (a, i, o) => a.setXYZW(i, o.c.r, o.c.g, o.c.b, o.m)

export const place = (p, out = M) => out.compose(P.set(p.u, p.y, -p.v), Q.setFromEuler(E.set(p.tilt || 0, p.r, p.roll || 0)), S.set(...p.s))
// kit.props -> meshes in g
export function stock(props, g, plane, keep, air, roof = plane) {
  const by = new Map(); for (const p of props) { const k = p.name; (by.get(k) || by.set(k, []).get(k)).push(p); p.at = [] } const mat = materials(keep, air, plane, roof), all = []
  const pantry = air?.film?.pantry
  pantry?.ground(props, g, keep, plane)
  if (air?.film?.interactive && (by.has('treadmill') || by.has('bike'))) {
    const machines = props.filter(p => p.meter)
    if (machines.length) dashboards(machines,g,plane,keep,place)
  }
  for (const [name, L] of by) for (const part of Object.keys(model(name, pantry?.recipes[name]))) {
    const cut = SLICED.has(name), clear = part === 'clear', m = copies(name, part, L.length, mat(clear ? (cut ? 'clearcut' : 'clear') : name === 'rod_cut' ? 'sliced' : cut ? 'cut' : 'solid'), keep, false, pantry?.recipes[name]); L.forEach((p, i) => { m.setMatrixAt(i, place(p)); tint(m.geometry.attributes.tintA, i, p.A); tint(m.geometry.attributes.tintB, i, p.B); p.at.push([m, i]) })
    m.computeBoundingSphere(); if (m.boundingSphere) m.boundingSphere.radius += 0.6; m.receiveShadow = !clear; m.castShadow = !clear && !SMALL.has(name); if (!cut && m.castShadow) m.customDepthMaterial = mat('shade'); m.name = name; m.userData.small = SMALL.has(name); g.add(m); all.push(m)
    air?.film?.batches?.props(m)
  }
  return all
}
// slides something back along its own direction and turns it, or shows and hides it. Copies of a room follow the original.
export function move(p, back = 0, spin = 0, size = 1) {
  for (let q = p; q; q = q.twin) if (q.at?.length) { place(q); N.makeRotationY(spin); N.scale(S.set(size, size, size)); N.setPosition(0, 0, -back / q.s[2]); M.multiply(N); for (const [m, i] of q.at) { m.setMatrixAt(i, M); m.instanceMatrix.addUpdateRange(i * 16, 16); m.instanceMatrix.needsUpdate = true } }
}
// ---- things that come and go: put again every frame, as people are
export function things(scene, keep, most = 220, pantry) {
  const sets = new Map(), mat = materials(keep, null, null, pantry), tints = new Map(), of_ = (name, i, c) => { const k = `${name}${i}${c || ''}`; let o = tints.get(k); if (!o) tints.set(k, (o = made(name, i, c))); return o }
  const get = (name) => { let s = sets.get(name); if (!s) { s = { n: 0, L: Object.keys(model(name, pantry?.recipes[name])).map((part) => { const m = copies(name, part, most, mat(part === 'clear' ? 'clear' : 'solid'), keep, true, pantry?.recipes[name]); m.name = name; m.frustumCulled = false; m.receiveShadow = part !== 'clear'; m.count = 0; scene.add(m); return m }) }; sets.set(name, s) } return s }
  return {
    begin() { for (const s of sets.values()) s.n = 0 },
    put(name, matrix, a, b) { const s = get(name); if (s.n >= most) return; const A = of_(name, 0, a), B = of_(name, 1, b); for (const m of s.L) { m.setMatrixAt(s.n, matrix); tint(m.geometry.attributes.tintA, s.n, A); tint(m.geometry.attributes.tintB, s.n, B) } s.n++ },
    end() { for (const s of sets.values()) for (const m of s.L) { m.count = s.n; m.visible = s.n > 0; if (s.n) for (const a of [m.instanceMatrix, m.geometry.attributes.tintA, m.geometry.attributes.tintB]) { a.clearUpdateRanges(); a.addUpdateRange(0, s.n * a.itemSize); a.needsUpdate = true } } },
    get count() { let n = 0; for (const s of sets.values()) n += s.n; return n },
  }
}
// the colour and material something's made in: what was asked for, or how it usually comes
export const made = (name, i, col) => { const m = MADE[name] || []; return read(of(col || m[2 + i] || (i ? '#2b2624' : '#8d6a4a'), m[i] || 'paint')) }
