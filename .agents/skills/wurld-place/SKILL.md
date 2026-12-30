---
name: wurld-place
description: Build a WURLD place - a short script (code that builds a node graph) whose output is a scene with terrain, scattered assets, water, sky, cameras, routes and subjects - either invented from a seed or from real survey and map data (heights, tree tops, roads, buildings). Use when a story needs a location, to add a camera, route or walker to one, or to rebuild a real site.
---

# Build a place

A place is code: `library/places/<id>/place.js`, a JavaScript module that builds a graph ending in a scene.
`place.json` beside it is that graph, compiled; commit both, edit only the script.
Reference: [docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md), "Scripts", "Writing a place", "Terrain and water", "Cameras".

```js
import { asset, expr, grid, material, params, place } from "wurld"

const p = params({
  hour: { default: 9, min: 0, max: 24, doc: "Local hour of day." },
  weather: { choices: ["clear", "overcast"], doc: "Overcast dims the sun." },
})
const sand = material({ name: "quarry/sand", base_color: [0.62, 0.55, 0.42], roughness: 0.95 })
export const ground = grid({ size: [80, 0, 80], columns: 80, rows: 80 })
  .noiseDisplace({ amplitude: 0.6, frequency: 0.06, direction: "up", seed: 3 })
  .materialAssign({ material: sand })
export const spots = ground.scatter({ count: 300, seed: 7 }).wrangle({ code: "@pscale = 0.3 + rand(@id);" })
export const stones = asset("rock/boulder", { seed: 2 }).copyToPoints({ points: spots, random_yaw: true })

export default place({
  id: "quarry", name: "Quarry", licence: "CC0-1.0", author: "WURLD", source: "Invented.",
  description: "A sand flat strewn with boulders.",
  params: p,
  scene: [ground, stones],                       // geometry in; sun, sky and main camera below
  environment: { sun_azimuth: expr`${p.hour} * 15`, sun_elevation: expr`max(2, 62 - abs(${p.hour} - 12) * 9)`,
                 camera_position: [0, 1.6, 14], camera_target: [0, 0.5, 0] },
  cameras: { high: { position: [0, 30, 40], target: [0, 0, 0], fov: 35 } },
})
```

How the code reads:

- A node type is a function: `copy_to_points` is `copyToPoints`; parameters keep their names. `wurld nodes <word>` finds types; `crates/wurld-script/js/wurld.d.ts` has every one with docs, units and defaults.
- `a.scatter({...})` wires `a` into the first input; name other inputs in the object (`{ points: spots }`).
- `export const` names a node (`ground`), which is what `wurld cook` prints and errors name. `.as("name")` and `.note("why")` also work.
- `p.hour` is the promoted parameter; inside `expr` it becomes `ch("../hour")`, evaluated each cook. Plain JavaScript numbers are fixed when the script runs.
- It is JavaScript: use loops, functions, conditionals and `import "./parts/x.js"` to build repetitive things. For variation use `random(seed)`; `Math.random`, `Date` and `**` are errors (determinism).
- A scene made by hand (`scene_environment`, `scene_water`, ...) goes in `scene:` as one node instead of a list.

| Read this place | For |
| --- | --- |
| `library/places/pebble-flat/place.js` | the smallest, as code: ground, an asset varied in a loop, scatter, sun from `hour` |
| `library/productions/tiny/places/tiny-walk/place.js` | as code, with a walking subject |
| `library/productions/creek-walk/places/pebble-walk` | the same as a JSON graph (`wurld to-js` shows any of these as code) |
| `library/places/fernwater` | all from a seed: eroded hills, a stream, a forest, weather, cameras, a route |
| `library/places/teven` | from a survey: measured ground, mapped trees and features, flight routes |
| `library/places/warrenview` | from a street map and a measured building |

## Loop

```sh
wurld new place quarry                              # library/places/quarry/place.js (and its place.json)
wurld check library/places/quarry/place.js          # errors name the script line and the node
wurld cook  library/places/quarry/place.js          # per-node results, cameras, bounds, time
wurld render library/places/quarry/place.js -o /tmp/quarry.png --size 320x180 --samples 8
wurld render library/places/pebble-flat/place.js -o /tmp/flat.png --size 320x180 --samples 8 \
    --set hour=17 --set stones=900 --camera main
wurld build library/places/quarry/place.js          # write place.json before committing (`wurld make` does it too)
wurld to-js library/places/fernwater/place.json     # read a JSON place as code, or start converting it
```

Every command compiles the script first, so there is no separate build step while working.
The studio (`cd web && npm run dev`) shows the same script beside a live viewport, with completions.
LOOK at each render. Work at 320x180 and 8 samples (about 1 s for a small place, 8 s for a forest).

## What stories need from a place

