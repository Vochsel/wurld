// A single reference lens looks straight down through the cloud layer. At
// street level the virtual dolly matches its footprint with any chosen FOV.
export const earthRadius = 6371000
export const cloudHeight = 3400
export const speed = 2.62
export const bend = 1.14
export const turnAtCloud = (a, spin) => Math.max(-1.38, Math.min(1.38, a + spin))

export function course(camera, degrees) {
  if (!camera) return 0
  const { eye, aim, spin = 0.32 } = camera
  const a = Math.atan2(eye[0] - aim[0], aim[1] - eye[1]) + (degrees * Math.PI) / 180
  return turnAtCloud(Math.atan2(Math.sin(a), Math.cos(a)), spin)
}

export function underCloud(tau) {
  return cloudHeight * Math.exp(-tau * (speed - bend * Math.max(tau, 0)))
}

// Join in log distance, matching both the field of view and its time
// derivative. Long dives still have some parallax in the final seconds.
export function approachPath(distance, fov, secs, overlap) {
  const cut = overlap / 2
  const join = Math.min(0.55, secs * 0.2)
  const period = Math.max(0.01, secs - cut - join)
  const scale = Math.tan(Math.PI / 12) / Math.tan((Math.PI * fov) / 360)
  const height = (t) => underCloud(t) * scale
  const travel = Math.max(0, Math.log(height(join) / distance))
  const slow = travel * 0.095
  const power = Math.max(1.2, ((speed - 2 * bend * join) * period - slow) / Math.max(0.01, travel - slow))
  return (t) => {
    if (t < cut + join) return height(t - cut)
    const f = Math.max(0, (secs - t) / period)
    return distance * Math.exp(slow * f + (travel - slow) * f ** power)
  }
}
