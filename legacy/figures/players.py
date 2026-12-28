# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2.1", "scipy>=1.14", "meshoptimizer==0.2.30a0", "embreex==4.4.0.post1"]
# ///
"""Fit adult golf outfits to the common 34-bone skeleton and bake three LODs.

Fits CC0 mesh, texture, rig and morph data from MPFB and MakeHuman to
the packed Rocketbox rest skeleton. Uses fictional portrait sheets for
face shape and projection. Source archives stay in the cache. ImageMagick 7
packs material maps. Run 'uv run figures/players.py' from the repository root.
"""

import argparse
import gzip
import hashlib
import io
import json
import re
import struct
import subprocess
import tempfile
import urllib.request
import zipfile
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

import meshoptimizer
import numpy as np
from embreex import rtcore_scene
from embreex.mesh_construction import TriangleMesh
from footwear import footwear
from grip import grip
from portraits import FACES, fit_head
from scipy.spatial import cKDTree
from scipy.spatial.transform import Rotation
from tailoring import Panels, lower, polo

ROOT = Path(__file__).resolve().parents[1]
CACHE = ROOT / ".cache/figures"
PUBLIC = ROOT / "public/people"
HASHES = {
    "mpfb": "c075b3e9b94b8e5556a5f03f4653602d02ea306de08126e8f55ed6dee28a2dad",
    "makehuman_system_assets": "b542127a8e25547c7c29c19f2d1d2adb9a664c80396ecd694095dbc8028a0107",
}
SYSTEM = "makehuman_system_assets"
ATLAS = (2048, 2048)
# x y width height within the packed material map. UVs at the edge of
# unrelated islands get an extra gutter for the first few mip levels.
PANELS = {
    "skin": (0, 0, 1664, 1664),
    "hair": (0, 1664, 640, 384),
    "eye": (640, 1664, 384, 384),
    "brows": (1024, 1792, 448, 256),
    "lashes": (1472, 1792, 448, 256),
}
PART = {
    "skin": 1,
    "polo": 0,
    "trousers": 3,
    "shoes": 4,
    "hair": 2,
    "brows": 2,
    "lashes": 2,
    "eye": 5,
    "strap": 6,
    "loops": 7,
    "clasp": 8,
    "trim": 10,
}


@dataclass
class Player:
    name: str
    sex: str
    age: float
    complexion: float
    muscle: float
    weight: float
    hair: str
    brows: str
    eye: str
    shorts: float = 0
    width: float = 1

    @property
    def skin(self):
        tone = "african" if self.complexion > 0.58 else "caucasian"
        age = "middleage" if self.age > 0.18 else "young"
        return age + "_" + tone + "_" + self.sex


PLAYERS = [
    Player(
        "Fairway_01",
        "male",
        0.27,
        0.12,
        0.48,
        0.08,
        "short02",
        "eyebrow003",
        "bluegreen",
        shorts=0.581,
    ),
    Player(
        "Fairway_02",
        "female",
        0.12,
        0.15,
        0.26,
        -0.05,
        "ponytail01",
        "eyebrow001",
        "brown",
        width=0.975,
    ),
    Player(
        "Fairway_03",
        "male",
        0.11,
        0.92,
        0.62,
        0.2,
        "short01",
        "eyebrow005",
        "brown",
        width=1.047,
    ),
    Player(
        "Fairway_04",
        "male",
        0.66,
        0.04,
        0.08,
        0.36,
        "short04",
        "eyebrow009",
        "grey",
        width=1.064,
    ),
    Player(
        "Fairway_05",
        "female",
        0.29,
        0.84,
        0.37,
        0.07,
        "ponytail01",
        "eyebrow003",
        "brownlight",
        shorts=0.646,
    ),
    Player(
        "Fairway_06",
        "male",
        0.03,
        0.18,
        0.34,
        -0.03,
        "short01",
        "eyebrow001",
        "brown",
        shorts=0.614,
        width=0.985,
    ),
]


@lru_cache(None)
def archive(pack):
    digest = HASHES[pack]
    name = CACHE / (pack + ".zip")
    if not name.exists():
        CACHE.mkdir(exist_ok=True, parents=True)
        url = (
            f"https://extensions.blender.org/download/sha256:{digest}/add-on-mpfb-v2.0.18.zip"
            if pack == "mpfb"
            else f"https://files.makehumancommunity.org/asset_packs/{pack}/{pack}_cc0.zip"
        )
        req = urllib.request.Request(
            url, headers={"User-Agent": "Wurld player builder"}
        )
        with urllib.request.urlopen(req, timeout=240) as response:
            blob = response.read()
        if hashlib.sha256(blob).hexdigest() != digest:
            raise ValueError("Unexpected archive " + pack)
        name.write_bytes(blob)
    with name.open("rb") as data:
        if hashlib.file_digest(data, "sha256").hexdigest() != digest:
            raise ValueError("Corrupt archive " + pack)
    return zipfile.ZipFile(name)


def rig(name):
    return json.loads(
        archive("mpfb").read("data/rigs/standard/" + name + ".mixamo.json")
    )


