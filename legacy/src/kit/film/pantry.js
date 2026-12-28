// Macro photography for the pastry case, wine station and back bars.
// Models are still instanced. The interactive tour keeps the lightweight set.
import * as THREE from 'three'
import { table } from './table.js'
import { MAT } from '../surface.js'

const { sin, cos, PI, abs, sqrt } = Math
const TAU = 2 * PI
const steel = '#cac4b6|steel',
  brass = '#c99c58|brass',
  clear = '#dce7e4'

// Sweep a coloured skin. Close the longitudinal seam on surfaces of revolution.
function skin(m, nu, nv, colour, point, closed = false) {
  const coords = [],
    tones = [],
    ix = []
  for (let i = 0; i < nu + (closed ? 0 : 1); i++) {
    for (let j = 0; j <= nv; j++) {
      const [x, y, z, brown = 1] = point(i / nu, j / nv)
      coords.push(x, y, z)
      tones.push(brown)
      if (i === nu || j === nv) continue
      const a = i * (nv + 1) + j,
        b = closed && i === nu - 1 ? j : a + nv + 1
      ix.push(a, b, a + 1, a + 1, b, b + 1)
    }
  }
  const g = new THREE.BufferGeometry()
  g.setAttribute('position', new THREE.Float32BufferAttribute(coords, 3))
  g.setIndex(ix)
  g.computeVertexNormals()
  const rgb = m.to.c,
    first = rgb.length
  m.add(g, colour)
  for (let i = 0; i < tones.length; i++) {
    const q = first + 3 * i,
      t = tones[i]
    rgb[q] *= t
    rgb[q + 1] *= t * t
    rgb[q + 2] *= t * t
  }
}

function croissant(m) {
  // The dough gets thinner towards both horns. Each wrap is slightly
  // oblique, opening up along the outside of the bend.
  const bend = (u, v) => {
    const a = (u - 0.5) * 2.44,
      b = v * TAU,
      top = sin(b),
      side = cos(b)
    const part = abs(u - 0.5) * 9.3 + 0.23 * side
    const seam = Math.pow(0.5 + 0.5 * cos(TAU * part), 4)
    const flakes = sin(part * 41 + 1.7 * sin(3 * b)) * 0.022 + 0.014 * sin(73 * u + 7 * b)
    const width = 0.0377 * Math.pow(Math.max(0, sin(PI * u)), 0.63) + 0.00025
    const radius = width * (1.04 - 0.181 * seam + flakes)
    const x = (0.079 - radius * side) * sin(a)
    const y = Math.max(0.0005, width * 0.777 + radius * top * 0.87)
    const z = 0.055 - (0.079 - radius * side) * cos(a)
    const tone = 1.19 - top * 0.18 - 0.38 * seam + 0.112 * sin(5.11 * part - 1) + flakes * 3
    return [x, y, z, tone]
  }
  skin(m, 128, 28, '#c97726|pastry', bend)
  for (let i = -4; i <= 4; i++) {
    const curve = []
    for (let j = 0; j <= 13; j++) {
      const v = -0.01 + j * 0.044
      const u = 0.5 + (i + 0.085 - Math.sign(i) * 0.23 * cos(v * TAU)) / 9.3
      const [x, y, z] = bend(u, v)
      curve.push([x, y + 0.00042, z])
    }
    m.rod(curve, 0.00073, '#e6a343|pastry', { k: 4, n: 22 })
  }
}

