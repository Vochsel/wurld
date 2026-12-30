import { join } from 'node:path'

// Extraction only. Expose the seeded placements before per-camera thinning
// and before the small GPU buffers for close detail cap a frame's contents.
export function stoneExtraction(source) {
  const engine = join(source, 'src/engine')
  const teven = join(source, 'worlds/teven')
  const modules = new Map([
    [join(engine, 'plants/tussocks.js'), 'group.userData.plants = entries'],
    [join(engine, 'plants/waterplants.js'), 'group.userData.plants = patches'],
    [join(engine, 'water/shore.js'), `group.userData.scatter = function* () {
    for (const [key, tile] of index)
      yield* scatter(ground, tile.rocks, seed ^ Math.imul(key, 29495))
  }`],
  ])
  return {
    name: 'wurld-stone-extraction',
    transform(code, id) {
      const replace = (at, next) => {
        if (code.split(at).length !== 2) this.error('Missing unique stone extraction hook in ' + id)
        code = code.replace(at, () => next)
      }
      if (id === join(engine, 'build.js')) {
        const mesh = 'const m = new THREE.Mesh(mergeGeometries(l), surfaces[k])'
        replace(mesh, mesh + '\n        m.name = m.material.name = k')
        return code
      }
      // Keep dress in charge of the order of all the plantings and the
      // bridges' deck height function. Split the batches before merging
      // so a second walk of W.scene cannot import these objects twice.
      if (id === join(teven, 'dress.js')) {
        replace('const deckY = crossing(B, ground)', `const deck = builder(), bank = builder()
  const deckY = crossing(deck, ground)`)
        replace('bridgeBanks(B, ground, plantings)', 'bridgeBanks(bank, ground, plantings)')
        replace('scene.add(powerSpan(', 'scene.add(W.wires = powerSpan(')
        replace('scene.add(B.done())', 'W.structures = B.done()\n  scene.add(W.structures)')
        replace('scene.add(bankside)', 'W.crossings = { bridges: deck.done(), banks: bank.done(), bankside }')
        // Populate the car uniforms once without a camera. Keep the same
        // paint, slope and yaw, omitting the moving traffic on Eltham Road.
        const parked = 'for (const m of at.children) m.castShadow = true'
        replace(parked, parked + `
  fleet.begin()
  for (const c of list) {
    const { x, z, a } = c
    fleet.draw(c, x, T.height(x, z), z, a, {
      on: 0, pitch: tilt(x, z, a), bank: -tilt(x, z, a + Math.PI * 0.5),
    })
  }
  fleet.end()
  W.cars = at`)
        return code
      }
      if (id === join(teven, 'arrival.js')) {
        replace('W.scene.add(stone, masonry.done())', `W.gateStones = stone
  W.gate = masonry.done()
  W.scene.add(W.gate)`)
        return code
      }
      if (id === join(teven, 'club.js')) {
        replace('W.scene.add(small, walls)', 'W.clubhouse = [small, walls]\n  W.scene.add(...W.clubhouse)')
        return code
      }
      if (id === join(teven, 'glazing.js')) {
        replace('W.scene.add(glass, sky)', `W.glazing = glass
  glass.material.name = 'glass'
  W.scene.add(glass, sky)`)
        return code
      }
      const expose = modules.get(id)
      if (!expose) return
      const at = 'group.userData.prepareFilm = (poses)'
      replace(at, expose + '\n  ' + at)
      return code
    },
  }
}
