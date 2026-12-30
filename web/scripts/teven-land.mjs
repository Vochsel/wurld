// Portable little-endian survey records. Keep placement separate from the
// twenty shared tree meshes, as in the browser instance buffers.
import { deflateSync } from 'node:zlib'

export function generatePlanting(trees, forms) {
  const file = Buffer.alloc(8 + trees.length * 32)
  file.write('WSP1')
  file.writeUInt32LE(trees.length, 4)
  let p = 8
  for (const [x, y, z, h, turn, width, hue, layer] of trees) {
    // Match the float instance attributes and uTall before the division.
    const scale = Math.fround(h) / Math.fround(forms[layer].height)
    for (const v of [x, y, z, scale, turn, width, hue]) {
      if (!Number.isFinite(v)) throw new Error('Invalid tree at ' + p)
      p = file.writeFloatLE(v, p)
    }
    p = file.writeUInt32LE(layer, p)
  }
  return file
}

// Signed distances are negative inside a surface. Smooth across one cell
// so a diagonal edge has the same coverage as an axial one.
function inside(d) {
  const f = Math.max(0, Math.min(1, .5 - d))
  return Math.round(255 * f * f * (3 - 2 * f))
}

// Linear sampling at the same texel centres as maintenance() in turf.js.
function sample(field, x, z, channel) {
  const u = (x + 383) * .5, v = (z + 383) * .5
  const i = Math.floor(u), j = Math.floor(v)
  const a = u - i, b = v - j
  const k = 4 * (384 * j + i) + channel
  const row = at => (1 - a) * field[at] + a * field[at + 4]
  return Math.round((1 - b) * row(k) + b * row(k + 4 * 384))
}

export function generateGrade({ height, dist, mown, maintenance, canopy }, size = 800) {
  const count = size * size
  const header = Buffer.alloc(12)
  header.write('WGD1')
  header.writeUInt32LE(size, 4)
  header.writeFloatLE(size, 8)
  const floats = Buffer.alloc(4 * count)
  const masks = Array.from({ length: 15 }, () => Buffer.alloc(count))
  const [fairway, semi, road, path, tee, green, collar, bunker, pond, mud, bed, lawn, mowX, mowZ, wood] = masks
  for (let i = 0; i < count; i++) {
    const x = (i % size) + .5 - size / 2
    const z = Math.floor(i / size) + .5 - size / 2
    const y = height(x, z)
    if (!Number.isFinite(y)) throw new Error('Invalid height at ' + [x, z])
    floats.writeFloatLE(y, i * 4)
    const cut = mown(x, z), putting = dist.green(x, z), wet = dist.water(x, z)
    fairway[i] = inside(cut)
    semi[i] = inside(cut - 2.45)
    road[i] = inside(dist.road(x, z))
    path[i] = inside(dist.path(x, z))
    tee[i] = inside(dist.tee(x, z))
    green[i] = inside(putting)
    collar[i] = inside(putting - 1.33)
    bunker[i] = inside(dist.bunker(x, z))
    pond[i] = inside(wet)
    mud[i] = inside(wet - .94)
    bed[i] = inside(dist.bed(x, z))
    if (Math.max(Math.abs(x), Math.abs(z)) < 383) {
      lawn[i] = sample(maintenance, x, z, 2)
      mowX[i] = sample(maintenance, x, z, 0)
      mowZ[i] = sample(maintenance, x, z, 1)
    } else {
      mowX[i] = mowZ[i] = 128
    }
    wood[i] = Math.round(Math.min(255, Math.max(0, canopy(x, z) * 5)))
  }
  return Buffer.concat([header, deflateSync(Buffer.concat([floats, ...masks]), { level: 9 })])
}

// Preserve the smoothed water levels and the half-width used to carve the
// banks. water_river takes full widths and adds its own hidden skirt.
export function generateChannels(creeks) {
  return Buffer.concat([Buffer.from('WCH1'), ...creeks.map(({ main, w, l, v }) => {
    if (l.length !== v.length) throw new Error('Missing water level')
    const file = Buffer.alloc(12 + 12 * l.length)
    file.writeUInt32LE(main ? 1 : 0, 0)
    file.writeFloatLE(2 * w, 4)
    file.writeUInt32LE(l.length, 8)
    let at = 12
    l.forEach(([x, z], i) => {
      for (const n of [x, v[i], z]) at = file.writeFloatLE(n, at)
    })
    return file
  })])
}