function muffin(m) {
  skin(
    m,
    96,
    2,
    '#6b3a27|cloth',
    (u, v) => {
      const r = 0.028 + v * 0.009 + 0.0016 * cos(TAU * 48 * u)
      return [r * sin(TAU * u), v * (0.037 + 0.0008 * sin(7 * TAU * u)), r * cos(TAU * u), 0.78 + 0.19 * v]
    },
    true
  )
  const dome = (a, b) => {
    const lumps =
      (0.045 * sin(8 * a + 2 * b) * cos(10 * b) + 0.034 * sin(13 * a + 3 * b) * sin(17 * b) + 0.022 * sin(17 * a - 11 * b)) * cos(b)
    const r = 0.047 * cos(b) * (1 + lumps)
    return [r * sin(a), 0.044 + 0.035 * sin(b) + lumps * 0.04, r * cos(a), 0.91 + 0.12 * sin(4 * b) + lumps * 3.4]
  }
  skin(m, 52, 19, '#c7823b|pastry', (u, v) => dome(TAU * u, (PI * 0.5 + 0.7) * v - 0.7), true)
  for (let j = 0; j < 52; j++) {
    const b = m.rnd(0.19, 1.55),
      a = j * 2.4,
      [x, y, z] = dome(a, b)
    const berry = j % 5 === 0,
      r = berry ? 0.0065 : m.rnd(0.0016, 0.0036)
    const colour = berry ? '#423042|glaze' : j % 3 === 0 ? '#88451e|pastry' : '#e1aa6d|pastry'
    m.ball(x, y, z, r, r * 0.8, r, colour, { n: 7, m: 5 })
  }
}

function doughnut(m) {
  function torus(a, b, coat) {
    const k = 1 + 0.041 * sin(5 * a + 0.7) + 0.026 * sin(9 * a + 2 * b)
    const r = (0.035 + (0.021 + coat) * cos(b)) * k
    return [r * sin(a), 0.0205 + (0.0194 + coat) * sin(b) * k, r * cos(a), coat ? 1 : 0.83 + 0.34 * cos(b * 2)]
  }
  skin(m, 53, 20, '#c88033|pastry', (u, v) => torus(TAU * u, TAU * v, 0), true)
  skin(
    m,
    88,
    12,
    '#ffcbbb|icing',
    (u, v) => {
      const a = TAU * u
      const edge = 0.31 + 0.107 * cos(9 * a) - 0.33 * Math.pow(0.5 + 0.5 * sin(15 * a), 5) - 0.36 * Math.pow(0.5 + 0.5 * cos(7 * a), 10)
      return torus(a, edge + v * (PI - 0.18 - edge), 0.0007 + 0.0017 * Math.pow(sin(v * PI), 0.5))
    },
    true
  )
  const sugars = ['#fff3dd', '#b32b59', '#974f27', '#e9b148', '#e77465', '#fbf4ec']
  for (let i = 0; i < 52; i++) {
    const a = i * 2.4,
      b = m.rnd(0.64, 2.49)
    const [x, y, z] = torus(a, b, 0.00252)
    m.ball(x, y, z, 0.0037, 0.00089, 0.0011, sugars[i % sugars.length], { ry: a + m.rnd(-1.3, 1.3), n: 5, m: 4 })
  }
}

function cake(m) {
  const s = new THREE.Shape()
  s.moveTo(0, 0)
  s.lineTo(0.042, 0.104)
  s.quadraticCurveTo(0, 0.124, -0.042, 0.104)
  s.closePath()
  let h = 0.001
  for (const [depth, col] of [
    [0.017, '#5c2813|pastry'],
    [0.008, '#eed6a8'],
    [0.004, '#6d0c1a|glaze'],
    [0.019, '#58240f|pastry'],
    [0.006, '#ecdaba'],
    [0.008, '#442018|glaze'],
  ]) {
    const g = new THREE.ExtrudeGeometry(s, { depth: depth - 0.0015, bevelThickness: 0.00082, bevelSize: 0.001, bevelSegments: 2 })
    m.add(g.rotateX(-PI / 2), col, m.place(0, h, 0.054))
    h += depth
  }
  for (let i = 0; i < 3; i++) {
    const x = (i - 1) * 0.018,
      z = i === 1 ? -0.015 : -0.038
    for (let j = 0; j < 18; j++) {
      const r = 0.009 * sqrt(1 - ((j - 7) / 11) ** 2)
      m.ball(x + r * sin(j * 2.4), h + 0.001 * j, z + r * cos(j * 2.4), 0.0038, 0.004, 0.0038, '#ac1526|glaze', { n: 6, m: 4 })
    }
  }
  for (let i = 0; i < 7; i++) m.ball((i - 3) * 0.011, h, -0.05, 0.0062, 0.007, 0.0062, '#ffe6c7', { n: 8, m: 5 })
}

