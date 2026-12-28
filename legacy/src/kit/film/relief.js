import * as THREE from 'three'
import { erosion } from '../world/erosion.js'

let tile
export function mountains() {
  return tile ||= terrainTexture(erosion(1024))
}

export function terrainTexture(data) {
  const size = Math.sqrt(data.length / 4)
  const tile = new THREE.DataTexture(data, size, size)
  tile.wrapS = tile.wrapT = THREE.RepeatWrapping
  tile.minFilter = THREE.LinearMipmapLinearFilter
  tile.magFilter = THREE.LinearFilter
  tile.generateMipmaps = tile.needsUpdate = true
  return tile
}
