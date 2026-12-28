# /// script
# requires-python = ">=3.11"
# dependencies = ["ezc3d==1.7.3", "scipy>=1.13", "numpy>=2"]
# ///
"""Fit the local Mixamo performances to the course's joint targets.

Run uv run figures/fairway.py ~/Downloads. Only rig-space targets are
written. The supplied FBX files, character skins and bind poses stay local.
"""

import argparse
import json
import subprocess
from pathlib import Path

import numpy as np
from capture import ROOT, foot, smooth, take, unit
from scipy.spatial.transform import Rotation


def read(directory, name, frames, heading=90):
    path = directory / (name + ".fbx")
    data = json.loads(
        subprocess.check_output(
            ["node", str(ROOT / "figures/read-chip.mjs"), str(path)]
        )
    )
    if data["rate"] != 60 or len(data["frames"]) != frames:
        raise ValueError(f"Expected {frames} samples of {name} at 60 Hz")
    rig = np.array(data["frames"])
    basis = Rotation.from_euler("y", heading, degrees=True).as_matrix()
    pts = rig[:, :, :3] @ basis.T
    angles = basis @ Rotation.from_quat(rig[:, :, 3:].reshape(-1, 4)).as_matrix()
    rot = angles.reshape(*pts.shape[:2], 3, 3)
    return {k: (pts[:, i], rot[:, i]) for i, k in enumerate(data["names"])}


def centre(rig, bone):
    return (rig["Left" + bone][0] + rig["Right" + bone][0]) * 0.5


def assemble(rig, start, end, lead=None, hold=0, overlap=10):
    # Set the origin once, at the middle of the shoes at address. The
    # second performer moves in the opposite world direction to the first.
    origin = np.mean(centre(rig, "Foot")[start : start + 8], axis=0)
    origin[1] = 0
    data = {k: (p[start:end] - origin, q[start:end]) for k, (p, q) in rig.items()}
    if lead is None:
        return data
    # Register the two stationary stances and remove the small residual
    # translation/rotation mismatch across the last few preparation frames.
    base = np.mean(centre(lead, "Foot")[-8:], axis=0)
    base[1] = 0
    k = np.linspace(0, 1, overlap)
    k = (k * k * (3 - 2 * k))[:, None]
    for b, (p, q) in data.items():
        a, r = lead[b]
        j = len(a) - hold
        a = a[j:] - base
        r = r[j:]
        # Fade the difference at the join without repeating a held pose.
        a[-overlap:] += k * (p[0] - a[-1])
        diff = Rotation.from_matrix(q[0] @ r[-1].T).as_rotvec()
        r[-overlap:] = Rotation.from_rotvec(k * diff).as_matrix() @ r[-overlap:]
        data[b] = (np.concatenate([a, p]), np.concatenate([r, q]))
    return data


def ease(a, b, x):
    k = np.clip((x - a) / (b - a), 0, 1)
    return k * k * (3 - 2 * k)


def bake(rig, impact, address, impact_dir, key):
    def pos(b):
        return rig[b][0]

    def rot(b):
        return rig[b][1]

    t = (np.arange(len(pos("Head"))) - impact) / 60
    home = impact - ({"drive": 69, "putt": 57, "pitch": 86}.get(key, 108))
    root = pos("Hips").copy()
    root[:, 1] -= 1.022
    feet = []
    axes = []
    for i, s in enumerate(("Left", "Right")):
        ankle = pos(s + "Foot")
        feet.append(
            foot(ankle, pos(s + "ToeBase"), ankle, pos(s + "Leg"), 1 - 2 * i, 0)
        )
        # No tracked shaft in these files. Fit the club in both hand
        # frames at address and at the low point of the swing.
        q = rot(s + "Hand")
        a = q[home].T @ unit(np.array(address))
        b = q[impact].T @ unit(np.array(impact_dir))
        w = ease(-0.76, -0.08, t) * ease(0.91, 0.16, t)
        axes.append(np.einsum("nij,nj->ni", q, a + w[:, None] * (b - a)))

    hands = smooth(centre(rig, "HandMiddle1"), 1.09)
    direction = unit(smooth(np.mean(axes, axis=0), 1.21))
    return take(
        60,
        impact,
        root,
        rot("Hips"),
        rot("Spine2"),
        rot("Head"),
        feet,
        [smooth(pos(s + "ForeArm"), 1.4) for s in ("Left", "Right")],
        hands,
        direction,
        [smooth(pos(s + "Hand"), 1.4) for s in ("Left", "Right")],
        pos("Head"),
        centre(rig, "Arm"),
    )


