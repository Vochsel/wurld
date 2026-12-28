// Pieces that appear at arm's length in the restaurant dolly shots.
const { PI, sin, cos, sqrt } = Math
const TAU = 2 * PI,
  leaf = '#506d41|food',
  gold = '#b98d4e|brass'
const steel = '#dfdbd5|steel',
  ivory = '#f5edda|glaze',
  crystal = '#b9d5d1'

function posy(m) {
  m.turn(
    0,
    0,
    0,
    [
      [0.026, 0],
      [0.033, 0.003],
      [0.038, 0.019],
      [0.037, 0.049],
      [0.033, 0.072],
      [0.019, 0.093],
      [0.017, 0.107],
      [0.02, 0.111],
      [0.017, 0.112],
      [0.015, 0.106],
    ],
    'B',
    { n: 28 }
  )
  m.ring(0, 0.107, 0, 0.017, 0.0013, gold)
  m.ring(0, 0.008, 0, 0.035, 0.001, gold)
  for (let i = 0; i < 9; i++) {
    const a = i * 2.39996,
      r = 0.075 * sqrt(i / 9),
      h = 0.26 - r * 0.91 + m.rnd(-0.02, 0.02)
    const x = sin(a) * r,
      z = cos(a) * r
    m.rod(
      [
        [0, 0.067, 0],
        [x * 0.18, 0.112, z * 0.18],
        [x * 0.75, h - 0.05, z * 0.75],
        [x, h, z],
      ],
      0.00146,
      '#455138',
      { n: 7, k: 4 }
    )
    for (let j = 0; j < 3; j++) {
      const b = a + 0.99 * (j % 2 ? 1 : -1),
        q = 0.47 + 0.11 * j
      m.ball(x * q + 0.016 * sin(b), 0.1 + q * (h - 0.1) + 0.006, z * q + 0.016 * cos(b), 0.009, 0.0017, 0.023, j % 2 ? leaf : '#375541', {
        rx: -0.56,
        ry: b,
        rz: 0.1 * j,
        n: 6,
        m: 4,
      })
    }
    if (i % 4 === 3) continue
    for (let j = 0; j < 9; j++) {
      const b = j * 2.4,
        t = j < 5 ? 0.012 : 0.006
      m.ball(x + sin(b) * t, h + (j < 5 ? 0 : 0.006), z + cos(b) * t, 0.008, 0.0026, 0.012, j < 5 ? 'A' : 'A1.31', {
        ry: b,
        rx: -0.38 - 0.055 * j,
        rz: 0.13,
        n: 6,
        m: 4,
      })
    }
    m.ball(x, h + 0.007, z, 0.0058, 0.0041, 0.0058, '#d39736', { n: 8, m: 5 })
  }
}

function candle(m) {
  m.turn(
    0,
    0,
    0,
    [
      [0.028, 0],
      [0.036, 0.003],
      [0.036, 0.005],
      [0.034, 0.008],
      [0.034, 0.015],
      [0.033, 0.043],
      [0, 0.042],
    ],
    '#fbdca6|glow',
    { n: 24 }
  )
  m.ring(0, 0.006, 0, 0.036, 0.0016, gold)
  m.leg(0, 0.043, 0, 0.001, 0.054, 0, 0.001, 0.0006, '#3a2518')
  m.turn(
    0,
    0.049,
    0,
    [
      [0.002, 0],
      [0.005, 0.005],
      [0.004, 0.014],
      [0, 0.022],
    ],
    '#ffb641|glow',
    { n: 10 }
  )
  m.see(() =>
    m.turn(
      0,
      0,
      0,
      [
        [0.036, 0],
        [0.037, 0.004],
        [0.038, 0.078],
        [0.036, 0.078],
        [0.035, 0.057],
      ],
      crystal,
      { n: 32 }
    )
  )
  m.ring(0, 0.079, 0, 0.037, 0.00079, gold, { n: 32 })
}

