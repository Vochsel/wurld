// The atlas stores portrait and hair at the right. Body alpha is an
// artist's mask for fabric, except on hair cards where it is coverage.
import { microtexture } from '../world/microtexture.js'

const appearance = /* glsl */ `
  vec4 texel = texture2D(map, vMapUv);
  vec4 fibres = texture2D(fabric, vMapUv * vec2(15.,10.)) - .5;
  vec4 nap = texture2D(fabric, vMapUv * vec2(2.7,1.8)) - .5;
  bool face = vPart > .5 && vPart < 1.5;
  bool hair = vPart > 1.5 && vPart < 2.5;
  float cloth = face || hair ? 0. : smoothstep(.62,.82,texel.a);
  float skin = hair ? 0. : 1.-cloth;
  float wet = vMore.w;
  if (hair) {
    diffuseColor.a = texel.a;
  } else if (vPart < .5 || (vPart > 2.5 && vPart < 3.5)) {
    vec3 c = texel.rgb;
    float g = dot(c, vec3(.27,.62,.11));
    if (vPart > 2.5) {
      c *= vMore.y;
    } else if (vTop.w > .5) {
      // Keep pockets, seams and fold shadows even on dark uniforms.
      c = vTop.rgb * (.195 + 1.32 * sqrt(g));
    } else {
      float a = vTop.x * 1.1;
      vec3 axis = vec3(.57735);
      c = max(vec3(0.), c * cos(a) + cross(axis,c) * sin(a) +
        axis * dot(axis,c) * (1.-cos(a))) * vMore.x;
    }
    texel.rgb = mix(texel.rgb, mix(vec3(dot(c,vec3(.26,.65,.09))), c, .69), cloth);
  }
  // Shape panels and cuffs in bind space so they fold with the legs.
  // Keep the original cloth shadows and leave exposed skin untouched.
  if (vKit.w > .5 && !face && !hair) {
    bool spa = vKit.w > 2.5;
    float tone = dot(texel.rgb,vec3(.28,.62,.1));
    float sole = 1.-smoothstep(.017,.023,vKit.y);
    float accent = clamp(.5+.5*vTop.x,0.,1.);
    if (vPart > 3.5 && vKit.y < .137) {
      vec3 knit = mix(vec3(.038,.052,.073),vec3(.134,.159,.178),accent);
      float trim = 1.-smoothstep(.001,.009,abs(vKit.y-.044-.16*vKit.z));
      knit = mix(knit,vec3(.695,.71,.688),max(sole,trim*.7));
      texel.rgb = (spa ? vec3(.694,.642,.54) : knit)*(.57+.72*sqrt(tone));
      cloth = 1.-sole;
      skin = 0.;
    } else if (vKit.w>1.5 && vPart>2.5 && vPart<3.5) {
      vec3 jersey = mix(vec3(.024,.036,.05),vec3(.073,.064,.086),accent);
      float panel = smoothstep(.135,.173,abs(vKit.x)) * smoothstep(.061,.174,vKit.y);
      jersey *= .93+.41*panel;
      float tape = 1.-smoothstep(.002,.008,abs(vKit.z+.039-.018*vKit.y));
      jersey += .114*panel*tape;
      if (spa) jersey = vec3(.174,.215,.206);
      texel.rgb = mix(texel.rgb,jersey*(.525+1.17*sqrt(tone)),cloth);
    } else if (spa && vPart<.5) {
      texel.rgb = mix(texel.rgb,vec3(.415,.482,.407)*(.48+.79*sqrt(tone)),cloth);
    }
  }
  #ifndef ALPHA_TO_COVERAGE
    if (vMore.z < .995 && thinned(gl_FragCoord.xy) > vMore.z) discard;
  #endif
  float thread = .17*fibres.b + .09*nap.r + .084*nap.a;
  diffuseColor.rgb = texel.rgb * (1. + cloth*thread + skin*(.041*nap.r+.019*fibres.r));
  diffuseColor.rgb *= 1.-wet*mix(.04,.20,cloth);
`

// Limit single-pixel highlights on silhouettes. Wrapped red light and soft
// bounce follow the current key and sky, including in unlit rooms at night.
const response = /* glsl */ `
  #include <lights_fragment_end>
  float cosView = abs(dot(normal, normalize(vViewPosition)));
  float facing = smoothstep(.02,.46, cosView);
  float edge = pow(1.-min(1.,cosView), 3.);
  vec3 room = reflectedLight.indirectDiffuse;
  vec3 direct = reflectedLight.directDiffuse;
  reflectedLight.directSpecular = min(reflectedLight.directSpecular * facing,
    diffuseColor.rgb * .64 + mix(.088,.27,wet));
  reflectedLight.indirectSpecular *= mix(.22,1.,facing);
  reflectedLight.indirectDiffuse += skin * vec3(.18,.067,.04) * room * (.6+edge);
  #if NUM_DIR_LIGHTS > 0
    float wrap = clamp(.39 - abs(dot(normal,directionalLights[0].direction)),0.,.39);
    reflectedLight.indirectDiffuse += wrap*skin*vec3(.35,.083,.032)*min(room,direct+.3*room);
  #endif
  // Very shallow diffuse sheen from the fibres. Its hue follows the garment.
  reflectedLight.indirectDiffuse += (room + .43*direct) * edge * (hair ? .23 : .16*cloth);
`

export function dress(shader, thin) {
  shader.uniforms.fabric = { value: microtexture() }
  shader.fragmentShader = 'varying vec4 vTop, vMore, vKit; varying float vPart; uniform sampler2D fabric;\n' + thin +
    shader.fragmentShader
      .replace('#include <map_fragment>', appearance)
      .replace('#include <alphatest_fragment>', `
        #ifdef ALPHA_TO_COVERAGE
          float feather = max(.055,.53*fwidth(diffuseColor.a));
          // Fade subpixel samples instead of punching whole pixels out
          // of the face as a guest comes into view. Hair retains its mask.
          diffuseColor.a = smoothstep(alphaTest-feather,alphaTest+feather,diffuseColor.a) * vMore.z;
          if (diffuseColor.a <= .001) discard;
        #else
          if (diffuseColor.a < alphaTest) discard;
        #endif`)
      .replace('#include <roughnessmap_fragment>', `
        #include <roughnessmap_fragment>
        roughnessFactor = hair ? .52 : mix(.575, .83 + .32*thread, cloth);
        roughnessFactor += .071*nap.a + .062*fibres.r;
        roughnessFactor = mix(roughnessFactor,.33 + .13*nap.a, wet * (1.-cloth*.34));`)
      .replace('#include <lights_fragment_end>', response)
}
