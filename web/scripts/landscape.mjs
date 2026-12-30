// Integrate the landscape viewer without writing to the archived source.
// Keep the viewport, atlas and lighting settings in step with each other.
import { join } from 'node:path'
import { fieldRelief, hangingMist } from '../src/explore/valley.js'

const overrides = {
  'main.js'(edit) {
    // Only the landscape uses the cascaded terrain renderer. Leave the
    // separate venue renderer and all explicit quality choices intact.
    edit(`: smooth
        ? 'smooth'
        : 'auto'`, `: site.kind === 'venue' ? (smooth ? 'smooth' : 'auto') : 'high'`)
  },
  'engine/world.js'(edit) {
    edit("import { sunlight }", "import { sunOptions } from '/lighting.js'\nimport { sunlight }")
    edit('near: 56, mid: 157, pixels: 224', 'near: 72, mid: 220, pixels: 256')
    edit(`sunlight(scene, {
      film: settings.film,
      ...(smooth ? { sizes: [1024, 1536, 2048], interval: 0.107 } : high ? { interval: 0.031 } : {}),
    })`, 'sunlight(scene, sunOptions(rd, quality, settings.film))')
    edit('ground.height, Math.min(3, Math.max(1, up / 22)), post.fresh', 'ground.height, 1, post.fresh')
  },
  'engine/light.js'(edit) {
    edit("import { G }", "import { shadowProfile } from '/lighting.js'\nimport { G }")
    edit(`const texel = (2 * r) / sizes[i]
    s.bias = [-0.000026, -0.00014, (-1.32 * texel) / (s.camera.far - s.camera.near)][i]
    s.normalBias = [0.009, 0.054, 0.32 * texel][i]`, `const profile = shadowProfile(r, sizes[i], s.camera.far - s.camera.near, i)
    s.bias = profile.bias
    s.normalBias = profile.normalBias
    G.uDepthBias.value.setComponent(i, s.bias)
    G.uSolarRadius.value.setComponent(i, profile.penumbra)`)
    // Large pitch changes must not move the nearest receivers to the very
    // edge of the first cascade. Centre each map over the visible ground.
    edit('addScaledVector(look, r * 0.72)', 'addScaledVector(look, r * 0.53)')
    edit('at.y = Math.min(at.y, ground(at.x, at.z) + r * 0.4)', `{
          const y = ground(at.x, at.z)
          at.y = THREE.MathUtils.clamp(at.y, y - r * .22, y + r * .34)
        }`)
    edit('outer * 0.8, outer', 'outer * 0.68, outer')
  },
  'engine/shared.js'(edit) {
    edit('uCastRange: { value: 115 },', `uCastRange: { value: 115 },
  uDepthBias: { value: new THREE.Vector3() },
  uSolarRadius: { value: new THREE.Vector3() },`)
    edit('uniform float uCastRange;', 'uniform float uCastRange; uniform vec3 uDepthBias, uSolarRadius;')
    edit('smoothstep(.86,.98,', 'smoothstep(.67,.97,')
    // A single phyllotactic disc rotates per pixel. The blocker search
    // and filter share the same seed, but use separate radii. Rotate a
    // vector instead of evaluating 16 trigonometric functions.
    edit(`for(int i=0;i<4;i++){
    float a=turn+float(i)*2.39996, r=.75+float(i)*.82;
    float d=unpackRGBAToDepth(texture2D(map,c.xy+vec2(cos(a),sin(a))*r/size));`,
    `const mat2 rotateTap=mat2(-.7373689,.6754903,-.6754903,-.7373689);
  vec2 tap=vec2(cos(turn),sin(turn));
  for(int i=0;i<5;i++){
    float r=.61+float(i)*.69;
    tap=rotateTap*tap;
    float d=unpackRGBAToDepth(texture2D(map,c.xy+tap*r/size));`)
    edit(`vec2 tx=clamp(b/n*radius,.78,5.4)/size;
  for(int i=0;i<8;i++){
    float a=turn+float(i)*2.39996, r=sqrt((float(i)+.5)/8.);
    s+=texture2DCompare(map,c.xy+vec2(cos(a),sin(a))*r*tx,c.z);
  }
  return s/8.;`,
    `vec2 tx=min(vec2(7.),vec2(sqrt(.765625+pow(b/n*radius,2.))))/size;
  for(int i=0;i<12;i++){
    float r=sqrt((float(i)+.5)/12.);
    tap=rotateTap*tap;
    s+=texture2DCompare(map,c.xy+tap*r*tx,c.z);
  }
  return s/12.;`)
    for (const [level, radius] of ['295.', '70.', '34.'].entries()) {
      edit(',' + radius + ',turn)', ',uSolarRadius[' + level + '],turn)')
    }
  },
  'engine/mist.js'(edit) {
    edit('float M=min(L,1900.);', 'float M=min(L,3600.);')
    edit('float q=.000026*exp(-max(h,0.)/260.);', 'float q=.000032*exp(-max(h,0.)/310.);')
    edit('q+=uMistDense*uMist*low', hangingMist + '      q+=uMistDense*uMist*low')
    edit('float x=exp(-max(0.,L-43.)*.000061);', 'float x=exp(-max(0.,L-43.)*.000093);')
    edit('vec3(.45,.647,.87)', 'vec3(.54,.701,.87)')
    edit('for(int i=0;i<20;i++){', 'const float dt=1./24.; for(int i=0;i<24;i++){')
    edit('float f=float(i)*.05;', 'float f=float(i)*dt;')
    edit('float st=(f+.025)*.1*M', 'float st=(2.*f+dt)*dt*M')
  },
  'engine/post.js'(edit) {
    // The survey has square bounds. Fade into the same sky as the clear
    // pixels at its actual rim, even if the eye leaves the playing area.
    edit('if(z<1.&&L>2200.&&uAtlas==0.){', 'if(z<1.&&uAtlas==0.){')
    edit('float horizon=smoothstep(.249,.472,length(hit)/uFarSpan);',
      'float horizon=smoothstep(.328,.495,max(hit.x,hit.y)/uFarSpan); if(horizon>0.){')
    edit('F=mix(F,vec4(0.,0.,0.,1.),horizon);', 'F=mix(F,vec4(0.,0.,0.,1.),horizon); }')
    edit('a.z-=.00004;b.z-=.00015;c.z-=.0007;', 'a.z+=uDepthBias.x;b.z+=uDepthBias.y;c.z+=uDepthBias.z;')
  },
  'engine/cloud-shadow.js'(edit) {
    edit('new THREE.WebGLRenderTarget(384, 384,', 'new THREE.WebGLRenderTarget(768, 768,')
    edit('divideScalar(32).round().multiplyScalar(32)', 'divideScalar(16).round().multiplyScalar(16)')
  },
  'engine/ground.js'(edit, section) {
    edit("import { reader,", "import { hillLight } from '/lighting.js'\nimport { reader,")
    section('  const CN = 384,', '    ceilMap.needsUpdate = true', `  const CN = 768,
    CS = far.span,
    ceil = new Float32Array(CN * CN),
    ceilMap = new THREE.DataTexture(ceil, CN, CN, THREE.RedFormat, THREE.FloatType)
  ceilMap.magFilter = ceilMap.minFilter = THREE.LinearFilter
  const sweep = hillLight(CN, CS, (x, z) =>
    far.linear(x, z) + canopy.linear(x, z) * (.54 + .22 * soft(380, 800, Math.hypot(x,z))))
  function shadeHills() {
    sweep(G.uSun.value, ceil)
`)
    // Keep adjacent tiles in the light and reflected views. The quadtree
    // already morphs edges to the next grid before splitting a tile.
    edit('if (!fr.intersectsBox(box)) return', `if (!fr.intersectsBox(box) && box.distanceToPoint(cam.position) > 330) return`)
    edit('patches(1500)', 'patches(2400)')
    edit('float st=fine?.375:e<760.?1.6:18.8;', 'float st=mix(mix(.375,1.6,smoothstep(347.,408.,e)),14.7,smoothstep(709.,846.,e));')
    edit('if(e<379.) return texture2D(uPlay,p/768.+.5).r; float m=texture2D(uMid,p/1600.+.5).r;',
      'if(e<358.) return texture2D(uPlay,p/768.+.5).r; float m=texture2D(uMid,p/1600.+.5).r; if(e<383.)return mix(texture2D(uPlay,p/768.+.5).r,m,smoothstep(358.,383.,e));')
    edit('s.c=c; tn.xy*=1.-smoothstep(49.,151.,far);', fieldRelief + '  s.c=c;')
  },
  'engine/plants/floor.js'(edit) {
    // Remove a circular trim line on scattered clover. Vary the start of
    // the fade by patch, using the same shader in colour and depth.
    edit("quality === 'high' ? 11 : 8", "quality === 'high' ? 15 : 10")
    edit('[14600, 9600, 2450, 650, 8600, 2100, 26000]', '[27500, 18000, 4650, 1280, 16500, 4100, 50000]')
    edit('radius * 0.72', 'radius * 0.59')
    edit('distance(uShadowEye,foot));', 'distance(uShadowEye,foot)*(1.+.19*vnoise(foot.xz*1.26)));')
  },
  'engine/water/reflection.js'(edit) {
    // Search farther than the last contributing plane. Taper the weight
    // of the outside samples so adding one cannot turn the mirror.
    edit('d > 145 * 145', 'd > 385 * 385')
    edit('const w = width /', 'const w = (1 - THREE.MathUtils.smoothstep(dist, 285, 360)) * width /')
    edit('smooth ? 23 : high ? 96 : 59', 'smooth ? 54 : high ? 272 : 122')
    edit('range * 0.62', 'range * 0.46')
    edit('high ? 0.028', 'high ? 0.008')
  },
  'engine/water.js'(edit) {
    edit('smoothstep(11.,85.,distanceToEye)*1.6', 'smoothstep(19.,174.,distanceToEye)*1.38')
  },

}

export function landscapePass(source) {
  const modules = new Map(Object.entries(overrides).map(([file, transform]) => [join(source, 'src', file), transform]))
  return {
    name: 'wurld-landscape',
    transform(code, id) {
      const apply = modules.get(id)
      if (!apply) return
      const edit = (match, replacement) => {
        if (code.split(match).length !== 2) this.error('Expected exactly one ' + match + ' in ' + id)
        code = code.replace(match, () => replacement)
      }
      apply(edit, (from, to, replacement) => {
        const start = code.indexOf(from)
        const end = code.indexOf(to, start)
        if (start < 0 || end <= start) this.error('Expected ' + from + ' through ' + to + ' in ' + id)
        edit(code.slice(start, end), replacement)
      })
      return code
    },
  }
}
