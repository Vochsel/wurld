// One clock and one path on both sides of the edit. tau is measured from
// the middle of the overlap and is positive towards street level.
import { cloudHeight, earthRadius, speed, underCloud } from './orbit.js'
import { spot } from './globe.js'
import { clamp, inout, opening, pin } from './titles.js'

const up = spot(90, 0)
const low = cloudHeight / earthRadius
function altitude(sec, duration, top) {
  if (sec < 0) return underCloud(-sec) / earthRadius
  const horizon = Math.log(top / low),
    ramp = Math.min(duration * 0.41, 1.35)
  if (sec < ramp) return low * Math.exp(speed * sec)
  // Cubic in log distance, with the same slope as the dive at one end
  // and a short, level cruise at the other.
  const u = clamp((sec - ramp) / (duration - ramp))
  const rise = u * u * (3 - 2 * u)
  return low * Math.exp(speed * ramp * (1 - rise) + horizon * rise + speed * (duration - ramp) * u * (1 - u) ** 2)
}

export function flight(c, W, H, G, shot, t, offset) {
  const { sky, planet, from, to, secs: L, overlap } = shot
  const fly = sky === 'fly',
    start = sky === 'close' || (fly && t < L / 2)
  const site = planet || (start ? from : to)
  const tau = planet ? (shot.kind === 'down' ? t : L - t) - overlap / 2 : overlap / 2 - (start ? t : L - t)
  if (tau > 1.57) return
  const end = spot(...site.at),
    sec = -tau,
    k = t / L
  let where = end.clone(),
    high,
    line = 0,
    ink = 0,
    ka = 0,
    kb = 0,
    lean = 0
  if (fly) {
    const a = spot(...from.at),
      b = spot(...to.at),
      angle = a.angleTo(b)
    const progress = inout((k - 0.239) / 0.522)
    if (angle > 1e-5) {
      const axis = a.clone().cross(b).normalize()
      where = a.clone().applyAxisAngle(axis, angle * progress)
    }
    const top = 0.83 + 2.68 * clamp(angle / 1.6) ** 0.78
    high = altitude(sec, L * 0.466 - overlap / 2, top)
    lean = 0.16 * inout((sec - 1.48) / 1.65)
    line = inout((k - 0.226) / 0.505)
    ink = inout((k - 0.21) / 0.105) * inout((0.831 - k) / 0.12)
    const linger = 0.072 * (1 - clamp(angle))
    ka = inout((k - 0.152) / 0.09) * inout((0.583 + linger - k) / 0.113)
    kb = inout((k - 0.422 + linger) / 0.105) * inout((0.859 - k) / 0.104)
  } else if (sky) {
    const pull = inout((sec - 2.12) / (L - 1.98))
    where.applyAxisAngle(up, pull * (start ? 1.16 : -1.04))
    where.y *= 1 - 0.69 * pull
    where.normalize()
    high = altitude(sec, L - overlap / 2, 4.28)
    // Leave the centre clear for the signature as the Earth turns.
    const pulse = inout((sec - 0.94) / 0.56) * inout(((shot.brand ? 2.60 : 3.08) - sec) / 0.52)
    if (start) ka = pulse
    else kb = pulse
  } else high = altitude(sec, 4, 2)
  const leaving = planet ? shot.kind === 'up' : start
  const heading = (leaving ? site.outbound : site.inbound) || 0
  const roll = heading * (1 - inout((sec - overlap / 2) / 2.39))
  if (tau < 0.78) {
    // Let the terminator travel through a flight, including the change of
    // endpoint at the apex. Both ends of a cut agree on its exact phase.
    const blend = inout((k - 0.22) / 0.56)
    const night = fly ? Number(from.night) * (1 - blend) + Number(to.night) * blend : Number(site.night)
    const orbital = inout((high - 0.14) / 1.63)
    const east = up.clone().cross(where).normalize()
    const sunAt = where
      .clone()
      .multiplyScalar(0.77 - 1.18 * night - orbital * (0.47 - night * 0.36))
      .addScaledVector(east, -0.82)
      .addScaledVector(where.clone().cross(east), 0.385)
      .normalize()
    if (sky && !shot.plotted) {
      G.route(fly && from.at, to?.at)
      shot.plotted = true
    }
    const local = 1 - inout((high - 0.116) / 0.235)
    c.globalAlpha = 1 - inout((tau - 0.243) / 0.537)
    const frame = G.draw({ where, high, roll, time: (shot.clock || 0) + t, k: line, ink, sunAt, lean, site, local, night, offset })
    c.drawImage(frame, 0, 0, W, H)
    c.globalAlpha = 1
    if (from) pin(c, W, H, G.at(...from.at), from.name, ka, t, 'from')
    if (to) pin(c, W, H, G.at(...to.at), to.name, kb, t, 'to')
    if (shot.title) opening(c, W, H, ...shot.title, t - 0.55, L * 0.488)
  }
  if (tau > -1.07 && tau < 0.34) c.drawImage(G.clouds(tau, site, roll), 0, 0, W, H)
}
