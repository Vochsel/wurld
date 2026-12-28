// The four local layers all use the same orthographic projection, centred
// on the surveyed venue. Keep just the endpoints of this particular flight
// resident. A new stop can still fly with the world map and its OSM survey.
import * as THREE from 'three'
import { surveySites } from '../../worlds.js'

export { surveySites }
const world = { dayMap: 'day', geoMap: 'relief', cloudMap: 'clouds' }
const close = { regional: 'region', area: 'area', district: 'district', detail: 'detail', terrain: 'terrain' }

export function atlas(decode, extra = []) {
  const sources = new Map([...surveySites,...extra].map(s => [s.id,s]))
  const stations = new Map()
  const loader = new THREE.TextureLoader()
  const uniforms = {
    surveyed: { value:0 }, roads: { value:0 },
    surveyCentre: { value:new THREE.Vector2() },
    surveyAxes: { value:new THREE.Vector4(1,0,0,1) },
    detailSpan: { value:24.576 },
  }
  for (const key of [...Object.keys(world), ...Object.keys(close)]) uniforms[key] = { value: null }

  async function texture(name, wrap) {
    const src = import.meta.env.BASE_URL + 'earth/' + name + '.webp'
    if (decode) return decode(src, name, wrap)
    const map = await loader.loadAsync(src).catch(() => {
      throw new Error('Cannot load ' + src + '. Build the Earth maps before filming.')
    })
    map.colorSpace = THREE.NoColorSpace
    if (wrap) map.wrapS = THREE.RepeatWrapping
    map.anisotropy = wrap ? 4 : 2
    map.minFilter = THREE.LinearMipmapLinearFilter
    return map
  }
  let base
  async function load(names, prefix = '') {
    const rows = await Promise.all(Object.entries(names).map(async ([key, name]) => [key, await texture(prefix + name, !prefix)]))
    return Object.fromEntries(rows)
  }
  const bind = (layers) => {
    for (const key in layers) uniforms[key].value = layers[key]
  }
  return {
    uniforms,
    async prepare({ from, to, planet }) {
      const stops = [from, to, planet].filter(Boolean)
      if (!stops.length) return
      base ||= load(world).then(bind)
      const needed = new Set(stops.map((p) => p.id))
      for (const [id, layers] of stations) {
        if (needed.has(id)) continue
        for (const texture of Object.values(layers)) texture.dispose()
        stations.delete(id)
      }
      await base
      for (const site of stops) {
        const src = sources.get(site.id)
        if (!src || stations.has(site.id)) continue
        if (Math.abs(src.lat - site.at[0]) + Math.abs(src.lng - site.at[1]) > 0.00001) continue
        stations.set(site.id, await load(close, site.id.slice(0, 8) + '-'))
      }
    },
    use(site) {
      const layers = stations.get(site.id)
      uniforms.surveyed.value = layers ? 1 : 0
      uniforms.roads.value = layers && sources.get(site.id).roads ? 1 : 0
      if (layers) bind(layers)
      else for (const key in close) uniforms[key].value = null
    },
  }
}