function loaf(m) {
  skin(m, 68, 27, '#b86c2a|pastry', (u, v) => {
    const a = TAU * (v - 0.25)
    const width = Math.pow(Math.max(0, sin(PI * u)), 0.38)
    const score = Math.pow(0.5 + 0.5 * cos(PI * 8 * u - 1.55 * cos(a)), 6) * Math.max(0, sin(a))
    const r = width * (1 - score * 0.18 + 0.019 * sin(11 * a - 5 * u))
    return [0.243 * (u - 0.5), 0.049 * width + 0.057 * r * sin(a), 0.071 * r * cos(a), 1 + 0.49 * score - 0.17 * sin(a)]
  })
}

// A turned heel, punt, shoulder, two beads on the collar and a crimped foil.
// Keep the stock radius and height so these still fit the existing cellars.
function bottle(colour, foil, h, r, wine = false) {
  return (m) => {
    const shoulder = Math.max(0.131, h * (wine ? 0.567 : 0.63)),
      neck = wine ? 0.0142 : 0.0159
    m.turn(
      0,
      0,
      0,
      [
        [0, 0.016],
        [r * 0.52, 0.005],
        [r * 0.81, 0.0004],
        [r * 0.919, 0.0007],
        [r, 0.006],
        [r, 0.016],
        [r * 0.998, shoulder],
        [r * 0.967, shoulder + 0.007],
        [r * 0.893, shoulder + 0.014],
        [neck + 0.003, h * 0.744],
        [neck, h * 0.78],
        [neck, h - 0.019],
        [neck + 0.001, h - 0.016],
      ],
      colour,
      { n: 24 }
    )
    m.turn(
      0,
      0,
      0,
      [
        [neck + 0.0001, h - (wine ? 0.055 : 0.032)],
        [neck + 0.0005, h - 0.022],
        [neck + 0.0027, h - 0.02],
        [neck + 0.0028, h - 0.016],
        [neck + 0.001, h - 0.014],
        [neck + 0.0023, h - 0.01],
        [neck + 0.0023, h - 0.001],
        [neck + 0.001, h],
        [0, h],
      ],
      foil,
      { n: 22 }
    )
    m.turn(
      0,
      h - 0.027,
      0,
      [
        [neck + 0.0009, 0],
        [neck + 0.0009, 0.002],
      ],
      brass,
      { n: 24 }
    )
    m.turn(
      0,
      0.049,
      0,
      [
        [r + 0.00068, 0],
        [r + 0.00068, 0.076],
      ],
      '#ffffff|label',
      { n: 28 }
    )
  }
}

function stem(m, x, z, n) {
  m.turn(
    x,
    0,
    z,
    [
      [0, 0.001],
      [0.031, 0.001],
      [0.033, 0.0016],
      [0.033, 0.0033],
      [0.029, 0.0045],
      [0.008, 0.0072],
      [0.0039, 0.01],
      [0.00265, 0.024],
      [0.00265, 0.079],
      [0.0038, 0.089],
      [0.0072, 0.094],
      [0.016, 0.097],
      [0.026, 0.104],
      [0.034, 0.116],
      [0.038, 0.131],
      [0.039, 0.145],
      [0.036, 0.172],
      [0.031, 0.195],
      [0.03, 0.1955],
    ],
    clear,
    { n }
  )
}

function flute(tone) {
  return (m) => {
    if (tone)
      m.turn(
        0,
        0,
        0,
        [
          [0.005, 0.094],
          [0.017, 0.099],
          [0.026, 0.106],
          [0.033, 0.117],
          [0.0368, 0.131],
          [0.0354, 0.132],
          [0, 0.131],
        ],
        tone,
        { n: 26 }
      )
    m.see(() => stem(m, 0, 0, 26))
  }
}

