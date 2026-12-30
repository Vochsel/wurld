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

// The canvas backing texture expires when the browser presents it. Enqueue
// the copy synchronously after the draw. Mapping the staging buffer waits for
// that exact submission even on a long, heavily oversampled exposure.
export function makeReadback(surface, width, height) {
  const config = surface?.getConfiguration?.()
  if (!config || !['bgra8unorm', 'rgba8unorm'].includes(config.format)) throw Error('Expected an 8-bit WebGPU canvas')
  const { device, format } = config
  let failure
  device.addEventListener('uncapturederror', event => { failure = event.error.message })
  device.lost.then(info => { failure = 'WebGPU device lost: ' + info.reason + ' ' + info.message })
  surface.configure({ ...config, usage: config.usage | GPUTextureUsage.COPY_SRC })
  const bytesPerRow = Math.ceil(4 * width / 256) * 256
  const buffer = device.createBuffer({
    size: height * bytesPerRow, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ,
  })
  const image = new ImageData(width, height)
  const check = () => { if (failure) throw Error(failure) }
  return {
    async wait() {
      await device.queue.onSubmittedWorkDone()
      check()
    },
    async read() {
      const encoder = device.createCommandEncoder()
      encoder.copyTextureToBuffer({ texture: surface.getCurrentTexture() }, { buffer, bytesPerRow }, [width, height])
      device.queue.submit([encoder.finish()])
      try {
        await buffer.mapAsync(GPUMapMode.READ)
      } catch (err) {
        throw Error(failure || 'WebGPU readback failed: ' + err.message)
      }
      try {
        check()
        unpack(new Uint8Array(buffer.getMappedRange()), bytesPerRow, image, format)
        return image
      } finally {
        buffer.unmap()
      }
    },
  }
}

// The encoder expects tightly packed RGBA. Rows in a WebGPU texture copy
// align to 256 bytes. The presentation format varies across adapters.
export function unpack(src, stride, image, format) {
  const { width, height, data } = image
  const row = width * 4
  if (stride === row) data.set(src)
  else for (let y = 0; y < height; y++) data.set(src.subarray(y * stride, y * stride + row), y * row)
  if (format === 'bgra8unorm') {
    for (let i = 0; i < data.length; i += 4) {
      const b = data[i]
      data[i] = data[i + 2]
      data[i + 2] = b
    }
  }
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
