# Golfers, garments and motion capture

Run at the repository root with Node.js 24, `npm ci`, ImageMagick 7 and [uv](https://docs.astral.sh/uv/). The viewer already has all the baked figures and motions. Use the commands here to reproduce them, change a fit or integrate a new recording. Work in a separate folder until the mesh, textures, motion and shadows agree.

## Pick the right source

- The six Fairway golfers use the CC0 mesh, morphs, rig data and textures from [MPFB 2.0.18](https://github.com/makehumancommunity/mpfb2/blob/master/LICENSE.md) and the [MakeHuman system asset pack](https://static.makehumancommunity.org/assets/assetpacks/). [players.py](../../../../figures/players.py) contains the archive URLs, SHA-256 digests, profiles and texture selections. The first build fills `.cache/figures/`. The run checks the archives even on a cache hit.
- The shared 34-bone rest skeleton comes from the local `Male_Adult_01.bin` and `Female_Adult_12.bin` in [public/people](../../../../public/people/). Preserve the [Microsoft Rocketbox](https://github.com/microsoft/Microsoft-Rocketbox) and [conversion](https://github.com/ch-bas/rocketbox-threejs/releases) notices. See [the base kit instructions](../../../../README.md#people) before changing those models. Use `?people=legacy` to check the earlier characters and `?people=0` to review just the world.
- The faces are fictional adults. [Portrait descriptions](../../../../figures/references/prompts.md), the generated front and profile sheets and their landmarks are in `figures/references/`. Only the packed models and textures are needed by the viewer. For source terms see [credits](../../../../public/credits.html).

## Fit a player

```sh
OPENBLAS_NUM_THREADS=1 uv run --python 3.13 figures/players.py --out .cache/review/people --rays 112 1
cmp .cache/review/people/Fairway_01.bin public/people/Fairway_01.bin
cmp .cache/review/people/Fairway_01.webp public/people/Fairway_01.webp
```

Use numbers 1 through 6 or omit the numbers to fit all six. The production assets use 112 rays per vertex for occlusion. The default is 64. Use `--rays 0` to check proportions quickly and `--geometry-only` only when the existing atlas and UVs still match. Without `--out` a standard run replaces assets in `public/people/`.

1. Adjust the player's profile and check both the rest silhouette and the bent stance. The bake shapes the body, fits the head, curls the fingers, dresses the player, reduces bone influences to four and packs three levels of detail. Stay below 65,536 vertices. The current models have about 88–96 thousand triangles up close, 13,200 in the middle and 2,750 at distance.
2. [tailoring.py](../../../../figures/tailoring.py) generates the shoulder and sleeve panels, folded collars, cuffs, seams, shirt body, waistband, belt, fly, pocket edges and hems. Check how the weights cross an armhole before editing the shader. [footwear.py](../../../../figures/footwear.py) supplies shoes and socks. Match the tread chart in [footing.js](../../../../src/kit/life/footing.js). [groom.py](../../../../figures/groom.py) adds tied hair through the opening in [the cap](../../../../src/engine/caps.js).
3. Keep the `.bin` and 2048 × 3072 WebP together. The upper square holds the base skin, hair and eyes. The last third holds the portrait projection. Garment charts drive [sportswear](../../../../src/engine/players/sportswear.js) and [wardrobe](../../../../src/engine/players/wardrobe.js). Change the combinations in [outfits.js](../../../../src/engine/players/outfits.js). Compare an overcast view with a low side light to distinguish texture from relief.
4. [drape.js](../../../../src/kit/life/drape.js) stores eight fit and joint parameters in rows 106 and 107 after posing. It uses these to gather cloth at the shoulders, waist and knees. [people.js](../../../../src/kit/life/people.js) applies the same pose to the visible surface and shadow. This is a reproducible deformation at any sample time. There is no dynamic cloth collision solver. Watch hems, elbows and caddies at the extremes of each movement.

## Refit a portrait

Run this only for a new reference or changed head shape. A normal build uses the reviewed landmarks already stored with the sheets.

```sh
OPENBLAS_NUM_THREADS=1 uv run --python 3.13 figures/players.py --neutral --rays 0 1
node figures/front.mjs 1
uv run --python 3.12 figures/landmarks.py 1
```

[front.mjs](../../../../figures/front.mjs) opens its own headless Chrome and renders a 1000-pixel square at 0.3 mm per pixel, eyes at row 500. [landmarks.py](../../../../figures/landmarks.py) uses Python 3.12 and a hash-checked MediaPipe face model to find 478 points in the neutral render and the frontal half of the sheet. Check the output in `.cache/portraits/neutral/`. The measured mesh anchors can move slightly with the neutral render. Keep the original reviewed anchors for an exact rebake.

For a new sheet, mark the profile's outer eye and ear on the right half with `--profile EYE_X EYE_Y EAR_X EAR_Y`, measured in pixels from the top left of the **full** sheet. Otherwise the tool reuses `outer` and `ear` for a sheet of matching size. Review before copying the JSON to `figures/references/actor1.json`. [portraits.py](../../../../figures/portraits.py) uses these points to fit the geometry and project the appearance. Check the ears, jaw, nose, neck blend, eyelids, cap and hairline from three angles.

## Reproduce the performances

```sh
OPENBLAS_NUM_THREADS=1 uv run --python 3.13 figures/fairway.py "$HOME/Downloads" --output .cache/review/round.json
OPENBLAS_NUM_THREADS=1 uv run --python 3.13 figures/capture.py --chip "$HOME/Downloads/Golf Chip.fbx" --output .cache/review/captures.json
cmp .cache/review/round.json src/engine/players/round.json
cmp .cache/review/captures.json src/engine/players/captures.json
```

The first command uses eight supplied [Mixamo](https://www.mixamo.com/) exports. [read-chip.mjs](../../../../figures/read-chip.mjs) reads the FBX hierarchy. [fairway.py](../../../../figures/fairway.py) checks the rate and length, aligns the shoes, blends preparation into each stroke and converts the poses to rig targets. For a replacement recording, inspect the address, transition and actual low point again. File names alone do not identify a take. All frame numbers below are zero-based at 60 Hz.

| Action | Local files and edit | Contact frame after joining |
| --- | --- | --- |
| First tee, `drive` | Last 126 of 549 frames of `Golf Drive Setup.fbx` and first 154 of 205 of `Golf Drive (1).fbx` | 195 |
| Fourth tee, `full` | Frames 312 through 643 of the 927-frame `Golf Drive.fbx` | 195 |
| Eighth, `pitch` | First 214 of 239 of `Golf Chip (1).fbx` | 86 |
| Ninth, `putt` | Last 138 of 771 of `Golf Pre-Putt.fbx` and 145 of `Golf Putt.fbx` | 195 |
| Walking groups | `Walking.fbx`, 63 samples over 62 frame intervals | Footfalls |
| Ninth after the drop | `Golf Putting Victory.fbx`, 413 samples, selected for the film | Fist pump |

The second command rebakes four 120 Hz optical captures by the [Carnegie Mellon Graphics Lab](https://mocap.cs.cmu.edu/) with support from NSF EIA-0196217. Drives are `64_01` and `64_08`, putts are `64_12` and `64_15`. [capture.py](../../../../figures/capture.py) lists the pinned mirror and digests and uses `.cache/mocap/`. The optional earlier `Golf Chip.fbx` with skin supplies the alternate chip. Omitting it preserves an existing chip at the output path if present. Keep source FBXs, C3Ds and account information outside the app. Check applicable terms before sharing motion data.

## Check arm, club and ground contact

[Teven dressing](../../../../worlds/teven/dress.js) assigns the takes. [mocap.js](../../../../src/engine/players/mocap.js) reads 53 packed channels per sample and supplies interpolated motion. In the FBXs, the shaft direction is inferred from the two hand frames. [swing.js](../../../../src/engine/swing.js) adapts the stance, elbow planes, reach and grip to the actor and lie. [golf.js](../../../../src/engine/golf.js) positions the club, player and ball. The [ball simulation](../../../../src/engine/ball.js) computes carry, bounces and roll. [The film camera](../../../../worlds/teven/film.js) tracks the flight with a separate clock once the ball leaves the club.

On the first tee the fitted club starts moving back near sample 135, turns at 177 and makes contact at 195 in the joined 60 Hz capture. The solver borrows 12 frames from setup to give 54 frames back and 18 down. This follows the three-to-one timing reference in [Garmin’s swing tempo guide](https://www8.garmin.com/manuals/webhelp/truswing/EN-GB/GUID-CC3A61DE-E455-4192-9DA6-C8B0B4EC4A07.html). Keep the native downswing and release together. The FBX has no club markers, so the lower arc is a fit through the ball. Measure the club after fitting the grip, at a higher rate than the display. The [motion tests](../../../../tests/mocap.test.mjs) check tempo, head speed, contact and finish at 240 Hz.

[grip.py](../../../../figures/grip.py) fits the fingers before simplifying the hand skeleton. The two grip frames have opposite handedness. Preserve the negative determinant on the left and positive one on the right. Check the centre at local `(0.082, 0.025, 0)` metres. Each hand sits 42 mm from the centre along the shaft.

```sh
DEBUG_GOLF=1 node --test tests/mocap.test.mjs tests/fairway.test.mjs tests/equipment.test.mjs tests/film.test.mjs
npm run test:browser
SIZE=1920x1080 FRAMES=24 Q='&quality=high' npm run shot -- shots/review tee golfers putt view:chip
```

Run the last command with the dev server open. [The stroke checks](../../../../tests/mocap.test.mjs) sample both arms, knee separation, soles and grips through the movements and the ninth-hole celebration. Inspect the backswing, crossover, impact and finish from behind and face on. Check the actual skin and both sleeves as well as joint distances. The browser run builds the production bundle, so schedule it outside a recording.

On the ninth green, inspect the player in the sage polo on the bank behind the flag. The turf rises about 65 mm across one shoe. [Foot placement](../../../../src/kit/life/footing.js) samples the intended ankle position, compares the corners with the local slope and preserves a real stair edge. Check the skinned soles against the ground throughout the idle motion. The target clearance is 2.8 mm. [Resting club heads](../../../../src/engine/players/clubs.js) and contact shadows follow the slope at their own positions. The [equipment tests](../../../../tests/equipment.test.mjs) check the underside of the actual putter and wedge meshes after rotation and scaling.

Groups waiting at a par-three tee take practice swings while a putting group occupies that green. During the ninth-hole celebration check the far lip of the green. A second ball or a second strike sound would mean the two groups are playing through each other.

## Follow a walking group

The paths on holes 2, 4 and 6 are illustrative. [The control points](../../../../worlds/teven/walks.js) start at each black tee in metres along and across the playing line. The third number narrows or widens the spacing between partners. [The path builder](../../../../src/engine/players/company.js) rounds the offsets around both bends. It measures the final arc length separately for each player. Vary foot phase and gaze independently while keeping the group together.

Inspect [the fourth](http://localhost:5173/?view=walk&hour=9.4). Use `&at=85` to start near a turn. In a still or a camera script, sample `W.crowd.walkAt(seconds, hole)` for the current body and trolley positions. The [viewer check](../../../../tools/test-viewer.mjs) follows all nine walkers at 10 Hz for 400 seconds. It checks speed, turn rate, trunk distance and clearance from other players, carts, sand, planted beds, tees, greens and water. The contact checks in [fairway.test.mjs](../../../../tests/fairway.test.mjs) exercise both uphill and downhill poses. Watch the feet and hand as the group changes direction.