function setting(m) {
  // A folded linen napkin, an inset handle and four separate fork tines.
  for (const [i, width] of [0.099, 0.097, 0.074].entries()) m.box(-0.199, i * 0.003, 0, width, 0.003, 0.212, 'A', { r: 0.001 })
  for (const x of [-0.219, -0.178]) {
    m.leg(x, 0.014, 0.085, x, 0.013, -0.03, 0.006, 0.003, steel, 10)
    m.box(x, 0.012, -0.041, 0.022, 0.004, 0.021, steel)
    for (const dx of [-0.009, -0.003, 0.003, 0.009]) m.leg(x + dx, 0.014, -0.045, x + dx, 0.019, -0.088, 0.00189, 0.0006, steel, 5)
  }
  m.box(0.174, 0, 0.071, 0.014, 0.009, 0.108, steel)
  m.box(0.171, 0.003, -0.041, 0.018, 0.0028, 0.128, steel)
  m.ball(0.171, 0.004, -0.104, 0.009, 0.0014, 0.008, steel, { n: 9, m: 4 })
}

function plate(m) {
  m.turn(
    0,
    0,
    0,
    [
      [0, 0.003],
      [0.063, 0.003],
      [0.065, 0],
      [0.073, 0],
      [0.075, 0.004],
      [0.092, 0.0065],
      [0.109, 0.013],
      [0.123, 0.0185],
      [0.134, 0.02],
      [0.134, 0.023],
      [0.128, 0.023],
      [0.106, 0.016],
      [0.088, 0.011],
      [0, 0.01],
    ],
    ivory,
    { n: 56 }
  )
  m.ring(0, 0.023, 0, 0.13, 0.0008, gold, { n: 56 })
  m.ring(0, 0.011, 0, 0.089, 0.00049, '#72877e|glaze', { n: 48 })
}

function pasta(m) {
  // Neighbouring strands follow a similar curve but end in different places.
  for (let j = 0; j < 39; j++) {
    const path = []
    for (let i = 0; i <= 24; i++) {
      const a = j * 0.681 + i * (0.27 + 0.073 * sin(j * 5))
      const r = (0.065 - j * 0.00117) * (1 + 0.108 * cos(a * 3.13 + j * 0.66) + 0.137 * sin(j * 0.95 + a * 2.3))
      path.push([
        r * sin(a) + 0.013 * sin(j * 7.1),
        0.007 + 0.00119 * j + 0.004 * sin(a * 2.3 + j) + 0.002 * cos(j + a),
        r * cos(a) * 0.88 + 0.012 * cos(j * 3.56),
      ])
    }
    m.rod(path, 0.00275, j % 3 ? '#e5ac4f|food' : '#bd6a29|food', { n: 41, k: 5 })
  }
  for (let i = 0; i < 13; i++) {
    const a = i * 2.4,
      r = 0.055 * sqrt(i / 13),
      y = 0.056 - (0.029 * i) / 13
    const x = r * sin(a),
      z = r * cos(a)
    m.ball(x, y - 0.004, z, 0.019, 0.009, 0.015, i % 3 ? '#a23b18|food' : '#de6726|food', { n: 8, m: 5 })
    if (i % 3 === 0) m.ball(x + 0.005, y + 0.006, z, 0.012, 0.012, 0.012, '#cf331a|glaze', { n: 11, m: 7 })
    for (let j = 0; j < 4; j++) {
      const f = i * 7 + j
      m.ball(x + 0.014 * cos(f), y + 0.009, z + 0.013 * sin(f), 0.0018, 0.00092, 0.0067, f % 3 ? '#f9e9bf|food' : leaf, {
        ry: f,
        n: 5,
        m: 4,
      })
    }
  }
  for (let j = 0; j < 4; j++)
    m.ball(0.018 * sin(j * 2.4), 0.064, 0.015 * cos(j * 2.4), 0.012, 0.002, 0.02, leaf, { ry: j * 2.4, rx: -0.38 })
}

