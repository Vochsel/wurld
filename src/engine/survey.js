// Both fully generated worlds and measured sites expose the same local grids.
// Coordinates are in metres. Grid samples lie at cell centres, north first.
import { dice } from './shared.js'
import { indexSurvey } from './geo.js'

export function proceduralSurvey({
  id,
  name,
  lat = 0,
  lng = 0,
  seed = 1,
  features = [],
  elevation = () => 0,
  canopy = () => 0,
  cover,
  spacing = 6,
  near = 1600,
  far = 9600,
}) {
  if (!id || !Number.isFinite(spacing) || spacing <= 0 || near < 1600 || far < near) {
    throw new Error('A generated survey needs an id, positive spacing and a near span of at least 1600 m.')
  }
  const rng = dice(seed)
  function grid(span, n, sample) {
    const data = new Float32Array(n * n)
    for (let j = 0; j < n; j++)
      for (let i = 0; i < n; i++) {
        const x = ((i + 0.5) / n - 0.5) * span,
          z = ((j + 0.5) / n - 0.5) * span
        data[j * n + i] = sample(x, z)
      }
    return { span, shape: [n, n], scale: 1, type: 'float32', data }
  }
  const peaks = []
  for (let j = -near / 2; j < near / 2; j += spacing)
    for (let i = -near / 2; i < near / 2; i += spacing) {
      const x = i + spacing * rng(),
        z = j + spacing * rng(),
        h = canopy(x, z)
      if (h > 2.2 && rng() < Math.min(1, h / 8)) peaks.push(x, z, h, h * (0.31 + 0.29 * rng()))
    }
  const veil = grid(far, 512, canopy)
  const parts = {
    near: grid(near, 400, elevation),
    far: grid(far, 512, elevation),
    canopy: veil,
    cover: cover ? grid(far, 512, cover) : { ...veil, data: veil.data.map((h) => (h > 3 ? 10 : 30)) },
    trees: { type: 'float32', shape: [peaks.length / 4, 4], data: new Float32Array(peaks), scale: 1 },
  }
  return indexSurvey({ id, name: name || id, lat, lng, parts, features })
}

// The empty plan is valid. A world only supplies the layers it uses.
export function landscape(spec = {}) {
  return {
    roads: [],
    paths: [],
    creeks: [],
    ponds: [],
    pads: [],
    beds: [],
    trees: [],
    roofs: [],
    greens: [],
    fairways: [],
    bunkers: [],
    tees: [],
    holes: [],
    lawn: () => 0,
    mow: () => [1, 0],
    kinds: (x, z, h, r) => (h < 5 ? 'bush' : r < 0.27 ? 'gum' : r < 0.55 ? 'rain' : 'camphor'),
    ...spec,
    start: { day: '2026-12-28', offset: 0, hour: 8, ...spec.start },
  }
}
