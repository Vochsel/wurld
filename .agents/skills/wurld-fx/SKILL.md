---
name: wurld-fx
description: Add effects and weather to a WURLD place or shot - rain, snow, dust, particles, sparks, smoke and fire, flocks, projectiles, ripples and splashes, rope and cloth - and the procedural sound that goes with them. Use when a shot needs atmosphere or an event (impact, splash), to set weather per shot, or when simulations are slow or differ between runs.
---

# Effects

Reference: [docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md), "Simulations" (every node, their limits).
Ready-made effect assets are under `library/assets/fx/` (`wurld assets | grep fx/`).

```sh
wurld nodes rain           # one node with its inputs and parameters; also: particles, smoke, dust, flock, cloth
wurld render library/assets/fx/campfire.json --frame 48 -o /tmp/fire.png --size 256x256 --samples 16
```

## Two kinds

| Kind | Nodes | Cost |
| --- | --- | --- |
| **Closed form**: any frame cooks alone | `rain`, `snow`, `dust`, `ripples`, `sway`, `projectile`, `flock` | cheap; safe anywhere in a film |
| **Simulated**: each frame needs the one before, from `start_frame` | `particles`, `smoke`, `debris`, `rope`, `cloth` | frame N costs N steps the first time; a shot starting at 60 s steps through 60 s |

So give a simulated effect a `start_frame` just before its shot (place time is the shot's `time`), keep
shots with simulations short, and keep `substeps` low while drafting. All randomness is hashed from seed, frame
and element id: the same inputs give the same frames on every run and machine.

## Weather per shot

Weather is a place parameter that shots set: `"weather": "rain"`, `"hour": 6.5` in the story, or in
`overrides/lighting.json`. What a place offers is in its `params` (fernwater: clear, coastal, mist, overcast, rain,
golden_hour, night). Rain or snow that follows the camera is a `rain` or `snow` node wired into the scene with the ground as input.

## In the pipeline

`wurld make <id> --stage fx` steps every shot's simulations through its frames once (so a broken
simulation fails here, before rendering), and writes `fx/fx.json`: per shot the simulated and closed-form effect
nodes found, the weather, loose particle counts, how near the camera is to water and how high above ground.
The sound stage reads that file. Per-shot changes go in `overrides/fx.json` (`params`, `weather`, `seed`).

## Sound that follows the scene

`sound/mix.wav` is synthesised, never sampled, and the same every run:

| Heard | From |
| --- | --- |
| wind | every shot, by its weather: light in `mist` and `night`, strong in `overcast`, `coastal`, `rain` |
| water | distance from the camera to the nearest water surface |
| rain | weather `rain` |
| footsteps | the footfalls the animation stage found |
| impacts, splashes | cues you add |

Add or adjust in `overrides/sound.json`; `sound/plan.json` shows every bed and cue that was mixed:

```json
{ "cues": [{ "shot": "beside", "at": 1.2, "kind": "impact", "gain": 0.8, "pan": -0.3 }],
  "shots": { "beside": { "wind": 0.5, "footsteps": 1.5 } } }
```

`kind` is `footstep`, `impact` or `splash`; `at` is seconds into the shot. Levels for the whole film
(`wind`, `water`, `rain`, `footsteps`, `impacts`) are `sound.levels` in production.json; 0 silences a layer.

The mix is normalised to `sound.loudness` of production.json (default -18 LUFS) with peaks under -1 dB;
`wurld review` reports `silent`, `loudness` and `peak` findings.
