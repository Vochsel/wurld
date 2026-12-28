// Card lengths are measured along the playing line. Coordinates are in the
// local survey. The club plays the nine a second way as an all-par-3 round.
// See the source notes for the photographic controls and estimated positions.
import { chaikin } from '../../src/engine/geo.js'
export const black = [180, 268, 133, 236, 139, 250, 259, 89, 151]
export const white = [144, 150, 115, 165, 113, 151, 176, 89, 114]
const positions = [
  [-115.92, 97.96],
  [-119.85, 173.41],
  [-19, 173.97],
  [84.84, 30.36],
  [-35.02, -145.18],
  [-17.12, -187.48],
  [104.68, -48.29],
  [228.19, 106.22],
  [66.49, 99.56],
]
export function starts(holes) {
  const daily = []
  for (const h of holes.slice(0, 9)) {
    const n = h.n,
      tee = positions[n - 1].slice()
    const [x, z] = tee,
      a = h.pin[0] - x,
      b = h.pin[1] - z
    const long = Math.hypot(a, b)
    const dir = [a / long, b / long]
    const photographed = n === 2 || n === 9
    h.white = { tee, long, dir, par: 3, span: photographed ? 1.53 : n === 1 ? 1.43 : 1.95 }
    if (photographed) h.markers = tee
    // Short grass and local levelling on the fairway at daily tees that
    // are not represented by the mapped permanent tee boxes.
    if ([2, 5, 6, 7].includes(n)) {
      const [u, v] = dir
      const l = [
        [-5, -2.85],
        [-1.04, -3.47],
        [3.21, -3.42],
        [3.55, 3],
        [1.19, 3.39],
        [-5.07, 2.99],
      ]
      daily.push({
        at: tee,
        lift: 0.017,
        l: chaikin(
          l.map(([s, t]) => [x + s * u - t * v, z + s * v + t * u]),
          2,
        ),
      })
    }
  }
  daily.push({
    at: [68.15, 100.34],
    lift: 0.038,
    l: chaikin(
      [
        [63.83, 96.78],
        [71.36, 98.4],
        [73.81, 101.76],
        [71.96, 104.48],
        [62.41, 102.14],
      ],
      2,
    ),
  })
  return daily
}
