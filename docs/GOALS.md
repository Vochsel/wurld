# Goals

## The aim

A film, animation and visual effects pipeline that runs itself. You give it a brief. It writes or takes a story, builds the places and the cast, stages the shots, renders, cuts, adds sound, checks its own work and hands back a film.

Everything in it is made by code, so nothing is a dead end: any picture can be traced to the script that made it, changed, and made again.

## Principles

1. **Code first.** A place is a short script. The graph it compiles to is a file format, and nobody has to draw one.
2. **Procedural.** Trees grow, rivers cut their valleys, streets fill their blocks. Change a number or a seed and get another one.
3. **Deterministic.** The same script, seed and frame give the same bits on every machine, in a browser or out of it.
4. **CPU or GPU, desktop or browser.** One scene, one look. The CPU path tracer is the reference that the others are measured against.
5. **Look at the picture.** Tests prove that the code works. Only looking proves that the film does.
6. **A growing library.** Each film leaves behind places, assets and skills that the next one can use.

## The quality bar

- **Trees:** a 40-year-old tree, 18 metres tall and millions of polygons, that holds up close to the camera, moves in keyed wind and blurs truly in 3D.
- **Characters:** the finish of a feature animation, in skin, hair, cloth and above all acting.
- **Realtime:** everything the previous Three.js version drew and let you do, in a browser tab.

## Where it stands

December 2026.

| Area | Works today | Still short |
| --- | --- | --- |
| Worlds as code | JavaScript and Rust, live in the studio, with errors on their line | A cook can't be interrupted |
| Trees and wind | Thirteen kinds grown year by year, up to 46 million triangles drawn, keyed gusts, 3D motion blur | Limbs fan out from one fork, bark is soft, distant canopies are blobby |
| Path tracing | CPU, and a GPU port that matches it in 14 tests | Never run on a real graphics card or on WebGPU in a browser. Dusk clouds look like brown lumps. Little light through haze. |
| Realtime renderer | Whole woods with simplified distant trees, brightness matched to the path tracer, water with reflections, contact shadows, sun shafts, clouds, wind, depth of field, on WebGPU and WebGL 2 | **Not yet level with Three.js:** lamps cast no shadows, windows and polished floors mirror only the sky, rain has no falling streaks. The full table is in [ARCHITECTURE.md](ARCHITECTURE.md). Never run on a real graphics card. |
| Viewer | Walking, routes with a timeline, clock, date, weather, map, sound, share links, phones | Golf holes and following the ball |
| Places | Fernwater, Teven, Redwall, Silvertarn, Frostwood and the Warren View Hotel | The pub's car, road and awning light, and people in the rooms |
| Characters | Six, with skin, hair, fur and knitwear, who walk, act and speak | Holding things, uneven ground, turning on the spot, a cheap version for wide shots |
| Films | `wurld make` runs every stage, with voices, footsteps, music and checks | *Pip and Moss* is a rough first cut: 480 by 270, six pictures a second |
| Automation | Nine skills an agent can follow, and a review that finds framing and continuity faults | A person or an agent still writes the story |

## Next

1. **A run on real hardware:** WebGPU in a browser and a desktop graphics card, with measured speeds.
2. **The last gaps to the Three.js version** in the realtime renderer: shadows from lamps, reflections indoors, falling rain, and golf holes in the viewer.
3. **Light:** dusk skies, haze with shafts, lamps that spill onto walls and footpaths.
4. ***Pip and Moss*, properly:** full size, 24 pictures a second, with the acting looked at in motion.
5. **From a brief to a story** without a person in between.
6. **More library:** places, species, props and people, each with its licence and source.

Progress on picture quality is judged by eye, with the same scenes and cameras each time.