function bucket(m) {
  m.turn(
    0,
    0,
    0,
    [
      [0, 0.004],
      [0.069, 0.004],
      [0.073, 0.0008],
      [0.079, 0.0008],
      [0.081, 0.003],
      [0.081, 0.019],
      [0.079, 0.023],
      [0.079, 0.035],
      [0.101, 0.177],
      [0.104, 0.199],
      [0.109, 0.201],
      [0.109, 0.205],
      [0.101, 0.205],
      [0.1, 0.203],
      [0.091, 0.165],
      [0, 0.159],
    ],
    steel,
    { n: 38 }
  )
  for (const [y, r] of [
    [0.013, 0.081],
    [0.022, 0.08],
    [0.177, 0.101],
    [0.201, 0.108],
  ])
    m.ring(0, y, 0, r, 0.0017, brass, { n: 32 })
  for (const side of [-1, 1]) {
    m.ball(0.097 * side, 0.154, 0, 0.008, 0.014, 0.013, brass)
    m.ring(0.108 * side, 0.135, 0, 0.021, 0.003, brass, { rx: 0, ry: PI / 2, n: 18 })
    const x = -side * 0.024,
      z = side * 0.026,
      s = side * 0.219
    m.turn(
      x,
      0.103,
      z,
      [
        [0.034, 0],
        [0.037, 0.121],
        [0.036, 0.151],
        [0.033, 0.172],
        [0.022, 0.193],
        [0.017, 0.201],
        [0.016, 0.243],
      ],
      '#172619|bottle',
      { rz: s, n: 24 }
    )
    m.turn(
      x,
      0.103,
      z,
      [
        [0.018, 0.205],
        [0.017, 0.241],
        [0.016, 0.282],
        [0.019, 0.293],
        [0.019, 0.3],
        [0, 0.301],
      ],
      brass,
      { rz: s, n: 20 }
    )
  }
  for (let i = 0; i < 23; i++) {
    const r = m.rnd(0.067, 0.086),
      a = 2.4 * i
    m.box(r * sin(a), m.rnd(0.158, 0.185), r * cos(a), 0.024, 0.026, 0.026, i % 3 ? '#a4b6ba|glaze' : '#d0e0df|glaze', {
      rx: i,
      ry: i * 0.76,
      rz: i * 0.11,
    })
  }
}

// Fictional labels drawn at print resolution. All eight designs live in one
// sRGB texture. Vary the foil, typography and illustration with each instance.
function stationery() {
  const names = [
    ['SORREL', 'GRENACHE', '#eed8aa', '#472829', '#a87731'],
    ['W I C K', 'RESERVE', '#25353b', '#f8e2bf', '#d09b56'],
    ['ALTO', 'ESTATE', '#f5efdc', '#26342f', '#872623'],
    ['BELL HILL', 'GRAND CUVÉE', '#83322a', '#f9eddd', '#dfb679'],
    ['MESA', 'VINTAGE', '#f8f4e9', '#1e241f', '#a89168'],
    ['C O V E', 'COASTAL', '#e9e7d0', '#172934', '#37706d'],
    ['HINTER', 'SINGLE VINEYARD', '#d8bea1', '#332c20', '#98472f'],
    ['A R D E N', 'SIGNATURE', '#322423', '#ebdab1', '#c28b45'],
  ]
  const canvas = document.createElement('canvas')
  canvas.width = 1024
  canvas.height = 512
  const ctx = canvas.getContext('2d')
  for (const [i, [name, kind, paper, ink, foil]] of names.entries()) {
    ctx.save()
    ctx.translate((i % 4) * 256, Math.floor(i / 4) * 256)
    ctx.fillStyle = paper
    ctx.fillRect(0, 0, 256, 256)
    ctx.lineWidth = 3
    ctx.strokeStyle = foil
    ctx.strokeRect(11, 11, 234, 234)
    if (i % 2) ctx.strokeRect(18, 18, 220, 220)
    ctx.textAlign = 'center'
    ctx.fillStyle = foil
    if (i % 3) {
      ctx.beginPath()
      ctx.arc(128, 68, 33, 0, TAU)
      ctx.fill()
      ctx.fillStyle = paper
      ctx.font = 'italic bold 46px Georgia,serif'
      ctx.fillText(name[0], 128, 84)
    } else {
      for (let j = 0; j < 7; j++) {
        ctx.beginPath()
        ctx.moveTo(47, 74 + 5 * j)
        for (let x = 48; x < 210; x++) ctx.lineTo(x, 78 - 12 * cos(0.046 * x + j * 0.44) - 16 * sin(0.093 * x + j * 0.08) + 5 * j)
        ctx.stroke()
      }
    }
    ctx.fillStyle = ink
    ctx.font = i % 2 ? 'bold 36px sans-serif' : 'bold 41px Georgia,serif'
    ctx.fillText(name, 128, 152, 196)
    ctx.font = 'bold 15px sans-serif'
    ctx.fillText(kind, 128, 178, 183)
    ctx.fillStyle = foil
    ctx.fillRect(83, 190, 90, 2)
    ctx.font = '17px Georgia,serif'
    ctx.fillText(String(2015 + i), 128, 216)
    ctx.restore()
  }
  const t = new THREE.CanvasTexture(canvas)
  t.colorSpace = THREE.SRGBColorSpace
  t.anisotropy = 4
  return t
}

