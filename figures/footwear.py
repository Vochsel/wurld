"""Make a pair of spikeless golf shoes on the actor's actual ankle and toe axes.

The last is measured in mm. Each transverse section gives the half width,
the displacement of the centre towards the outside and the instep height.
The two soles share the same last. No image or scanned shoe is required.
"""

import numpy as np
from scipy.interpolate import PchipInterpolator

# Stations run from the rounded heel to the toe spring. The widest part
# lies across the metatarsal heads, just behind the toe bend in the rig.
STATIONS = [
    (-77, 0.061, 0, 51),
    (-75, 14.4, 0.2, 73),
    (-70, 24.1, 0.3, 86),
    (-61, 32.6, 0.4, 94),
    (-49, 38.4, 0.7, 98),
    (-29, 41.9, 1, 101),
    (-6, 43.2, 0.8, 106),
    (13, 42.6, 1.6, 117),
    (32, 42, 3.1, 125),
    (55, 41.6, 5.2, 120),
    (71, 43.8, 5.3, 112),
    (86, 46, 4, 101),
    (104, 49.4, 2.3, 88),
    (122, 52.9, 0.3, 75),
    (138, 55.6, -1.8, 67),
    (152, 56.3, -3.8, 62.5),
    (168, 54.1, -7.7, 59.8),
    (181, 49.1, -11.3, 58),
    (193, 42.9, -14, 55.7),
    (204, 34.3, -16.3, 52.2),
    (212, 24.6, -17, 48.6),
    (217, 14.4, -16.4, 44.3),
    (219, 0.058, -16, 35.9),
]
_last = PchipInterpolator(*[np.asarray(STATIONS)[:, i] for i in (0, slice(1, None))])
stations = np.asarray(STATIONS)[:, 0]


def smooth(x, a, b):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def sole(z):
    # A slight rocker under the toes, a bevel behind the heel and relief
    # under the arch. The contact estimator uses the actual tread vertices.
    bottom = (
        14.1 * smooth(z, 151, 225) ** 1.66
        + 5.9 * smooth(z, -49, -79) ** 2
        + 4.7 * smooth(z, 9, 42) * smooth(z, 89, 49)
    )
    rim = (
        31.3
        - 10 * smooth(z, 5, 164)
        + 12.5 * smooth(z, 174, 221) ** 1.9
        + 5 * smooth(z, -26, -78)
    )
    return bottom, rim


def upper(u, z, extra=0):
    width, shift, top = np.moveaxis(_last(z), -1, 0)
    angle = np.pi * u
    c, s = np.cos(angle), np.maximum(np.sin(angle), 0)
    _, rim = sole(z)
    # Leave the medial arch concave and the outside of the shoe straighter.
    arch = 8.2 * smooth(z, -35, 36) * smooth(z, 111, 55) * smooth(u, 0.57, 0.939)
    rx = width * 0.972 - arch
    x = shift + np.sign(c) * abs(c) ** 0.873 * (rx + extra) * (
        1 - 0.132 * smooth(z, 135, 7) * s
    )
    y = rim - 1.8 + (top - rim + 1.8 + extra) * s**0.82
    return x, y, z


