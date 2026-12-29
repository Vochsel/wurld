# /// script
# requires-python = ">=3.11,<3.15"
# dependencies = ["numpy", "scipy"]
# ///
"""Turn local COLMAP reconstructions into small camera guides for a world.

    python3 tools/camera/video_flights.py teven work
    python3 tools/camera/video_flights.py teven work --videos footage

--videos reconstructs missing holes from local hole_1.mp4, ... files.
The place's lens, initial pairs and measurements are in its flight notes
(--spec). The result, <work>/flights.json, goes to solve_to_route.py.
"""

import argparse
import json
import subprocess
import sys
from pathlib import Path

import numpy as np
from registration import ROOT, Survey, controls, fit_hole, intersection, load_spec, quality
from scipy.ndimage import gaussian_filter1d


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("world")
    parser.add_argument("work", type=Path)
    parser.add_argument("--videos", type=Path)
    parser.add_argument("--spec", type=Path, help="flight notes; default: the place's survey/flights-source.json")
    parser.add_argument(
        "--output", type=Path, help="where to write; default <work>/flights.json"
    )
    parser.add_argument(
        "--threads", type=int, default=4, help="threads for reconstruction"
    )
    args = parser.parse_args()
    spec = load_spec(args.world, args.spec)
    survey = Survey(args.world)
    output, report = {}, {}
    for i, (one, two) in enumerate(spec["initialPairs"], 1):
        folder = args.work / f"h{i}"
        numbers = folder / "points.npz"
        if not numbers.exists() and args.videos:
            subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "tools/camera/video_sfm.py"),
                    str(args.videos / f"hole_{i}.mp4"),
                    str(folder),
                    str(spec["fps"]),
                    str(spec["lens"]["focal"]),
                    "--radial",
                    str(spec["lens"]["radial"]),
                    "--pair",
                    str(one),
                    str(two),
                    "--threads",
                    str(args.threads),
                ],
                check=True,
            )
        with np.load(numbers) as archive:
            data = dict(archive)
        opts = spec.get("anchors", {}).get(str(i), {})
        anchors = opts.get("landmarks", [])
        fit = fit_hole(survey, data, spec, i)
        stats = quality(survey, data, fit)
        stats.update(points=len(data["P"]), errorPx=round(float(data["error"]), 3))
        if anchors:
            m, t = controls(survey, data, anchors)
            stats["controlResidualM"] = (
                np.linalg.norm(fit.project(m)[:, [0, 2]] - t, axis=1).round(2).tolist()
            )
        for mark in opts.get("measurements", []):
            point = fit.project(intersection(data, mark["pixels"]))
            stats[mark["feature"]] = point.round(2).tolist()
        if (
            stats["medianVerticalM"] > 1.5
            or stats["heightRangeM"][0] < 1
            or stats["frames"] < 0.9 * data["frames"]
            or stats["errorPx"] > 1
        ):
            raise ValueError(f"Review hole {i} before export: {stats}")
        # The runtime interpolates a curve using equal-time samples in local metres.
        # Keep footage, pixel colours and the much larger cloud out of the client.
        path = gaussian_filter1d(
            fit.project(data["cams"]), 1.25, axis=0, mode="nearest"
        )
        times = np.array([int(Path(n).stem) for n in data["names"]], float)
        ts = np.linspace(times.min(), times.max(), 17)
        guide = np.column_stack([np.interp(ts, times, axis) for axis in path.T])
        output[i] = guide.round(2).tolist()
        report[i] = stats
        print(i, stats, flush=True)
    (args.work / "quality.json").write_text(json.dumps(report, indent=2) + "\n")
    rows = [
        f'  "{n}": {json.dumps(track, separators=(",", ":"))}'
        for n, track in output.items()
    ]
    (args.output or args.work / "flights.json").write_text(
        "{\n" + ",\n".join(rows) + "\n}\n"
    )


if __name__ == "__main__":
    main()