let paper
function finish(shader) {
  shader.uniforms.bottlePaper = { value: (paper ??= stationery()) }
  const local = 'varying vec3 vRaw; varying float vEdition;\n'
  shader.vertexShader =
    local +
    shader.vertexShader.replace(
      '#include <begin_vertex>',
      /* glsl */ `
    #include <begin_vertex>
    vRaw = position;
    // Keep the print and icing on held objects fixed as the wrist moves.
    #ifdef MOVING
      vEdition = .076;
    #else
      vec3 posHash = fract(instanceMatrix[3].xyz * vec3(3.17,2.03,2.87));
      vEdition = fract(dot(posHash,posHash.yzx + 19.19));
    #endif
  `
    )
  shader.fragmentShader =
    local +
    'uniform sampler2D bottlePaper;\n' +
    shader.fragmentShader.replace(
      '#include <roughnessmap_fragment>',
      /* glsl */ `
    #include <roughnessmap_fragment>
    if (abs(vMat - ${MAT.label + 0.5}) < .4) {
      float id = floor(vEdition * 8.);
      float x = atan(vRaw.x, vRaw.z) * .47746483 + .51 + .27 * vEdition;
      vec2 pos = vec2(fract(x), clamp((vRaw.y - .049)/.076,0.,1.));
      vec2 cell = vec2(mod(id,4.), 1.-floor(id*.25));
      vec2 tile = vec2(.25,.5);
      vec2 uv = (cell + .017 + .966*pos)*tile;
      // Derivatives of the unwrapped coordinates keep the paper seam in focus.
      vec2 grad = vec2(x,pos.y)*tile;
      diffuseColor.rgb = textureGrad(bottlePaper,uv,dFdx(grad),dFdy(grad)).rgb;
      sRough = .63;
    }
    if (abs(vMat - ${MAT.pastry + 0.5}) < .4) {
      float flake = grain(vLo*195.) + grain(vLo*493.)*.64;
      diffuseColor.rgb *= (.58+.5*flake)*(.86+.26*vEdition);
      sRough = .41+.22*flake;
    }
    if (abs(vMat - ${MAT.icing + 0.5}) < .4) {
      vec3 glaze = vEdition < .3 ? vec3(.16,.057,.03) : vEdition < .74 ? vec3(.99,.39,.42) : vec3(.87,.68,.47);
      diffuseColor.rgb = glaze*(.9+.16*grain(vLo*176.));
      sRough=.25;
    }
  `
    )
}

