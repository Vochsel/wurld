// How much of the sky each spot can see, so it's properly dark under awnings and verandahs, at the foot of tall buildings and in the gaps between them.
// The occlusion added over the picture (N8AO) reaches a metre or two and only knows what's on screen. Here the scene is drawn as a shadow map from each of a few dozen directions spread over the sky,
// and every cell in a box of air round the venue adds up the directions that reach it: how many (w) and which way they lie (xyz). Any surface then asks the cell in front of it how much light gets to a face turned its way.
// It's worked out once, with the building closed. No light is in it, only what's in the way, so it holds at every hour and in any weather.
import * as THREE from 'three'

const blank = new THREE.Data3DTexture(new Float32Array([0, 1, 0, 1]), 1, 1, 1)
Object.assign(blank, { format: THREE.RGBAFormat, type: THREE.FloatType, needsUpdate: true })
// one set for every lit material. openAir: the box of air; openBox: its middle (x, z), foot and height; openCell: its width, and how far in front of a surface to ask; openLight: how strongly it counts, what still comes back
// off whatever hides the sky, and how bright the ground is beside the sky; openRoom: a circle round an opened building, which has its own light: its middle, and where it starts and stops counting
export const OPEN = { openAir: { value: blank }, openBox: { value: new THREE.Vector4(0, 0, 0, 1) }, openCell: { value: new THREE.Vector2(1, 0) }, openLight: { value: new THREE.Vector3(0, 0.16, 0.42) }, openRoom: { value: new THREE.Vector4(0, 0, 0, 0) } }

export const OPENNESS = /* glsl */`
#ifdef STANDARD
uniform sampler3D openAir; uniform vec4 openBox, openRoom; uniform vec2 openCell; uniform vec3 openLight;
// what's left of the light from all round: x for a surface at p facing n, y for what it mirrors along r
vec2 openTo( vec3 p, vec3 n, vec3 r ) {
	if ( openLight.x <= 0. ) return vec2( 1. );
	p += n * openCell.y; vec3 u = vec3( ( p.xz - openBox.xy ) / openCell.x + .5, sqrt( clamp( ( p.y - openBox.z ) / openBox.w, 0., 1. ) ) );
	float k = openLight.x * ( 1. - smoothstep( .42, .49, max( abs( u.x - .5 ), abs( u.y - .5 ) ) ) ) * ( 1. - smoothstep( .9, .99, u.z ) );
	if ( openRoom.w > 0. ) k *= smoothstep( openRoom.z, openRoom.w, distance( p.xz, openRoom.xy ) );
	if ( k <= 0. ) return vec2( 1. );
	vec4 s = texture( openAir, u ); float back = openLight.y, flat_ = clamp( .5 * ( s.w + s.y ), 0., 1. ), ground = openLight.z, under = mix( back, 1., flat_ ), all = 1. + n.y;
	float sky = clamp( s.w + dot( s.xyz, n ), 0., all ), d = ( mix( back * all, all, sky / max( all, .001 ) ) + ground * ( 1. - n.y ) * under ) / ( all + ground * ( 1. - n.y ) );
	float up = clamp( ( .5 * s.w + .75 * dot( s.xyz, r ) ) / max( .5 + .75 * r.y, .2 ), 0., 1. ), g = mix( under, mix( back, 1., up ), smoothstep( -.12, .12, r.y ) );
	return mix( vec2( 1. ), vec2( min( d, 1. ), g ), k );
}
#endif
`
export const OPENLY = /* glsl */`
#ifdef STANDARD
{ vec3 wp = cameraPosition + ( vec4( - vViewPosition, 0. ) * viewMatrix ).xyz, wn = inverseTransformDirection( geometryNormal, viewMatrix ), wr = inverseTransformDirection( reflect( - geometryViewDir, geometryNormal ), viewMatrix );
	vec2 o = openTo( wp, wn, wr ); irradiance *= o.x; iblIrradiance *= o.x; radiance *= o.y; clearcoatRadiance *= o.y; }
#endif
`

