import { join } from 'node:path'

// The landscape's shore sampler reads the finished triangles before the
// first frame. Shape the original prototypes there, before smoothing, so
// grounded leaves, reflections and the shadow meshes share one surface.
export function stonePass(source) {
  const stone = join(source, 'src/engine/stone.js')
  const build = join(source, 'src/engine/build.js')
  return {
    name: 'wurld-stone',
    transform(code, id) {
      if (id !== stone && id !== build) return
      const replace = (match, next) => {
        if (code.split(match).length !== 2) this.error('Expected exactly one ' + match + ' in ' + id)
        code = code.replace(match, next)
      }
      if (id === stone) {
        // Only the instanced creek ledges need extra samples across
        // their breaks. Keep the many unique retaining slabs at tier 5.
        replace('detail >= 5 ? [17, 9, 10]', 'detail >= 8 ? [27, 14, 13] : detail >= 5 ? [17, 9, 10]')
        replace('if (!cut) erode(g, seed)', 'if (!cut) erode(g, seed)\n  rockShader.weather?.(g, seed, cut)')
      } else {
        // Keep the handful of cut ledges whole. For loose stones choose
        // the mesh by apparent size, including during a telephoto pass.
        replace('return { at, transform, level, colour:', 'return { at, transform, level, cut, colour:')
        replace(
          `const resolution = (rock, d) => {
    const scale = rock.radius + 0.135
    if (d > Math.min(380 ** 2, (scale * 653) ** 2)) return -1
    return d < (scale * 32) ** 2 ? 0 : d < (scale * 110) ** 2 ? 1 : 2
  }`,
          `const resolution = (rock, d, focal = 700) => {
    const radius = rock.radius * focal
    if (d > (radius * 3) ** 2) return -1
    if (rock.cut) return 0
    return d < (radius / 14) ** 2 ? 0 : d < (radius / 4) ** 2 ? 1 : 2
  }`,
        )
        replace('for (const { objects, meshes } of batches) {', `const focal = .5 * cam.projectionMatrix.elements[5] * G.uViewportHeight.value
    for (const { objects, meshes } of batches) {`)
        replace('import { join, dice }', 'import { join, dice, G }')
        replace('resolution(rock, cam.position.distanceToSquared(rock.at))', 'resolution(rock, cam.position.distanceToSquared(rock.at), focal)')
        replace('holdDetail(objects, poses, resolution)', 'holdDetail(objects, poses, resolution, G.uViewportHeight.value)')
      }
      return code
    },
  }
}
