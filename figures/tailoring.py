"""Draft the clothes in metres in the player's bind pose.

The continuous seam coordinates are shared with sportswear.js. Fit both
sides of a panel to the same points and tangent weights, including the
turned edges. Local detail follows the actual cloth triangles as it bends.
"""

import numpy as np
from scipy.interpolate import PchipInterpolator

pi = np.pi
tau = 2 * pi


def smooth(x, a, b):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def unit(x):
    return x / np.maximum(np.linalg.norm(x, axis=-1, keepdims=True), 1.0e-10)


def ridge(d, w):
    """Compressed strip with the hollow on the short, shaded side."""
    r = d / w
    return np.exp(-r * r) - 0.71 * np.exp(-(((r + 1.38) * 1.3) ** 2))


def patch_uv(u, v, chart):
    u, v = np.broadcast_arrays(u, v)
    if chart is not None:
        u = (chart + 0.01 + 0.98 * u) / 16
    return np.stack((u, v), -1)


class Panels:
    def __init__(self):
        self.count = 0
        self.p = []
        self.uv = []
        self.f = []
        self.weight = []

    def grid(self, p, w, u, v, chart=None, reverse=False):
        """Grid normals point along d(row) x d(column)."""
        nr, nc = p.shape[:2]
        self.p.append(p.reshape(-1, 3))
        self.weight.append(np.broadcast_to(w, (nr, nc, 34)).reshape(-1, 34))
        self.uv.append(
            np.broadcast_to(patch_uv(u, v, chart), (nr, nc, 2)).reshape(-1, 2)
        )
        row, col = np.indices((nr - 1, nc - 1))
        a = (row * nc + col + self.count).reshape(-1)
        f = np.vstack(
            [
                np.stack([a, a + nc, a + 1], -1),
                np.stack([a + nc, a + nc + 1, a + 1], -1),
            ]
        )
        self.f.append(f[:, ::-1] if reverse else f)
        self.count += nr * nc

    def mesh(self, Surface):
        p = np.vstack(self.p)
        f = np.vstack(self.f)
        return Surface(p, np.vstack(self.uv), f, f, {}, np.vstack(self.weight))


def interpolate(grid, rows, cols):
    """Sample both sides of the diagonal consistently with Panels.grid."""
    idx = np.clip(
        np.stack(np.broadcast_arrays(rows, cols), -1),
        0,
        np.array(grid.shape[:2]) - 1.00001,
    )
    i, j = np.moveaxis(idx.astype(int), -1, 0)
    r, c = np.moveaxis(idx, -1, 0) - [i, j]
    over = (r + c > 1)[..., None]
    diag = np.where(over, grid[i + 1, j + 1], grid[i, j])
    return (
        np.abs(1.0 - r - c)[..., None] * diag
        + np.minimum(r, 1.0 - c)[..., None] * grid[i + 1, j]
        + np.minimum(c, 1.0 - r)[..., None] * grid[i, j + 1]
    )


