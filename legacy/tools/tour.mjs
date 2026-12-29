// Times are local simulation seconds. A dissolve starts on the incoming
// shot's first frame. The outgoing camera keeps moving through its tail.
import { IMPACT, puttDuration } from '../src/engine/ball.js'
import { chipTime, pitchTime, span } from '../src/engine/players/mocap.js'

const approach = 10.5 + 1.41
const legacyOffset = span('chip').seconds - 10.5
const runway = 10.8
const home = 13
export const tour = {
  descent: {
    seconds: 19.32,
    clock: 3.89,
    hour: 7.22,
    path: [
      [-714, 508, -537],
      [-102, 189, -203],
      [-42, 84, -13],
      [-79, 34, 62],
    ],
    scud: [31, -124, 0.096, 1.005],
    chapter: 'Northern Rivers',
  },
  drive: {
    actors: true,
    seconds: 2.4,
    // Put contact inside the shutter of frame 35 at 30 fps.
    clock: 2.08,
    hour: 7.22,
    eye: [-86.16, 2.63, 74.2],
    aim: [-88.62, 1.04, 79.12],
    fov: 32.7,
    slide: [0.48, -0.132, 0.18, 0.095],
    chapter: '1  /  From the clubhouse',
  },
  first: { seconds: 13.2, clock: 4.48, hour: 7.22, fly: [1, 0.105, 1] },
  creek: {
    seconds: 17.7,
    clock: 2,
    hour: 7.68,
    fly: [2, 0, 1],
    blend: 0.77,
    chapter: '2  /  Along the creek',
  },
  third: {
    seconds: 11.7,
    clock: 1.25,
    hour: 8.19,
    fly: [3, 0, 1],
    blend: 0.73,
    chapter: '3  /  Across the water',
  },
  ripple: {
    seconds: 4.27,
    clock: 12.95,
    hour: 8.19,
    place: 'creek',
    splash: 1.4,
    slide: [-0.56, 0.067, -0.71, 0.33, 0],
    blend: 0.53,
  },
  fourth: {
    seconds: 16.7,
    clock: 1.37,
    hour: 8.62,
    fly: [4, 0, 1],
    blend: 0.83,
    chapter: '4  /  The fairway',
  },
  grass: {
    seconds: 3.46,
    clock: 7,
    hour: 9.02,
    place: 'grass',
    slide: [-0.61, 0.076, -0.64, 1],
    blend: 0.55,
  },
  fifth: {
    seconds: 11.6,
    clock: 10.46,
    hour: 9.02,
    fly: [5, 0, 1],
    blend: 0.72,
    chapter: '5  /  Over the rise',
  },
  walk: {
    actors: true,
    seconds: 4.83,
    clock: 0.36,
    hour: 9.31,
    blend: 0.8,
    chapter: '6  /  The walking group',
  },
  sixth: { seconds: 17.4, clock: 5.19, hour: 9.31, fly: [6, 0, 1], blend: 0.61 },
  seventh: {
    seconds: 17.6,
    clock: 14,
    hour: 16.74,
    fly: [7, 0, 1],
    blend: 0.86,
    chapter: '7  /  Back through the valley',
  },
  eighth: {
    seconds: runway,
    clock: approach - runway,
    legacyOffset,
    hour: 17.12,
    fly: [8, 0, 1],
    blend: 0.73,
    chapter: '8  /  Pitching in',
  },
  chip: {
    actors: true,
    seconds: 6.95,
    clock: approach,
    impact: IMPACT,
    legacyOffset,
    hour: 17.12,
    place: 'chip',
    slide: [-0.42, 0.12, -0.67, 0.14],
  },
  return: {
    seconds: home,
    clock: 22 - home,
    hour: 17.39,
    fly: [9, 0, 1],
    blend: 0.78,
    chapter: '9  /  Home green',
  },
  cup: {
    actors: true,
    seconds: 4.2,
    clock: 0,
    hour: 17.39,
    place: 'putting',
    slide: [-0.475, -0.06, 0.37, 0.03, 0.22],
  },
  roll: { actors: true, seconds: 1.77, clock: 4.2, hour: 17.39 },
  salute: {
    actors: true,
    seconds: 3.13,
    clock: 5.97,
    hour: 17.39,
    eye: [-45.37, 1.38, 53.23],
    aim: [-40.23, 1.04, 54.92],
    fov: 30.7,
    slide: [0.27, 0.07, -0.94, 0.09, 0.2],
  },
  house: {
    seconds: 5.73,
    clock: 5.37,
    hour: 18.76,
    blend: 0.8,
    eye: [-47, 8.96, 52.6],
    aim: [-73, 1.69, 58.96],
    fov: 37.6,
    slide: [-2.32, -0.22, 4.32, 0.045],
    chapter: 'At the clubhouse',
  },
  last: {
    seconds: 11.33,
    clock: 11.1,
    hour: 18.76,
    place: 'aerial',
    slide: [18, 23, 28, 0.07, 0],
    blend: 1.03,
  },
}

