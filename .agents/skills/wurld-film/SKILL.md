---
name: wurld-film
description: Make a whole film with WURLD from a brief, automatically. Runs the production pipeline (story, layout, assets, animation, fx, lighting, render, comp, edit, sound, deliver, QC) with `wurld make`, reads the review, fixes and repeats. Use for "make a film/animation/trailer of ...", to continue or re-render a production, or to find where a production stands. Points to the other wurld-* skills for each department.
---

# Make a film

A **production** is a folder: `library/productions/<id>/` with

| File | What |
| --- | --- |
| `production.json` | brief, format, look, titles, sound, deliverables, quality overrides |
| `story.json` | beats and shots; a shot may use a `template` (see `wurld-story`) |
| `cast.json` | characters: who stands where, their voices, acting shot by shot (`keys`, `walks`, `blinks`), and the `lines` they say. The `performance` stage speaks the lines (needs `flite` and `sox`) and the sound stage mixes them. Copy `library/productions/pip-and-moss` |
| `overrides/<department>.json` | small patches by shot id: `camera`, `lighting`, `animation`, `fx`, `edit`, `sound` |
| `places/`, `assets/`, `cameras/` | things only this film uses; they shadow the library. Places and assets are scripts (`place.js`) with their compiled `.json` |

Formats and every field: [docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md), section "Pipeline".
Start from `library/productions/tiny` (5 s to make; its place is `places/tiny-walk/place.js`) or `creek-walk` (three places, 24 s film).

Places and assets are **code**: short JavaScript modules that build node graphs (`wurld-place`, `wurld-asset`).
The story, the production file and the overrides are data and stay JSON. `wurld make` compiles every script
to the `.json` beside it before it plans, so edit the `.js` and run make; commit both files.

## The loop

```sh
cargo build --release -p wurld-cli          # once; the binary is target/release/wurld
wurld make tiny --dry-run                   # the plan, with times from measured costs
wurld make tiny                             # draft quality: small, fast, noisy
wurld review tiny                           # what QC found; exit code 1 if errors
```

1. **Write** `production.json` and `story.json` (`wurld-story`). Build what the story needs: places (`wurld-place`), assets (`wurld-asset`), walkers and motion (`wurld-animate`), weather and effects (`wurld-fx`).
2. **`wurld make <id> --stage layout`**, then LOOK at `layout/storyboard.png` with the Read tool: three panels a shot. Fix the story before paying for a render.
3. **`wurld make <id>`**. Every stage is cached by a hash of what it reads; a stopped run picks up where it stopped, and only what changed is redone.
4. **`wurld review <id>`**, then look at `qc/review.png` and `deliver/contact.png` (`wurld-review`). Apply fixes, go to 3.
5. When draft is clean: `--quality preview`, then `--quality final`. Each quality has its own run folder and cache.

Runs go to `renders/<id>/<quality>/` beside the library (`-o` moves them). In it:
`story/shots.md`, `layout/storyboard.png`, `layout/animatic.mp4`, `assets/assets.png`,
`animation/animation.json`, `fx/fx.json`, `lighting/look.json`, `comp/frames/`, `edit/edl.json`,
`sound/mix.wav`, `deliver/film.mp4`, `deliver/poster.png`, `deliver/contact.png`, `deliver/report.md`,
`qc/qc.json`, `qc/review.png`, `manifest.json` (what ran, when, from what).

## Useful switches

```sh
wurld make tiny --stage render      # that stage and what it needs, then stop
wurld make tiny --shot beside       # one shot: render and comp it alone (comp/shots/beside.mp4)
wurld make tiny --force --stage sound
wurld status tiny                   # done, stale or missing, per stage
wurld make tiny --jobs 1            # on a busy machine
```

## Quality and time

| Quality | Size | Rate | Samples | Use |
| --- | --- | --- | --- | --- |
| `draft` | 1/6 | 12 fps | 4 | timing, framing, continuity |
| `preview` | 1/2 | story fps | 16 | look and motion |
| `final` | full | story fps | 64 | delivery |

A production may override any of these under `"quality": { "draft": { ... } }`.
Cost is almost all rendering, and it is per place: at draft (320x180) a bare flat takes
about 1 s a frame on 4 busy cores, a forest about 8 s. Keep forest shots short while drafting.
`--dry-run` is honest once a place has been rendered once at that quality.

## With characters (learnt on `pip-and-moss`)

- Measure before you plan. Render six frames of the set with `wurld film` and read the seconds a take: two characters with fur and an oak cost about 8 s a frame at 320x180 on a busy 4-core machine, most of it posing and rebuilding hair, not tracing. Then pick size, `fps` and `play_fps` (on twos or threes) to fit the budget; `timings.md` in the run folder says what each stage and shot really cost.
- Keep the set cheap and lit: no trees between the sun and the cast, far trees static and only where the camera looks, character `quality` 0.1 for wide shots, `motion: false` on characters unless you need motion blur.
- One clock: give every acted shot `"time": "continue"` so the performance runs through the cuts. Write walks in the place's metres; keep `at` and `facing` in `cast.json` the same as the place's transforms.
- A hiding character in shade disappears. Check the storyboard for every beat that depends on seeing a face, and raise the place's exposure for faces rather than the sky.
- Read `performance/performance.md` for line lengths before timing shots: Flite's "Hello." is a full second.

## Rules

- Never judge a film from numbers alone: open the sheets.
- Fix causes in the production's files, not in `renders/`; in a place or asset, fix the `.js`, never the `.json` beside it.
- Sound is synthesised from the scenes (wind by weather, water by distance, rain, footsteps from the walk); `overrides/sound.json` adds cues. See "Pipeline" for the form.
