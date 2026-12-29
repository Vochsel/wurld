// Landing Oak: one grown oak in a meadow. The landing page runs this script live.
import { asset, expr, grid, groundCover, params, place } from "wurld"

const p = params({
  age: { default: 60, min: 4, max: 90, doc: "Years the oak has grown. The same seed, older, is the same tree." },
  seed: { type: "int", default: 3, min: 0, max: 99, doc: "Another seed is another tree." },
  hour: { default: 10, min: 6, max: 18, doc: "Local hour of day. Moves the sun." },
  wind: { default: "5", doc: "Wind speed in metres per second, or keys such as `0:3 5:14`." },
})
const air = { speed: p.wind, direction: "70", gustiness: "0.6" }

// Simulated year by year: light, vigour, shedding, sag.
const grown = { age: p.age, seed: p.seed, lod: 2 }
export const oak = asset("plant/english-oak", grown).wind(air)

// Grass and wildflowers, leaning with each gust that crosses them.
const grass = { kind: "meadow", size: 84, density: 0.5, lod: 3 }
export const meadow = groundCover(grass).wind(air)

// Plain earth under the grass, out to the horizon.
export const earth = grid({ size: [3000, 0, 3000], columns: 2, rows: 2 })
  .surface({ name: "landing-oak/earth", base_color: [0.3, 0.42, 0.12], roughness: 1, ior: 1 })

export default place({
  id: "landing-oak",
  name: "Landing Oak",
  category: "example",
  tags: ["example", "tree", "meadow", "wind"],
  licence: "CC0-1.0",
  author: "WURLD",
  source: "Invented. The oak is `plant/english-oak`, grown by `tree_grow`.",
  description: "One English oak in a windy meadow under a clear sky: the picture at the top of the landing page.",
  params: p,
  scene: [earth, meadow, oak],
  environment: {
    sun_azimuth: expr`75 + (${p.hour} - 6) * 17.5`,
    sun_elevation: expr`max(4, 58 - abs(${p.hour} - 12) * 9)`,
    camera_position: [10.5, 1.5, 35],
    camera_target: [0, 10, 0],
    fov: 42,
  },
})