def gesture(rig, walking=False):
    # Keep the free hands separate. The central marker and direction
    # represent the left knuckles and the line along the putter grip.
    def pos(b):
        return rig[b][0]

    def rot(b):
        return rig[b][1]

    if walking:
        # Remove the actor's forward motion, preserving lateral sway.
        # The lane supplies travel distance for a walk on sloping turf.
        root = pos("Hips")
        shift = np.linspace(root[0], root[-1], len(root))
        shift[:, 0] = root[:, 0].mean()
        shift[:, 1] = 0
        for p, _ in rig.values():
            p -= shift
    feet = []
    for i, s in enumerate(("Left", "Right")):
        ankle = pos(s + "Foot")
        toes = pos(s + "ToeBase")
        f = foot(ankle, toes, ankle, pos(s + "Leg"), 1 - i * 2, 0)
        # A toe aimed straight down has no reliable compass bearing.
        # Use the across-foot axis to separate yaw from heel lift.
        across = rot(s + "Foot")[:, :, 0]
        f[:, 2] = np.unwrap(np.arctan2(-across[:, 2], across[:, 0]))
        front = rot(s + "Foot")[:, :, 2]
        f[:, 3] = np.arctan2(-front[:, 1], np.linalg.norm(front[:, [0, 2]], axis=1))
        if walking:
            # The walk begins with a raised left foot. Calibrate the
            # pitch of each sole at mid-stance rather than on frame one.
            k = 30 if not i else 60
            f[:, 3] -= f[k, 3]
            f[:, 4] -= f[k, 4]
        feet.append(f)
    pelvis = pos("Hips").copy()
    pelvis[:, 1] -= 1.012
    hand = pos("LeftHandMiddle1")
    shaft = rot("LeftHand") @ (
        rot("LeftHand")[0].T @ unit(np.array([0.32, -0.87, 0.29]))
    )
    return take(
        60,
        0,
        pelvis,
        rot("Hips"),
        rot("Spine2"),
        rot("Head"),
        feet,
        [pos(s + "ForeArm") for s in ("Left", "Right")],
        hand,
        shaft,
        [pos(s + "Hand") for s in ("Left", "Right")],
        pos("Head"),
        centre(rig, "Arm"),
    )


def sequence(directory):
    drive = assemble(
        read(directory, "Golf Drive (1)", 205),
        0,
        154,
        read(directory, "Golf Drive Setup", 549),
        126,
    )
    putt = assemble(
        read(directory, "Golf Putt", 145),
        0,
        145,
        read(directory, "Golf Pre-Putt", 771),
        138,
    )
    # Keep 3.25 seconds of address before each impact where available.
    long_drive = assemble(read(directory, "Golf Drive", 927, -90), 312, 644)
    pitch = assemble(read(directory, "Golf Chip (1)", 239), 0, 214)
    return {
        "drive": bake(drive, 195, [-0.08, -0.81, 0.58], [-0.166, -0.81, 0.59], "drive"),
        "putt": bake(putt, 195, [0, -0.94, 0.33], [0, -0.94, 0.33], "putt"),
        "full": bake(long_drive, 195, [0, -0.83, 0.56], [-0.19, -0.80, 0.56], "full"),
        "pitch": bake(pitch, 86, [-0.07, -0.86, 0.5], [-0.13, -0.865, 0.5], "pitch"),
        "walk": gesture(read(directory, "Walking", 63, 0), walking=True),
        "celebrate": gesture(
            assemble(read(directory, "Golf Putting Victory", 413), 0, 413)
        ),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument(
        "--output", type=Path, default=ROOT / "src/engine/players/round.json"
    )
    args = parser.parse_args()
    clips = sequence(args.directory)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(clips, separators=(",", ":")) + "\n")
    for name, target in clips.items():
        print(name, target["count"], "frames, contact at", target["impact"])
