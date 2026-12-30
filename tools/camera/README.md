# Cameras from footage

Turn a drone or handheld video of a real place into a WURLD camera route, so
a shot can fly the path the real camera flew. These are Python tools because
the solve is COLMAP's; the route they write is plain JSON that any story can use.

```
video ──video_sfm.py──▶ points.npz ──video_flights.py / video_align.py──▶ flights.json / cameras.json
                        (COLMAP's own scale)   (fit to the place's survey)        │
COLMAP text model (any solver) ───────────────────────────────────────────────────┤
                                                                solve_to_route.py ▼
                                                                    <name>.route.json
```

| Tool | Does | Needs |
| --- | --- | --- |
| `solve_to_route.py` | COLMAP text model, `cameras.json` or `flights.json` to a route | standard library |
| `video_sfm.py` | Sparse reconstruction of a video (`points.npz`, COLMAP model) | pycolmap, ffmpeg |
| `registration.py` | Fits a flight to a place's survey terrain (scale, heading, height) | numpy, scipy |
| `video_flights.py` | All the flights of a place: fit, check, 17 equal-time points each | numpy, scipy |
| `video_align.py` | One flight: `cameras.json` (eye, aim, fov per frame), optional ground mosaic | numpy, scipy, pillow |
| `video_pose.py` | One still camera from surveyed points seen in one frame | numpy, scipy |
| `video_canopy.py` | Tree crowns the flights saw that the survey lacks | numpy, scipy |

## Route from a solve you already have

A COLMAP solve has no scale, heading or origin. Give three or more control
cameras whose position in the place you know (metres; x east, y up, z south):

```sh
colmap model_converter --input_path sparse/0 --output_path sparse/txt --output_type TXT
echo '{"000003.jpg": [-40, 22, 60], "000042.jpg": [0.6, 19.5, 55.9], "000120.jpg": [80, 13, 25]}' > controls.json
python3 tools/camera/solve_to_route.py colmap sparse/txt --controls controls.json --fps 2 -o cameras/flyover.route.json
```

It refuses a fit whose worst control is more than `--max-residual` (1 m) out.
`--transform scale,yaw,x,y,z` gives the fit directly instead.

## Route from a place with a survey

When the place has a height survey (`library/places/<place>/survey/geo.{json,bin}`)
no control cameras are needed: the reconstructed turf is laid on the terrain.

```sh
python3 tools/camera/video_sfm.py hole_1.mp4 work/h1 2 672 --radial .015 --pair 8 24
python3 tools/camera/video_flights.py teven work --spec tools/camera/examples/teven-flights-source.json
python3 tools/camera/solve_to_route.py flights work/flights.json --flight 1 -o cameras/hole-1.route.json
```

`video_flights.py` stops when a fit is poor (median height error over 1.5 m,
a camera under 1 m from the ground, fewer than 90% of frames registered, or
over 1 px reprojection error) and writes `work/quality.json`.

## Using a route

In a production's story, any shot may name it; the keys are stretched to the
shot's length:

```json
{ "id": "flyover", "place": "teven", "duration": 6, "route_file": "cameras/hole-3.route.json" }
```

Or paste `keys` into a plain story's `"camera": { "type": "keys", "keys": [...] }`.

## Tests

The registration test uses NumPy, SciPy and Pillow to check both `video_flights.py`
and `video_align.py`. Run `uv run tools/camera/test_registration.py` to get those
dependencies in an isolated environment, or use an existing Python environment below.

```sh
python3 tools/camera/test_solve_to_route.py   # synthetic COLMAP solve; legacy Teven flights
python3 tools/camera/test_registration.py     # synthetic flight over the real Teven survey
```

`video_sfm.py` has not been run in this repository's build container (no
pycolmap there); it is the legacy script with its paths changed.
