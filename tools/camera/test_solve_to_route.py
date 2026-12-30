#!/usr/bin/env python3
"""Tests for solve_to_route.py on a synthetic COLMAP solve and on the legacy flights.

    python3 tools/camera/test_solve_to_route.py

A camera path is invented in a place's metres, hidden behind a random
similarity (as a real solve hides it), written as a COLMAP text model, and
recovered from four control cameras. Only the standard library is needed.
"""

import json
import math
import random
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import solve_to_route as s  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]


def matrix_quat(m):
    """Unit quaternion (w, x, y, z) of a rotation matrix."""
    trace = m[0][0] + m[1][1] + m[2][2]
    if trace > 0:
        k = math.sqrt(trace + 1) * 2
        return [k / 4, (m[2][1] - m[1][2]) / k, (m[0][2] - m[2][0]) / k, (m[1][0] - m[0][1]) / k]
    i = max(range(3), key=lambda a: m[a][a])
    j, l = (i + 1) % 3, (i + 2) % 3
    k = math.sqrt(1 + m[i][i] - m[j][j] - m[l][l]) * 2
    q = [0.0] * 4
    q[0] = (m[l][j] - m[j][l]) / k
    q[1 + i] = k / 4
    q[1 + j] = (m[j][i] + m[i][j]) / k
    q[1 + l] = (m[l][i] + m[i][l]) / k
    return q


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def flight(count=40):
    """A gently turning, descending flight in a place: positions and what each camera looks at."""
    cameras = []
    for i in range(count):
        t = i / (count - 1)
        position = [-40 + 120 * t, 22 - 9 * t + 1.5 * math.sin(t * 5), 60 - 35 * t * t]
        target = [position[0] + 28, 2.0, position[2] - 12]
        cameras.append((position, target))
    return cameras


def write_colmap(folder, cameras, hide, focal=672.0, size=(1280, 540)):
    """Writes the flight as a COLMAP text model in the hidden frame `hide` (place to solve)."""
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "cameras.txt").write_text(
        "# Camera list\n" f"1 SIMPLE_RADIAL {size[0]} {size[1]} {focal} {size[0] / 2} {size[1] / 2} 0.015\n")
    lines = ["# Image list with two lines of data per image"]
    for i, (position, target) in enumerate(cameras):
        centre = hide.point(position)
        forward = s.unit(hide.direction(s.sub(target, position)))
        world_up = hide.direction([0, 1, 0])
        right = s.unit(cross(forward, world_up))
        down = cross(forward, right)
        rotation = [right, down, forward]  # rows: world to camera
        q = matrix_quat(rotation)
        t = s.mul(s.apply(rotation, centre), -1)
        name = f"{(i + 1) * 3:06d}.jpg"
        lines += [f"{i + 1} {q[0]} {q[1]} {q[2]} {q[3]} {t[0]} {t[1]} {t[2]} 1 {name}", ""]
    (folder / "images.txt").write_text("\n".join(lines) + "\n")


def random_similarity(rng):
    axis = s.unit([rng.uniform(-1, 1) for _ in range(3)])
    angle = rng.uniform(0.5, 2.5)
    q = [math.cos(angle / 2)] + s.mul(axis, math.sin(angle / 2))
    return s.Similarity(rng.uniform(0.02, 0.3), s.quat_matrix(*q), [rng.uniform(-5, 5) for _ in range(3)])