def lower(Surface, profile, joints, trim):
    trousers = Panels()
    number = int(profile.name[-2:])
    woman = profile.sex == "female"
    short = bool(profile.shorts)
    # Cut, rise and break of each pair. The two knee lengths for the
    # casual players are independent of the ankle length on the course.
    hem = profile.shorts or {2: 0.164, 3: 0.129, 4: 0.118}[number]
    ankle = joints[8, :3, 3]
    knee = joints[7, :3, 3]
    split = 0.793 if woman else 0.774
    belt = {1: 0.987, 2: 1.029, 3: 0.991, 4: 1.006, 5: 1.028, 6: 0.982}[number]
    top = belt + 0.025
    wide = {1: 1.0, 2: 0.945, 3: 1.027, 4: 1.033, 5: 1.0, 6: 0.98}[number]
    slack = {1: 0.95, 2: 0.69, 3: 0.98, 4: 1.15, 5: 0.71, 6: 0.93}[number]
    zbase = 0.022 if not woman else -0.002
    ztop = 0.035 if not woman else 0.019
    # A true turn inside the opening. The 18 mm double layer catches the
    # edge light. The inside then tapers into the leg.
    turn = np.array(
        [
            0.049,
            0.021,
            0.005,
            0.001,
            -0.0006,
            -0.0011,
            -0.0004,
            0,
            0.002,
            0.006,
            0.013,
            0.017,
            0.019,
            0.021,
            0.024,
        ]
    )
    lip = np.array(
        [
            -0.015,
            -0.0048,
            -0.0027,
            -0.0025,
            -0.002,
            -0.001,
            0.00015,
            0.00052,
            0.00071,
            0.00031,
            0.00008,
            0.00043,
            -0.00035,
            0.00023,
            0,
        ]
    )
    regular = np.r_[
        np.arange(hem + 0.036, split - 0.029, 0.0125),
        split
        + np.array(
            [-0.027, -0.018, -0.010, -0.004, 0, 0.003, 0.009, 0.016, 0.025, 0.034]
        ),
        np.linspace(split + 0.044, top, 20),
    ]
    levels = np.r_[turn + hem, regular]
    v = levels[:, None]
    samples = 48
    t = np.linspace(-1, 1, samples + 1)[None, :]
    a = abs(t)
    pos = np.sign(t)
    # Vary the cross section along the leg. The front has less ease than
    # the seat. A very shallow crease from the fly dies away at the knee.
    cy = PchipInterpolator(
        [0.10, 0.32, knee[1], 0.66, split, belt, top],
        [
            ankle[2] + 0.004,
            (knee[2] + ankle[2]) * 0.5 - 0.009,
            knee[2],
            0.007 if woman else 0.022,
            zbase,
            ztop,
            ztop,
        ],
    )(v)
    calf = 0.046 if woman else 0.061 if number == 4 else 0.056
    outer = (
        PchipInterpolator(
            [0.10, 0.18, 0.33, 0.43, 0.523, 0.647, split, 0.877, top],
            [
                ankle[0] + calf,
                0.116 + calf,
                0.112 + (0.054 if woman else 0.061),
                0.11 + 0.058,
                0.17,
                0.177,
                0.18 if woman else 0.177,
                0.184 if woman else 0.174,
                0.148 if woman else 0.162,
            ],
        )(v)
        * wide
    )
    if short:
        outer += (0.003 if woman else 0.007) * smooth(v, hem + 0.115, hem)
    inner = PchipInterpolator(
        [0.10, 0.18, 0.33, 0.43, 0.523, 0.647, split, top],
        [
            0.115 - calf,
            0.115 - calf,
            0.112 - (0.05 if woman else 0.062),
            0.11 - 0.058,
            0.034,
            0.014,
            0.0,
            0.0,
        ],
    )(v)
    inner *= 2.0 - wide
    if short:
        inner -= 0.006 * smooth(v, hem + 0.098, hem)
    depth = PchipInterpolator(
        [0.10, 0.17, 0.32, 0.43, 0.498, 0.63, 0.737, split, 0.86, 0.928, top],
        [
            calf * 1.13,
            calf * 1.14,
            0.062 if woman else 0.071,
            0.066 if woman else 0.071,
            0.065 if woman else 0.075,
            0.087,
            0.098,
            0.105,
            0.119 if not woman else 0.122,
            0.115 if not woman else 0.116,
            0.107 if not woman else 0.098,
        ],
    )(v)
    if short:
        depth += 0.004 * smooth(v, hem + 0.095, hem)
    front = depth * (1.0 - 0.093 * smooth(v, 0.745, 0.885))
    rear = depth * (1.0 + 0.07 * smooth(v, 0.726, 0.851))
    centre = (outer + inner) * 0.5
    radius = outer - centre
    alpha = smooth(v, split, split + 0.124)
    # Two semicircular arcs sew into a single front and back above the
    # inseam. Open the small saddle at a finite slope on both sides.
    angle = pi * t * (1.0 - 0.5 * (alpha**0.263))
    full_x = centre + radius * np.cos(pi * t)
    hip_x = outer * np.cos(t * pi / 2)
    taper = smooth(v, split - 0.086, split + 0.075)
    base_x = full_x + (hip_x - full_x) * taper
    # Avoid joining the two legs anywhere except the inseam.
    base_x += inner * taper * a**4
    # A little extra ease under the fly keeps the centre panel smooth.
    drop = smooth(v, split - 0.032, split + 0.027) * smooth(
        v, split + 0.161, split + 0.063
    )
    base_z = cy + np.where(t >= 0, front, rear) * np.sin(angle)
    base_z += np.maximum(0, t) ** 4 * drop * 0.014
    base_z += (
        0.0054
        * smooth(v, 0.691, 0.818)
        * np.exp(-(((abs(base_x) - 0.078) / 0.056) ** 2))
        * np.minimum(0, pos)
    )
    for sign, thigh in ((1, 6), (-1, 10)):
        x = base_x.copy()
        z = base_z.copy()
        y = v - 0.0115 * np.sin(angle) * smooth(v, belt - 0.114, top)
        ax = pi * t
        # Seat darts, front pleat and the side seam. Fold amplitudes
        # taper to zero along all shared edges.
        phase = number * 3.419 + sign * 1.334
        # The vertical line wanders slightly with the grain of the twill.
        fall = smooth(v, split + 0.076, split - 0.068)
        drift = 0.066 * np.sin(12 * v + phase) + 0.026 * np.sin(23 * v - phase)
        pleat = np.abs(ax) - 1.51 + drift
        folds = fall * (
            0.0042 * ridge(pleat, 0.171)
            - 0.0018 * np.exp(-(((pleat - 0.334) / 0.2) ** 2))
        )
        folds += 0.00141 * np.sin(5 * ax + 6 * v + phase) * fall
        seat = smooth(v, split - 0.037, split + 0.066)
        folds += seat * (
            0.0022 * np.cos(5 * ax + 4 * v + phase)
            + 0.0015 * np.cos(9 * ax - v * 19 + 0.61 * phase)
        )
        # Compression fans across the hip flexor, knee and shoe break.
        # Each ridge narrows as it runs into the seam.
        for center, h, slope, span, width, strength in [
            (1.13, split + 0.091, -0.034, 0.71, 0.014, 0.0039),
            (0.88, split + 0.047, -0.016, 1.04, 0.009, 0.0036),
            (0.76, split - 0.039, 0.069, 0.77, 0.018, 0.0048),
            (2.21, split - 0.042, 0.052, 0.84, 0.015, 0.0044),
            (-1.23, split - 0.008, 0.027, 1.13, 0.017, 0.0059),
            (-1.89, split - 0.055, -0.014, 0.93, 0.018, 0.0044),
            (-0.62, 0.561, 0.053, 0.84, 0.012, 0.005),
            (-1.48, 0.513, 0.018, 1.21, 0.016, 0.008),
            (-1.31, 0.477, -0.021, 1.47, 0.011, 0.0071),
            (-1.83, 0.451, 0.043, 1.31, 0.017, 0.0055),
            (0.31, 0.488, 0.058, 0.69, 0.016, 0.0059),
            (1.70, 0.555, -0.036, 0.89, 0.023, 0.0053),
            (1.82, 0.426, 0.034, 0.93, 0.017, 0.0042),
            (1.13, 0.172, 0.058, 1.58, 0.012, 0.006),
            (0.02, 0.206, -0.036, 1.48, 0.017, 0.0049),
            (-1.13, 0.24, 0.043, 1.1, 0.016, 0.0038),
        ]:
            if short and h < 0.61:
                continue
            da = ax - center
            dy = (
                v
                - h
                - slope * da
                - 0.009 * np.cos(phase + h * 32 + da * 2.2)
                - 0.008 * da * da
            )
            folds += strength * np.exp(-((da / span) ** 2)) * ridge(dy, width)
        folds *= (
            (1.0 - smooth(a, 0.81, 0.999)) * slack * smooth(v, top - 0.029, top - 0.097)
        )
        folds *= 0.32 + 0.68 * smooth(v, hem + 0.006, hem + 0.122)
        folds += (
            0.0017
            * np.sin(ax * 3.0 + phase + v * 5.0)
            * smooth(v, hem + 0.17, hem)
            * (1.0 - smooth(a, 0.78, 1.0))
        )
        folds += fall * 0.00098 * np.sin(8 * ax + np.sin(ax * 3.0 + phase) + v * 9.3)
        folds += np.r_[lip, np.zeros_like(regular)][:, None]
        folds -= 0.00136 * np.exp(-((ax / 0.099) ** 2))
        x += folds * np.cos(angle)
        z += folds * np.sin(angle)
        y += smooth(v, hem + 0.129, hem) * (
            0.0045 * np.sin(ax + 1.7 * phase) + 0.0021 * np.cos(3.0 * ax + phase)
        )
        # The two sides share both position and skinning at the saddle.
        p = np.stack([sign * x, y, z], -1)
        w = np.zeros((*x.shape, 34))
        bending = smooth(v, knee[1] + 0.105, knee[1] - 0.098)
        pelvis = smooth(
            v + 0.021 * np.cos(angle) - 0.01 * np.sin(angle),
            split + 0.007,
            belt - 0.031,
        )
        overlap = 0.5 * smooth(abs(x), 0.066, 0.0) * smooth(v, split - 0.046, split)
        w[..., 0] = pelvis
        w[..., thigh] = (1.0 - pelvis) * (1.0 - bending) * (1.0 - overlap)
        w[..., 16 - thigh] = (1.0 - pelvis) * (1.0 - bending) * overlap
        w[..., thigh + 1] = bending * (1.0 - pelvis)
        uv = (t + 1.0) * 0.5
        # Across the narrow fold reserve the opposite end of the chart
        # for a dark inner facing. Keep analogous rows at the edge.
        uv_y = np.maximum(v - hem, 0.0)
        uv_y[:7, 0] = [0.99, 0.976, 0.962, 0.951, 0.94, 0.93, 0.924]
        trousers.grid(p[:7], w[:7], uv, uv_y[:7], reverse=sign < 0)
        trousers.grid(p[6:], w[6:], uv, np.maximum(v[6:] - hem, 0.0), reverse=sign < 0)

        # Counterstitch the fly, rear welts and front slant pockets
        # directly onto the final, folded surface. Never offset the
        # weights along the normal. It would tear with a planted leg.
        def ribbon(
            chart,
            tline,
            hline,
            across,
            relief,
            widths=None,
            swap=False,
            *,
            p=p,
            w=w,
            sign=sign,
        ):
            s = across[:, None]
            dt = np.gradient(tline) * 0.268
            dh = np.gradient(hline)
            mag = np.hypot(dt, dh)
            b = np.where(mag > 1.0e-7, mag, 1)
            # Positive face on the right of the line in panel space.
            q = tline + s * dh / (b * 0.268)
            j = hline - s * dt / b
            ii = np.interp(j, levels[7:], np.arange(7, len(v)))
            jj = (q + 1) * samples * 0.5
            here = interpolate(p, ii, jj)
            weight = interpolate(w, ii, jj)
            n = (
                unit(np.cross(np.gradient(here, axis=1), np.gradient(here, axis=0)))
                * sign
            )
            ends = smooth(np.linspace(0, 1, len(tline)), 0, 0.052) * smooth(
                np.linspace(0, 1, len(tline)), 1, 0.948
            )
            thickness = relief[:, None] * ends[None, :] - 0.00051 * (1.0 - ends)
            pts = here + thickness[..., None] * n
            trim.grid(
                pts,
                weight,
                np.linspace(0, 1, len(tline))[None, :],
                (np.linspace(0, 1, len(across)) if widths is None else widths)[:, None],
                chart,
                reverse=sign > 0,
            )

        u = np.linspace(0, 1, 29)
        edge = np.array(
            [-0.007, -0.005, -0.003, -0.001, 0.0005, 0.0013, 0.0024, 0.0045, 0.0064]
        )
        lift = np.array(
            [
                -0.00077,
                0.00051,
                0.0011,
                0.0017,
                0.0024,
                0.002,
                0.00038,
                0.0006,
                -0.00055,
            ]
        )
        ribbon(
            0, 0.009 + 0.241 * u + 0.018 * u * u, belt - 0.175 + 0.154 * u, edge, lift
        )
        if sign > 0:
            u = np.linspace(0, 1, 43)
            ribbon(
                1,
                0.918 + 0.067 * smooth(u, 0.155, -0.027),
                belt - 0.159 + 0.14 * u,
                edge * 0.751,
                lift * 0.434,
            )
        u = np.linspace(0, 1, 36)
        ribbon(
            2,
            -0.805 + u * 0.57,
            belt - 0.094 + 0.009 * u - 0.002 * np.sin(pi * u),
            np.array(
                [
                    -0.009,
                    -0.007,
                    -0.004,
                    -0.002,
                    -0.001,
                    0.0008,
                    0.002,
                    0.004,
                    0.006,
                    0.008,
                ]
            ),
            np.array(
                [
                    -0.00059,
                    0.00065,
                    0.0011,
                    0.00161,
                    0.0007,
                    0.0006,
                    0.00137,
                    0.0011,
                    0.00053,
                    -0.00059,
                ]
            ),
        )
    return trousers.mesh(Surface)


