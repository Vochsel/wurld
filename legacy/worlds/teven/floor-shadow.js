// Small feet on the shaded side of the building can fall between the
// samples used by screen-space occlusion. Project the lowest parts of
// the actual furniture onto an 8-bit contact map as the shop is built.
import * as THREE from 'three'

const density = 32,
  width = 28 * density,
  height = 10 * density
export function floorShadow(furniture, inverse) {
  const low = new Uint8Array(width * height).fill(255)
  const p = new THREE.Vector3()
  for (const mesh of furniture.children) {
    const positions = mesh.geometry.attributes.position
    for (let i = 0; i < positions.count; i++) {
      p.fromBufferAttribute(positions, i).applyMatrix4(inverse)
      if (p.y < 0.128 || p.y > 0.99 || Math.abs(p.x) >= 13.15 || p.z < 1 || p.z > 8.9) continue
      const j = Math.floor((p.x + 14) * density) + Math.floor(p.z * density) * width
      low[j] = Math.min(low[j], Math.max(0, Math.round(255 * (p.y - 0.14))))
    }
  }
  const contact = new Uint8Array(low.length)
  for (let i = 0; i < low.length; i++) {
    if (low[i] === 255) continue
    const lift = low[i] / 255
    const radius = (0.135 + 0.43 * lift) * density
    const reach = Math.ceil(radius)
    const strength = 162 / (1 + 7 * lift)
    const scale = 1 / (radius * radius)
    // Use the darkest sample to keep the shading independent of
    // tessellation. A raised seat throws a broader, softer shadow.
    for (let v = -reach; v <= reach; v++) {
      for (let u = -reach; u <= reach; u++) {
        const falloff = 1 - (u * u + v * v) * scale
        if (falloff <= 0) continue
        const j = i + u + v * width
        contact[j] = Math.max(contact[j], Math.round(strength * falloff * falloff * falloff))
      }
    }
  }
  const map = new THREE.DataTexture(contact, width, height, THREE.RedFormat)
  map.magFilter = THREE.LinearFilter
  map.minFilter = THREE.LinearMipmapLinearFilter
  map.generateMipmaps = map.needsUpdate = true
  return map
}