def rest(player):
    name = "Male_Adult_01" if player.sex == "male" else "Female_Adult_12"
    with (PUBLIC / (name + ".bin")).open("rb") as file:
        size = struct.unpack("<I", file.read(4))[0]
        skeleton = json.loads(file.read(size))["rest"]
    world = np.array(
        [
            np.linalg.inv(np.array(b["inv"] + [0, 0, 0, 1]).reshape(4, 4))
            for b in skeleton
        ]
    )
    # Place the rotation axis just behind the ears. The motion source's
    # head joint can sit almost 9 cm behind this character's ear canal.
    # A raised or lowered gaze would otherwise pull the jaw off the neck.
    male = player.sex == "male"
    for k, depth, drop in [
        (4, 0.012 if male else -0.002, 0.006),
        (5, 0.044 if male else 0.026, 0.024 if male else 0.012),
    ]:
        world[k, 2, 3] = depth
        world[k, 1, 3] -= drop
        local = np.linalg.inv(world[k - 1]) @ world[k]
        skeleton[k]["t"] = local[:3, 3].tolist()
        skeleton[k]["inv"] = np.linalg.inv(world[k])[:3].ravel().tolist()
    return skeleton, world


def unit(v):
    return v / np.maximum(1e-12, np.linalg.norm(v, axis=-1, keepdims=True))


def ramp(x, a, b):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3.0 - 2.0 * t)


@dataclass
class Surface:
    p: np.ndarray
    uv: np.ndarray
    faces: np.ndarray
    faces_uv: np.ndarray
    groups: dict
    weights: np.ndarray | None = None
    expressions: np.ndarray | None = None


def geometry(blob, base=False):
    positions, uv, faces, faces_uv = [], [], [], []
    name = ""
    groups = {}
    for line in blob.decode("utf8", errors="ignore").splitlines():
        if line.startswith("v "):
            positions.append([float(x) for x in line.split()[1:4]])
        elif line.startswith("vt "):
            uv.append([float(x) for x in line.split()[1:3]])
        elif line.startswith("g "):
            name = line.split()[1]
        elif line.startswith("f "):
            corners = [c.split("/") for c in line.split()[1:]]
            points = [int(c[0]) - 1 for c in corners]
            if base and name != "body":
                groups.setdefault(name, set()).update(points)
                continue
            tex = [int(c[1]) - 1 for c in corners]
            for k in range(1, len(corners) - 1):
                faces.append([points[0], points[k], points[k + 1]])
                faces_uv.append([tex[0], tex[k], tex[k + 1]])
    return Surface(
        np.array(positions) * 0.1,
        np.array(uv),
        np.array(faces),
        np.array(faces_uv),
        {k: sorted(v) for k, v in groups.items()},
    )


@lru_cache(None)
def delta(name):
    blob = archive("mpfb").read("data/targets/" + name + ".target.gz")
    data = np.loadtxt(io.BytesIO(gzip.decompress(blob)))
    result = np.zeros((19158, 3))
    result[data[:, 0].astype(int)] = data[:, 1:4] * 0.1
    return result


# Blend local targets as well as the body proportions. The surface, lash
# bands, attached eyes, hair and brow cards all follow the same landmarks.
FEATURES = [
    {
        "head-square": 0.39,
        "chin-cleft-incr": 0.29,
        "nose-hump-incr": 0.32,
        "nose-scale-depth-decr": 0.16,
        "eyebrows-trans-up": 0.29,
        "mouth-scale-horiz-incr": 0.22,
        "cheek-bones-incr": 0.11,
        "neck-scale-horiz-incr": 0.14,
        "eye-height2-decr": 0.15,
    },
    {
        "head-oval": 0.19,
        "chin-height-decr": 0.17,
        "nose-point-up": 0.25,
        "nose-volume-decr": 0.17,
        "eyebrows-trans-up": 0.28,
        "mouth-dimples-in": 0.22,
        "mouth-upperlip-volume-incr": 0.08,
        "cheek-volume-incr": 0.34,
        "cheek-bones-incr": 0.27,
        "eye-corner2-up": 0.15,
    },
    {
        "head-rectangular": 0.26,
        "chin-width-incr": 0.29,
        "nose-flaring-incr": 0.14,
        "eye-height2-decr": 0.19,
        "mouth-laugh-lines-in": 0.14,
        "cheek-bones-incr": 0.21,
        "neck-scale-horiz-incr": 0.22,
    },
    {
        "head-round": 0.23,
        "head-age-incr": 0.69,
        "chin-height-decr": 0.21,
        "nose-point-down": 0.24,
        "nose-width1-incr": 0.29,
        "mouth-upperlip-volume-decr": 0.15,
        "eyebrows-trans-up": 0.33,
        "mouth-laugh-lines-in": 0.61,
        "cheek-volume-incr": 0.34,
        "eye-bag-incr": 0.36,
        "eye-height2-decr": 0.21,
    },
    {
        "head-diamond": 0.13,
        "chin-width-decr": 0.12,
        "nose-point-up": 0.21,
        "nose-width2-incr": 0.18,
        "mouth-scale-horiz-incr": 0.31,
        "cheek-bones-incr": 0.21,
        "eye-corner2-up": 0.21,
        "eye-height2-decr": 0.18,
    },
    {
        "head-oval": 0.29,
        "chin-height-decr": 0.14,
        "nose-scale-depth-decr": 0.23,
        "nose-point-up": 0.17,
        "mouth-dimples-in": 0.22,
        "eyebrows-trans-up": 0.13,
        "cheek-volume-incr": 0.23,
        "eye-height2-decr": 0.22,
    },
]


