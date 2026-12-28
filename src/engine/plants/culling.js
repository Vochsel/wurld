import { Sphere } from 'three'
import { cameraSegments } from '../film-path.js'

// A tree can throw a shadow onto the fairway from outside the camera's
// frustum. Clip its swept bounding sphere along the incoming sunlight.
// Return false only when no part of that interval can be in view.
export function shadowInView(frustum, sphere, sun, reach) {
  let from = 0,
    to = reach
  for (const plane of frustum.planes) {
    const d = plane.distanceToPoint(sphere.center) + sphere.radius
    const slope = plane.normal.dot(sun)
    if (Math.abs(slope) < 1e-7) {
      if (d < 0) return false
    } else if (slope > 0) to = Math.min(to, d / slope)
    else from = Math.max(from, d / slope)
    if (from > to) return false
  }
  return true
}

// Frame an atlas view around the trunk axis. A rotated view through the
// upper corner of the bounding box can still see leaves beyond the
// rectangle enclosing a level view. A common radius keeps every tip in
// all views. The camera frustum also needs to enclose the larger sprays
// of the lower resolution tree.
export function crownEnvelope(full, light) {
  full.computeBoundingBox()
  full.computeBoundingSphere()
  light.computeBoundingSphere()
  const b = full.boundingBox
  const mid = (b.max.y + Math.max(0, b.min.y)) * 0.5
  let radiusSquared = 0
  const p = full.attributes.position
  for (let i = 0; i < p.count; i++) {
    const x = p.getX(i),
      y = p.getY(i) - mid,
      z = p.getZ(i)
    radiusSquared = Math.max(radiusSquared, x * x + y * y + z * z)
  }
  const sphere = full.boundingSphere.clone().union(light.boundingSphere)
  return { mid, r: Math.sqrt(radiusSquared) * 1.028, sphere }
}

// Bounding spheres are in template coordinates. Include the anisotropic
// stretch and a little sway when transforming to world space.
export function crownBounds(out, tree, kind) {
  const [x, y, z, h, angle, width] = tree
  const sphere = kind.sphere
  const c = sphere.center,
    k = h / kind.tall
  const a = Math.cos(angle) * width * k,
    b = Math.sin(angle) * width * k
  out.center.set(x + c.x * a + c.z * b, y + c.y * k, z + c.z * a - c.x * b)
  out.radius = sphere.radius * Math.max(1, width) * k + 0.63 + 0.019 * h
  return out
}

// Keep actual branches until each pixel in the tree atlas is close to
// one screen pixel. A large canopy can still fill the frame after a small
// tree at the same distance has become a few pixels high. Bound the search
// in narrow lenses so a whole valley does not become a mesh in one frame.
export function crownBudget(pixels, focalLength, mid) {
  const ratio = pixels < 160 ? 1.57 : pixels > 209 ? 1.043 : 1.18
  const scale = Math.min(24, focalLength / (pixels * ratio))
  const limit = Math.min(pixels < 160 ? 380 : pixels > 209 ? 835 : 670, mid * 2.04)
  return { scale, limit }
}

export function crownRange(height, width, kind, budget, mid) {
  const diameter = ((2 * kind.r * height) / kind.tall) * Math.max(1, width)
  const scale = Math.max(0.38, Math.min(1, 0.105 * height))
  return Math.max(mid * scale, Math.min(budget.limit, diameter * budget.scale))
}

// Take the union of the detail requests from the whole camera rail, also
// for trees outside the current frustum. A water reflection can see them.
// The map is keyed by the survey tree, not its current position in a batch.
export function canopyForTake(poses, nearby, kinds, { near, mid, pixels, height }) {
  const lock = new Map()
  for (const segment of cameraSegments(poses)) {
    const zoom = Math.min(2.4, (0.9 * segment.lens) / 2.2)
    const reach = mid * zoom
    const budget = crownBudget(pixels, height * 0.5 * segment.lens, reach)
    // The half-segment covers the intervening path. One additional metre
    // allows for curvature off each chord of the sampled rail.
    const radius = segment.radius + budget.limit + 1
    for (const t of nearby(segment.x, segment.z, radius)) {
      const d = segment.distanceSq(t[0], t[1] + t[3] * 0.4, t[2])
      if (d > (budget.limit + 1) ** 2) continue
      const kind = kinds[t[7]]
      if (d > (crownRange(t[3], t[5], kind, budget, reach) + 1) ** 2) continue
      const scale = Math.max(0.38, Math.min(1, 0.105 * t[3]))
      const full = d < (near * zoom * scale + 1) ** 2
      const item = lock.get(t)
      if (item) item.full ||= full
      else lock.set(t, { tree: t, full, sphere: crownBounds(new Sphere(), t, kind) })
    }
  }
  return lock
}
export const reachGLSL = /* glsl */ `
uniform vec2 uDetail;
float screenRange(float diameter,float h,float mid){
  return max(mid*clamp(.105*h,.38,1.),min(uDetail.y,diameter*uDetail.x));
}`
