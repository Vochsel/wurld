// Stage a single move past each featured player. The chapter and sound
// boundaries stay editable even where the camera never cuts.
import { CubicBezierCurve3 } from 'three'
import { ballFlight, IMPACT, shotDistance, trajectory } from '../../src/engine/ball.js'
import { stabilise } from '../../src/engine/film.js'
import { above, point } from '../../src/engine/track.js'
import { clamp, lerp, soft } from '../../src/engine/shared.js'

// Distance from the eighth pin to the featured player's ball, in metres.
export const pitchDistance = 24

const lens = (p) => p.aim.clone().sub(p.eye)
const sample = (take, t) => take.frame(t, take.seconds * t)

// Match both position and velocity. Derivatives are in metres per second,
// so the same handles work at every frame rate and for a retimed flight.
function connect(a, t0, b, t1, arrivalRate = 1) {
  const p = sample(a, t0).eye
  const q = sample(b, t1).eye
  const duration = a.seconds * (1 - t0) + b.seconds * t1
  const step = 0.01
  const dp = p.clone().sub(sample(a, t0 - step / a.seconds).eye)
  const dq = sample(b, t1 + step / b.seconds).eye.sub(q)
  const scale = duration / (3 * step)
  return new CubicBezierCurve3(
    p,
    p.clone().addScaledVector(dp, scale),
    q.clone().addScaledVector(dq, -scale / arrivalRate),
    q,
  )
}

function look(eye, a, b, k) {
  const forward = lens(a),
    target = lens(b)
  const focus = 1 / lerp(1 / forward.length(), 1 / target.length(), k)
  const aim = forward.normalize().lerp(target.normalize(), k).setLength(focus).add(eye)
  return { eye, aim, fov: lerp(a.fov, b.fov, k) }
}

function arrive(air, portrait, fraction, lift, ease = 0) {
  const path = connect(air, fraction, portrait, 0, 1 - ease)
  const rail = air.frame
  air.frame = (t, dt) => {
    const view = rail(t, dt)
    if (t <= fraction) return view
    const s = (t - fraction) / (1 - fraction)
    const u = s + ease * s * s * (1 - s)
    const eye = path.getPoint(u)
    eye.y += lift * Math.sin(Math.PI * u) ** 2
    const closing = sample(portrait, ((t - 1) * air.seconds) / portrait.seconds)
    const rack = { ...closing, eye }
    const p = look(eye, view, rack, soft(0.05, 0.91, u))
    p.fov = lerp(view.fov, closing.fov, soft(0.33, 0.99, u))
    return p
  }
}

// Integral of a smoothstep from zero to full speed.
function ramp(t, duration) {
  const u = clamp(t / duration)
  return duration * u * u * u * (1 - 0.5 * u) + Math.max(0, t - duration)
}

// Start at the club's real-time clock. Ease into a slower tracking shot
// once the ball has separated from the face. The camera stays on its
// own rail through the burst of speed off the tee.
function cruise(t) {
  return 0.32 * t + 0.221 * ramp(t, 3.105)
}

export function driveTime(t) {
  return t < 0 ? t : cruise(t) + 0.68 * (t - ramp(t, 0.122))
}

// Register both turf contacts on the same clock as the ball.
function contacts(hole, chip, elapsed = (t) => t) {
  const { duration, interval } = ballFlight(0, shotDistance(hole, chip), !!chip)
  return [duration, duration + interval].map((time) => {
    let a = 0,
      b = 20
    for (let i = 0; i < 25; i++) {
      const m = (a + b) * 0.5
      if (elapsed(m) < time) a = m
      else b = m
    }
    return (a + b) * 0.5
  })
}

