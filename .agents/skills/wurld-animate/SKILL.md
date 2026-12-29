---
name: wurld-animate
description: Put moving things in a WURLD place - a character walking a path with feet on the ground, crowds, clips and blends, keyframed and path-following objects, wind sway - and name them as subjects that cameras frame. Use when a film needs a walker or moving prop, or review reports feet_floating, feet_sunk, feet_sliding or subject_missing.
---

# Animate

Reference: [docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md), "Animation and effects" then "Characters" (every node, the data in `library/characters` and `library/motions`).
Everything is a function of time alone, so any frame cooks on its own and shots can start anywhere.

## A walker, complete

From `library/productions/tiny/places/tiny-walk/place.json`:

```json
"bones":   { "type": "skeleton_humanoid" },
"body":    { "type": "mannequin", "inputs": { "skeleton": "bones" }, "params": { "top": [0.7, 0.2, 0.15] } },
"walk":    { "type": "clip_procedural", "inputs": { "skeleton": "bones" } },
"path":    { "type": "curve", "params": { "points": "-8 0, 14 0" } },
"walking": { "type": "character_on_path",
             "inputs": { "geometry": "body", "skeleton": "bones", "clip": "walk", "path": "path", "ground": "ground" } },
"walker":  { "type": "subject", "inputs": { "in": "walking" }, "params": { "name": "walker" } }
```

then add `"walker"` to the `geometry` of `scene_output`. Curve points are `x z` pairs in metres.
`character_on_path` locks the clip's stride to the distance travelled, so feet do not slide,
and stands the figure on the `ground` input. `subject` is what lets a story say `"subject": "walker"`.

```sh
wurld nodes character      # character_on_path, character_load and their parameters
wurld nodes clip           # clip_load, clip_procedural, clip_blend, clip_retime, clip_ik, ...
wurld check library/productions/tiny/places/tiny-walk/place.json
wurld cook  library/productions/tiny/places/tiny-walk/place.json --frame 24 --node walker
wurld render library/productions/tiny/places/tiny-walk/place.json --frame 24 -o /tmp/walk.png --size 320x180 --samples 8
```

Render two frames half a second apart and LOOK: the figure must have moved along the path and changed pose.

## Telling the story about it

In the production's `story.json`: `"subjects": { "walker": { "heading": 90, "speed": 1.35 } }`
(compass heading of travel, metres a second). Templates use it to pick sides and lead room (`wurld-story`).
A templated shot carries on the place's clock from the previous shot in that place, so the walk is continuous.
The path must be long enough: speed times the seconds of all the shots in that place.

## What the pipeline measures

`wurld make <id> --stage animation` writes `animation/animation.json`: for each shot with a subject,
its track at 24 Hz, speed, heading, footfall times (they drive footstep sounds), and how fast the planted foot slides.
`wurld review <id>` then reports:

| Finding | Meaning | Fix |
| --- | --- | --- |
| `subject_missing` | the place has no subject of that name at that time | name it with a `subject` node; check the shot's `place` and `time` |
| `feet_floating`, `feet_sunk` | lowest point of the subject is off the ground under it | wire `ground` into `character_on_path`; for a standing figure use `clip_foot_plant` |
| `feet_sliding` | the lowest foot moves while it should be planted | let `character_on_path` set the pace instead of a `speed` that fights the clip; do not `follow_path` a walking clip |
| `screen_direction` | the subject crosses the screen the other way in the next shot | `wurld-story`, `wurld-camera` |

Per-shot changes go in `overrides/animation.json` (it may set `time`, `speed`, `params`, `seed`):

```json
{ "shots": { "beside": { "time": 4.0 } } }
```

## Beyond a walker

- Recorded bodies and clips: `character_load` (`rocketbox/male-adult-01`), `clip_load` (`rocketbox/male/walk`, `cmu/golf/drive`); licences in the README of `library/characters` and `library/motions`.
- Many people: `crowd`. Objects: `follow_path`, `transform_keys`. Plants in wind: `sway`.
- Cameras that travel with a subject: `wurld-camera`.
