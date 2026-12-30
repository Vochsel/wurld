// Fill the ridgelines outside the individual-tree population. A sample of
// the survey's high canopy represents a group of crowns at this distance.
// The lattice is fixed to the land, never to the current eye or heading.
export function ridgeTrees(geo, ground, plan, reach, random, add, habits) {
  const span = Math.min(geo.parts.canopy.span, geo.parts.far.span)
  const rim = span / 2
  if (!(rim > reach)) return
  const spacing = Math.max(reach < 2000 ? 36 : 23, span / 420)
  const cells = Math.floor(span / spacing)
  const step = span / cells
  for (let i = 0; i < cells; i++) {
    const z = i * step - rim
    for (let j = 0; j < cells; j++) {
      const x = j * step - rim
      if (Math.max(Math.abs(x), Math.abs(z)) < reach - step) continue
      const X = x + step * random()
      const Z = z + step * random()
      const distance = Math.max(Math.abs(X), Math.abs(Z))
      if (distance < reach) continue
      const h = ground.canopy(X, Z)
      if (h < 5 + 6 * random()) continue
      // A stand of trees seen from kilometres away needs lower branches.
      // A solitary palm at this scale loses the entire trunk to filtering.
      const roll = random()
      let kind = plan.kinds(X, Z, h, roll, 99)
      if (habits[kind].palm || habits[kind].open) {
        const alternate = plan.kinds(X, Z, h, (roll + 0.382) % 1, 99)
        if (!habits[alternate].palm && !habits[alternate].open) kind = alternate
      }
      add(kind, X, Z, h * (0.94 + random() * 0.36), 1.36 + random() * 0.56, random(), true)
    }
  }
}

// An eye's circular search overlaps at most four cells when each cell
// spans its diameter. The largest total over every 2x2 block bounds the
// number of trees of this form that can be submitted, in any direction.
// This avoids truncating a stand or reserving the entire valley per pass.
export function standCapacity(trees, forms, radius) {
  const cells = new Map()
  const capacity = new Uint32Array(forms).fill(1)
  const diameter = 2 * radius
  for (const t of trees) {
    const x = Math.floor(t[0] / diameter)
    const z = Math.floor(t[2] / diameter)
    const form = t[7]
    for (let i = 0; i < 4; i++) {
      const k = (x + (i & 1)) * 65536 + z + (i >> 1)
      let counts = cells.get(k)
      if (!counts) cells.set(k, (counts = new Uint32Array(forms)))
      capacity[form] = Math.max(capacity[form], ++counts[form])
    }
  }
  return capacity
}
