// Cross-check the browser's live placement buffers against the archive
// consumed by Rust. A Node-only regeneration cannot catch a different
// default seed or a missing browser setup step.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { inflateSync } from 'node:zlib'

const folder = new URL('../../library/places/teven/', import.meta.url)

export async function compareSurvey(page) {
  const { nodes } = JSON.parse(readFileSync(new URL('place.json', folder)))
  const grade = readFileSync(new URL('survey/terrain.bin', folder))
  const size = grade.readUInt32LE(4)
  const treeData = readFileSync(new URL('survey/stands.bin', folder))
  const data = {
    trees: treeData,
    ground: inflateSync(grade.subarray(12)),
    creeks: readFileSync(new URL('survey/channels.bin', folder)),
  }
  assert.equal(data.ground.byteLength, 19 * size * size)
  // Fulfil locally even when exercising a remote deployment.
  await page.route('**/__survey/*', route => route.fulfill({
    contentType: 'application/octet-stream',
    body: data[new URL(route.request().url()).pathname.split('/').at(-1)],
  }))
  const cameras = Object.values(nodes).filter(n => n.type === 'scene_camera').map(n => n.params)
  const forms = nodes.trees.inputs.geometry
  const flowering = forms.indexOf('tree_in_flower')
  const stock = forms.indexOf(nodes.tree_in_flower.inputs.in[0])
  const frame = nodes[nodes.tree_in_flower.inputs.in[1]]
  assert.equal(frame.inputs.in, 'summer_flowers')
  assert.ok(flowering >= 0 && stock >= 0 && flowering !== stock)
  const result = await page.evaluate(async ({ cameras, size, flowering, stock, local }) => {
    const { W, views } = window
    const list = W.trees.list
    // The live summer flush is a second layer on one stock tree. Rust
    // merges the same two geometries before placement to share wind.
    const flush = W.trees.group.children.filter(tree => tree.children.some(c => c.isLOD))
    if (flush.length !== 1) throw new Error('Expected one flowering crown')
    const { x: bx, z: bz } = flush[0].position
    const bridge = list.findLastIndex(t => t[0] === bx && t[2] === bz)
    if (bridge < 0 || list[bridge][7] !== stock) throw new Error('Incorrect flowering tree form')
    const bytes = new DataView(await (await fetch('/__survey/trees')).arrayBuffer())
    let trees = 0, heights = 0, poses = 0, masks = 0, channels = 0
    const source = [15, 19, 19, 22, 8.9, 2.3, 4, 13, 7, 7].map(Math.fround)
    for (let i = 0; i < list.length && i < bytes.getUint32(4, true); i++) {
      const [x, y, z, h, yaw, width, hue, form] = list[i]
      const values = [x, y, z, Math.fround(h) / source[form >> 1], yaw, width, hue]
      const offset = 8 + 32 * i
      if (i === bridge) {
        const [rx, ry, rz] = local.scale
        if (Math.abs(ry * values[3] - 1) > 1e-6 || Math.abs(rx * width * values[3] - 1) > 1e-6 ||
            rx !== rz || Math.abs(local.rotate[1] * Math.PI / 180 + yaw) > 1e-6)
          throw new Error('The flower heads moved relative to the branches')
      }
      if ((i === bridge ? flowering : form) === bytes.getUint32(offset + 28, true) &&
          values.every((v, j) => Math.fround(v) === bytes.getFloat32(offset + 4 * j, true))) trees++
    }
    const grid = new DataView(await (await fetch('/__survey/ground')).arrayBuffer())
    const { dist, mown, canopy, uniforms } = W.ground
    const map = uniforms.uSward.value.image
    // Sample the live maintenance texture at each metre. Test the shader's
    // bilinear footprint separately from the compiler's sampling function.
    const texel = (x, z, channel) => {
      if (Math.max(Math.abs(x), Math.abs(z)) >= 383) return channel === 2 ? 0 : 128
      // Multiply by the exact texels/metre first. A round trip through
      // normalised UV can round half-byte ties down at a cell boundary.
      const u = x * (map.width / 768) + (map.width - 1) / 2
      const v = z * (map.height / 768) + (map.height - 1) / 2
      let value = 0
      for (let j = Math.floor(v); j <= Math.ceil(v); j++) {
        for (let k = Math.floor(u); k <= Math.ceil(u); k++) {
          value += (1 - Math.abs(u - k)) * (1 - Math.abs(v - j)) * map.data[4 * (j * map.width + k) + channel]
        }
      }
      return Math.round(value)
    }
    const inside = d => {
      const x = Math.max(0, Math.min(1, .5 - d))
      return Math.round(255 * x * x * (3 - 2 * x))
    }
    for (let i = 0; i < size * size; i++) {
      const x = i % size + .5 - size / 2
      const z = Math.floor(i / size) + .5 - size / 2
      if (Math.fround(W.ground.height(x, z)) === grid.getFloat32(4 * i, true)) heights++
      const fairway = mown(x, z), green = dist.green(x, z), water = dist.water(x, z)
      const layers = [
        fairway, fairway - 2.45, dist.road(x, z), dist.path(x, z), dist.tee(x, z), green, green - 1.33,
        dist.bunker(x, z), water, water - .94, dist.bed(x, z),
      ].map(inside)
      layers.push(texel(x, z, 2), texel(x, z, 0), texel(x, z, 1), Math.round(canopy(x, z) * 5))
      for (let l = 0; l < layers.length; l++) {
        const value = grid.getUint8((4 + l) * size * size + i)
        if (value !== layers[l]) throw new Error(`Layer ${l} at (${x}, ${z}) has ${value}, expected ${layers[l]}`)
        masks++
      }
    }
    const rivers = new DataView(await (await fetch('/__survey/creeks')).arrayBuffer())
    let offset = 4
    for (const { main, w, l, v } of W.ground.creeks) {
      if (Number(!!main) !== rivers.getUint32(offset, true) ||
          Math.fround(2 * w) !== rivers.getFloat32(offset + 4, true) ||
          l.length !== rivers.getUint32(offset + 8, true)) throw new Error('Channel header at ' + offset)
      offset += 12
      for (const [i, [x, z]] of l.entries()) {
        for (const value of [x, v[i], z]) {
          if (Math.fround(value) !== rivers.getFloat32(offset, true)) throw new Error('Channel sample at ' + offset)
          offset += 4
        }
        channels++
      }
    }
    if (offset !== rivers.byteLength) throw new Error('Extra channel data')
    const names = { main: 'overview', bridge: 'crossing', poinciana: 'canopy', clubhouse: 'club', 'pro-shop': 'shop' }
    for (const camera of cameras) {
      const key = names[camera.name] ?? camera.name.replace('hole-', '')
      const pose = [...views.places, ...views.stops].find(p => p.key === key)?.pose
      if (!pose) continue
      const match = (v, arr) => v.toArray().every((x, i) => Math.fround(x) === arr[i])
      if (match(pose.eye, camera.position) && match(pose.aim, camera.target) && pose.fov === camera.fov) poses++
    }
    return { poses, trees, heights, masks, channels, count: list.length, quality: W.settings.quality, seed: W.settings.seed }
  }, { cameras, size, flowering, stock, local: frame.params })
  console.log('Teven survey', result)
  assert.equal(result.count, treeData.readUInt32LE(4))
  assert.equal(result.trees, result.count)
  assert.equal(result.poses, cameras.length)
  assert.equal(result.heights, size * size)
  assert.equal(result.masks, size * size * 15)
  assert.ok(result.channels > 0)
}
