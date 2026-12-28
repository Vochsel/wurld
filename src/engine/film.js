// Reuse the surveyed track. Filter the direction separately from the
// camera car so even a small change in ground level cannot bob the lens.
import { CatmullRomCurve3, CubicBezierCurve3 } from 'three'
import { above, point } from './track.js'
import { clamp, lerp } from './shared.js'

export function stabilise(samples, radius) {
  const last = samples.length - 1
  const weights = Array.from({ length: 2 * radius + 1 }, (_, i) =>
    Math.exp(-3.7 * ((i - radius) / radius) ** 2),
  )
  const mass = weights.reduce((a, b) => a + b)
  // Extend the tangents past both ends instead of coming to a stop.
  function extended(index) {
    if (index >= 0 && index <= last) return samples[index]
    const at = clamp(index, 0, last)
    return samples[at]
      .clone()
      .multiplyScalar(2)
      .sub(samples[2 * at - index])
  }
  const train = samples.map((_, i) => {
    const v = point(0, 0, 0)
    weights.forEach((w, j) => v.addScaledVector(extended(i + j - radius), w / mass))
    return v
  })
  return new CatmullRomCurve3(train, false, 'catmullrom')
}

export function flyCamera(route, from, to, seconds) {
  const count = Math.max(64, Math.ceil(seconds * 15))
  const frames = Array.from({ length: count + 1 }, (_, i) => {
    // Carry some speed through the tee, ease out over the front apron.
    const t = i / count
    const u = t + t * (1 - t) * (0.19 + 0.37 * t)
    return route.frame(lerp(from, to, u))
  })
  const position = stabilise(
    frames.map((p) => p.eye),
    10,
  )
  const direction = stabilise(
    frames.map(({ eye, aim }) => aim.clone().sub(eye).normalize()),
    22,
  )
  const a = frames[0].fov,
    b = frames.at(-1).fov
  return (u) => {
    const t = clamp(u)
    const eye = position.getPoint(t)
    const aim = direction
      .getPoint(t)
      .setLength(lerp(40, 15, t * t))
      .add(eye)
    return { eye, aim, fov: lerp(a + 1.5, b, t * t * (3 - 2 * t)) }
  }
}

export function filmCamera(W, views, shot) {
  const { key, fly, path } = shot
  const over = (a) => above(W, ...a)
  if (fly) {
    const [id, from, to] = fly
    const { route } = views.stops.find((v) => v.key === String(id))
    return flyCamera(route, from, to, shot.seconds)
  }
  if (path) {
    const curve = new CubicBezierCurve3(...path.map((p) => point(...p)))
    return (t) => {
      const eye = curve.getPoint(t)
      const heading = 0.474 + 1.873 * t * t * (2.34 - 1.34 * t)
      const tilt = 0.193 + 0.416 * Math.sin(t * 2.33)
      const look = point(Math.cos(heading), -Math.tan(tilt), Math.sin(heading))
      return { eye, aim: eye.clone().addScaledVector(look, 100), fov: 48 - t * 6 }
    }
  }
  if (key === 'walk') {
    const [dx, dz] = W.plan.holes[5].dir
    // Frame the group and its trolleys, leaving room on the leading
    // side. Glide alongside at their average pace, independent of the
    // body sway of any one walker or the bumps beneath the wheels.
    const marks = (dt) => {
      const lane = W.crowd.walkAt?.(shot.clock + dt, 6)
      if (!lane?.length) return over([-42 + dx * dt, 1, -214 + dz * dt])
      const centre = point(0, 0, 0)
      for (const p of lane) {
        centre.add(over([lerp(p.x, p.bx, 0.26), 1.01, lerp(p.z, p.bz, 0.26)]))
      }
      return centre.multiplyScalar(1 / lane.length)
    }
    const start = marks(0),
      end = marks(shot.seconds)
    const offset = (t) => {
      const aim = start.clone().lerp(end, t)
      const theta = 0.57 + 0.327 * t
      const distance = 9.56 - 0.946 * t
      const front = distance * Math.cos(theta),
        side = distance * Math.sin(theta)
      const eye = over([aim.x + dx * front - dz * side, 1.17 + 0.27 * t, aim.z + dz * front + dx * side])
      return { eye, aim }
    }
    const a = offset(0).eye.y,
      b = offset(1).eye.y
    return (t) => {
      const { eye, aim } = offset(t)
      eye.y = lerp(a, b, t)
      return { eye, aim, fov: 31.6 - 0.54 * t, focus: 7.45 - 1.036 * t }
    }
  }
  if (key === 'roll') {
    const [x, z] = W.plan.holes[8].pin
    return (t, dt) => {
      const ball = W.crowd.puttAt(9, shot.clock + dt)
      const glide = t * (2 - t)
      const eye = over([x + 0.514 - 0.117 * glide, 0.181 + 0.032 * t, z - 0.274 + 0.077 * t])
      const aim = over([x, 0.011, z + 0.032 * (1 - t)]).lerp(ball, 0.422)
      return { eye, aim, fov: 34, focus: eye.distanceTo(ball) }
    }
  }
  const [x, y, z, pan = 0, origin = 0.5] = shot.slide || [0, 0, 0]
  const base = shot.eye
    ? { eye: over(shot.eye), aim: over(shot.aim), fov: shot.fov }
    : views.places.find((p) => p.key === shot.place).pose
  const delta = point(x, y, z)
  return (t) => {
    const k = t - origin
    const eye = base.eye.clone().addScaledVector(delta, k)
    const aim = base.aim.clone().addScaledVector(delta, k * pan)
    const view = { eye, aim, fov: base.fov }
    if (key === 'leaves') view.focus = 0.81 + 0.57 * t * t * (3 - 2 * t)
    if (key === 'grass') eye.y = W.floor(eye.x, eye.z) + 0.203 + 0.1 * t
    return view
  }
}

