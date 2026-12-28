"""Fit the head in the rest pose. Project both cameras onto its surface."""

import json
from pathlib import Path

import numpy as np
from scipy.interpolate import RBFInterpolator

FACES = Path(__file__).resolve().parent / "references"


def ramp(x, a, b):
    t = ((x - a) / (b - a)).clip(0, 1)
    return t * t * (3.0 - 2.0 * t)


def plane(p):
    eye = p[[468, 473]].mean(0)
    across = p[473, :2] - p[468, :2]
    length = np.linalg.norm(across)
    x, y = across / length
    basis = np.array([[x, -y, 0], [y, x, 0], [0, 0, 1]])
    return eye, basis, length


def fit_head(profile, surfaces, cap):
    index = int(profile.name.rsplit("_", 1)[1])
    filename = FACES / f"actor{index}.json"
    if not filename.exists():
        return None
    meta = json.loads(filename.read_text())
    src = np.array(meta["mesh"])
    ref = np.array(meta["front"])
    w, h = meta["size"]
    dx, dy = meta["outer"]
    ear = np.array(meta["ear"])
    rx, rz, _ry, cz, cy = cap
    offset = np.array([0.0, cy - 0.032, cz])
    # Millimetres per pixel in the orthographic mesh render.
    step = 0.0003
    source, axes, span = plane(src)
    origin, rotate, dist = plane(ref)
    scale = span / dist
    target = (ref - origin) @ rotate * scale
    target[:, 2] *= -1
    target[:, 1] *= -1
    neutral = (src - source) @ axes * [1, -1, -1]
    # Preserve fine details at the eyes and mouth for the texture. The
    # anatomical fit needs a smoother displacement field, with neutral
    # outer anchors to retain ear, scalp and nape positions.
    uv = src[:468, :2].copy()
    base = (uv - 500) * [1, -1]
    delta = target[:468] - neutral[:468]
    anchors = np.array(
        [
            [x, y]
            for x in [-380, -200, 0, 200, 380]
            for y in [-500, -235, 0, 260, 410]
            if abs(x) > 300 or abs(y) > 390
        ]
    )
    motion = RBFInterpolator(
        np.vstack([base, anchors]),
        np.vstack([delta, np.zeros((len(anchors), 3))]),
        smoothing=7300,
    )
    project = RBFInterpolator(base, ref[:468, :2], smoothing=136)
    for name in ["skin", "hair", "eye", "lashes", "brows"]:
        surface = surfaces[name]
        p = surface.p
        q = (p - offset) / step
        ids = (q[:, 1] > -560) & (q[:, 2] > -170) & (np.abs(q[:, 0]) < 367)
        v = q[ids]
        _x, y, z = v.T
        fade = ramp(z, 35, 245) * ramp(y, -538, -348) * ramp(y, 406, 233)
        shape = motion(v[:, :2])
        mirror = motion(v[:, :2] * [-1, 1]) * [-1, 1, 1]
        p[ids] += (
            (0.58 * shape + 0.42 * mirror) * [0.64, 0.693, 0.49] * step * fade[:, None]
        )
        if name != "skin":
            continue
        # Surface correspondences stay fixed when the lips move or an
        # eyelid closes. Both projections follow the same skinned vertex.
        uv_front = project(v[:, :2])
        q2 = (p[ids] - offset) / step
        # Match the profile's visible eye, ear and jaw. A yawed camera
        # sees the sides of the head which are occluded in the front view.
        dz = rz / step * 0.702
        ear_z = (0.004 if rx > 0.089 else 0.000) / step
        factor = (ear[0] - dx) / (dz - ear_z)
        depth = q2[:, 2]
        profile_x = dx + (dz - depth) * factor
        profile_y = dy - (q2[:, 1] + 5) * meta.get("vertical", 1.0) / scale
        uv_profile = np.stack([profile_x, profile_y], axis=1)
        scaled = np.column_stack([uv_front, uv_profile]) / [w, h, w, h]
        coords = np.zeros((len(p), 4))
        coords[ids] = scaled.clip(0.0001, 0.9999)
    return coords


def hair_photo(profile, points, cap):
    # The forehead registration describes the face, not the silhouette.
    # Fit the extra hair volume using a gently wrapped profile projection.
    index = int(profile.name.rsplit("_", 1)[1])
    meta = json.loads((FACES / f"actor{index}.json").read_text())
    eye, _, dist = plane(np.array(meta["front"]))
    _, _, span = plane(np.array(meta["mesh"]))
    w, h = meta["size"]
    u, v = meta["outer"]
    ear, _ = meta["ear"]
    _rx, rz, ry, cz, cy = cap
    scale = dist / (0.3 * span)
    x, y, z = (points * 1000).T
    q = y - cy + 32
    a = (z - cz) / rz
    peak = ry + 32
    heights = [0, 102, 105, 99, 107, 98, 119]
    pitch = scale * (heights[index] / peak)
    front_x = eye[0] + x * scale * 0.935
    front_y = eye[1] - q * pitch
    side_x = ear - (ear - u) * a / 0.728
    side_y = v - q * pitch
    return (np.column_stack([front_x, front_y, side_x, side_y]) / [w, h, w, h]).clip(
        0.0001, 0.9999
    )
