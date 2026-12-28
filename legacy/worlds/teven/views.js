import { shot, rail, above, point } from '../../src/engine/track.js'
import { HOUSE, site } from './terrace.js'
import measured from './flights.json' with { type: 'json' }

import { direct, driveReplay } from './film.js'
import { black, white } from './card.js'

// The lowest conductor crosses both ninth-hole approaches near x=52.
// Dip gently under the crossing before the climb to the green. Preserve
// the original survey and use the same adjusted flight for both tees.
const tracks = {
  ...measured,
  9: measured[9].map(([x, y, z]) => [x, y - 0.41 * Math.exp(-(((x - 52) / 14) ** 2)), z]),
}
export function views(W) {
  // The floor and sight lines are fixed to the structure. A camera based on
  // the terrain underneath the suspended deck would drop below the railing.
  const inside = (u, v, heading, pitch, fov) => {
    const [x, z] = site(u, v)
    const eye = point(x, HOUSE.y + 1.59, z)
    const a = (heading * Math.PI) / 180
    const aim = point(Math.cos(a), Math.tan((pitch * Math.PI) / 180), Math.sin(a))
      .multiplyScalar(6)
      .add(eye)
    return { eye, aim, fov }
  }
  // Step slightly left and back from the portrait photo positions.
  // Keep the player, club arc and nearer tee disc within a phone crop.
  const nearTee = (x, z, angle, pitch, fov) => {
    const eye = above(W, x, 1.59, z)
    const az = (angle * Math.PI) / 180,
      vertical = Math.tan((pitch * Math.PI) / 180)
    const aim = eye.clone().addScaledVector(point(Math.cos(az), vertical, Math.sin(az)), 6.95)
    return { eye, aim, fov }
  }
  const two = nearTee(-126.75, 177.4, -27.9, 5.18, 53.8)
  const nine = nearTee(72.58, 101.24, 199.7, 3.34, 52)
  const [pinX, pinZ] = W.plan.holes[8].pin
  const course = [
    { key: 'overview', name: 'Course overview', pose: shot(W, -57, 14, 141, 52, 0.5, 138, 35) },
    { key: 'crossing', name: 'Stone bridge', pose: shot(W, 76.22, 1.51, 150.23, 61, 2.39, 140.87, 46) },
    { key: 'creek', name: 'Water level', pose: shot(W, 72.15, 1.05, 147.22, 65, 0.85, 139, 57) },
    { key: 'grass', name: 'In the rough', pose: shot(W, -28, 0.19, -122, -30, 0.23, -124, 48) },
    { key: 'canopy', name: 'Poinciana', pose: shot(W, 42.981, 6.554, 135.71, 44.013, 6.438, 136.275, 36) },
    { key: 'club', name: 'Clubhouse', pose: shot(W, -41, 8, 76, -72, 2, 60, 40) },
    { key: 'shop', name: 'Pro shop', pose: inside(7.08, 6.06, 15.64, -5.83, 56.3) },
    { key: 'bar', name: 'Clubhouse bar', pose: inside(0.55, 6.9, 145.2, -2.7, 54) },
    { key: 'terrace', name: 'From the terrace', pose: inside(-9.31, 8.79, 8.35, -3.05, 46.75) },
    { key: 'white-two', name: 'Second tee', pose: two },
    { key: 'white-nine', name: 'Ninth tee', pose: nine },
    { key: 'entrance', name: 'Entrance', pose: shot(W, 48.85, 3.1, 9.3, 32.05, 0.6, 28.76, 43) },
    { key: 'aerial', name: 'From above', pose: shot(W, 111, 65, 233, 6, 0, 12, 49) },
  ]
  if (W.settings.people)
    course.push(
      { key: 'tee', name: 'Tee shot', pose: shot(W, -93.3, 1.42, 77.3, -88.2, 0.99, 78.66, 36) },
      { key: 'chip', name: 'Pitch to the eighth', pose: shot(W, 175.83, 1.4, 99.02, 169.89, 0.91, 101, 37) },
      {
        key: 'putting',
        name: 'On the green',
        pose: shot(W, pinX + 7.05, 1.33, pinZ + 3.21, pinX - 1.95, 0.94, pinZ - 0.79, 34),
      },
    )
  if (W.crowd?.walkAt) {
    // Keep a fixed bearing across the fourth fairway. At either end the
    // group can turn and walk back without spinning the camera around it.
    const [dx, dz] = W.plan.holes[3].dir
    const follow = (time) => {
      const group = W.crowd.walkAt(time, 4)
      let x = 0,
        z = 0
      for (const player of group) {
        x += 0.75 * player.x + 0.25 * player.bx
        z += 0.75 * player.z + 0.25 * player.bz
      }
      x /= group.length
      z /= group.length
      const distance = Math.min(15.8, 8.1 * Math.max(1, 1.39 / W.cam.aspect))
      const along = Math.cos(Math.PI / 6) * distance
      const side = -0.5 * distance
      return shot(W, x + dx * along - dz * side, 1.53, z + dz * along + dx * side, x, 0.96, z, 32)
    }
    course.push({
      key: 'walk',
      name: 'Walking the fourth',
      follow,
      get pose() {
        return follow(W.time)
      },
    })
  }
  const holes = W.plan.holes.slice(0, 9)
  const back = holes.map((h) => {
    const {
      n,
      tee: [tx, tz],
      pin: [px, pz],
      dir: [dx, dz],
    } = h
    const track = tracks[n]
    const aim = above(W, px, 1.1, pz)
    let pose = shot(W, tx - 7 * dx + 3 * dz, 6.3, tz - 7 * dz - 3 * dx, px, 1.5, pz, 42)
    if (n === 1) pose = shot(W, -80, 10, 59, -165, 1, 154, 44)
    if (n === 2) pose = shot(W, -226, 5.6, 229, 17, 2, 122, 40)
    if (n === 5) pose = shot(W, -19, 6, -122, -109, 2, -223, 40)
    if (n === 6) pose = shot(W, -87, 16, -241, 75, 0, -131, 44)
    if (n === 9) pose = shot(W, 95, 5.8, 96, -60, 6, 58, 42)
    const route = rail(W, track, aim, { clearance: n === 8 ? 5.6 : 4.65 })
    return { key: String(n), name: 'Hole ' + n, pose, hole: h, metres: black[n - 1], route }
  })
  const forward = holes.map((h) => {
    const {
      n,
      pin: [px, pz],
      white: {
        tee: [x, z],
        dir: [dx, dz],
      },
    } = h
    const pose =
      n === 2
        ? two
        : n === 9
          ? nine
          : shot(W, x - 6.85 * dx, n === 4 ? 2.71 : 2.19, z - 6.85 * dz, px, 0.3, pz, 47)
    // Meet the recorded drone line beyond the teeing area. Keep the
    // original black-tee track intact, including its turns and approach.
    const path = tracks[n]
    const start = path.findIndex(([a, , b]) => (a - x) * dx + (b - z) * dz > 14)
    // Fly below the span immediately in front of the ninth tee.
    const lift = n === 9 ? 4.88 : 6.1
    const track = [
      [x - 1, W.floor(x, z) + lift, z],
      ...path.slice(Math.max(1, Math.min(path.length - 2, start))),
    ]
    const route = rail(W, track, above(W, px, 1.1, pz), { clearance: n === 8 ? 5.6 : 4.65 })
    return {
      key: String(n),
      name: 'Hole ' + n,
      pose,
      hole: { ...h, ...h.white },
      metres: white[n - 1],
      route,
    }
  })
  if (W.settings.people && W.crowd && !W.settings.legacy && !W.settings.film) {
    // Keep the measured rail for survey exports and the separate white
    // tee. The featured actor is standing at the black markers.
    const replay = driveReplay(W)
    back[0].replay = replay
    course.find((p) => p.key === 'tee').replay = replay
  }
  const tees = { black: { name: 'Black', stops: back }, white: { name: 'White', stops: forward } }
  const active = W.settings.tees === 'white' ? 'white' : 'black'
  return { places: course, stops: tees[active].stops, tees, active, direct }
}
