// Select coordinating kit as a set. Each foursome has its own palette.
// Leg values address the ink, slate, sand and stone dyes in sportswear.
const chalk = '#e8e4d7'
const marine = '#223744'
const fir = '#20453d'
const sky = '#99b4c2'
const sets = [
  ['#335f70', 1.167, chalk],
  ['#e0e7e1', 0.806, fir],
  ['#a74437', 0.849, chalk],
  ['#86a4b4', 0.858, '#d4cfba'],
  ['#38605a', 1.14, '#cbb58f'],
  ['#223c4b', 1.18, '#2d3131'],
]
const groups = {
  1: [sets[0], ['#e1be97', 0.798, fir], ['#e7e2d2', 0.911, marine]],
  2: [
    ['#693832', 1.179, chalk],
    ['#477870', 0.828, sky],
  ],
  3: [
    ['#d0dcd4', 0.842, marine],
    ['#905036', 1.125, chalk],
    ['#354b56', 1.21, sky],
  ],
  4: [
    ['#465966', 1.184, chalk],
    ['#cad9dd', 0.815, fir],
  ],
  5: [
    ['#195953', 1.118, chalk],
    ['#a7523f', 0.92, marine],
  ],
  6: [sets[3], ['#e8e3d1', 0.817, fir], ['#905143', 1.113, null], ['#324743', 1.196, sky]],
  7: [
    ['#bbcdd3', 0.82, marine],
    ['#cda27e', 0.923, fir],
    ['#405d69', 1.11, chalk],
  ],
  8: [sets[1]],
  9: [sets[2], ['#8c9a83', 1.13, marine], ['#e6decb', 0.862, fir]],
}
export function coordinate(look, group, index) {
  const model = Number(look.id.slice(-2))
  const [top, legs, cap] = groups[group.hole]?.[index] ?? sets[model - 1]
  look.staff.set(top)
  look.legs = legs
  look.cap = cap
  look.bare = cap === null
  look.shades = (model === 4 || model === 5) && group.hole !== 9 && group.hole !== 2
}
