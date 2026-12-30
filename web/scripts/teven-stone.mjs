// Run through the survey compiler only. Explore installs the same rock
// weathering before dress builds the ledges and samples their triangles.
import '../src/explore/stone.js'
import { BufferAttribute, Group, InstancedMesh } from 'three'
import { lerp, soft } from '../../legacy/src/engine/shared.js'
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

function finishSurface(mesh) {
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
    const mottling = grain(x, y, z, 4.71)
    const patina = grain(x, y, z, 2.25, 1)
    const below = exposure.getW(i)
    const damp = 1 - soft(-0.018, 0.336, exposure.getZ(i) - 0.189 * (mottling - 0.5))
    const base = soft(2.07, 3.46, Math.abs(exposure.getX(i)))
    const drip = soft(0.071, 0.087, below) * (1 - soft(0.091, 0.263, below + 0.17 * (mottling - 0.5)))
    const bleach = soft(0.02, 0.71, normal.getY(i)) * (1 - soft(0, 0.068, below))
    const moss = 0.91 * soft(0.642, 0.74,
      0.5 + 0.31 * (0.5 - mottling) + 0.214 * damp + 0.093 * base + 0.11 * (patina - 0.5))
    const light = (1 - 0.24 * damp - 0.16 * base) * (1 - 0.286 * drip - 0.128 * patina)
    color.setXYZ(i,
      lerp(color.getX(i) * light + 0.076 * bleach, 0.040, moss),
      lerp(color.getY(i) * light + 0.073 * bleach, 0.056, moss),
      lerp(color.getZ(i) * light + 0.065 * bleach, 0.010, moss))
  }
}

function stoneTint(geometry) {
  const joint = geometry.attributes.rockJoint
  const color = new BufferAttribute(new Float32Array(joint.count * 3), 3)
  for (let i = 0; i < joint.count; i++) {
    const light = 1 - 0.4 * joint.getZ(i)
    color.setXYZ(i, light, light, light)
  }
  geometry.setAttribute('color', color)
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
    stoneTint(geometry)
    material.vertexColors = true
  }
  entries.forEach((item, i) => {
    mesh.setMatrixAt(i, item.transform ?? item.matrix)
    mesh.setColorAt(i, item.colour ?? item.tint)
    if (bankLevel) bankLevel.setX(i, item.level)
    if (habit) item.habit.toArray(habit.array, i * 4)
  })
  group.add(mesh)
}

export function generateStone(W) {
  if (!W.crossings) throw new Error('Run dress with stoneExtraction enabled before generating stone')
  if (W.crossings.layers) return W.crossings.layers
  const { bridges, banks, bankside } = W.crossings
  for (const mesh of [...bridges.children, ...banks.children]) finishSurface(mesh)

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
