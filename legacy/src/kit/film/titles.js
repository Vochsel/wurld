// Everything drawn over the picture: the venue's title, the zone and its song, and place names on the globe.
const FACE = '"Avenir Next", Inter, "Helvetica Neue", sans-serif',
  CREAM = '#fdf8ec',
  AMBER = '#f5bd3f',
  clamp = (x) => Math.min(1, Math.max(0, x)),
  out = (k) => 1 - (1 - clamp(k)) ** 4,
  inout = (k) => {
    k = clamp(k)
    return k * k * k * (k * (6 * k - 15) + 10)
  }
const font = (c, px, weight = 600, gap = 0) => {
  c.font = `${weight} ${px}px ${FACE}`
  c.letterSpacing = `${gap}px`
  c.textBaseline = 'alphabetic'
}
// words that rise into place one letter after another from behind a line, and sink away the same way
const rise = (c, text, x, y, px, t, end, weight, gap, each = 0.028) => {
  font(c, px, weight, gap)
  let at = x
  const L = [...text]
  c.save()
  c.beginPath()
  c.rect(x - px, y - px * 0.98, 1e4, px * 1.3)
  c.clip()
  L.forEach((l, i) => {
    const a = out((t - i * each) / 0.85),
      b = inout((t - end - i * each * 0.4) / 0.5),
      w = c.measureText(text.slice(0, i + 1)).width - c.measureText(text.slice(0, i)).width
    c.globalAlpha = clamp(a * 1.4) * (1 - b)
    c.fillText(l, at, y + (1 - a) * px * 1.15 - b * px * 0.6)
    at += w
  })
  c.restore()
  return at - x
}
const shade = (c, W, H, k, tall = 0.62) => {
  const g = c.createLinearGradient(0, H, 0, H * (1 - tall))
  g.addColorStop(0, `rgba(14,12,10,${0.66 * k})`)
  g.addColorStop(0.45, `rgba(14,12,10,${0.3 * k})`)
  g.addColorStop(1, 'rgba(14,12,10,0)')
  c.fillStyle = g
  c.fillRect(0, 0, W, H)
}

