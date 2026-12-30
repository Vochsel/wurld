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
      // Run the seeded cast and the stationary branches at the authored
      // tee, pin and veranda sites. The graph plays its own captures.
      // Walkers take their equipment with them, so skip moving roots.
      if (id === join(engine, 'golf.js')) {
        const section = (from, to) => {
          const a = code.indexOf(from), b = code.indexOf(to)
          if (a < 0 || b <= a || a !== code.lastIndexOf(from) || b !== code.lastIndexOf(to))
            this.error('Missing unique golf section ' + from + ' to ' + to)
          return code.slice(a, b)
        }
        // Keep the random draws for the entire cast, including walkers.
        // Each group advances the sequence used by the next bag.
        return [
          section('import * as THREE', '  const contact = shades('),
          section('  const BAG = [', '  const walkers = all.filter('),
          section('  function puttingLine(', '  // The close lens follows'),
          `  const sites = []
  W.actorSites = []
  function actor(p, x, z, yaw, extra) {
    W.actorSites.push({ hole: p.hole, group: p.do, i: p.i, x, z, yaw, size: p.look.size, ...extra })
  }
  function cart(p, x, z, yaw) {
    const pull = p.do === 'swing' && !p.i
    sites.push({ x, z, yaw, pull, colour: pull ? 0x233552 : BAG[p.bag] })
  }
  function watch(p, x, z, bx, bz) {`,
          section('    const a = facing(bx - x', '    const eye = base'),
          `    actor(p, x, z, a, { left: (bx - x) * Math.cos(a) < (bz - z) * Math.sin(a) })
  }
  function shot(p, bx, bz, dx, dz, t, dt, putt = false) {
    const chipping = p.do === 'chip'`,
          section('    const scale = p.look.size,', '    const by = y('),
          section('    const yaw = facing(-dz', '    const victory = putt'),
          `    actor(p, x, z, yaw, { dx, dz, line: p.h })
  }
  const time = 0, dt = 0`,
          section('    for (const p of all) {\n      const {', '        crew.draw(p, x, y, z, angle'),
          '        actor(p, x, z, angle, { y })',
          section("      } else if (p.do === 'swing')", "      } else if (p.do === 'walk')"),
          `    }
  }
  return sites
}`,
        ].join('\n')
      }
      // Keep dress in charge of the order of all the plantings and the
      // bridges' deck height function. Split the batches before merging
      // so a second walk of W.scene cannot import these objects twice.
      if (id === join(teven, 'dress.js')) {
        replace('W.crowd = golfers(W, [', 'W.trolleySites = golfers(W, [')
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
