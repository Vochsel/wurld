// The viewport presents graded sRGB. Adding 8-bit code values with
// canvas globalAlpha darkens a bright sky seen through moving leaves.
// Average the display light for each exposure, then encode exactly once.
const linear = new Float32Array(256)
const srgb = new Uint8ClampedArray(65536)
for (let i = 0; i < linear.length; i++) {
  const v = i / 255
  linear[i] = v <= .04045 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4)
}
for (let i = 0; i < srgb.length; i++) {
  const v = i / 65535
  srgb[i] = 255 * (v <= .0031308 ? 12.92 * v : 1.055 * Math.pow(v, 1 / 2.4) - .055)
}

// Keep one sum per channel and reuse the last readback for the result.
// The fade is an editorial opacity, applied after resolving the shutter.
export function makeExposure(pixelCount) {
  const sum = new Float32Array(3 * pixelCount)
  return (rgba, index, count, opacity = 1) => {
    if (rgba.length !== 4 * pixelCount || index < 0 || index >= count) throw Error('Invalid exposure')
    if (index === 0) sum.fill(0)
    for (let i = 0, j = 0; i < rgba.length; i += 4) {
      sum[j++] += linear[rgba[i]]
      sum[j++] += linear[rgba[i + 1]]
      sum[j++] += linear[rgba[i + 2]]
    }
    if (index + 1 !== count) return
    const scale = 65535 / count
    const output = opacity === 1 ? srgb : srgb.map(v => v * opacity)
    for (let i = 0, j = 0; i < rgba.length; i += 4) {
      rgba[i] = output[(sum[j++] * scale + .5) | 0]
      rgba[i + 1] = output[(sum[j++] * scale + .5) | 0]
      rgba[i + 2] = output[(sum[j++] * scale + .5) | 0]
      rgba[i + 3] = 255
    }
    return rgba
  }
}