def physique(profile):
    surface = geometry(archive("mpfb").read("data/3dobjs/base.obj"), True)
    for age, strength in [("young", 1 - profile.age), ("old", profile.age)]:
        sex = profile.sex + "-" + age
        for origin, value in [
            ("caucasian", 1 - profile.complexion),
            ("african", profile.complexion),
        ]:
            surface.p += strength * value * delta("macrodetails/" + origin + "-" + sex)
        for muscle, scale in [
            ("averagemuscle", 1 - profile.muscle),
            ("maxmuscle", profile.muscle),
        ]:
            for weight, amount in [
                ("averageweight", 1 - abs(profile.weight)),
                (
                    "minweight" if profile.weight < 0 else "maxweight",
                    abs(profile.weight),
                ),
            ]:
                if muscle == "averagemuscle" and weight == "averageweight":
                    continue
                surface.p += (
                    strength
                    * scale
                    * amount
                    * delta(
                        "macrodetails/universal-" + sex + "-" + muscle + "-" + weight
                    )
                )
    for target, amount in FEATURES[PLAYERS.index(profile)].items():
        group = target.split("-")[0]
        if group in ["cheek", "eye"]:
            folder = group + "s" if group == "eye" else group
            for side in ["l", "r"]:
                surface.p += amount * delta(f"{folder}/{side}-{target}")
        else:
            surface.p += amount * delta(group + "/" + target)

    def expression(name):
        return delta("expression/units/caucasian/" + name)

    surface.expressions = np.stack(
        [
            expression("eye-left-closure") + expression("eye-right-closure"),
            expression("mouth-corner-puller") * 0.61,
            expression("mouth-open") * 0.43,
        ],
        axis=1,
    )
    surface.p += surface.expressions[:, 1, :] * 0.19
    surface.p[:, 0] *= profile.width

    def joint(t):
        keys = (
            surface.groups[t["cube_name"]] if "cube_name" in t else t["vertex_indices"]
        )
        return surface.p[keys].mean(axis=0)

    bones = {
        k.split(":")[-1]: [joint(b["head"]), joint(b["tail"])]
        for k, b in rig("rig")["bones"].items()
    }
    weights = np.zeros((len(surface.p), 34))

    def fill(name, number):
        w = np.array(source["mixamorig:" + name])
        weights[w[:, 0].astype(int), number] += w[:, 1]

    source = rig("weights")["weights"]
    for i, name in enumerate(["Hips", "Spine", "Spine1", "Spine2", "Neck", "Head"]):
        fill(name, i)
    for i, side in enumerate(["Left", "Right"]):
        for k, name in enumerate(["UpLeg", "Leg", "Foot", "ToeBase"]):
            fill(side + name, 6 + i * 4 + k)
        for k, name in enumerate(["Shoulder", "Arm", "ForeArm", "Hand"]):
            fill(side + name, 14 + i * 10 + k)
        for j, name in enumerate(["Thumb", "Index", "Middle", "Ring", "Pinky"]):
            for segment in range(1, 4):
                fill(
                    side + "Hand" + name + str(segment),
                    18 + i * 10 + min(j, 2) * 2 + min(1, segment - 1),
                )
    total = weights.sum(axis=1)
    missing = np.flatnonzero(total < 1e-5)
    good = np.flatnonzero(total >= 1e-5)
    if len(missing):
        weights[missing] = weights[
            good[cKDTree(surface.p[good]).query(surface.p[missing])[1]]
        ]
    surface.weights = weights / weights.sum(axis=1)[:, None]
    return surface, bones


def fitting(base, pack, id):
    z = archive(pack)
    source = next(n for n in z.namelist() if n.endswith("/" + id + ".mhclo"))
    folder = source[: source.rfind("/") + 1]
    lines = z.read(source).decode("utf-8-sig", errors="ignore").splitlines()
    scale = np.ones(3)
    triples, weights, offsets = [], [], []
    hidden = set()
    mode = "header"
    for line in lines:
        row = line.split()
        if not row or line.startswith("#"):
            continue
        if row[0] in ("verts", "delete_verts"):
            mode = row[0]
        elif mode == "header":
            if row[0] == "obj_file":
                s = geometry(z.read(folder + row[1]))
            elif row[0].endswith("_scale"):
                axis = "xyz".index(row[0][0])
                scale[axis] = abs(
                    base.p[int(row[1]), axis] - base.p[int(row[2]), axis]
                ) / float(row[3])
        elif mode == "verts" and row[0].isdigit():
            if len(row) == 1:
                triples.append([int(row[0])] * 3)
                weights.append([1, 0, 0])
                offsets.append([0, 0, 0])
            else:
                triples.append([int(k) for k in row[:3]])
                weights.append([float(k) for k in row[3:6]])
                offsets.append([float(k) for k in row[6:9]])
        elif mode == "delete_verts" and row[0].isdigit():
            for tok in re.findall(r"\d+\s*-\s*\d+|\d+", line):
                pair = tok.split("-")
                hidden.update(range(int(pair[0]), int(pair[-1]) + 1))
    indices = np.asarray(triples)
    mix = np.asarray(weights)
    assert len(indices) == len(s.p), id
    s.p = (base.p[indices] * mix[..., None]).sum(axis=1) + np.asarray(offsets) * scale
    # Extrapolated barycentric coordinates are valid for garment position.
    # Keep weights convex, with a small blur for loose items at joints.
    bounded = np.clip(mix, 0, 1)
    s.weights = (base.weights[indices] * bounded[..., None]).sum(axis=1)
    s.weights /= s.weights.sum(axis=1)[:, None]
    if id.startswith("eyelash"):
        s.expressions = (base.expressions[indices] * mix[..., None, None]).sum(axis=1)
    return s, hidden, folder


def wardrobe(p):
    return {
        "eye": (SYSTEM, "high-poly", "eyes/materials/" + p.eye + "_eye.png"),
        "hair": (SYSTEM, p.hair, p.hair + "_diffuse.png"),
        "brows": (SYSTEM, p.brows, p.brows + ".png"),
        "lashes": (SYSTEM, "eyelashes01", "eyelashes01.png"),
    }