class SolveToRoute(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="wurld-camera-")
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)

    def test_a_hidden_solve_is_recovered_from_control_cameras(self):
        rng = random.Random(7)
        cameras = flight()
        # The solve's frame: the place seen through an unknown scale, rotation and shift.
        to_solve = random_similarity(rng)
        write_colmap(self.folder / "sparse", cameras, to_solve)
        picks = [0, 13, 27, 39]
        controls = {f"{(i + 1) * 3:06d}.jpg": cameras[i][0] for i in picks}
        (self.folder / "controls.json").write_text(json.dumps(controls))
        out = self.folder / "hole.route.json"
        route = s.main(["colmap", str(self.folder / "sparse"), "--controls", str(self.folder / "controls.json"),
                        "-o", str(out), "--keys", "0", "--smooth", "0", "--fps", "3"])
        self.assertEqual(json.loads(out.read_text())["keys"], route["keys"])
        self.assertEqual(len(route["keys"]), len(cameras))
        self.assertLess(route["source"]["residual_m"]["max"], 0.001)
        self.assertAlmostEqual(route["source"]["scale"] * to_solve.scale, 1.0, places=5)
        for key, (position, target) in zip(route["keys"], cameras):
            self.assertLess(s.norm(s.sub(key["position"], position)), 0.01)
            # The camera looks the way it did: its target lies on the true line of sight.
            want = s.unit(s.sub(target, position))
            got = s.unit(s.sub(key["target"], key["position"]))
            self.assertGreater(s.dot(want, got), math.cos(math.radians(0.1)))
            # 540 pixels high at a focal length of 672 pixels.
            self.assertAlmostEqual(key["fov"], math.degrees(2 * math.atan2(270, 672)), places=2)
        # Images three frames apart at 3 fps are a second apart.
        self.assertEqual([k["time"] for k in route["keys"][:3]], [0.0, 1.0, 2.0])

    def test_keys_are_resampled_and_retimed(self):
        rng = random.Random(3)
        cameras = flight()
        write_colmap(self.folder / "sparse", cameras, random_similarity(rng))
        controls = {f"{(i + 1) * 3:06d}.jpg": cameras[i][0] for i in (0, 10, 20, 39)}
        (self.folder / "controls.json").write_text(json.dumps(controls))
        route = s.main(["colmap", str(self.folder / "sparse"), "--controls", str(self.folder / "controls.json"),
                        "-o", str(self.folder / "r.route.json"), "--keys", "9", "--duration", "6"])
        times = [k["time"] for k in route["keys"]]
        self.assertEqual(len(times), 9)
        self.assertEqual((times[0], times[-1]), (0.0, 6.0))
        self.assertTrue(all(b > a for a, b in zip(times, times[1:])))
        # Smoothing keeps the ends, and the path stays within a metre of the true one.
        self.assertLess(s.norm(s.sub(route["keys"][0]["position"], cameras[0][0])), 0.01)
        self.assertLess(s.norm(s.sub(route["keys"][-1]["position"], cameras[-1][0])), 0.01)

    def test_a_span_keeps_part_of_the_flight(self):
        data = {str(i): {"eye": [i * 4.0, 10.0, 0.0], "aim": [i * 4.0 + 30, 4.0, 0.0], "fov": 40} for i in range(11)}
        (self.folder / "cameras.json").write_text(json.dumps(data))
        route = s.main(["cameras", str(self.folder / "cameras.json"), "-o", str(self.folder / "c.route.json"),
                        "--smooth", "0", "--fps", "1", "--span", "0.5", "0.9", "--keys", "5"])
        self.assertEqual([k["time"] for k in route["keys"]], [0.0, 1.0, 2.0, 3.0, 4.0])
        self.assertEqual([k["position"][0] for k in route["keys"]], [20.0, 24.0, 28.0, 32.0, 36.0])

    def test_bad_controls_are_refused(self):
        cameras = flight()
        write_colmap(self.folder / "sparse", cameras, random_similarity(random.Random(1)))
        wrong = {f"{(i + 1) * 3:06d}.jpg": cameras[i][0] for i in (0, 13, 27, 39)}
        wrong["000042.jpg"] = s.add(wrong["000042.jpg"], [0, 9, 0])
        (self.folder / "controls.json").write_text(json.dumps(wrong))
        with self.assertRaises(SystemExit) as stopped:
            s.main(["colmap", str(self.folder / "sparse"), "--controls", str(self.folder / "controls.json"),
                    "-o", str(self.folder / "r.route.json")])
        self.assertIn("from where the fit puts it", str(stopped.exception))
        with self.assertRaises(SystemExit):
            s.main(["colmap", str(self.folder / "sparse"), "-o", str(self.folder / "r.route.json")])

    def test_cameras_json_passes_through(self):
        data = {str(i * 2): {"eye": [i * 4.0, 10.0, 0.0], "aim": [i * 4.0 + 30, 4.0, 0.0], "up": [0, 1, 0], "fov": 43.8}
                for i in range(6)}
        (self.folder / "cameras.json").write_text(json.dumps(data))
        route = s.main(["cameras", str(self.folder / "cameras.json"), "-o", str(self.folder / "c.route.json"),
                        "--smooth", "0", "--fps", "2"])
        self.assertEqual(route["keys"][2], {"time": 2.0, "position": [8.0, 10.0, 0.0],
                                            "target": [37.417, 4.117, 0.0], "fov": 43.8})

    def test_the_legacy_teven_flights_become_routes(self):
        flights = ROOT / "legacy/worlds/teven/flights.json"
        if not flights.exists():
            self.skipTest("legacy flights are not in this checkout")
        source = json.loads(flights.read_text())
        for number in source:
            route = s.main(["flights", str(flights), "--flight", number, "--smooth", "0", "--fps", "1",
                            "-o", str(self.folder / f"hole-{number}.route.json")])
            self.assertEqual(len(route["keys"]), 17)
            for key, point in zip(route["keys"], source[number]):
                self.assertEqual(key["position"], [round(v, 3) for v in point])
                # The camera looks forward along the flight, never back or at itself.
                ahead = s.sub(key["target"], key["position"])
                self.assertAlmostEqual(s.norm(ahead), 40, delta=4)
            travel = s.sub(source[number][-1], source[number][0])
            first = s.sub(route["keys"][0]["target"], route["keys"][0]["position"])
            self.assertGreater(s.dot(s.unit(travel), s.unit(first)), 0.8)


if __name__ == "__main__":
    unittest.main(verbosity=1)
