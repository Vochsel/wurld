# Teven reconstruction

## Evidence and scope

Checked 28 December 2026. Start with the [club’s website](https://www.tevengc.com.au/), [course descriptions and hole films](https://www.tevengc.com.au/course), [scorecard](https://www.tevengc.com.au/scorecard) and [OpenStreetMap relation 15422721](https://www.openstreetmap.org/relation/15422721). Use the [source catalogue](sources.md) for the providers, dataset links, rights and baking commands. See the [viewer credits](../../../../public/credits.html) for attribution distributed with the site.

The nine physical holes have a par of 31 and a total black-tee length of 1,705 m. The white round plays nine par threes over 1,217 m. Its distances in hole order are 144, 150, 115, 165, 113, 151, 176, 89 and 114 m. The map also describes a return round. Use only the first nine physical holes for markers, cameras and the scorecard. The viewer displays card distances. A straight line between the mapped tee and flag can be shorter.

| Hole | Par | Black tee (m) | Registered frames | Sparse points | Mean image error (px) | Test points | Median absolute height error (m) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 3 | 180 | 78 | 27,772 | 0.381 | 1,168 | 0.82 |
| 2 | 4 | 268 | 120 | 13,291 | 0.525 | 366 | 0.26 |
| 3 | 3 | 133 | 98 | 16,823 | 0.482 | 1,067 | 0.35 |
| 4 | 4 | 236 | 75 | 10,133 | 0.446 | 221 | 0.23 |
| 5 | 3 | 139 | 54 | 10,627 | 0.399 | 208 | 0.48 |
| 6 | 4 | 250 | 108 | 10,448 | 0.560 | 422 | 0.63 |
| 7 | 4 | 259 | 71 | 5,002 | 0.555 | 45 | 0.81 |
| 8 | 3 | 89 | 49 | 5,531 | 0.455 | 370 | 0.82 |
| 9 | 3 | 151 | 78 | 6,244 | 0.529 | 44 | 0.38 |

The reference run registered **731 of 731 sampled frames** and produced **105,871 sparse points**. [Registration results](../../../../worlds/teven/registration.json) also record camera height ranges, points within a metre of the terrain, horizontal control residuals and selected measurements. The three error measures have different meanings.

- Image error is COLMAP’s reprojection error within a film. A low error can coexist with an inaccurate position on the map.
- Height error compares a withheld fifth of the selected turf points with the raw elevation grid. Closely spaced points can share the same bias. The two smallest checks, holes 7 and 9, contain just 45 and 44 points.
- The fitted horizontal landmarks have residuals of 0.21–3.59 m. These features helped determine the fit. They provide a consistency check with the map, with no independent guarantee of horizontal accuracy. Treat positions as approximate, especially on 1, 6, 7, 8 and 9.

## Survey and generated surfaces

The origin is 28.80635° S, 153.4839° E. Distances are metres. X runs east, Y up and Z south. The [site metadata](../../../../worlds/teven/site.json) lists the source relation and satellite IDs. The map extract’s OSM timestamp is 2026-12-27 23:32:36 UTC. The baked survey retains 195 features and their source IDs in [geo.json](../../../../public/worlds/teven/geo.json). Read grid offsets, types and scales from that file before reading `geo.bin`.

- Geoscience Australia’s 5 m LiDAR-derived DEM supplies the local shape. Terrarium fills holes in coverage. The 1,600 m survey is resampled to 400 × 400 cell centres and the 9,600 m grid to 512 × 512. Sample spacing and numerical precision do not imply finer survey resolution.
- The WRI and Meta canopy raster yielded 1,959 local peaks. Infill brings the survey candidate count to 32,745. The renderer removes conflicts with the course and adds background forest, planted rows and individual specimens. The expanded scene has about 108,000 trees and shrubs including the surrounding hills. These are generated placements. The number of visible meshes varies with camera and quality.
- ESA WorldCover supplies broader land-cover context. The globe steps from NASA Earth imagery through regional and Sentinel-2 mosaics to an overhead render made from the current scene. The visible course comes from geometry and generated materials.
- The club describes Sir Grange Zoysia turf and a tiered ninth green. The recipe models mowing direction, irrigation variation, blade height and the three levels of the ninth. The elevation raster cannot resolve those details.
- The [course recipe](../../../../worlds/teven/recipe.js) treats OSM way 1137333692 as a planted bed based on the film. Mulch boundaries along 4–7 were estimated from projected ground mosaics. Tree crowns and bushes spread across a ground projection. Trace the visible mulch at ground level.

## Rebuild the camera guides

Use [uv](https://docs.astral.sh/uv/) with Python 3.13, FFmpeg and ffprobe. The scripts declare their own dependencies, including PyCOLMAP 4.2.1. The website’s course player used the pattern `/videos/holes/hole_N.mp4` and the home page used `/videos/hero.mp4`. Check the media requests again if the site changes. Keep authorised local inputs under `.cache/video/vid/` as `hole_1.mp4` through `hole_9.mp4`. The site reserves rights to its media. Keep clips, stills, mosaics and reconstructed models private. The runtime has no dependency on them.

```sh
OPENBLAS_NUM_THREADS=1 uv run --python 3.13 tools/video-flights.py teven .cache/video/review \
  --videos .cache/video/vid --output .cache/video/review/tracks.json
diff -u worlds/teven/flights.json .cache/video/review/tracks.json
diff -u worlds/teven/registration.json .cache/video/review/quality.json
```

Use a new working directory to repeat the reconstruction. Existing `hN/points.npz` files are reused. Omitting `--videos` runs only the alignment and export against those files. Omitting `--output` updates the runtime `flights.json`. Compare paths visually as well as numerically because independent COLMAP runs can vary. Promote the corresponding quality report to `worlds/teven/registration.json` after review.

[flights-source.json](../../../../worlds/teven/flights-source.json) records one-based image pairs, frame rate, lens and manual point observations. The files have a 1280 × 540 raster, including 160 pixels of black on either side. Keep the full raster for the observations. The lens is shared and fixed to SIMPLE_RADIAL with focal length 672 pixels and radial coefficient 0.015. At 2 frames per second, the overlapping views provide enough parallax for the sparse fit. Split edited footage at cuts before matching.

If a sequence fails, inspect the first and last recovered cameras and the largest step along the path. A narrow initial pair can give a nearly stationary or folded trajectory. Try a pair with more separation and enough common features. Holes 8 and 9 use pairs 14/30 and 17/49. For a single test in a new folder run

```sh
uv run --python 3.13 tools/video-sfm.py .cache/video/vid/hole_8.mp4 \
  .cache/video/trial8 2 672 --radial .015 --pair 14 30
```

Use `--from-matches <previous-folder>` only for the same source and sampling. [registration.py](../../../../tools/registration.py) estimates the initial up direction from the flight baseline and mean camera-right vector. It fits a single rotation, translation and scale to the terrain, start and end priors and available controls. Green-channel dominance, track length and a corridor filter reduce the contribution of sky, canopy and buildings. On 1, 2, 6, 8 and 9 the soft controls are bunker centres. On 7 a triangulated flag and an approximate end position stabilise a short, weakly constrained solution.

Inspect a map projection and two camera matches with the dev server running.

```sh
uv run --python 3.13 tools/video-align.py teven .cache/video/review/h2 \
  --hole 2 --mosaic .cache/video/review/h2.png
SIZE=960x540 Q='&quality=high&people=0&hour=7.3' npm run shot -- shots/check \
  '@.cache/video/review/h2/cameras.json#86,100'
uv run --python 3.13 tools/video-canopy.py teven .cache/video/review
```

The mosaic JSON gives the west and north edges and metres per pixel. The aligner also writes `world.npz` and `cameras.json` under the hole folder. Compare the render with the central 960 × 540 of the corresponding source frame. The exported pinhole camera keeps the recovered roll and approximates the small radial distortion. The canopy tool writes `crowns.json`. The review yielded 159 candidate crowns, 43 supported by multiple flights. These are hints. Verify trunks in the original views before using them.

The viewer needs only 17 equal-time XYZ samples per hole. [track.js](../../../../src/engine/track.js) smooths the path, gives the camera clearance over the terrain and tree crowns, sets speed by path length and eases the aim towards the flag. The live flythrough deliberately changes timing, pitch and clearance for navigation.

## Check the landmarks

| Evidence | Measured position (east, up, south) | Decision in the scene |
| --- | --- | --- |
| Hole 2 bridge | −9.59, 7.99, 138.54 | Centre at −9.87, 139.10 and span the mapped channel |
| Hole 3 bridge | 65.17, 6.73, 145.48 | Centre at 68.06, 142.35 to meet both banks |
| Hole 5 roadside gum | −91.00, 6.72, −177.26 | Root near −91.1, −177.35 and generate the crown |

See [crossings](../../../../worlds/teven/crossing.js) for both stone arches and the first-hole timber crossing. [Terrace grading](../../../../worlds/teven/terrace.js) and [the clubhouse](../../../../worlds/teven/club.js) use building axes and visible levels. [Woodland](../../../../worlds/teven/woodland.js) fills shelter belts and protects camera corridors. The species, exact grades, hidden elevations, architecture, vehicles and actors are interpretive.

Compare the clubhouse aerial from the ninth with the first four seconds of the first-hole flyover. Two returns in the retaining wall follow the edge of the tee, with three barrels on the grass inside the rail. The original elevation grid smooths this into a slope. Use the shared landing profile to grade the ground and position the masonry, coping and posts. [The terrace tests](../../../../tests/clubhouse.test.mjs) sample the graded surface around all three bases.

## Ground photograph checks

Five photographs supplied by the user supplement the older flyovers. The repository includes the [five estimated cameras](../../../../worlds/teven/ground-views.json) and [landmarks for the shop and terrace](../../../../worlds/teven/ground-controls.json). The photographs remain private. Each entry stores a position, aim, up vector, vertical field of view and aspect ratio. Indexing starts at zero. Render in the listed aspect ratio or the vertical and horizontal angles will disagree.

| Index | Evidence | Use |
| --- | --- | --- |
| 0 | IMG_2511, 3:4 portrait | The glass shop faces the course. Use the mullions, display ends, bunkers, tree trunks and green as sight lines. |
| 1 | IMG_2512, 16:9 | Sheltered terrace, ninth green, standing water, tree line and road. Compare the flag and bunker silhouettes with index 0. |
| 2, 3 | IMG_2520 and IMG_2521, 3:4 portraits | The forward ninth tee from the same point with two lenses. Use both to check the roof, overhead span and tree gaps. |
| 4 | IMG_2513, 9:16 portrait | Forward second tee. Locate the markers, watercourse, flowering tree and distant ridge. |

Use the original image orientation. Estimate camera height above the generated ground or deck. Fit focal length, yaw, pitch and roll by projecting identifiable points and minimising their pixel residuals. Keep tall features as angular checks unless their base and height are independently known. A different phone lens from the same position constrains the field of view but adds no stereo baseline. The model uses a pinhole approximation for the wide lens. The live menu moves the cameras slightly to frame the golfers across different screens.

```sh
export Q='&day=2026-12-23&hour=9.11&quality=high&weather=rain&people=0'
SIZE=1200x1600 npm run shot -- shots/ground '@worlds/teven/ground-views.json#0'
SIZE=1600x900 npm run shot -- shots/ground '@worlds/teven/ground-views.json#1'
SIZE=900x1600 npm run shot -- shots/ground '@worlds/teven/ground-views.json#4'
Q='&day=2026-12-23&hour=11.165&quality=high&weather=showers' SIZE=1200x1600 \
  npm run shot -- shots/ground '@worlds/teven/ground-views.json#2,3'
unset Q
```

To refit the first two views, feed the saved image coordinates to the [camera solver](../../../../tools/video-pose.py). No photographs are needed to repeat the fit. The numbers in `pixelSigma` express uncertainty along the horizontal and vertical axes, in pixels. Window posts get more weight than distant bunker centres. The optional `prior` constrains the eye in metres, yaw, pitch and roll in degrees and focal length in pixels. The output contains just the two refitted views, so retain entries 2–4 when updating the complete camera list.

```sh
uv run tools/video-pose.py teven worlds/teven/ground-controls.json .cache/review/shop
SIZE=900x1200 Q='&weather=rain&hour=9.11&people=0' npm run shot -- shots/ground '@.cache/review/shop/cameras.json#0'
```

The four window corners fit to within five pixels at 600 × 800. The ninth cup is excluded from this camera fit. Its residual is 23.86 pixels in the shop and 15.28 in the 1024 × 576 terrace view. The same photographs informed the modelled location of the cup, so treat these as consistency checks. Before recalibrating the green, compare all three tiers, the silhouettes of the bunkers, the drainage after a shower and the slope of the actual putt. Use the middle tier for the cup and allow for uncertainty near the upper lip where the flyover has limited coverage.

Compare the two tee sets in [card.js](../../../../worlds/teven/card.js). White 1, 3, 4 and 8 use mapped locations. White 2 and 9 are estimated from the photographs. Other white locations are approximate. The secondary flight links to the measured path beyond the tee. The conductor shape follows both lens views. The supports now span from the verge near (6.45, 13.63) to (97.29, 159.00). Extending the same catenary towards the verge preserves the surveyed portion. The endpoint heights and sag are estimates. The wires are for visualisation only.

The [viewer](../../../../worlds/teven/views.js) lowers both ninth approaches by up to 0.41 m near x = 52 to clear the modelled lines. The measured path and registration report stay intact. The [browser check](../../../../tools/test-viewer.mjs) samples each route against the ground and the full segments of each conductor. The visual clearance test applies only to these virtual cameras.

The mapped ninth hole line ends at (−42.05, 58.79). A fitting against the first two photographs favours a cup nearer the northern side. The recipe uses (−39.62, 53.36), keeping the putt on the same tier. A smooth ramp and a lower shoulder on the bunker side give a closer match to the two views. The modelled 2.4 m putt rises about 10 mm. A daily pin can move. The cup, flag shadow, ball path and closing cameras all reference the model pin. After moving it, check the last two seconds of the shot from close to turf level.

The glazed shop is at the right of the clubhouse as seen from the green. The bar sits to its left, with the covered outdoor area farther left. Compare the [clubhouse](https://www.tevengc.com.au/clubhouse) and [pro shop](https://www.tevengc.com.au/pro-shop) pages with the view through the window. Interior dimensions, fittings and the back of the building are inferred. Private photographs stay outside the application, gallery and movie.

## Recover an isolated aerial view

The introductory film cuts between unrelated locations. For its wide view at 4.2 seconds use the nine controls and three independent checks in [overview.json](../../../../worlds/teven/overview.json). These are measured pixel coordinates on the 1440 × 810 frame. This procedure needs only the observations and baked terrain.

```sh
uv run --python 3.13 tools/video-pose.py teven worlds/teven/overview.json .cache/review/hero
SIZE=1440x810 Q='&people=0&hour=7.48' npm run shot -- shots/check '@.cache/review/hero/cameras.json#0'
```

The fit estimates a pinhole camera, including roll and focal length, then intersects sightlines with the first visible DEM surface. It cannot recover an object’s height from a single frame. The three independent residuals were 8.95, 2.62 and 16.43 pixels. The road junction missed by about 16 pixels even as a control. [The entrance](../../../../worlds/teven/arrival.js) therefore follows mapped ways 469866627 and 1137374302. The video guides the stonework, palm, parking strips and approximate extent of the planting beyond the drive. The iron initial is a simple generated detail.

Sparse measurements are enough to rebuild and relight this scene. Feed-forward reconstruction and splatting remain optional experiments with separately authorised data. See [camera and geometry sources](sources.md#cameras-and-geometry-from-video).
