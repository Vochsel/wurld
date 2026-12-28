# /// script
# requires-python = ">=3.11"
# dependencies = ["ezc3d==1.7.3", "scipy>=1.13", "numpy>=2"]
# ///
"""Bake CMU optical golf takes and an optional local Mixamo chip.

Run from the repository root. Clips contain rig-space joint targets only.
Raw files stay in the user's cache. See public/credits.html for sources.
"""

import argparse
import base64
import hashlib
import json
import subprocess
import urllib.request
from pathlib import Path

import ezc3d
import numpy as np
from scipy.ndimage import gaussian_filter1d
from scipy.spatial.transform import Rotation

ROOT = Path(__file__).resolve().parents[1]
MIRROR = "https://raw.githubusercontent.com/D-sorganization/UpstreamDrift/83f4a1ff9e4a6d549c3072c6278b7c5359c5744a/data/cmu_mocap/subject_64"
# CMU Graphics Lab, subject 64. Select complete club and body tracks.
SOURCES = {
    "64_01": "bfa60767b82a07a4494a988a0d35621187963c269e4a019d29fd1133cc065648",
    "64_08": "351b34f3f84f1bc19c04f4fd4f278264b29edfb84fcfdff477f51ec15fdfdcdc",
    "64_12": "c4810cbbd267d02c73cac263fb9db3a5842bdeba8cfd5d00ac3269458267cd45",
    "64_15": "45bfc659fc2a5d13e0c9c0641055ce34e85411db80a8313decde59bcaac325fe",
}


def source(cache, name):
    p = cache / (name + ".c3d")
    if not p.exists():
        with urllib.request.urlopen(MIRROR + "/" + p.name, timeout=60) as response:
            data = response.read()
        if hashlib.sha256(data).hexdigest() != SOURCES[name]:
            raise ValueError("Unexpected capture " + name)
        p.write_bytes(data)
    if hashlib.sha256(p.read_bytes()).hexdigest() != SOURCES[name]:
        raise ValueError("Capture checksum " + name)
    return p


def unit(axis):
    return axis / np.maximum(1e-9, np.linalg.norm(axis, axis=-1, keepdims=True))


def smooth(p, sigma=1.4):
    return gaussian_filter1d(p, sigma, axis=0, mode="nearest")


def frame(x, y=None, z=None):
    # X points left along the line of play, Y up, Z towards the ball.
    x = unit(x)
    if z is not None:
        y = np.cross(z, x)
    z = unit(np.cross(x, y))
    return np.stack([x, np.cross(z, x), z], axis=2)


def quat(mat):
    q = Rotation.from_matrix(mat).as_quat()
    for i in range(1, len(q)):
        if q[i - 1] @ q[i] < 0:
            q[i] *= -1
    return q


def foot(heel, toe, ankle, knee, side, offset):
    front = unit(toe - heel)
    yaw = np.unwrap(np.arctan2(front[:, 0], front[:, 2]))
    pitch = -np.arcsin(front[:, 1])
    pitch -= np.mean(pitch[:24])
    # Remove the lateral distance from the ankle skin marker to the joint.
    pos = ankle - side * offset * np.stack(
        [np.cos(yaw), np.zeros_like(yaw), -np.sin(yaw)], axis=1
    )
    shift = knee[:, [0, 2]] - pos[:, [0, 2]]
    shift[:, 0] -= side * offset * 0.82
    lift = heel[:, 1] - np.mean(heel[:24, 1])
    return np.column_stack((pos[:, 0], pos[:, 2], yaw, pitch, lift, shift))


