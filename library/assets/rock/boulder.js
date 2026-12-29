// Boulder: a rounded block, squashed and displaced by noise.
//
// The script is the source; `boulder.json` beside it is the compiled graph
// (`wurld build`). Look at it with `wurld thumbs rock/boulder -o /tmp/thumbs`.
import { asset, box, expr, material, params } from "wurld"

const p = params({
  size: { default: 1, min: 0.1, max: 10, doc: "Width in metres." },
  lumpiness: { default: 0.18, min: 0, max: 0.5, doc: "Depth of the bumps, as a fraction of the size." },
  detail: { type: "int", default: 6, min: 2, max: 24, doc: "Quads along each edge of the starting block." },
  seed: { type: "int", default: 0, doc: "Changes the shape." },
})

export const block = box({ divisions: p.detail })

export const lumps = block
  .wrangle({ code: `@P = normalize(@P) * ${p.size} * 0.5;` })
  .as("round")
  .note("Push the block's points out onto a sphere.")
  .transform({ scale: [1, 0.72, 0.9] })
  .as("squash")
  .noiseDisplace({
    amplitude: expr`${p.size} * ${p.lumpiness}`,
    frequency: expr`1.4 / ${p.size}`,
    octaves: 4,
    seed: p.seed,
  })

// Sunk a little into the ground, so it sits rather than balances.
export const sit = lumps.transform({ translate: [0, expr`${p.size} * 0.22`, 0] })

export const stone = material({
  name: "rock/boulder",
  base_color: [0.42, 0.4, 0.37],
  roughness: 0.92,
  pattern: "noise",
  pattern_scale: 0.09,
  pattern_color: [0.24, 0.23, 0.22],
  pattern_roughness: 0.98,
  pattern_bump: 0.004,
})
export const out = sit.materialAssign({ material: stone })

export default asset({
  id: "rock/boulder",
  name: "Boulder",
  category: "rock",
  tags: ["rock", "stone", "natural", "ground cover"],
  licence: "CC0-1.0",
  author: "WURLD",
  source: "Procedural: a rounded block, squashed and displaced by noise.",
  description: "A weathered boulder that sits slightly sunk into the ground. Every seed gives a different stone.",
  preview: { position: [2.2, 1.3, 2.6], target: [0, 0.3, 0], fov: 35 },
  bounds: { min: [-0.65, -0.2, -0.65], max: [0.65, 0.65, 0.65] },
  params: p,
  output: out,
})
