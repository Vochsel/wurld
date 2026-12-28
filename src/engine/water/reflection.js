import * as THREE from 'three'
import { G } from '../shared.js'

// Local tangent to the most visible reach. Weight a few metres along the
// stream so a camera travelling downstream does not jump from plane to plane.
export function visibleReach(cam, samples) {
  const eye = cam.position
  const m = cam.matrixWorldInverse.elements,
    p = cam.projectionMatrix.elements
  let mass = 0,
    height = 0,
    nx = 0,
    nz = 0
  let proximity = Infinity
  let sx = 0,
    sz = 0
  for (const { x, y, z, tx, tz, slope, width } of samples) {
    const a = x - eye.x,
      b = y - eye.y,
      c = z - eye.z
    const d = a * a + b * b + c * c
    if (d > 145 * 145 || b > 0.4) continue
    const v = -m[2] * a - m[6] * b - m[10] * c
    const r = width + 1.6
    if (v < -r) continue
    const h = Math.abs(m[0] * a + m[4] * b + m[8] * c)
    const k = Math.abs(m[1] * a + m[5] * b + m[9] * c)
    if ((h - r) * p[0] > v || (k - 0.44) * p[5] > v + r) continue
    const dist = Math.max(0.25, Math.sqrt(d) - width)
    if (dist < proximity) proximity = dist
    const s = (Math.max(0, h - width) * p[0]) / Math.max(1, v + width)
    const w = width / ((dist * dist + 4) ** 1.8 * (1 + s * s * 2))
    mass += w
    height += w * y
    sx += w * x
    sz += w * z
    nx -= w * tx * slope
    nz -= w * tz * slope
  }
  if (!mass) return null
  const normal = new THREE.Vector3(nx / mass, 1, nz / mass).normalize()
  const at = new THREE.Vector3(sx / mass, height / mass, sz / mass)
  return { normal, at, proximity }
}

// Mirror the camera through the local water plane. An oblique near plane
// clips the stream bed. Normals in the water shader perturb reflected rays
// between this camera and the environment at infinity.
export function reflectView(cam, mirror, normal, at) {
  const plane = new THREE.Plane().setFromNormalAndCoplanarPoint(normal, at)
  const y = plane.distanceToPoint(cam.position)
  if (y < 0.038) return false
  mirror.position.copy(cam.position).addScaledVector(normal, -2 * y)
  const dir = cam.getWorldDirection(new THREE.Vector3()).reflect(normal)
  mirror.up.set(0, 1, 0).applyQuaternion(cam.quaternion).reflect(normal)
  mirror.lookAt(dir.add(mirror.position))
  mirror.aspect = cam.aspect
  mirror.fov = (2 * Math.atan(1.24 * Math.tan((cam.fov * Math.PI) / 360)) * 180) / Math.PI
  mirror.near = cam.near
  mirror.far = cam.far
  mirror.updateProjectionMatrix()
  mirror.updateMatrixWorld()
  plane.constant += Math.min(0.035, y * 0.18)
  plane.applyMatrix4(mirror.matrixWorldInverse)
  const clip = new THREE.Vector4(...plane.normal.toArray(), plane.constant)
  const corner = new THREE.Vector4(Math.sign(clip.x), Math.sign(clip.y), 1, 1).applyMatrix4(
    mirror.projectionMatrixInverse,
  )
  if (clip.dot(corner) < 0.0001) return false
  clip.multiplyScalar(2 / clip.dot(corner))
  const e = mirror.projectionMatrix.elements
  e[2] = clip.x
  e[6] = clip.y
  e[10] = clip.z + 1
  e[14] = clip.w
  mirror.projectionMatrixInverse.copy(mirror.projectionMatrix).invert()
  return true
}

export function mirrorPass(uniforms, quality, film = false) {
  const mirror = new THREE.PerspectiveCamera()
  const reflection = new THREE.WebGLRenderTarget(2, 2, {
    type: THREE.HalfFloatType,
    depthTexture: new THREE.DepthTexture(2, 2),
    minFilter: THREE.LinearMipmapLinearFilter,
    generateMipmaps: true,
  })
  const U = {
    tMirror: { value: reflection.texture },
    tMirrorZ: { value: reflection.depthTexture },
    uReflect: { value: new THREE.Matrix4() },
    uReflectInv: { value: new THREE.Matrix4() },
    uPlane: { value: new THREE.Vector4() },
    uReflectWeight: { value: 0 },
  }
  Object.assign(uniforms, U)
  const eye = new THREE.Vector3(),
    rotation = new THREE.Quaternion()
  const sun = new THREE.Vector3()
  let last = -1,
    fov = 0,
    draws = 0
  const smooth = quality === 'smooth',
    high = quality === 'high'
  const range = smooth ? 23 : high ? 96 : 59
  return {
    reflection,
    mirror,
    invalidate() {
      last = -1
    },
    get draws() {
      return draws
    },
    render(rd, scene, cam, reach, prepare) {
      U.uReflectWeight.value = 0
      if (!reach || reach.proximity >= range) return
      const { normal, at, proximity } = reach
      const a = rd.domElement.width,
        b = rd.domElement.height
      const s = Math.min(
        smooth ? 0.33 : high ? 0.84 : 0.57,
        Math.sqrt((high ? 2200000 : smooth ? 157000 : 730000) / (a * b)),
      )
      const w = Math.max(2, Math.round(a * s)),
        h = Math.max(2, Math.round(b * s))
      const age = G.uTime.value - last
      if (
        // A stationary reflection still contains moving people and leaves.
        (film && age !== 0) ||
        last < 0 ||
        age < -0.0001 ||
        age >= (smooth ? 0.083 : high ? 0.028 : 0.046) ||
        (age !== 0 && eye.distanceToSquared(cam.position) > 0.025) ||
        eye.distanceToSquared(cam.position) > 0.1 ||
        Math.abs(rotation.dot(cam.quaternion)) < 0.99992 ||
        fov !== cam.fov ||
        !sun.equals(G.uSun.value) ||
        w !== reflection.width ||
        h !== reflection.height
      ) {
        if (!reflectView(cam, mirror, normal, at)) return
        reflection.setSize(w, h)
        U.uReflect.value.multiplyMatrices(mirror.projectionMatrix, mirror.matrixWorldInverse)
        U.uReflectInv.value.copy(U.uReflect.value).invert()
        U.uPlane.value.set(normal.x, normal.y, normal.z, -normal.dot(at))
        last = G.uTime.value
        fov = cam.fov
        sun.copy(G.uSun.value)
        eye.copy(cam.position)
        rotation.copy(cam.quaternion)
        try {
          prepare?.(true, mirror)
          rd.setRenderTarget(reflection)
          rd.clear()
          rd.render(scene, mirror)
        } finally {
          prepare?.(false)
        }
        draws++
      }
      U.uReflectWeight.value = 1 - THREE.MathUtils.smoothstep(proximity, range * 0.62, range)
    },
  }
}
