// The crossed irons and initials stand off the stone on short fixings.
// The same casting appears on the drive and by the pro-shop entrance.
import * as THREE from 'three'

export function crest(B, radius = 0.412) {
  const metal = '#242523'
  const stroke = (a, b, w = 0.029, h = w) =>
    B.beam(
      'metal',
      metal,
      a.map((x) => x * radius),
      b.map((x) => x * radius),
      w * radius,
      h * radius,
    )
  const slab = (points, z = 0.033) => {
    const shape = new THREE.Shape(points.map(([x, y]) => new THREE.Vector2(x * radius, y * radius)))
    const g = new THREE.ExtrudeGeometry(shape, {
      depth: 0.029 * radius,
      bevelEnabled: true,
      bevelSize: 0.003 * radius,
      bevelThickness: 0.004 * radius,
      bevelSegments: 1,
    })
    B.put('metal', g.translate(0, 0, z * radius), metal)
  }
  B.put('metal', new THREE.TorusGeometry(radius, 0.018 * radius, 6, 60), metal)
  for (const side of [-1, 1]) {
    stroke([0.637 * side, 0.88, 0.021], [-0.594 * side, -0.557, 0.021], 0.024)
    stroke([0.637 * side, 0.88, 0.021], [0.375 * side, 0.575, 0.021], 0.036)
    slab(
      [
        [0.548, -0.539],
        [0.725, -0.6],
        [0.868, -0.583],
        [0.891, -0.645],
        [0.859, -0.696],
        [0.735, -0.687],
        [0.558, -0.577],
      ].map(([x, y]) => [x * side, y]),
    )
    for (const y of [-0.672, 0.672]) {
      stroke([side * 0.741, y, -0.189], [side * 0.741, y, 0], 0.027)
    }
  }
  // Flared serifs and the curved glyphs are solid, including their edges.
  slab([
    [-0.788, 0.274],
    [-0.303, 0.274],
    [-0.297, 0.131],
    [-0.323, 0.131],
    [-0.367, 0.229],
    [-0.487, 0.232],
    [-0.487, -0.186],
    [-0.427, -0.207],
    [-0.427, -0.235],
    [-0.669, -0.235],
    [-0.669, -0.207],
    [-0.609, -0.186],
    [-0.609, 0.232],
    [-0.732, 0.229],
    [-0.774, 0.131],
    [-0.797, 0.131],
  ])
  for (const [x, y] of [
    [0.536, 0.015],
    [0, -0.553],
  ]) {
    const edge = []
    for (let i = 0; i <= 20; i++) {
      const a = 0.839 + (i * (2 * Math.PI - 1.678)) / 20
      edge.push([x + 0.217 * Math.cos(a), y + 0.264 * Math.sin(a)])
    }
    for (let i = 20; i >= 0; i--) {
      const a = 0.687 + (i * (2 * Math.PI - 1.374)) / 20
      edge.push([x + 0.019 + 0.135 * Math.cos(a), y + 0.224 * Math.sin(a)])
    }
    slab(edge)
    slab([
      [x + 0.102, y + 0.182],
      [x + 0.197, y + 0.241],
      [x + 0.2, y + 0.086],
      [x + 0.174, y + 0.086],
    ])
  }
  slab([
    [0.54, 0.016],
    [0.788, 0.016],
    [0.788, -0.019],
    [0.745, -0.028],
    [0.745, -0.204],
    [0.651, -0.215],
    [0.651, -0.028],
    [0.54, -0.019],
  ])
}
