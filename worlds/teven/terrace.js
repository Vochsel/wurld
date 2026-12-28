// Survey heights smear the terrace walls and the first tee into one slope.
// Use the clubhouse axes for grading and for the structures that retain it.
import { lerp, soft } from '../../src/engine/shared.js'
export const HOUSE = { x: -78, z: 58.4, y: 22.18, a: Math.atan2(23.51, 7.63), L: 12.4, D: 5.6 }
const { x: X, z: Z, a } = HOUSE
const c = Math.cos(a),
  s = Math.sin(a)
export const local = (x, z) => [(x - X) * c - (z - Z) * s, (x - X) * s + (z - Z) * c]
export const site = (u, v) => [X + u * c + v * s, Z - u * s + v * c]
// Two returns in the wall beside the first tee. The aerial looking back
// from nine shows the turf, barrels and rail sharing this stepped edge.
export const landing = {
  height: 25.84,
  left: -25.62,
  step: -19.72,
  end: -15.36,
  front: -1.02,
  inset: -2.04,
  back: -6.58,
  coping: 0.049,
  rail: 0.954,
  barrelHeight: 0.843,
  barrels: [
    [-23.88, -1.91],
    [-20.42, -1.92],
    [-16.31, -3.26],
  ],
}
export function landingEdge() {
  const { left, step, end, front, inset, back } = landing
  return [
    [left, front],
    [step, front],
    [step, inset],
    [end, inset],
    [end, back],
  ]
}
export function landingMargin(u, v) {
  const { left, step, end, front, inset, back } = landing
  const edge = Math.min(Math.max(u - step, v - front), v - inset)
  return Math.max(left - u, u - end, back - v - 1.15, edge)
}
export const pathLevel = (x, z, y) => {
  const [u] = local(x, z)
  return lerp(y, 25.84 - 0.038 * Math.max(0, u + 14), soft(-48, -31, u) * soft(29, 9, u))
}
// The run-up between the ninth's bunkers is longer than the six metres
// used for ordinary fringes. Carry the fairway's grade up to the shallow
// front tier. End the blend before either sand face or the putting surface.
function runUp(ninth, x, z, h) {
  const [dx, dz] = ninth.dir
  x -= ninth.at[0]
  z -= ninth.at[1]
  const u = dx * x + dz * z
  if (u <= -32 || u >= -12.65) return h
  const v = dx * z - dz * x + 1.84
  const width = 7.54 + (v > 0 ? 5.7 * soft(-17, -24, u) : 0)
  const weight = soft(-32, -26, u) * soft(-12.65, -13.9, u) * soft(width, 2.13, Math.abs(v))
  // Integrate a continuous grade. Match the modelled approach at 16.6%,
  // rise at 30% through the centre and meet the 1.2% shelf at 15.36 m.
  const bend = (d, span) => Math.max(0, d - span) + Math.min(span, Math.max(0, d)) ** 2 / (2 * span)
  const y = 10.39 + 0.166 * (u + 32) + 0.1344 * bend(u + 32, 9) - 0.2884 * bend(u + 15, 3)
  return lerp(h, y, weight)
}
export function grade(x, z, h, ninth) {
  if (ninth && x > -35 && x < -5 && z > 49 && z < 83) return runUp(ninth, x, z, h)
  if (x < -137 || x > -50 || z < 14 || z > 102) return h
  const [u, v] = local(x, z)
  const taper = soft(-42, -33, u) * soft(20, 9, u)
  // Upper putting area, then the paved path and the first tee.
  const upper = soft(-30, -22, v) * soft(1, -3, v) * taper
  const level = 25.84 - 0.038 * Math.max(0, u + 14)
  const edge = bankEdge(u)
  const high = 27.32 + 0.025 * Math.max(0, -v - 17)
  const walk = lerp(high, level, soft(edge - 0.74, edge + 0.15, v))
  h = lerp(h, walk, upper)
  // The lower retaining wall lies just behind the roof. The front apron
  // is about eight risers below the deck, leaving the stone plinth visible.
  const margin = Math.max(Math.abs(u) - 14.65, -v - 6.7, v - 12.6)
  const floor = lerp(22.05, 20.88, soft(7.1, 9.1, v))
  const approach = soft(4.85, 0.04, margin)
  h = lerp(h, floor, approach * soft(-7.8, -6.28, v))
  // Keep the fall within the masonry. A broad blend here would leave
  // the barrels on a slope and the end of the rail above empty space.
  if (u < -14 && u > -27 && v < 0 && v > -9)
    h = lerp(h, landing.height, soft(0.18, -0.22, landingMargin(u, v)))
  // Low grass bank between the terrace steps and the back of nine.
  const along = z - 72.4
  const across = x + 58.7 - 0.4 * along
  h += 0.232 * soft(1, 0, (across / 1.56) ** 2 + (along / 5.41) ** 2)
  return h
}
export function deckHeight(x, z) {
  const [u, v] = local(x, z)
  if (Math.abs(u) < 13 && v > -5.6 && v < 9.04) return HOUSE.y + 0.14
  if (Math.abs(Math.abs(u) - 12.1) < 0.84 && v > 9 && v < 11.5)
    return lerp(HOUSE.y + 0.14, 20.88, soft(9, 11.5, v))
  return -Infinity
}

// Profile along the high side of the path. All offsets are in house coordinates.
const profile = [
  [-48, -30],
  [-34, -21.9],
  [-28, -17.8],
  [-24, -13.8],
  [-19, -11.47],
  [-10, -10.65],
  [-4, -13.6],
  [1, -13.15],
  [15, -12.55],
  [23, -9.65],
]
export function bankEdge(u) {
  for (let i = 1; i < profile.length; i++) {
    const [a, b] = profile[i - 1],
      [d, e] = profile[i]
    if (u <= d) return lerp(b, e, (u - a) / (d - a))
  }
  return profile.at(-1)[1]
}
// Slow growing plants above the cart path and along the exposed banks.
// All beds are in the clubhouse coordinate system.
export const plantBeds = [
  [
    [-53, -38],
    [-46, -37],
    [-35, -30],
    [-25, -25],
    [-20, -25.8],
    [-8, -25],
    [-2, -27],
    [7, -26],
    [16, -29],
    [13, -38],
    [-18, -39],
  ],
  [
    [-33, -12.8],
    [-38, -16.6],
    [-46, -21.8],
    [-51, -18.7],
    [-41, -12.8],
    [-35, -9.2],
  ],
  [
    [-33, -3],
    [-36, -6],
    [-51, -9],
    [-48, 2],
    [-36, 2],
  ],
  [
    [-17, -1.25],
    [-19.17, -1.34],
    [-19.24, -0.42],
    [-22, -0.39],
    [-23, 2.4],
    [-17, 3.2],
  ],
  [
    [-11, 9.25],
    [11, 9.25],
    [11, 10.78],
    [-11, 10.78],
  ],
].map((poly) => ({ l: poly.map(([u, v]) => site(u, v)), garden: true }))
