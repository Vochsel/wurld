import { puttDuration, radius, shotDistance, teeHeight } from '../../legacy/src/engine/ball.js'

const round = x => +x.toFixed(5)
const compass = radians => round((radians * 180 / Math.PI + 360) % 360)

// Only the first drive and ninth putt play through impact. Share settled
// poses elsewhere, alternating address and follow-through between groups.
function pose({ group, hole, i, left }) {
  if (group === 'stand') return ['patron_a', 'patron_b', 'stand_a', 'stand_b', 'stand_c'][i]
  if (i) {
    if (group === 'putt' && hole === 9) return i === 1 ? 'ninth_hip' : 'ninth_rest'
    if (left) return 'stand_c'
    return i === 2 || (group === 'putt' && hole === 7) ? 'stand_a' : 'stand_b'
  }
  if (group === 'putt') return hole === 9 ? 'putter' : hole === 5 ? 'green_finish' : 'green_address'
  if (group === 'chip') return 'tee_finish'
  if (group === 'swing') return hole === 1 ? 'driver' : hole >= 7 ? 'tee_address' : 'tee_finish'
}

// Parked players use the stock CMU putter at address. The two fitted
// swings have a measured ClubHead origin at the centre of the ball.
function contact({ x, z, dx, dz, size, group }, fitted) {
  const reach = (fitted ? (group === 'putt' ? .64 : .906) : .6319) * size
  const along = fitted ? 0 : (-.1094 + .042 / 2) * size + radius
  return [round(x + dx * along - dz * reach), round(z + dz * along + dx * reach)]
}

export function actorParams(nodes, sites) {
  const variants = nodes.people.inputs.geometry
  function variant(name) {
    const i = variants.indexOf(name)
    if (i < 0) throw new Error('Missing Teven player pose ' + name)
    return i
  }
  const course = [], deck = [], waiting = []
  let drive, putt
  for (const p of sites) {
    const name = pose(p)
    if (name === 'driver') drive = p
    if (name === 'putter') putt = p
    if (name === 'green_address') waiting.push(contact(p, false).join(' '))
    const tail = [round(p.z), compass(Math.PI - p.yaw), round(p.size), variant(name)]
    if (p.group === 'stand') deck.push([round(p.x), round(p.y), ...tail].join(' '))
    else course.push([round(p.x), ...tail])
  }
  if (!drive || !putt) throw new Error('Missing first tee or ninth green player')

  // The actor stream updates one contiguous range of vertices. Put the
  // moving players first so the six fixed poses can stay on the GPU.
  course.sort((a, b) => a[4] - b[4])

  const [x, z] = contact(drive, true)
  const [u, v] = contact(putt, true)
  // Stop just shy of the flagstick. The adjusted impact point changes
  // the length of the putt slightly, so aim at the surveyed pin again.
  const [px, pz] = putt.line.pin
  const stop = 1 - 0.04 / Math.hypot(px - u, pz - v)
  const roll = [round((px - u) * stop), 0, round((pz - v) * stop)].join(', ')
  return {
    people_at: { points: course.map(row => row.join(' ')).join(', ') },
    people_deck: { points: deck.join(', ') },
    people_paths: { points: ['walk_a', 'walk_b'].map(name => '0 0 180 1 ' + variant(name)).join(', ') },
    ball_wait: { points: waiting.join(', ') },
    peg_at: { points: [x, z].join(' ') },
    ball_drive: { start: [x, 0, z], bearing: compass(Math.atan2(drive.dx, -drive.dz)), distance: round(shotDistance(drive.line)) },
    ball_tee: { code: `@pscale = 1; @P.y += 0.03 + ${teeHeight} * (1 - smoothstep(0.1, 3, length(@P - vec3(${x}, @P.y, ${z}))));` },
    ball_at: { points: [u, v].join(' ') },
    ball_roll: { translate: `=vec3(${roll}) * (1 - pow(1 - clamp(($T - 140 / 120) / ${puttDuration}, 0, 1), 2))` },
  }
}
