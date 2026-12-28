import * as THREE from 'three'
import { survey } from './survey.js'
import { atlas } from '../film/atlas.js'
import { aerial } from '../film/aerial.js'

// Widths of the day, elevation / city lights and cloud maps, then the
// regional maps and local survey. Ratios are 2:1 worldwide, 1:1 locally.
const limits = {
  smooth: [2048, 2048, 1024, 768, 1024],
  auto: [4096, 4096, 2048, 1280, 2048],
  high: [8192, 8192, 4096, 2560, 3072],
}

export function earthMaps(rd, m, site, quality, night) {
  const controller = new AbortController()
  const layer = survey(m)
  const objects = []
  const widths = limits[quality].map(n => Math.min(n,rd.capabilities.maxTextureSize))
  let decode = Promise.resolve()
  function upload(map) {
    objects.push(map)
    rd.initTexture(map)
    return map
  }
  async function read(src, name, wrap) {
    // Decode one at a time. Peak memory otherwise includes full-sized
    // source rasters as well as *all* of the resized textures.
    const index = wrap ? ['day','relief','clouds'].indexOf(name) : /-detail$/.test(name) ? 4 : 3
    // The six original close surveys are 2560px. The larger Melbourne
    // footprint needs 3072px. Never resample a layer above its native size.
    const native = wrap ? Infinity : /-region$/.test(name) ? 2560
      : name === 'melb-detail' ? 3072 : /-detail$/.test(name) ? 2560 : 2048
    const width = Math.min(widths[index], native)
    const response = await fetch(src,{signal:controller.signal})
    if (!response.ok) throw new Error('Missing Earth layer '+name)
    const blob = await response.blob()
    const bitmap = await createImageBitmap(blob, {
      resizeWidth:width, resizeHeight:wrap ? width/2 : width, resizeQuality:'high',
      imageOrientation:'flipY', premultiplyAlpha:'none', colorSpaceConversion:'none',
    })
    try {
      controller.signal.throwIfAborted()
      const map = new THREE.Texture(bitmap)
      map.flipY = false
      map.anisotropy = wrap ? 4 : 2
      if (wrap) map.wrapS = THREE.RepeatWrapping
      map.needsUpdate = true
      return upload(map)
    } finally {
      bitmap.close()
    }
  }
  const maps = atlas((...params) => {
    decode = decode.then(() => read(...params))
    return decode
  })
  const near = { value:null }
  let dark, local
  function streets() {
    const next = night.value > .5
    if (dark === next) return
    local?.dispose()
    if(m.localAtlas){
      local=m.localAtlas(widths[4])
      near.value=local.texture
    } else {
      local=near.value=aerial(m,{...site,night:next},widths[4])
      rd.initTexture(near.value)
    }
    dark = next
  }
  return {
    uniforms: { ...maps.uniforms, aerialMap:near },
    streets,
    async load() {
      const anchor = layer?.site || site
      try {
        await maps.prepare({planet:anchor})
      } catch (err) {
        controller.signal.throwIfAborted()
        if (!maps.uniforms.dayMap.value) throw err
        // A new venue can always use the base globe and its street survey.
        console.warn('Local imagery unavailable',err)
      }
      controller.signal.throwIfAborted()
      maps.use(anchor)
      if (layer) {
        maps.uniforms.surveyAxes.value.copy(layer.axes)
        maps.uniforms.surveyCentre.value.copy(layer.centre)
        maps.uniforms.detailSpan.value = layer.span
      }
      streets()
    },
    dispose() {
      controller.abort()
      for (const map of objects) map.dispose()
      local?.dispose()
    },
  }
}
