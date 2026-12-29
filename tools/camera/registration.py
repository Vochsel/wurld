"""A metric similarity transform for a straight or gently turning drone flight.

Adapted from legacy/tools/registration.py: the survey is now read from
`library/places/<place>/survey/`, and `load_spec` finds the flight notes.

All world coordinates use x east, y up and z south, in metres. This fit
uses approximate start and end landmarks as priors. The vertical check is
independent of COLMAP's image-space reprojection error.
"""

import json
from dataclasses import dataclass
from pathlib import Path

import numpy as np
from scipy.ndimage import map_coordinates
from scipy.optimize import least_squares

ROOT = Path(__file__).resolve().parents[2]


def survey_folder(place):
    return ROOT / "library" / "places" / place / "survey"


def load_spec(place, path=None):
    """The flight notes of a place: lens, initial pairs and anchors.

    `--spec` wins; otherwise `flights-source.json` in the place's survey folder.
    """
    path = Path(path) if path else survey_folder(place) / "flights-source.json"
    if not path.exists():
        raise SystemExit(
            f"error: no flight notes at {path}; pass --spec "
            "(tools/camera/examples/teven-flights-source.json shows the form)"
        )
    return json.loads(path.read_text())


class Survey:
    def __init__(self, place):
        folder = survey_folder(place)
        if not (folder / "geo.json").exists():
            raise SystemExit(f"error: {place} has no survey at {folder}")
        self.geo = json.loads((folder / "geo.json").read_text())
        p = self.geo["parts"]["near"]
        self.heights = np.frombuffer(
            (folder / "geo.bin").read_bytes(),
            p["type"],
            int(np.prod(p["shape"])),
            p["at"],
        ).reshape(p["shape"]) * p.get("scale", 1)
        self.span = p["span"]

    def height(self, x, z):
        n = self.heights.shape[0]
        return map_coordinates(
            self.heights,
            [
                (np.atleast_1d(z) / self.span + 0.5) * n - 0.5,
                (np.atleast_1d(x) / self.span + 0.5) * n - 0.5,
            ],
            order=1,
            mode="nearest",
        )

    def hole(self, number):
        return next(
            f["l"]
            for f in self.geo["features"]
            if f["t"].get("golf") == "hole" and int(f["t"]["ref"]) == number
        )


def unit(a):
    length = np.linalg.norm(a)
    if length < 1e-8:
        raise ValueError("No usable camera baseline")
    return a / length


@dataclass
class Fit:
    matrix: np.ndarray
    origin: np.ndarray
    offset: np.ndarray
    scale: float
    reference: np.ndarray
    check: np.ndarray

    def project(self, points):
        return (points - self.origin) @ self.matrix.T * self.scale + self.offset

    def inverse(self, points):
        return ((points - self.offset) / self.scale) @ self.matrix + self.origin


def intersection(data, observations):
    """Triangulate a landmark observed in at least two registered frames."""
    indices = {int(Path(name).stem): i for i, name in enumerate(data["names"])}
    matrices, origins = [], []
    for frame, x, y in observations:
        if frame not in indices:
            continue
        i = indices[frame]
        uv = (np.array([x, y]) - np.array(data["dimensions"]) / 2) / data["f"]
        v = uv.copy()
        for _ in range(5):
            v = uv / (1 + data["radial"] * (v @ v))
        ray = unit(np.r_[v, 1] @ data["R"][i])
        normal = np.eye(3) - np.outer(ray, ray)
        matrices.append(normal)
        origins.append(normal @ data["cams"][i])
    if len(origins) < 2:
        raise ValueError("At least two registered observations per landmark are needed")
    return np.linalg.solve(np.sum(matrices, axis=0), np.sum(origins, axis=0))


def controls(survey, data, landmarks):
    points, targets = [], []
    for mark in landmarks:
        points.append(intersection(data, mark["pixels"]))
        if "node" in mark:
            # Pins move. Treat the mapped node as a soft location prior.
            targets.append(
                np.array(
                    next(
                        f["p"]
                        for f in survey.geo["features"]
                        if f["id"] == mark["node"] and "p" in f
                    )
                )
            )
            continue
        polygon = np.array(
            next(
                f["l"]
                for f in survey.geo["features"]
                if f["id"] == mark["way"] and "l" in f
            )
        )
        other = np.roll(polygon, 1, axis=0)
        weights = polygon[:, 0] * other[:, 1] - polygon[:, 1] * other[:, 0]
        targets.append((polygon + other).T @ weights / (3 * weights.sum()))
    return np.array(points).reshape(-1, 3), np.array(targets).reshape(-1, 2)


