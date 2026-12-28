// Select a single quadtree for a camera move. A patch keeps the finest
// resolution requested anywhere along the flight. Culling can still skip
// entire patches outside the lens without moving any vertices in frame.
import { cameraSegments } from './film-path.js'

export const terrainLevels = 11
// Measure to the tile centre and allow the full half-diagonal.
const reach = 2.16 + Math.SQRT1_2

export function filmTerrain(poses, height, span) {
  if (!poses?.length) return null
  const eyes = poses.map(({ eye: { x, y, z }, fov = 42 }) => {
    const h = Math.min(230, Math.max(0, y - height(x, z)))
    return { eye: { x, z, y: h }, fov }
  })
  const path = cameraSegments(eyes)
  // A high camera already sees triangles smaller than the height
  // samples at the penultimate level. Save the closest spacing for
  // ground-level shots where shoes, blades and the ball meet the turf.
  const low = path.filter((_, i) => Math.min(eyes[i].eye.y, eyes[i + 1]?.eye.y ?? Infinity) < 3.9)
  const leaves = []
  const at = Array.from({ length: terrainLevels + 1 }, () => new Set())
  function visit(i, j, depth) {
    const across = 1 << depth
    const size = span / across
    const x = size * i - span * 0.5
    const z = size * j - span * 0.5
    const limit = (reach * size) ** 2
    const route = depth === terrainLevels - 1 ? low : path
    const split =
      depth < terrainLevels && route.some((s) => s.distanceSq(x + size / 2, 0, z + size / 2) < limit)
    if (split) {
      for (let k = 0; k < 4; k++) visit(2 * i + (k & 1), 2 * j + (k >> 1), depth + 1)
    } else {
      at[depth].add(j * across + i)
      leaves.push({ i, j, depth, x, z, size, edges: 0 })
    }
  }
  visit(0, 0, 0)
  // The split radius exceeds the patch diagonal, so adjacent leaves are
  // at most one level apart. Collapse alternate edge vertices against
  // a coarser neighbour on the left, right, north or south respectively.
  for (const tile of leaves) {
    const { i, j, depth } = tile
    if (depth === 0) continue
    const across = 1 << depth
    const row = across / 2
    const parent = (j >> 1) * row + (i >> 1)
    const coarser = at[depth - 1]
    if (!(i & 1) && i > 0 && coarser.has(parent - 1)) tile.edges |= 1
    if (i & 1 && i + 1 < across && coarser.has(parent + 1)) tile.edges |= 2
    if (!(j & 1) && j > 0 && coarser.has(parent - row)) tile.edges |= 4
    if (j & 1 && j + 1 < across && coarser.has(parent + row)) tile.edges |= 8
  }
  return leaves
}
