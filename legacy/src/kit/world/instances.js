// Trees, stones and parked cars share batches across the district. A single
// bounding box admits every object. Compact visible transforms at the start of each
// instance buffer. Keep the remainder intact for the separate sun shadow pass.
import * as THREE from 'three'

export function instances() {
  const batches = []
  const projection = new THREE.Matrix4()
  const frustum = new THREE.Frustum()
  const bounds = new THREE.Sphere()

  function batch(mesh, secondary, radii, threshold = 41) {
    const n = mesh.count
    if (!n) return
    mesh.frustumCulled = false
    if (secondary) secondary.frustumCulled = false
    const objects = [mesh, secondary].filter(Boolean)
    const channels = o => [o.instanceMatrix, o.instanceColor, ...Object.values(o.geometry.attributes).filter(a => a.isInstancedBufferAttribute)].filter(Boolean)
    const source = channels(mesh).map(a => a.array.slice())
    const transforms = source[0]
    const indices = new Int32Array(n)
    const order = Int32Array.from({ length: n }, (_, i) => i)
    const level = new Uint8Array(n)
    const centre = new Float32Array(n * 5)
    const b = new THREE.Sphere(), other = new THREE.Sphere(), M = new THREE.Matrix4()
    const buffers = new Map()
    for (const o of objects) {
      if (!o.geometry.boundingSphere) o.geometry.computeBoundingSphere()
      const attributes = channels(o)
      for (const a of attributes) a.setUsage(THREE.DynamicDrawUsage)
      buffers.set(o, attributes)
    }
    // Include the complete frond span, height variation, and a margin for gusts.
    for (let i = 0; i < n; i++) {
      M.fromArray(transforms, i * 16)
      b.copy(mesh.geometry.boundingSphere).applyMatrix4(M)
      if (secondary) b.union(other.copy(secondary.geometry.boundingSphere).applyMatrix4(M))
      b.center.toArray(centre, i * 5)
      centre[i * 5 + 3] = b.radius + .56
      centre[i * 5 + 4] = (typeof radii === 'number' ? radii : radii[i]) * (.93 + (i * .61803 % 1) * .14)
    }
    let visible = n
    mesh.onBeforeShadow = () => { mesh.count = n }
    mesh.onAfterShadow = () => { mesh.count = visible }
    if (secondary) secondary.castShadow = false

    // The partition rarely changes while the camera is in motion. Upload
    // only when an instance enters, leaves, or changes levels of detail.
    function upload(o, count, start, step, all) {
      let dirty = false
      const attributes = buffers.get(o)
      for (let i = 0, j = start; i < (all ? n : count); i++, j += step) {
        const index = indices[j]
        if (all && order[i] === index) continue
        if (all) order[i] = index
        for (let c = 0; c < attributes.length; c++) {
          const { array, itemSize } = attributes[c]
          for (let k = 0; k < itemSize; k++) array[i * itemSize + k] = source[c][index * itemSize + k]
        }
        dirty = true
      }
      if (dirty) for (const a of attributes) a.needsUpdate = true
      o.count = count
    }
    batches.push((eye, focalPixels, shadows) => {
      let full = 0, coarse = n, changed = false
      for (let i = 0, k = 0; i < n; i++, k += 5) {
        bounds.center.fromArray(centre, k)
        bounds.radius = centre[k + 3]
        let next = 0
        if (frustum.intersectsSphere(bounds)) {
          const r = centre[k + 4] * focalPixels
          const distance2 = eye.distanceToSquared(bounds.center)
          const switchAt = threshold * (level[i] === 1 ? .93 : 1.07)
          if (secondary && distance2 * .72 < r * r && distance2 * switchAt * switchAt > r * r) {
            indices[--coarse] = i
            next = 2
          } else if (distance2 * .72 < r * r) {
            indices[full++] = i
            next = 1
          }
        }
        if (level[i] !== next) changed = true
        level[i] = next
      }
      if (changed) {
        let hidden = full
        for (let i = 0; i < n; i++) if (!level[i]) indices[hidden++] = i
        upload(mesh, full, 0, 1, true)
        if (secondary) upload(secondary, n - coarse, n - 1, -1, false)
      } else if (!full) {
        mesh.count = 0
        if (secondary) secondary.count = n - coarse
      }
      visible = full
      mesh.visible = shadows || full > 0
      if (secondary) secondary.visible = coarse < n
    })
  }

  // Chairs, place settings and desk accessories can be repositioned by
  // people. Preserve their instance indices and cull only a complete batch
  // when even the largest example would be below its screen-space limit.
  // Bottles and glasses inside a building that's shut are seen only through
  // its windows, if at all, so there they have to look four times as big.
  function props(o) {
    if (!o.count || !o.boundingSphere) return
    const M = new THREE.Matrix4(), g = o.geometry
    let scale = 0
    for (let i = 0; i < o.count; i++) {
      o.getMatrixAt(i, M)
      scale = Math.max(scale, M.getMaxScaleOnAxis())
    }
    if (!g.boundingSphere) g.computeBoundingSphere()
    const radius = scale * g.boundingSphere.radius
    const threshold = o.userData.small ? 2.35 : 1.1
    const s = o.boundingSphere.clone()
    let ready = false
    batches.push((eye, pixels, shadows, shut) => {
      if (!ready) {
        // Mounted kits are stationary, even when a door or chair moves.
        o.updateWorldMatrix(true,false)
        s.applyMatrix4(o.matrixWorld)
        ready = true
      }
      const least = shut && o.userData.indoors && radius < .32 ? 10 : threshold
      const limit = s.radius + pixels * radius / (least * (o.visible ? .91 : 1.09))
      o.visible = eye.distanceToSquared(s.center) < limit * limit
    })
  }

  function update(cam, height, shadows, shut = false) {
    frustum.setFromProjectionMatrix(projection.multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse))
    const focalPixels = height * .5 * cam.projectionMatrix.elements[5]
    for (const choose of batches) choose(cam.position, focalPixels, shadows, shut)
  }
  return { batch, props, update }
}
