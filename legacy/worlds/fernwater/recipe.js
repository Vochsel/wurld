// A small example built without a height map, textures, models or a network API.
// Latitude and longitude establish a sun path for this fictional valley.
import { fbm, dice, soft } from '../../src/engine/shared.js'
import { proceduralSurvey } from '../../src/engine/survey.js'
import { banks } from '../../src/engine/plants/banks.js'
import { shot, rail, above } from '../../src/engine/track.js'
import site from './site.json' with { type: 'json' }

export function survey({ seed = site.seed }) {
  const rng = dice(seed)
  const a = rng() * 625,
    b = rng() * 947,
    phase = rng() * 6.28
  const stream = (z) => 26 * Math.sin(z * 0.022 + phase) + 52 * Math.sin(z * 0.008) - 26 * Math.sin(phase)
  function elevation(x, z) {
    const d = Math.abs(x - stream(z)),
      slope = soft(10, 430, d)
    const hills = fbm(a + x * 0.002, b + z * 0.002, 5)
    const bank = 1.2 + fbm(x * 0.032 + a, z * 0.032 + b, 3) * 3.6
    return (
      18 +
      z * 0.007 +
      bank * soft(7, 57, d) +
      slope * (12 + 137 * hills * hills) +
      soft(320, 1750, d) * fbm(x * 0.0011 + b, z * 0.0011 + a, 4) * 88
    )
  }
  function canopy(x, z) {
    const d = Math.abs(x - stream(z))
    const stand = fbm(a + x * 0.007, b + z * 0.007, 3)
    const patch = fbm(x * 0.031 + b, z * 0.031 + a, 2)
    const clear = soft(12, 33, d + 0.18 * patch)
    const trees = soft(0.29, 0.56, stand + 0.16 * (patch - 0.5))
    return clear * trees * (6 + 19 * patch)
  }
  const l = Array.from({ length: 281 }, (_, i) => {
    const z = -1372 + i * 9.8
    return [stream(z), z]
  })
  return proceduralSurvey({
    ...site,
    seed,
    lat: -28.8,
    lng: 153.48,
    elevation,
    canopy,
    spacing: 7.5,
    features: [{ t: { waterway: 'river' }, l }],
  })
}

export function plan(geo) {
  const l = geo.is('waterway', 'river')[0].l
  return {
    start: { hour: 7.75, offset: 11, zone: 'Australia/Sydney' },
    creeks: [{ l, w: 7.8, main: true, sink: 0.47 }],
    kinds(x, z, h, r) {
      return h > 18 && r < 0.43
        ? 'gum'
        : r < 0.14
          ? 'bangalow'
          : r < 0.42
            ? 'rain'
            : r < 0.87
              ? 'camphor'
              : 'fig'
    },
  }
}

export function dress(W) {
  const stones = banks(W.ground, { seed: W.settings.seed, reach: 480 })
  W.scene.add(stones)
  W.tick.push(() => stones.userData.update(W.cam))
}

export function views(W) {
  const stream = W.ground.creeks[0].l.filter(([, z]) => Math.abs(z) < 200)
  const at = (z) => stream.reduce((a, b) => (Math.abs(b[1] - z) < Math.abs(a[1] - z) ? b : a))
  const pose = (a, b, h, fov = 44) => {
    const [x, z] = at(a),
      [X, Z] = at(b)
    return shot(W, x, h, z, X, 2, Z, fov)
  }
  const route = rail(
    W,
    stream
      .filter(([, z], i) => z < 143 && z > -141 && i % 4 === 0)
      .reverse()
      .map(([x, z], i) => above(W, x, 11 + Math.sin(i * 0.31) * 4, z).toArray()),
    above(W, at(-193)[0], 2, -193),
  )
  const places = [
    { key: 'overview', name: 'River valley', pose: pose(77, 4, 14), route },
    { key: 'stream', name: 'Water level', pose: pose(5, -17, 1.65) },
    { key: 'canopy', name: 'Above the canopy', pose: pose(181, 0, 72, 53) },
  ]
  return { places, stops: [] }
}
