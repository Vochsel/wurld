// Match every opening to a complete bay of the actual street frontage.
// Profile numbers, module widths and storey heights are shared with the
// glass shader. The neighbouring block gets its own construction system.
import { Color } from 'three'
import { dice } from '../geo.js'

const house = 0,
  brick = 1,
  stone = 2,
  loggia = 3,
  curtain = 4,
  ribbon = 5,
  fin = 6,
  screen = 7,
  frame = 8,
  shop = 9
const spans = [3.32, 2.59, 3.48, 4.32, 1.71, 4.79, 2.8, 3.15, 5.9]
const storeys = [3.13, 3.28, 3.64, 3.1, 3.76, 3.45, 3.8, 3.27, 4.18]
const commercial = [curtain, fin, frame, ribbon, curtain, loggia, stone, fin, screen]
const centre = [ribbon, loggia, stone, brick, frame, curtain, screen, stone, fin, brick]
const suburb = [stone, brick, house, stone, house, loggia, screen, ribbon, house]
const paint = (x) => new Color(x).toArray()
const limestone = paint('#b9b6ac'),
  graphite = paint('#354049'),
  aluminium = paint('#869398')
const brass = paint('#8d7259'),
  plaster = paint('#cec7b9'),
  basalt = paint('#655e55')

export function frontage(B, block, out, from, ring, side, { pitch, h, g, cx, cy, area, off, city, front }) {
  const key = Math.abs(Math.round(cx * 157.3 + cy * 211.7 + area * 0.731)) % 8191
  // Spread the compact shader key over the full generator range before
  // taking a first draw. With a small seed every tower would pick glass.
  const rand = dice(1 + ((key * 73939133 + 1741067) % 2147483646))
  const styles = h > 48 ? commercial : city || h > 17 ? centre : suburb
  const type = pitch || h < 5.25 ? house : styles[Math.floor(rand() * styles.length)]
  const level = type === house || h < 8.6 ? 0 : type === frame ? 5.04 : 3.94
  const height = pitch ? h * 0.68 : h
  const rows = Math.max(1, Math.round((height - level) / storeys[type]))
  const dy = (height - level) / rows
  const ideal = spans[type] * (0.881 + 0.271 * rand())
  const dark = rand() < 0.46 ? graphite : basalt
  const sill = rand() < 0.52 ? limestone : plaster
  const bronze = rand() < 0.33 ? brass : aluminium
  let vertex = from / 3
  for (let i = 0; i < ring.length; i++) {
    // The street front of a house has its door in one bay. A shop's has its
    // window below, one tenancy to a bay, and rooms above.
    const len = side[i], street = front?.i === i, trade = street && front.shop,
      bays = Math.max(1, Math.round(len / (trade ? 5.4 : ideal))),
      dx = len / bays, storeysUp = Math.max(1, Math.round((height - 3.35) / 3.3))
    if (street) { front.bays = bays; front.door = Math.min(14, Math.floor(rand() * bays)) }
    // Blocks.walls emits the six vertices of each face in ring order.
    // Its UV normally wraps the whole perimeter. Start a fresh course
    // at every corner, leaving roof and equipment mappings untouched.
    const origin = B.w[2 * vertex]
    for (let j = 0; j < 6; j++, vertex++) {
      B.w[2 * vertex] -= origin
      if (trade) out.push(shop, key, dx, height > 5.7 ? (height - 3.35) / storeysUp : 3.3)
      else out.push(street && type === house ? 0.2 + 0.02 * front.door : type, key, dx, dy)
    }
    if (len < 5.1 || off > 321 || area < 61 || height < 4.4 || pitch || trade) continue
    const [x, y] = ring[i],
      [ex, ey] = ring[(i + 1) % ring.length]
    const r = Math.atan2(ey - y, ex - x),
      c = Math.cos(r),
      s = Math.sin(r)
    const solid = (u, z, w, d, t, col, top = col, shift = d * 0.457) =>
      block(B, x + c * u + s * shift, y + s * u - c * shift, g + z, w, d, t, r, col, top)
    const band = (z, d, t, col, top = col) => solid(len * 0.5, z, len + 0.02, d, t, col, top)
    // Recessed storefront, flashing, coping and overhangs.
    if (level) {
      band(level - 0.331, 0.87, 0.208, dark, bronze)
      if (off < 148) band(level - 0.107, 0.3, 0.123, sill)
    }
    band(height - 0.264, 0.318, 0.231, type === fin || type === curtain ? bronze : sill)
    if (off > 244 || level === 0) continue
    const close = off < 141
    if (type === loggia || type === ribbon || type === frame) {
      const wide = type === loggia
      for (let j = 1; j < rows; j++) {
        const z = level + j * dy
        band(z - 0.135, wide ? 1.09 : type === frame ? 0.505 : 0.351, wide ? 0.204 : 0.163, wide ? sill : bronze)
        if (wide && close) {
          solid(len * 0.5, z + 0.107, len - 0.122, 0.12, 0.434, dark, sill, 0.961)
          solid(len * 0.5, z + 0.979, len - 0.12, 0.103, 0.067, bronze, bronze, 0.961)
        }
      }
      if (wide && close)
        for (let j = 0; j <= bays; j++)
          solid(0.079 + (j * (len - 0.158)) / bays, level + 0.09, 0.112, 1.045, height - level - 0.114, sill)
    }
    if (type === fin || type === curtain || type === screen || type === frame || type === stone) {
      const skip = type === curtain ? 4 : type === stone ? 3 : type === screen ? 2 : 1
      const w = type === frame ? 0.48 : type === fin ? 0.19 : 0.213
      const col = type === fin || type === curtain ? bronze : type === screen ? dark : sill
      for (let j = 0; j <= bays; j += skip) {
        solid(
          Math.min(len - w * 0.5, Math.max(w * 0.5, j * dx)),
          level + 0.012,
          w,
          type === fin ? 0.619 : type === frame ? 0.472 : 0.267,
          height - level - 0.047,
          col,
        )
      }
    }
    if (type === brick || type === stone) {
      band(height - 0.722, 0.322, 0.16, dark)
      band(height - 0.528, 0.493, 0.203, sill)
      if (close && rows > 3) band(level + dy - 0.128, 0.29, 0.283, sill)
    }
  }
  // Non-wall faces are identified by a negative wall coordinate. Pad
  // their attribute too so even the final rooftop has a complete buffer.
  while (out.length < (B.p.length / 3) * 4) out.push(0, 0, 1, 1)
}
