#!/usr/bin/env python3
"""Turn a camera solve into a WURLD camera route.

    python3 tools/camera/solve_to_route.py colmap  sparse/0 --controls controls.json -o hole-3.route.json
    python3 tools/camera/solve_to_route.py cameras cameras.json -o hole-3.route.json
    python3 tools/camera/solve_to_route.py flights legacy/worlds/teven/flights.json --flight 3 -o hole-3.route.json

Three inputs are read:

colmap   A COLMAP text model (a folder with images.txt and cameras.txt; make
         one with `colmap model_converter --output_type TXT`). A solve has an
         arbitrary scale, rotation and origin, so give `--controls`: a JSON
         object from image name to that camera's position in the place, in
         metres (x east, y up, z south). Three or more, not in a line, fix
         the fit; `--transform scale,yaw,x,y,z` gives it directly instead.
cameras  The cameras.json that tools/camera/video_align.py writes: frames
         already in the place's metres, each with eye, aim and fov.
flights  A legacy flights.json: positions only, at equal times. The camera
         looks along its path, `--look-ahead` metres in front and `--look-down`
         metres below.

The route file is a WURLD `Route` (name, keys of time, position, target, fov)
with a `source` note. Use it as a shot's camera with `"route_file"` in a
production's story, or paste its keys into a story's `keys` move.

Only the standard library is needed.
"""

import argparse
import json
import math
import re
import sys
from pathlib import Path


# ---- small vector maths ----------------------------------------------------

def sub(a, b):
    return [a[0] - b[0], a[1] - b[1], a[2] - b[2]]


def add(a, b):
    return [a[0] + b[0], a[1] + b[1], a[2] + b[2]]


def mul(a, s):
    return [a[0] * s, a[1] * s, a[2] * s]


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def norm(a):
    return math.sqrt(dot(a, a))


def unit(a):
    n = norm(a)
    return mul(a, 1 / n) if n > 1e-12 else [0.0, 0.0, 0.0]


def lerp(a, b, t):
    return [a[i] + (b[i] - a[i]) * t for i in range(3)]


def quat_matrix(w, x, y, z):
    """Rotation matrix (rows) of a unit quaternion."""
    n = math.sqrt(w * w + x * x + y * y + z * z)
    w, x, y, z = w / n, x / n, y / n, z / n
    return [
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ]


def apply(m, v):
    return [dot(m[0], v), dot(m[1], v), dot(m[2], v)]


def transpose(m):
    return [[m[j][i] for j in range(3)] for i in range(3)]


def jacobi_eigen(a):
    """Eigenvalues and eigenvectors (columns) of a small symmetric matrix."""
    n = len(a)
    a = [row[:] for row in a]
    v = [[1.0 if i == j else 0.0 for j in range(n)] for i in range(n)]
    for _ in range(100):
        off = sum(a[i][j] ** 2 for i in range(n) for j in range(n) if i != j)
        if off < 1e-22:
            break
        for p in range(n):
            for q in range(p + 1, n):
                if abs(a[p][q]) < 1e-300:
                    continue
                theta = (a[q][q] - a[p][p]) / (2 * a[p][q])
                t = math.copysign(1, theta) / (abs(theta) + math.sqrt(theta * theta + 1))
                c = 1 / math.sqrt(t * t + 1)
                s = t * c
                for k in range(n):
                    akp, akq = a[k][p], a[k][q]
                    a[k][p], a[k][q] = c * akp - s * akq, s * akp + c * akq
                for k in range(n):
                    apk, aqk = a[p][k], a[q][k]
                    a[p][k], a[q][k] = c * apk - s * aqk, s * apk + c * aqk
                for k in range(n):
                    vkp, vkq = v[k][p], v[k][q]
                    v[k][p], v[k][q] = c * vkp - s * vkq, s * vkp + c * vkq
    return [a[i][i] for i in range(n)], v