def axis_map(a, b, c, d, scale=1):
    """Match endpoints without scaling the cross section along with the bone."""
    origin = unit(b - a)
    end = unit(d - c)
    swing = np.cross(origin, end)
    angle = np.arctan2(np.linalg.norm(swing), origin @ end)
    stretch = np.linalg.norm(d - c) / np.linalg.norm(b - a)
    rot = Rotation.from_rotvec(angle * unit(swing)).as_matrix()
    return rot @ (scale * np.eye(3) + (stretch - scale) * np.outer(origin, origin))


def bind(player, bones, world):
    transforms = np.zeros((34, 3, 4))

    def assign(index, p, q, A):
        transforms[index, :, :3] = A
        transforms[index, :, 3] = q - A @ p

    v = world[:, :3, 3]
    waist = bones["LeftUpLeg"][0].copy()
    waist[0] = 0
    neck = bones["Neck"][0]
    length = (v[4, 1] - v[0, 1]) / (neck[1] - waist[1])
    for i in range(5):
        assign(i, waist, v[0], np.diag([1.0, length, 1.0]))
    # Head translation accounts for the slightly different neck pivots.
    # Preserve the proportions of the face, including the eyes and hair.
    neck_tip = bones["Head"][0] * [0, 1, 1]
    # The two motion rigs place the neck pivot at different depths.
    # Follow the anatomical centreline of the new head.
    anchor = v[5].copy()
    anchor[2] = neck_tip[2] - waist[2] + 0.006
    assign(5, neck_tip, anchor, np.eye(3) * (0.982 if player.sex == "male" else 0.97))
    for i, side in enumerate(["Left", "Right"]):
        leg, collar = 6 + 4 * i, 14 + 10 * i
        for index, name in [
            (leg, "UpLeg"),
            (leg + 1, "Leg"),
            (collar, "Shoulder"),
            (collar + 1, "Arm"),
            (collar + 2, "ForeArm"),
        ]:
            a, b = bones[side + name]
            assign(index, a, v[index], axis_map(a, b, v[index], v[index + 1]))
        shoe = leg + 2
        ankle, toe = bones[side + "Foot"]
        angle = np.arctan2(toe[0] - ankle[0], toe[2] - ankle[2])
        yaw = np.arctan2(world[shoe, 0, 1], world[shoe, 2, 1]) - angle
        for j in [shoe, shoe + 1]:
            assign(j, ankle, v[shoe], Rotation.from_euler("y", yaw).as_matrix())
        hand = collar + 3
        a, b = bones[side + "Hand"]
        across = (1 - 2 * i) * (
            bones[side + "HandPinky1"][0] - bones[side + "HandIndex1"][0]
        )
        x = unit(b - a)
        y = unit(np.cross(across, x))
        A = world[hand, :3, :3] @ np.stack([x, y, np.cross(x, y)])
        for j in range(hand, hand + 7):
            assign(j, a, v[hand], A * (0.97 if player.sex == "male" else 0.972))
    return transforms


def apply_binding(s, transforms):
    basis = (s.weights @ transforms.reshape(34, 12)).reshape(-1, 3, 4)
    s.p = np.einsum("nij,nj->ni", basis[:, :, :3], s.p) + basis[:, :, 3]
    if s.expressions is not None:
        s.expressions = np.einsum("nij,nkj->nki", basis[:, :, :3], s.expressions)


def filter_faces(s, mask):
    s.faces = s.faces[mask]
    s.faces_uv = s.faces_uv[mask]


def cover(body, bones, profile):
    # Remove hidden surfaces before triangulation. Only the exposed neck,
    # arms, hands, face and lower legs enter the downloadable mesh.
    p = body.p
    x, y, z = p.T
    neck = bones["Neck"][0][1]
    arm = bones["LeftArm"][0]
    head = (y > neck - 0.109) & (np.abs(x) < 0.159)
    extremities = (np.abs(x) > arm[0] + 0.032) & (
        (y > arm[1] - 0.275) | (np.abs(x) > 0.299)
    )
    # Keep only the final portion of the upper arm under each cuff.
    shoulder = bones["LeftArm"][0]
    along = p.copy()
    along[:, 0] = np.abs(along[:, 0])
    projection = (along - shoulder) @ unit(bones["LeftArm"][1] - shoulder)
    extremities &= projection > 0.119
    ankle = bones["LeftFoot"][0][1]
    legs = (y < (-0.148 if profile.shorts else ankle + 0.16)) & (y > ankle - 0.025)
    filter_faces(body, (head | extremities | legs)[body.faces].all(axis=1))
    # Taper hidden rings to avoid the skin poking through rotating fabric.
    # The collar has its own drape. Extend the neckline down into it
    # without retaining a separate second shoulder under the cloth.
    neck_distance = np.hypot(x, z - 0.011)
    radius = 0.051 + 0.018 * ramp(y, neck - 0.044, neck + 0.018)
    # Bones on the face can extend lower than the neck base, especially
    # at the chin. Reserve the taper for the neck and shoulders.
    inside = (
        head
        * ramp(y, neck + 0.054, neck + 0.008)
        * (1 - ramp(body.weights[:, 5], 0.41, 0.924))
    )
    push = inside * np.maximum(0, 1 - radius / np.maximum(0.01, neck_distance))
    body.p[:, 0] *= 1 - push
    body.p[:, 2] -= (z - 0.011) * push
    for side, sign in [("Left", 1), ("Right", -1)]:
        a, b = bones[side + "Arm"]
        axis = unit(b - a)
        d = (body.p - a) @ axis
        t = (extremities & (sign * x > 0)) * ramp(d, 0.202, 0.138)
        p -= 0.139 * t[:, None] * (p - a - d[:, None] * axis)
    body.p[legs, 2] -= 0.002
    for i in [14, 24]:
        body.weights[head, 3] += body.weights[head, i] + body.weights[head, i + 1]
        body.weights[head, i : i + 2] = 0


