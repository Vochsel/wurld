// Limit total render area as well as pixel ratio. The colour, depth and
// multisample buffers all scale with the viewport, especially in fullscreen.
export const QUALITY = {
  auto: { label: 'Auto', budget: 3.2e6, samples: 2, ao: 'Medium', detail: 1 },
  smooth: { label: 'Smooth', budget: 1.35e6, samples: 0, ao: 'Performance', detail: .74 },
  high: { label: 'High', budget: 5.4e6, samples: 4, ao: 'High', detail: 1.52 },
}
export const qualityName = value => Object.hasOwn(QUALITY, value) ? value : 'auto'

export function resolution(mode, width, height, dpr, maxSize) {
  const cap = Math.min(maxSize / width, maxSize / height, Math.sqrt(QUALITY[mode].budget / (width * height)))
  const desired = mode === 'smooth' ? 1 : mode === 'high' ? Math.max(1.5, dpr) : dpr
  return Math.min(cap, 2, desired)
}

export function samples(rd, mode) {
  const gl = rd.getContext()
  const supported = gl.getInternalformatParameter(gl.RENDERBUFFER, gl.RGBA16F, gl.SAMPLES)
  return Math.min(QUALITY[mode].samples, supported?.[0] || 0, rd.capabilities.maxSamples)
}

// Keep the post-processing targets single-sampled. Leaf transparency uses
// sample coverage only when the scene's colour and depth buffers support it.
export function configure(rd, scene, ao, world, mode) {
  world.quality = mode
  world.msaa = samples(rd, mode)
  ao.setQualityMode(QUALITY[mode].ao)
  ao.configuration.halfRes = mode === 'smooth' || (mode === 'auto' && devicePixelRatio > 1)
  if (ao.beautyRenderTarget.samples === world.msaa) return
  ao.beautyRenderTarget.dispose()
  ao.beautyRenderTarget.samples = world.msaa
  scene.traverse(o => {
    const mat = o.material
    if (mat?.defines?.MOVING !== undefined && mat.map && mat.alphaTest && mat.alphaToCoverage !== (world.msaa > 1)) {
      mat.alphaToCoverage = world.msaa > 1
      mat.needsUpdate = true
    }
  })
}
