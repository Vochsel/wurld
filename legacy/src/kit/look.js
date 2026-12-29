import { grain } from './world/grain.js'
// Shading shared by every surface and venue.
// Three parts: changes to how all surfaces are shaded (paint and flock, soft shadows), the light they reflect, and the finish laid over the picture.
import * as THREE from 'three'
import { display } from './world/display.js'
import { OPEN, OPENLY, OPENNESS } from './world/openness.js'
import { FullScreenQuad, Pass } from 'three/examples/jsm/postprocessing/Pass.js'

const K = THREE.ShaderChunk, C = (h) => new THREE.Color(h)
const swap = (name, from, to) => { if (!K[name].includes(from)) throw new Error(`three.js changed: ${name}`); K[name] = K[name].replace(from, () => to) }

// Shadows. Two maps from the same sun: a sharp one round what you're looking at and a wide one for the rest of the town. Each spreads with distance from whatever casts it, as from a lamp.
// A light's shadow.radius is how much its map spreads, in map widths, per unit of depth.
swap('shadowmap_pars_fragment', '	vec2 cubeToUV(', `
	#if NUM_DIR_LIGHT_SHADOWS > 1
	float softened( sampler2D map, float size, float bias, float spread, vec3 c ) {
		c.z += bias; if ( c.z > 1. ) return 1.;
		float a = fract( 52.9829189 * fract( dot( gl_FragCoord.xy, vec2( .06711056, .00583715 ) ) ) ) * 6.2831853, most = clamp( spread * .012, 2.5 / size, 26. / size ), sum = 0., n = 0.;
		for ( int i = 0; i < 10; i ++ ) { float k = i < 4 ? float( i ) * .7 / size : sqrt( ( float( i ) - 3.5 ) / 6. ) * most, t = a + float( i ) * 2.3999632, d = unpackRGBAToDepth( texture2D( map, c.xy + vec2( cos( t ), sin( t ) ) * k ) ); if ( d < c.z ) { sum += d; n += 1.; } }
		if ( n < .5 ) return 1.;
		float r = clamp( ( c.z - sum / n ) * spread, 1.1 / size, most ), s = 0.;
		for ( int i = 0; i < 16; i ++ ) { float k = sqrt( ( float( i ) + .5 ) / 16. ) * r, t = a + float( i ) * 2.3999632; s += step( c.z, unpackRGBAToDepth( texture2D( map, c.xy + vec2( cos( t ), sin( t ) ) * k ) ) ); }
		return s / 16.;
	}
	float sunlit() {
		vec3 p = vDirectionalShadowCoord[ 0 ].xyz, q = vDirectionalShadowCoord[ 1 ].xyz; vec2 e = abs( p.xy - .5 ), f = abs( q.xy - .5 ); float k = 1. - smoothstep( .45, .49, max( e.x, e.y ) ), s = 1.;
		if ( k > 0. ) s = softened( directionalShadowMap[ 0 ], directionalLightShadows[ 0 ].shadowMapSize.x, directionalLightShadows[ 0 ].shadowBias, directionalLightShadows[ 0 ].shadowRadius, p );
		if ( k < 1. && max( f.x, f.y ) < .5 ) s = mix( softened( directionalShadowMap[ 1 ], directionalLightShadows[ 1 ].shadowMapSize.x, directionalLightShadows[ 1 ].shadowBias, directionalLightShadows[ 1 ].shadowRadius, q ), s, k );
		return s;
	}
	#endif

	vec2 cubeToUV(`)
{ const s = K.lights_fragment_begin, at = s.indexOf('#if ( NUM_DIR_LIGHTS > 0 )'), end = s.indexOf('#pragma unroll_loop_end', at); let d = s.slice(at, end)
  d = d.replace('directionalLight = directionalLights[ i ];', '#if UNROLLED_LOOP_INDEX != 1 || NUM_DIR_LIGHT_SHADOWS < 2\n\t\tdirectionalLight = directionalLights[ i ];')
    .replace(/#if defined\( USE_SHADOWMAP \) && \( UNROLLED_LOOP_INDEX < NUM_DIR_LIGHT_SHADOWS \)/, '#if defined( USE_SHADOWMAP ) && NUM_DIR_LIGHT_SHADOWS > 1\n\t\tif ( receiveShadow && dot( directLight.direction, geometryNormal ) > 0. ) directLight.color *= sunlit();\n\t\t#elif defined( USE_SHADOWMAP ) && ( UNROLLED_LOOP_INDEX < NUM_DIR_LIGHT_SHADOWS )')
    .replace(/(RE_Direct\( directLight[^;]*;)/, '$1\n\t\t#endif'); if (!d.includes('sunlit()') || !d.includes('UNROLLED_LOOP_INDEX != 1')) throw new Error('three.js changed: lights_fragment_begin')
  K.lights_fragment_begin = s.slice(0, at) + d + s.slice(end) }

// Paint. Every still surface has a brushed, slightly uneven coat, and grass is plain velvet. It fades out before it gets finer than the picture's dots. MOVING: people, cars and leaves, which would slide through it.
K.lights_physical_fragment = `
#if defined( OPAQUE ) && !defined( MOVING )
{ vec3 wp = cameraPosition + ( vec4( - vViewPosition, 0. ) * viewMatrix ).xyz, wn = inverseTransformDirection( normal, viewMatrix ); float px = length( fwidth( wp ) ) + 1e-5, up = smoothstep( .8, .95, wn.y );
  float a = 1. - smoothstep( .03, .12, px ), b = 1. - smoothstep( .3, 1.1, px ), broad = grain( wp * .16 ) - .5, mid = b > 0. ? grain( wp * vec3( 1.3, .8, 1.3 ) ) - .5 : 0., fine = a > 0. ? grain( wp * vec3( 11., 7., 11. ) ) - .5 : 0.;
  float coat = broad * .07 + mid * .08 * b + fine * .1 * a;
  #ifdef FLOCK
    // a lawn is one calm velvet colour that drifts a little from place to place. The nap only shows right up close.
    float leafy = smoothstep( .015, .07, diffuseColor.g - max( diffuseColor.r, diffuseColor.b ) ) * up; if ( leafy > 0. ) { float c = 1. - smoothstep( .008, .03, px ), nap = c > 0. ? grain( wp * vec3( 42., 1., 42. ) ) - .5 : 0.; coat = mix( coat, ( grain( wp * vec3( .07, .07, .07 ) + 3. ) - .5 ) * .1 + broad * .035 + nap * .13 * c, leafy ); mid = 0.; fine = 0.; }
  #endif
  coat *= mix( .35, 1., smoothstep( .003, .014, px ) );  // plainer up close, where a mottled wall just looks dirty
  diffuseColor.rgb *= 1. + coat; roughnessFactor = clamp( roughnessFactor + ( mid * b + fine * a ) * .16, .04, 1. ); }
#endif
` + K.lights_physical_fragment
K.common += grain

// Light from all round is held back wherever something hides the sky (world/openness.js). Every lit material shares one set of numbers for it, whatever else it adds to its shader.
K.lights_physical_pars_fragment += OPENNESS
K.lights_fragment_end = OPENLY + K.lights_fragment_end
{ const kind = THREE.MeshStandardMaterial.prototype, set = new WeakMap(), whole = (f) => Object.assign(function (sh, rd) { f.call(this, sh, rd); Object.assign(sh.uniforms, OPEN) }, { toString: () => String(f) }), plain = whole(function () {})
  Object.defineProperty(kind, 'onBeforeCompile', { configurable: true, get() { return set.get(this) || plain }, set(f) { set.set(this, whole(f)) } }) }

// What everything reflects and is filled by: the sky as it is now, a warm glow round the sun, the ground's own colour from below and, as over a real model, one big soft light overhead.
export function studio(rd, scene, cinema = false) {
  const U = { top: { value: C('#9fc3e6') }, rim: { value: C('#fff') }, floor: { value: C('#b7a88c') }, sun: { value: new THREE.Vector3(0, 1, 0) }, hot: { value: C('#000') }, box: { value: 1 } }
  const dome = new THREE.Mesh(new THREE.SphereGeometry(10, 32, 24), new THREE.ShaderMaterial({ side: THREE.BackSide, depthWrite: false, uniforms: U, vertexShader: 'varying vec3 vD; void main(){ vD = position; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }', fragmentShader: `varying vec3 vD; uniform vec3 top, rim, floor, sun, hot; uniform float box;
    void main(){ vec3 d = normalize(vD); vec3 c = d.y > 0. ? mix(rim, top, pow(d.y, .55)) : mix(rim * .55 + floor * .45, floor, smoothstep(0., .3, -d.y)); float s = max(0., dot(d, sun)); c += hot * (pow(s, 6.) * .35 + pow(s, 60.) * 1.6);
      vec2 q = abs(d.xz / max(.05, d.y) - vec2(-.25, .15)) - vec2(.55, .32); c += rim * box * step(0., d.y) * (1. - smoothstep(-.02, .16, max(q.x, q.y))); gl_FragColor = vec4(c, 1.); }` })), stage = new THREE.Scene(), gen = new THREE.PMREMGenerator(rd); stage.add(dome); let was = null, sig = ''
  return {
    get sky() { return was?.texture },
    // redone only when the light has really changed: it takes a few milliseconds
    set({ sky, sun, color, ground, night, dull }) {
      const key = [sky.r, sky.g, sky.b, color.r * 0.5, sun.x * 2, sun.y * 2, sun.z * 2, night, dull].map((x) => Math.round(x * 14)).join(); if (key === sig) return; sig = key
      U.rim.value.copy(sky).multiplyScalar(1.12 - night * 0.2); U.top.value.copy(sky).lerp(C(night > 0.5 ? '#26345f' : '#7fb0e2'), 0.62 * (1 - dull * 0.8)); U.floor.value.copy(ground).multiplyScalar(0.62 * (1 - night) + 0.1); U.sun.value.copy(sun); U.hot.value.copy(color).multiplyScalar((1 - dull) * (night > 0.5 ? 0.25 : 1)); U.box.value = cinema ? 0 : 0.9 * (1 - night * 0.8)
      const rt = gen.fromScene(stage, 0.02, 0.1, 100, { size: 64 }); was?.dispose(); was = rt; scene.environment = rt.texture
    },
    end() { was?.dispose(); gen.dispose(); dome.geometry.dispose(); dome.material.dispose() },
  }
}

// The finish: a fine light line along edges, as where paint has worn off a corner; glow round lamps and glints; then film-like colour, a darker rim and a trace of grain.
export function finish(cam, ao, lens, vapour, cinema = false) {
  const V = 'varying vec2 vUv; void main(){ vUv = uv; gl_Position = vec4(position.xy, 0., 1.); }', off = { depthTest: false, depthWrite: false, vertexShader: V }, L = lens.uniforms
  const pick = new THREE.ShaderMaterial({ ...off, uniforms: { t: { value: null }, px: { value: new THREE.Vector2() } }, fragmentShader: 'varying vec2 vUv; uniform sampler2D t; uniform vec2 px; void main(){ vec3 c = vec3(0.); for (int i = 0; i < 4; i++) { vec3 q = min(texture2D(t, vUv + (vec2(float(i & 1), float(i >> 1)) * 2. - 1.) * px).rgb, vec3(6.)); float l = max(q.r, max(q.g, q.b)); c += q * smoothstep(.95, 2., l); } gl_FragColor = vec4(c * .25, 1.); }' })
  const down = new THREE.ShaderMaterial({ ...off, uniforms: { t: { value: null }, px: { value: new THREE.Vector2() } }, fragmentShader: 'varying vec2 vUv; uniform sampler2D t; uniform vec2 px; void main(){ vec3 c = texture2D(t, vUv).rgb * 4.; for (int i = 0; i < 4; i++) c += texture2D(t, vUv + (vec2(float(i & 1), float(i >> 1)) * 2. - 1.) * px).rgb; gl_FragColor = vec4(c / 8., 1.); }' })
  const rise = new THREE.ShaderMaterial({ ...off, blending: THREE.AdditiveBlending, uniforms: { t: { value: null }, px: { value: new THREE.Vector2() } }, fragmentShader: 'varying vec2 vUv; uniform sampler2D t; uniform vec2 px; void main(){ vec3 c = vec3(0.); for (int i = 0; i < 4; i++) { vec2 d = vec2(float(i & 1), float(i >> 1)) * 2. - 1.; c += texture2D(t, vUv + d * px).rgb * 2. + texture2D(t, vUv + vec2(d.x + d.y, d.y - d.x) * px).rgb; } gl_FragColor = vec4(c / 12., 1.); }' })
  const U = { exposure: { value: 1 }, t: { value: null }, glow: { value: null }, tDepth: { value: null }, veil: { value: vapour.veil }, cloudy: { value: 0 }, px: { value: new THREE.Vector2() }, nf: { value: new THREE.Vector2(1, 2) }, slope: { value: 0.001 }, at: L.at, keep: L.keep, most: L.most, shy: { value: 1 }, night: { value: 0 }, time: { value: 0 }, wide: { value: 1 } }
  const last = new THREE.ShaderMaterial({ ...off, defines: cinema ? { CINEMA: 1 } : {}, uniforms: U, fragmentShader: `varying vec2 vUv; uniform sampler2D t, glow, tDepth, veil; uniform float cloudy; uniform vec2 px, nf; uniform float slope, at, keep, most, shy, night, time, wide;
    float z(vec2 o){ return texture2D(tDepth, vUv + o * px).x; }
    uniform float exposure;
    ${display}
    void main(){ vec3 c = texture2D(t, vUv).rgb; float d = z(vec2(0.));
      #ifdef CINEMA
      if (d < .99999) {
        // depth changes evenly across anything flat, so any bend in it is an edge; which way it bends says whether it's a corner sticking out
        float far = nf.x * nf.y / (nf.y - d * (nf.y - nf.x)), k = far * (nf.y - nf.x) / (nf.x * nf.y) / slope, a = (z(vec2(1.2, 0.)) + z(vec2(-1.2, 0.)) - 2. * d) * k, b = (z(vec2(0., 1.2)) + z(vec2(0., -1.2)) - 2. * d) * k;
        float e = max(smoothstep(.35, 1.6, a) * (1. - smoothstep(5., 14., a)), smoothstep(.35, 1.6, b) * (1. - smoothstep(5., 14., b))), o = far - at, blur = shy * smoothstep(keep * .6, keep * 1.6, abs(o)); c *= 1. + e * .14 * (1. - blur * .85) * (1. - night * .5) * (1. - cloudy * texture2D(veil, vUv).a);
      }
      // A shoulder in linear light keeps detail in sunlit stone and in bare bulbs.
      // Compress the highlights before the display transform to avoid clipping a channel.
      c += texture2D(glow, vUv).rgb * vec3(1.02, .96, .9) * mix(.031,.085, night);
      c *= mix(.88,1.25,night);
      c = max(c, vec3(0.));
      vec3 curve = c*(1.94*c+.13)/(c*(1.91*c+.83)+.145);
      float luminance = dot(curve,vec3(.2126,.7152,.0722));
      c = mix(vec3(luminance),curve,.96);
      c = mix(c * 12.92, 1.055 * pow(max(c,0.), vec3(1./2.4)) - .055, step(.0031308,c));
      c *= mix(vec3(.94,.983,1.045), vec3(1.025,1.006,.987),smoothstep(.025,.69,luminance));
      vec2 q = (vUv - .5) * vec2(min(1.15, wide), 1.); c *= 1. - .3 * smoothstep(.32, .95, length(q)); float g = fract(sin(dot(gl_FragCoord.xy + fract(time) * 61., vec2(12.9898, 78.233))) * 43758.5453) - .5; c += g * .008;
      #else
      c = displayColour(c, texture2D(glow, vUv).rgb, night, exposure);
      vec2 edge = (vUv - .5) * vec2(min(1.12, wide), 1.);
      c *= 1. - .107 * smoothstep(.32,.89,length(edge));
      // Stable sub-code-value dither, including when the clock is stopped.
      c += (fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(.06711056,.00583715)))) - .5) / 255.;
      c = clamp(c, 0., 1.);
      #endif
      gl_FragColor = vec4(c, 1.); }` })
  const make = () => new THREE.WebGLRenderTarget(1, 1, { type: THREE.HalfFloatType, depthBuffer: false }), T = [make(), make(), make(), make(), make()], quad = new FullScreenQuad(pick), pass = new Pass(); let W = 1, H = 1
  const draw = (rd, mt, from, to, w, h) => { mt.uniforms.t.value = from; mt.uniforms.px.value.set(1 / w, 1 / h); quad.material = mt; rd.setRenderTarget(to); quad.render(rd) }
  pass.setSize = (w, h) => { W = w; H = h; T.forEach((t, i) => t.setSize(Math.max(1, w >> (i + 2)), Math.max(1, h >> (i + 2)))); U.wide.value = w / h }
  pass.render = (rd, write, read, dt) => {
    const auto = rd.autoClear; rd.autoClear = false; draw(rd, pick, read.texture, T[0], W, H); for (let i = 1; i < T.length; i++) draw(rd, down, T[i - 1].texture, T[i], T[i - 1].width, T[i - 1].height); for (let i = T.length - 1; i > 0; i--) draw(rd, rise, T[i].texture, T[i - 1], T[i].width, T[i].height)
    U.t.value = read.texture; U.glow.value = T[0].texture; U.tDepth.value = ao.beautyRenderTarget.depthTexture; U.px.value.set(1 / W, 1 / H); U.nf.value.set(cam.near, cam.far); U.slope.value = 2 * Math.tan(cam.fov * Math.PI / 360) / H * 1.2; U.shy.value = lens.enabled ? 1 : 0; U.cloudy.value = vapour.enabled ? 1 : 0; U.time.value += dt || 0; quad.material = last; rd.setRenderTarget(pass.renderToScreen ? null : write); quad.render(rd); rd.autoClear = auto
  }
  pass.exposure = U.exposure; pass.night = U.night; pass.dispose = () => { T.forEach((t) => t.dispose()); for (const m of [pick, down, rise, last]) m.dispose(); quad.dispose() }; return pass
}

// What the model stands on: a turned walnut base with its name on a brass plate, on a plain sweep of studio paper that takes the colour of the sky.
export function stand(scene, keep, { R, low, base, angle, name }) {
  const band = 64, tone = new THREE.DataTexture(new Float32Array(band * 4).fill(1), 1, band, THREE.RGBAFormat, THREE.FloatType); keep(tone); tone.magFilter = tone.minFilter = THREE.LinearFilter; scene.background = tone
  const pic = (w, h, f) => { const c = document.createElement('canvas'); c.width = w; c.height = h; f(c.getContext('2d'), w, h); const t = keep(new THREE.CanvasTexture(c)); t.colorSpace = THREE.SRGBColorSpace; t.anisotropy = 8; return t }, foot = base - R * 0.05, lip = base + (low - base) * 0.42, r = R * 1.02, b = R * 0.008
  const wood = pic(2048, 128, (x, w, h) => { x.fillStyle = '#93684a'; x.fillRect(0, 0, w, h); let s = 9; const rnd = () => ((s = (s * 16807) % 2147483647) / 2147483647); for (let i = 0; i < 260; i++) { const y = rnd() * h, k = rnd(); x.strokeStyle = k < 0.5 ? `rgba(38,20,10,${0.05 + rnd() * 0.2})` : `rgba(190,130,84,${0.04 + rnd() * 0.12})`; x.lineWidth = 0.6 + rnd() * 2; x.beginPath(); for (let u = 0; u <= w; u += 64) { const v = y + Math.sin((u / w) * 6.283 * (1 + (i % 3)) + i) * (1 + k * 3); u ? x.lineTo(u, v) : x.moveTo(u, v) } x.stroke() } }); wood.wrapS = wood.wrapT = THREE.RepeatWrapping; wood.repeat.set(10, 1)
  const P = [[R * 0.9, lip], [r - b, lip], [r - b * 0.3, lip - b * 0.3], [r, lip - b], [r, foot + b * 2.4], [r + b * 0.5, foot + b * 1.7], [r + b * 1.4, foot + b * 1.4], [r + b * 1.4, foot + b * 0.4], [r + b, foot], [R * 0.9, foot]].map(([x, y]) => new THREE.Vector2(x, y)).reverse(), rim = new THREE.Mesh(keep(new THREE.LatheGeometry(P, 160)), keep(new THREE.MeshStandardMaterial({ map: wood, roughness: 0.34 }))); rim.material.defines.MOVING = ''; scene.add(rim)
  const wide = 0.27, high = (lip - foot) * 0.46, plate = new THREE.Mesh(keep(new THREE.CylinderGeometry(r + 1.5, r + 1.5, high, 24, 1, true, angle - wide / 2, wide)), keep(new THREE.MeshStandardMaterial({ roughness: 0.4, metalness: 0.15, map: pic(2048, Math.round(2048 * high / (wide * r)), (x, w, h) => { const g = x.createLinearGradient(0, 0, w, h); for (const [k, c] of [[0, '#c9a25a'], [0.35, '#ecd394'], [0.6, '#cfa962'], [1, '#e3c680']]) g.addColorStop(k, c); x.fillStyle = g; x.fillRect(0, 0, w, h); x.strokeStyle = '#6b4d1e'; x.lineWidth = h * 0.02; x.strokeRect(h * 0.09, h * 0.09, w - h * 0.18, h * 0.82); x.fillStyle = '#3a2810'; x.textAlign = 'center'; x.textBaseline = 'middle'; x.font = `600 ${h * 0.42}px Georgia, serif`; x.fillText(name, w / 2, h * 0.53, w * 0.86) }) }))); plate.material.defines.MOVING = ''; plate.position.y = foot + b * 2.4 + (lip - b - foot - b * 2.4) / 2; scene.add(plate)
  const U = { tone: { value: tone }, tall: { value: 1 }, sun: { value: new THREE.Vector2() }, dark: { value: 0.4 }, R: { value: R } }, sweep = new THREE.Mesh(keep(new THREE.CircleGeometry(R * 9, 64).rotateX(-Math.PI / 2)), keep(new THREE.ShaderMaterial({ uniforms: U, vertexShader: 'varying vec2 vP; void main(){ vP = position.xz; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }', fragmentShader: 'varying vec2 vP; uniform sampler2D tone; uniform float tall, dark, R; uniform vec2 sun; void main(){ vec3 c = texture2D(tone, vec2(.5, gl_FragCoord.y / tall)).rgb; float a = smoothstep(1.32, .98, length(vP) / R), b = smoothstep(1.16, .9, length(vP + sun * R * .12) / R); gl_FragColor = vec4(c * (1. - .34 * a * a) * (1. - dark * b), 1.); }' }))); sweep.position.y = foot; scene.add(sweep)
  return {
    // sky: the backdrop's colour, a little lighter low down and deeper overhead
    set(sky, sun, dark) { const d = tone.image.data; for (let i = 0; i < band; i++) { const k = i / (band - 1), m = 1.07 - 0.2 * k * k; d.set([sky.r * m * (1 - 0.05 * k), sky.g * m, sky.b * m * (1 + 0.05 * k), 1], i * 4) } tone.needsUpdate = true; U.sun.value.set(sun.x, sun.z).multiplyScalar(1 / Math.max(0.35, sun.y)); U.dark.value = dark },
    size(h) { U.tall.value = h },
  }
}
