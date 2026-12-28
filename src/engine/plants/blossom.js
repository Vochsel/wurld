// Poinciana raceme. Four scarlet petals surround a larger banner with
// scarlet markings. The lobes fold out of the narrow claw at the base.
// Dimensions informed by NSW Flora Online and Flora Malesiana.
import * as THREE from 'three'
import { dice } from '../shared.js'

const basis = new THREE.Vector3(0, 1, 0)
const colour = (hex) => new THREE.Color(hex)
const polar = (a, y) => new THREE.Vector3(Math.cos(a), y, Math.sin(a))
const stalk = colour('#64752c')
const calyx = colour('#99532a')
const pollen = colour('#ffc459')
const throat = colour('#feb24e')
const filament = colour('#db4325')
const cream = colour('#ffd978')

// Profile along the petal. The blade widens abruptly beyond the claw.
const blade = [
  [0.09, 0.019],
  [0.291, 0.037],
  [0.442, 0.085],
  [0.556, 0.196],
  [0.651, 0.27],
  [0.749, 0.302],
  [0.849, 0.286],
  [0.941, 0.219],
  [0.994, 0.092],
]
export function blossom(sheet, base, seed, length, shade, beat, lod, petalScale = 1) {
  const r = dice(seed)
  const junction = base.clone().addScaledVector(basis, length * 0.061)
  const tissue = [0.94, shade, 2, beat]
  const v = (p, n, c) => sheet.v(p, n, 0, 0, tissue, c)

  function connector(a, b, w, tint, axis = basis) {
    const along = b.clone().sub(a)
    const edge = along.clone().cross(axis)
    if (edge.lengthSq() < 1e-13) edge.set(0, 0, 1)
    edge.setLength(w)
    // Cross the ribbons so an edge-on stalk still supports its flower.
    for (let i = 0; i < 2; i++) {
      const n = edge.clone().cross(along).normalize()
      const x = v(a.clone().sub(edge), n, tint),
        y = v(a.clone().add(edge), n, tint)
      const z = v(b.clone().sub(edge), n, tint),
        u = v(b.clone().add(edge), n, tint)
      sheet.tri(x, y, z, z, y, u)
      edge.copy(n).multiplyScalar(w)
    }
  }

  // A tapered bud before opening, reused for the tiny anther at the
  // end of each stamen. Each whorl closes against the stem.
  function bud(start, axis, rad, h, tint, tip, n = 5) {
    const direction = axis.clone().normalize()
    const side = direction.clone().cross(basis)
    if (side.lengthSq() < 1e-9) side.set(1, 0, 0)
    side.normalize()
    const a = v(start, direction.clone().negate(), tint)
    const b = v(start.clone().addScaledVector(direction, h), direction, tip)
    const row = []
    for (let j = 0; j < n; j++) {
      const normal = side.clone().applyAxisAngle(direction, (j * 6.2832) / n)
      const p = start
        .clone()
        .addScaledVector(normal, rad)
        .addScaledVector(direction, h * 0.52)
      row.push(v(p, normal, j % 2 ? tint : tip))
    }
    for (let j = 0; j < n; j++) sheet.tri(a, row[(j + 1) % n], row[j], b, row[j], row[(j + 1) % n])
  }
  const count = 4 + Math.floor(r() * 3)
  const phase = r() * 6.283
  if (!lod || petalScale > 1) connector(base, junction, 0.0027 * length, stalk)
  if (!lod) {
    for (let i = 0; i < 2; i++) {
      const axis = polar(phase + 3.3 * i, 0.37 + 0.21 * i).normalize()
      const stem = junction.clone().addScaledVector(axis, (0.073 + 0.031 * i) * length)
      connector(junction, stem, 0.0014 * length, stalk)
      bud(stem, axis, 0.0098 * length, 0.028 * length, stalk, i ? calyx : colour('#b59d50'))
    }
  }
  for (let i = 0; i < count; i++) {
    const angle = phase + i * 2.4
    const axis = polar(angle, 0.34 + 0.66 * r() + 0.35 * i).normalize()
    const centre = junction.clone().addScaledVector(axis, (0.072 + 0.078 * r()) * length)
    const radius = length * (0.036 + 0.019 * r()) * petalScale
    const scarlet = colour('#ba1913').lerp(colour('#ed5320'), r() ** 1.43)
    const side = axis.clone().cross(basis).normalize()
    const up = side.clone().cross(axis)
    const core = v(centre, axis, throat)
    if (!lod || petalScale > 1) connector(junction, centre, length * 0.00187, stalk)
    if (lod) {
      // A single scalloped patch is sufficient below a few pixels.
      const ring = []
      for (let j = 0; j < 10; j++) {
        const a = (j * Math.PI) / 5
        const p = centre
          .clone()
          .addScaledVector(up, Math.cos(a) * radius)
          .addScaledVector(side, Math.sin(a) * radius)
        ring.push(
          v(
            centre
              .clone()
              .lerp(p, j % 2 ? 0.43 : 1)
              .addScaledVector(axis, 0.014),
            axis,
            j ? scarlet : cream,
          ),
        )
      }
      for (let j = 0; j < ring.length; j++) sheet.tri(core, ring[(j + 1) % ring.length], ring[j])
      continue
    }
    const rng = dice(seed + i * 1617 + 119)
    for (let j = 0; j < 5; j++) {
      const a = j * 1.2566 + (rng() - 0.5) * 0.29
      const out = up.clone().multiplyScalar(Math.cos(a)).addScaledVector(side, Math.sin(a))
      const cross = out.clone().cross(axis)
      const reach = radius * (0.81 + 0.29 * rng()) * (j ? 1 : 1.11)
      const tilt = rng() * 0.44 - 0.18
      const roll = (rng() - 0.5) * 0.68
      const lobes = 3.1 + 1.7 * rng(),
        phase = 6.2832 * rng()
      const tint = scarlet.clone().multiplyScalar(0.78 + 0.36 * rng())
      const data = [0.94, shade, j ? 2.23 : 2.51, beat]
      // Pointed sepals below the petal hide the meeting of the claws.
      const seat = centre.clone().addScaledVector(axis, -0.113 * radius)
      const edge = seat.clone().addScaledVector(out, 0.114 * radius)
      const sepal = seat
        .clone()
        .addScaledVector(out, 0.346 * radius)
        .addScaledVector(axis, -0.078 * radius)
      const lower = v(edge.clone().addScaledVector(cross, -0.082 * radius), out, calyx)
      const upper = v(edge.clone().addScaledVector(cross, 0.082 * radius), out, calyx)
      sheet.tri(core, lower, upper, lower, v(sepal, out, filament), upper)
      function petal(u, t, w) {
        const lateral = u * w
        const face = cross.clone().applyAxisAngle(out, roll * t)
        const offset = axis.clone().applyAxisAngle(out, roll * t)
        const lip = Math.sin(phase + lobes * u + 5.4 * t)
        const tip = t - 0.053 * u * u * t ** 7 + 0.045 * lip * t ** 4
        const curl =
          tilt * t + 0.151 * Math.sin(t * 3.39) - 0.044 * t * t + 0.43 * u * u * w + 0.197 * w * lip
        const p = centre
          .clone()
          .addScaledVector(out, tip * reach)
          .addScaledVector(face, lateral * reach)
          .addScaledVector(offset, curl * reach)
        const n = offset
          .addScaledVector(out, 0.088 * t - 0.512 * Math.cos(t * 3.39) - tilt)
          .addScaledVector(face, -0.86 * u - 0.51 * Math.cos(phase + lobes * u + 5.4 * t))
          .normalize()
        const pigment = throat
          .clone()
          .lerp(tint, Math.min(1, t * 2.11))
          .multiplyScalar(0.86 + 0.14 * t + 0.06 * lip)
        return sheet.v(p, n, u, t, data, pigment)
      }
      let last
      for (const [t, w] of blade) {
        const row = [petal(-1, t, w), petal(0, t, w), petal(1, t, w)]
        for (let k = 0; k < 2; k++) {
          if (last) sheet.tri(last[k], last[k + 1], row[k], row[k], last[k + 1], row[k + 1])
          else sheet.tri(core, row[k + 1], row[k])
        }
        last = row
      }
      const tip = petal(0, 1.009, 0)
      sheet.tri(last[0], last[1], tip, last[1], last[2], tip)
    }
    // The stamens curve out from the throat, ending in ochre anthers.
    for (let j = 0; j < 10; j++) {
      const a = j * 2.4 + angle
      const out = up.clone().multiplyScalar(Math.cos(a)).addScaledVector(side, Math.sin(a))
      const reach = radius * (0.53 + 0.33 * rng())
      const mid = centre
        .clone()
        .addScaledVector(axis, 0.51 * reach)
        .addScaledVector(out, 0.13 * reach)
      const tip = centre
        .clone()
        .addScaledVector(axis, 0.93 * reach)
        .addScaledVector(out, (0.37 + 0.29 * rng()) * reach)
      connector(centre, mid, radius * 0.009, throat, out)
      connector(mid, tip, radius * 0.008, filament, out)
      bud(tip, out, radius * 0.019, radius * 0.063, calyx, pollen, 3)
    }
  }
  return junction
}