- **Promoted `hour` (0 to 24) and `weather`** (an enum) in `params`: shots set them. Wire them to `sceneEnvironment`, or to the sun as pebble-flat does.
- **Named cameras** (`cameras: { name: {...} }` in `place`, or `camera_position` in `environment`) and **routes** (`routes: { name: {...} }`) for `view` and `route` moves.
- **Subjects**: a `subject` node naming the thing shots frame (`wurld-animate`).
- **Everything a function of time**, so any frame cooks alone.
- Keep paths clear: scatter leaves stones where a walker goes unless you move or exclude them (`scatter_exclude`, or a `wrangle` as in pebble-walk).

## From real data

Put the files in the place's folder and read them with nodes; paths are relative to the library.

| Data | Nodes | Example |
| --- | --- | --- |
| Height survey `survey/geo.json` + `geo.bin` | `survey_terrain` (heightfield with `canopy` and `cover` layers), `survey_trees` (tree tops with `height`, `crown`), `survey_features` (roads, creeks, greens, by tag) | `teven` |
| Street map `survey/geo.json` | `map_terrain`, `map_features` (buildings with `height`, roads with `width`), `streets`, `street_terrain` | `warrenview` |
| A measured building | `venue`, `venue_points`, `venue_lights`, `venue_terrain` | `warrenview` |
| Drone footage | camera routes that fly the real path: `wurld-camera`, `tools/camera/` | `creek-walk` |

```sh
wurld nodes survey      # survey readers and their parameters
wurld nodes map_        # the street-map nodes
```

Method for a real site: ground first (`survey_terrain` then `hf_mesh`), check its bounds and a top-down
render against a map; then water and roads from `survey_features` draped with `hf_project`; then trees from
`survey_trees` with library plants by height; then buildings; then cameras at real viewpoints. Compare
against reference photographs at each step, from the same viewpoint and hour.

Axes: x east, y up, z south, metres, origin at the site's centre. Compass bearings: 0 north.

A place used by one film only can live in `library/productions/<id>/places/<place>/`.

### Survey sources and Teven

Teven has one source for the terrain, planted trees, channels, stonework, building geometry and 22 named camera poses.
Keep the archive in `legacy/` read-only. The [compiler](../../../web/scripts/sync-teven.mjs) runs its builders at seed 1
with the same landscape passes as Explore. Change those passes or the shared recipe inputs when a landmark moves.
Use the graph for the Rust-specific grass, moving golfers, weather, paths, sand and surface finishes.

```sh
cd web
npm run sync:teven                    # regenerate the five binary layers and update poses in place.json
npm run sync:teven -- --check         # fail if the graph or an archive is stale
npm run build
node test/explore.mjs --only teven --survey
node test/viewer.mjs --teven
```

Commit the graph and survey files together. The browser check compares the live Three.js scene with the files Rust
consumes. Keep the form order in `trees` aligned with the two variants of each species. Use `survey_grade` for the
finished course, including its lawn and mowing vectors, and `survey_terrain` for the surrounding hills. A channel
already carries its water level and full width. Leave `water_river.depth` and `smooth` at zero when reading it.
Check the creek, ninth, ridge and first tee under the same sun. Compare the deck and the glazed pro shop at eye
height, then move through a stand of trees to catch a change in silhouette or shade. Procedural materials, light
transport and actor animation still differ between renderers. Exact camera and placement checks cover the static world.

- Use the [source catalogue](../../../legacy/.agents/skills/wurld-worlds/references/sources.md#survey-a-location)
  for the Overpass query, Australian bare-earth elevations, Terrarium gap fills, WRI/Meta canopy and ESA WorldCover.
  Record dates, origin, resolution, licence, source IDs and transformations with the survey. Update the
  [viewer credits](../../../web/public/credits.html#teven) when the data changes.
- Compare the [club films, scorecard and ground photographs](../../../legacy/.agents/skills/wurld-worlds/references/teven.md)
  with the [current place](../../../library/places/teven/place.json). Read offsets and scales for `geo.bin` from
  [the survey header](../../../library/places/teven/survey/geo.json). Distinguish measured features from inferred
  planting, turf edges and building interiors. Commands in the archive target the earlier renderer.
- To turn footage into a route, follow [the camera tools](../../../tools/camera/README.md#route-from-a-place-with-a-survey)
  with the [Teven flight specification](../../../tools/camera/examples/teven-flights-source.json).
  Check [registration errors](../../../legacy/worlds/teven/registration.json) and compare landmarks with
  [ground views](../../../legacy/worlds/teven/ground-views.json). All 731 sampled frames registered, but horizontal
  accuracy remains uncertain, especially on holes 1, 6, 7, 8 and 9. Check against landmarks excluded from the fit.