const footprint = {
  croissant: [0.091, 0.057],
  muffin: [0.048, 0.048],
  doughnut: [0.066, 0.066],
  cake: [0.059, 0.068],
  loaf: [0.136, 0.082],
  wine_bottle: [0.052, 0.052],
  spirit: [0.054, 0.054],
  squat: [0.064, 0.064],
  tall_bottle: [0.045, 0.045],
  bucket: [0.123, 0.123],
  red: [0.043, 0.043],
  white: [0.043, 0.043],
  empty: [0.043, 0.043],
  glasses: [0.285, 0.139],
  paper_cup: [0.052, 0.052],
  cup_stack: [0.05, 0.05],
  plates: [0.155, 0.155],
  flat_white: [0.091, 0.091],
  plate: [0.107, 0.107],
  tumbler: [0.045, 0.045],
  spritz: [0.042, 0.042],
  martini: [0.042, 0.042],
  posy: [0.042, 0.042],
  candle: [0.037, 0.037],
  shakers: [0.076, 0.05],
  menu: [0.122, 0.145],
}

// A millimetre-scale shadow for each foot on its own shelf. One draw call
// even for long bars. Depth tested so a glass in front still gets its rim.
function ground(props, group, keep, plane) {
  const verts = [],
    uv = [],
    ix = []
  for (const p of props) {
    const size = footprint[p.name]
    if (!size || p.tilt || p.roll) continue
    const a = verts.length / 3
    for (const [x, z] of [
      [-1, -1],
      [-1, 1],
      [1, 1],
      [1, -1],
    ]) {
      const dx = 1.45 * x * p.s[0] * size[0],
        dz = 1.45 * z * p.s[2] * size[1]
      verts.push(p.u + dx * cos(p.r) + dz * sin(p.r), (p.supportY ?? p.y) + 0.0007, -p.v + dz * cos(p.r) - dx * sin(p.r))
      uv.push(x, z)
    }
    ix.push(a, a + 1, a + 2, a, a + 2, a + 3)
  }
  if (!verts.length) return
  const g = keep(new THREE.BufferGeometry())
  g.setAttribute('position', new THREE.Float32BufferAttribute(verts, 3))
  g.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2))
  g.setIndex(ix)
  const mat = keep(
    new THREE.ShaderMaterial({
      transparent: true,
      depthWrite: false,
      clipping: !!plane,
      clippingPlanes: plane ? [plane] : null,
      polygonOffset: true,
      polygonOffsetUnits: -1,
      polygonOffsetFactor: -0.1,
      vertexShader: /* glsl */ `
      #include <clipping_planes_pars_vertex>
      varying vec2 point;
      void main() {
        point=uv;
        vec4 mvPosition=modelViewMatrix*vec4(position,1.);
        gl_Position=projectionMatrix*mvPosition;
        #include <clipping_planes_vertex>
      }`,
      fragmentShader: /* glsl */ `
      #include <clipping_planes_pars_fragment>
      varying vec2 point;
      void main() {
        #include <clipping_planes_fragment>
        float d=length(point);
        gl_FragColor=vec4(.018,.012,.007,(1.-smoothstep(.18,1.,d))*.713);
      }`,
    })
  )
  const mesh = new THREE.Mesh(g, mat)
  mesh.name = 'Contact shadows'
  mesh.renderOrder = -1
  group.add(mesh)
}

