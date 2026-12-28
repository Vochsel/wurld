// The sun's shadows. Two cascades follow the viewer; the third covers the whole place and is only redrawn when the sun moves.
import * as THREE from 'three'
import { G } from './shared.js'

export function sunlight(
  scene,
  { place = 460, sizes = [2048, 2048, 4096], reach = [26, 125], interval = 0.073, film = false } = {},
) {
  const spans = [...reach, place],
    lights = [],
    hooks = [],
    casterRadius = place + 60,
    offsets = spans.map(() => new THREE.Vector2())
  const stamped = [-Infinity, -Infinity, -Infinity]
  const dir = new THREE.Vector3(),
    at = new THREE.Vector3(),
    M = new THREE.Matrix4(),
    right = new THREE.Vector3(),
    up = new THREE.Vector3()
  // Moving objects would leave a second, stationary shadow if baked
  // into the cached terrain. Draw them across the course in the top
  // half of the regularly updated middle map. A shared sampler
  // keeps the terrain shader within WebGL's 16 fragment texture units.
  const omitted = [],
    actorCamera = new THREE.OrthographicCamera(-1, 1, 1, -1, 1, 1100),
    fineCamera = film ? actorCamera.clone() : null,
    actorPasses = film ? 2 : 1,
    lowerHalf = new THREE.Matrix4().makeScale(1, 0.5, 1),
    moving = (m) => m?.defines?.MOVING != null
  let middleCamera
  function omit(animated, fineOnly = false) {
    scene.traverseVisible((o) => {
      if (!o.castShadow || !o.material) return
      const mobile = Array.isArray(o.material) ? o.material.some(moving) : moving(o.material)
      if (mobile !== animated && (!fineOnly || o.isSkinnedMesh)) return
      o.castShadow = false
      omitted.push(o)
    })
  }
  function restoreCasters() {
    for (const o of omitted) o.castShadow = true
    omitted.length = 0
    lights[1].shadow.camera = middleCamera
  }
  spans.forEach((r, i) => {
    const l = new THREE.DirectionalLight('#fff', i ? 0 : 1),
      s = l.shadow
    l.castShadow = true
    s.mapSize.set(sizes[i], sizes[i])
    if (i === 1) {
      middleCamera = s.camera
      s.mapSize.y *= 2
      const upper = new THREE.Vector4(0, 0.5, 1, 0.5),
        lower = new THREE.Vector4(0, 0, 1, 0.5)
      s.getViewportCount = () => actorPasses + 1
      s.getViewport = (index) => (index < actorPasses ? upper : lower)
    }
    Object.assign(s.camera, { left: -r, right: r, top: r, bottom: -r, near: 1, far: 1100 })
    s.camera.updateProjectionMatrix()
    // Like the middle cascade, the fixed map needs a little over one
    // texel of depth bias. Too much leaves a sunlit gap at trunk bases.
    const texel = (2 * r) / sizes[i]
    s.bias = [-0.000026, -0.00014, (-1.32 * texel) / (s.camera.far - s.camera.near)][i]
    s.normalBias = [0.009, 0.054, 0.32 * texel][i]
    s.autoUpdate = false
    const was = s.updateMatrices.bind(s)
    s.updateMatrices = (x, viewport) => {
      restoreCasters()
      if (i === 1 && viewport < actorPasses) {
        s.camera = viewport === 0 ? actorCamera : fineCamera
        was(lights[2])
        omit(false, viewport === 1)
        return
      }
      was(x)
      if (i === 1) s.matrix.premultiply(lowerHalf)
      G.uShadowOffset.value.copy(offsets[i])
      for (const f of hooks) f(i)
      if (i === 2) omit(true)
    }
    scene.add(l, l.target)
    lights.push(l)
  })
  return {
    lights,
    casterRadius,
    restoreCasters,
    onCascade: (f) => hooks.push(f),
    refresh() {
      for (const light of lights) light.shadow.needsUpdate = true
    },
    update(eye, look, ground, scale = 1, refresh = false) {
      dir.copy(G.uSun.value)
      if (dir.y < 0.03) {
        dir.y = 0.03
        dir.normalize()
      }
      lights[0].color.copy(G.uSunCol.value)
      M.lookAt(dir, at.set(0, 0, 0), THREE.Object3D.DEFAULT_UP)
      right.setFromMatrixColumn(M, 0)
      up.setFromMatrixColumn(M, 1)
      lights.forEach((l, i) => {
        if (i === 2 && l.shadow.map && !l.shadow.needsUpdate) return
        // While climbing in a film, keep the same raster in light space.
        // Scaling by camera altitude resamples every single leaf at once.
        const r = i < 2 ? reach[i] * (film ? 1 : scale) : place
        if (i < 2) at.copy(eye).addScaledVector(look, r * 0.72)
        else {
          at.set(0, 0, 0)
          // Retain a band of off-map casters around the detailed receivers.
          // Allow for the length of a 30 m crown's shadow in sloping light.
          const cast = (30 * Math.hypot(dir.x, dir.z)) / dir.y
          const outer = Math.min(place * 0.98, casterRadius - Math.min(place * 0.36, cast))
          G.uWideBlend.value.set(outer * 0.8, outer)
          // The players occupy the central fairways. Project their
          // footprint and allow enough height for passing birds. At low
          // sun this makes many more texels available for thin wings.
          const radius = place * 0.735
          const bottom = -radius * dir.y - 10 * up.y
          const top = radius * dir.y + 106 * up.y
          Object.assign(actorCamera, { left: -radius, right: radius, bottom, top })
          actorCamera.updateProjectionMatrix()
          // A bird's body can pass between two depth samples. In film,
          // cover the gaps with a second, half-texel sample of skinned
          // meshes in the same buffer. Keep the closest depth of the two.
          if (fineCamera) {
            const n = sizes[1]
            fineCamera.copy(actorCamera).setViewOffset(n, n, 0.5, 0.5, n, n)
          }
          // Both orthographic cameras use the same light and depth range.
          // Transform the cached map's UV to the moving view's UV.
          G.uMovingSpace.value.set(
            place / radius,
            (2 * place) / (top - bottom),
            (radius - place) / (2 * radius),
            (-place - bottom) / (top - bottom),
          )
        }
        if (i < 2) at.y = Math.min(at.y, ground(at.x, at.z) + r * 0.4)
        // whole texels at a time, so edges don't crawl
        const px = (2 * r) / sizes[i],
          a = at.dot(right),
          b = at.dot(up)
        const offset = offsets[i].set(Math.round(a / px), Math.round(b / px))
        at.addScaledVector(right, offset.x * px - a).addScaledVector(up, offset.y * px - b)
        // The far edge of the middle cascade moves by only a fraction of
        // a texel during a gust. Amortise those renders while following
        // camera cuts and keeping close, moving shadows at full rate.
        const age = G.uTime.value - stamped[i]
        const threshold = i === 1 ? r * 0.023 : 0
        const moved = l.target.position.distanceToSquared(at) > threshold * threshold
        const update = refresh || moved || age < 0 || (i === 0 ? age > 0 : age >= interval)
        if (!update && l.shadow.map && !l.shadow.needsUpdate) return
        stamped[i] = G.uTime.value
        l.shadow.needsUpdate = true
        const c = l.shadow.camera
        if (c.right !== r) {
          c.left = c.bottom = -r
          c.right = c.top = r
          c.updateProjectionMatrix()
        }
        l.target.position.copy(at)
        l.position.copy(at).addScaledVector(dir, 550)
        l.target.updateMatrixWorld()
      })
    },
  }
}
