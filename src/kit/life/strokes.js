// Joint targets in the swimmer's own frame. X across the shoulders, Y
// towards the head, Z towards the chest. A cycle starts at hand entry.
// [phase, lateral wrist, reach from shoulder, depth, elbow pole Y/Z,
//  palm pitch]. The high elbow recovers ahead of the wrist.
const crawl = [
  [0, 0.189, 0.49, 0.015, -0.6, -0.87, 0.34],
  [0.13, 0.207, 0.528, 0.108, -0.2, -0.46, 0.55],
  [0.23, 0.277, 0.405, 0.263, 0.6, -0.52, 1.08],
  [0.36, 0.205, 0.127, 0.435, 0.8, -0.51, 1.59],
  [0.45, 0.145, -0.148, 0.417, 0.36, -0.65, 1.94],
  [0.55, 0.174, -0.421, 0.247, -0.37, -0.5, 2.48],
  [0.62, 0.228, -0.51, 0.016, -0.26, -0.8, 2.94],
  [0.69, 0.368, -0.402, -0.115, 0.45, -1.4, 2.41],
  [0.77, 0.5, -0.145, -0.154, 0.68, -1.6, 1.73],
  [0.86, 0.439, 0.187, -0.143, 0.23, -1.88, 1.04],
  [0.94, 0.286, 0.411, -0.092, -0.21, -1.37, 0.54],
]
const breast = [
  [0, 0.055, 0.489, 0.096, -0.4, -0.26, 0.24],
  [0.14, 0.22, 0.516, 0.114, -0.4, -0.41, 0.45],
  [0.26, 0.512, 0.333, 0.22, 0.5, -0.68, 1.01],
  [0.36, 0.522, 0.063, 0.315, 0.6, -0.77, 1.51],
  [0.46, 0.294, -0.064, 0.351, -0.9, -0.34, 1.18],
  [0.53, 0.104, 0.012, 0.275, -1.6, -0.25, 0.45],
  [0.62, 0.051, 0.232, 0.175, -1.2, -0.32, 0.05],
  [0.76, 0.05, 0.473, 0.156, -0.6, -0.22, 0.17],
  [0.87, 0.048, 0.493, 0.127, -0.6, -0.21, 0.2],
]
const back = [
  [0, 0.242, 0.534, 0.042, 0.11, 0.5, 0.14],
  [0.12, 0.404, 0.422, -0.175, 0.4, -0.5, -0.18],
  [0.25, 0.53, 0.131, -0.288, 0.68, -0.6, -0.76],
  [0.4, 0.476, -0.184, -0.27, 0.6, -0.8, -1.66],
  [0.53, 0.286, -0.479, -0.115, 0.4, -0.7, -2.48],
  [0.59, 0.245, -0.519, 0.024, -0.4, -0.7, -3.08],
  [0.7, 0.269, -0.372, 0.386, -0.5, -0.1, -3.9],
  [0.8, 0.275, 0.001, 0.524, -0.4, -0.1, -4.72],
  [0.9, 0.263, 0.375, 0.385, -0.1, 0.6, -5.49],
]
const frog = [
  // phase, ankle spacing from centre, height, depth, extension, turnout
  [0, 0.062, 0.073, 0.026, 1.13, 0.07],
  [0.28, 0.066, 0.073, 0.032, 1.1, 0.093],
  [0.43, 0.102, 0.19, -0.035, 0.77, 0.35],
  [0.55, 0.22, 0.347, -0.061, 0.18, 0.81],
  [0.65, 0.421, 0.254, -0.015, 0.31, 0.85],
  [0.76, 0.382, 0.156, 0.084, 0.72, 0.39],
  [0.88, 0.128, 0.079, 0.07, 1.1, 0.13],
]

const tau = 2 * Math.PI
const wrap = (x) => x - Math.floor(x)
const smooth = (t) => t * t * (3 - 2 * t)
const unit = (x) => Math.max(0, Math.min(1, x))
const windowed = (t, on, peak, end) => smooth(unit((t - on) / (peak - on))) * smooth(unit((end - t) / (end - peak)))

// Periodic Hermite interpolation. Times are not evenly spaced. In the back
// crawl the leading hand makes one complete revolution per cycle.
function curve(keys, t) {
  const n = keys.length
  let j = 0
  while (j + 1 < n && keys[j + 1][0] <= t) j++
  const a = keys[(j + n - 1) % n],
    b = keys[j],
    c = keys[(j + 1) % n],
    d = keys[(j + 2) % n]
  const start = b[0],
    end = c[0] + Number(j === n - 1),
    w = end - start,
    u = (t - start) / w
  const next = w / (d[0] + Number(j >= n - 2) - start)
  const prev = w / (end - a[0] + Number(j === 0))
  const out = []
  for (let i = 1; i < b.length; i++) {
    const turn = keys === back && i === 6 ? tau : 0
    const v0 = a[i] + (j === 0 ? turn : 0),
      v1 = b[i]
    const v2 = c[i] - (j === n - 1 ? turn : 0),
      v3 = d[i] - (j >= n - 2 ? turn : 0)
    out.push(v1 + (v2 - v1) * smooth(u) + u * (1 - u) * ((1 - u) * prev * (v2 - v0) - u * next * (v3 - v1)))
  }
  return out
}

