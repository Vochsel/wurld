// Run through the survey compiler only. Explore installs the same rock
// weathering before dress builds the ledges and samples their triangles.
import '../src/explore/stone.js'
import { BufferAttribute, Group, InstancedMesh, Vector3 } from 'three'
import { clamp, lerp, soft, vnoise } from '../../legacy/src/engine/shared.js'
import { geologicalNoise } from '../../legacy/src/engine/stone.js'

// Repeat-wrapped, linearly sampled geological volume shared by the original
// mulch and masonry shaders. WebGL samples the centre of the first texel at
// 0.5. Keep the broad weathering on vertices, leaving fine relief to Rust.
function grain(x, y, z, scale, channel = 0) {
  const { data, width } = geologicalNoise.image
  const mask = width - 1
  const u = x * scale - 0.5, v = y * scale - 0.5, w = z * scale - 0.5
  const a = Math.floor(u), b = Math.floor(v), c = Math.floor(w)
  function row(j, k) {
    const start = ((k & mask) * width + (j & mask)) * width * 2 + channel
    return lerp(data[start + (a & mask) * 2], data[start + ((a + 1) & mask) * 2], u - a)
  }
  return lerp(lerp(row(b, c), row(b + 1, c), v - b),
    lerp(row(b, c + 1), row(b + 1, c + 1), v - b), w - c) / 255
}

// The arch profile is in stone coordinates. Project onto the surveyed
// channel separately so a flood stain stays level across sloping courses.
// A tile only needs the few segments within reach of the bank.
function waterLine(creeks) {
  const segments = []
  for (const { l, v, w } of creeks) {
    for (let i = 1; i < l.length; i++) {
      const [x, z] = l[i - 1], [u, r] = l[i]
      const dx = u - x, dz = r - z, dd = dx * dx + dz * dz
      if (dd > 0) segments.push({ x, z, dx, dz, dd, w, a: v[i - 1], b: v[i] })
    }
  }
  const cells = new Map()
  return (x, z) => {
    const i = Math.floor(x / 4), j = Math.floor(z / 4), key = i + ',' + j
    if (!cells.has(key)) cells.set(key, segments.filter(s =>
      Math.abs(s.x + s.dx * 0.5 - (i * 4 + 2)) <= 3 + s.w + Math.abs(s.dx) * 0.5 &&
      Math.abs(s.z + s.dz * 0.5 - (j * 4 + 2)) <= 3 + s.w + Math.abs(s.dz) * 0.5))
    let best = 1, level = -Infinity
    for (const s of cells.get(key)) {
      const dx = x - s.x, dz = z - s.z
      const t = clamp((dx * s.dx + dz * s.dz) / s.dd)
      const bank = Math.hypot(dx - t * s.dx, dz - t * s.dz) - s.w
      if (bank < best) {
        best = bank
        level = lerp(s.a, s.b, t) - 0.5 * soft(0, 1, bank)
      }
    }
    return level
  }
}

