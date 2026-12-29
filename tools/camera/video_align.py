# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy", "scipy", "pillow"]
# ///
"""Fit a COLMAP flight to a survey. Optionally project the frames onto the DEM.

    python3 tools/camera/video_align.py teven work/h2 --hole 2 --mosaic work/h2.png
    python3 tools/camera/video_align.py teven work/h2 -- -232,227 17,122 work/test.png

Each camera in cameras.json is in the place's metres. Turn them into a route
for a story with

    python3 tools/camera/solve_to_route.py cameras work/h2/cameras.json -o hole-2.route.json

A pinhole projection approximates small radial distortion in the footage.

The two x,z pairs are approximate horizontal coordinates of the camera at
the first and last registered frames. Keep the generated image local. It is
a working map for measurement and contains parts of the source video.
"""

import argparse
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from registration import Survey, fit_flight, fit_hole, load_spec, quality


def mosaic(survey, data, folder, fit, target, step=0.25):
    # Only draw the local corridor. The JSON sidecar locates the image edges.
    cameras = fit.project(data["cams"])
    flat = cameras[:, [0, 2]]
    x0, z0 = np.floor(flat.min(axis=0) - 60)
    x1, z1 = np.ceil(flat.max(axis=0) + 70)
    w, h = int((x1 - x0) / step), int((z1 - z0) / step)
    gx, gz = np.meshgrid(
        x0 + (np.arange(w) + 0.5) * step, z0 + (np.arange(h) + 0.5) * step
    )
    cloud = fit.inverse(np.stack([gx, survey.height(gx, gz), gz], -1))
    accum, count = np.zeros((h, w, 3)), np.zeros((h, w))
    radial = float(data.get("radial", 0))
    for i in range(0, len(cameras), 2):
        # Restrict each projection to the neighbourhood of this camera.
        col, row = (flat[i] - [x0, z0]) / step
        span = int(76 / step)
        crop = np.s_[
            max(0, int(row) - span) : int(row) + span,
            max(0, int(col) - span) : int(col) + span,
        ]
        q = (cloud[crop] - data["cams"][i]) @ data["R"][i].T
        far = q[..., 2] * fit.scale
        with Image.open(folder / "frames" / str(data["names"][i])) as image:
            im = np.asarray(image.convert("RGB"), float)
        ih, iw = im.shape[:2]
        with np.errstate(all="ignore"):
            norm = q[..., :2] / q[..., 2:]
            lens = data["f"] * (1 + radial * np.sum(norm**2, axis=-1))
            u, v = norm[..., 0] * lens + iw / 2, norm[..., 1] * lens + ih / 2
        visible = (
            (far > 4) & (far < 75) & (u > 2) & (u < iw - 3) & (v > 2) & (v < ih - 3)
        )
        pixels = im[v[visible].astype(int), u[visible].astype(int)]
        # Suppress the black side bars on the course films.
        weight = (pixels.max(1) > 14) / far[visible] ** 2
        accum[crop][visible] += pixels * weight[:, None]
        count[crop][visible] += weight
    out = np.zeros((h, w, 4), "uint8")
    valid = count > 0
    out[valid, :3] = accum[valid] / count[valid, None]
    out[..., 3] = valid * 255
    Image.fromarray(out).save(target)
    target.with_suffix(".json").write_text(
        json.dumps({"west": x0, "north": z0, "metresPerPixel": step}) + "\n"
    )


def export_cameras(folder, data, fit):
    # COLMAP looks down positive z with positive y pointing down the image.
    # Express the optical axis and up vector in the engine's right-handed frame.
    fov = np.degrees(2 * np.arctan2(data["dimensions"][1] * 0.5, data["f"]))
    cameras = {}
    path = fit.project(data["cams"])
    for name, eye, R in zip(data["names"], path, data["R"]):
        fwd, up = fit.matrix @ R[2], -fit.matrix @ R[1]
        cameras[int(Path(name).stem)] = {
            "eye": eye.round(5).tolist(),
            "aim": (eye + 30 * fwd).round(5).tolist(),
            "up": up.round(6).tolist(),
            "fov": round(float(fov), 5),
        }
    (folder / "cameras.json").write_text(
        json.dumps(cameras, separators=(",", ":")) + "\n"
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("world")
    parser.add_argument("folder", type=Path)
    parser.add_argument("--hole", type=int)
    parser.add_argument("--mosaic", type=Path)
    parser.add_argument("--spec", type=Path, help="flight notes; default: the place's survey/flights-source.json")
    parser.add_argument(
        "coords",
        nargs="*",
        help="manual start and end x,z pairs plus optional mosaic path",
    )
    # Keep the original command with a negative first coordinate working.
    argv = sys.argv[1:]
    if len(argv) >= 4 and "," in argv[2] and argv[2].startswith("-"):
        argv.insert(2, "--")
    args = parser.parse_args(argv)
    survey, folder = Survey(args.world), args.folder
    with np.load(folder / "points.npz") as archive:
        data = dict(archive)
    if args.hole and not args.coords:
        spec = load_spec(args.world, args.spec)
        fit = fit_hole(survey, data, spec, args.hole)
    elif not args.hole and len(args.coords) in (2, 3):
        start, end = (list(map(float, pair.split(","))) for pair in args.coords[:2])
        fit = fit_flight(survey, data, start, end)
        if len(args.coords) == 3:
            args.mosaic = Path(args.coords[2])
    else:
        parser.error("give --hole N or manual start and end pairs")
    export_cameras(folder, data, fit)
    pts, path = fit.project(data["P"]), fit.project(data["cams"])
    above = pts[:, 1] - survey.height(pts[:, 0], pts[:, 2])
    print(folder.name, quality(survey, data, fit))
    np.savez_compressed(
        folder / "world.npz",
        W=pts,
        C=data["C"],
        T=data["T"],
        above=above,
        cams=path,
        scale=fit.scale,
        rotation=fit.matrix,
        origin=fit.origin,
        offset=fit.offset,
        names=data["names"],
        f=data["f"],
        radial=data.get("radial", 0),
        R=data["R"],
    )
    if args.mosaic:
        mosaic(survey, data, folder, fit, args.mosaic)


if __name__ == "__main__":
    main()
