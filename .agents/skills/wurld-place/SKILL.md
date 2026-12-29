---
name: wurld-place
description: Build a WURLD place - a graph whose output is a scene with terrain, scattered assets, water, sky, cameras, routes and subjects - either invented from a seed or from real survey and map data (heights, tree tops, roads, buildings). Use when a story needs a location, to add a camera, route or walker to one, or to rebuild a real site.
---

# Build a place

A place is `library/places/<id>/place.json`: a graph ending in `scene_output` (or the `scene_*` nodes).
Reference: [docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md), "Writing a place", "Terrain and water", "Cameras".

| Read this place | For |
| --- | --- |
| `library/places/pebble-flat` | the smallest: ground, an asset varied in a loop, scatter, sun from `hour` |
| `library/productions/creek-walk/places/pebble-walk` | the same with a walking subject |
| `library/places/fernwater` | all from a seed: eroded hills, a stream, a forest, weather, cameras, a route |
| `library/places/teven` | from a survey: measured ground, mapped trees and features, flight routes |
| `library/places/warrenview` | from a street map and a measured building |

## Loop

```sh
wurld new place quarry                              # library/places/quarry/place.json
wurld check library/places/quarry/place.json
wurld cook  library/places/quarry/place.json        # per-node results, cameras, bounds, time
wurld render library/places/quarry/place.json -o /tmp/quarry.png --size 320x180 --samples 8
wurld render library/places/pebble-flat/place.json -o /tmp/flat.png --size 320x180 --samples 8 \
    --set hour=17 --set stones=900 --camera main
```

LOOK at each render. Work at 320x180 and 8 samples (about 1 s for a small place, 8 s for a forest).

## What stories need from a place

- **Promoted `hour` (0 to 24) and `weather`** (an enum): shots set them. Wire them to `scene_environment`, or to the sun as pebble-flat does.
- **Named cameras** (`scene_camera`, or `camera_position` on `scene_output`) and **routes** (`scene_route`) for `view` and `route` moves.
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
wurld nodes survey      # the three survey nodes and their parameters
wurld nodes map_        # the street-map nodes
```

Method for a real site: ground first (`survey_terrain` then `hf_mesh`), check its bounds and a top-down
render against a map; then water and roads from `survey_features` draped with `hf_project`; then trees from
`survey_trees` with library plants by height; then buildings; then cameras at real viewpoints. Compare
against reference photographs at each step, from the same viewpoint and hour.

Axes: x east, y up, z south, metres, origin at the site's centre. Compass bearings: 0 north.

A place used by one film only can live in `library/productions/<id>/places/<place>/`.
