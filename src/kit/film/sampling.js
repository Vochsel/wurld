// Sample locations in output pixels. Reuse the same balanced pattern on
// each frame. Randomising the pattern every frame would shimmer on railings,
// lettering and the gaps between leaves in an otherwise static shot.
import * as THREE from 'three'
import { ShaderPass } from 'three/examples/jsm/postprocessing/ShaderPass.js'

export function shutter(j, count, scale = 1) {
  if (count <= 1) return [0, 0]
  const spread = 0.88 / Math.max(1, scale)
  const step = count % 3 ? 3 : count % 5 ? 5 : 7
  const x = ((j + 0.5) / count - 0.5) * spread
  const y = ((((j * step + Math.floor(count / 2)) % count) + 0.5) / count - 0.5) * spread
  // Rotate off the axes to avoid aligning with vertical blinds or poles.
  return [0.934 * x - 0.357 * y, 0.357 * x + 0.934 * y]
}

// Resolve the oversampled colour target directly into the encoder's grid.
// The small positive kernel suppresses sub-pixel sparkle without ringing at
// a bright edge. All contributions come from the current exposure.
export function resolveFilm(scale) {
  return new ShaderPass({
    uniforms: { tDiffuse: { value: null }, scale: { value: scale } },
    vertexShader: 'varying vec2 vUv; void main(){vUv=uv;gl_Position=vec4(position.xy,0.,1.);}',
    fragmentShader: /* glsl */ `
      varying vec2 vUv;
      uniform sampler2D tDiffuse;
      uniform float scale;
      void main(){
        vec2 texel=1./vec2(textureSize(tDiffuse,0));
        vec2 q=texel*max(.23,.292*scale);
        vec2 d=vec2(q.x,-q.y);
        vec3 centre=texture(tDiffuse,vUv).rgb;
        vec3 box=texture(tDiffuse,vUv+q).rgb+texture(tDiffuse,vUv-q).rgb
                +texture(tDiffuse,vUv+d).rgb+texture(tDiffuse,vUv-d).rgb;
        gl_FragColor=vec4(.204*centre+.199*box,1.);
      }`,
  })
}
