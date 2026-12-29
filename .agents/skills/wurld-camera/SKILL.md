---
name: wurld-camera
description: Place and move cameras in WURLD - framing a subject by shot size, bearing and thirds, routes, orbits, handheld, the camera_* nodes - and extract camera paths from real footage (COLMAP solve to WURLD route with tools/camera). Use when a shot is badly framed, a subject is out of frame or occluded, the camera is under ground or inside something, or to match a real drone or handheld move.
---

# Cameras

Reference: [docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md), "Stories" (camera moves) and "Cameras" (nodes).
Bearings are compass degrees **from the subject to the camera**: 0 north (-z), 90 east (+x).

## In a story shot

```json
"camera": { "move": "view", "view": "main" }
"camera": { "move": "route", "route": "overview", "from": 0.1, "to": 0.3 }
"camera": { "move": "orbit", "target": [0, 1, 0], "distance": 12, "height": 4, "from": 200, "to": 260 }
"camera": { "move": "frame", "subject": "walker", "size": "full", "to_size": "wide",
            "bearing": 180, "to_bearing": 150, "elevation": 8, "thirds": 0.5 }
"camera": { "move": "keys", "keys": [{ "time": 0, "position": [0, 2, 10], "target": [0, 1, 0], "fov": 40 }] }
```

`frame` is the workhorse: it measures the subject's bounds in the cooked scene every frame and
puts the camera where the subject fills the frame as the `size` says (`extreme_wide`, `wide`, `full`,
`medium`, `close_up`, `extreme_close_up`). `thirds` -1..1 shifts the subject sideways (lead room),
`thirds_vertical` up or down. `"handheld": { "amount": 0.4 }` on the shot adds drift and shake.
Templates (`wurld-story`) write these for you. Names of a place's cameras and routes:

```sh
wurld cook library/places/fernwater/place.json | grep cameras:     # cameras: main, stream, canopy, debug
grep -A4 scene_route library/places/fernwater/place.json | grep name   # its routes: overview
wurld nodes camera            # the camera_* nodes, for cameras built into a place
```

## Fixing a camera a review complained about

Put a patch in the production's `overrides/camera.json` (it may set `camera` and `handheld`):

```json
{ "shots": { "beside": { "camera": { "elevation": 12, "bearing": 200 } } } }
```

| Finding | Usual fix |
| --- | --- |
| `subject_out_of_frame` | a wider `size`, or `thirds` nearer 0 |
| `subject_occluded` | change `bearing` by 30 to 60 degrees, or raise `elevation` |
| `camera_below_ground`, `camera_on_ground` | raise `elevation` (frame) or `height` (orbit); for routes, edit the keys |
| `camera_inside_geometry` | move away: a wider size or another bearing |
| `line_cross` | the finding's own patch mirrors the bearing |

Check one shot quickly: `wurld make <id> --shot beside`, then look at `comp/shots/beside/frames/`.

## Camera from footage

`tools/camera/` turns a solved camera path into a route file; the workflow, inputs and checks are in
[tools/camera/README.md](../../../tools/camera/README.md). The short of it:

```sh
# 1. Solve the video (needs pycolmap), or bring any COLMAP text model (images.txt, cameras.txt).
python3 tools/camera/video_sfm.py flyover.mp4 work/h1 2 672 --radial .015
# 2a. A solve has no scale or place. Give three or more cameras whose position you know, in metres:
python3 tools/camera/solve_to_route.py colmap sparse/txt --controls controls.json --fps 2 \
    -o library/productions/<id>/cameras/flyover.route.json
# 2b. Or, where the place has a height survey, fit the flight to the terrain instead:
python3 tools/camera/video_flights.py teven work --spec tools/camera/examples/teven-flights-source.json
python3 tools/camera/solve_to_route.py flights work/flights.json --flight 1 -o cameras/hole-1.route.json
# The flights already solved for Teven:
python3 tools/camera/solve_to_route.py flights legacy/worlds/teven/flights.json --flight 3 \
    --span 0.1 0.4 --keys 9 --fps 1 --look-ahead 60 --look-down 14 -o cameras/hole-3.route.json
```

Use it in a production's story; the keys are stretched to the shot's length:

```json
{ "id": "fairway", "place": "teven", "route_file": "cameras/hole-3.route.json", "duration": 3.5 }
```

Check the tools: `python3 tools/camera/test_solve_to_route.py` and `python3 tools/camera/test_registration.py`.
A route's `source.residual_m` says how well the controls fitted; over about 1 m, distrust it.
