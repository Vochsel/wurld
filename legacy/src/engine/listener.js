// A listener travels with the lens. Use the same ground, watercourses,
// roof bounds and moving rain field as the picture, all in metres.
import { rainAt, weatherAt } from './conditions.js'
import { soft, clamp, lerp } from './shared.js'

export function sheltered({ x, y, z }, roofs = []) {
  for (const roof of roofs) {
    if (y > roof.y) continue
    const dx = x - roof.x,
      dz = z - roof.z
    const c = Math.cos(roof.a ?? 0),
      s = Math.sin(roof.a ?? 0)
    const u = c * dx - s * dz,
      v = s * dx + c * dz
    const [x0, z0, x1, z1] = roof.bounds
    if (u > x0 && u < x1 && v > z0 && v < z1) return true
  }
  return false
}

export function locate(cam, x, y, z) {
  const p = cam.position,
    m = cam.matrixWorld.elements
  x -= p.x
  y -= p.y
  z -= p.z
  const range = Math.hypot(x, y, z)
  return { range, pan: clamp((m[0] * x + m[1] * y + m[2] * z) / Math.max(1, range), -1, 1) * 0.83 }
}

// Weight a short reach of water instead of snapping from one section
// to another as a listener crosses a bend. Sampled points are 4 m apart.
export function streamSound(cam, creeks) {
  const p = cam.position
  let leftRight = 0,
    total = 0,
    near = Infinity
  for (const { l, v, w } of creeks) {
    for (let i = 0; i < l.length; i++) {
      const x = l[i][0],
        z = l[i][1]
      if (Math.abs(p.x - x) > 46 || Math.abs(p.z - z) > 46) continue
      const { range, pan } = locate(cam, x, v[i], z)
      const d = Math.max(0.1, range - 0.5 * w)
      const weight = soft(39, 13, d) / (d * d + 17)
      total += weight
      leftRight += weight * pan
      near = Math.min(d, near)
    }
  }
  return {
    level: total ? soft(39, 3, near) / (1 + (near / 11) ** 2) : 0,
    pan: total ? (0.74 * leftRight) / total : 0,
  }
}

export function soundField(W, orbit = 0) {
  const { cam, ground, plan, conditions: air, hour } = W
  const p = cam.position
  const height = Math.max(0, p.y - ground.height(p.x, p.z))
  const sky = soft(3, 62, height)
  const landed = 1 - soft(0, 0.95, orbit)
  const rain = rainAt(air, p)
  const outside = !sheltered(p, plan.roofs)
  // The last, distant calls fade below the cloud deck. A very high
  // camera should hear only air until the tops of the trees resolve.
  const life = (1 - 0.86 * rain) * (1 - 0.84 * sky) * (1 - soft(57, 164, height))
  const day = soft(5.1, 6.9, hour) * soft(20.2, 18.3, hour)
  const morning = soft(12.1, 7.5, hour) * day
  const evening = soft(13.9, 18.2, hour) * day
  const water = streamSound(cam, ground.creeks)
  return {
    cutoff: outside ? 17200 : 2400,
    level: landed * (outside ? 1 : 0.55),
    beds: {
      air: 0.3 + 0.64 * air.wind + 0.43 * sky,
      morning: life * morning,
      evening: life * (evening + 0.38 * (1 - day)),
      grove: life * day * (1 - Math.max(morning, evening) * 0.93),
      rain: Math.sqrt(rain) * (outside ? 1 : 1.42),
      creek: water.level,
    },
    pan: water.pan,
  }
}

// Keep a compact, replayable path for custom films. A separate camera
// keeps these queries independent of the renderer and its temporal state.
export function listenAlong(W, shot, duration) {
  const cam = W.cam.clone()
  const steps = Math.max(1, Math.ceil(duration * 5))
  const path = []
  let previous
  const snap = (x) => Math.round(x * 1000) / 1000
  for (let i = 0; i <= steps; i++) {
    const t = (i * duration) / steps
    const { eye, aim } = shot.frame(t / shot.seconds, t)
    cam.position.copy(eye)
    cam.lookAt(aim)
    cam.updateMatrixWorld()
    const view = {
      cam,
      ground: W.ground,
      plan: W.plan,
      hour: shot.hour,
      conditions: weatherAt(shot.weather, (shot.simTime ?? shot.clock) + t),
    }
    const { cutoff, level, beds, pan } = soundField(view, shot.key === 'earth' ? 1 - soft(9.1, 11.83, t) : 0)
    const sample = {
      t: snap(t),
      cutoff,
      level: snap(level),
      pan: snap(pan),
      ...Object.fromEntries(Object.entries(beds).map(([k, v]) => [k, snap(v)])),
    }
    if (shot.key === 'walk' && W.crowd?.walkAt) {
      // A five-Hz path brackets both shoes. Resolve the crossing time
      // within each interval, then place it in the moving stereo field.
      const group = W.crowd.walkAt((shot.simTime ?? shot.clock) + t, 6)
      const walkers = group.map(({ x, z, phase }) => ({
        phase,
        ...locate(cam, x, W.ground.height(x, z), z),
      }))
      sample.steps = []
      for (const [id, current] of walkers.entries()) {
        const prev = previous?.walkers[id]
        if (!prev) continue
        for (let step = Math.floor(prev.phase) + 1; step <= current.phase; step++) {
          const k = (step - prev.phase) / (current.phase - prev.phase)
          sample.steps.push({
            id,
            step,
            t: snap(lerp(previous.t, t, k)),
            pan: snap(lerp(prev.pan, current.pan, k)),
            range: snap(lerp(prev.range, current.range, k)),
          })
        }
      }
      previous = { t, walkers }
    }
    path.push(sample)
  }
  return path
}
