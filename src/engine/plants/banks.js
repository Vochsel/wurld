import { wetRocks } from '../water/flow.js'
import { shoreline } from '../water/shore.js'
import { includeInBed } from '../water/bed.js'
import { Group } from 'three'
import { dice, lerp, vnoise } from '../shared.js'
import { rocks } from '../build.js'
import { tussocks } from './tussocks.js'
import { waterplants } from './waterplants.js'

// Broken shelves of stone and clumps of spiny rush on the water line.
// Follow short segments so the ends of clipped streams stay independent.
export function banks(
  ground,
  { seed = 511, reach = 318, plantings = [], stones: custom = [], margins = [], managed } = {},
) {
  const r = dice(seed),
    stones = [],
    grass = plantings.slice(),
    { height, dist } = ground
  for (const c of ground.creeks)
    for (let i = 1; i < c.l.length; i++) {
      const [a, b] = c.l[i - 1],
        [x, z] = c.l[i]
      if (Math.max(Math.abs(x), Math.abs(z)) > reach) continue
      const d = Math.hypot(x - a, z - b)
      if (d < 0.001) continue
      const tx = (x - a) / d,
        tz = (z - b) / d,
        yaw = Math.atan2(-tz, tx)
      for (const sign of [-1, 1]) {
        const off = (u, v, edge) => [u - tz * edge * sign, v + tx * edge * sign]
        for (let j = r() * 0.27; j < d; j += (c.main ? 0.79 : 0.264) * (0.61 + r() * 0.92)) {
          const u = a + j * tx,
            v = b + j * tz,
            level = lerp(c.v[i - 1], c.v[i], j / d)
          const cluster = vnoise(u * 0.27 + sign * 56, v * 0.27)
          const edge = c.w + (cluster - 0.5) * (c.main ? 2.1 : 0.45)
          const scale = c.main ? 2.22 : 1
          for (let layer = 0; layer < 3; layer++) {
            if (r() < (c.main ? 0.55 : 0.012) + 0.32 * (0.51 - cluster) + [0, 0.22, 0.37][layer]) continue
            // Blocky dry rocks hold the outer edge. Scatter cobbles in the
            // shallows where the water has undercut a larger stone.
            const k = scale * (layer === 2 ? 0.055 + 0.14 * r() : 0.113 + 0.138 * cluster + 0.34 * r() ** 2)
            const offset = scale * ((r() - 0.5) * 0.48 + [-0.15, 0.34, -0.39][layer])
            const [X, Z] = off(u, v, edge + offset),
              Y = height(X, Z)
            if (dist.path(X, Z) < 0.26 || dist.road(X, Z) < 0.6 || Y > level + 0.88 * scale) continue
            stones.push([X, Y + k * (-0.14 + 0.31 * r()) - 0.022, Z, k, level, yaw])
          }
          const patch = vnoise(u * 0.43, v * 0.43 + sign * 138)
          if (r() > (c.main ? 0.67 : 0.29) + 0.72 * (patch - 0.58) || patch < 0.31) continue
          const n = 1 + Math.floor(r() * r() * 4)
          for (let k = 0; k < n; k++) {
            const slide = r() - 0.5
            const [X, Z] = off(u + tx * slide, v + tz * slide, edge + scale * (0.25 + r() * 0.93))
            const y = height(X, Z)
            if (
              y < level + 0.03 ||
              y > level + (c.main ? 2.41 : 1.19) ||
              dist.path(X, Z) < 0.64 ||
              dist.road(X, Z) < 1 ||
              dist.green(X, Z) < 0.87 ||
              dist.fairway(X, Z) < 0.36
            )
              continue
            const h = (0.31 + 0.47 * r()) * (c.main ? 1.36 : 1)
            const tint = r() < 0.25 ? '#eedcaf' : r() < 0.5 ? '#c1e1bf' : '#fff9df'
            grass.push([X, y, Z, h, 0.88 + 0.55 * r(), r() * 6.283, tint])
          }
        }
      }
    }
  const keep = ([x, , z]) => !managed?.(x, z)
  const stone = rocks(stones.filter(keep).concat(custom))
  const tufts = tussocks(plantings.concat(grass.slice(plantings.length).filter(keep)))
  ground.waterRocks = (ground.waterRocks || []).concat(wetRocks(stone))
  const near = shoreline(ground, stone, seed)
  const wet = waterplants(ground, stone, plantings, seed, margins)
  includeInBed(stone)
  includeInBed(tufts)
  includeInBed(near.group)
  includeInBed(wet)
  const group = new Group()
  group.add(stone, tufts, near.group, wet)
  group.userData.update = (cam) => {
    stone.userData.update(cam)
    tufts.userData.update(cam)
    near.update(cam)
    wet.userData.update(cam)
  }
  return group
}