// Quantise first. This keeps split actions and their sound sample-accurate
// even when a cut cannot land on an exact frame at the chosen frame rate.
export function planFilm(W, views, shots, cuts, fps, query) {
  if (!cuts.length) {
    cuts =
      W.id === 'teven' ? Object.keys(shots).filter((k) => W.crowd || !shots[k].actors) : [views.places[0].key]
  }
  const get = (key) => [...views.places, ...views.stops].find((p) => p.key === String(key))
  const edit = []
  for (const key of cuts) {
    const r = get(key)?.route
    const shot = r
      ? { seconds: r.duration, hour: W.hour, clock: W.time, frame: (t) => r.frame(t) }
      : W.id === 'teven' && Object.hasOwn(shots, key)
        ? shots[key]
        : null
    if (!shot) throw new Error('Unknown shot ' + key)
    if (shot.actors && !W.crowd) throw new Error(key + ' needs the Teven cast. Remove people=0 to render it.')
    const weather = query.has('weather') ? W.weather : (shot.weather ?? W.weather)
    const hour = query.has('hour') ? W.hour : shot.hour
    const frames = Math.max(1, Math.round(fps * shot.seconds))
    const prev = edit.at(-1)
    const take = { key, ...shot, weather, hour, frames, legacy: W.settings.legacy, blendOut: 0 }
    if (take.fly) {
      const [n] = take.fly
      const { metres, hole } = get(n)
      take.card = { number: n, metres, par: hole.par }
      if (key === 'first' && prev?.key !== 'drive') {
        take.chapter = '1  /  From the clubhouse'
        take.blend = 0.73
      }
      if (key === 'sixth' && prev?.key !== 'walk') take.chapter = '6  /  Across the valley'
    }
    if (take.legacy && (key === 'chip' || key === 'eighth')) take.clock += shot.legacyOffset
    const departing =
      key === 'last' && prev?.key === 'house' && prev.hour === hour && prev.weather === weather
    if (departing) take.blend = 0
    if (
      prev &&
      (departing ||
        (key === 'roll' && prev.key === 'cup') ||
        (key === 'salute' && prev.key === 'roll') ||
        (key === 'first' && prev.key === 'drive') ||
        (key === 'chip' && prev.key === 'eighth'))
    ) {
      take.clock = prev.clock + prev.frames / fps
    }
    take.blendIn = prev ? Math.min(frames - 1, Math.round(fps * (take.blend || 0))) : 0
    if (prev) prev.blendOut = take.blendIn
    edit.push(take)
  }
  for (const take of edit) {
    take.seconds = (take.frames + take.blendOut) / fps
    take.simTime = take.clock
    take.frame ??= filmCamera(W, views, take)
  }
  views.direct?.(W, edit)
  return edit
}

// Reserve the same meshes, people and distant shadows on both sides
// of a chapter boundary inside a single continuous camera move.
export function filmPoses(edit, index) {
  const poses = []
  do {
    const shot = edit[index++]
    const intervals = Math.ceil(shot.seconds * 4)
    for (let i = poses.length ? 1 : 0; i <= intervals; i++) {
      const t = i / intervals,
        dt = t * shot.seconds
      poses.push({ ...shot.frame(t, dt), time: shot.simTime + dt })
    }
  } while (edit[index]?.continuous)
  return poses
}
