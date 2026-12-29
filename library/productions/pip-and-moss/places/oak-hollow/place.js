// Oak Hollow: a small clearing under an old oak, for two of the cast to meet in.
//
// The middle of it is dead flat (characters walk in straight lines over level
// ground), mown short where they walk and long grass beyond. The camera works
// from the south looking north; the sun stands behind its right shoulder.
//
//   Pip  stands at (-0.7, 1.0) facing east and plays `pip_performance`.
//   Moss stands at ( 0.9, 1.0) facing west and plays `moss_performance`.
//   The oak is at (3.2, -2.8), behind them and out of their light: Moss
//   hides behind its trunk, north of it.
//
// A production's `cast.json` gives the same places and facings, and writes its
// walks in these world coordinates.
import { $T, asset, character, copyToPoints, expr, grid, material, merge, params, place, sceneOutput } from "wurld"

const p = params({
  hour: { default: 11.5, min: 0, max: 24, doc: "Local hour of day, late September in the south of England." },
  weather: {
    default: "clear",
    choices: ["clear", "coastal", "mist", "overcast", "golden_hour"],
    doc: "The sky: clear, scattered cloud, mist, overcast or a low evening sun.",
  },
  wind: { default: "4", doc: "Wind speed in metres per second: a number, or keys as `seconds:value`." },
  quality: { default: 0.1, min: 0.02, max: 1, doc: "Share of the hair and fur to grow. 1 is for close-ups." },
  tree_lod: { type: "int", default: 2, min: 0, max: 3, doc: "Level of detail of the oak: 0 hero, 1 mid, 2 far." },
  exposure: { default: 1.2, min: -4, max: 4, doc: "Stops of exposure: the clearing is set for the faces, not the sky." },
  cover: { default: 1, min: 0, max: 2, doc: "Density of the grass. Lower is faster to draw." },
  pip_performance: { default: "", doc: "Pip's performance as JSON, on the place's clock." },
  moss_performance: { default: "", doc: "Moss's performance as JSON, on the place's clock." },
})

// The ground: level for 9 m round the middle, rising into low banks beyond.
export const sheet = grid({ size: [120, 0, 120], columns: 120, rows: 120 })
export const shaped = sheet
  .wrangle({
    code: "d = distance(@P, vec3(0, @P.y, 0)); bank = smoothstep(9, 34, d); @P.y = bank * (0.6 + 3.2 * (fbm(@P * 0.035 + vec3(3, 0, 8), 3) * 0.5 + 0.5)); n1 = fbm(@P * 0.09, 3) * 0.5 + 0.5; n2 = fbm(@P * 0.6 + vec3(40, 0, 7), 3) * 0.5 + 0.5; grass = lerp(vec3(0.10, 0.16, 0.035), vec3(0.2, 0.24, 0.06), n1); earth = lerp(vec3(0.11, 0.08, 0.045), vec3(0.2, 0.15, 0.08), n2); under = smoothstep(3.2, 0.8, distance(@P, vec3(3.2, @P.y, -2.8))); @Cd = lerp(grass, earth, max(under * 0.85, smoothstep(0.62, 0.9, n2) * 0.35));",
  })
  .note("Flat where the acting happens, banks further out to close the horizon; bare earth under the oak.")
export const soil = material({
  name: "oak-hollow/ground",
  base_color: [1, 1, 1],
  roughness: 0.95,
  pattern: "noise",
  pattern_space: "world",
  pattern_scale: 0.3,
  pattern_color: [0.62, 0.6, 0.55],
  pattern_bump: 0.03,
})
export const ground = shaped.materialAssign({ material: soil })

// Grass: mown where the cast walks, a meadow with flowers round it.
export const lawn_sheet = grid({ size: [16, 0, 12], columns: 32, rows: 24 })
  .transform({ translate: [0, 0.002, 0] })
  .wrangle({ code: "@keep = smoothstep(0.9, 2.0, distance(@P, vec3(3.2, @P.y, -2.8)));" })
export const lawn = lawn_sheet.groundCover({ kind: "turf", density: expr`0.9 * ${p.cover}`, mask: "keep", lod: 1, seed: 3, tint: [0.9, 1, 0.8] })
export const meadow_sheet = grid({ size: [56, 0, 56], columns: 56, rows: 56 })
  .wrangle({
    code: "d = distance(@P, vec3(0, @P.y, 0)); bank = smoothstep(9, 34, d); @P.y = bank * (0.6 + 3.2 * (fbm(@P * 0.035 + vec3(3, 0, 8), 3) * 0.5 + 0.5)); inside = abs(@P.x) < 8.4 && abs(@P.z) < 6.4; @keep = inside ? 0 : smoothstep(2.2, 4.2, distance(@P, vec3(3.2, @P.y, -2.8)));",
  })
  .note("The same banks as the ground, and a hole where the lawn is.")
export const meadow = meadow_sheet.groundCover({
  kind: "meadow",
  density: expr`0.55 * ${p.cover}`,
  height: 0.3,
  flowers: 0.09,
  patchiness: 0.25,
  mask: "keep",
  lod: 1,
  limit: 160000,
  seed: 5,
})
export const grass = merge([lawn, meadow]).wind({ speed: p.wind, direction: "70", gustiness: "0.7", gust_size: 9 })

