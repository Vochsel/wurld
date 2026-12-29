// Its own module, because sky.js brings in the outdoor engine's changes to three.js.
import { Vector3 } from 'three'

// where the sun is: degrees above the horizon and round from north, for a place and a moment
export function sunAt(date, lat, lng) {
  const D = Math.PI / 180,
    d = date / 864e5 + 2440587.5 - 2451545,
    g = (357.529 + 0.98560028 * d) * D,
    l = (280.459 + 0.98564736 * d + 1.915 * Math.sin(g) + 0.02 * Math.sin(2 * g)) * D,
    e = 23.439 * D
  const ra = Math.atan2(Math.cos(e) * Math.sin(l), Math.cos(l)),
    de = Math.asin(Math.sin(e) * Math.sin(l)),
    h = ((18.697374558 + 24.06570982441908 * d) * 15 + lng) * D - ra,
    f = lat * D
  const el = Math.asin(Math.sin(f) * Math.sin(de) + Math.cos(f) * Math.cos(de) * Math.cos(h)),
    az = Math.atan2(-Math.sin(h), Math.tan(de) * Math.cos(f) - Math.sin(f) * Math.cos(h))
  return new Vector3(Math.sin(az) * Math.cos(el), Math.sin(el), -Math.cos(az) * Math.cos(el))
}
