---
name: wurld-render
description: Render stills and films with WURLD's path tracer and control the result - size, samples, noise and denoising, exposure and grade (looks, LUTs), motion blur, time of day and weather, speed. Use to look at a place or asset, compare looks, find why a frame is dark, blown or noisy, or make a render faster.
---

# Render

Reference: [docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md), "Rendering and compositing" (what is drawn, the light scale, grading, speed, known gaps).

## Stills

```sh
wurld render library/places/pebble-flat/place.js -o /tmp/flat.png --size 320x180 --samples 8
wurld render library/places/pebble-flat/place.js -o /tmp/flat.png --size 320x180 --samples 8 \
    --set hour=17 --set stones=900 --camera main --exposure 0.5
wurld render library/places/pebble-flat/place.js -o /tmp/flat.exr --size 320x180 --samples 8 --no-denoise
wurld render library/assets/rock/boulder.js -o /tmp/boulder.png --size 256x256 --samples 16
```

`.png` is the graded picture; `.exr` the linear frame with its layers. The last line printed says
where the time went: `cook 0.00 s, render 1.24 s, finish 0.24 s`. LOOK at the picture with the Read tool.

## Films

For Teven in the Rust WebGPU viewer, follow [the Max capture steps](../wurld-film/SKILL.md#capture-teven-with-the-rust-viewport). Other whole films use the production pipeline (`wurld-film`). To render one story or shot directly, run

```sh
wurld film library/places/pebble-flat/morning.story.json --list
wurld film library/places/pebble-flat/morning.story.json --draft --frames 0..2 \
    --size 160x90 --cache /tmp/takes -o /tmp/first.mp4          # frames count from the start of the film
wurld film library/places/pebble-flat/morning.story.json --draft --shot rise --frames 240..242 \
    --size 160x90 --cache /tmp/takes                             # takes only, nothing encoded
```

Takes are cached by content, so a stopped film resumes and an unchanged shot costs nothing.

## Dials

| Want | Turn |
| --- | --- |
| Less noise | `--samples` (noise halves for four times the samples); keep the denoiser on; avoid tiny bright lights |
| Faster | smaller `--size` first, then fewer samples; `--bounces 3`. In the forests, cooking (2.5 s) and tracing instances dominate; `tree_lod` did not help when measured |
| Brighter or darker | `--exposure` in stops; in a production, `look.grade.exposure`, or per shot `overrides/lighting.json` |
| Another mood | `--set hour=6.5`, `--set weather=mist` (what a place offers: its `params`) |
| A look | `--grade grade.json`: `exposure`, `contrast`, `saturation`, `temperature`, `tint`, `bloom`, `vignette`, `grain`, `lut` (see `wurld_render::comp::Grade`) |
| Motion blur | `--shutter 0.02` on a still (seconds); films blur by default (`--shutter 0.5` of a frame) |

In a production, the look is `production.json`:

```json
"look": { "grade": { "exposure": 0.2, "saturation": 1.05 }, "shots": { "valley": { "exposure": 0.6 } }, "auto_exposure": true }
```

`auto_exposure` lets the lighting stage even shots out towards the film's median brightness (within 0.7 stops),
from the layout frames; `lighting/lighting.json` says what it did to each shot.

## Measured cost

4 busy CPU cores, no GPU, 320x180:

| Scene | Samples | Seconds a frame |
| --- | --- | --- |
| `pebble-flat` (15k triangles, 400 instances) | 4 to 8 | 0.7 to 1.5 |
| `fernwater`, `teven` (forest, millions of instances) | 4 | about 8 (cook 2.5, render 5.3) |
| an asset in the studio, 256x256 | 16 | 1.6 |

Cost grows with pixels times samples; cook time does not. `wurld make --dry-run` predicts a film from such measurements.

## When a frame is wrong

- **Black**: the camera is inside something or under the ground (`wurld-camera`), or the hour is night without lights.
- **Blown**: lower exposure; a sun at noon on pale ground needs about -0.5.
- **Noisy at many samples**: a small strong light or a glossy caustic; make the light bigger or the surface rougher.
- **Flicker between frames**: too few samples for the denoiser to hold; double them for that shot.
`wurld review` finds all four by frame number (`wurld-review`).