class Similarity:
    """world = scale * rotation * solve + offset."""

    def __init__(self, scale=1.0, rotation=None, offset=None):
        self.scale = scale
        self.rotation = rotation or [[1.0, 0, 0], [0, 1.0, 0], [0, 0, 1.0]]
        self.offset = offset or [0.0, 0.0, 0.0]

    def point(self, p):
        return add(mul(apply(self.rotation, p), self.scale), self.offset)

    def direction(self, d):
        return apply(self.rotation, d)

    @staticmethod
    def fit(source, target):
        """Least-squares similarity taking `source` points onto `target` (Horn 1987)."""
        n = len(source)
        if n < 3:
            raise SystemExit("error: at least three control cameras are needed to fit a solve to a place")
        cs = [sum(p[i] for p in source) / n for i in range(3)]
        ct = [sum(p[i] for p in target) / n for i in range(3)]
        a = [sub(p, cs) for p in source]
        b = [sub(p, ct) for p in target]
        spread = sum(dot(p, p) for p in a)
        if spread < 1e-18:
            raise SystemExit("error: the control cameras are all in one place")
        m = [[sum(a[k][i] * b[k][j] for k in range(n)) for j in range(3)] for i in range(3)]
        (sxx, sxy, sxz), (syx, syy, syz), (szx, szy, szz) = m
        k = [
            [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
            [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
            [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
            [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
        ]
        values, vectors = jacobi_eigen(k)
        best = max(range(4), key=lambda i: values[i])
        # Three cameras in a line leave the roll about that line free.
        ordered = sorted(values, reverse=True)
        if ordered[0] - ordered[1] < 1e-9 * max(1.0, abs(ordered[0])):
            raise SystemExit("error: the control cameras lie on one line; add one off the line")
        q = [vectors[i][best] for i in range(4)]
        rotation = quat_matrix(*q)
        scale = sum(dot(apply(rotation, a[i]), b[i]) for i in range(n)) / spread
        offset = sub(ct, mul(apply(rotation, cs), scale))
        return Similarity(scale, rotation, offset)

    def residuals(self, source, target):
        return [norm(sub(self.point(s), t)) for s, t in zip(source, target)]


# ---- readers -----------------------------------------------------------------

def frame_number(name):
    found = re.findall(r"\d+", Path(name).stem)
    return int(found[-1]) if found else 0


def read_colmap(folder):
    """Cameras of a COLMAP text model: name, centre, forward, up, vertical fov."""
    folder = Path(folder)
    lenses = {}
    for line in (folder / "cameras.txt").read_text().splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        parts = line.split()
        model, height = parts[1], float(parts[3])
        params = [float(v) for v in parts[4:]]
        # PINHOLE and OPENCV start fx fy; the SIMPLE_ and RADIAL models have one f.
        fy = params[1] if model in ("PINHOLE", "OPENCV", "OPENCV_FISHEYE", "FULL_OPENCV") else params[0]
        lenses[parts[0]] = math.degrees(2 * math.atan2(height * 0.5, fy))
    cameras = []
    lines = [l for l in (folder / "images.txt").read_text().splitlines() if not l.startswith("#")]
    # Each image is two lines: the pose, then its 2D points (which may be empty).
    for line in lines[0::2]:
        parts = line.split()
        if len(parts) < 10:
            continue
        qw, qx, qy, qz, tx, ty, tz = (float(v) for v in parts[1:8])
        rotation = quat_matrix(qw, qx, qy, qz)  # world to camera
        back = transpose(rotation)
        centre = mul(apply(back, [tx, ty, tz]), -1)
        cameras.append({
            "name": parts[9],
            "position": centre,
            # COLMAP cameras look down +z with +y down the image.
            "forward": apply(back, [0, 0, 1]),
            "up": apply(back, [0, -1, 0]),
            "fov": lenses.get(parts[8], 45.0),
        })
    cameras.sort(key=lambda c: frame_number(c["name"]))
    if not cameras:
        raise SystemExit(f"error: no registered images in {folder / 'images.txt'}")
    return cameras


def read_cameras_json(path):
    data = json.loads(Path(path).read_text())
    cameras = []
    for frame in sorted(data, key=int):
        c = data[frame]
        cameras.append({
            "name": f"{int(frame):06d}",
            "position": c["eye"],
            "forward": unit(sub(c["aim"], c["eye"])),
            "up": c.get("up", [0, 1, 0]),
            "fov": c.get("fov", 45.0),
        })
    return cameras


def read_flights(path, flight):
    data = json.loads(Path(path).read_text())
    if str(flight) not in data:
        raise SystemExit(f"error: no flight {flight} in {path}; it has: {', '.join(data)}")
    return [{"name": f"{i:06d}", "position": p, "forward": None, "up": [0, 1, 0], "fov": None}
            for i, p in enumerate(data[str(flight)])]


# ---- the route -----------------------------------------------------------------

def smooth(points, passes):
    """Binomial smoothing that keeps the ends where they are."""
    for _ in range(passes):
        points = [points[0]] + [
            [(points[i - 1][k] + 2 * points[i][k] + points[i + 1][k]) / 4 for k in range(3)]
            for i in range(1, len(points) - 1)
        ] + [points[-1]]
    return points


def sample(times, values, t):
    """Piecewise-linear read of 3-vectors at time t."""
    if t <= times[0]:
        return values[0]
    for i in range(1, len(times)):
        if t <= times[i]:
            span = times[i] - times[i - 1]
            return lerp(values[i - 1], values[i], (t - times[i - 1]) / span if span > 0 else 0)
    return values[-1]


def look_ahead(positions, distance):
    """A target `distance` metres further along the path from each position."""
    lengths = [0.0]
    for a, b in zip(positions, positions[1:]):
        lengths.append(lengths[-1] + norm(sub(b, a)))
    targets = []
    for i, p in enumerate(positions):
        want = lengths[i] + distance
        if want <= lengths[-1]:
            targets.append(sample(lengths, positions, want))
        else:
            # Past the end: carry straight on in the last direction.
            last = unit(sub(positions[-1], positions[-2]))
            targets.append(add(positions[-1], mul(last, want - lengths[-1])))
    return targets


def build_route(cameras, name, *, fit, fps, duration, keys, smoothing, focus, ahead, default_fov, span=(0.0, 1.0), drop=0.0):
    positions = [fit.point(c["position"]) for c in cameras]
    if len(positions) < 2:
        raise SystemExit("error: a route needs at least two cameras")
    numbers = [frame_number(c["name"]) for c in cameras]
    if len(set(numbers)) == len(numbers) and fps:
        times = [(n - numbers[0]) / fps for n in numbers]
    else:
        times = [float(i) for i in range(len(cameras))]
    positions = smooth(positions, smoothing)
    if cameras[0]["forward"] is None:
        targets = [add(t, [0.0, -drop, 0.0]) for t in look_ahead(positions, ahead)]
    else:
        forwards = smooth([fit.direction(c["forward"]) for c in cameras], smoothing)
        targets = [add(p, mul(unit(f), focus)) for p, f in zip(positions, forwards)]
    if not 0 <= span[0] < span[1] <= 1:
        raise SystemExit("error: --span is two fractions of the solve, the first below the second")
    begin, total = times[-1] * span[0], times[-1] * (span[1] - span[0])
    scale = duration / total if duration and total > 0 else 1.0
    count = max(2, min(keys, len(cameras)) if keys else len(cameras))
    out = []
    for i in range(count):
        t = begin + total * i / (count - 1)
        nearest = min(range(len(times)), key=lambda j: abs(times[j] - t))
        out.append({
            "time": round((t - begin) * scale, 4),
            "position": [round(v, 3) for v in sample(times, positions, t)],
            "target": [round(v, 3) for v in sample(times, targets, t)],
            "fov": round(cameras[nearest]["fov"] or default_fov, 3),
        })
    return {"name": name, "keys": out, "looped": False}


def parse_transform(text):
    try:
        scale, yaw, x, y, z = (float(v) for v in text.split(","))
    except ValueError:
        raise SystemExit("error: --transform is scale,yaw_degrees,x,y,z")
    c, s = math.cos(math.radians(yaw)), math.sin(math.radians(yaw))
    return Similarity(scale, [[c, 0, s], [0, 1, 0], [-s, 0, c]], [x, y, z])


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("kind", choices=["colmap", "cameras", "flights"])
    parser.add_argument("input", type=Path)
    parser.add_argument("-o", "--output", type=Path, required=True)
    parser.add_argument("--name", help="route name; the default is the output file's name")
    parser.add_argument("--controls", type=Path, help="JSON: image name to [x, y, z] in the place, metres")
    parser.add_argument("--transform", help="scale,yaw_degrees,x,y,z instead of --controls")
    parser.add_argument("--flight", default="1", help="which flight of a flights.json")
    parser.add_argument("--fps", type=float, default=2.0, help="frames a second the solve's images were taken at")
    parser.add_argument("--duration", type=float, help="retime the route to this many seconds")
    parser.add_argument("--span", type=float, nargs=2, default=[0.0, 1.0], metavar=("FROM", "TO"),
                        help="keep this part of the solve, as fractions of its length")
    parser.add_argument("--keys", type=int, default=17, help="keys to write; 0 keeps every camera")
    parser.add_argument("--smooth", type=int, default=2, help="smoothing passes over the path")
    parser.add_argument("--focus", type=float, default=30.0, help="metres from camera to its target")
    parser.add_argument("--look-ahead", type=float, default=40.0, help="flights: metres ahead the camera looks")
    parser.add_argument("--look-down", type=float, default=0.0,
                        help="flights: metres below the path that the camera aims, so it tilts down")
    parser.add_argument("--fov", type=float, default=45.0, help="vertical field of view when the input has none")
    parser.add_argument("--max-residual", type=float, default=1.0, help="largest control error allowed, metres")
    args = parser.parse_args(argv)

    fit, report = Similarity(), {}
    if args.kind == "colmap":
        cameras = read_colmap(args.input)
        if args.transform:
            fit = parse_transform(args.transform)
        elif args.controls:
            controls = json.loads(args.controls.read_text())
            by_name = {c["name"]: c for c in cameras}
            missing = [n for n in controls if n not in by_name]
            if missing:
                raise SystemExit(f"error: the solve has no image {missing[0]}; it has {cameras[0]['name']} .. {cameras[-1]['name']}")
            names = sorted(controls)
            source = [by_name[n]["position"] for n in names]
            target = [controls[n] for n in names]
            fit = Similarity.fit(source, target)
            errors = fit.residuals(source, target)
            report = {"controls": len(names), "scale": round(fit.scale, 6),
                      "residual_m": {"max": round(max(errors), 4), "mean": round(sum(errors) / len(errors), 4)}}
            if max(errors) > args.max_residual:
                raise SystemExit(f"error: a control camera is {max(errors):.2f} m from where the fit puts it "
                                 f"(limit {args.max_residual} m); check the controls or the solve")
        else:
            raise SystemExit("error: a COLMAP solve has no scale or place: give --controls or --transform")
    elif args.kind == "cameras":
        cameras = read_cameras_json(args.input)
    else:
        cameras = read_flights(args.input, args.flight)

    name = args.name or args.output.name.split(".")[0]
    route = build_route(cameras, name, fit=fit, fps=args.fps, duration=args.duration, keys=args.keys,
                        smoothing=args.smooth, focus=args.focus, ahead=args.look_ahead, default_fov=args.fov,
                        span=tuple(args.span), drop=args.look_down)
    route["source"] = {"tool": "tools/camera/solve_to_route.py", "kind": args.kind,
                       "input": str(args.input), "cameras": len(cameras), **report}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(route, indent=2) + "\n")
    keys = route["keys"]
    print(f"{args.output}: {len(keys)} keys over {keys[-1]['time']:.2f} s from {len(cameras)} cameras"
          + (f", control residual max {report['residual_m']['max']} m" if report else ""))
    return route


if __name__ == "__main__":
    main()
