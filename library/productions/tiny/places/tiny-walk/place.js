// Tiny Walk: a figure walking east across a small sand flat. The smallest place
// with a subject, for testing the pipeline. `place.json` is this script, compiled.
import { curve, expr, grid, material, asset, params, place, skeletonHumanoid } from "wurld"

const p = params({
  hour: { default: 9, min: 0, max: 24, doc: "Local hour of day. Sets the height of the sun." },
  weather: { choices: ["clear", "overcast"], doc: "Overcast dims the sun and thickens the haze." },
})

export const sand = material({ name: "tiny-walk/sand", base_color: [0.62, 0.55, 0.42], roughness: 0.95 })
export const flat = grid({ size: [40, 0, 40], columns: 24, rows: 24 })
export const ground = flat.materialAssign({ material: sand })

// A few stones, kept clear of the walker.
export const boulder = asset("rock/boulder", { seed: 2 })
export const spots = ground.scatter({ count: 24, seed: 5 })
export const off_path = spots
  .wrangle({ code: "@pscale = 0.5 + rand(@id); @P.z = @P.z + (@P.z > 0 ? 3 : -3);" })
  .note("Keeps the stones off the walker's path along z = 0.")
export const stones = boulder.copyToPoints({ points: off_path, random_yaw: true })

// The walker: a mannequin on a skeleton, a walk cycle, and a path to follow.
export const bones = skeletonHumanoid()
export const body = bones.mannequin({ top: [0.7, 0.2, 0.15] })
export const walk = bones.clipProcedural()
export const path = curve({ points: "-8 0, 14 0" })
export const walking = body.characterOnPath({ skeleton: bones, clip: walk, path, ground })
// Stories and cameras find the walker by this name.
export const walker = walking.subject({ name: "walker" })

export default place({
  id: "tiny-walk",
  name: "Tiny Walk",
  category: "example",
  tags: ["example", "test", "character"],
  licence: "CC0-1.0",
  author: "WURLD",
  source: "Invented.",
  description:
    "A small sand flat with a few boulders and a figure walking east across it: the smallest place with a subject, for testing the pipeline.",
  params: p,
  scene: [ground, stones, walker],
  environment: {
    sun_azimuth: expr`${p.hour} * 15`,
    sun_elevation: expr`max(2, 62 - abs(${p.hour} - 12) * 9)`,
    sun_intensity: expr`${p.weather} == "overcast" ? 0.15 : 1`,
    camera_position: [0, 1.6, 12],
    camera_target: [0, 1, 0],
  },
})
