// The same asset builders serve the interactive venues and the tour. Keep
// per-view state (notably the water buffers) separate from the camera driver.
import { finishes } from './finishes.js'
import { ceilingStyle, interiors } from './interiors.js'
import { terrain } from './terrain.js'
import { instances } from './instances.js'
import { ridgeVent, rooftop } from './rooftop.js'
import { immersion } from '../film/immersion.js'
import { reflectionUniforms } from '../film/photography.js'
import { vehicles } from '../film/vehicles.js'
import { handling } from '../film/handling.js'
import { pour } from '../film/service.js'
import { pantry } from '../film/pantry.js'
import { cafe, furnish, design } from '../film/dressing.js'
import { exterior } from '../film/exterior.js'
import { equipment } from '../film/roofs.js'
import { facades, roof } from '../film/facades.js'
import { foliage } from '../film/foliage.js'
import { streetLights } from '../film/streets.js'
import { landscape } from '../film/landscape.js'

export function liveWorld() {
  const batches = instances()
  return {
    interactive: true,
    batches,
    density: .42,
    msaa: 1,
    immersion, reflectionUniforms, vehicles: { ...vehicles, dynamic: true }, handling, pour, pantry,
    cafe, exterior, equipment, facades, roof, rooftop, ridgeVent, foliage,
    design(r, m, z) {
      design(r, m)
      finishes(r, m, z)
      ceilingStyle(r, m, z)
    },
    furnish(k, r, m) {
      furnish(k, r, m)
      interiors(k, r)
    },
    streetLights,
    landscape: (...args) => landscape(...args, terrain(), batches),
  }
}