def circumference(u, power):
    return np.sign(u) * np.abs(u) ** power


def chest(profile, joints, panels):
    """Calibrate the block, curve the yoke and open both armholes.

    The cut is symmetric but blousing and seams under tension aren't.
    The last row on each half of the front and back is the shoulder seam.
    The unsewn central section goes into the neckline.
    """
    number = int(profile.name[-2:])
    woman = profile.sex == "female"
    width = [1.0, 0.976, 1.064, 1.03, 1.018, 0.984][number - 1]
    ease = [1.0, 0.74, 0.88, 1.16, 0.84, 0.96][number - 1]
    neck = joints[4, 1, 3]
    neck_z = -0.007 if woman else 0.018
    arm = joints[15, :3, 3]
    shoulder = arm[0] - 0.004
    under = neck - (0.192 if woman else 0.207)
    waist = [0.987, 1.029, 0.991, 1.006, 1.028, 0.982][number - 1]
    # Half widths, chest panel depths and back set from the waistband
    # to the sleeve root. Fit extra ease for the older player's midriff.
    if woman:
        levels = (0, 0.20, 0.42, 0.63, 0.81, 1.0)
        widths = (0.139, 0.152, 0.153, 0.154, 0.162, 0.165)
        fronts = (0.102, 0.134, 0.136, 0.138, 0.143, 0.147)
        backs = (-0.073, -0.091, -0.091, -0.093, -0.098, -0.106)
        at = -0.032
    else:
        levels = (0, 0.165, 0.292, 0.56, 0.82, 1.0)
        widths = (0.149, 0.172, 0.173, 0.169, 0.176, 0.184)
        fronts = (0.123, 0.156, 0.149, 0.142, 0.143, 0.149)
        backs = (-0.057, -0.092, -0.089, -0.089, -0.098, -0.106)
        at = -0.006
    # Set the distance between the centre of the neck and the shoulder.
    ax = 0.073 if woman else 0.078
    collar_z = 0.069 if woman else 0.074
    rear_z = 0.072 if woman else 0.081
    center = 34
    necks = 8
    rise = 26
    q = np.arange(-center, center + 1)[None, :] / center
    a = abs(q)
    x0 = (np.sign(q) * np.sin(a * pi / 2.0)) * 0.78 + 0.22 * q
    phi = np.minimum(a * center / necks, 1.0) * pi * 0.5
    s = np.maximum(0.0, (a * center - necks) / (center - necks))
    top_x = np.sign(q) * (ax * np.sin(phi) + (shoulder - ax) * s * (1.16 - 0.16 * s))
    h = np.linspace(0, 1, 46)[:-1, None]
    upper = np.linspace(0, 1, rise + 1)[:, None]
    rows = []
    for face in (1, -1):
        back = face < 0
        border = backs if back else fronts
        lo = waist - 0.026
        inflation = 0.021 if number == 4 else 0.005 if number == 3 else 0.0
        across = PchipInterpolator(levels, widths)(h) * width
        if number == 4:
            across += 0.009 * np.sin(h * pi) ** 1.8
        across += 0.006 * ease * np.sin(pi * h) ** 1.33
        z0 = at + (0.025 - at) * (1.0 - h)
        depth = (
            PchipInterpolator(levels, border)(h)
            + face * ease * 0.012 * np.sin(h * pi) ** 1.1
        )
        if not back:
            depth += inflation * np.sin(pi * h) ** 1.6
        y = lo + (under - lo) * h
        x = x0 * across
        z = z0 + (depth - z0) * np.cos(a * pi / 2.0) ** 0.896
        trunk = np.stack([x + 0 * q, y + 0 * q, z], -1)
        # Shape the upper edge into an oval with an asymmetric V at the
        # placket. The rest of the shoulder is shared by front and back.
        tilt = neck - 0.007 - 0.018 * s - 0.009 * s * s
        notch = 1 - smooth(phi, 0, 0.512)
        if back:
            top_y = tilt + 0.008 * np.cos(phi)
            top_z = neck_z - rear_z * np.cos(phi)
        else:
            top_y = tilt - 0.056 * np.cos(phi) ** 1.4 - 0.036 * notch
            top_z = neck_z + collar_z * np.cos(phi) + 0.019 * notch
        top_z += (arm[2] - neck_z) * smooth(s, 0.0, 0.741)
        # A sleeve is attached to the curve running from the outermost
        # point of the lower panel to the shoulder seam and back again.
        reach = smooth(a, 0.57, 1.0)
        t = upper
        dome = np.sin(t * pi / 2.0)
        draw = 0.108 * t + 0.892 * (0.5 - 0.5 * np.cos(t * pi))
        height = dome + (draw - dome) * reach
        y = under + (top_y - under) * height
        w_base = x0 * widths[-1] * width
        x = w_base + (top_x - w_base) * (0.47 * height + 0.53 * smooth(t, 0.15, 1.0))
        x -= q * reach * np.sin(t * pi) * (0.006 if woman else 0.008)
        low_z = at + (border[-1] - at) * np.cos(a * pi / 2.0) ** 0.896
        roundness = (0.916 if back else 1.0) * width
        side_z = (
            at
            + (arm[2] - at) * draw
            + face * roundness * (0.057 if woman else 0.066) * np.sin(t * pi)
        )
        shoulder_line = (low_z - top_z) * np.cos(t * pi * 0.5) + top_z
        if woman and not back:
            # Distributed ease across the bust, narrowing at the armhole.
            fall = smooth(t, 0.056, 0.711)
            shoulder_line -= (0.040 + 0.008 * a) * fall * (1.0 - smooth(t, 0.604, 1.0))
        else:
            shoulder_line += face * 0.005 * np.sin(pi * t)
        # Interpolate towards the armhole without collapsing the cross
        # section midway between it and the front of the shirt.
        side_lift = face * (0.012 if woman else 0.013) * np.sin(t * pi) ** 0.864
        full = shoulder_line + reach * side_lift
        z = full + (side_z - full) * smooth(a, 0.715, 1.0)
        z += (low_z - z) * smooth(t, 0.218, 0.0)
        # Maintain coincident side seams at the pit and shoulders.
        z[0] = low_z
        z[-1] = top_z
        top = np.stack([x, y, z], -1)
        p = np.concatenate([trunk, top], axis=0)
        x, y, z = p.transpose(2, 0, 1)
        waist_zone = smooth(y, waist + 0.022, waist + 0.074) * smooth(
            y, waist + 0.23, waist + 0.068
        )
        # The fabric is constrained at a few points around the waistband.
        # Tension falls off across the panel instead of wrapping around it
        # like a corrugated tube.
        lay = np.arctan2(x, face * (z - 0.011))
        seed = 0.617 * number + 0.34 * face
        falls = np.sin(lay * 12.7 + 1.87 * np.sin(1.6 * lay + seed) + y * 5.77)
        gathers = np.cos(lay * 24.3 - y * 16.6 + seed)
        tuck = waist_zone * (0.0037 * falls + 0.00164 * gathers)
        tuck -= (
            0.0047
            * ridge(y - waist - 0.033 - 0.014 * np.cos(3 * lay - seed), 0.01)
            * smooth(y, waist + 0.012, waist + 0.037)
        )
        folds = np.zeros_like(x)
        for c, row, rate, span, radius, scale in [
            (-0.112, 0.083, -0.337, 0.081, 0.014, 0.0084),
            (-0.084, 0.118, -0.198, 0.058, 0.009, 0.0042),
            (0.093, 0.067, 0.417, 0.064, 0.012, 0.0064),
            (0.027, 0.048, -0.131, 0.054, 0.009, 0.0059),
            (0.121, 0.162, 0.233, 0.054, 0.017, 0.0065),
            (-0.121, 0.178, 0.513, 0.068, 0.016, 0.0056),
            (0.104, 0.229, 0.517, 0.077, 0.012, 0.0059),
            (-0.117, 0.239, -0.288, 0.062, 0.014, 0.0049),
        ]:
            off = x - c * face
            dy = (
                y
                - (waist + row)
                - face * rate * off
                + 0.022 * np.sin(seed + row * 23.0 + off * 9.0)
                + 1.4 * off**2
            )
            folds += scale * np.exp(-((off / span) ** 2)) * ridge(dy, radius)
        # A different pair of diagonals radiate towards each armhole.
        for sign in [1, -1]:
            land = sign * x - 0.136
            dy = y - under - sign * 0.013 * face - land * (0.77 if sign > 0 else 0.545)
            diagonal = 0.006 * ridge(dy, 0.012) + 0.0031 * ridge(dy - 0.043, 0.009)
            folds += diagonal * np.exp(-((land / 0.049) ** 2)) * (0.84 if back else 1.0)
        if back:
            folds += (
                0.0043
                * np.sin(x * 59.0 + y * 4.11 + seed)
                * smooth(y, under - 0.123, under + 0.104)
            )
            yoke = neck - 0.124 + 0.81 * x * x
            folds -= 0.0014 * ridge(y - yoke, 0.005)
        # Carry a few tension lines all the way over the side seam.
        lateral = 0.023 * np.sin(y * 11.0 + number * 1.34) + 0.21 * z
        crease = 0.0031 * ridge(y - waist - 0.112 + lateral, 0.017) - 0.002 * ridge(
            y - waist - 0.077 - 0.22 * z, 0.013
        )
        folds *= 1.0 - smooth(a, 0.812, 1.0)
        folds += crease * smooth(a, 0.52, 0.889)
        offset = (folds + tuck * (1.0 - smooth(a, 0.827, 1.0))) * ease
        offset *= smooth(y, neck - 0.052, under + 0.036) * smooth(
            y, waist + 0.007, waist + 0.049
        )
        side = smooth(a, 0.761, 1.0)
        x += offset * ((1.0 - side) * np.sin(lay) + side * np.sign(q))
        z += face * offset * np.cos(lay) * (1.0 - side)
        # Shoulder rotations belong mostly to the raglan sleeve. The
        # neckline follows the upper spine, independent of raised elbows.
        w = np.zeros((*y.shape, 34))
        # At most four joints influence any one point. Finish the
        # lumbar blend before adding the clavicle and upper arm.
        lumbar = smooth(y, waist + 0.016, min(waist + 0.16, under - 0.102))
        thorax = smooth(y, waist + 0.056, under - 0.078)
        upper_chest = smooth(y, 1.147, under + 0.048)
        w[..., 0] = 1.0 - lumbar
        w[..., 1] = lumbar * (1 - thorax)
        w[..., 2] = lumbar * thorax * (1.0 - upper_chest)
        w[..., 3] = lumbar * thorax * upper_chest
        upper_weight = smooth(y, under - 0.073, under + 0.108)
        reach = smooth(a, 0.317, 0.958)
        move = (
            reach
            * (0.24 + 0.47 * upper_weight)
            * smooth(y, under - 0.076, under + 0.041)
        )
        for side, bone in [(1, 14), (-1, 24)]:
            share = smooth(a, 0.65, 1.0) * (0.44 - 0.108 * upper_weight)
            w[..., bone] = move * (1.0 - share) * (q * side > 0)
            w[..., bone + 1] = move * share * (q * side > 0)
        w[..., :4] *= (1 - move)[..., None]
        rise_factor = smooth(y, neck - 0.027, neck + 0.024) * (
            1.0 - smooth(abs(x), 0.048, 0.114)
        )
        transfer = w[..., 3] * rise_factor * 0.15
        w[..., 4] = transfer
        w[..., 3] -= transfer
        # Keep adjacent surfaces on the same bones and texel boundary.
        # Use a small patch of chart space just for the facing.
        panels.grid(p, w, (q + 1) * 0.5, y - 0.92, 1 if back else 0, not back)
        rows.append((p, w))
    return rows, rise, necks


