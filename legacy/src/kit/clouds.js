// Clouds with real depth to them: a layer of soft, uneven vapour that the picture is marched through, lit by the sun and drifting on the wind.
// Close up they're the size of the neighbourhood and part around the venue; from far off they're full size.
import * as THREE from 'three'
import { FullScreenQuad, Pass } from 'three/examples/jsm/postprocessing/Pass.js'
import { dice } from './geo.js'

// A small block of noise that repeats: red is billows, green is finer wisps, blue is slow and smooth.
let made = null
export function noise() {
  if (made) return made; const S = 48, rnd = dice(4242), out = new Uint8Array(S * S * S * 4), worley = (cells) => { const p = Array.from({ length: cells ** 3 }, () => [rnd(), rnd(), rnd()]); return (x, y, z) => { const X = x * cells, Y = y * cells, Z = z * cells, a = Math.floor(X), b = Math.floor(Y), c = Math.floor(Z); let d = 9; for (let i = -1; i < 2; i++) for (let j = -1; j < 2; j++) for (let k = -1; k < 2; k++) { const q = p[((a + i + cells) % cells) * cells * cells + ((b + j + cells) % cells) * cells + ((c + k + cells) % cells)], u = a + i + q[0] - X, v = b + j + q[1] - Y, w = c + k + q[2] - Z, e = u * u + v * v + w * w; if (e < d) d = e } return 1 - Math.min(1, Math.sqrt(d)) } }
  const value = (cells) => { const p = Float32Array.from({ length: cells ** 3 }, () => rnd()), at = (a, b, c) => p[(a % cells) * cells * cells + (b % cells) * cells + (c % cells)], f = (t) => t * t * (3 - 2 * t); return (x, y, z) => { const X = x * cells, Y = y * cells, Z = z * cells, a = Math.floor(X), b = Math.floor(Y), c = Math.floor(Z), u = f(X - a), v = f(Y - b), w = f(Z - c); let s = 0; for (let i = 0; i < 2; i++) for (let j = 0; j < 2; j++) for (let k = 0; k < 2; k++) s += at(a + i, b + j, c + k) * (i ? u : 1 - u) * (j ? v : 1 - v) * (k ? w : 1 - w); return s } }
  const w1 = worley(3), w2 = worley(6), w3 = worley(12), v1 = value(3), v2 = value(6), v3 = value(12); let n = 0
  for (let k = 0; k < S; k++) for (let j = 0; j < S; j++) for (let i = 0; i < S; i++) { const x = i / S, y = j / S, z = k / S, b = w2(x, y, z), c = w3(x, y, z), s = v1(x, y, z) * 0.55 + v2(x, y, z) * 0.3 + v3(x, y, z) * 0.15; out[n++] = 255 * (w1(x, y, z) * 0.5 + b * 0.3 + s * 0.2); out[n++] = 255 * (b * 0.35 + c * 0.65); out[n++] = 255 * s; out[n++] = 255 }
  made = new THREE.Data3DTexture(out, S, S, S)
  made.format = THREE.RGBAFormat
  made.wrapS = made.wrapT = made.wrapR = THREE.RepeatWrapping
  // A screen pixel can cover several cells as the camera leaves the
  // atmosphere. Filter all three dimensions to keep the wisps stable.
  made.generateMipmaps = true
  made.minFilter = THREE.LinearMipmapLinearFilter
  made.magFilter = THREE.LinearFilter
  made.unpackAlignment = 1
  made.needsUpdate = true
  return made
}

