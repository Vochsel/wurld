// Pebble Flat: the smallest complete place, written as code.
//
// The script builds a graph; `place.json` beside it is that graph, compiled
// (`wurld build`). Look at it with:
//   wurld render library/places/pebble-flat/place.js -o /tmp/flat.png --size 320x180 --samples 8
import { $ITER, asset, expr, grid, material, params, place } from "wurld"

const p = params({
  hour: { default: 8, min: 0, max: 24, doc: "Local hour of day. Sets the height of the sun." },
  weather: { choices: ["clear", "overcast"], doc: "Overcast dims the sun and thickens the haze." },
  stones: { type: "int", default: 400, min: 0, max: 20000, doc: "Number of boulders." },
})
const overcast = expr`${p.weather} == "overcast"`

// The ground: a grid pushed into low dunes, with sand on it.
export const sand = material({
  name: "pebble-flat/sand",
  base_color: [0.62, 0.55, 0.42],
  roughness: 0.95,
  pattern: "noise",
  pattern_space: "world",
  pattern_scale: 0.7,
  pattern_color: [0.5, 0.43, 0.32],
})
export const flat = grid({ size: [80, 0, 80], columns: 80, rows: 80 })
export const dunes = flat.noiseDisplace({ amplitude: 0.6, frequency: 0.06, octaves: 3, direction: "up", seed: 3 })
export const ground = dunes.materialAssign({ material: sand })

// Five boulders, each cooked once, then instanced on scattered points.
export const boulder = asset("rock/boulder", { seed: $ITER, lumpiness: expr`0.12 + 0.04 * ${$ITER}` })
  .note("Cooked once per iteration of `variants`, with a different seed each time.")
export const variants = boulder.foreach({ count: 5, mode: "pack" })
export const spots = ground.scatter({ count: p.stones, seed: 7 })
export const sized = spots
  .wrangle({
    code: "r = rand(@id); @pscale = 0.25 + 1.6 * r * r * r; @Cd = lerp(vec3(0.8, 0.76, 0.7), vec3(1.05, 1, 0.96), rand(@id, 1));",
  })
  .note("Mostly small stones and a few large ones, each with its own tint.")
export const stones = variants.copyToPoints({ points: sized, random_yaw: true })

export default place({
  id: "pebble-flat",
  name: "Pebble Flat",
  category: "example",
  tags: ["example", "rocks", "plain"],
  licence: "CC0-1.0",
  author: "WURLD",
  source: "Invented.",
  description:
    "A rolling sand flat strewn with boulders: the smallest complete place. It shows an asset varied in a loop, instanced by scattering, and a scene output.",
  params: p,
  // A list of geometry makes the scene; `environment` is its sun, sky and main camera.
  scene: [ground, stones],
  environment: {
    sun_azimuth: expr`${p.hour} * 15`,
    sun_elevation: expr`max(2, 62 - abs(${p.hour} - 12) * 9)`,
    sun_intensity: expr`${overcast} ? 0.15 : 1`,
    turbidity: expr`${overcast} ? 9 : 3`,
    camera_position: [0, 1.6, 14],
    camera_target: [0, 0.5, 0],
    fov: 40,
    fstop: 4,
  },
  stories: ["morning.story.json"],
})