def fit_flight(survey, data, start, end, landmarks=()):
    a, b = np.asarray(start, float), np.asarray(end, float)
    delta = b - a
    span = np.linalg.norm(delta)
    azimuth = np.arctan2(delta[1], delta[0])
    track, rotations = data["cams"], data["R"]
    if len(track) < 4 or span < 5:
        raise ValueError("Provide a longer flight and two distinct landmarks")
    # Camera rights alone cannot determine up on a flight without yaw.
    # The baseline and mean right give a non-degenerate starting frame.
    baseline = track[-1] - track[0]
    forward = unit(baseline)
    up = unit(np.cross(rotations[:, 0, :].mean(axis=0), forward))
    if np.mean(rotations[:, 1, :] @ up) > 0:
        up *= -1
    axes = np.stack([forward, up, np.cross(forward, up)])
    if np.mean(rotations[:, 2] @ forward) < 0.45:
        raise ValueError(
            "Camera looks away from the flight path. Check the initial pair."
        )
    markers, targets = controls(survey, data, landmarks)
    source_scale = span / np.linalg.norm(baseline)
    landmarks = (markers - track[0]) @ axes.T * source_scale
    relative = (data["P"] - track[0]) @ axes.T * source_scale
    path = (track - track[0]) @ axes.T * source_scale
    step = np.linalg.norm(np.diff(path, axis=0), axis=1)
    if step.max() > 5 * span / len(track) or step.sum() / span > 1.22:
        raise ValueError(
            "Discontinuous camera path. Reconstruct from a wider image pair."
        )

    # Prefer long tracks on grass inside the playing corridor. Do not
    # flatten tree crowns into the ground. Reserve 20% before fitting.
    rgb = data["C"].astype(float)
    x, y, lateral = relative.T
    cross = np.interp(x, path[:, 0], path[:, 2])
    mask = (
        (rgb[:, 1] - rgb[:, 2] > 9)
        & (rgb[:, 1] - rgb[:, 0] > 3)
        & (data["T"] >= 4)
        & (x > -10)
        & (x < span + 16)
        & (abs(lateral - cross) < 22)
        & (y > -30)
        & (y < 3)
    )
    indices = np.random.default_rng(53).permutation(np.flatnonzero(mask))
    if len(indices) < 50:
        raise ValueError("Not enough tracked turf near the path")
    check = indices[::5]
    train = indices[np.arange(len(indices)) % 5 != 0][:3500]
    sample = relative[train]
    h0, h1 = survey.height(*np.array([a, b]).T)
    pitch0 = np.arctan2(h1 - h0 - 3, span)

    def transform(v):
        shift_x, shift_z, yaw_shift, log_size, height, pitch, roll = v
        yaw = azimuth + yaw_shift
        c, s = np.cos(yaw), np.sin(yaw)
        f = np.array([np.cos(pitch) * c, np.sin(pitch), np.cos(pitch) * s])
        side = np.array([-s, 0, c])
        up = np.cross(side, f)
        # Orthogonal rotation plus a single uniform scale: no shear.
        rotation = np.column_stack(
            (
                f,
                np.cos(roll) * up + np.sin(roll) * side,
                np.cos(roll) * side - np.sin(roll) * up,
            )
        )
        return (
            rotation,
            np.array([a[0] + shift_x, h0 + height, a[1] + shift_z]),
            np.exp(log_size) / np.cos(pitch),
        )

    def residual(v):
        rotation, offset, scale = transform(v)
        p = sample @ rotation.T * scale + offset
        r = p[:, 1] - survey.height(p[:, 0], p[:, 2])
        # A point above the DEM may be a shrub. A point below it is
        # stronger evidence for a bad pose. Cap gross outliers on both sides.
        err = np.where(r > 0, 2.4 * np.tanh(r / 2.6), 3.5 * np.tanh(r / 2.5))
        cam = path @ rotation.T * scale + offset
        margins = cam[:, 1] - survey.height(cam[:, 0], cam[:, 2])
        gap = np.minimum(margins - 2.6, 0) + np.maximum(margins - 22, 0)
        marks = landmarks @ rotation.T * scale + offset
        # Bunkers have irregular outlines. A visible centre is a soft
        # planimetric constraint, not a survey-grade ground control point.
        anchor = (marks[:, [0, 2]] - targets).ravel() / 1.8
        return np.r_[
            anchor,
            err * 9 / np.sqrt(len(sample)),
            gap * 3 / np.sqrt(len(cam)),
            (cam[0, [0, 2]] - a) / 6,
            (cam[-1, [0, 2]] - b) / 6,
            v[2] / 0.055,
            v[3] / 0.095,
            (v[5] - pitch0) / 0.034,
            v[6] / 0.017,
            (v[4] - 8) / 7,
            (margins[-1] - 5) / 5,
        ]

    options = [
        least_squares(
            residual,
            [0, 0, 0, 0, hh, pitch0 + pr, 0],
            bounds=(
                [-17, -17, -0.18, -0.22, 1, -0.22, -0.072],
                [17, 17, 0.18, 0.22, 27, 0.22, 0.072],
            ),
            max_nfev=60,
        )
        for hh in (5.0, 10.0, 16.0)
        for pr in (-0.025, 0.025)
    ]
    best = min(options, key=lambda result: result.cost)
    rotation, offset, scale = transform(best.x)
    return Fit(
        rotation @ axes, track[0], offset, float(scale * source_scale), train, check
    )


def fit_hole(survey, data, spec, number):
    """Apply the same calibration and control points to all exports."""
    for key, value in [
        ("fps", spec["fps"]),
        ("f", spec["lens"]["focal"]),
        ("radial", spec["lens"]["radial"]),
    ]:
        if key not in data or not np.isclose(data[key], value, rtol=1e-5):
            raise ValueError(
                f"Hole {number}: {key} differs from the source observations"
            )
    if "dimensions" in spec and not np.array_equal(
        data["dimensions"], spec["dimensions"]
    ):
        raise ValueError(
            f"Hole {number}: image dimensions differ from the source observations"
        )
    hole = survey.hole(number)
    opts = spec.get("anchors", {}).get(str(number), {})
    return fit_flight(
        survey,
        data,
        opts.get("start", hole[0]),
        opts.get("end", hole[-1]),
        opts.get("landmarks", []),
    )


def quality(survey, data, fit):
    pts = fit.project(data["P"][fit.check])
    residual = abs(pts[:, 1] - survey.height(pts[:, 0], pts[:, 2]))
    path = fit.project(data["cams"])
    gap = path[:, 1] - survey.height(path[:, 0], path[:, 2])
    return {
        "frames": len(path),
        "heldOut": len(residual),
        "medianVerticalM": round(float(np.median(residual)), 2),
        "within1m": round(float(np.mean(residual < 1)), 3),
        "heightRangeM": [round(float(x), 2) for x in (gap.min(), gap.max())],
    }
