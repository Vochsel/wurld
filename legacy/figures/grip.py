"""Fit the full finger chains to a club handle before reducing the skeleton."""

import numpy as np
from scipy.spatial.transform import Rotation


def unit(v):
    return v / np.maximum(1e-11, np.linalg.norm(v, axis=-1, keepdims=True))


def ramp(v, a, b):
    t = np.clip((v - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def rotate_segment(p, origin, end, target, tip):
    src = unit(end - origin)
    dst = unit(tip - target)
    axis = np.cross(src, dst)
    angle = np.arctan2(np.linalg.norm(axis), src @ dst)
    rot = Rotation.from_rotvec(angle * unit(axis)).as_matrix()
    scale = np.linalg.norm(tip - target) / np.linalg.norm(end - origin)
    delta = p - origin
    delta += (scale - 1) * np.outer(delta @ src, src)
    return delta @ rot.T + target


def resting_finger(joints, which, side):
    """Preserve phalanx lengths. The outer fingers curl further in."""
    spread = np.array([-0.057, -0.013, 0.032, 0.096, -0.39]) * side
    angles = np.deg2rad(
        [[18, 38, 54], [21, 45, 62], [25, 53, 70], [29, 58, 76], [52, 39, 37]][which]
    )
    target = [joints[0]]
    for k, (a, length) in enumerate(
        zip(angles, np.linalg.norm(np.diff(joints, axis=0), axis=1))
    ):
        lateral = spread[which]
        if which == 4:
            lateral += k * 0.18 * side
        direction = unit(np.array([np.cos(a), np.sin(a), lateral]))
        target.append(target[-1] + length * direction)
    return np.array(target)


def grip(surface, bones, weights):
    # The baked axes are outward from the shaft towards the knuckles,
    # through the palm towards the fingers, and down the shaft. The two
    # frames have opposite handedness. Wrist roll is added per frame.
    position = np.zeros_like(surface.p)
    relaxed = np.zeros_like(surface.p)
    influence = np.zeros((len(surface.p), 2))
    for i, side in enumerate(["Left", "Right"]):
        sign = 1 - 2 * i
        start, end = bones[side + "Hand"]
        across = sign * (bones[side + "HandPinky1"][0] - bones[side + "HandIndex1"][0])
        x = unit(end - start)
        y = unit(np.cross(across, x))
        wrist = np.stack([x, y, np.cross(x, y)]).T
        u = unit(np.array([82, 25, 0]))
        v = np.array([-u[1], u[0], 0])
        z = np.array([0.0, 0.0, sign])
        rise = 0.436
        sideway = np.sqrt(1 - rise**2)
        A = wrist @ np.column_stack((u * sideway + z * rise, v, u * rise - z * sideway))
        p = (surface.p - start) @ wrist
        front = p[:, 0]
        mask = (front > -0.055) & (np.linalg.norm(p, axis=1) < 0.251)
        influence[mask, 1] = sign * (front[mask] + 0.072)
        local = ((surface.p - start) @ A) * 0.964 - [
            0.08573 * sideway,
            0,
            0.08573 * rise,
        ]
        # The hand follows the wrist at the cuff. Only knuckles and
        # fingertips stay completely rigid in the club frame.
        influence[mask, 0] = ramp(front[mask], 0.013, 0.094)
        base = local.copy()
        r = np.linalg.norm(local[:, :2], axis=1)
        base[:, :2] *= np.maximum(0.93, 0.0129 / np.maximum(r, 0.001))[:, None]
        for j, finger in enumerate(["Index", "Middle", "Ring", "Pinky", "Thumb"]):
            raw = [bones[side + "Hand" + finger + str(f + 1)] for f in range(3)]
            joints = [raw[0][0], raw[1][0], raw[2][0], raw[2][1]]
            open_hand = (np.array(joints) - start) @ wrist
            idle = resting_finger(open_hand, j, sign)
            source = (np.array(joints) - start) @ A * 0.964 - [
                0.08573 * sideway,
                0,
                0.08573 * rise,
            ]
            if finger == "Thumb":
                # The thumb lies along the handle and under the heel
                # of the other hand, on the opposite side to the fingers.
                pose = (
                    np.array(
                        [source[0] * 1000, [-34, -3, 19], [-23, 4, 39], [-18, 11, 55]]
                    )
                    * 0.001
                )
            else:
                along = [0.0315, 0.0102, -0.0107, -0.0304][j]
                a = np.deg2rad(
                    [
                        [-74, -6, 54, 116],
                        [-58, 12, 76, 141],
                        [-46, 18, 78, 142],
                        [-36, 12, 60, 112],
                    ][j]
                )
                radius = np.array(
                    [
                        0.032 - j * 0.0014,
                        0.025 - j * 0.0005,
                        0.024 - j * 0.0005,
                        0.022 - j * 0.0005,
                    ]
                )
                pose = np.column_stack(
                    [np.cos(a) * radius, np.sin(a) * radius, np.full(4, along)]
                )
                pose[:, 2] += [0, 0, -0.0008, -0.0018]
            for k in range(3):
                idx, order = np.array(
                    weights["mixamorig:" + side + "Hand" + finger + str(k + 1)]
                ).T
                idx = idx.astype(int)
                posed = rotate_segment(
                    local[idx], source[k], source[k + 1], pose[k], pose[k + 1]
                )
                base[idx] += order[:, None] * (posed - local[idx])
                curl = rotate_segment(
                    p[idx], open_hand[k], open_hand[k + 1], idle[k], idle[k + 1]
                )
                relaxed[idx] += order[:, None] * ((curl - p[idx]) @ wrist.T)
        radial = np.maximum(0.001, np.linalg.norm(base[:, :2], axis=1))
        base[:, :2] *= np.maximum(1, 0.0124 / radial)[:, None]
        position[mask] = base[mask]
    # Held hands use the independent shaft coordinates above. The bind
    # mesh is also seen without a club, for example while walking.
    surface.p += relaxed
    return position, influence