export const pantry = {
  finish,
  ground,
  crystal,
  recipes: {
    ...table,
    croissant,
    muffin,
    doughnut,
    cake,
    loaf,
    bucket,
    wine_bottle: bottle('#1d301e|bottle', '#6c1924|glaze', 0.3, 0.037, true),
    spirit: bottle('A', '#282221|steel', 0.27, 0.042),
    tall_bottle: bottle('A', brass, 0.33, 0.033),
    squat: bottle('A', '#724823|wood', 0.21, 0.05),
    red: flute('#560f1f|bottle'),
    white: flute('#debf71|bottle'),
    empty: flute(),
    hand_menu(m) {
      const cover = '#244744|leather',
        paper = '#eee4d2|cloth',
        gold = '#cdaa60|brass'
      m.box(0, -0.003, 0, 0.21, 0.006, 0.297, cover)
      m.box(0, 0.003, 0, 0.201, 0.002, 0.284, paper)
      for (const side of [-1, 1]) {
        m.box(side * 0.093, -0.0038, 0, 0.0017, 0.001, 0.27, gold)
        m.box(0, -0.0038, side * 0.135, 0.187, 0.001, 0.0017, gold)
        for (let i = 0; i < 5; i++)
          m.box(side * (0.012 - i * 0.001), -0.004, -0.046 + i * 0.01, 0.022, 0.001, 0.004, gold, { r: 0, ry: side * 0.46 })
      }
      m.box(0, -0.004, -0.018, 0.002, 0.001, 0.065, gold)
      for (let i = 0; i < 14; i++) {
        const y = -0.108 + i * 0.017
        m.box(-0.02, 0.005, y, 0.124 - (i % 3) * 0.015, 0.001, 0.0026, cover)
        m.box(0.072, 0.005, y, 0.019, 0.001, 0.0026, cover)
      }
    },
    hand_fork(m) {
      const steel = '#dad7ce|steel'
      m.leg(0, 0, 0, 0, 0, 0.111, 0.0059, 0.0031, steel, 10)
      m.box(0, -0.0018, 0.122, 0.019, 0.0036, 0.023, steel)
      for (const x of [-0.008, -0.0027, 0.0027, 0.008]) m.leg(x, 0, 0.128, x, 0.006, 0.17, 0.0019, 0.0006, steel, 7)
    },
    morsel(m) {
      m.ball(0, 0.007, 0, 0.012, 0.011, 0.014, '#c58550|food')
      m.ball(0.008, 0.011, 0, 0.008, 0.007, 0.011, '#aa4830|food')
    },
    // The saucer belongs on the table while the cup is lifted.
    hand_cup(m) {
      m.turn(
        0,
        0,
        0,
        [
          [0.024, 0],
          [0.032, 0.009],
          [0.042, 0.056],
          [0.041, 0.061],
          [0.038, 0.061],
          [0.037, 0.054],
          [0.027, 0.018],
          [0, 0.01],
        ],
        '#f0eee2|glaze',
        { n: 32 }
      )
      m.turn(
        0,
        0.052,
        0,
        [
          [0.037, 0],
          [0, 0.002],
        ],
        '#bf8f60|glaze',
        { n: 32 }
      )
      m.ball(0, 0.054, 0, 0.017, 0.001, 0.021, '#f4e3c3', { n: 16, m: 6 })
      m.ring(0.046, 0.034, 0, 0.016, 0.0035, '#f0eee2|glaze', { n: 20 })
    },
    glasses(m) {
      m.see(() => {
        for (let i = 0; i < 5; i++) for (const z of [-0.045, 0.045]) stem(m, -0.17 + i * 0.085, z, 16)
      })
    },
  },
}

// Show a faint, dark refracted edge on bright counters, alternating with a
// strip of window light. The thicker stems have much stronger refraction.
function crystal(shader) {
  const local = 'varying vec3 vClear;\n'
  shader.vertexShader = local + shader.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\nvClear = position;')
  shader.fragmentShader =
    local +
    shader.fragmentShader.replace(
      '#include <opaque_fragment>',
      /* glsl */ `
    float stem=1.-smoothstep(.0035,.007,length(vClear.xz));
    float stripe=pow(abs(dot(normal,normalize(vec3(.82,.045,.55)))),80.);
    float edge=pow(graze,1.74);
    float darken=clamp(.66+normal.x*.37-.18*normal.y,0.,1.);
    outgoingLight=mix(outgoingLight,vec3(.021,.018,.019),darken*.831);
    outgoingLight+=vec3(.93,.829,.68)*(.78*stripe+edge*.29);
    diffuseColor.a=clamp(diffuseColor.a+stripe*.36+edge*.093+stem*.46,0.,.88);
    #include <opaque_fragment>
  `
    )
}
