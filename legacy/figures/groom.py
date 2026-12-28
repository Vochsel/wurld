"""Shape six haircuts and grow tapered wisps over the low frequency volume."""

import numpy as np


def norm(v):
    return v / np.maximum(1e-9, np.linalg.norm(v, axis=-1, keepdims=True))


def ramp(x, a, b):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def groom(hair, cap, index):
    rx, rz, ry, cz, cy = cap
    origin = np.array([0.0, cy - 0.018, cz])
    rng = np.random.default_rng(327 + index)
    male = index not in [2, 5]
    if male:
        # Crown height, recession at the temples, lift above the eyebrows.
        x, y, z = hair.p.T
        brow = cy - 0.032
        forward = ramp(z - cz, 0.014, 0.088)
        peak = ramp(y - brow, 0.069, 0.121)
        hairline = forward * ramp(y - brow, -0.036, 0.008) * (1 - peak)
        lift = [0, 0.009, 0, 0.004, 0.017, 0, -0.013][index]
        retreat = [0, 0.015, 0, 0.011, 0.010, 0, 0.009][index]
        y += hairline * (lift + 0.009 * ramp(abs(x), 0.014, 0.061))
        z -= hairline * retreat
        # Recover an irregular nape edge with shorter growth below the ear.
        nape = ramp(z - cz, -0.039, -0.079) * ramp(y - brow, 0.021, -0.067)
        if index == 4:
            # Fine swept grey hair with a distinct temple recession.
            y += peak * 0.003
            z -= 0.007 * forward * ramp(y - brow, 0.043, 0.084)
            y += (
                0.008
                * ramp(abs(x), 0.052, 0.078)
                * ramp(z - cz, 0.014, 0.051)
                * ramp(y - brow, -0.12, -0.025)
            )
        if index == 3:
            y -= 0.006 * peak
            z -= 0.003 * hairline
        y -= nape * (0.0032 * np.sin(277 * x) + 0.0023 * np.sin(434 * x))
        if index in (1, 4):
            y -= peak * (0.004 if index == 1 else -0.001)
        if index == 6:
            z += forward * 0.0027
        # Clip close to the hairline, softening the silhouette behind the
        # ears. Compress into the neck at the ends of the shortest hairs.
        taper = ramp(y - brow, -0.008, -0.085) * ramp(z - cz, -0.012, -0.074)
        z += (cz - z) * (0.089 if index == 3 else 0.058) * taper
        x *= 1.0 - taper * 0.066
        y += taper * (0.009 if index == 3 else 0.004)
    else:
        # Strip the old rigid, vertical cards from the tied portion. Keep
        # the original fine hair sweeping back from both temples.
        from scipy.sparse import csr_matrix
        from scipy.sparse.csgraph import connected_components

        e = np.vstack([hair.faces[:, [k, (k + 1) % 3]] for k in range(3)])
        count, idx = connected_components(
            csr_matrix((np.ones(len(e)), e.T), shape=(len(hair.p),) * 2), directed=False
        )
        front = np.full(count, -1.0)
        np.maximum.at(front, idx, hair.p[:, 2])
        use = front[idx[hair.faces[:, 0]]] > cz - 0.075
        hair.faces = hair.faces[use]
        hair.faces_uv = hair.faces_uv[use]
        y = hair.p[:, 1]
        back = ramp(hair.p[:, 2], cz - 0.047, cz - 0.095)
        hair.p[:, 2] += back * 0.013 * ramp(y, cy - 0.011, cy - 0.096)
    p = hair.p
    f = hair.faces
    tri = p[f]
    # Scatter roots uniformly over the visible surface. A few tufts grow
    # in a different direction from their neighbours along the hairline.
    area = np.linalg.norm(
        np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0]), axis=1
    )
    mask = tri.mean(axis=1)[:, 1] > cy - 0.119
    count = 1960 if male else 1258
    weights = area * mask
    idx = rng.choice(len(tri), size=count, p=weights / weights.sum())
    blend = rng.dirichlet([1, 1, 1], count)
    root = (tri[idx] * blend[:, :, None]).sum(axis=1)
    # Use an ellipsoid rather than the card normals, which can face both
    # ways. The comb has one part and a changing grain over the crown.
    n = norm((root - origin) / np.array([rx, 1.21 * ry, rz]) ** 2)
    x, y, z = root.T
    high = ramp(y, cy - 0.016, cy + 0.041)
    front = ramp(z, cz + 0.018, cz + 0.098)
    part = np.sin((x - 0.026) * 107 + y * 22)
    brush = 0.28 * np.sin(118 * x - 73 * z) + 0.11 * np.cos(72 * z + 69 * y)
    if male:
        flow = np.column_stack(
            [
                brush + high * (0.29 + 0.38 * part),
                -0.79 + 1.83 * front + 0.45 * high,
                -0.32 - 0.61 * high,
            ]
        )
        length = rng.uniform(0.01, 0.027, count) * (0.34 + 0.77 * high)
        raised = rng.uniform(0.0006, 0.0037, count) + front * high * rng.uniform(
            0, 0.0049, count
        )
    else:
        flow = np.array([0, cy + 0.005, cz - 0.116]) - root
        length = rng.uniform(0.013, 0.042, count)
        raised = rng.uniform(0.0009, 0.0023, count)
    flow = norm(flow) + rng.normal(0, 0.166, (count, 3))
    tangent = norm(flow - n * (flow * n).sum(axis=1, keepdims=True))
    binormal = norm(np.cross(n, tangent))
    width = rng.uniform(0.00017, 0.00053, count)
    sway = brush * length * 0.47 + rng.normal(0, 0.0017, count)
    # Six vertices per clump. The root penetrates the scalp and the tip
    # follows the curvature of the skull, avoiding flat crossing planes.
    columns = []
    for t in (0.0, 0.48, 1.0):
        height = (
            -0.0018 * (1 - t)
            + raised * np.sin(2.47 * t)
            - 0.0033 * (t * length / 0.027) ** 2
        )
        q = (
            root
            + t * tangent * length[:, None]
            + height[:, None] * n
            + binormal * (t * t * sway)[:, None]
        )
        edge = binormal * (width * (1.0 - 0.95 * t))[:, None]
        columns.extend([q - edge, q + edge])
    start = len(hair.p)
    points = np.stack(columns, axis=1).reshape(-1, 3)
    triangles = (
        start
        + 6 * np.arange(count)[:, None, None]
        + np.array([[0, 2, 1], [1, 2, 3], [2, 4, 3], [3, 4, 5]])
    ).reshape(-1, 3)
    # x encodes pigment variation within a strand. This small unused region
    # of the neutral atlas is opaque, including in the shadow pass.
    uv = np.column_stack(
        [
            rng.uniform(0.055, 0.32, count).repeat(6),
            np.tile([0.37, 0.37, 0.42, 0.42, 0.47, 0.47], count),
        ]
    )
    hair.faces_uv = np.concatenate((hair.faces_uv, triangles - start + len(hair.uv)))
    hair.uv = np.concatenate([hair.uv, uv])
    hair.weights = np.concatenate(
        [
            hair.weights,
            np.repeat((hair.weights[f[idx]] * blend[:, :, None]).sum(1), 6, axis=0),
        ]
    )
    hair.p = np.concatenate([hair.p, points])
    hair.faces = np.concatenate([hair.faces, triangles])
    return start