function followDrive(W, drive, flight) {
  const hole = W.plan.holes[0]
  const [tx, tz] = hole.tee
  const [dx, dz] = hole.dir
  const [bx, bz] = hole.markers ?? [tx + 1.2 * dx, tz + 1.2 * dz]
  const course = { ...hole, long: hole.long ?? Math.hypot(hole.pin[0] - tx, hole.pin[1] - tz) }
  const position = (time) => trajectory(time, course, 0, false, bx, bz, dx, dz, W.floor)
  const ball = (t) => position(driveTime(t))
  const strike = IMPACT - drive.clock
  const split = drive.seconds - strike
  flight.turf = contacts(course, 0, driveTime).map((t) => t - split)
  const start = -strike - 2.4
  const end = split + flight.seconds + 0.95
  const count = Math.ceil((end - start) * 60)
  const tee = ball(0)
  // Follow the measured trajectory from a few metres back. The initial
  // lag turns forward momentum past the tee into a tracking move. Keep
  // hopping and turf undulations out of the camera's own suspension.
  const raw = (t) => {
    const b = position(lerp(cruise(t), driveTime(t), soft(0.34, 1.9, t)))
    const air = soft(0.1, 4.8, t),
      approach = soft(6.7, 10.51, t),
      roll = soft(10.2, 15.74, t)
    const past = Math.max(0, t)
    const gap = 4.66 + 2.79 * (1 - Math.exp(-3.36 * past)) + 0.45 * air - 2.16 * approach - 1.41 * roll
    const travel = b.run - gap + 4.5 * Math.min(0, t)
    const lateral = -0.51 - 0.731 * soft(-0.74, 1.91, t) + 3.03 * air - 3.89 * approach + 0.83 * roll
    // Clear the terrace rail before lowering the lens to the swing.
    const high =
      t < 0
        ? tee.y - 0.51 * t + 0.36 * (1 - soft(-0.48, 0, t))
        : b.y - 0.366 * (1 - Math.exp(-8.4 * past)) * (1 - soft(0.12, 1.1, t))
    const y = high + 0.76 - 0.4 * soft(0.17, 0.97, t) + 3.86 * air - 0.96 * approach - 1.88 * roll
    const eye = point(bx + dx * travel + dz * lateral, y, bz + dz * travel - dx * lateral)
    const player = 1 - soft(-0.39, 0.62, t)
    const pin = soft(9.72, 14.4, t)
    const run = b.run + 0.67 * pin - 0.1 * player
    // Leave some headroom over the flag. Let the ball rise in the
    // composition on launch and fall back through it on the approach.
    const side =
      0.46 * player + 0.516 * soft(0.42, 3.16, t) - 0.957 * soft(3.8, 7.49, t) + 0.441 * soft(7.4, 10.51, t)
    const arc = -0.69 * soft(0.16, 2.86, t) + 1.12 * soft(4.6, 8.13, t) - 0.41 * soft(8.13, 10.22, t)
    const aim = point(
      bx + dx * run + dz * side,
      b.y + 0.828 * player + arc + 0.91 * pin,
      bz + dz * run - dx * side,
    )
    // Close in for the fastest part of the flight. Move both ends of
    // the lens axis together so the horizon stays steady and the ball
    // remains the same physical size in the world and in its shadow.
    const close = 0.406 * soft(0.2, 3.07, t) - 0.183 * soft(7.12, 9.5, t) - 0.223 * soft(10.3, 14.6, t)
    eye.lerp(b, close)
    aim.lerp(b, close)
    return { eye, aim }
  }
  const frames = Array.from({ length: count + 1 }, (_, i) => raw(lerp(start, end, i / count)))
  const track = stabilise(
    frames.map((v) => v.eye),
    29,
  )
  const direction = stabilise(
    frames.map((v) => lens(v).normalize()),
    38,
  )
  const wide = stabilise(
    frames.map((v) => v.eye),
    56,
  )
  const moving = stabilise(
    frames.map((v) => lens(v).normalize()),
    62,
  )
  const chase = (t) => {
    const u = clamp((t - start) / (end - start)),
      landing = soft(7, 9.32, t) * (1 - soft(10.3, 12.61, t))
    const eye = track.getPoint(u).lerp(wide.getPoint(u), landing)
    const angle = direction.getPoint(u).lerp(moving.getPoint(u), landing)
    const b = ball(t)
    const focus = eye.distanceTo(point(b.x, b.y, b.z))
    const aim = angle.setLength(focus).add(eye)
    const fov = 36.9 + 5.1 * soft(0.7, 3.9, t) - 5.4 * soft(9.53, 14.51, t)
    return { eye, aim, fov, focus, ball: b }
  }
  drive.frame = (t) => chase(t * drive.seconds - strike)
  flight.frame = (t) => chase(t * flight.seconds + split)
  flight.labelDelay = 0.75
}

