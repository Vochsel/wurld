// Teven Golf Course, NSW. What the measured outlines can't say: how the ground was shaped, what grows where, and the time of day.
// Sources for each choice are in .agents/skills/wurld-worlds/references/teven.md
import { HOUSE, grade, pathLevel, plantBeds } from './terrace.js'
import { starts } from './card.js'
import { access } from './arrival.js'
import { approaches } from './crossing.js'
import { chaikin, centre, inside } from '../../src/engine/geo.js'
import { clamp, soft } from '../../src/engine/shared.js'
import { mowingContours } from '../../src/engine/sward.js'

const MULCH = 1137333692 // mapped as a bunker; the club's own flyover shows a planted bed
// Trace the mulch in the club's flyovers (tools/video-sfm.py, video-align.py).
// The stems are planting guides [x, z, height, habit, width factor]. They
// describe the spacing and age of the groups, not surveyed individual trees.
// Leave the large patches of exposed bark visible at the tips of the beds.
export const ISLANDS = [
  {
    stems: [
      [-51, -183.1, 3.38, 'rain'],
      [-48.2, -181.5, 2.26],
      [-44.6, -181.9, 2.72, 'camphor'],
      [-44.2, -176.4, 1.73],
      [-41.4, -179.3, 2.61],
      [-38, -177.8, 2.36, 'rain'],
    ],
    l: [
      [-56, -186],
      [-44, -188],
      [-34, -178],
      [-38, -170],
      [-50, -172],
    ],
  },
  {
    stems: [
      [-40.5, -163, 2.48, 'rain'],
      [-37.1, -164.3, 2.38],
      [-35.4, -161.4, 1.77],
      [-32.7, -162.4, 3.12, 'camphor'],
      [-29.3, -159.1, 2.15, 'rain'],
      [-25, -155.3, 2.14],
    ],
    l: [
      [-45, -166],
      [-34, -168],
      [-21, -156],
      [-24, -150],
      [-38, -156],
    ],
  },
  // Beds seen alongside the sixth and just short of the seventh green.
  // The canopies smear in a ground projection. Trace the mulch perimeter.
  {
    stems: [
      [-9.2, -172.2, 3.54, 'rain'],
      [-6.8, -170.6, 1.91],
      [-3.2, -172.2, 2.42],
      [-1.8, -168.1, 2.82, 'camphor'],
      [2.3, -167.1, 1.83],
      [0.1, -162.4, 2.64, 'rain'],
      [4.8, -163, 1.25],
      [10.2, -164.6, 1.98, 'rain'],
    ],
    l: [
      [-14, -173],
      [-8, -176],
      [1, -174],
      [4, -168],
      [13, -167],
      [13, -162],
      [4, -160],
      [0, -154],
      [-2, -164],
    ],
  },
  {
    stems: [
      [7.3, -151.6, 2.56],
      [10.5, -152.4, 2.12, 'rain'],
      [12, -148.6, 2.4],
      [16.5, -150.5, 3.27, 'camphor'],
      [18, -146, 1.39],
      [22.6, -143.6, 2.74, 'rain'],
    ],
    l: [
      [3, -155],
      [10, -157],
      [18, -154],
      [21, -148],
      [27, -144],
      [24, -139],
      [18, -143],
      [8, -144],
      [3, -149],
    ],
  },
  {
    // Same four crowns in the approach to seven and the opening of
    // eight. The two taller ones are almost superimposed from seven.
    stems: [
      [172, 64, 3.01, 'shrub', 1.11],
      [175.9, 69.7, 3.92, 'camphor', 1.17],
      [169.5, 69.9, 3.21, 'camphor', 1.04],
      [175.5, 65.1, 2.46, 'bush', 0.97],
    ],
    l: [
      [161, 67],
      [164, 58],
      [172, 59],
      [181, 66],
      [184, 75],
      [176, 78],
      [163, 74],
    ],
  },
  {
    // Four and seven look along this strip in opposite directions.
    // Register the two outlines against both fairway edges. The fourth
    // flight alone projects its right-hand beds across the seventh.
    stems: [
      [59.6, -83.2, 4.14, 'camphor', 0.49],
      [61.7, -79.9, 2.62, 'rain', 0.57],
      [68.6, -72.3, 2.04, 'rain'],
      [70.3, -69.9, 1.92],
      [74.1, -68.2, 2.54, 'rain', 0.57],
      [77.4, -63.9, 2.36, 'camphor'],
    ],
    l: [
      [54, -88],
      [62, -90],
      [65, -77],
      [74, -73],
      [82, -60],
      [81, -57],
      [76, -64],
      [64, -68],
      [67, -72],
      [58, -75],
    ],
  },
  {
    stems: [
      [85.2, -51.6, 3.32, 'rain'],
      [88.4, -48.9, 2.53, 'bush', 0.74],
      [91.4, -44.1, 1.89, 'shrub', 1.04],
      [96, -40.1, 2.67, 'shrub', 0.89],
      [97.1, -36.7, 2.9, 'camphor', 0.97],
      [100.8, -33.2, 2.12],
      [103.4, -29.1, 1.42],
      [106.8, -23.8, 2.64, 'rain'],
    ],
    l: [
      [80, -55],
      [86, -56],
      [95, -43],
      [106, -31],
      [112, -18],
      [104, -23],
      [99, -33],
      [89, -39],
    ],
  },
  {
    stems: [
      [140.1, 28.1, 4.87, 'camphor', 0.65],
      [141.4, 33.6, 2.58, 'shrub', 0.98],
      [146.3, 34.8, 2.81, 'rain', 0.96],
      [147, 39.1, 3.34, 'shrub', 0.94],
      [151.7, 41.3, 2.78, 'rain', 0.89],
      [150, 44.7, 3.45, 'camphor', 1.03],
      [155.6, 48, 3.87, 'rain', 0.78],
    ],
    l: [
      [136, 24],
      [142, 23],
      [148, 31],
      [157, 41],
      [161, 53],
      [150, 52],
      [145, 42],
      [137, 36],
    ],
  },
  {
    gap: 3.1,
    l: [
      [-24, -86],
      [-15, -88],
      [4, -70],
      [26, -46],
      [52, -16],
      [82, 12],
      [86, 20],
      [78, 18],
      [46, -14],
      [20, -42],
      [-4, -66],
    ],
  },
]
export function plan(geo) {
  const golf = (k) => geo.is('golf', k).filter((f) => f.l?.length > 3),
    shape = (f, n = 2) => {
      const l = chaikin(f.l, n)
      return { id: f.id, l, at: centre(l) }
    }
  const holes = geo
    .is('golf', 'hole')
    .map((f) => {
      const n = Number(f.t.ref),
        tee = f.l[0]
      // The hole line ends near the centre of the green. The shop and
      // terrace photographs put the day's cup on the north side of nine.
      const pin = n === 9 ? [-39.62, 53.36] : f.l.at(-1)
      const x = pin[0] - tee[0],
        z = pin[1] - tee[1],
        long = Math.hypot(x, z)
      return { n, par: Number(f.t.par), tee, pin, long, dir: [x / long, z / long] }
    })
    .sort((a, b) => a.n - b.n)
  const daily = starts(holes)
  const greens = golf('green').map((f) => {
    const g = shape(f),
      h = holes.slice(0, 9).find((q) => Math.hypot(q.pin[0] - g.at[0], q.pin[1] - g.at[1]) < 22),
      dir = h?.dir || [1, 0],
      s = f.id % 97
    // Three tiers on the ninth. The two views from inside the clubhouse
    // place the middle level below the rear shoulder in the flyover.
    // Let that shoulder taper towards the bunker on the south side.
    const roll =
      h?.n === 9
        ? (u, x, z) =>
            0.72 * soft(-9.3, -3, u) +
            (0.86 + 0.64 * soft(65, 50, z)) * soft(2.05, 10.68, u) +
            u * 0.012 -
            0.72
        : (u, x, z) =>
            u * 0.021 +
            0.13 * Math.sin(x * 0.31 + s) * Math.cos(z * 0.27 + s * 2) +
            0.07 * Math.sin((x + z) * 0.5)
    return { ...g, hole: h?.n, dir, lift: h?.n === 9 ? 0.17 : h?.n === 7 ? 1.1 : 0.55, shape: roll }
  })
  const ninth = greens.find((g) => g.hole === 9)
  const lawnArea = chaikin(
    [
      [-262, 172],
      [-232, 246],
      [-60, 205],
      [60, 176],
      [92, 152],
      [156, 158],
      [262, 120],
      [262, 40],
      [205, -40],
      [186, -110],
      [130, -152],
      [70, -190],
      [-20, -262],
      [-100, -272],
      [-140, -232],
      [-120, -190],
      [-46, -112],
      [40, 2],
      [28, 18],
      [-38, 26],
      [-80, 40],
      [-122, 64],
      [-134, 98],
      [-200, 140],
    ],
    2,
  )
  const west = chaikin(
    [
      [-262, 172],
      [-232, 246],
      [-60, 205],
      [60, 176],
      [92, 152],
      [104, 104],
      [36, 20],
      [-38, 26],
      [-80, 40],
      [-122, 64],
      [-134, 98],
      [-200, 140],
    ],
    2,
  )
  const burns = geo
    .is('waterway')
    .filter((f) => [1137321457, 1137320699, 1137370616].includes(f.id))
    .map((f) => ({ l: f.l, w: f.id === 1137321457 ? 1.15 : 0.75, sink: 0.55 }))
  const river = geo
    .find((f) => f.t.name === 'Maguires Creek')[0]
    .l.filter(([x, z]) => Math.max(Math.abs(x), Math.abs(z)) < 1000)
  const eltham = [...geo.find((f) => f.id === 1582727236)[0].l]
    .reverse()
    .concat([
      [-152, -199],
      [-49, -120],
      [46, 7],
      [159, 158],
      [276, 321],
      [319, 378],
      [327, 409],
      [328, 444],
    ])
    .filter(([x, z]) => Math.max(Math.abs(x), Math.abs(z)) < 1100)
  const other = geo
    .is('highway')
    .filter(
      (f) =>
        f.l &&
        ['secondary', 'tertiary', 'unclassified', 'residential'].includes(f.t.highway) &&
        f.t.name !== 'Eltham Road',
    )
  const entrance = access(geo)
  const path = geo.find((f) => f.id === 1137320700)[0].l
  const trail = (i) => geo.find((f) => f.id === i)[0].l
  const near = (h, x, z) => {
    const t = clamp((x - h.tee[0]) * h.dir[0] + (z - h.tee[1]) * h.dir[1], 0, h.long)
    return Math.hypot(x - h.tee[0] - h.dir[0] * t, z - h.tee[1] - h.dir[1] * t)
  }
  return {
    holes,
    greens,
    lawnArea,
    grade: (x, z, h) => grade(x, z, h, ninth),
    roofs: [{ ...HOUSE, y: HOUSE.y + 3.79, bounds: [-13.94, -6.49, 13.94, 10.4] }],
    tees: [...golf('tee').map((f) => shape(f, 1)), ...daily],
    fairways: golf('fairway').map((f) => shape(f)),
    // The maintained areas in front of the first tee and the clubhouse,
    // and between the ninth's tee boxes, extend past the mapped cuts.
    mown: [
      ...mowingContours(golf('fairway').map((f) => f.l)),
      [
        [-71, 71],
        [-70, 55],
        [-66, 47],
        [-56, 43],
        [-47, 48],
        [-41, 74],
        [-61, 81],
        [-64, 80],
      ],
      [
        [52, 91],
        [56, 79],
        [63, 78],
        [74, 85],
        [82, 91],
        [87, 90],
        [94, 97],
        [86, 107],
        [63, 109],
      ],
    ].map((l) => ({ l: chaikin(l) })),
    bunkers: golf('bunker')
      .filter((f) => f.id !== MULCH)
      .map((f) => shape(f)),
    beds: [
      ...[...plantBeds, ...entrance.beds].map((b) => ({ ...b, l: chaikin(b.l, 2), at: centre(b.l) })),
      ...golf('bunker')
        .filter((f) => f.id === MULCH)
        .map((f) => ({ ...shape(f), gap: 6.4, sheltered: true })),
      ...ISLANDS.map(({ l, ...planting }) => ({ l: chaikin(l, 3), at: centre(l), ...planting })),
    ],
    ponds: geo.is('golf', 'water_hazard').map((f) => shape(f, 1)),
    pads: [
      ...entrance.pads,
      {
        l: [
          [-150, 58],
          [-142, 20],
          [-122, 24],
          [-128, 62],
        ],
        at: [-136, 41],
        ease: 5,
      },
      {
        l: [
          [-184, 30],
          [-184, 10],
          [-164, 11],
          [-164, 31],
        ],
        at: [-174, 20],
        ease: 5,
      },
    ],
    roads: [
      { l: eltham, w: 3.05, main: true },
      ...entrance.roads,
      ...other.map((f) => ({ l: f.l, w: f.t.highway === 'secondary' ? 3.4 : 2.6 })),
    ],
    paths: [{ l: path, w: 1.15, grade: pathLevel }, { l: trail(1137378091), w: 0.95 }, ...approaches],
    creeks: [{ l: river, w: 4.6, sink: 0.25, main: true }, ...burns],
    // 0 to 1: how far this is kept ground rather than paddock
    lawn: (x, z) => (inside(lawnArea, x, z) ? 1 : 0),
    mow: (x, z) => {
      const front = inside(west, x, z)
      const L = holes.slice(0, 9).filter((h) => front === [1, 2, 3, 9].includes(h.n))
      let b = L[0],
        d = 1e9
      for (const h of L) {
        const q = near(h, x, z) * (h.n === 1 ? 1.6 : 1)
        if (q < d) {
          d = q
          b = h
        }
      }
      return b.dir
    },
    // trees: which kinds grow where, and what the survey can't have seen
    kinds(x, z, h, r, water) {
      if (water < 14) return r < 0.5 ? 'camphor' : r < 0.72 ? 'rain' : r < 0.86 ? 'fig' : 'bangalow'
      const up = clamp(h / 28)
      if (r < 0.2 * up) return 'gum'
      return r < 0.55 ? 'camphor' : r < 0.9 ? 'rain' : r < 0.95 ? 'fig' : 'bangalow'
    },
    trees: [
      { k: 'fig', x: 200, z: 14, h: 25.2, w: 0.93 },
      { k: 'gum', x: -38, z: -118, h: 18, w: 1.12 },
      { k: 'gum', x: -15, z: -84, h: 17 },
      // Trunks in the drone footage plus likely crowns from video-canopy.
      // On streams, move the foot to the dry side of the measured bank.
      // One small spreading crown below the ninth. The sight lines
      // from the second tee and clubhouse meet just above the creek.
      { k: 'rain', x: -22.4, z: 103.22, h: 6.34, w: 1.6, flush: 'lime' },
      { k: 'camphor', x: -56.8, z: 114.2, h: 10.1, w: 1.14 },
      { k: 'gum', x: -73.1, z: 115.8, h: 16.2, w: 0.89 },
      { k: 'gum', x: -76.2, z: 115.2, h: 14.5, w: 0.72 },
      { k: 'gum', x: -52.8, z: 116.6, h: 19.65, w: 1.19 },
      { k: 'rain', x: -93.8, z: 107.4, h: 8.1, w: 0.93 },
      { k: 'gum', x: -113.7, z: 120.3, h: 22.2, w: 1.25 },
      { k: 'rain', x: -129.7, z: 129.8, h: 8.3, w: 0.91 },
      // The same waterside crown appears to the left of both 1 and 2.
      // Its lower forks and spread fit the broadleaf habit. The heights
      // below scale the two generated forms to about 23 and 11 m.
      { k: 'camphor', x: -139.1, z: 164.7, h: 21.85, w: 1.03 },
      { k: 'poinciana', x: 52.8, z: 143.3, h: 10.64, w: 1.13, flush: 'flower' },
      { k: 'gum', x: -91.1, z: -177.35, h: 17.8, w: 1.46 },
      { k: 'gum', x: -21.5, z: 16, h: 20.6, w: 1.05 },
      { k: 'camphor', x: 23, z: 177.2, h: 11.4, w: 1.01 },
      { k: 'gum', x: -113.1, z: 213.6, h: 25.8, w: 1.21 },
      { k: 'gum', x: -146, z: 223, h: 24.2, w: 1.17 },
      { k: 'gum', x: -172, z: 104, h: 17.9, w: 0.96 },
      { k: 'camphor', x: -183, z: 149, h: 6.15, w: 0.9 },
      // Two silhouettes beside the second green. A low-skirted oval
      // and a lighter, flatter crown on the far side of the burn.
      { k: 'fig', x: 58.6, z: 122.5, h: 12.15, w: 0.37, flush: 'green' },
      { k: 'rain', x: 60.55, z: 130.36, h: 8.46, w: 0.94 },
      { k: 'date', x: -66, z: 38, h: 6.5 },
      { k: 'date', x: -112, z: 44, h: 8 },
      { k: 'date', x: -120, z: 36, h: 9 },
    ],
    start: { hour: 7.3, day: '2026-12-28', offset: 11, zone: 'Australia/Sydney' },
  }
}
export { dress } from './dress.js'
export { views } from './views.js'