def head_asset(s, part, transforms):
    if part == "eye":
        # The second shell is a transparent cornea with an empty UV island.
        # Shade its specular response on the iris in the single opaque pass.
        uv = s.uv[s.faces_uv].mean(axis=1)
        filter_faces(s, (uv[:, 0] < 0.86) | (uv[:, 1] > 0.14))
    s.weights[:] = 0
    s.weights[:, 5] = 1
    apply_binding(s, transforms)


def normals(p, f):
    n = np.zeros_like(p)
    a, b, c = p[f.T]
    normal = np.cross(b - a, c - a)
    for j in f.T:
        np.add.at(n, j, normal)
    return unit(n)


def exposure(p, n, f, count=48):
    # Cosine-weighted visibility within ~12 cm. Bake into one byte per
    # vertex, not into colour, so the shader can still light moving poses.
    if count == 0:
        return np.ones(len(p))
    scene = rtcore_scene.EmbreeScene()
    _mesh = TriangleMesh(scene, np.asarray(p[f], dtype="f"))
    a = unit(
        np.cross(n, np.where((abs(n[:, 1]) < 0.94)[:, None], [0, 1, 0], [1, 0, 0]))
    )
    b = unit(np.cross(n, a))
    origin = (p + 0.00072 * n).astype("f")
    shade = np.zeros(len(p))
    for i in range(count):
        s = (i + 0.5) / count
        azimuth = i * 2.39996323
        direction = np.sqrt(1 - s) * n + np.sqrt(s) * (
            a * np.cos(azimuth) + b * np.sin(azimuth)
        )
        d = scene.run(origin, direction.astype("f"), query="DISTANCE")
        shade += np.where((d > 0) & (d < 0.122), np.exp(-np.minimum(d, 1) / 0.048), 0)
    return np.clip(1.0 - shade / count, 0, 1)


def material_coordinates(s, part):
    if part not in PANELS:
        return np.clip(s.uv, 0, 1)
    x, y, w, h = PANELS[part]
    uv = np.clip(s.uv, 0, 1).copy()
    uv[:, 1] = 1 - uv[:, 1]
    return (np.array([x + 4, y + 4]) + uv * np.array([w - 8, h - 8])) / ATLAS


def atlas(root, name, textures, project):
    # IM handles texture colour spaces, resampling and WebP compression.
    args = ["magick", "-size", f"{ATLAS[0]}x{ATLAS[1]}", "xc:none"]
    with tempfile.TemporaryDirectory(dir=CACHE) as folder:
        for part, (pack, key) in textures.items():
            x, y, w, h = PANELS[part]
            file = Path(folder) / (part + ".png")
            file.write_bytes(archive(pack).read(key))
            args.extend(
                ["(", str(file), "-colorspace", "sRGB", "-resize", f"{w - 8}x{h - 8}!"]
            )
            if part not in ["brows", "lashes", "hair"]:
                args += ["-alpha", "off"]
            args += [
                "-virtual-pixel",
                "edge",
                "-set",
                "option:distort:viewport",
                f"{w}x{h}-4-4",
                "-filter",
                "point",
                "-distort",
                "SRT",
                "0",
                "+repage",
                ")",
                "-geometry",
                f"+{x}+{y}",
                "-composite",
            ]
        face = FACES / ("actor" + str(int(name[-2:])) + ".png")
        if project:
            args += [
                "-background",
                "none",
                "-extent",
                "2048x3072",
                "(",
                str(face),
                "-resize",
                "2048x1024!",
                ")",
                "-geometry",
                "+0+2048",
                "-composite",
            ]
        args.extend(
            [
                "-strip",
                "-quality",
                "92",
                "-define",
                "webp:method=5",
                str(root / (name + ".webp")),
            ]
        )
        subprocess.run(args, check=True)


