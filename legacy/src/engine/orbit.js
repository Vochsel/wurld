import * as THREE from 'three'
import { earthView } from '../kit/world/earth.js'
import { G, soft } from './shared.js'
import { weatherAt } from './conditions.js'

// Render the last 4.096 km of the approach with the actual local scene.
// The target stores display colours, matching the atlas shader. Restore
// the eye, field of view, render size and temporal history before returning.
function localAtlas(W, limit) {
  const { cam, rd, post } = W,
    previous = cam.clone(),
    size = rd.getDrawingBufferSize(new THREE.Vector2())
  const n = Math.min(limit, W.settings.quality === 'smooth' ? 768 : 1536)
  const target = new THREE.WebGLRenderTarget(n, n, {
    generateMipmaps: true,
    minFilter: THREE.LinearMipmapLinearFilter,
    depthBuffer: false,
  })
  const y = 5200
  try {
    cam.aspect = 1
    cam.fov = (2 * Math.atan(2048 / y) * 180) / Math.PI
    cam.position.set(0, y, 0)
    cam.up.set(0, 0, -1)
    cam.lookAt(0, 0, 0)
    post.size(n, n)
    W.frame(0, target)
    return target
  } catch (err) {
    target.dispose()
    throw err
  } finally {
    cam.copy(previous)
    rd.setRenderTarget(null)
    post.size(size.x, size.y)
    post.forget()
  }
}

export async function makeOrbit(W, marker) {
  const night = { value: 0 },
    air = { drift: { value: new THREE.Vector2() } }
  const model = {
    id: W.id,
    lat: W.geo.lat,
    lng: W.geo.lng,
    ground: W.ground.height(0, 0),
    reach: W.geo.parts.near.span,
    localAtlas: (width) => localAtlas(W, width),
  }
  let rotating = true,
    frame,
    lastHour = W.hour,
    lightVersion = W.lightVersion
  const planet = earthView(
    W.rd,
    model,
    'country',
    night,
    W.settings.quality,
    () => {
      rotating = false
    },
    air,
  )
  const offset = new THREE.Vector3(),
    target = new THREE.Vector3()
  const clock = () => {
    night.value = soft(0.18, -0.12, G.uSun.value.y)
  }
  clock()
  try {
    await planet.prepare()
  } catch (err) {
    planet.dispose()
    throw err
  }
  return {
    get phase() {
      return planet.phase
    },
    get opacity() {
      return planet.opacity
    },
    get altitude() {
      return planet.altitude
    },
    get hour() {
      return lastHour
    },
    lightVersion,
    skip: () => planet.skip(),
    dispose: () => planet.dispose(),
    start(out, focus, width, height) {
      if (out && !planet.phase) {
        offset.subVectors(W.cam.position, focus)
        const radius = Math.max(0.2, offset.length())
        frame = [
          focus.clone(),
          radius,
          Math.asin(THREE.MathUtils.clamp(offset.y / radius, -1, 1)),
          Math.atan2(offset.x, offset.z),
          W.cam.fov,
        ]
        rotating = true
      }
      if (!frame) return
      clock()
      planet.start(out, frame, width, height)
    },
    tick(dt, w, h, cinematic = true) {
      if (!planet.phase) return false
      planet.advance(dt, W.cam, target, w, h, rotating && cinematic)
      if (planet.opacity < 1) {
        W.cam.focus = W.cam.position.distanceTo(target)
        W.frame(dt)
      } else W.time += dt
      const wind = weatherAt(W.weather, W.time)
      air.drift.value.set(wind.driftX, wind.driftZ)
      W.rd.setRenderTarget(null)
      planet.draw(G.uSun.value, W.time, marker, G.uCloudy.value)
      if (!planet.phase) W.post.forget()
      return true
    },
  }
}
