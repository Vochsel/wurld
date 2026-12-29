# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy", "scipy"]
# ///
"""Locate possible gaps in a canopy survey from independent registered flights.

    python3 tools/camera/video_canopy.py teven work

Results are local hints, not a vegetation inventory. A large tree can yield
multiple peaks. Check the original views before adding trees to a recipe.
"""

import argparse
import json
from pathlib import Path

import numpy as np
from registration import Survey, fit_hole, load_spec
from scipy.ndimage import gaussian_filter, maximum_filter
from scipy.spatial import cKDTree


def candidates(survey, spec, work, reach=300):
    points = []
    for i in range(1, len(spec["initialPairs"]) + 1):
        with np.load(work / f"h{i}" / "points.npz") as archive:
            data = dict(archive)
            fit = fit_hole(survey, data, spec, i)
            x, y, z = fit.project(data["P"]).T
            h = y - survey.height(x, z)
            r, g, b = data["C"].astype(float).T
            keep = (
                (h > 2.7)
                & (h < 32)
                & (data["T"] >= 4)
                & (g > r + 2)
                & (g > b + 5)
                & (np.abs(x) < reach)
                & (np.abs(z) < reach)
            )
            points.extend(
                np.column_stack([x[keep], z[keep], h[keep], np.full(keep.sum(), i)])
            )
    if not points:
        return []
    points = np.array(points)
    # Limit the influence of dense tracks. A second view from another hole
    # is useful independent evidence, even when one image set has few points.
    grid = np.arange(-reach, reach + 1)
    density = np.zeros((2 * reach, 2 * reach))
    for i in np.unique(points[:, 3]):
        p = points[points[:, 3] == i]
        counts = np.histogram2d(*p[:, :2].T, bins=[grid, grid])[0]
        density += gaussian_filter(np.sqrt(counts), 2.35)
    peaks = np.argwhere((density == maximum_filter(density, 13)) & (density > 0.114))
    index = cKDTree(points[:, :2])
    out = []
    for x, z in peaks - reach + 0.5:
        patch = points[index.query_ball_point([x, z], 6.8)]
        if len(patch) < 15:
            continue
        u, v = np.median(patch[:, :2], axis=0)
        views = [
            int(i) for i in np.unique(patch[:, 3]) if np.sum(patch[:, 3] == i) >= 5
        ]
        out.append(
            {
                "x": round(float(u), 1),
                "z": round(float(v), 1),
                "height": round(float(np.quantile(patch[:, 2], 0.92)), 1),
                "samples": len(patch),
                "holes": views,
            }
        )
    return sorted(out, key=lambda a: (-len(a["holes"]), -a["samples"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("world")
    parser.add_argument("work", type=Path)
    parser.add_argument("--spec", type=Path, help="flight notes; default: the place's survey/flights-source.json")
    args = parser.parse_args()
    spec = load_spec(args.world, args.spec)
    peaks = candidates(Survey(args.world), spec, args.work)
    output = args.work / "crowns.json"
    output.write_text(json.dumps(peaks, indent=2) + "\n")
    print(
        len(peaks),
        "candidates,",
        sum(len(p["holes"]) > 1 for p in peaks),
        "in multiple flights",
    )
    print(output)


if __name__ == "__main__":
    main()