export function clouds(cam, ao, keep, { G, R, tall, aim, dist, girth }) {
  const U = { noise: { value: noise() }, tDepth: { value: null }, inv: { value: new THREE.Matrix4() }, turn: { value: new THREE.Matrix4() }, eye: { value: new THREE.Vector3() }, aim: { value: aim.clone() }, nf: { value: new THREE.Vector2(1, 1) }, slab: { value: new THREE.Vector2(0, 1) }, size: { value: 100 }, reach: { value: 100 }, gap: { value: 0.2 }, cover: { value: 0 }, thick: { value: 1 }, near: { value: 0 }, wide: { value: 0 }, off: { value: new THREE.Vector3() }, sun: { value: new THREE.Vector3(0, 1, 0) }, lit: { value: new THREE.Color() }, shade: { value: new THREE.Color() }, night: { value: 0 } }
  const march = keep(new THREE.ShaderMaterial({ uniforms: U, depthTest: false, depthWrite: false, vertexShader: 'varying vec2 vUv; void main(){ vUv = uv; gl_Position = vec4(position.xy, 0., 1.); }', fragmentShader: `precision highp sampler3D; varying vec2 vUv; uniform sampler3D noise; uniform sampler2D tDepth; uniform mat4 inv, turn; uniform vec3 eye, aim, off, sun, lit, shade; uniform vec2 nf, slab; uniform float size, reach, gap, cover, thick, near, wide;
    // how much cloud is at a point: clumps of very different sizes, flat underneath and heaped on top
    float cloud(vec3 p, bool fine){
      float h = (p.y - slab.x) / (slab.y - slab.x); if (h < 0. || h > 1.) return 0.; vec3 q = p + off; vec2 m = q.xz / size;
      float big = texture(noise, vec3(m * .083, .31)).b, mid = texture(noise, vec3(m * .21 + .37, .72)).b, patchy = big * .62 + mid * .38, top = mix(.35, 1., smoothstep(.42, .66, patchy)), c = smoothstep(.66 - cover * .42, .84 - cover * .34, patchy);
      if (c <= 0.) return 0.; float shape = smoothstep(0., .1, h) * (1. - smoothstep(top * .45, top, h)); float b = texture(noise, q / size * vec3(.42, .55, .42)).r; float d = b * shape - (1. - c * .82) * .62; if (d <= 0.) return 0.;
      if (fine) d -= texture(noise, q / size * 1.9 + .2).g * .17 * (1. - d); float r = length(p.xz - aim.xz) / reach; d *= 1. - smoothstep(.72, 1., r);
      // part around the venue, and never come between it and the eye
      vec3 to = eye - aim; float L = length(to); to /= L; vec3 a = p - aim; float t = dot(a, to), side = length(a - to * t), w = gap * L; float cone = w * mix(1.15, .35, clamp(t / L, 0., 1.)); d *= smoothstep(cone, cone * (wide < .5 ? 1.3 : 1.9), side); if (wide < .5) d *= smoothstep(L * .12, L * .4, distance(p, eye));
      return smoothstep(0., .24, d) * 1.9; }
    void main(){
      vec4 v = inv * vec4(vUv * 2. - 1., 1., 1.); vec3 dir = v.xyz / v.w; float len = length(dir); dir /= len; float fwd = -dir.z; dir = normalize((turn * vec4(dir, 0.)).xyz);
      float z = texture2D(tDepth, vUv).x, far = nf.x * nf.y / (nf.y - z * (nf.y - nf.x)) / fwd; if (z > .99999) far = 1e9;
      float a = (slab.x - eye.y) / dir.y, b = (slab.y - eye.y) / dir.y, t0 = max(0., min(a, b)), t1 = min(far, max(a, b)); vec2 o = eye.xz - aim.xz; float A = dot(dir.xz, dir.xz), B = dot(o, dir.xz), D = B * B - A * (dot(o, o) - reach * reach);
      if (D < 0.) { gl_FragColor = vec4(0.); return; } D = sqrt(D); t0 = max(t0, (-B - D) / A); t1 = min(t1, (-B + D) / A); if (t1 <= t0) { gl_FragColor = vec4(0.); return; }
      t1 = min(t1, t0 + (slab.y - slab.x) * 11.); float st = (t1 - t0) / 30., j = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(.06711056, .00583715)))), T = 1.; vec3 sum = vec3(0.); float unit = (slab.y - slab.x) * .16, ph = .75 + .6 * pow(max(0., dot(dir, sun)), 6.);
      for (int i = 0; i < 30; i++) { vec3 p = eye + dir * (t0 + (float(i) + j) * st); float d = cloud(p, true); if (d > .003) { float s = 0.; for (int k = 1; k <= 3; k++) s += cloud(p + sun * unit * float(k) * float(k) * .5, false) * float(k); float light = exp(-s * .55) * .8 + exp(-s * .12) * .28, h = (p.y - slab.x) / (slab.y - slab.x); vec3 col = lit * light * ph + shade * (.55 + .45 * h); float x = exp(-d * st / unit * thick); sum += T * (1. - x) * col; T *= x; if (T < .02) break; } }
      gl_FragColor = vec4(sum, 1. - T) * near; }` }))
  // laid over the picture through a small blur, which hides the marching's grain
  const V = { tDiffuse: { value: null }, tCloud: { value: null }, px: { value: new THREE.Vector2() } }, lay = keep(new THREE.ShaderMaterial({ uniforms: V, depthTest: false, depthWrite: false, vertexShader: 'varying vec2 vUv; void main(){ vUv = uv; gl_Position = vec4(position.xy, 0., 1.); }', fragmentShader: 'varying vec2 vUv; uniform sampler2D tDiffuse, tCloud; uniform vec2 px; void main(){ vec4 c = vec4(0.); for (int i = 0; i < 2; i++) for (int j = 0; j < 2; j++) c += texture2D(tCloud, vUv + (vec2(float(i), float(j)) * 2. - 1.) * px); c *= .25; vec4 q = texture2D(tDiffuse, vUv); gl_FragColor = vec4(q.rgb * (1. - c.a) + c.rgb, q.a); }' }))
  const rt = keep(new THREE.WebGLRenderTarget(1, 1, { type: THREE.HalfFloatType, depthBuffer: false })), quad = new FullScreenQuad(march), pass = new Pass(); let w = null, off = [0, 0], drift = [0, 0]
  pass.setSize = (W, H) => { const k = Math.min(1, 720 / Math.max(W, H)); rt.setSize(Math.max(1, Math.round(W * k)), Math.max(1, Math.round(H * k))); V.px.value.set(1 / rt.width, 1 / rt.height) }
  pass.render = (rd, write, read) => { U.tDepth.value = ao.beautyRenderTarget.depthTexture; quad.material = march; rd.setRenderTarget(rt); quad.render(rd); V.tDiffuse.value = read.texture; V.tCloud.value = rt.texture; quad.material = lay; rd.setRenderTarget(pass.renderToScreen ? null : write); quad.render(rd) }
  pass.set = (next, d) => { w = next; drift = d }
  pass.sun = (from, sun, sky, night, dull) => { U.sun.value.copy(from); U.night.value = night; U.lit.value.copy(sun).multiplyScalar((night > 0.5 ? 0.42 : 1.05) * (1 - dull * 0.45)); U.shade.value.copy(sky).lerp(new THREE.Color(night > 0.5 ? '#8f9cc8' : '#a9b9c9'), 0.5).multiplyScalar((night > 0.5 ? 0.72 : 0.78) * (1 - dull * 0.25)) }
  pass.step = (dt, look) => {
    const L = cam.position.distanceTo(look), k = THREE.MathUtils.smoothstep(L, dist * 1.9, dist * 3.4), wide = k > 0.5, s = wide ? 1 : 0; off = [off[0] - drift[0] * dt, off[1] - drift[1] * dt]
    const c = w ? Math.max(0, w.cloud - 0.06) : 0; U.near.value = Math.abs(k - 0.5) * 2 * (w?.fog ? 0.5 : 1); pass.enabled = c > 0 && U.near.value > 0.01; if (!pass.enabled) return
    U.wide.value = s; U.cover.value = Math.min(1, c * 1.05) * (wide ? 0.74 : 0.62)  // even an overcast sky leaves gaps, or there'd be no town to see
    U.thick.value = 1 + (w.rain || 0) * 0.8; const base = wide ? G + Math.max(tall * 1.5, 260) : G + Math.max(tall > 60 ? tall * 0.55 : 0, dist * 0.21), deep = wide ? R * 0.085 : dist * 0.1
    U.slab.value.set(base, base + deep); U.size.value = wide ? R * 0.2 : dist * 0.23; U.reach.value = wide ? R * 0.98 : dist * 1.9; U.gap.value = wide ? 0.13 : Math.max(0.17, (girth / L) * 1.05); const f = wide ? 1 : Math.min(1, dist / 260) * 0.5; U.off.value.set(off[0] * f, 0, off[1] * f)
    U.aim.value.set(wide ? 0 : aim.x, aim.y, wide ? 0 : aim.z); U.eye.value.copy(cam.position); U.inv.value.copy(cam.projectionMatrixInverse); U.turn.value.copy(cam.matrixWorld); U.nf.value.set(cam.near, cam.far)
  }
  pass.veil = rt.texture; pass.end = () => quad.dispose(); return pass
}