export const cadence = { crawl: 0.575, breast: 0.453, back: 0.489, wade: 0.442, float: 0.197 }

// Water-relative motion and silhouettes share the locomotion clock. This
// keeps a wake at the pulling hand even when only some frames are rendered.
export function stroke(swim, t, beat) {
  const { lie, dip } = swim
  const active = Math.abs(lie)
  const style = swim.style || (lie > 0 ? 'crawl' : lie < 0 ? 'float' : 'wade')
  const cycles = swim.cycles ?? t * cadence[style] + beat
  const phase = wrap(cycles),
    a = phase * tau
  const frogKick = style === 'breast',
    float = style === 'float',
    reverse = style === 'back'
  const side = beat > 3.14 ? 1 : -1
  const breathPhase = wrap(cycles + (side < 0 ? 0.5 : 0))
  const inhale = frogKick
    ? windowed(phase, 0.226, 0.47, 0.678)
    : !reverse && !float && Math.floor(cycles + (side < 0 ? 0.5 : 0)) % 2 === 0
      ? windowed(breathPhase, 0.491, 0.702, 0.927)
      : 0
  const roll = active * (float ? 0.058 * Math.sin(a) : frogKick ? 0.027 * Math.sin(a) : (reverse ? -0.378 : 0.431) * Math.sin(a - 2.49))
  const rise =
    active *
    (frogKick
      ? 0.078 * inhale - 0.029 * Math.sin(a + 0.87)
      : float
        ? 0.019 * Math.sin(a + 0.72)
        : 0.019 * Math.sin(2 * a + 0.36) + 0.021 * inhale)
  const tuck = swim.turn || 0
  const pitch = lie * (float ? 1.476 : reverse ? 1.452 : 1.448 - 0.103 * inhale - 0.29 * tuck)
  const height = active * (float ? -0.073 : reverse ? -0.093 : -0.109) + (1 - active) * (-0.433 + 0.023 * Math.cos(a))
  const nod = active * (float || reverse ? 0.115 : -0.165 - inhale * (frogKick ? 0.746 : 0.241)) + 0.18 * tuck
  const look = reverse || float ? -0.824 * roll : !frogKick ? active * side * inhale * 1.119 - 0.49 * roll * (1 - inhale) : 0
  return { active, dip, style, phase, cycles, roll, rise, pitch, height, nod, look, tuck, inhale }
}

export function limbs(state, shoulder, hip, armLength, legs, sign) {
  const { style, phase, active, tuck } = state
  const frogKick = style === 'breast',
    float = style === 'float',
    reverse = style === 'back'
  const f = wrap(phase + (sign < 0 && !frogKick ? 0.5 : 0))
  const a = f * tau,
    scull = phase * tau
  const wade = [
    0.397 + 0.134 * Math.sin(scull),
    -0.235 + 0.039 * Math.cos(scull * 2),
    0.348 + 0.123 * Math.cos(scull),
    -0.7,
    -0.38,
    0.87 + 0.36 * Math.cos(scull),
  ]
  const pose = float
    ? [0.643 + 0.046 * Math.sin(a), -0.115 - 0.094 * Math.cos(a), -0.025 + 0.057 * Math.sin(2 * a), -0.73, -0.35, 0.36]
    : curve(frogKick ? breast : reverse ? back : crawl, f)
  const hand = pose.map((v, i) => wade[i] + active * (v - wade[i]))
  const reach = armLength / 0.538
  const wrist = [sign * hand[0], shoulder + hand[1] * reach, hand[2] * reach]
  // A backstroke catch leads with the outside elbow while the palm
  // rotates down. A pole in line with the wrist flips the whole arm.
  const pole = reverse
    ? [sign * (0.87 + active * .56), hand[3] * (1 - active * .57), hand[4] * (1 - active * .54)]
    : [sign * 0.87, hand[3], hand[4]]
  // A relaxed six-beat kick, initiated at the hip. The toes follow the
  // ankle and the recovery knee flexes just before the downward beat.
  const kick = (float ? 1 : 3) * a + 0.28,
    recovery = Math.max(0, Math.sin(kick - 0.956))
  const flex = reverse ? -0.138 : 0.145
  const leg = frogKick
    ? curve(frog, f)
    : [
        float ? 0.178 + 0.031 * Math.sin(a) : 0.091 + 0.014 * Math.cos(a),
        0.071 + (float ? 0.034 : 0.046 * recovery * recovery),
        (float ? 0.003 : reverse ? 0.085 : -0.091) + (float ? 0.046 : flex) * Math.sin(kick),
        1.178 + 0.166 * Math.cos(kick),
        0.07,
      ]
  const scale = legs / 0.796
  const ankle = [
    sign * ((1 - active) * (0.178 + 0.09 * Math.sin(a)) + active * leg[0] + tuck * 0.091),
    hip + ((1 - active) * (-0.609 + 0.088 * Math.cos(a)) + active * (leg[1] - 0.867) + tuck * 0.233) * scale,
    (1 - active) * (0.126 + 0.155 * Math.sin(a + 0.66)) + active * leg[2] + tuck * 0.098,
  ]
  return { wrist, pole, pitch: hand[5], phase: f, ankle, point: active * leg[3], spread: sign * active * leg[4] }
}