def optical(path):
    doc = ezc3d.c3d(str(path))
    names = [s.split(":")[-1] for s in doc["parameters"]["POINT"]["LABELS"]["value"]]
    assert doc["header"]["points"]["frame_rate"] == 120
    # Source frame is Z-up, with shot direction along negative X.
    data = doc["data"]["points"][[0, 2, 1]].transpose(2, 1, 0) * [-0.001, 0.001, 0.001]
    markers = {k: data[:, i] for i, k in enumerate(names)}
    origin = np.mean((markers["LANK"][:24] + markers["RANK"][:24]) * 0.5, axis=0)
    origin[1] = 0

    def point(*keys):
        pts = np.mean([markers[k] for k in keys], axis=0)
        if not np.all(np.isfinite(pts)):
            raise ValueError("Occluded marker " + str(keys))
        return pts - origin

    def mid(*keys):
        return smooth(point(*keys))

    pelvis = mid("LFWT", "RFWT", "LBWT", "RBWT")
    hip = frame(
        mid("LFWT", "LBWT") - mid("RFWT", "RBWT"),
        z=mid("LFWT", "RFWT") - mid("LBWT", "RBWT"),
    )
    # Waist markers sit on the belt, above the hip joints. Remove their
    # static forward tilt but retain pelvic rotation and lateral transfer.
    hip = hip @ Rotation.from_euler("x", -0.121).as_matrix()
    root = pelvis.copy()
    root[:, 1] -= np.mean(pelvis[:24, 1]) + 0.043
    root[:, 2] -= 0.048
    shoulders = mid("LSHO", "RSHO")
    thorax = frame(mid("LSHO") - mid("RSHO"), y=shoulders - pelvis)
    head = frame(
        mid("LFHD", "LBHD") - mid("RFHD", "RBHD"),
        z=mid("LFHD", "RFHD") - mid("LBHD", "RBHD"),
    )
    head = head @ Rotation.from_euler("x", 0.173).as_matrix()
    feet = [
        foot(
            mid(s + "HEE"),
            mid(s + "TOE"),
            mid(s + "ANK"),
            mid(s + "KNE"),
            s == "L" and 1 or -1,
            0.038,
        )
        for s in "LR"
    ]
    # Use the measured shaft even at full speed. A long baseline suppresses
    # noise better than inferring its direction from the two wrist markers.
    tip, shaft, handle = [smooth(point("WEP" + str(i)), 0.58) for i in [3, 2, 1]]
    direction = unit(0.71 * (tip - handle) + 0.29 * unit(shaft - handle) * 0.655)
    # Project the midpoint of the hand markers onto the club once per take.
    # This keeps the shaft rigid even when the wrists roll over.
    gripLength = float(
        np.median(np.sum((tip - mid("LFIN", "RFIN")) * direction, axis=1))
    )
    hands = tip - gripLength * direction
    speed = np.gradient(tip, axis=0)[:, 0] * 120
    start = np.median(tip[:26, 0])
    candidates = (tip[:, 1] < 0.207) & (speed > np.max(speed[tip[:, 1] < 0.207]) * 0.54)
    hit = int(np.argmin(np.where(candidates, np.abs(tip[:, 0] - start), np.inf)))
    if not candidates[hit] or not 90 < hit < len(tip) - 60:
        raise ValueError("Could not locate strike")
    print(
        path.stem,
        "impact",
        hit,
        "peak m/s",
        round(speed[candidates].max(), 2),
        "grip m",
        round(gripLength, 3),
    )
    # Report elbow targets, not rotations tied to the performer’s arm length.
    return take(
        120,
        hit,
        root,
        hip,
        thorax,
        head,
        feet,
        [mid(s + "ELB") for s in "LR"],
        hands,
        direction,
        [mid(s + "WRA", s + "WRB") for s in "LR"],
        mid("LFHD", "RFHD", "LBHD", "RBHD"),
        shoulders,
    )