// The oak, and its leaves in the wind.
export const oak = asset("plant/english-oak", { age: 48, lod: p.tree_lod, seed: 4 })
  .transform({ translate: [3.2, 0, -2.8], rotate: [0, 40, 0] })
  .wind({ speed: p.wind, direction: "70", gustiness: "0.7", turbulence: "0.6", gust_size: 9 })

// Trees on the banks, far enough to be cheap.
export const far_oak = asset("plant/english-oak", { age: 45, lod: 3, seed: expr`$ITER + 7` }).foreach({ count: 3, mode: "pack" })
export const far_birch = asset("plant/silver-birch", { lod: 3, seed: expr`$ITER + 2` }).foreach({ count: 2, mode: "pack" })
export const far_spots = shaped
  .scatter({ count: 520, seed: 21 })
  .wrangle({
    code: "d = distance(@P, vec3(0, @P.y, 0)); i@variant = floor(rand(@id) * 5); open = @P.z > -16 || @P.x > 26; @pscale = (d > 24 && d < 58 && !open) ? 0.8 + 0.5 * rand(@id, 1) : 0; @Cd = lerp(vec3(0.8, 0.86, 0.75), vec3(1.1, 1.05, 0.9), rand(@id, 2));",
  })
  .note("Woodland from 24 m out, behind the action only: trees to the south or east would shade the clearing.")
export const woods = copyToPoints({ geometry: [far_oak, far_birch], points: far_spots, random_yaw: true })
  .note("Too far for their movement to show, so they stand still and cost nothing per frame.")

// A few stones and ferns at the foot of the oak.
export const stone = asset("rock/boulder", { seed: 3 })
export const stone_spots = grid({ size: [1, 0, 1], columns: 2, rows: 2 })
  .wrangle({
    code: "k = @ptnum; @P = k == 0 ? vec3(4.6, 0.05, -1.6) : k == 1 ? vec3(5.3, 0, -2.4) : k == 2 ? vec3(1.2, 0, -4.6) : vec3(-5.5, 0.02, -2.6); @pscale = k == 0 ? 0.55 : k == 1 ? 0.3 : k == 2 ? 0.4 : 0.7;",
  })
export const stones = stone.copyToPoints({ points: stone_spots, random_yaw: true })
export const fern = asset("plant/fern", { lod: 1, seed: expr`$ITER` }).foreach({ count: 3, mode: "pack" })
export const fern_spots = grid({ size: [1, 0, 1], columns: 3, rows: 2 })
  .wrangle({
    code: "k = @ptnum; @P = k == 0 ? vec3(4.3, 0, -3.4) : k == 1 ? vec3(4.9, 0, -2.0) : k == 2 ? vec3(6.4, 0, -3.6) : k == 3 ? vec3(4.6, 0, -4.8) : k == 4 ? vec3(-5.0, 0, -3.2) : vec3(-2.6, 0, -5.4); i@variant = k % 3; @pscale = 0.7 + 0.12 * k;",
  })
export const ferns = fern.copyToPoints({ points: fern_spots, random_yaw: true }).wind({ speed: p.wind, direction: "70", gust_size: 9 })

// The cast. A character faces +Z; turning it about Y by 180 - bearing faces it along a compass bearing.
export const pip = character({ who: "pip", quality: p.quality, origin: "feet", performance: p.pip_performance, time: $T, motion: false })
  .transform({ rotate: [0, 90, 0], translate: [-0.7, 0, 1.0] })
  .subject({ name: "pip" })
export const moss = character({ who: "moss", quality: p.quality, origin: "feet", performance: p.moss_performance, time: $T, motion: false })
  .transform({ rotate: [0, -90, 0], translate: [0.9, 0, 1.0] })
  .subject({ name: "moss" })
export const both = merge([pip, moss]).subject({ name: "both" }).note("Both of them, for two-shots.")

export const set = sceneOutput({ geometry: [ground, grass, oak, woods, stones, ferns, both] })
export const sky = set.sceneEnvironment({
  weather: p.weather,
  hour: p.hour,
  latitude: 51.4,
  longitude: -1.3,
  month: 9,
  day: 24,
  utc_offset: 1,
  exposure: p.exposure,
  seed: 3,
})
export const view = sky.sceneCamera({ name: "main", position: [-1.5, 1.1, 11.5], target: [0.8, 1.3, 0], fov: 32 })
export const high = view.sceneCamera({ name: "wide", position: [-7, 2.2, 15], target: [1.5, 2.6, -1], fov: 38 })

export default place({
  id: "oak-hollow",
  name: "Oak Hollow",
  category: "film set",
  tags: ["clearing", "oak", "meadow", "characters", "flat"],
  licence: "CC0-1.0",
  author: "WURLD",
  source: "Invented for the film Pip and Moss.",
  description:
    "A level clearing under an old oak on a September morning, ringed by low wooded banks: a set for Pip and Moss, who stand on mown grass facing each other and take their acting from the parameters `pip_performance` and `moss_performance`.",
  params: p,
  output: high,
})