// Give the live tour a short running start. The same filtered path and
// action clock work at display rate and at any scrub position. Build the
// splines only when the visitor actually starts the replay.
export function driveReplay(W) {
  const drive = { clock: 1.7, seconds: 2.8 }
  const flight = { seconds: 13.2 }
  const duration = drive.seconds + flight.seconds
  return {
    duration,
    label: 'Follow ball',
    action: { take: 'drive', clock: drive.clock, flight: driveTime },
    frame(u) {
      if (!drive.frame) followDrive(W, drive, flight)
      const seconds = clamp(u) * duration
      return seconds < drive.seconds
        ? drive.frame(seconds / drive.seconds)
        : flight.frame((seconds - drive.seconds) / flight.seconds)
    },
  }
}

// The measured low flight starts over 50 metres into the opening from
// the club's aerial. Begin behind the tees, looking across seven and eight,
// then bank gently onto the approach side of the player and their bag.
function eighth(take, chip) {
  const path = new CubicBezierCurve3(
    point(265.2, 18.53, 138.14),
    point(249, 16, 121),
    point(246, 14, 105),
    point(211, 11, 104),
  )
  const start = point(175, 3.45, 98.8),
    aim = point(160, 6, 100)
  take.frame = (t) => {
    const eye = path.getPoint(t * (1.985 - 0.985 * t))
    return { eye, aim: start.clone().lerp(aim, soft(0, 0.9, t)), fov: 42.5 }
  }
  arrive(take, chip, 0.41, 1.15, 0.31)
}

function followPitch(W, chip, hit) {
  const hole = W.plan.holes[7]
  const [x, z] = hole.pin
  const distance = W.crowd.pitchDistance?.(8)
  if (distance) chip.turf = contacts(hole, distance).map((t) => t + hit)
  const flag = above(W, x, 0.72, z)
  const start = (hit + 0.11) / chip.seconds
  const lensEnd = above(W, x + 6.7, 2.27, z - 2)
  const closing = {
    seconds: 1,
    frame: (t) => ({ eye: lensEnd.clone().add(point(-0.69 * t, -0.13 * t, 0.33 * t)) }),
  }
  const path = connect(chip, start, closing, 0)
  const before = chip.frame
  const travel = (t, dt) => {
    const shot = before(t, dt)
    const v = clamp((t - start) / (1 - start))
    const u = v + 2.05 * (v * (1 - v)) ** 2
    const eye = t < start ? shot.eye : path.getPoint(u)
    eye.y += 1.42 * Math.sin(Math.PI * u) ** 2
    const p = look(eye, shot, { eye, aim: flag, fov: 38 }, soft(0, 0.71, u))
    const flight = dt - hit
    p.aim.y += lens(p).length() * 0.118 * soft(-0.5, 0.72, flight) * (1 - soft(0.86, 2.55, flight))
    return p
  }
  chip.frame = travel
  if (!distance) return

  // Pull in on the pitch as the player clears the frame. Smooth just
  // the pointing direction so the camera doesn't kick at either bounce.
  const [dx, dz] = hole.dir
  const ball = (t) =>
    trajectory(t, hole, distance, false, x - distance * dx, z - distance * dz, dx, dz, W.floor)
  const tracking = (t) => soft(-0.02, 1.2, t) * (1 - soft(2.38, 4.85, t))
  const count = Math.ceil(chip.seconds * 60)
  const samples = Array.from({ length: count + 1 }, (_, i) => {
    const t = i / count
    const elapsed = t * chip.seconds - hit
    const b = ball(elapsed)
    const view = travel(t, t * chip.seconds)
    const target = point(b.x, b.y, b.z).sub(view.eye).normalize()
    return lens(view)
      .normalize()
      .lerp(target, 0.78 * tracking(elapsed))
      .normalize()
  })
  const track = stabilise(samples, 38)
  chip.frame = (t, dt) => {
    const p = travel(t, dt)
    // The incoming aerial samples the portrait at negative times to
    // match the player's approach. Only the forward take tracks a ball.
    if (t < 0) return p
    const elapsed = dt - hit
    const b = ball(elapsed)
    const weight = tracking(elapsed)
    const zoom = soft(0.09, 1.68, elapsed) * (1 - soft(2.42, 4.97, elapsed))
    const focus = lerp(lens(p).length(), p.eye.distanceTo(point(b.x, b.y, b.z)), weight)
    const aim = lens(p)
      .normalize()
      .lerp(track.getPoint(clamp(t)), soft(-0.94, -0.23, elapsed))
      .setLength(focus)
      .add(p.eye)
    return { eye: p.eye, aim, focus, fov: lerp(p.fov, 20.8, zoom), ball: b }
  }
}