def waist(tops, profile):
    from scipy.ndimage import gaussian_filter1d

    # Fit an oval around this body's waistband. At the back the belt
    # sits slightly higher. Cloth underneath it is cinched to a common
    # profile and tied to the same pelvic joint to avoid shearing.
    pants = tops["trousers"]
    count = 96
    tau = np.pi * 2
    level = pants.p[:, 1].max() - 0.038
    ring = pants.p[np.abs(pants.p[:, 1] - level) < 0.036]
    z0 = (ring[:, 2].min() + ring[:, 2].max()) * 0.5

    def polar(p):
        return np.arctan2(p[:, 0], p[:, 2] - z0), np.hypot(p[:, 0], p[:, 2] - z0)

    theta, r = polar(ring)
    a = np.arange(count) * tau / count
    dist = np.cos(a[:, None] - theta[None, :])
    widths = gaussian_filter1d(
        np.max(r[None, :] * np.maximum(0, dist) ** 5, axis=1), 2, mode="wrap"
    )

    def radius(phi):
        return np.interp(phi, a, widths, period=tau)

    def height(phi):
        return level - 0.012 * np.cos(phi)

    for part in ["polo", "trousers"]:
        s = tops[part]
        theta, r = polar(s.p)
        d = s.p[:, 1] - height(theta)
        if part == "polo":
            strength = ramp(d, 0.079, 0.015)
            target = radius(theta) - 0.008
            s.p[:, 1] = np.maximum(s.p[:, 1], height(theta) - 0.028)
        else:
            strength = ramp(d, -0.076, -0.018)
            target = radius(theta) - 0.002
            s.p[:, 1] = np.minimum(s.p[:, 1], height(theta) + 0.024)
        size = 1 + strength * (target / np.maximum(0.01, r) - 1)
        s.p[:, 0] *= size
        s.p[:, 2] = z0 + (s.p[:, 2] - z0) * size
        s.weights *= (1 - strength)[:, None]
        s.weights[:, 0] += strength

    def strips(name, paths):
        positions = []
        faces = []
        tex = []
        for angles, section in paths:
            start = len(positions)
            n = len(section)
            for j, angle in enumerate(angles):
                for i, (dy, extra) in enumerate(section):
                    length = radius(angle) + extra
                    positions.append(
                        [
                            np.sin(angle) * length,
                            height(angle) + dy,
                            z0 + np.cos(angle) * length,
                        ]
                    )
                    tex.append([(angle / tau + 0.5) % 1.0, 0.5 + dy / 0.065])
                    if j:
                        a = start + j * n + i
                        b = start + j * n + (i + 1) % n
                        faces.extend([[a - n, a, b], [a - n, b, b - n]])
        mesh = Surface(
            np.array(positions), np.array(tex), np.array(faces), np.array(faces), {}
        )
        mesh.weights = np.zeros((len(mesh.p), 34))
        mesh.weights[:, 0] = 1
        tops[name] = mesh

    strips(
        "strap",
        [
            (
                np.linspace(-np.pi, np.pi, count + 1),
                [
                    (-0.017, -0.003),
                    (-0.017, 0.002),
                    (-0.015, 0.004),
                    (0.015, 0.004),
                    (0.017, 0.002),
                    (0.017, -0.003),
                ],
            )
        ],
    )
    strips(
        "loops",
        [
            (
                a + np.linspace(-0.036, 0.036, 4),
                [(-0.025, -0.003), (-0.017, 0.006), (0.017, 0.006), (0.024, -0.003)],
            )
            for a in [-2.25, -1.43, -0.52, 0.52, 1.43, 2.25, 3.14]
        ],
    )
    bars = [
        (-0.15, 0.15, 0.017, 0.021),
        (-0.15, 0.15, -0.021, -0.017),
        (-0.157, -0.131, -0.019, 0.019),
        (0.131, 0.157, -0.019, 0.019),
        (-0.15, 0.161, -0.0015, 0.0015),
    ]
    strips(
        "clasp",
        [
            (np.linspace(a, b, 7), [(l, 0.003), (l, 0.009), (h, 0.009), (h, 0.003)])
            for a, b, l, h in bars
        ],
    )


