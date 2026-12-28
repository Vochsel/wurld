# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy", "scipy"]
# ///
"""Recover a single camera from local survey controls and intersect terrain.

    uv run tools/video-pose.py teven worlds/teven/overview.json .cache/review/hero

Use original image dimensions, pixel coordinates from top left and a rough
camera position. Controls are [[x,z],[u,v]] for a ground feature, or
[[x,y,z],[u,v]] where the absolute height is known. Put independent
landmarks in check. No video files or frame extraction are required.
For a ground camera, provide pixelSigma by control and a prior with
eyeSigma in metres, angleSigma in degrees and focalSigma in pixels.
"""

import argparse
import json
from pathlib import Path

import numpy as np
from registration import Survey, unit
from scipy.optimize import brentq, least_squares


def axes(params):
    # Right, down, forward expressed in local x east, y up, z south.
    yaw, pitch, roll = params[3:6]
    right = np.array([np.cos(yaw), 0, np.sin(yaw)])
    forward = np.array(
        [np.sin(yaw) * np.cos(pitch), np.sin(pitch), -np.cos(yaw) * np.cos(pitch)]
    )
    up = np.cross(right, forward)
    return np.array(
        [
            np.cos(roll) * right + np.sin(roll) * up,
            np.sin(roll) * right - np.cos(roll) * up,
            forward,
        ]
    )


def solve(survey, data):
    def point(xyz):
        if len(xyz) == 3:
            return xyz
        x, z = xyz
        return [x, survey.height(x, z)[0], z]

    mid = np.array(data["pixels"], float) * 0.5
    eye = np.array(data["eye"], float)
    dx, dy, dz = unit(np.array(point(data["aim"])) - eye)
    focal = mid[0] / np.tan(np.deg2rad(data["horizontalFov"] * 0.5))
    initial = np.array(
        [
            *eye,
            np.arctan2(dx, -dz),
            np.arcsin(dy),
            np.deg2rad(data.get("roll", 0)),
            focal,
        ]
    )
    controls = data["controls"]
    if len(controls) < 6:
        raise ValueError("Use at least six widely spaced controls")
    xyz = np.array([point(p) for p, _ in controls.values()])
    target = np.array([uv for _, uv in controls.values()])
    # A window corner is usually better localised than a bunker centre.
    # Keep the raw pixel residuals for reporting, including held-out checks.
    weights = data.get("pixelSigma", {})
    if set(weights) - set(controls):
        raise ValueError("Unknown control in pixelSigma")
    sigma = np.array([weights.get(k, [1, 1]) for k in controls], float)
    if sigma.shape != target.shape or not np.all(np.isfinite(sigma) & (sigma > 0)):
        raise ValueError("Use two positive pixel uncertainties per control")
    prior = data.get("prior")
    if prior is not None:
        scale = np.array(
            [
                *prior["eyeSigma"],
                *np.deg2rad(prior["angleSigma"]),
                prior["focalSigma"],
            ]
        )
        if scale.shape != (7,) or not np.all(np.isfinite(scale) & (scale > 0)):
            raise ValueError("Camera uncertainties must be finite and positive")

    def residual(p, world=xyz, pixels=target):
        local = (world - p[:3]) @ axes(p).T
        return (
            mid + local[..., :2] * p[-1] / np.maximum(1.0, local[..., 2:]) - pixels
        ).ravel()

    def objective(p):
        error = residual(p) / sigma.ravel()
        if prior is None:
            return error
        return np.r_[error, (p - initial) / scale]

    result = least_squares(
        objective,
        initial,
        loss="soft_l1",
        f_scale=3,
        bounds=([-np.inf] * 6 + [focal * 0.45], [np.inf] * 6 + [focal * 2.2]),
    )
    params = result.x
    origin = params[:3]
    f = params[-1]
    rotation = axes(params)
    if (
        not result.success
        or np.linalg.matrix_rank(result.jac) < 7
        or np.any(((xyz - origin) @ rotation[2]) <= 0)
    ):
        raise ValueError(
            "Could not resolve this view. Check controls and initial camera."
        )
    camera = {
        "eye": origin.tolist(),
        "aim": (origin + rotation[2] * 100).tolist(),
        "up": (-rotation[1]).tolist(),
        "fov": np.degrees(2 * np.arctan(mid[1] / f)),
    }

    def miss(references):
        return {
            name: round(
                float(
                    np.linalg.norm(residual(params, np.array(point(pt)), np.array(uv)))
                ),
                2,
            )
            for name, (pt, uv) in references.items()
        }

    def terrain(uv):
        direction = unit(np.array([*(np.array(uv) - mid), f]) @ rotation)
        steps = np.arange(0, 2 * survey.span, 0.5)
        points = origin + steps[:, None] * direction
        # Terminate at the first ridge. Never extrapolate a clamped DEM
        # into missing terrain or report a hit on sky.
        inside = np.max(np.abs(points[:, [0, 2]]), axis=1) < survey.span * 0.5
        hits = np.flatnonzero(
            inside & (points[:, 1] <= survey.height(points[:, 0], points[:, 2]))
        )
        if not len(hits) or hits[0] == 0 or not inside[hits[0] - 1]:
            return None

        def distance(t):
            x, y, z = origin + t * direction
            return y - survey.height(x, z)[0]

        i = hits[0]
        t = brentq(distance, steps[i - 1], steps[i])
        return list(np.round(origin + direction * t, 2))

    return camera, {
        "controlPx": miss(controls),
        "checkPx": miss(data.get("check", {})),
        "ground": {
            name: terrain(pixel) for name, pixel in data.get("ground", {}).items()
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("world")
    parser.add_argument("observations", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    survey = Survey(args.world)
    data = json.loads(args.observations.read_text())
    if isinstance(data, list):
        cameras, report = [], []
        for view in data:
            cam, measures = solve(survey, view)
            cameras.append(
                {"location": view["location"], "aspect": view["aspect"], **cam}
            )
            report.append({"location": view["location"], **measures})
    else:
        cam, report = solve(survey, data)
        cameras = {"0": cam}
    args.output.mkdir(exist_ok=True, parents=True)
    for name, value in [("cameras", cameras), ("measurements", report)]:
        (args.output / (name + ".json")).write_text(
            json.dumps(value, indent=2, allow_nan=False) + "\n"
        )
    print(cameras)
    print(report)


if __name__ == "__main__":
    main()