function join(a, b) {
  b.continuous = true
  b.simTime = a.simTime + a.seconds
}

// Hold the terrace in frame as we move along the glass. Build speed
// as we climb over nine, then open on the valley in the fading light.
function depart(house, last) {
  const a = house.frame(0, 0)
  const b = last.frame(0.52, last.seconds * 0.52)
  const eye = new CubicBezierCurve3(a.eye, point(4, 56, 76), point(61, 79, 155), b.eye)
  const aim = new CubicBezierCurve3(a.aim, point(-66, 20, 60), point(-14, 7, 27), b.aim)
  const slide = point(-0.18, -0.08, 1.44)
  // Integrate smooth changes of speed so the acceleration is continuous
  // at both ends of the climb. Keep a little drift in the final fade.
  const ramp = (t, a, b) => {
    const u = clamp((t - a) / (b - a))
    return (b - a) * u ** 3 * (1 - 0.5 * u) + Math.max(0, t - b)
  }
  const travel = (t) => ramp(t, 0.071, 0.614) - 0.879 * ramp(t, 0.59, 0.982)
  const move = (seconds) => {
    const t = seconds / (house.seconds + last.seconds)
    const u = travel(t) / travel(1)
    return {
      eye: eye.getPoint(u).addScaledVector(slide, seconds * (1 - u) ** 1.7),
      aim: aim.getPoint(u),
      fov: lerp(a.fov, b.fov, soft(0.21, 0.88, t)),
    }
  }
  house.frame = (t) => move(t * house.seconds)
  last.frame = (t) => move(house.seconds + t * last.seconds)
}

// Leave the fourth tee along the surveyed line, bringing the middle
// of the move over the actual short grass instead of the planted strip.
function centreFourth(take) {
  const rail = take.frame
  const offset = (z) => {
    const u = clamp((z + 111) / 173)
    return -19.3 * Math.sin(Math.PI * u) ** 1.25
  }
  take.frame = (t, dt) => {
    const view = rail(t, dt)
    view.eye.x += offset(view.eye.z)
    view.aim.x += offset(view.aim.z)
    return view
  }
}

export function direct(W, edit) {
  for (const [i, take] of edit.entries()) {
    if (take.key === 'fourth') centreFourth(take)
    const next = edit[i + 1]
    if (take.key === 'house' && next?.key === 'last' && !next.blendIn) {
      depart(take, next)
      join(take, next)
    }
  }
  if (!W.crowd || W.settings.legacy) return
  // The descending shot matches the moving drive's incoming tangent.
  // Fit the launch before constructing that approach.
  for (const [i, drive] of edit.entries()) {
    const flight = edit[i + 1]
    if (
      drive.key !== 'drive' ||
      flight?.key !== 'first' ||
      drive.hour !== flight.hour ||
      drive.weather !== flight.weather
    )
      continue
    followDrive(W, drive, flight)
    drive.action = { take: 'drive', zero: drive.simTime - drive.clock, flight: driveTime }
  }
  for (const [i, take] of edit.entries()) {
    const next = edit[i + 1]
    if (!next || take.hour !== next.hour || take.weather !== next.weather) continue
    if (take.key === 'descent' && next.key === 'drive') {
      take.simTime = 21 + next.clock - take.seconds
      arrive(take, next, 0.52, 0.65, next.action?.flight ? 0.07 : 0.55)
      join(take, next)
      take.action = { take: 'drive', zero: next.simTime - next.clock, flight: next.action?.flight }
    }
    if (take.key === 'drive' && next.key === 'first') {
      join(take, next)
    }
    if (take.key === 'eighth' && next.key === 'chip') {
      eighth(take, next)
      join(take, next)
      take.action = { take: 'pitch', zero: next.simTime - (next.clock % 10.5) }
      followPitch(W, next, next.impact - (next.clock % 10.5))
    }
    if (take.key === 'return' && next.key === 'cup') {
      take.simTime = 22 - take.seconds
      arrive(take, next, 0.557, 0.64)
      join(take, next)
      take.action = { take: 'putt', zero: next.simTime }
    }
  }
}