def sleeves(profile, joints, body, rise, panels):
    number = int(profile.name[-2:])
    woman = profile.sex == "female"
    reach = [0.173, 0.152, 0.182, 0.188, 0.157, 0.178][number - 1]
    radius = [0.053, 0.0415, 0.060, 0.053, 0.043, 0.053][number - 1]
    under = 0.166 if woman else 0.195
    for side, bone in ((1, 15), (-1, 25)):
        axis = unit(joints[bone + 1, :3, 3] - joints[bone, :3, 3])
        up = unit(np.array([-axis[1] * side, axis[0] * side, 0]))
        forward = np.cross(axis, up) * side
        start = joints[bone, :3, 3]
        col = -1 if side == 1 else 0

        def loop(index, col=col):
            a = body[0][index][-rise - 1 :, col]
            b = body[1][index][-rise - 1 : -1, col]
            return np.concatenate([a, b[::-1]])

        armhole = loop(0)[None, :, :]
        w0 = loop(1)[None, :, :]
        u = np.linspace(0, 1, 2 * rise + 1)[None, :]
        t = np.r_[
            np.linspace(0, 0.755, 18),
            0.797,
            0.828,
            0.847,
            0.859,
            0.891,
            0.936,
            0.981,
            0.996,
            1.0,
        ][..., None]
        a = tau * u
        # The deltoid rounds over the shoulder and narrows to the bicep.
        # The sleeve straightens about two centimetres above the binding.
        direction = -np.cos(a)[..., None] * up + np.sin(a)[..., None] * forward
        edge = reach - 0.0041 * np.cos(a) + 0.0031 * np.sin(a)

        def ring(
            depth,
            r,
            origin=start + 0.003 * forward - 0.002 * up,
            axis=axis,
            direction=direction,
        ):
            return origin + depth[..., None] * axis + direction * r[..., None]

        lip = ring(edge, np.full_like(edge, radius))
        roll = ring(
            edge * (0.63 if woman else 0.604), np.full_like(edge, radius * 1.042)
        )
        base = armhole.copy()
        side_vec = np.array([side, 0.0, 0.0])
        bottom = smooth(np.cos(a), -0.17, 0.96)
        yoke = (1.0 - np.cos(a)) * 0.5
        curve1 = base + (0.015 + 0.031 * yoke)[..., None] * side_vec
        curve1 += (
            forward * (np.sin(a) * 0.013)[..., None] + up * (0.013 * bottom)[..., None]
        )
        curve1 -= np.array([0.0, 1.0, 0.0]) * (0.008 * yoke - 0.011 * bottom)[..., None]
        curve2 = roll - (0.031 + 0.022 * yoke)[..., None] * axis
        curve2 += (0.003 + 0.003 * yoke)[..., None] * direction
        # Use a cubic at the shoulder with the same tangent on the flat.
        v = np.minimum(t / 0.604, 1.0)[..., None]
        bend = (
            (1 - v) ** 3 * base
            + 3 * v * (1 - v) ** 2 * curve1
            + 3 * v * v * (1 - v) * curve2
            + v**3 * roll
        )
        linear = roll + (lip - roll) * ((t - 0.604) / 0.396)[..., None]
        k = smooth(t, 0.466, 0.662)[..., None]
        p = bend + (linear - bend) * k
        # A tucked underarm and the pulling fold above the elbow.
        angle = a + 0.43 * side + 0.31 * number
        stress = smooth(np.cos(a), -0.65, 0.816)
        ripples = 0.0034 * np.sin(
            5 * a + 0.71 * np.sin(t * 7.0 + angle) + angle - t * 1.2
        )
        ripples += 0.00187 * np.cos(9 * a - t * 6.9 + np.sin(a + number))
        folds = (
            0.0065 * ridge(t - 0.363 - 0.069 * np.sin(2 * a + side), 0.082)
            + 0.0034 * ridge(t - 0.58 + 0.138 * np.sin(a + side), 0.068)
        ) * stress
        displacement = (
            (ripples + folds) * smooth(t, 0.012, 0.326) * smooth(t, 0.899, 0.67)
        )
        displacement += 0.00226 * ridge(t - 0.873, 0.022) + 0.00135 * ridge(
            t - 0.993, 0.017
        )
        p += displacement[..., None] * direction
        shoulder = smooth(t, 0.0, 0.694)
        forearm = 0.061 * smooth(t * edge, under - 0.068, under + 0.031)
        w = w0 * (1.0 - shoulder[..., None])
        w[..., bone] += shoulder * (1.0 - forearm)
        w[..., bone + 1] += shoulder * forearm
        # The raised binding and its inside must share the exact pose.
        inner = (
            p[-1][None, :, :]
            + direction * np.array([-0.0012, -0.0031, -0.0042, -0.019])[:, None, None]
        )
        inner -= axis * np.array([-0.0006, 0.0005, 0.007, 0.022])[:, None, None]
        p = np.concatenate([p, inner])
        w = np.concatenate([w, np.repeat(w[-1:], 4, axis=0)])
        v = np.r_[t[:, 0] * 0.91, 0.928, 0.94, 0.96, 1.0][:, None]
        panels.grid(p, w, u, v, 2 if side == 1 else 3, side < 0)