function fish(m) {
  // Glazed salmon on asparagus spears with blistered tomatoes and lemon.
  m.turn(
    0,
    0,
    0,
    [
      [0.08, 0],
      [0.082, 0.002],
      [0, 0.0031],
    ],
    '#b38838|glaze',
    { n: 34, sx: 0.94 }
  )
  for (let i = 0; i < 6; i++) {
    const x = -0.062 + i * 0.014
    m.leg(x, 0.008, -0.078, x + 0.049, 0.008, 0.071, 0.0044, 0.003, leaf)
    m.ball(x, 0.008, -0.078, 0.0048, 0.005, 0.012, '#39512a|food', { ry: 0.31 })
  }
  m.pad(0, 0.011, 0, 0.132, 0.029, 0.061, '#dd7b49|food', { e: 0.64 })
  for (let i = 0; i < 8; i++) {
    const x = i * 0.015 - 0.053
    m.rod(
      [
        [x - 0.007, 0.039, -0.026],
        [x + 0.001, 0.04, 0],
        [x + 0.009, 0.038, 0.024],
      ],
      0.0013,
      i % 2 ? '#72300f|food' : '#f2b76d|food',
      { n: 6, k: 4 }
    )
  }
  for (let i = 0; i < 5; i++) {
    const a = i * 2.4
    m.ball(0.056 * sin(a), 0.014, 0.066 * cos(a), 0.012, 0.012, 0.012, '#b62f10|glaze')
    m.ball(0.012 * sin(a), 0.044, 0.018 * cos(a), 0.006, 0.001, 0.012, leaf, { ry: a, rx: 0.42 })
  }
  for (const [r, y, c] of [
    [0.024, 0.002, '#dcad2f|food'],
    [0.022, 0.008, '#f5e3a8|food'],
    [0.02, 0.009, '#efbc3e|glaze'],
  ])
    m.turn(
      0.051,
      0.015 + y,
      0.047,
      [
        [r, 0],
        [r, 0.001],
        [0, 0.0011],
      ],
      c,
      { n: 22 }
    )
}

function tumbler(m) {
  m.see(() => {
    m.turn(
      0,
      0,
      0,
      [
        [0.027, 0],
        [0.032, 0.002],
        [0.032, 0.016],
        [0.035, 0.087],
        [0.035, 0.091],
        [0.033, 0.091],
        [0.033, 0.087],
      ],
      crystal,
      { n: 26 }
    )
    m.turn(
      0,
      0.008,
      0,
      [
        [0.03, 0],
        [0.032, 0.048],
        [0, 0.047],
      ],
      '#9fc6c7|bottle',
      { n: 26 }
    )
    for (let i = 0; i < 16; i++) {
      const a = (i * TAU) / 16
      m.leg(sin(a) * 0.031, 0.008, cos(a) * 0.031, sin(a) * 0.034, 0.077, cos(a) * 0.034, 0.0014, 0.00083, crystal, 4)
    }
  })
}

function stool(m) {
  for (let i = 0; i < 4; i++) {
    const a = 0.7854 + i * 1.5708
    m.leg(sin(a) * 0.204, 0, cos(a) * 0.204, sin(a) * 0.118, 0.668, cos(a) * 0.118, 0.013, 0.017, 'B', 10)
  }
  m.ring(0, 0.234, 0, 0.174, 0.009, gold, { n: 32 })
  m.turn(
    0,
    0.624,
    0,
    [
      [0, 0.002],
      [0.157, 0.004],
      [0.182, 0.014],
      [0.181, 0.039],
      [0, 0.043],
    ],
    'B',
    { n: 28 }
  )
  m.turn(
    0,
    0.662,
    0,
    [
      [0.158, 0],
      [0.174, 0.008],
      [0.179, 0.032],
      [0.17, 0.046],
      [0.15, 0.051],
      [0, 0.052],
    ],
    'A',
    { n: 32 }
  )
  m.ring(0, 0.701, 0, 0.175, 0.0025, 'A1.28', { n: 32 })
}

export const table = { posy, candle, setting, plate, pasta, fish, tumbler, stool_ring: stool }
