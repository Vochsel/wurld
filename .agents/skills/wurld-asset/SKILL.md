---
name: wurld-asset
description: Author a reusable procedural asset for the WURLD library (a prop, plant, rock, building part, vehicle, effect) as a graph JSON file with promoted parameters, then check, render and thumbnail it. Use when a place or film needs an object the library lacks, or an asset looks wrong.
---

# Author a library asset

An asset is a graph file at `library/assets/<category>/<name>.json` whose output is geometry,
used in other graphs as a node of type `asset:<category>/<name>`. The format, expressions and
authoring rules are in [docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md): "Graphs", "Writing an asset", "Asset authoring". Read those before a first asset.

## Loop

```sh
wurld assets                                   # what exists (70 or so); reuse before making
wurld nodes copy                               # find node types by word; shows inputs and parameters
wurld new asset prop/milestone                 # writes library/assets/prop/milestone.json to start from
wurld check library/assets/prop/milestone.json # types, wires, parameters: instant
wurld cook  library/assets/prop/milestone.json # what each node made, bounds in metres
wurld render library/assets/prop/milestone.json -o /tmp/milestone.png --size 256x256 --samples 16
wurld thumbs prop/milestone                    # library/thumbs/prop/milestone.png and the contact sheet
```

LOOK at the render with the Read tool after every change. A 256 px, 16 sample studio render
takes 1 to 2 s; do not raise either until the shape is right.

## What a good asset has

- **Real size, in metres, standing on y = 0, centred on the origin**, front to +z. `wurld cook` prints the bounds: check them.
- **Promoted parameters** with `doc`, `min`, `max`: at least `seed`, and whatever a place would vary (height, age, colour). Reference them with `=ch("../seed")`.
- **Variation from the seed**, so a `foreach` in a place can make five different ones (`library/places/pebble-flat/place.json` shows this with `rock/boulder`).
- **Named materials** (`<category>/<name>/<part>`) with believable roughness; no pure white or black.
- **Honest `meta`**: `licence`, `author`, `source` ("Invented." or where the measurements came from), `tags`, a one-sentence `description`.
- **Few triangles for what it shows.** It will be instanced thousands of times; `wurld cook` prints the count.

## Checks before leaving it

1. `wurld check` passes and `wurld cook` shows the bounds you meant.
2. Rendered at two seeds, it looks like two of the same kind of thing:
   `wurld render <file> --set seed=1 -o /tmp/a.png` and `--set seed=2`.
3. Used once in a place, at a shot's distance (`wurld-place`, `wurld-render`).
4. `wurld thumbs <id>` so `wurld make`'s asset sheet (`assets/assets.png`) shows it.

A film-only asset can live in the production instead: `library/productions/<id>/assets/<category>/<name>.json`
shadows the library for that production (`wurld-film`).
