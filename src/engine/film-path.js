// Detail is chosen once for each continuous camera move. Work over the
// whole interval between samples so a close pass between two samples is
// just as sharp as one on a keyframe. Keep a narrow lens at either end.
export function cameraSegments(poses) {
  if (!poses?.length) return []
  const result = []
  for (let i = 0; i < Math.max(1, poses.length - 1); i++) {
    const a = poses[i],
      b = poses[i + 1] ?? a
    const x = b.eye.x - a.eye.x,
      y = b.eye.y - a.eye.y,
      z = b.eye.z - a.eye.z
    const d = x * x + y * y + z * z
    const lens = 1 / Math.tan((Math.min(a.fov, b.fov) * Math.PI) / 360)
    result.push({
      x: a.eye.x + 0.5 * x,
      z: a.eye.z + 0.5 * z,
      radius: 0.5 * Math.hypot(x, z),
      lens,
      distanceSq(X, Y, Z) {
        const u = X - a.eye.x,
          v = Y - a.eye.y,
          w = Z - a.eye.z
        const t = d ? Math.max(0, Math.min(1, (x * u + y * v + z * w) / d)) : 0
        return (u - t * x) ** 2 + (v - t * y) ** 2 + (w - t * z) ** 2
      },
    })
  }
  return result
}

// Small objects on the banks have a few discrete mesh resolutions. Use
// the finest requested tier for the duration of a shot, including cuts
// from a distant establishing view into a close pass.
export function holdDetail(items, poses, level, height = 0) {
  const path = cameraSegments(poses)
  const focal = Math.max(425, Math.min(1660, 0.5 * height * Math.max(0, ...path.map((s) => s.lens))))
  for (const item of items) {
    const { x, y, z } = item.at
    let d = Infinity
    for (const s of path) d = Math.min(d, s.distanceSq(x, y, z))
    item.held = path.length ? level(item, d, focal) : null
  }
}