def pack(root, player, rest_pose, meshes, rays, head, closing, projections):
    out = {}
    allpos, alluv, allf, parts, weights, morph, normal = [], [], [], [], [], [], []
    for k, s in meshes.items():
        unique, tri = np.unique(
            np.column_stack([s.faces.ravel(), s.faces_uv.ravel()]),
            axis=0,
            return_inverse=True,
        )
        pos, uv = unique.T
        if k == "skin":
            if projections is not None:
                ids = np.flatnonzero(projections[pos, 0])
                out["facial"] = ids.astype("<u2")
                out["camera"] = np.rint(projections[pos[ids]] * 65535).astype("<u2")
            closed, blend = closing
            # The left grip basis is mirrored. Restore outward normals.
            dn = normals(closed, s.faces)[pos]
            dn[s.p[pos, 0] > 0] *= -1
            hand = np.where(np.abs(blend[pos, 1]) > 0)[0]
            out["hand"] = hand.astype("<u2")
            out["grasp"] = np.rint(
                np.clip(
                    np.column_stack([closed[pos[hand]] / 0.256, blend[pos[hand], 0]]),
                    -1,
                    1,
                )
                * 32767
            ).astype("<i2")
            out["tangent"] = np.rint(
                np.clip(np.column_stack([dn[hand], blend[pos[hand], 1] / 0.31]), -1, 1)
                * 127
            ).astype("i1")
        allf.append(tri.reshape(-1, 3) + sum(map(len, allpos)))
        allpos.append(s.p[pos])
        alluv.append(material_coordinates(s, k)[uv])
        parts.append(np.full(len(pos), PART[k], dtype="u1"))
        if k == "hair":
            if projections is not None:
                ids = np.flatnonzero(pos < s.details)
                from portraits import hair_photo

                points = s.p[pos[ids]] + s.expressions[pos[ids], 0]
                coords = hair_photo(player, points, head)
                out["facial"] = np.r_[
                    out["facial"], (ids + sum(map(len, allpos[:-1]))).astype("<u2")
                ]
                out["camera"] = np.vstack(
                    [out["camera"], np.rint(coords * 65535).astype("<u2")]
                )
            detail = pos >= s.details
            parts[-1][detail] = 9
            scalp = np.flatnonzero(~detail) + sum(map(len, allpos[:-1]))
            alluv[-1][detail] = s.uv[uv[detail]]
        weights.append(s.weights[pos])
        normal.append(normals(s.p, s.faces)[pos])
        if s.expressions is not None:
            morph.append(s.expressions[pos])
    f = np.vstack(allf)
    p = np.vstack(allpos)
    low = p.min(0)
    high = p.max(0)
    assert len(p) < 65535 and f.max() < len(p), len(p)
    n = np.vstack(normal)
    uv = np.vstack(alluv)
    w = np.vstack(weights)
    expr = np.vstack(morph)
    kinds = np.concatenate(parts)
    assert np.isfinite(p).all() and np.isfinite(w).all()
    # Geometric occlusion ignores cutout cards and the open cornea. Hair
    # would otherwise draw a helmet shadow where the alpha mask is empty.
    opaque = ~np.isin(kinds[f[:, 0]], [2, 5, 9, 10])
    ao = exposure(p, n, f[opaque], rays)
    ao[kinds == 2] = 0.93
    ao[kinds == 5] = 0.938
    ao[kinds == 9] = 0.987
    from groom import roots

    scalp_mask = np.zeros(len(p), dtype=bool)
    scalp_mask[scalp] = True
    roots(p, n, f, ao, kinds, expr, scalp_mask)
    n[np.linalg.norm(n, axis=1) < 0.1] = [0, 0, 1]
    out["pos"] = np.rint((p - low) / (high - low) * 65535).astype("<u2")
    out["uv"] = np.rint(uv * 65535).astype("<u2")
    out["nor"] = np.rint(n * 127).astype("i1")
    out["kind"] = kinds
    out["occlusion"] = np.rint(ao * 255).astype("u1")
    bone = np.argsort(-w, axis=1)[:, :4]
    influence = np.take_along_axis(w, bone, axis=1)
    influence = np.rint(255 * influence / influence.sum(1, keepdims=True)).astype(int)
    influence[:, 0] += 255 - influence.sum(1)
    assert np.min(influence) >= 0 and np.max(influence) <= 255
    out["bone"] = bone.astype("u1")
    out["weight"] = influence.astype("u1")
    out["face"] = np.rint(np.clip(expr / 0.03, -1, 1) * 127).astype("i1")
    out["tri0"] = f.astype("<u2")
    pf = np.ascontiguousarray(p, dtype="f")
    keep = (kinds != 9) | ((uv[:, 0] > 0.47) & ((uv[:, 0] < 0.602) | (uv[:, 0] > 0.92)))
    indices = f[keep[f[:, 0]]].ravel().astype("u4")
    target = np.empty_like(indices)
    for index, count, error in [(1, 13200, 0.009), (2, 2750, 0.034)]:
        length = meshoptimizer.simplify(
            target, indices, pf, target_index_count=count * 3, target_error=error
        )
        out["tri" + str(index)] = target[:length].astype("<u2")
    header = {
        "id": player.name,
        "lo": low.tolist(),
        "hi": high.tolist(),
        "most": 0.03,
        "heads": len(expr),
        "rest": rest_pose,
        "cap": head,
        "shorts": player.shorts,
        "tailored": 1,
        "parts": [],
    }
    data = b""
    for k, a in out.items():
        name = (
            {"u": "Uint", "i": "Int"}[a.dtype.kind]
            + str(8 * a.dtype.itemsize)
            + "Array"
        )
        header["parts"].append({"k": k, "t": name, "n": a.size, "at": len(data)})
        data += a.tobytes()
        data += b"\0" * (-len(data) % 4)
    text = json.dumps(header, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    (root / (player.name + ".bin")).write_bytes(
        struct.pack("<I", len(text)) + text + data
    )
    print(
        player.name,
        len(p),
        "vertices, triangles",
        *[out["tri" + str(i)].size // 3 for i in range(3)],
        "cap",
        head,
        flush=True,
    )


def bake(profile, options):
    root = options.out
    base, joints = physique(profile)
    skel, world = rest(profile)
    transforms = bind(profile, joints, world)
    shapes = {"skin": base}
    skin = next(
        n
        for n in archive(SYSTEM).namelist()
        if n.startswith("skins/" + profile.skin + "/") and n.endswith("_diffuse.png")
    )
    textures = {"skin": (SYSTEM, skin)}
    for k, (pack_key, item, diffuse) in wardrobe(profile).items():
        surface, _mask, folder = fitting(base, pack_key, item)
        shapes[k] = surface
        textures[k] = (pack_key, diffuse if "/" in diffuse else folder + diffuse)
    closing = grip(base, joints, rig("weights")["weights"])
    cover(base, joints, profile)
    apply_binding(base, transforms)
    # Widen the base of the neck before inserting it into the yoke.
    x, y, z = base.p.T
    level = world[4, 1, 3]
    bell = (
        ramp(y, level + 0.072, level - 0.023)
        * ramp(y, level - 0.18, level - 0.059)
        * ramp(np.abs(x), 0.14, 0.088)
    )
    x *= 1 + bell * (0.14 + 0.055 * profile.muscle)
    z += (z - 0.025) * bell * 0.098
    if profile.sex == "female":
        x *= 1 - 0.244 * bell
        z -= (
            0.016
            * ramp(y, level + 0.074, level + 0.011)
            * ramp(y, level - 0.12, level - 0.06)
            * ramp(z, 0.019, 0.074)
            * ramp(np.abs(x), 0.118, 0.058)
        )
    for k, s in shapes.items():
        if k == "skin":
            continue
        head_asset(s, k, transforms)
    # Shape the muscle belly from the elbow, leaving all wrist and hand
    # measurements untouched so both hands stay locked to the same grip.
    for joint in (15, 25):
        _a, b, c = world[joint : joint + 3, :3, 3]
        delta = base.p - b
        between = unit(c - b)
        d = delta @ between
        around = delta - d[:, None] * between
        arm = np.linalg.norm(around, axis=1) < 0.095
        thick = 0.011 if profile.name.endswith("03") else 0.049
        amount = thick * arm * ramp(d, -0.115, 0.031) * ramp(d, 0.221, 0.094)
        base.p += around * amount[:, None]
    # The calf continues under the ribbed sock, right down to the shoe.
    # Tuck the hidden skin into the opening in both the rest and toe poses.
    for ankle in (8, 12):
        x, y, z = base.p.T
        ax, _ay, az = world[ankle, :3, 3]
        hit = (x * ax > 0) & (y < 0.315)
        tip = ramp(y, 0.161, 0.12) * hit
        radial = np.hypot((x - ax) / 0.028, (z - az) / 0.032)
        contract = tip * np.maximum(0, 1 - 1 / np.maximum(0.1, radial))
        if not profile.shorts:
            contract = np.maximum(contract, hit * ramp(y, 0.181, 0.245) * 0.42)
        x -= (x - ax) * contract
        z -= (z - az) * contract
    trim = Panels()
    shapes["trousers"] = lower(Surface, profile, world, trim)
    shapes["trim"] = trim.mesh(Surface)
    shapes["shoes"] = footwear(Surface, profile, world)
    shapes["polo"] = polo(Surface, profile, world)
    waist(shapes, profile)
    # Place all morphs first, including the relaxed hair shape.
    shapes = {
        "skin": base,
        "lashes": shapes.pop("lashes"),
        "hair": shapes.pop("hair"),
        **shapes,
    }
    top = base.p[:, 1].max()
    mid = shapes["eye"].p[:, 1].mean()
    scalp = base.p[(base.p[:, 1] > mid + 0.026)]
    lo, hi = scalp.min(0), scalp.max(0)
    cap = [
        (hi[0] - lo[0]) * 0.5 + 0.009,
        (hi[2] - lo[2]) * 0.5 + 0.012,
        top - mid - 0.028,
        (hi[2] + lo[2]) * 0.5,
        mid + 0.032,
    ]
    projections = None if options.neutral else fit_head(profile, shapes, cap)
    # Relax sideburns below the band. Sample the same panel profile as
    # the moving cap. Leave room for its lining over the temples and nape.
    from groom import groom

    hair = shapes["hair"]
    # Measure the base meshes before styling. Keeping the extra locks
    # out of the calibration view avoids measuring the groom as a brow.
    hair.details = (
        len(hair.p) if options.neutral else groom(hair, cap, PLAYERS.index(profile) + 1)
    )
    rx, rz, ry, cz, cy = cap
    x, y, z = hair.p.T
    # Under a cap the crown is compressed. Without it, preserve the
    # haircut and its own normals instead of projecting it into the scalp.
    away = unit(hair.p - [0, mid + 0.016, cz])
    curl = ramp(y, mid - 0.035, mid + 0.056) * ramp(y, top + 0.044, top + 0.007)
    hair.p += away * curl[:, None] * 0.0029
    free = hair.p.copy()
    depth = (z - cz) / rz - 0.015
    h = (y - cy) / ry
    r = np.hypot(x / rx, depth)
    front = depth / np.maximum(0.02, r)
    edge = -0.158 + 0.114 * front - 0.031 * (1 - front * front)
    pressure = ramp(h - edge, -0.143, 0.003)
    height = np.clip(h, edge, 0.962)
    # Invert the crown height to recover the latitude of each strand.
    angle = np.arcsin(np.clip((height - edge) / (1.01 - edge), 0, 0.99))
    for _ in range(4):
        v = angle / (np.pi * 0.5)
        angle = np.arcsin(np.clip((height - edge * (1 - v) ** 1.62) / 1.01, 0, 0.99))
    offset = 0.023 * np.sin(angle)
    bound = 0.871 * np.cos(angle) ** (0.86 - 0.282 * front)
    ratio = 1 + pressure * np.minimum(
        0, bound / np.maximum(0.024, np.hypot(x / rx, depth - offset)) - 1
    )
    x *= ratio
    z += (depth - offset) * (ratio - 1) * rz
    y[:] = np.minimum(y, cy + 0.959 * ry)
    if profile.sex == "female" and not options.neutral:
        from groom import tie_back

        old = len(hair.p)
        tie_back(hair, cap, PLAYERS.index(profile) + 1)
        free = np.concatenate((free, hair.p[old:]))
    hair.expressions = np.zeros((len(free), 3, 3))
    hair.expressions[:, 0] = free - hair.p
    hair.expressions[:, 1] = 0.03 * normals(free, hair.faces)
    pack(
        root,
        profile,
        skel,
        shapes,
        options.rays,
        [round(x * 1000) for x in cap],
        closing,
        projections,
    )
    if not options.geometry_only:
        atlas(root, profile.name, textures, projections is not None)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "players",
        nargs="*",
        type=int,
        choices=range(1, len(PLAYERS) + 1),
        help="Player indices 1 to 6, default all",
    )
    parser.add_argument("--out", type=Path, help="Override the output directory")
    parser.add_argument(
        "--neutral",
        action="store_true",
        help="Bake the unprojected meshes for face landmarks into .cache/portraits/neutral",
    )
    parser.add_argument("--geometry-only", action="store_true")
    parser.add_argument(
        "--rays", default=64, type=int, help="Occlusion samples per vertex"
    )
    args = parser.parse_args()
    if args.out is None:
        args.out = ROOT / ".cache/portraits/neutral" if args.neutral else PUBLIC
    if args.rays < 0:
        parser.error("Enter a nonnegative occlusion sample count")
    args.out.mkdir(parents=True, exist_ok=True)
    for index in args.players or range(1, len(PLAYERS) + 1):
        bake(PLAYERS[index - 1], args)
