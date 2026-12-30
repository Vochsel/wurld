#!/usr/bin/env python3
# /// script
# dependencies = ["numpy", "scipy", "pillow"]
# ///
"""Runs the survey fit end to end on a made-up reconstruction over a real survey.

    python3 tools/camera/test_registration.py

A drone flight is invented over hole 1 of the Teven survey: cameras 9 m above
the ground, and tracked turf points on the surveyed terrain. It is hidden
behind an arbitrary scale, rotation and shift, saved as the points.npz that
video_sfm.py writes, and given to video_flights.py and solve_to_route.py.
The route that comes out must lie on the flight that went in.

Needs NumPy, SciPy, Pillow and the survey in library/places/teven/survey.
"""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from registration import Survey, survey_folder  # noqa: E402


def rotation(axis, angle):
    axis = np.asarray(axis, float) / np.linalg.norm(axis)
    k = np.array([[0, -axis[2], axis[1]], [axis[2], 0, -axis[0]], [-axis[1], axis[0], 0]])
    return np.eye(3) + np.sin(angle) * k + (1 - np.cos(angle)) * k @ k


def reconstruction(survey, frames=60):
    """A flight along hole 1 in the place's metres, then hidden as a solve would hide it."""
    line = np.array(survey.hole(1), float)
    start, end = line[0], line[-1]
    t = np.linspace(0, 1, frames)[:, None]
    ground = start + (end - start) * t
    height = survey.height(ground[:, 0], ground[:, 1]) + 9.0
    cams = np.column_stack([ground[:, 0], height, ground[:, 1]])
    travel = np.array([end[0] - start[0], 0.0, end[1] - start[1]])
    forward = travel / np.linalg.norm(travel)
    down = np.array([0.0, -1.0, 0.0])
    right = np.cross(down, forward)
    # Rows of a world-to-camera rotation: right, down, forward.
    one = np.stack([right, down, forward])
    rng = np.random.default_rng(11)
    along = rng.uniform(-5, np.linalg.norm(travel) + 10, 4000)
    across = rng.uniform(-18, 18, 4000)
    side = np.array([-forward[2], forward[0]])
    flat = start + np.outer(along, forward[[0, 2]]) + np.outer(across, side)
    points = np.column_stack([flat[:, 0], survey.height(flat[:, 0], flat[:, 1]), flat[:, 1]])
    # The solve's own frame: world = scale * (solve - origin) @ turn.T, so invert it.
    turn, scale, shift = rotation([0.3, 1, -0.2], 1.1), 37.0, np.array([4.0, -2.0, 9.0])
    hide = lambda p: (p / scale) @ turn + shift  # noqa: E731
    return cams, {
        "names": np.array([f"{i + 1:06d}.jpg" for i in range(frames)]),
        "cams": hide(cams),
        "R": np.repeat((one @ turn)[None], frames, axis=0),
        "P": hide(points),
        "C": np.tile(np.array([70, 120, 60], np.uint8), (len(points), 1)),
        "T": np.full(len(points), 6),
        "fps": 2.0, "f": 672.0, "radial": 0.015,
        "dimensions": np.array([1280, 540]), "frames": frames, "error": 0.4,
    }


@unittest.skipUnless((survey_folder("teven") / "geo.bin").exists(), "the Teven survey is not in this checkout")
class Registration(unittest.TestCase):
    def test_a_hidden_flight_is_put_back_on_the_survey(self):
        survey = Survey("teven")
        truth, data = reconstruction(survey)
        tmp = tempfile.TemporaryDirectory(prefix="wurld-flight-")
        self.addCleanup(tmp.cleanup)
        work = Path(tmp.name)
        (work / "h1").mkdir()
        np.savez(work / "h1" / "points.npz", **data)
        spec = work / "spec.json"
        spec.write_text(json.dumps({"fps": 2, "dimensions": [1280, 540],
                                    "lens": {"focal": 672, "radial": 0.015}, "initialPairs": [[8, 24]]}))
        run = lambda *a: subprocess.run([sys.executable, *map(str, a)], check=True, capture_output=True, text=True)  # noqa: E731
        run(HERE / "video_flights.py", "teven", work, "--spec", spec)
        quality = json.loads((work / "quality.json").read_text())["1"]
        self.assertLess(quality["medianVerticalM"], 0.5)
        self.assertGreater(quality["within1m"], 0.9)
        run(HERE / "solve_to_route.py", "flights", work / "flights.json", "--flight", 1,
            "--smooth", 0, "-o", work / "hole-1.route.json")
        keys = json.loads((work / "hole-1.route.json").read_text())["keys"]
        self.assertEqual(len(keys), 17)
        # Each key lies within a few metres of the true flight, and above the ground.
        for key in keys:
            p = np.array(key["position"])
            self.assertLess(np.linalg.norm(truth - p, axis=1).min(), 3.0)
            self.assertGreater(p[1] - survey.height(p[0], p[2])[0], 4.0)
        # The camera looks along the hole.
        ahead = np.array(keys[0]["target"]) - np.array(keys[0]["position"])
        travel = truth[-1] - truth[0]
        self.assertGreater(ahead @ travel / np.linalg.norm(ahead) / np.linalg.norm(travel), 0.9)

        # video_align.py writes the same fit as cameras, which also become a route.
        run(HERE / "video_align.py", "teven", work / "h1", "--hole", 1, "--spec", spec)
        run(HERE / "solve_to_route.py", "cameras", work / "h1" / "cameras.json", "-o", work / "aligned.route.json")
        aligned = json.loads((work / "aligned.route.json").read_text())["keys"]
        for key in aligned:
            self.assertLess(np.linalg.norm(truth - np.array(key["position"]), axis=1).min(), 3.0)


if __name__ == "__main__":
    unittest.main(verbosity=1)