def polo(Surface, profile, joints):
    panels = Panels()
    body, rise, necks = chest(profile, joints, panels)
    sleeves(profile, joints, body, rise, panels)
    neckline(profile, joints, body, necks, panels)
    buttons(profile, body, panels)
    return panels.mesh(Surface)


def neckline(profile, joints, body, opening, panels):
    number = int(profile.name[-2:])
    woman = profile.sex == "female"
    short = number in [2, 5]
    neck = joints[4, 1, 3]
    center = len(body[0][0][-1]) // 2
    nz = -0.007 if woman else 0.018
    for side in (1, -1):
        # Sew the yoke to a bias-cut band, returning the inside facing
        # through the V. The neck extends down behind the facing.
        ids = center + side * np.arange(opening + 1)

        def rim(index, ids=ids):
            front = body[0][index][-1, ids]
            back = body[1][index][-1, ids[-2::-1]]
            return np.concatenate([front, back])

        line = rim(0)
        wt = rim(1)
        flat = np.array([0.0, 0.0, nz])
        bias = (line - flat) * np.array([1.0, 0.0, 1.0])
        reach = unit(bias)
        a = np.linspace(0, 1, len(line))[None, :]
        notch = smooth(a, 0.01, 0.167)
        layers = np.array([0.0, 0.068, 0.141, 0.386, 0.674, 1.0])[:, None]
        slope = np.stack(
            [
                np.sign(line[:, 0]) * 0.008 * np.ones(len(line)),
                np.full(len(line), 0.017),
                np.zeros(len(line)),
            ],
            -1,
        )
        lining = line + layers[..., None] * (
            slope[None, :, :] * (1 - notch)[..., None] - 0.054 * reach[None, :, :]
        )
        lining[:, :, 1] -= layers * (0.016 + 0.019 * notch)
        lining[-1, :, 0] *= 0.366
        panels.grid(lining, wt, a, layers, 10, side > 0)
        # Stand at the back, progressively less height below the throat.
        t = np.array([0.0, 0.047, 0.18, 0.52, 0.811, 0.945, 1.0, 0.975, 0.74])[:, None]
        y = np.array([-0.003, 0.011, 0.026, 0.032, 0.037, 0.04, 0.042, 0.045])
        lift = np.interp(a, [0, 0.076, 0.175, 0.437, 0.58, 0.78, 0.9, 1], y)
        lift *= 0.573 if number == 2 else 0.481 if number == 5 else 0.817
        cut = np.array(
            [
                0.0008,
                0.0025,
                0.0023,
                0.0009,
                -0.0006,
                -0.0019,
                -0.0031,
                -0.0046,
                -0.0063,
            ]
        )[:, None]
        stand = line + cut[..., None] * reach
        stand[:, :, 1] += lift * t
        stand -= reach * (t**1.761 * notch)[..., None] * (0.006 if short else 0.002)
        stand[:, :, 0] += side * notch * t * (0.0005 if short else 0.0016)
        stand[:, :, 2] += t * 0.007 * (1.0 - smooth(a, 0.041, 0.29))
        stand[:, :, 1] += 0.006 * smooth(a, 0.249, 0.046) * smooth(a, 0, 0.105) * t
        panels.grid(
            stand,
            wt,
            a,
            np.array([0, 0.047, 0.18, 0.52, 0.811, 0.945, 0.981, 0.993, 1.0])[:, None],
            4,
            side > 0,
        )
        if short:
            continue
        # The roll line sits high at the nape. The two leaf tips splay
        # above the button line with a subtle bias from the overlap.
        points = np.array(
            [
                [0.000, 0.023, -0.049, 0.084, 0.061, -0.116, 0.122],
                [0.047, 0.033, -0.036, 0.079, 0.073, -0.096, 0.116],
                [0.118, 0.046, -0.023, 0.073, 0.089, -0.070, 0.106],
                [0.223, 0.062, -0.007, 0.056, 0.104, -0.038, 0.088],
                [0.342, 0.073, 0.012, 0.031, 0.118, -0.019, 0.054],
                [0.475, 0.079, 0.025, 0.009, 0.125, -0.01, 0.022],
                [0.623, 0.075, 0.037, -0.025, 0.119, -0.009, -0.021],
                [0.776, 0.056, 0.046, -0.057, 0.086, -0.013, -0.069],
                [0.91, 0.026, 0.05, -0.078, 0.04, -0.018, -0.103],
                [1.0, 0, 0.051, -0.081, 0, -0.018, -0.112],
            ]
        )
        u = np.linspace(0, 1, 43)[None, :]
        arc = PchipInterpolator(points[:, 0], points[:, 1:])(u)
        crest = arc[:, :, :3]
        leaf = arc[:, :, 3:]
        # Give the roll at the nape room for a low crouch. Bring the
        # points towards the collarbone on the modern, shorter collars.
        back = smooth(u, 0.243, 0.823)
        crest[:, :, 1] -= 0.016 * back
        crest[:, :, 0] *= 0.965
        crest[:, :, 2] *= 0.96
        leaf[:, :, 0] *= 0.93
        leaf[:, :, 1] -= 0.006 * back
        leaf[:, :, 2] *= 0.934
        leaf[:, :, 2] += 0.001 * smooth(u, 0.315, 0)
        leaf[:, :, 1] += 0.012 * (1.0 - smooth(u, 0, 0.34))
        lean = side * 0.0041 * (1.0 - smooth(u, 0.07, 0.421))
        leaf[:, :, 1] += lean
        leaf[:, :, 0] -= lean
        if number == 3:
            leaf[:, :, 0] *= 0.946
            leaf[:, :, 1] += 0.013 * (1.0 - smooth(u, 0.0, 0.64))
        if number == 6:
            leaf[:, :, 1] += 0.018 * (1.0 - smooth(u, 0.13, 0.641))
        weight = interpolate(wt[None, :, :].repeat(2, 0), 0.0 * u, u * (len(wt) - 1))
        # Roll over the stand, then turn the fabric under the outer edge.
        v = np.array(
            [
                -0.114,
                -0.049,
                0.0,
                0.069,
                0.16,
                0.29,
                0.43,
                0.56,
                0.72,
                0.858,
                0.932,
                0.978,
                0.995,
                1.0,
                0.998,
                0.976,
                0.826,
                0.481,
                0.179,
                0.021,
            ]
        )[:, None]
        bulge = (
            0.777
            * np.array(
                [
                    -0.0059,
                    -0.0032,
                    0,
                    0.0024,
                    0.0048,
                    0.0071,
                    0.0078,
                    0.0072,
                    0.0058,
                    0.0036,
                    0.0023,
                    0.0012,
                    0.0005,
                    -0.0003,
                    -0.0012,
                    -0.0028,
                    -0.0038,
                    -0.002,
                    -0.001,
                    -0.003,
                ]
            )[:, None]
        )
        dy = np.array(
            [
                -0.008,
                -0.0014,
                0.001,
                0.00184,
                0.0011,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                -0.0008,
                -0.0011,
                -0.0016,
                -0.0026,
                -0.003,
                -0.002,
                -0.005,
            ]
        )[:, None]
        normal = unit(crest * np.array([1.0, 0.0, 1.0]))
        shape = (
            crest
            + (leaf - crest) * np.maximum(v, 0.0)[..., None]
            + normal * bulge[..., None]
        )
        shape[:, :, 1] += dy
        shape[:, :, 0] *= side
        shape += np.array([0.0, neck, nz])
        chart = np.r_[
            0.01,
            0.016,
            0.022,
            0.069,
            0.16,
            0.29,
            0.43,
            0.56,
            0.72,
            0.858,
            0.932,
            0.96,
            0.978,
            0.992,
            0.996,
            np.ones(5),
        ]
        panels.grid(shape, weight, u, chart[:, None], 5, side < 0)


