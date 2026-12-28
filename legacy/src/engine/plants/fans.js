// Below a pixel per blade, replace sets of shoots with crossed sprays.
// Each little plot contains curved ribbons of different ages and widths.
// Coverage-weighted colour, spring direction and age remain filterable
// after individual blades have shrunk below the mip footprint.
import * as THREE from 'three'
import { clamp, dice } from '../shared.js'

export function fanPrints(seed, n = 128) {
  const width = 4 * n
  const pixels = new Uint8Array(width * width * 4)
  const r = dice(seed + 1565)
  for (let k = 0; k < 16; k++) {
    const originX = (k % 4) * n,
      originY = Math.floor(k / 4) * n
    const blades = 23 + Math.floor(14 * r())
    const bias = (r() - 0.5) * 0.18
    const lawn = k < 8
    for (let i = 0; i < blades; i++) {
      const height = lawn ? 0.66 + 0.304 * r() : 0.35 + 0.61 * r()
      const x0 = 0.094 + 0.812 * r()
      const angle = (r() - 0.5) * (lawn ? 0.294 : 0.478)
      const lean = bias + angle
      const w = (0.0061 + 0.012 * r()) * (lawn ? 1 : 1.18)
      const grain = r(),
        bend = r() * 0.71 + 0.17,
        dry = r() ** 15
      for (let j = 2; j < n * height; j++) {
        const t = j / (height * n)
        const x = (x0 + lean * (t * (1 - bend) + bend * t * t)) * n
        const radius = w * (lawn ? (1 - 0.39 * t) * (1 - 0.37 * t ** 12) : 1 - t ** 2.3) * n
        for (let u = Math.max(2, Math.floor(x - radius - 0.5)); u <= Math.min(n - 3, x + radius + 0.5); u++) {
          const d = u + 0.5 - x
          const alpha = clamp(radius - Math.abs(d) + 0.5)
          if (!alpha) continue
          const at = ((originY + j) * width + originX + u) * 4
          const face = clamp(0.5 + 0.51 * lean + 0.27 * Math.sign(d))
          const light = clamp(0.16 + 0.43 * grain + 0.23 * t + 0.194 * face)
          const out = [light, face, dry, 1]
          for (let c = 0; c < 4; c++)
            pixels[at + c] = Math.round(pixels[at + c] * (1 - alpha) + 255 * alpha * out[c])
        }
      }
    }
  }
  const map = new THREE.DataTexture(pixels, width, width)
  map.minFilter = THREE.LinearMipmapLinearFilter
  map.magFilter = THREE.LinearFilter
  map.generateMipmaps = true
  map.needsUpdate = true
  return map
}

export const renderFans = /* glsl */ `
vec2 cell=vec2(mod(vFan.z,4.),floor(vFan.z*.25));
vec2 uvFan=mix(vec2(.013),vec2(.987),vFan.xy);
float footprint=max(length(dFdx(uvFan)),length(dFdy(uvFan)))*128.;
vec4 bladePrint=textureLod(uFans,(cell+uvFan)*.25,clamp(log2(max(footprint,.01))-.37,.0,4.));
float alpha=bladePrint.a;
float pixel=fract(coverageSample(gl_FragCoord.xy,uFrame)+vFan.z*.383);
if(alpha*vFan.w<.109+pixel*.68)discard;
vec3 pattern=bladePrint.rgb/max(.004,alpha);
diffuseColor.rgb*=.62+.74*pattern.r;
diffuseColor.rgb=mix(diffuseColor.rgb,diffuseColor.rgb*vec3(1.83,1.02,1.57),.48*pattern.b);
`
