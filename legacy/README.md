# Wurld

Explore a landscape from orbit, follow a camera path, or walk down to the water. Wurld builds interactive Three.js scenes from a set of rules and a local survey. A survey can be measured or generated entirely from a seed. A venue is a single building with its rooms and the streets around it.

![A morning view over the stone bridge, creek and second green at Teven](docs/teven.jpg)

**Teven Golf Course** is an independent reconstruction of the nine-hole course in the Northern Rivers of New South Wales. The terrain starts with elevation, canopy and map data. Code shapes the greens and streams, grows the vegetation, builds structures, places people and vehicles and computes the light. The nine flyovers follow guides recovered from the [club’s course films](https://www.tevengc.com.au/course). Landmarks and heights are approximate. [Compare two versions of the scene](docs/index.html) or [browse the stills](docs/README.md).

**The film** descends through cloud, passes the golfer as the first drive leaves the tee and follows the ball to the green. It covers holes 1–9 in order, then looks back over the course at dusk. [Render the 2K MP4](#render-the-film) with 11 chapters and stereo effects. The interactive globe remains available from the viewer.

**Fernwater** is a fictional valley. Its elevation, trees, river, vegetation, surface detail and flight come from code. Start here to build a world without downloaded surveys, photographs or models.

**The Warren View Hotel** is an independent reconstruction of a corner pub in Enmore, Sydney. Look into its two bars from above or walk through them, stand across the road, and change the hour and the weather. One photograph supplied the measurements of the street front. The streets around it start from open map data. [See what is measured and what is guessed](.agents/skills/wurld-worlds/references/warrenview.md).

![The Warren View Hotel at dusk, with its windows lit and a car turning the corner](docs/warrenview.jpg)

## Run locally

Use Node.js 24 and npm. Open the address Vite prints in a WebGL 2 browser. Hardware acceleration, `EXT_color_buffer_float` and `OES_texture_float_linear` are required. Chrome on Apple Silicon is the main test platform.

```sh
npm ci
npm run dev
```

The baked data, Earth layers and people are in `public/`. The running app only requests local assets. No API keys, geodata downloads, Python environment, reconstruction step or other repository is needed to view any of the worlds.

| Try this | What to do |
| --- | --- |
| [Teven](http://localhost:5173/) | Press **Fly course** to follow all nine holes. The map opens a larger plan with selectable holes. |
| [First tee](http://localhost:5173/?view=tee) | Watch the recorded swing from the side. Press **Follow ball** for the 16-second flypast. |
| [Follow the first drive](http://localhost:5173/?hole=1&fly) | The golfer hits on the move, 1.55 seconds into the replay. Pause or scrub to follow the ball to the green. |
| [Walking the fourth](http://localhost:5173/?view=walk&hour=9.4) | Follow the group with the camera. Drag to take control and press **R** to rejoin. A reduced-motion preference keeps the camera still. |
| [Before and after](http://localhost:5173/docs/#creek) | Drag between seven pairs of renders. Jump to a scene or any of the nine holes in the local film. |
| [Water level](http://localhost:5173/?view=creek&hour=9.54&weather=clear) | Tap the surface to send a ripple downstream. Press **M** for sound. |
| [Shop in the rain](http://localhost:5173/?view=shop&weather=rain&hour=12.5) | Look through the glass toward the course, then visit the bar or terrace from **Choose hole**. |
| [White tees](http://localhost:5173/?tees=white&hole=2&weather=showers) | Switch between the black and white tees in the hole picker. The white first tee keeps its own survey flight. The cards, map and flights change together. |
| [Ninth](http://localhost:5173/?hole=9&fly) | Follow the approach to the terraced green under the clubhouse. |
| [Earth](http://localhost:5173/?globe) | Drag to orbit, zoom with a wheel or pinch and select the marker to return. Earth data loads on demand. |
| [Fernwater](http://localhost:5173/?world=fernwater&seed=7921) | Select the Wurld menu and **New landscape** to generate another valley. Copy its URL to return to that seed. |
| [The Warren View](http://localhost:5173/?world=warrenview) | Choose **Views** for the public bar, Teddy’s upstairs and three places on the street. |
| [Inside Teddy’s](http://localhost:5173/?world=warrenview&view=teddys&hour=19.5&fly) | The camera moves around the bar at eye level. The room fills and empties with the hour. Press **Stop** to look in from above. |
| [Rain on Enmore Road](http://localhost:5173/?world=warrenview&view=street&hour=20.6&weather=rain) | Lit windows, street lamps and a wet road. Move the clock back to see the same corner by day. |

These links use the default development port. The Wurld menu switches sites. The clock opens the time, date and weather panel. Teven opens at 7.18 am AEDT on 28 December 2026 and the Warren View at 11 am on a Saturday. The sun follows local civil time in Australia/Sydney, including daylight saving. The weather is simulated. A passing shower takes 126 seconds, from the approaching cloud layer to breaks of sunlight across wet ground.

![A golfer swinging on the first tee](docs/tee.jpg)

## Controls

| Action | Input |
| --- | --- |
| Orbit and zoom | Drag and scroll, or drag and pinch |
| Pan | Shift-drag, right-drag or two fingers |
| Move and climb | W A S D, Q down, E up. Hold Shift to move faster |
| Visit a hole or return to the overview | 1–9 or 0 |
| Start, pause or resume a flight | Space or the playback button. Drag the timeline to seek. Take control by dragging the scene |
| Restore a view or leave a flight | R or Escape |
| Go to Earth or return | G |
| Make ripples | Tap or click nearby water |
| Toggle sound | M or the speaker button. The browser downloads the effects on first use. |
| Hide the interface, enter full screen or see help | H, F or ? |

At a venue the numbers open its views, with 0 for the building. Space starts or stops a moving camera, which has no timeline. Venues have no W A S D movement, ripples, sound or globe.

### URL options

Combine options, for example `?hole=3&hour=17.25&quality=high&fly`. Decimal hours use local time. Camera motion during a manual orbit is transient.

| Option | Effect |
| --- | --- |
| `world=teven`, `world=fernwater` or `world=warrenview` | Select a registered recipe |
| `seed=7921` | Repeat a landscape from a signed 32-bit integer |
| `view=overview` | Teven also offers `crossing`, `creek`, `grass`, `canopy`, `club`, `shop`, `bar`, `terrace`, `white-two`, `white-nine`, `entrance`, `aerial`, `tee`, `walk`, `chip` and `putting`. Fernwater offers `stream` and `canopy`. The Warren View offers `mainbar`, `teddys`, `street`, `corner` and `road` |
| `hole=1` through `hole=9` | Select a physical hole |
| `tees=black` or `tees=white` | Select the par 31 (1,705 m) or par 27 (1,217 m) round |
| `fly` or `globe` | Start flying or open Earth for a georeferenced site |
| `hour=7.3` | Set the sun to 7.18 am. The clock slider covers daylight, or the whole day at a venue |
| `day=2026-12-23` | Change the season, shadows and daylight hours |
| `at=42` | Start at this many simulation seconds. Use with `weather=passing` to inspect the moving rain band. |
| `weather=coastal` | Choose `clear`, `coastal`, `mist`, `overcast`, `passing`, `rain` or `showers` (after rain) |
| `people=0` | Skip the golfer and visitor models, their props and their portrait cameras |
| `quality=smooth`, `auto` or `high` | Adjust render size, shadows and vegetation detail. Coarse pointers default to smooth, other devices to auto |
| `ratio=1` | Override the adaptive pixel budget with a fixed render scale between 0.33 and 3 |
| `fstop=2.1` | Set lens aperture. Zero disables depth of field. Smooth mode defaults to zero |
| `still` | Hide the interface and stop the animation loop for scripted capture. Wait for `window.ready` and check `window.loadError` |

`seed`, `hole`, `tees`, `globe`, `people` and `fstop` have no effect at a venue.

## Create another world

Start with [the Fernwater recipe](worlds/fernwater/recipe.js) and [its metadata](worlds/fernwater/site.json). Add the site and its lazy recipe import to [the registry](src/worlds.js). The [world-building skill](.agents/skills/wurld-worlds/SKILL.md) explains each hook. Its [source catalogue](.agents/skills/wurld-worlds/references/sources.md) covers data discovery, licence links and preparation. The [Teven field notes](.agents/skills/wurld-worlds/references/teven.md) describe measured inputs, the nine reconstructions and their uncertainty.

1. Export `survey(settings)` for a generated site. Pass pure elevation and canopy functions to `proceduralSurvey` in [survey.js](src/engine/survey.js). A measured world instead uses `public/worlds/<id>/geo.json` and `geo.bin`.
2. Return masks, paths and grading rules from `plan(geo, settings)`. Coordinates are local metres. X increases east, Y up and Z south. A path uses `l` for its points and `w` for its half-width.
3. Use `dress(W, say)` for objects, species, placement and animation. Functions registered with `W.tick` see simulation seconds and the current camera before rendering.
4. Build viewpoints and routes in `views(W)`. The first place opens by default. Use `shot` for metre offsets above each floor point and `rail` for absolute 3D waypoints.

![Seeded Fernwater river valley](docs/fernwater.jpg)

### Add a venue

A venue needs no survey grids or ground rules. Copy the structure of [the Warren View](worlds/warrenview).

1. Set `"kind": "venue"` and a two-letter `country` in `site.json`. The country decides which side people drive on, the road markings, roofs and shopfronts. Register the site as above.
2. Put the street map in `public/worlds/<id>/geo.json`: the building’s outline and height, its neighbours, roads, trees, ground heights and a `zones` entry for each room. The [venue guide](.agents/skills/wurld-worlds/SKILL.md#add-a-venue) lists the fields. Wurld has no tool that makes this file yet.
3. Export `venue`, `start` and `views` from `recipe.js`. `venue` holds the rooms and anything known about the outside. Without it, `src/kit/auto.js` furnishes the rooms from their names.

![Inside Teddy’s, with timber tables on a patterned rug, a brick wall and green curtains](docs/teddys.jpg)

### Repository layout

| Location | Contents |
| --- | --- |
| [src/main.js](src/main.js) | Opens [landscape.js](src/landscape.js) or [venue.js](src/venue.js), depending on the site’s `kind` |
| [src/engine](src/engine) | Survey grids, ground, canopy, grass, water, sky, sun, lens, post-processing, construction, motion, camera rails and Earth transition |
| [src/viewer](src/viewer) | Keyboard and touch controls, site chooser, map, weather, flight, orbit and spatial sound. `hud.js` is shared by landscapes and venues |
| [worlds](worlds) | Site metadata, recipes, authored details and camera evidence |
| [src/kit](src/kit) | The venue renderer, extracted from the original Flow renderer. Includes the scene, streets, houses, interiors, people, traffic, film tools and Earth shaders |
| [figures](figures) | Offline character packing, simplification and texture preparation |
| [sound](sound) | Twelve local stereo effects, their generation prompts and loop settings |
| [tools](tools) | Survey and imagery baking, video calibration, still and film capture, and production browser checks |

The extraction came from `~/dev/mustard-music/hydrate/flow` and was last brought up to date with it on 29 December 2026, at commit `3a9edf5`. The local copy has its own imports, asset paths and adaptations for Wurld. The application dashboard, music, branded presentation and private service data stay outside the renderer. The scene in `src/kit/scene.js` installs its own Three shader modifications, so a page loads either it or the outdoor engine. Some optional kit modules expect their caller to supply venue or city data.

## People

The six Fairway golfers have MakeHuman bodies, fictional portrait references and an adapted Microsoft Rocketbox skeleton. Code cuts each shirt, sleeve, collar, pair of shorts or trousers and shoe around the rig. Folds respond to the shoulders, waist and knees. Hair, gloves, caps and the grip have their own fittings. The folds and hair use posed geometry and shading. They can still intersect on extreme poses.

Eight local Adobe Mixamo exports supply the featured drives, setup, pitch, putt, walk and celebration. Four CMU optical recordings and the earlier Mixamo chip are also available. The controller fits the recorded motion to different bodies, slopes, club lengths and trolley handles. The same flight and roll functions position the ball and guide the first camera.

Use `?people=0` for landscapes alone or `?people=legacy` for the earlier Rocketbox cast. The landscape view skips the character models and motion recordings. The [character guide](.agents/skills/wurld-worlds/references/people.md) documents the inputs, modelling and contact tests. To check a single athlete or the current Mixamo bake in a separate directory, use ImageMagick 7 and [uv](https://docs.astral.sh/uv/). The second command needs the named source FBXs.

```sh
OPENBLAS_NUM_THREADS=1 uv run --python 3.13 figures/players.py --out .cache/review/people --rays 112 1
OPENBLAS_NUM_THREADS=1 uv run --python 3.13 figures/fairway.py "$HOME/Downloads" --output .cache/review/round.json
```

To repack the base library, obtain the mid-resolution people and animations from the [optimised Rocketbox release](https://github.com/ch-bas/rocketbox-threejs/releases). Run the following with the unpacked input folders. These commands replace the generated assets under `public/people/`.

```sh
node figures/make.mjs /path/to/mid /path/to/animations
uv run --no-project --python 3.13 --with pillow --with numpy python -I figures/pictures.py /path/to/mid
```

The optional `figures/repaint.py` accepts a matching repainted texture, the original body name and a new name. Adjust its landmarks for each texture. Register the body alias in `src/kit/life/people.js`. Preserve [Microsoft’s notice](public/people/LICENSE-ROCKETBOX.md), [the conversion licence](public/people/LICENSE) and [the credits](public/people/CREDITS.md).

## Render stills

Install Chrome or Chromium. Use `CHROME=/absolute/path/to/executable` if detection fails. The tools launch a separate headless profile. For stills, leave `npm run dev` running and use another terminal. Set `PORT` or `BASE` with a trailing slash if needed.

```sh
SIZE=1920x1080 FRAMES=32 Q='&quality=high' npm run shot -- shots/review home tee bridge golfers putt nine view:entrance
Q='&world=fernwater&seed=7921' npm run shot -- shots/valley view:overview view:stream view:canopy
Q='&world=warrenview&hour=20.3' npm run shot -- shots/pub view:hotel view:mainbar view:teddys view:corner
SIZE=1280x720 BENCH=15 npm run shot -- shots/check home 'green=-35,1.33,62,-44,.94,58,34,7.3,2.3'
```

A custom view uses `name=x,up,z,targetX,targetUp,targetZ,fov,hour,seconds`. Both elevations are above the local ground, or above the ground floor at a venue. Omit the last three values for defaults. `FRAMES` settles temporal sampling at a fixed simulation time. `BENCH` measures extra moving frames with a synchronous GPU readback. `Q` appends query options. Use the [camera comparison workflow](.agents/skills/wurld-worlds/references/teven.md#rebuild-the-camera-guides) for surveyed cameras.

## Render the film

Install Chrome as above, FFmpeg with libx264, ffprobe and uv. The recorder serves a production build on a free local port and advances the simulation in fixed steps. The [standard edit](tools/tour.mjs) runs **3 min 17.13 s** at 30 fps. It has 20 named sections, 5,914 frames and 11 chapters. It renders at 2560 × 1440 with H.264 video, BT.709 colour and 48 kHz stereo AAC.

```sh
# Record the complete round and save resumable sections
FILM_CACHE=.cache/film SAMPLES=6 npm run film -- shots/teven-2k.mp4
npm run check:film -- shots/teven-2k.mp4 --drive --pitch

# Review the flypast, walking group and finish at lower cost
SIZE=1280x720 FPS=30 SAMPLES=4 npm run film -- shots/first.mp4 descent drive first
SIZE=960x540 FPS=10 SAMPLES=2 npm run film -- shots/finish.mp4 walk eighth chip return cup roll salute
SIZE=1280x720 FPS=24 SAMPLES=2 npm run film -- shots/ninth.mp4 9
SFX=0 Q='&world=fernwater&seed=7921' npm run film -- shots/river.mp4
npm run dub -- shots/teven-2k.mp4 shots/remix.mp4
```

The first command uses six exposures per frame, 24 around the first strike, 18 around the pitch and 24 as the ball falls into the ninth cup. The default is eight per frame before these increases. Repeat the same command after an interruption. `FILM_CACHE` keeps completed moves and their short overlaps. At these settings the sections occupied about 1.3 GiB and the assembled movie about 660 MiB on the test machine. Omit `FILM_CACHE` to stream directly to a single temporary file. Keep the build intact during capture. After checking the MP4, you can discard its cache folder.

Pass shot names or hole numbers to choose another sequence. `Q` can override the weather, hour, tees or world. `TITLES=0` hides the title and hole cards. Set `SFX=0` for a silent export and its verification. Keep the adjacent `.mp4.json` timing file to remix or check the film. Git ignores the captures in `shots/`. [Compare revisions and play the film locally](http://localhost:5173/docs/) with the development server, or open `docs/index.html` directly.

The [production guide](.agents/skills/wurld-worlds/references/film.md) covers camera timing, quality controls and verification. Use `--drive` for the first tee and `--pitch` for the eighth. Each checks the ball against the background in every encoded frame after impact. The [effects](sound/prompts.json) were generated with Sound. The listener moves through wind, birds, creek reflections and sheltered areas. Golf strikes, turf contacts, footsteps and the cup are timed to the action. There is no music or site audio.

## Verify and serve

```sh
npm test
npm run test:all
npm run preview
```

The first command runs geometry, animation, data and module tests. The second includes those tests, a production build and an automated viewer run against a temporary local server. It checks shader errors, assets, routes, controls, Earth, mobile layouts, the generated world and the venue. Use `npm run build` alone to create `dist/`. Serve the complete directory over HTTP, including its relative asset paths and [credits](public/credits.html).

The ground is a procedural interpretation of the survey. The globe uses satellite mosaics. Vegetation, structures, clothing and human activity are estimates or illustrative choices. The viewer includes no private site photographs, club footage, raw motion recordings, model weights, point clouds or Gaussian splats. Review the [data credits and terms](public/credits.html) when distributing a build or publishing captures.