function finishSurface(mesh, water) {
  const name = mesh.material.name
  if (name !== 'riverstone' && name !== 'barkchips') return
  const { position, normal, exposure, color } = mesh.geometry.attributes
  for (let i = 0; i < position.count; i++) {
    const x = position.getX(i), y = position.getY(i), z = position.getZ(i)
    if (name === 'barkchips') {
      // Match the downward displacement of the shoulder under the ledges.
      const bank = 1 - soft(0.81, 0.985, Math.abs(normal.getY(i)))
      position.setY(i, y - (0.009 + 0.048 * bank) * (0.52 + grain(x, y, z, 7.6)))
      continue
    }
    // The builder already shaded the recessed mortar, lips and chipped
    // corners. Preserve those values through the stain, even in the shade.
    const s = exposure.getX(i), across = exposure.getY(i)
    const above = exposure.getZ(i), below = exposure.getW(i), up = normal.getY(i)
    const mottling = grain(x, y, z, 4.71), bleed = grain(x, y, z, 4.71, 1)
    const patina = grain(x, y, z, 2.25, 1)
    const base = soft(2.07, 3.46, Math.abs(s))
    const soffit = soft(0.15, -0.76, up) * soft(0.08, 0, above)
    const face = 1 - soft(0.2, 0.88, Math.abs(up))
    const channel = s + 1.36 * Math.sign(across) + 0.065 * (bleed - 0.5)
    const runoff = 0.68 * vnoise(channel * 12.14, y * 1.81) + 0.32 * grain(x, y * 0.19, z, 9.3)
    const streak = face * soft(0.45, 0.79, runoff - 0.18 * below)
    const drip = soft(0.071, 0.087, below) * soft(0.263, 0.091, below + 0.17 * (bleed - 0.5))
    const bleach = soft(0.02, 0.71, up) * soft(0.068, 0, below)
    // Water rises through porous stone. Keep residual splash and runoff
    // separate from the renderer's changing film of water and rain.
    const rise = 0.189 * (mottling - 0.5) + 0.073 * (bleed - 0.5)
    const height = y - water(x, z) - rise
    const mark = soft(0.38, 0.055, height)
    const damp = Math.max(mark, 0.77 * soft(0.336, -0.018, above - rise))
    const colony = 0.31 * mottling + 0.24 * bleed + 0.45 * grain(x, y * 1.8, z, 6.1, 1)
    const moss = 0.75 * soft(0.62, 0.81, 1 - colony + 0.214 * damp + 0.104 * streak
      + 0.093 * base + 0.11 * (patina - 0.5)) * soft(-0.11, 0.025, height) * (1 - 0.72 * soffit)
    const light = Math.max(0.48, 1 - 0.18 * damp - 0.12 * base - 0.17 * streak - 0.18 * soffit)
      * (1 - 0.23 * drip - 0.118 * patina)
    const iron = soft(0.33, 0.72, bleed) * streak
    const tint = (c, mineral, pale, green) => {
      const rock = c * light * (1 - mineral * iron) + pale * bleach
      return lerp(rock, Math.min(rock, green), moss)
    }
    color.setXYZ(i,
      tint(color.getX(i), 0.05, 0.076, 0.040),
      tint(color.getY(i), 0.18, 0.073, 0.056),
      tint(color.getZ(i), 0.31, 0.065, 0.013))
  }
}

// A shared rock keeps its own signed bedding and crossing fractures.
// Filter them to the vertex spacing to avoid isolated black triangles.
// Dimensions are representative half-extents of this shape in metres.
function stoneTint(geometry, entries) {
  const { rockJoint: joint, position, normal } = geometry.attributes
  const size = new Vector3(), dims = new Vector3()
  for (const item of entries) size.add(dims.setFromMatrixScale(item.transform))
  size.divideScalar(entries.length)
  const color = new BufferAttribute(new Float32Array(joint.count * 3), 3)
  const pixel = size.y * (geometry.userData.cut ? 0.062 : 0.11)
  const fault = (d, width) => soft(width + pixel, 0.25 * width, Math.abs(d)) * width / (width + 0.57 * pixel)
  for (let i = 0; i < joint.count; i++) {
    const u = position.getX(i), v = position.getY(i), w = position.getZ(i)
    const x = u * size.x + 7.31 * size.z
    const y = v * size.y + 7.31 * size.x
    const z = w * size.z + 7.31 * size.y
    const seam = joint.getX(i), hollow = joint.getZ(i), wear = joint.getW(i)
    const crossScale = lerp(size.x, size.z, soft(0.53, 0.89, Math.abs(u)))
    const plane = seam * size.y + 0.024 * (grain(x, y, z, 7.47) - 0.5)
    const cross = joint.getY(i) * crossScale + 0.024 * (grain(x, y, z, 7.47, 1) - 0.5)
    const bed = fault(plane, 0.009 + 0.006 * wear) * (0.21 + 0.79 * wear)
    const split = fault(cross, 0.015) * soft(-0.39, 0.03, seam) * soft(0.06, 0.49, hollow)
    const cavity = Math.min(0.59, 0.34 * hollow + 0.47 * Math.max(bed, split))
    const lip = soft(0, 0.026, plane) * soft(0.084, 0.026, plane) * wear
    const open = soft(-0.78, 0.37, v)
    const top = soft(0.17, 0.86, normal.getY(i))
    const iron = grain(x, y, z, 2.37) - 0.5
    const light = (1 - cavity) * (0.83 + 0.11 * open + 0.06 * top + 0.06 * lip)
    color.setXYZ(i, light * (1 + 0.21 * iron), light * (1 + 0.08 * iron), light * (1 - 0.07 * iron))
  }
  geometry.setAttribute('color', color)
}

