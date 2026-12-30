// The archive shades into floating-point linear Rec.709 targets. This is
// the only display transform, after motion accumulation, the lens and bloom.
// Share the same ACEScg conversion and SDR output as the WebGPU viewer.
import { Data3DTexture, LinearFilter, NoColorSpace } from 'three'
import cubeUrl from '../../../crates/wurld-gpu/src/aces-sdr.rgba?url'
import camera from '../../../crates/wurld-gpu/src/aces-camera.json'

const [gain, turfCompression] = camera

const response = await fetch(cubeUrl)
if (!response.ok) throw new Error(`Cannot load the display transform (${response.status})`)
const data = new Uint8Array(await response.arrayBuffer())
const size = Math.round(Math.cbrt(data.length / 4))
if (size ** 3 * 4 !== data.length || size < 2) throw new Error('Incomplete display transform')
const table = new Data3DTexture(data, size, size, size)
table.minFilter = table.magFilter = LinearFilter
// These are already display codes. The sampler must not linearise them.
table.colorSpace = NoColorSpace
table.needsUpdate = true

export const displayUniforms = { uAces: { value: table } }

export const display = /* glsl */ `
  uniform highp sampler3D uAces;
  vec3 displayColour(vec3 c, vec3 light, float night, float exposure) {
    c = max(c + light * mix(.027, .062, night), vec3(0.)) * exposure;
    // Compress the chroma of yellow-green foliage independently of the
    // sky and masonry. Keep linear luminance and the neutral axis fixed.
    float y = dot(c, vec3(.2126, .7152, .0722));
    vec2 green = (c.gg - c.rb) / max(y, .001);
    float turf = smoothstep(.015, .245, green.x) * smoothstep(.08, .62, green.y);
    c = mix(vec3(y), c, .98 - ${turfCompression} * turf);
    // Camera calibration, in front of the OCIO view. The older shoulder
    // landed middle grey higher than ACES SDR at the same exposure.
    c *= ${gain};
    vec3 pos = clamp(log2(1. + 64. * c) / 13., 0., 1.);
    vec3 dim = vec3(textureSize(uAces, 0));
    return texture(uAces, (pos * (dim - 1.) + .5) / dim).rgb;
  }
`