def take(
    rate,
    hit,
    root,
    hip,
    thorax,
    head,
    feet,
    elbows,
    hands,
    direction,
    wrists,
    head_centre,
    shoulders,
):
    tracks = np.concatenate(
        [
            root,
            quat(hip),
            quat(thorax),
            quat(head),
            *feet,
            *elbows,
            hands,
            direction,
            *wrists,
            head_centre,
            shoulders,
        ],
        axis=1,
    )
    assert tracks.shape[1] == 53 and np.all(np.isfinite(tracks))
    quant = np.rint(tracks * 8192)
    assert np.max(np.abs(quant)) < 32767
    return {
        "hz": rate,
        "impact": hit,
        "count": len(tracks),
        "data": base64.b64encode(quant.astype("<i2").tobytes()).decode("ascii"),
    }


def chip(path):
    # The 60 Hz Mixamo Golf Chip supplied with the project has a body rig
    # and no golf club. Never mistake it for the optical prop tracks above.
    raw = json.loads(
        subprocess.check_output(
            ["node", str(ROOT / "figures/read-chip.mjs"), str(path)]
        )
    )
    if raw["rate"] != 60 or len(raw["frames"]) != 766:
        raise ValueError("Expected the full 12.75 s Golf Chip")
    seq = np.array(raw["frames"])
    v = {k: seq[:, i] for i, k in enumerate(raw["names"])}

    def at(k):
        return v[k][:, [2, 1, 0]] * [-1, 1, 1]

    def rot(k):
        return (
            Rotation.from_quat(v[k][:, 3:]).as_matrix()[:, [2, 1, 0], :]
            * np.array([-1, 1, 1])[None, :, None]
        )

    centre = np.mean((at("LeftFoot")[:36] + at("RightFoot")[:36]) * 0.5, axis=0)
    centre[1] = 0

    def joint(k):
        return at(k) - centre

    pelvis = joint("Hips")
    pelvis[:, 1] -= np.mean(pelvis[:36, 1]) + 0.034
    arms, feet, directions, hands = [], [], [], []
    hit = 395
    for i, s in enumerate(["Left", "Right"]):
        arms.append(joint(s + "ForeArm"))
        ankle = joint(s + "Foot")
        feet.append(
            foot(ankle, joint(s + "ToeBase"), ankle, joint(s + "Leg"), 1 - 2 * i, 0)
        )
        hands.append(joint(s + "HandMiddle1"))
        rotation = rot(s + "Hand")
        key = rotation[0].T @ np.array([0, -0.845, 0.535])
        contact = rotation[hit].T @ np.array([-0.091, -0.838, 0.538])
        weight = np.clip((np.arange(len(rotation)) - 315) / 74, 0, 1)
        weight *= 1 - np.clip((np.arange(len(rotation)) - 412) / 89, 0, 1)
        weight = weight * weight * (3 - 2 * weight)
        correction = key + (contact - key) * weight[:, None]
        directions.append(np.einsum("nij,nj->ni", rotation, correction))
    return take(
        60,
        hit,
        pelvis,
        rot("Hips"),
        rot("Spine2"),
        rot("Head"),
        feet,
        arms,
        np.mean(hands, axis=0),
        unit(smooth(np.mean(directions, axis=0), 0.82)),
        [joint(s + "Hand") for s in ["Left", "Right"]],
        joint("Head"),
        (joint("LeftArm") + joint("RightArm")) * 0.5,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, default=ROOT / ".cache/mocap")
    parser.add_argument(
        "--chip", type=Path, help="Local Mixamo Golf Chip.fbx, with skin"
    )
    parser.add_argument(
        "--output", type=Path, default=ROOT / "src/engine/players/captures.json"
    )
    a = parser.parse_args()
    a.cache.mkdir(exist_ok=True, parents=True)
    clips = {k: optical(source(a.cache, k)) for k in SOURCES}
    if a.chip:
        clips["chip"] = chip(a.chip)
    elif a.output.exists() and "chip" in (old := json.loads(a.output.read_text())):
        clips["chip"] = old["chip"]
    a.output.parent.mkdir(parents=True, exist_ok=True)
    a.output.write_text(json.dumps(clips, separators=(",", ":")) + "\n")
    print("Saved", a.output, a.output.stat().st_size, "bytes")