// Position-dependent mineral and flood stains distinguish successive
// copies without expanding a single instance. Leave the exact waterline
// to the world-space wetness in the renderer.
function bankTint(item) {
  const { x, y, z } = item.at
  const wash = grain(x, y * 0.22, z, 2.37, 1)
  const damp = soft(0.38, 0.01, y - item.level - 0.091 * (wash - 0.5))
  const iron = grain(x, y, z, 2.37) - 0.5
  const tint = item.colour.clone()
  tint.r *= 1 + 0.24 * iron - 0.105 * damp
  tint.g *= 1 + 0.11 * iron - 0.045 * damp
  tint.b *= 1 - 0.09 * iron - 0.093 * damp
  return tint
}

// The viewer buffers contain at most a camera's worth of instances split
// across several LODs. Fill a single prototype per shape with every seeded
// placement, including plants near the entrance, clubhouse and first tee.
function instances(group, name, source, entries) {
  if (!entries.length) return
  const geometry = source.geometry
  const material = source.material.clone()
  const mesh = new InstancedMesh(geometry, material, entries.length)
  mesh.name = material.name = name
  mesh.castShadow = source.castShadow
  mesh.receiveShadow = source.receiveShadow
  const { bankLevel, habit } = geometry.attributes
  if (bankLevel) {
    stoneTint(geometry, entries)
    material.vertexColors = true
  }
  entries.forEach((item, i) => {
    mesh.setMatrixAt(i, item.transform ?? item.matrix)
    mesh.setColorAt(i, bankLevel ? bankTint(item) : item.colour ?? item.tint)
    if (bankLevel) bankLevel.setX(i, item.level)
    if (habit) item.habit.toArray(habit.array, i * 4)
  })
  group.add(mesh)
}

export function generateStone(W) {
  if (!W.crossings) throw new Error('Run dress with stoneExtraction enabled before generating stone')
  if (W.crossings.layers) return W.crossings.layers
  const { bridges, banks, bankside } = W.crossings
  const water = waterLine(W.ground.creeks)
  for (const mesh of [...bridges.children, ...banks.children]) finishSurface(mesh, water)

  const [stone, tufts, shore, wet] = bankside.children
  const rocks = new Group(), plants = new Group(), shingle = new Group()
  for (const batch of [stone, W.gateStones]) {
    for (const { objects, meshes } of batch.userData.batches) {
      const name = meshes[0].geometry.userData.cut ? 'ledge' : 'cobble'
      instances(rocks, name, meshes[0], objects)
    }
  }
  instances(plants, 'rush', tufts.children[0], tufts.userData.plants)
  instances(plants, 'sedge', wet.children[0], wet.userData.plants.filter(p => !p.vine))
  instances(plants, 'vine', wet.children[2], wet.userData.plants.filter(p => p.vine))
  const groups = [[], [], []]
  for (const item of shore.userData.scatter()) groups[item.type].push(item)
  for (const [i, name] of ['shingle', 'snagged', 'runners'].entries()) {
    instances(shingle, name, shore.children[i], groups[i])
  }
  W.crossings.layers = { bridges, banks, rocks, bank_plants: plants, shingle }
  return W.crossings.layers
}
