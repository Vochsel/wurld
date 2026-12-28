// Horizon along each azimuth, as the maximum elevation slope before a
// given distance. Occlusion is conservative. Only dense crowns contribute
// much height and the near field is skipped. The sun always sees every tree.
import * as THREE from 'three'
const bearings = 384,
  ranges = 160,
  step = 19
export function horizon(ground) {
  const data = new Float32Array(bearings * ranges)
  const map = new THREE.DataTexture(data, bearings, ranges, THREE.RedFormat, THREE.FloatType)
  map.wrapS = THREE.RepeatWrapping
  const eye = new THREE.Vector3(1e6)
  const cover = ground.uniforms.uCanopy.value.image,
    n = cover.width
  const xSteps = new Float32Array(bearings),
    zSteps = new Float32Array(bearings)
  for (let i = 0; i < bearings; i++) {
    const theta = ((i + 0.5) / bearings - 0.5) * 2 * Math.PI
    xSteps[i] = Math.cos(theta) * step
    zSteps[i] = Math.sin(theta) * step
  }
  const uniforms = { uHorizon: { value: map }, uHorizonEye: { value: eye } }
  function update(cam, terrainOnly = false) {
    if (eye.distanceToSquared(cam.position) < 16 && Math.abs(cam.position.y - eye.y) < 1.2) return
    eye.copy(cam.position)
    for (let i = 0; i < bearings; i++) {
      let best = -1e5,
        x = eye.x,
        z = eye.z
      for (let j = 0; j < ranges; j++) {
        if (j > 3) {
          const X = Math.floor((x / 5200 + 0.5) * n),
            Z = Math.floor((z / 5200 + 0.5) * n)
          const q = (n * n + Z * n + X) * 4
          const top =
            !terrainOnly && Math.min(X, Z) >= 0 && Math.max(X, Z) < n
              ? (255 - cover.data[q + 3]) * (1 - cover.data[q] / 255) * 0.112
              : 0
          best = Math.max(best, (ground.horizonHeight(x, z) + top - 2.7 - eye.y) / (j * step))
        }
        data[j * bearings + i] = best
        x += xSteps[i]
        z += zSteps[i]
      }
    }
    map.needsUpdate = true
  }
  // A new moving horizon can expose an entire row of crowns at once.
  // For a take, prune only trees hidden behind terrain from every sampled
  // eye, never ones seen through a gap in the intervening canopy. Check
  // the full angular width, with room for movement between samples.
  function prune(poses, trees, kinds, hidden) {
    const candidates = new Uint32Array(trees.length)
    let count = 0
    for (let i = 0; i < trees.length; i++) if (!hidden[i]) candidates[count++] = i
    const turn = bearings / (2 * Math.PI)
    function behind(t) {
      const x = t[0] - eye.x,
        z = t[2] - eye.z
      const d = Math.sqrt(x * x + z * z)
      if (d < 210) return false
      const q = kinds[t[7]],
        scale = t[3] / q.tall
      const span = q.r * scale * Math.max(1, t[5]) + 12
      if (span >= d * 0.5) return false
      const column = bearings * 0.5 + Math.atan2(z, x) * turn
      const half = (turn * span) / (d - span) + 1
      const row = Math.min(ranges - 1, Math.floor((d - span - step) / step))
      const top = t[1] + (q.mid + q.r) * scale - eye.y + 10
      for (let i = Math.floor(column - half); i <= column + half; i++) {
        const slope = data[row * bearings + ((i + bearings) % bearings)]
        if (slope * d <= top + Math.abs(slope) * span) return false
      }
      return true
    }
    eye.set(1e6, 0, 0)
    for (const pose of poses) {
      if (eye.distanceToSquared(pose.eye) < 100) continue
      update({ position: pose.eye }, true)
      let keep = 0
      for (let i = 0; i < count; i++) {
        const index = candidates[i]
        if (behind(trees[index])) candidates[keep++] = index
      }
      count = keep
      if (!count) break
    }
    for (let i = 0; i < count; i++) hidden[candidates[i]] = 1
    eye.set(1e6, 0, 0)
    return count
  }
  return { uniforms, update, prune }
}
export const horizonTest = /* glsl */ `
uniform sampler2D uHorizon;
uniform vec3 uHorizonEye;
bool obscured(vec3 top,float radius) {
  vec3 rel=top-uHorizonEye;
  float range=length(rel.xz);
  if(range<156.)return false;
  float span=radius*1.15+4.;
  vec2 uv=vec2(atan(rel.z,rel.x)*.159154943+.5,(range-span-11.)/${step * ranges}.);
  vec2 da=vec2(.159154943*span/range+.0013,0.);
  float base=min(textureLod(uHorizon,uv-da,0.).r,textureLod(uHorizon,uv+da,0.).r);
  base=min(base,textureLod(uHorizon,uv,0.).r);
  return base*range>rel.y+4.+abs(base)*span;
}`
