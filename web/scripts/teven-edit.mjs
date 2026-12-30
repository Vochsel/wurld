// The Teven short. All times are in seconds, all poses in the surveyed
// Y-up metre grid. The lens travels through every cut, including the first
// and last exposures. Never ease the camera back to rest between holes.
import { ballFlight } from '../../legacy/src/engine/ball.js'

export const fps = 30
export const drive = 188 / 120
export const putt = 140 / 120
export const roll = 2.1

// In the interactive place the ninth ball stays at the lip for inspection.
// In the short it carries on over the edge. Project this putt by itself so
// that the two waiting balls are unaffected by the fall below the turf.
export function finishPutt(nodes) {
  const rim = roll - Math.sqrt(2 * .118 / 9.81)
  const phase = 'clamp(($T - 140 / 120) / ' + rim + ', 0, 1)'
  const fall = 'clamp($T - 140 / 120 - ' + rim + ', 0, 0.16)'
  const offset = nodes.ball_roll.params.translate.split(' * ')[0]
  // Retain a little speed at the lip. Let gravity take the ball down 118 mm.
  nodes.ball_roll.params.translate = offset + ' * (' + phase + ' * (1.73 - 0.73 * ' + phase + '))'
  nodes.reel_lie = { ...nodes.ball_green, inputs: { ...nodes.ball_green.inputs, points: 'ball_roll' } }
  nodes.ball_green.inputs.points = 'ball_wait'
  nodes.reel_drop = {
    type: 'transform', inputs: { in: 'reel_lie' },
    params: { translate: '=vec3(0, -min(0.118, 4.905 * pow(' + fall + ', 2)), 0)' },
  }
  nodes.ball_feet.inputs.in.push('reel_drop')
}
const blend = (a, b, u) => a + (b - a) * u
const mix = (a, b, u) => a.map((v, i) => blend(v, b[i], u))
const bend = (p, arc, u) => p.map((v, i) => v + (arc?.[i] || 0) * 4 * u * (1 - u))
function track(id, seconds, fov, p0, p1, t0, t1, options = {}) {
  return {
    id, frames: Math.round(seconds * fps), ...options,
    lens(u) {
      return {
        position: bend(mix(p0, p1, u), options.bow, u),
        target: bend(mix(t0, t1 || t0, u), options.pan, u),
        fov, fstop: options.fstop || 0, focus: options.focus || 0,
      }
    },
  }
}

// The same flight equation as wurld_fx::projectile. The camera keeps pace
// with the actual ball in the scene. Trail its tangent over the top of the arc.
function chase(u, flight) {
  const elapsed = 0.4 + 3.1 * u
  const { distance, start, bearing } = flight
  const angle = bearing * Math.PI / 180
  const dx = Math.sin(angle), dz = -Math.cos(angle)
  const { run, up, carry } = ballFlight(elapsed, distance)
  const y = blend(25.84, 12.8555, run / carry) + up + .0514
  const x = start[0] + dx * run, z = start[2] + dz * run
  const trail = 1.7 + u * 1.05
  const side = .57 - u * .91
  const drift = .11 - .29 * u
  return {
    position: [x - dx * trail + dz * side, y + .11 + u * 1.16, z - dz * trail - dx * side],
    target: [x + dz * drift, y - .13, z - dx * drift], fov: 43, fstop: 12, focus: Math.hypot(trail, side, .11 + u * 1.16),
  }
}

