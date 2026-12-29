---
name: wurld-asset
description: Author a reusable procedural asset for the WURLD library (a prop, plant, rock, building part, vehicle, effect) as a short script (code that builds a node graph) with promoted parameters, then check, render and thumbnail it. Use when a place or film needs an object the library lacks, or an asset looks wrong.
---

# Author a library asset

An asset is code: `library/assets/<category>/<name>.js`, a JavaScript module that builds a graph whose
output is geometry. `<name>.json` beside it is that graph, compiled; commit both, edit only the script.
Other scripts use it as `asset("<category>/<name>", { seed: 3 })`. The script library, expressions and
authoring rules are in [docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md): "Scripts", "Graphs", "Writing an asset", "Asset authoring". Read those before a first asset.

```js
import { asset, box, expr, material, params } from "wurld"

const p = params({
  height: { default: 0.9, min: 0.4, max: 2, doc: "Height above ground in metres." },
  seed: { type: "int", default: 0, doc: "Changes the weathering." },
})
const stone = material({ name: "prop/milestone/stone", base_color: [0.5, 0.48, 0.44], roughness: 0.9 })
export const slab = box({ size: [0.35, p.height, 0.14], centre: [0, expr`${p.height} / 2`, 0], divisions: 6 })
export const worn = slab.noiseDisplace({ amplitude: 0.012, frequency: 9, seed: p.seed })
export const out = worn.materialAssign({ material: stone })

export default asset({
  id: "prop/milestone", name: "Milestone", category: "prop", tags: ["stone", "road"],
  licence: "CC0-1.0", author: "WURLD", source: "Invented.",
  description: "A weathered roadside stone.",
  params: p,
  output: out,
})
```

`library/assets/rock/boulder.js` is the complete example. A node type is a function (`noise_displace` is
`noiseDisplace`), `a.f({...})` wires `a` into `f`'s first input, `export const` names the node, and
`p.seed` is the promoted parameter (inside `expr` it is read at cook time). Use JavaScript loops and
functions for repeated parts (the rungs of a ladder, the planks of a fence), and `random(seed)` when the
script itself needs variation: `Math.random`, `Date` and `**` are errors. Existing assets that are still
JSON are read with `wurld to-js <file>`.

## Loop

```sh
wurld assets                                   # what exists (70 or so); reuse before making
wurld nodes copy                               # find node types by word; shows inputs and parameters
wurld new asset prop/milestone                 # writes library/assets/prop/milestone.js to start from
wurld check library/assets/prop/milestone.js   # script errors with their line; types, wires, parameters
wurld cook  library/assets/prop/milestone.js   # what each node made, bounds in metres
wurld render library/assets/prop/milestone.js -o /tmp/milestone.png --size 256x256 --samples 16
wurld build library/assets/prop/milestone.js   # write milestone.json before committing
wurld thumbs prop/milestone                    # library/thumbs/prop/milestone.png and the contact sheet
```

LOOK at the render with the Read tool after every change. A 256 px, 16 sample studio render
takes 1 to 2 s; do not raise either until the shape is right.

## What a good asset has

- **Real size, in metres, standing on y = 0, centred on the origin**, front to +z. `wurld cook` prints the bounds: check them.
- **Promoted parameters** with `doc`, `min`, `max`: at least `seed`, and whatever a place would vary (height, age, colour). Declare them with `params({...})` and use the references it returns (`p.seed`).
- **Variation from the seed**, so a `foreach` in a place can make five different ones (`library/places/pebble-flat/place.js` shows this with `rock/boulder`).
- **Named materials** (`<category>/<name>/<part>`) with believable roughness; no pure white or black.
- **An honest header** (the fields of `asset({...})`): `licence`, `author`, `source` ("Invented." or where the measurements came from), `tags`, a one-sentence `description`.
- **Few triangles for what it shows.** It will be instanced thousands of times; `wurld cook` prints the count.

## Checks before leaving it

1. `wurld check` passes and `wurld cook` shows the bounds you meant.
2. Rendered at two seeds, it looks like two of the same kind of thing:
   `wurld render <file> --set seed=1 -o /tmp/a.png` and `--set seed=2`.
3. Used once in a place, at a shot's distance (`wurld-place`, `wurld-render`).
4. `wurld thumbs <id>` so `wurld make`'s asset sheet (`assets/assets.png`) shows it.

A film-only asset can live in the production instead: `library/productions/<id>/assets/<category>/<name>.js` (with its `.json`)
shadows the library for that production (`wurld-film`).