// A venue: where it is, its name, and the time there. t: seconds since it began; len: how long it's up
export function venue(c, W, H, { name, place, when }, t, len) {
  if (t < 0 || t > len) return
  const u = H / 1080,
    x = 110 * u,
    y = H - 178 * u,
    end = len - 1,
    k = out(t / 0.9) * (1 - inout((t - end) / 0.9))
  shade(c, W, H, k)
  c.shadowColor = 'rgba(0,0,0,.35)'
  c.shadowBlur = 18 * u
  c.fillStyle = AMBER
  let px = 108 * u
  font(c, px, 700, -1.5 * u)
  const w = c.measureText(name).width
  if (w > W - 2 * x) px *= (W - 2 * x) / w
  rise(c, place.toUpperCase(), x + 3 * u, y - px - 22 * u, 27 * u, t - 0.15, end, 600, 7 * u, 0.014)
  c.fillStyle = CREAM
  rise(c, name, x, y, px, t - 0.32, end, 700, -1.5 * u)
  c.shadowBlur = 0
  const line = out((t - 0.5) / 1.1),
    gone = inout((t - end) / 0.7),
    L = Math.min(w, W - 2 * x)
  c.fillStyle = 'rgba(253,248,236,.55)'
  c.fillRect(x + 4 * u + L * gone, y + 34 * u, Math.max(0, L * (line - gone)), 2 * u)
  c.fillStyle = CREAM
  rise(c, when, x + 4 * u, y + 82 * u, 28 * u, t - 0.75, end, 500, 0.6 * u, 0.012)
}
// A zone: its name, and the song on there with a little meter moving in time
export function zone(c, W, H, { name, song, artist }, t, len, beat = 2) {
  if (t < 0 || t > len) return
  const u = H / 1080,
    x = 110 * u,
    y = H - 150 * u,
    end = len - 0.9,
    k = out(t / 0.8) * (1 - inout((t - end) / 0.8))
  shade(c, W, H, k * 0.85, 0.42)
  c.shadowColor = 'rgba(0,0,0,.35)'
  c.shadowBlur = 14 * u
  c.fillStyle = CREAM
  rise(c, name, x, y, 62 * u, t, end, 700, -0.6 * u, 0.02)
  c.shadowBlur = 0
  if (!song) return
  const a = out((t - 0.45) / 0.6) * (1 - inout((t - end) / 0.5))
  c.fillStyle = AMBER
  c.globalAlpha = a
  for (let i = 0; i < 4; i++) {
    const h = (7 + 19 * Math.abs(Math.sin(t * beat * 3.14 + i * 1.9) * Math.sin(t * 2.3 + i * 1.3))) * u * a
    c.beginPath()
    c.roundRect(x + 2 * u + i * 8.5 * u, y + 60 * u - h, 5 * u, h, 2 * u)
    c.fill()
  }
  c.globalAlpha = 1
  c.fillStyle = CREAM
  const w = rise(c, song, x + 48 * u, y + 60 * u, 27 * u, t - 0.5, end, 600, 0.2 * u, 0.01)
  c.fillStyle = 'rgba(253,248,236,.72)'
  rise(c, artist, x + 48 * u + w + 16 * u, y + 60 * u, 27 * u, t - 0.62, end, 500, 0.2 * u, 0.01)
}
// A place on the globe: a dot with a ring spreading from it, and its name
export function pin(c, W, H, at, name, k, t, side) {
  if (!at || k < 0.01) return
  const u = H / 1080,
    x = at[0] * W,
    y = at[1] * H
  c.save()
  font(c, 36 * u, 600, 0.45 * u)
  const w = c.measureText(name).width,
    left = (side === 'from' && x > w + 85 * u) || x + w + 74 * u > W
  const label = x + (left ? -w - 30 * u : 30 * u)
  c.globalAlpha = k * inout((at[2] ?? 1) / 0.32) * inout(Math.min(x, y, W - x, H - y) / (62 * u))
  c.save()
  c.translate(label + w / 2, y)
  c.scale(w + 115 * u, 118 * u)
  const g = c.createRadialGradient(0, 0, 0.05, 0, 0, 0.69)
  g.addColorStop(0, 'rgba(5,11,20,.61)')
  g.addColorStop(0.43, 'rgba(5,11,20,.47)')
  g.addColorStop(1, 'rgba(5,11,20,0)')
  c.fillStyle = g
  c.fillRect(-1, -1, 2, 2)
  c.restore()
  for (const j of [0, 0.5]) {
    const q = (t * 0.53 + j) % 1
    c.strokeStyle = `rgba(255,197,70,${(1 - q) * 0.91})`
    c.lineWidth = 2.6 * u
    c.beginPath()
    c.arc(x, y, (10 + q * 38) * u, 0, 7)
    c.stroke()
  }
  c.fillStyle = 'rgba(20,19,17,.85)'
  c.beginPath()
  c.arc(x, y, 13 * u, 0, 7)
  c.fill()
  c.fillStyle = AMBER
  c.beginPath()
  c.arc(x, y, 9 * u, 0, 7)
  c.fill()
  c.shadowColor = '#000c'
  c.shadowBlur = 5 * u
  c.fillStyle = CREAM
  c.fillText(name, label, y + 12 * u)
  c.restore()
}
export function opening(c, W, H, title, sub, t, len) {
  if (t < -0.4 || t > len + 0.22) return
  const u = H / 1080,
    end = len - 0.87,
    opacity = inout((t + 0.4) / 0.89) * (1 - inout((t - end) / 1.03))
  c.save()
  c.globalAlpha = opacity
  const g = c.createRadialGradient(W / 2, H / 2, 0, W / 2, H / 2, H * 0.84)
  g.addColorStop(0, 'rgba(2,9,21,.72)')
  g.addColorStop(0.48, 'rgba(2,10,20,.49)')
  g.addColorStop(1, 'rgba(1,9,21,0)')
  c.fillStyle = g
  c.fillRect(0, 0, W, H)
  c.globalAlpha = 1
  c.shadowColor = 'rgba(1,6,12,.87)'
  c.shadowBlur = 24 * u
  c.shadowOffsetY = 3 * u
  c.fillStyle = CREAM
  font(c, 98 * u, 700, -1.8 * u)
  const w = c.measureText(title).width
  rise(c, title, (W - w) / 2, H * 0.493, 98 * u, t, end, 700, -1.8 * u)
  font(c, 26 * u, 600, 5.2 * u)
  const v = c.measureText(sub.toUpperCase()).width
  c.fillStyle = '#ffd373'
  c.shadowBlur = 6 * u
  rise(c, sub.toUpperCase(), (W - v) / 2, H * 0.493 + 73 * u, 26 * u, t - 0.44, end - 0.43, 600, 5.2 * u, 0.012)
  c.restore()
}
// The map's makers are always named
export function credit(c, W, H, sky, t, L) {
  const u = H / 1080,
    s = '© OpenStreetMap contributors'
  c.save()
  font(c, 17 * u, 500, 0.2 * u)
  c.fillStyle = 'rgba(255,255,255,.62)'
  c.shadowColor = 'rgba(0,0,0,.55)'
  c.shadowBlur = 5 * u
  c.fillText(s, W - c.measureText(s).width - 26 * u, H - 24 * u)
  // The opening is shared by both the feature and the arrivals edit.
  if (sky === 'open' || sky === 'close') {
    const on = sky === 'open' ? 1 - inout((t - L * 0.55) / 0.56) : inout((t - 1.38) / 0.85)
    c.globalAlpha = on
    c.fillStyle = 'rgba(255,255,255,.72)'
    if (sky === 'open') {
      c.fillText(
        'NASA Earth Observatory   /   Contains modified Copernicus Sentinel data (2024)   /   Clouds adapted from Solar System Scope, CC BY 4.0',
        26 * u,
        H - 24 * u,
      )
    } else {
      c.fillText(
        'Terrain produced using Copernicus WorldDEM-30 © DLR e.V. 2010–2014 and © Airbus Defence and Space GmbH 2014–2018',
        26 * u,
        H - 47 * u,
      )
      c.fillText('provided under COPERNICUS by the European Union and ESA. All rights reserved.', 26 * u, H - 24 * u)
    }
  }
  c.restore()
}

export { inout, clamp }