def footwear(Surface, profile, joints):
    points, coords, triangles, weights = [], [], [], []
    female = profile.sex == "female"
    number = int(profile.name[-1])
    length = [1, 0.905, 1.025, 1.013, 0.923, 0.974][number - 1]
    breadth = length * (0.977 if female else 1.0)
    rise = 0.946 if female else 1.0
    cursor = 0

    def shoe(foot, b):
        origin = joints[b, :3, 3].copy()
        origin[1] = 0
        d = joints[b + 1, :3, 3] - joints[b, :3, 3]
        d[1] = 0
        d /= np.linalg.norm(d)
        outer = np.array([d[2], 0, -d[0]]) * (1 - 2 * foot)
        vertical = np.array([0.0, 1.0, 0.0])

        def patch(code, across, along, parameterise, reverse=False, sock=False):
            nonlocal cursor
            u, v = np.meshgrid(across, along)
            x, y, z = parameterise(u, v)
            x, y, z = [np.broadcast_to(a, u.shape).ravel() for a in (x, y, z)]
            model = (
                origin
                + np.outer(x * 0.001 * breadth, outer)
                + np.outer(z * 0.001 * length, d)
                + np.outer(y * 0.001 * rise, vertical)
            )
            if sock:
                # Move the opening onto the shin centreline as the ribbing
                # rises above the shoe. Short socks still overlap the calf.
                shin = joints[b - 1, :3, 3]
                h = smooth(y, 115, 206)
                middle = origin + np.outer(
                    (model[:, 1] - joints[b, 1, 3]) / (shin[1] - joints[b, 1, 3]),
                    shin - origin,
                )
                middle[:, 1] = 0
                model += (middle - origin) * h[:, None]
            points.append(model)
            w = np.zeros((x.size, 34))
            unlock = smooth(y, 81, 140) if sock else 0.0
            toe = smooth(z * length, 111, 164) * (1 - unlock)
            w[:, b - 1] = unlock
            w[:, b] = 1 - unlock - toe
            w[:, b + 1] = toe
            weights.append(w)
            # One small UV chart per material within the two ordinary UV
            # channels. Leave a gutter so 16-bit packing cannot cross a seam.
            a = (u - u.min()) / (u.max() - u.min())
            t = (v - v.min()) / (v.max() - v.min())
            coords.append(
                np.column_stack([(code + 0.01 + 0.98 * a.ravel()) / 16, t.ravel()])
            )
            grid = np.arange(cursor, cursor + u.size).reshape(u.shape)
            aa, bb, cc, dd = (
                g.ravel()
                for g in (grid[:-1, :-1], grid[:-1, 1:], grid[1:, :-1], grid[1:, 1:])
            )
            f = np.vstack(
                (np.column_stack([aa, bb, cc]), np.column_stack([cc, bb, dd]))
            )
            triangles.append(f[:, ::-1] if (reverse != bool(foot)) else f)
            cursor += u.size

        def steps(n):
            return np.linspace(0, 1, n + 1)

        # Inset tread, expanded foam sidewall, single stitched rand.
        for sign in (-1, 1):

            def wall(h, z, sign=sign):
                width, mid, _ = np.moveaxis(_last(z), -1, 0)
                floor, lip = sole(z)
                k = np.interp(
                    h,
                    [0, 0.1, 0.22, 0.31, 0.51, 0.87, 1],
                    [0.938, 0.984, 1, 1.016, 1.027, 1.01, 0.975],
                )
                y = floor + (lip - floor) * h
                return mid + sign * width * k, y, z

            patch(0, [0, 0.1, 0.205], stations, wall, sign < 0)
            patch(1, [0.205, 0.31, 0.51, 0.87, 1], stations, wall, sign < 0)
            patch(
                2,
                [0.92, 1.042],
                stations,
                lambda h, z, sign=sign: (wall(h, z)[0] + sign * 0.69, wall(h, z)[1], z),
                sign < 0,
            )

        def bottom(u, z):
            width, mid, _ = np.moveaxis(_last(z), -1, 0)
            return mid + width * 0.938 * (2 * u - 1), sole(z)[0], z

        patch(0, [0, 0.49, 1], stations, bottom)
        patch(3, steps(28), stations, upper)

        # Moulded heel counter with two flared wings. The toe cap follows
        # the pitch of the vamp instead of sitting on a vertical plane.
        # Pad the counter right up to the collar, sealing the heel.
        def heel(u, v):
            a = 2 * np.pi * u
            height = 100 + 10.4 * np.cos(a)
            r = 0.728 + 0.223 * smooth(v, 0.64, 0.967)
            return (
                np.sin(a) * 39.6 * r,
                44 + v * (height - 44),
                np.cos(a) * (50 + 11 * (1 - v)) * r - 6,
            )

        patch(4, steps(32), steps(8), heel)

        def heel_tab(u, v):
            z = -77.0 + v * (22.0 - 13.0 * abs(1.0 - 2 * u) ** 1.19)
            return upper(u, z, 1.25 * smooth(v, 0.02, 0.41))

        patch(12, steps(18), steps(11), heel_tab)

        def guard(u, v):
            j = 1 - v
            z = 219 - j * (24 + 40 * abs(1 - 2 * u) ** 1.9)
            return upper(u, z, 0.97 * smooth(j, 0.06, 0.24))

        patch(5, steps(22), steps(9), guard)

        # Tongue underneath the laces, binding strip, reinforced eyestays.
        def tongue(u, v):
            lift = (3.4 + 1.21 * np.sin(np.pi * v)) * smooth(v, 1, 0.822)
            return upper(0.343 + 0.314 * u, 32 + 108 * v, lift)

        patch(6, steps(10), steps(13), tongue)
        for side in [-1, 1]:

            def stay(u, v, side=side):
                z = 35 + 102 * v + 2 * u * np.sin(v * 4.0)
                a = 0.5 + side * (0.103 + 0.076 * u - 0.012 * v)
                return upper(a, z, (1.31 + 2.86 * (1 - u)) * smooth(v, 1, 0.91))

            patch(7, steps(4), steps(14), stay, side < 0)

            def quarter(u, v, side=side):
                a = 0.5 + side * (0.158 + u * 0.336)
                z = 58 + (58.0 - 34 * u) * v - 12 * u - 6 * np.sin(u * np.pi)
                return upper(a, z, 0.966 + 1.0 * (1.0 - u))

            patch(8, steps(9), steps(9), quarter, side < 0)
        # Interlaced flat laces, each ridge following its own crossing.
        for i in range(6):
            for side in [-1, 1]:

                def lace(u, v, side=side, i=i):
                    a = 0.5 + (u - 0.5) * 0.257
                    z = 51 + 13.8 * i + side * (u - 0.5) * 12 + (v - 0.5) * 4.1
                    arch = 5.1 + 5.0 * np.sin(np.pi * u) + 0.62 * side
                    return upper(a, z, arch + 0.64 * np.sin(np.pi * v))

                patch(9, steps(8), steps(2), lace)
        # Short, low loops and the two loose ends of a double knot.
        for side in (-1, 1):

            def knot(t, w, side=side):
                a = 0.5 + side * (0.009 + 0.103 * np.sin(t * np.pi)) + (w - 0.5) * 0.021
                z = 53 + side * 8.0 * np.sin(2.0 * np.pi * t) - 9.0 * np.sin(t * np.pi)
                return upper(
                    a, z, 11 + 6.2 * np.sin(np.pi * t) + side * 2.2 + np.sin(np.pi * w)
                )

            patch(9, steps(14), steps(2), knot)

            def tips(t, w, side=side):
                a = 0.5 + side * (0.02 + 0.151 * t) + (w - 0.5) * 0.009
                z = 52 + 15.8 * t + (w - 0.5) * 3.9 + side * 5.0
                return upper(
                    a, z, 11 + 4.4 * np.sin(np.pi * t) - 7.7 * t + np.sin(w * np.pi)
                )

            patch(9, steps(9), steps(2), tips, side < 0)

        # Padded collar and a continuous close-fitting sock, including its
        # folded top. Roll the top edge back into the skin to hide the seam.
        def collar(u, v):
            a = 2 * np.pi * u
            r = 0.907 + np.cos(v * 2 * np.pi) * 0.161
            return (
                np.sin(a) * 39.6 * r,
                99 + 10.4 * np.cos(a) + 9.8 * np.sin(v * 2 * np.pi),
                np.cos(a) * 51 * r - 6.0,
            )

        patch(10, steps(24), steps(6), collar)

        def sock(u, v):
            a = 2 * np.pi * u
            top = (
                (134 if female else (145 if number == 1 else 137))
                if profile.shorts
                else (129 if female else 153)
            )
            h = 66 + (top - 66) * v
            scale = (
                0.71
                + 0.29 * smooth(h, 85, 113)
                + 0.029 * smooth(v, 0.71, 0.745)
                - 0.26 * smooth(v, 0.984, 1)
            )
            rx = (32.2 if female else 32.75) * scale
            rz = (36.2 if female else 37.6) * scale
            return np.sin(a) * rx, h + 1.3 * np.sin(a * 2) * v, np.cos(a) * rz - 3.1

        patch(
            11,
            steps(24),
            [0, 0.235, 0.38, 0.5, 0.63, 0.715, 0.76, 0.9, 0.971, 0.985, 1],
            sock,
            sock=True,
        )

    shoe(0, 8)
    shoe(1, 12)
    f = np.vstack(triangles)
    return Surface(np.vstack(points), np.vstack(coords), f, f, {}, np.vstack(weights))