def roots(p, n, f, ao, kinds, expr, hair):
    # Hair cards are cutouts. Cast a soft short shadow onto the skin with
    # the fitted hair envelope instead of baking opaque card silhouettes.
    from scipy.spatial import cKDTree

    skin = np.flatnonzero((kinds == 1) & (np.abs(p[:, 0]) < 0.12) & (p[:, 1] > 1.49))
    ids = np.flatnonzero(hair)
    scalp = p[ids] + expr[ids, 0]
    index = np.searchsorted(ids, f[hair[f[:, 0]]])
    corners = scalp[index]
    texture = cKDTree(
        np.concatenate(
            (
                scalp,
                corners.mean(1),
                0.5 * (corners + np.roll(corners, 1, axis=1)).reshape(-1, 3),
            )
        )
    )
    distance, _ = texture.query(p[skin])
    ao[skin] *= 0.42 + 0.58 * ramp(distance, 0.003, 0.025)
    # The hair texture is quite opaque near some of the mesh boundaries.
    # Lower the root density on downward facing tufts.
    directions = norm(scalp - np.array([0, p[:, 1].max() - 0.083, 0.057]))
    sn = n[ids]
    ao[ids] = 0.946 - 0.273 * ramp(sn[:, 1], -0.38, -0.75) * ramp(
        directions[:, 2], -0.56, 0.56
    )