export const shots = [
  track('hills', 3.6, 34, [-176,119,56], [-96,96,24], [414,126,-199], [437,48,-259], { bow: [-2,2,-4] }),
  track('valley', 3.3, 44, [127,83,253], [87,53,192], [10,28,32], [-19,12,52], { bow: [3,0,-3] }),
  track('drive', 1.8, 36, [-93.8,27.4,77.77], [-92.73,27.17,76.23], [-89.3,26.77,78.6], [-89.5,26.68,78.88],
    { bow: [-.16,0,-.13], fstop: 6.3, focus: 4.36, start: drive + .4 - 1.8 }),
  { id: 'one', frames: 93, start: drive + .4, lens: chase },
  track('two', 2.5, 39, [-229,18,230], [-192,19,215], [2,10,126], [39,9,116], { bow: [0,1,-2] }),
  track('third', 3.1, 40, [-37,14,179], [3,11,179], [88,7,132], [82,7,139], { bow: [0,.44,2] }),
  track('creek', 3.4, 56, [73.52,5.71,148.3], [71.07,5.55,145.83], [66.2,5.84,140], [65,5.61,138.9], { bow: [.17,-.04,-.15], fstop: 8, focus: 7.6 }),
  track('bridge', 3.3, 45, [80.6,7.12,148.66], [73.62,9.31,151.45], [63.5,7.92,140.15], [59,8.4,141.5], { bow: [-.17,-.27,.41] }),
  track('four', 2.5, 37, [135,11.65,43], [115.4,15.6,17.8], [3,3.1,-124], [-5,1.2,-117]),
  track('wildflowers', 2.8, 47, [-31.21,8.71,-121.65], [-32.42,8.765,-120.76], [-47,8.54,-151], [-46,8.34,-151], { bow: [0,-.047,0] }),
  track('five', 2.7, 40, [-24.1,10.8,-121.7], [-44.1,14.1,-144], [-113,10,-216], [-115,6,-223], { bow: [-1,-.64,1] }),
  track('six', 2.6, 41, [-89,24.5,-241], [-49,20.32,-219], [75,4.71,-131], [89,6,-133], { bow: [.71,.6,-1.6] }),
  track('seven', 2.7, 43, [52,8.65,-119.4], [69.1,9.75,-99.9], [228,7.73,81], [220,6.8,89], { bow: [-1,0,1] }),
  track('eight', 2.6, 41, [234.4,9.96,109.5], [202,8.48,106.2], [145,6.22,101], [132,6.7,103], { bow: [0,.2,-.42] }),
  track('bags', 2.7, 39, [84.8,7.22,154.8], [81.4,7.75,151.6], [50,8.36,151.1], [52,8.24,145.2], { bow: [-.1,-.15,0] }),
  track('nine', 3.3, 38, [93.5,11.62,96], [46,15.94,83], [-60,26.66,58], [-51,21.43,59], { bow: [-.5,-1.35,2.2] }),
  track('putt', 1.7, 31, [-32.7,17.25,56.09], [-33.85,16.93,56.55], [-40.1,17.15,55.02], [-40.16,17.04,54.52], { fstop: 8, focus: 7, start: .16 }),
  track('pin', 2.4, 28, [-37.66,16.49,52.86], [-38.56,16.61,52.14], [-39.57,16.34,54.03], [-39.59,16.35,53.42], { fstop: 4.5, focus: 1.89, start: 1.86 }),
  track('terrace', 2.9, 52, [-71.16,23.74,59.83], [-72.36,23.64,61.27], [-75.28,23.4,63.8], [-71.97,23.39,65.95], { bow: [.11,0,.27] }),
  track('home', 4.3, 37, [-39.4,17,135], [-80.6,37.6,147], [52,6.36,139], [57,9.4,142], { bow: [-1,-1.25,-1.7] }),
]
let offset = 0
for (const shot of shots) {
  shot.offset = offset
  offset += shot.frames
}
export const totalFrames = offset

// Use a sports shutter for the club and add exposures around contact.
// A 180-degree shutter with only two exposures shows several club heads.
export function shutter(shot, frame, minimum) {
  if (shot.id === 'drive') {
    const distance = Math.abs((drive - shot.start) * fps - frame)
    const count = distance < 3 ? 11 : distance < 7 ? 7 : 3
    return { count: Math.max(minimum, count), width: .125 }
  }
  return { count: Math.max(minimum, shot.id === 'one' ? 3 : 2), width: .5 }
}

export function sample(shot, frame, flight) {
  const t = frame / fps
  const sceneTime = (shot.offset + frame) / fps
  const camera = { name: shot.id, up: [0, 1, 0], near: .1, far: 20000, ...shot.lens(frame / shot.frames, flight) }
  return { camera, time: 3 + sceneTime, actor: shot.start === undefined ? sceneTime + 6 : shot.start + t }
}

// The social cut opens on the swing. [take, first frame, count] keeps
// the motion at its original speed. Merge adjacent intervals through a
// stroke so there is no crossfade over the hit or roll.
export function shortCut() {
  const intervals = [
    ['drive', 6, 48], ['one', 0, 78], ['two', 9, 34],
    ['third', 21, 38], ['creek', 12, 81], ['bridge', 12, 67],
    ['four', 26, 30], ['wildflowers', 19, 54], ['five', 18, 32],
    ['six', 23, 37], ['seven', 0, 32], ['eight', 29, 38],
    ['bags', 6, 46], ['nine', 26, 47], ['putt', 0, 51],
    ['pin', 0, 54], ['terrace', 30, 45], ['home', 41, 88],
  ]
  const result = []
  for (const [id, first, count] of intervals) {
    const shot = shots.find(s => s.id === id)
    if (!shot || first < 0 || first + count > shot.frames) throw Error('Invalid cut at ' + id)
    const start = shot.offset + first
    const prev = result.at(-1)
    if (prev && prev.end === start) prev.end += count
    else result.push({ start, end: start + count })
  }
  return result
}