// at: the middle (x, z); floor: the lowest ground there; span: how wide a box; high: how tall; moving: things to leave out
export function openness({ rd, scene, keep, at, floor, span, high, moving = [], ways = 64, fine = 192, tall = 64 }) {
  OPEN.openAir.value = blank; OPEN.openLight.value.x = OPEN.openRoom.value.w = 0  // another venue's may still be there
  const air = keep(new THREE.WebGL3DRenderTarget(fine, fine, tall, { type: THREE.HalfFloatType, format: THREE.RGBAFormat, minFilter: THREE.LinearFilter, magFilter: THREE.LinearFilter, depthBuffer: false })), reach = 700
  const sun = new THREE.DirectionalLight('#fff', 1), S = sun.shadow.camera, half = span * 0.72 + 4; sun.castShadow = true; sun.shadow.mapSize.set(1024, 1024); Object.assign(S, { left: -half, right: half, top: half, bottom: -half, near: 1, far: reach * 2 }); S.updateProjectionMatrix()
  const U = { map: { value: null }, to: { value: sun.shadow.matrix }, way: { value: new THREE.Vector4() }, layer: { value: 0 }, box: { value: new THREE.Vector4(at[0], at[1], floor, high) }, span: { value: span } }
  const sum = new THREE.ShaderMaterial({ depthTest: false, depthWrite: false, blending: THREE.CustomBlending, blendSrc: THREE.OneFactor, blendDst: THREE.OneFactor, uniforms: U, vertexShader: 'varying vec2 vAt; void main(){ vAt = position.xy * .5; gl_Position = vec4(position.xy, 0., 1.); }', fragmentShader: `varying vec2 vAt; uniform sampler2D map; uniform mat4 to; uniform vec4 way, box; uniform float layer, span;
    #include <packing>
    void main(){ vec4 c = to * vec4(box.x + vAt.x * span, box.z + layer * layer * box.w, box.y + vAt.y * span, 1.); float seen = 0.;
      for (int i = 0; i < 4; i++) { vec2 q = c.xy + (vec2(float(i & 1), float(i >> 1)) * 2. - 1.) * ${(0.22 / (half * 2)).toFixed(6)}; seen += max(abs(q.x - .5), abs(q.y - .5)) > .5 ? 1. : step(c.z - ${(0.2 / (reach * 2)).toFixed(7)}, unpackRGBAToDepth(texture2D(map, q))); }
      seen *= .25 * way.w; gl_FragColor = vec4(way.xyz * 2. * seen, seen); }` })
  const sheet = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), sum), own = new THREE.Scene(), eye = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1); sheet.frustumCulled = false; own.add(sheet)
  // three.js can only draw a shadow map in the middle of drawing something, so this is something to draw
  const dot = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), new THREE.MeshBasicMaterial()), stage = new THREE.Scene(), spot = new THREE.WebGLRenderTarget(1, 1, { depthBuffer: false }); dot.frustumCulled = false; stage.add(dot)
  return {
    done: false,
    work() {
      const was = rd.getRenderTarget(), auto = rd.autoClear, due = rd.shadowMap.needsUpdate, hidden = moving.filter((o) => o.visible), clear = rd.getClearColor(new THREE.Color()), alpha = rd.getClearAlpha(); for (const o of hidden) o.visible = false
      scene.updateMatrixWorld(); rd.setClearColor(0x000000, 0); for (let i = 0; i < tall; i++) { rd.setRenderTarget(air, i); rd.clear(true, false, false) } rd.setClearColor(clear, alpha); rd.autoClear = false
      dot.onBeforeRender = () => { rd.shadowMap.needsUpdate = true; rd.shadowMap.render([sun], scene, eye) }
      for (let n = 0; n < ways; n++) {
        const y = (n + 0.5) / ways, r = Math.sqrt(1 - y * y), a = n * 2.3999632; U.way.value.set(r * Math.cos(a), y, r * Math.sin(a), 1 / ways)
        sun.target.position.set(at[0], floor + high * 0.2, at[1]); sun.position.copy(sun.target.position).addScaledVector(U.way.value, reach); sun.updateMatrixWorld(); sun.target.updateMatrixWorld()
        rd.setRenderTarget(spot); rd.render(stage, eye); U.map.value = sun.shadow.map.texture
        for (let i = 0; i < tall; i++) { U.layer.value = (i + 0.5) / tall; rd.setRenderTarget(air, i); rd.render(own, eye) }
      }
      for (const o of hidden) o.visible = true; rd.autoClear = auto; rd.shadowMap.needsUpdate = due; rd.setRenderTarget(was); sun.shadow.map.dispose(); sun.shadow.map = null; spot.dispose()
      OPEN.openAir.value = air.texture; OPEN.openBox.value.copy(U.box.value); OPEN.openCell.value.set(span, span / fine * 1.1); this.done = true
    },
    end() { if (OPEN.openAir.value === air.texture) { OPEN.openAir.value = blank; OPEN.openLight.value.x = 0 } for (const o of [sheet, dot]) { o.geometry.dispose(); o.material.dispose() } },
  }
}