// Other detail views remain available by name for custom edits.
export const inserts = {
  arrival: { seconds: 3.3, clock: 1.4, hour: 7.13, place: 'entrance', slide: [-0.72, -0.31, 1.2] },
  crossing: {
    seconds: 4.3,
    clock: 5,
    hour: 9.54,
    weather: 'clear',
    place: 'crossing',
    slide: [-1.35, 0.26, 0.47, 0, 0.32],
  },
  leaves: {
    seconds: 3.8,
    clock: 3.3,
    hour: 9.65,
    place: 'canopy',
    slide: [-0.095, 0.036, 0.089, 0.13, 0.46],
  },
  shower: {
    seconds: 4,
    clock: 27,
    hour: 12.56,
    weather: 'passing',
    place: 'creek',
    slide: [0.42, 0.038, -0.31, 0.44],
  },
  shelter: {
    seconds: 4.6,
    clock: 39,
    hour: 12.56,
    weather: 'passing',
    place: 'terrace',
    slide: [-0.094, -0.056, -0.79, 1],
  },
  proshop: {
    seconds: 4.1,
    clock: 58,
    hour: 12.56,
    weather: 'passing',
    place: 'shop',
    slide: [0.048, 0.034, -0.52, -0.68],
  },
}

export function timing(edit, fps) {
  let start = 0
  return edit.map(
    ({
      key,
      frames,
      clock,
      chapter,
      splash,
      hour,
      weather,
      field,
      card,
      simTime,
      continuous,
      legacy,
      blendIn,
      blendOut,
      turf,
    }) => {
      const take = {
        key,
        start,
        frames,
        clock,
        chapter,
        rate: fps,
        hour,
        weather,
        field,
        card,
        simTime,
        continuous,
        blendIn,
        blendOut,
      }
      if (turf) take.turf = turf
      if (splash != null) take.splash = splash
      const phase = legacy ? chipTime : pitchTime
      if (['drive', 'chip', 'cup'].includes(key))
        take.impact = IMPACT - (key === 'chip' ? phase(clock) : clock)
      if (key === 'roll') take.drop = IMPACT + puttDuration - clock
      start += frames
      return take
    },
  )
}

// Use the same exposure for recording and for locating the centre
// of a moving ball in the encoded picture.
export function exposure({ key, rate, samples = 6, continuous, impact, drop, turf }, i) {
  const time = i / rate
  // Integrate over a half-frame shutter. A moving club should follow
  // the hand smoothly even when the display cannot run at film speed.
  // The shaft and then the closest leaves can cross hundreds of
  // pixels in one exposure. Keep sampling through the handoff from
  // the passing player to the ball until we clear the trees.
  const when = time - (impact ?? drop)
  let steps = samples
  if (samples >= 3) {
    if (key === 'drive') steps *= when < -0.39 ? 2 : 4
    if (key === 'first' && continuous && time < 1.97) steps *= 3
    if (key === 'chip' && Math.abs(when) < 0.285) steps *= 3
    if (key === 'roll' && Math.abs(when) < 0.19) steps *= 4
    // The folded metal and roof panels pass through a grazing angle
    // as the lens rises. Resolve the narrow highlights across the move.
    if (key === 'house' || (key === 'last' && continuous && time < 2.66)) steps *= 2
  }
  // Tighten the shutter gradually as the lens passes within two
  // metres of the player. Retain a short moving edge on the shaft.
  const proximity = key === 'drive' ? Math.exp(-((when / 0.672) ** 2)) : 0
  // A short exposure on the macro lens preserves the turning dimples
  // and prevents the rim from splitting into bands during free fall.
  let shutter = key === 'roll' ? 0.207 : 0.5 - 0.235 * proximity
  // The ball travels over a metre during the first frame of the drive.
  // Keep the face readable at contact and open up again on the finish.
  if (key === 'drive') shutter -= 0.173 * Math.exp(-(((when - 0.026) / 0.067) ** 2))
  if (key === 'chip' && turf) {
    // At launch and landing the ball is moving fastest across the
    // picture. Open up again through the slower top of the arc.
    const landing = (time - turf[0]) / 0.38
    shutter -= 0.375 * Math.exp(-(((when - 0.03) / 0.37) ** 2)) + 0.303 * Math.exp(-(landing ** 2))
  }
  return { steps, shutter }
}