def tie_back(hair, cap, index):
    """A bundle through the rear arch. Twist broader locks around a
    tapered core, then trace finer flyaways from the same moving frame."""
    from scipy.interpolate import CubicSpline
    from tailoring import Panels

    _rx, _rz, _ry, cz, cy = cap
    rng = np.random.default_rng(612 + index)
    loose = index == 2
    knots = np.array(
        [
            [0.0, 0, 0.003, -0.067, 0.021],
            [0.105, 0, 0.003, -0.094, 0.017],
            [0.164, 0, 0.004, -0.114, 0.0125],
            [0.227, -0.001, 0.005, -0.137, 0.018],
            [0.299, -0.005, -0.004, -0.152, 0.022],
            [0.48, -0.009, -0.052, -0.16, 0.024],
            [0.701, -0.004, -0.119, -0.153, 0.021],
            [0.879, 0.002, -0.174, -0.144, 0.016],
            [1.0, -0.007, -0.208, -0.129, 0.003],
        ]
    )
    if not loose:
        knots[:, 2] *= 0.814
        knots[:, 1] *= -1.756
        knots[:, 4] *= 1.192
    curve = CubicSpline(knots[:, 0], knots[:, 1:])
    origin = np.array([0.0, cy, cz])
    pieces = Panels()
    bind = np.eye(34)[5]

    def row(t, a, thick, noise):
        profile = curve(t)
        center = origin + profile[..., :3]
        tangent = norm(curve(t, 1)[..., :3])
        flank = norm(np.cross(tangent, [1.0, 0.0, 0.0]))
        up = np.cross(flank, tangent)
        fan = up * np.cos(a)[..., None] + flank * np.sin(a)[..., None]
        return center + fan * (profile[..., 3] * thick + noise)[..., None]

    # The core and the tie survive both mesh reductions. Individual
    # flyaways are only used at portrait distance.
    t = np.linspace(0, 0.977, 23)[:, None]
    turn = np.linspace(0, 2 * np.pi, 29)[None, :]
    a = turn + 0.57 * t
    p = row(t, a, 0.825 + 0.052 * np.sin(9 * turn + 3 * t), 0)
    pieces.grid(p, bind, 0.514 + 0.064 * np.cos(12 * turn) ** 2, t, reverse=True)
    t = np.linspace(0.141, 0.188, 7)[:, None]
    p = row(t, turn, 1.048, 0.0021 + 0.00091 * np.sin((t - 0.14) * 222.0))
    pieces.grid(p, bind, 0.976, t + turn * 0.0, reverse=True)
    for i in range(210):
        fine = i >= 47
        start = rng.uniform(0.015, 0.114)
        end = rng.uniform(0.758, 1.044 if fine else 1.008)
        t = np.linspace(start, end, 16 if fine else 23)[:, None]
        cols = 2 if fine else 3
        theta = 2 * np.pi * i * 0.618034
        swing = rng.uniform(0.75, 1.23)
        phase = rng.uniform(0, 2 * np.pi)
        k = ramp(t, 0.142, 0.432)
        shift = (
            swing * k * (0.327 * np.sin(7 * t + phase) + 0.174 * np.sin(17 * t + theta))
        )
        wave = (
            (0.0018 if loose else 0.0045)
            * k
            * np.sin((29 if loose else 74) * t + phase)
        )
        if fine:
            wave += 0.0093 * k * rng.normal(0, 0.471) * np.sin(5 * t + theta)
        height = rng.uniform(0.94, 1.174) if fine else rng.uniform(0.911, 1.011)
        wide = rng.uniform(0.006, 0.023) if fine else rng.uniform(0.132, 0.226)
        span = wide * (1.0 - 0.971 * ramp(t, end - 0.148, end))
        across = np.linspace(-1.0, 1.0, cols)[None, :]
        angle = theta + shift + across * span
        shell = height - 0.162 * (1.0 - k) - 0.041 * across**2
        p = row(t, angle, shell, wave)
        pigment = rng.uniform(0.662, 0.882) if fine else rng.uniform(0.558, 0.808)
        pieces.grid(p, bind, pigment - 0.027 * across, t.clip(0, 1), reverse=True)
    b = pieces.mesh(type(hair))
    hair.faces = np.concatenate([hair.faces, b.faces + len(hair.p)])
    hair.faces_uv = np.concatenate([hair.faces_uv, b.faces_uv + len(hair.uv)])
    hair.p = np.concatenate([hair.p, b.p])
    hair.uv = np.concatenate([hair.uv, b.uv])
    hair.weights = np.concatenate([hair.weights, b.weights])