def buttons(profile, body, panels):
    """Cut a placket on the front, including button rims or a zip pull."""
    p, w = body[0]
    center = p.shape[1] // 2
    number = int(profile.name[-2:])
    zip_up = number == 2
    # Index the panel directly. The placket follows the chest even
    # where the last row bends in towards the hollow of the throat.
    height = p[-1, center, 1] - (0.088 if profile.sex == "female" else 0.106)
    low = np.interp(height, p[:, center, 1], np.arange(len(p)))
    row = np.r_[np.linspace(low, len(p) - 1, 41)][:, None]
    overlap = np.array(
        [-0.0012, 0.0014, 0.002, 0.0024, 0.0024, 0.0029, 0.0018, 0.0006, -0.0012]
    )[None, :]
    span = 0.017 if not zip_up else 0.009
    delta = np.interp(row[:, 0], np.arange(len(p)), p[:, center + 1, 0])[:, None]
    x = np.linspace(-1, 1, 9)[None, :] * span
    col = center + x / delta
    strip = interpolate(p, row, col)
    normal = unit(np.cross(np.gradient(strip, axis=1), np.gradient(strip, axis=0)))
    opening = np.linspace(0, 1, len(row))[:, None]
    strip += normal * (overlap * smooth(opening, 0, 0.06))[..., None]
    weight = interpolate(w, row, col)
    uv = np.linspace(0, 1, 9)[None, :]
    panels.grid(strip, weight, uv, opening, 7, True)

    def button(u):
        i = np.interp(height + u, strip[:, 4, 1], np.arange(len(row)))
        origin = interpolate(strip, i, 4.0)
        weights = interpolate(weight, i, 4.0)
        norm = unit(interpolate(normal, i, 4.0))
        up = unit(np.cross(norm, [1.0, 0.0, 0.0]))
        across = unit(np.cross(up, norm))
        angle = np.linspace(0, 2 * pi, 25)[None, :]
        radius = np.array([0.061, 0.701, 0.836, 0.911, 1.0, 0.987, 0.791])[:, None]
        offset = np.array([0.0022, 0.0025, 0.0031, 0.0033, 0.0027, 0.0012, -0.00037])[
            :, None
        ]
        xx = radius * np.cos(angle)
        yy = radius * np.sin(angle)
        if zip_up:
            xx *= 0.653
            yy *= 1.61
        d = 0.00568 if number != 4 else 0.0063
        cap = (
            origin
            + d * (across * xx[..., None] + up * yy[..., None])
            + norm * offset[..., None]
        )
        panels.grid(
            cap, weights, (xx + 1) / 2, (yy / (1.61 if zip_up else 1.0) + 1) / 2, 8
        )

    if number != 5:
        if not zip_up:
            button(0.018)
        button(0.069 if not zip_up else 0.077)
