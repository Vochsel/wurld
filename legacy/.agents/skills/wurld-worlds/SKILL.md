---
name: wurld-worlds
description: Build, survey, render and verify procedural 3D landscapes in Wurld. Use when adding a world, adapting the Three.js engine or extracted people and globe library, locating terrain or canopy data, calibrating drone footage with COLMAP, retargeting motion capture, recording a film with sound, tuning realism or diagnosing Teven, Fernwater, weather, flythroughs and Earth transitions.
---

# Wurld landscapes

Run commands at the repository root. Read [the project guide](../../../README.md) for installation and the viewer. Use [sources](references/sources.md) when choosing data, checking attribution or processing imagery. Use [Teven reconstruction](references/teven.md) for the measured site, camera evidence and exact reproduction commands.

- Read [people and motion](references/people.md) for the base meshes, garment construction, portrait fitting, grip and foot contact, and the CMU and Mixamo motion bakes.
- Read [film and sound](references/film.md) to render or resume a tour, join cameras, follow a ball, align effects, verify an MP4 or work on positional audio.

## Choose the starting point

- For a fictional scene, copy the structure of `worlds/fernwater/`. It generates the elevation field, vegetation, river and lighting from a seed.
- For an actual location, start with `worlds/teven/site.json`. Select a centre and find terrain, mapped features and canopy coverage first. Build a review copy of the survey before changing the recipe.
- For a rendering change, save matching shots before editing. Inspect the closest view, a middle distance and an aerial frame. Compare a fixed hour, seed, simulation time, resolution and camera first. Then check movement and low-angle light.

## Add a world

1. Give `worlds/<id>/site.json` an `id`, `name` and `region`. A numeric `seed` enables the new-landscape action. Add a metadata import, a `sites` entry and a lazy `recipes` import in `src/worlds.js`.
2. Export `survey(settings)` from `recipe.js` for generated data. Call `proceduralSurvey` from `src/engine/survey.js` with pure `elevation(x,z)` and `canopy(x,z)` functions. For a baked survey omit this export and provide `public/worlds/<id>/geo.{json,bin}`.
3. Export `plan(geo,settings)` for the rules that shape the ground. Supply only the layers needed. Points are `[x,z]` in metres, east and south. Height is positive up. Polygons use `{l,at}` with a boundary and centre. Paths and streams use `{l,w}` with **half-width** in metres. Set `main:true` for a large river. Supply `start.day`, `start.offset` (UTC hours on that date) and `start.hour` (decimal local time).
4. Use `dress(W,say)` for structures, additional trees, actors and props. Place feet with `W.ground.height(x,z)`. Extend `W.floor` for walkable decks over lower terrain. Add custom trees before `W.trees.plant()`, which the engine calls after dressing. Keep site-specific decisions under `worlds/<id>/`.
5. Export `views(W)` returning `{places,stops:[]}` for an ordinary world. The first place is home. Give each a unique `key`, a readable `name` and a `pose` from `shot` in `src/engine/track.js`. Camera and aim heights in `shot` are relative to the floor. A `rail` takes absolute xyz samples and an absolute target. Put a `route` on home for a guided flight. Only populate `stops` for a course with a scorecard and map.
6. Add Earth support only for a georeferenced site. Supply a unique eight-character filename prefix, an `earth` entry and the five site maps. Open the globe, rotate, return and check camera position and FOV. See [the Earth workflow](references/sources.md#earth-and-satellite-mosaics).

## Work inside the renderer

- Keep a single engine instance per page. The shared shaders, sky, shadow cascades and actor loader use module state. `src/kit/scene.js` is an alternative scene entry with its own shader patches. Avoid importing it into the outdoor renderer.
- Use the seeded `dice` and spatial noise in `src/engine/shared.js`. Give unrelated features their own streams. Preserve trunk forks across tree detail levels. Inspect both the live geometry and the distant tree atlas.
- Share reflectance between blades and surfaces through `turf.js`. Work in linear colour until the final display pass. Tune normals, contact shadows and reflection roughness before changing global exposure.
- Use `weatherAt` and `rainAt` in `conditions.js` for the state at a given time and location. Check the camera, sky probes, ground, reflected trees, water and sound under the same conditions. Compare wet scenes with the same date, hour and elapsed seconds. Use `weather=passing&at=42` to start within the moving rain band.
- Review water at eye level, at a grazing angle through leaves and from above a bend. Tap the surface. Inspect the wake, reflected silhouettes, refracted bed, contact at both banks and culling across the reflection plane.
- Mark a cut with `W.post.forget()`. Preserve temporal history on continuous motion. Drive animation from simulation time. Wait for `W.crowd.waiting` to reach zero and check `W.crowd.failed` and `W.crowd.drawn` before accepting a people shot.
- Treat the original application as a read-only source. Keep all tools and runtime assets local to this repo. Record the source, licence, retrieval date, modifications and uncertainty for new data. Keep source clips, frame dumps, point clouds and credentials out of public assets.

## Verify the change

```sh
npm test
npm run test:browser
# With npm run dev running in another terminal
SIZE=1280x720 FRAMES=24 BENCH=9 npm run shot -- shots/review home tee putt golfers bridge nine
Q='&weather=passing&at=42&hour=12.56' npm run shot -- shots/weather view:terrace view:creek
Q='&world=fernwater&seed=7921' npm run shot -- shots/review 'valley=0,30,125,0,2,0,48,8,1'
```

Check shader and network errors, tree clipping, feet and grip contact, camera clearance, changes in level of detail and time-of-day transitions. Test the built viewer on a phone-sized viewport. Report the resolution, rendering mode and hardware with timings. Describe positional estimates separately from image-space errors.
