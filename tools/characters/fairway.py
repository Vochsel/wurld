# /// script
# requires-python = ">=3.13"
# dependencies = ["meshoptimizer==0.2.30a0", "numpy==2.6.0", "pillow==13.0.0"]
# ///
"""Bake the four featured Teven golfers from the checked-in Fairway models.

Run from the repository root with Node 24, web dependencies and
    uv run --python 3.13 tools/characters/fairway.py
All inputs are local. No source models, motion files or surveys are changed.
"""

import argparse
import ctypes
import json
import struct
import subprocess
from pathlib import Path

import meshoptimizer
import numpy as np
from PIL import Image

PEOPLE = Path("legacy/public/people")
# Match the casts at the first tee and ninth green. The three-channel dyes
# and lighting-independent complexion corrections come from wardrobe.js.
PLAYERS = {
    1: (1, 0, [0.73, 0.60, 0.58, 0.94]),
    3: (9, 0, [2.53, 2.90, 3.15, 0.63]),
    4: (9, 1, [0.83, 0.738, 0.76, 0.954]),
    5: (9, 2, [1.67, 2.024, 2.271, 0.668]),
}
LICENCE = "CC0-1.0 (MPFB and MakeHuman), MIT (Rocketbox rig), WURLD (original clothing and fictional portraits)"


def outfits():
    # Use the actual wardrobe and six-panel cap. Resolve Three.js from web
    # even on a clean checkout without dependencies inside legacy.
    js = """
import { registerHooks } from 'node:module'
import { Scene, Color } from 'three'
registerHooks({ resolve(name, ctx, next) {
  return next(name, name.startsWith('three') ? { ...ctx, parentURL: import.meta.url } : ctx)
}})
const { golfCaps } = await import('../legacy/src/engine/caps.js')
const { coordinate } = await import('../legacy/src/engine/players/outfits.js')
const scene = new Scene()
golfCaps(scene, 1)
const g = scene.getObjectByName('Golf caps').geometry
const kit = {}
for (const [n, [hole, i]] of Object.entries(JSON.parse(process.argv[1]))) {
  const p = {id: 'Fairway_0' + n, staff: new Color()}
  coordinate(p, {hole}, i)
  kit[n] = [p.staff.toArray(), new Color(p.cap).toArray(), p.legs]
}
console.log(JSON.stringify([kit, g.toJSON().data]))
"""
    return json.loads(subprocess.check_output(
        ["node", "--input-type=module", "-e", js, json.dumps(PLAYERS)], cwd="web"
    ))


def unpack(name):
    data = (PEOPLE / (name + ".bin")).read_bytes()
    start = 4 + struct.unpack_from("<I", data)[0]
    header = json.loads(data[4:start])
    types = {"Uint8Array": "u1", "Uint16Array": "<u2", "Int8Array": "i1", "Int16Array": "<i2"}
    return header, {
        p["k"]: np.frombuffer(data, types[p["t"]], p["n"], start + p["at"])
        for p in header["parts"] if p["t"] in types
    }


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def linear(rgb):
    c = rgb.astype(float) / 255
    return np.where(c < 0.04045, c / 12.92, np.power((c + 0.055) / 1.055, 2.4))


def tint(n, model, cap, kit, p, uv, atlas):
    # The first page is the original UV map. The final half-page stores
    # the two portrait projections. Clothing has its own sewing charts.
    def sample(coords, portrait=False):
        x, y = np.minimum((coords * [2048, 1024 if portrait else 2048]).astype(int),
                          [2047, 1023 if portrait else 2047]).T
        return atlas[y + (2048 if portrait else 0), x]

    rgb = linear(sample(uv)[:, :3])
    kind = model["kind"]
    skin = kind == 1
    tone = PLAYERS[n][2]
    rgb[skin] *= tone[:3]
    x, y, z = p.T
    arm = smooth(.169, .273, abs(x))
    limb = np.maximum(arm, 1 - smooth(.793, .925, y))
    if n == 3:
        rgb[skin] *= (1 - limb[skin, None] * [.376, .436, .438])
        rgb[skin] *= (1 - .393 * smooth(.49, .62, abs(x[skin, None])))
    else:
        rgb[skin] *= 1 - (.147 * limb if n == 5 else .084 * arm)[skin, None]
    ids = model["facial"]
    front, side = np.split(model["camera"].reshape(-1, 4) / 65535, 2, axis=1)
    front = linear(sample(front, True)[:, :3])
    side = linear(sample(side, True)[:, :3])
    rx, rz, _, centre, base = cap
    a, b, c = ((p[ids] - [0, (base - 32) * .001, (centre + rz * .713) * .001]) * (92 / rx)).T
    weight = smooth(.044, .081, abs(a) - .43 * c)
    weight *= 1 - (1 - smooth(.042, .061, abs(a))) * smooth(-.039, .008, c)
    face = (front + (side - front) * weight[:, None]) * [.81, .85, .864] * tone[3]
    blend = smooth(-.099, -.061, c) * smooth(-.137, -.104, b) * (1 - smooth(.057, .077, b))
    rgb[ids] += (face - rgb[ids]) * (blend * skin[ids])[:, None]
    hand = model["hand"]
    edge = model["tangent"].reshape(-1, 4)[:, 3]
    glove = hand[(edge > 24) & (x[hand] > 0)]
    rgb[glove] = [.70, .704, .665]
    if n in (1, 3):
        cuff = hand[(edge >= 19) & (edge <= 24) & (x[hand] > 0)]
        rgb[cuff] = [.19, .215, .219]
    rgb[kind == 5] *= .36
    rgb[kind == 9] = [.043, .023, .014]

    # Keep the broader woven bands, button placket, welt, belt and sole
    # colours. Thread-scale marks would alias in vertex paint.
    shirt, _, legs = kit
    shirt = np.array(shirt)
    ink = np.array([.011, .024, .042] if shirt.mean() > .20 else [.773, .748, .676])
    zone = np.floor(uv[:, 0] * 16)
    v = uv[:, 1]
    polo = kind == 0
    rgb[polo] = shirt
    collar = polo & ((zone == 4) | (zone == 5))
    sleeve = polo & ((zone == 2) | (zone == 3)) & (v > .75)
    rgb[collar] *= .81
    rgb[sleeve] *= .90
    tip = (collar | sleeve) & (abs(v - .87) < .026)
    rgb[tip] += (ink - rgb[tip]) * (.07 if n == 3 else .43)
    rgb[polo & (zone == 7)] *= .79
    rgb[polo & (zone == 8)] = [.63, .61, .55]
    rgb[polo & (zone == 10)] *= .64
    cloth = np.array([.008, .017, .036])
    for lo, hi, dye in [(.774, .912, [.045, .059, .072]), (.934, 1.039, [.196, .164, .118]),
                        (1.048, 1.16, [.497, .455, .366])]:
        cloth += (dye - cloth) * smooth(lo, hi, legs)
    rgb[kind == 3] = cloth
    rgb[kind == 10] = cloth * .68
    rgb[kind == 6] = [.508, .494, .439] if n == 5 else [.012, .020, .036]
    rgb[kind == 7] = cloth * .91
    rgb[kind == 8] = [.346, .351, .334]
    shoe = kind == 4
    milk, navy = [.61, .615, .586], [.037, .063, .119]
    rgb[shoe] = navy if n in (3, 5) else milk
    rgb[shoe & ((zone == 1) | (zone == 9) | (zone == 11))] = milk
    rgb[shoe & ((zone == 0) | (zone == 10))] = [.016, .023, .039]

    # Cut out transparent cards before reduction. The fine flyaways are
    # subpixel, but retain the ponytail and tie, with their original skinning.
    tri = model["tri0"].reshape(-1, 3)
    part = kind[tri[:, 0]]
    keep = (part != 9) | (uv[tri[:, 0], 0] > .46)
    hair = part == 2
    mid = uv[tri[hair]].mean(axis=1)
    keep[hair] = (sample(mid)[:, 3] > 108) & (mid[:, 0] < .5)
    rgb[kind == 2] *= .67
    return rgb * (.27 + .73 * model["occlusion"][:, None] / 255), tri[keep]


def attach_cap(data, cap, hat, arrays, triangles):
    rx, rz, ry, centre, base = cap
    scale = np.array([rx, ry, rz]) * .001
    attrs = data["attributes"]
    pos = np.array(attrs["position"]["array"]).reshape(-1, 3) * scale
    pos += [0, base * .001, centre * .001]
    normal = np.array(attrs["normal"]["array"]).reshape(-1, 3) / scale
    normal /= np.maximum(np.linalg.norm(normal, axis=1, keepdims=True), 1e-8)
    panel = np.array(attrs["panel"]["array"]).reshape(-1, 3)
    u, v, zone = panel.T
    rgb = np.tile(hat, (len(pos), 1))
    ribs = abs((u * 6 + .5) % 1 - .5)
    rgb *= (.79 + .21 * smooth(0, .179, v))[:, None]
    rgb[(zone == 0) & (ribs < .044)] *= .82
    rgb[(zone == 2) | (zone == 5)] = [.019, .024, .026]
    rgb[zone == 9] = [.228, .222, .196]
    bone = np.tile([5, 0, 0, 0], (len(pos), 1))
    weight = np.tile([255, 0, 0, 0], (len(pos), 1))
    idx = np.array(data["index"]["array"]).reshape(-1, 3) + len(arrays[0])
    extra = [pos, normal, rgb, panel[:, :2], bone, weight]
    return [np.vstack(pair) for pair in zip(arrays, extra)], np.vstack((triangles, idx))


def reduce_mesh(arrays, triangles, count, seam=None):
    pos = np.ascontiguousarray(arrays[0], dtype="f")
    features = np.ascontiguousarray(np.hstack([arrays[1], np.sqrt(arrays[2])]), dtype="f")
    src = np.ascontiguousarray(triangles.ravel(), dtype=np.uint32)
    dst = np.empty_like(src)
    lods = []
    # The pinned Python binding omits the attribute overload’s signature.
    # Declare pointer and size widths explicitly, including on Apple Silicon.
    ptr, size_t = ctypes.c_void_p, ctypes.c_size_t
    fun = meshoptimizer.simplifier.lib.meshopt_simplifyWithAttributes
    fun.argtypes = [ptr, ptr, size_t, ptr, size_t, size_t, ptr, size_t, ptr, size_t,
                    ptr, size_t, ctypes.c_float, ctypes.c_uint, ptr]
    fun.restype = size_t
    # Keep dye boundaries and the silhouette, using nested subsets of
    # the original vertices. Every point retains its four joint weights.
    for target in (count, 6200, 1350):
        size = meshoptimizer.simplify_with_attributes(
            dst, src, pos, features, np.array([.001] * 3 + [.003] * 3, dtype="f"),
            vertex_lock=seam if not lods else None, target_index_count=3 * target, target_error=.15, options=meshoptimizer.SIMPLIFY_PRUNE,
        )
        src = dst[:size].copy()
        lods.append(src)
    keep = np.unique(lods[0])
    assert len(keep) < 65536
    return [a[keep] for a in arrays], [np.searchsorted(keep, t).astype("<u2") for t in lods]


def grip_and_twist(joints, rest, model, arrays):
    """Retain the site's closed hands and distributed forearm twist.

    Each hand adds two coaxial forearm frames and a pivot on the grip. The
    authored finger shape comes from figures/grip.py in shaft coordinates.
    The original skeleton and all finger joints stay in their usual slots.
    """
    pos, normal, _, _, bones, weights = arrays
    hand = model["hand"]
    grasp = model["grasp"].reshape(-1, 4) / 32767
    tangent = model["tangent"].reshape(-1, 4) / 127
    u = np.array([.082, .025, 0])
    axis = u / np.linalg.norm(u)
    into = np.array([-axis[1], axis[0], 0])
    rise = .436
    across = np.sqrt(1 - rise * rise)
    for side, forearm, sign in [("L", 16, 1), ("R", 26, -1)]:
        wrist = forearm + 1
        first = len(joints)
        # Fairway moves the clavicle by 25 mm relative to its bind pose.
        # Reconstruct the bind offset here and key the posed one in the clip.
        shoulder = forearm - 2
        collar = np.array(rest[shoulder]["inv"]).reshape(3, 4)
        neck = np.array(rest[joints[shoulder]["parent"]]["inv"]).reshape(3, 4)
        pivot = np.linalg.solve(collar[:, :3], -collar[:, 3])
        joints[shoulder]["t"] = (neck[:, :3] @ pivot + neck[:, 3]).tolist()

        for name, parent, offset in [("Twist1", forearm, [0, 0, 0]), ("Twist2", forearm, [0, 0, 0]),
                                      ("Grip", wrist, u.tolist())]:
            joints.append(dict(name=side + " " + name, parent=parent, t=offset, q=[0, 0, 0, 1]))

        # Mirror the two grip bases. Only the relative rotation is animated,
        # leaving a regular right-handed rest transform for each new joint.
        z = np.array([0, 0, sign])
        basis = np.column_stack([axis * across + z * rise, into, axis * rise - z * across])
        bind = np.array(rest[wrist]["inv"]).reshape(3, 4)
        mask = (pos[hand, 0] * sign > 0) & (grasp[:, 3] > 0)
        ids = hand[mask]
        blend = np.zeros(len(pos))
        blend[ids] = grasp[mask, 3]
        amount = blend[ids, None]
        closed = ((grasp[mask, :3] * .256) @ basis.T + u - bind[:, 3]) @ bind[:, :3]
        normals = (tangent[mask, :3] @ basis.T) @ bind[:, :3]
        pos[ids] += amount * (closed - pos[ids])
        normal[ids] += amount * (normals - normal[ids])
        normal[ids] /= np.maximum(np.linalg.norm(normal[ids], axis=1, keepdims=True), 1e-8)

        # As in kit/life/skin.js, roll from the elbow through two stations
        # along local X. Keep four influences and exactly 255 total weight.
        inv = np.array(rest[forearm]["inv"]).reshape(3, 4)
        roll = 2 * smooth(.065, .96, (pos @ inv[0, :3] + inv[0, 3]) / rest[wrist]["t"][0])
        for i in np.flatnonzero((blend > 0) | np.any(bones == forearm, axis=1)):
            influence = {first + 2: blend[i]}
            for b, w in zip(bones[i], weights[i], strict=True):
                if not w or blend[i] == 1:
                    continue
                share = (1 - blend[i]) * w / 255
                if b == forearm:
                    t = roll[i]
                    for j, joint in enumerate([forearm, first, first + 1]):
                        influence[joint] = influence.get(joint, 0) + share * max(0, 1 - abs(t - j))
                else:
                    # Blend to the wrist at the cuff. The full finger chains
                    # have already been curled around the handle above.
                    if wrist < b <= wrist + 6:
                        b = wrist
                    influence[b] = influence.get(b, 0) + share
            keep = sorted(influence, key=influence.get, reverse=True)[:4]
            values = np.array([influence[b] for b in keep])
            packed = np.rint(values * 255 / values.sum()).astype(int)
            packed[0] += 255 - packed.sum()
            bones[i], weights[i] = 0, 0
            bones[i, :len(keep)] = keep
            weights[i, :len(keep)] = packed


def write_actor(n, kit, cap, folder):
    name = f"Fairway_{n:02}"
    h, m = unpack(name)
    pose, _ = unpack("female" if h["rest"][0]["t"][1] > .91 else "male")
    joints = [
        dict(name=bone, parent=parent if parent >= 0 else None, t=rest["t"], q=rest["q"])
        for bone, parent, rest in zip(pose["bones"], pose["up"], h["rest"], strict=True)
    ]
    assert len(joints) == 34 and joints[5]["name"] == "Head"
    p = h["lo"] + m["pos"].reshape(-1, 3) / 65535 * np.subtract(h["hi"], h["lo"])
    uv = m["uv"].reshape(-1, 2) / 65535
    atlas = np.array(Image.open(PEOPLE / (name + ".webp")).convert("RGBA"))
    assert atlas.shape == (3072, 2048, 4)
    rgb, tri = tint(n, m, h["cap"], kit, p, uv, atlas)
    arrays = [p, m["nor"].reshape(-1, 3) / 127, rgb, uv, m["bone"].reshape(-1, 4), m["weight"].reshape(-1, 4)]
    arrays, tri = attach_cap(cap, h["cap"], kit[1], arrays, tri)
    seam = None
    if n in (1, 3):
        # Preserve the white glove cuff in close-ups.
        seam = np.zeros(len(arrays[0]), dtype="u1")
        edge = m["tangent"].reshape(-1, 4)[:, 3]
        seam[m["hand"][(edge >= 13) & (edge <= 33)]] = 1
        grip_and_twist(joints, h["rest"], m, arrays)
    arrays, lods = reduce_mesh(arrays, tri, 21600 if n in (1, 3) else 14100, seam)
    p, normal, rgb, uv, bone, weight = arrays
    assert np.isfinite(rgb).all() and np.all(weight.sum(axis=1) == 255) and bone.max() < len(joints)
    lo, hi = p.min(axis=0), p.max(axis=0)
    rgb = np.clip(rgb, 0, 1)
    srgb = np.where(rgb < .0031308, 12.92 * rgb, 1.055 * np.power(rgb, 1 / 2.4) - .055)
    channels = {
        "position": np.rint((p - lo) / (hi - lo) * 65535).astype("<u2"),
        "normal": np.rint(normal * 127).astype("i1"),
        "color": np.rint(srgb * 255).astype("u1"),
        "uv": np.rint(uv * 65535).astype("<u2"),
        "bone_index": bone.astype("u1"), "bone_weight": weight.astype("u1"),
        **{f"lod{i}": a for i, a in enumerate(lods)},
    }
    parts, data = [], bytearray()
    for k, a in channels.items():
        parts.append(dict(name=k, type={np.dtype("uint8"): "u8", np.dtype("int8"): "i8",
                                        np.dtype("<u2"): "u16"}[a.dtype], offset=len(data), count=a.size))
        data.extend(a.tobytes())
        data.extend(bytes(-len(data) % 4))
    meta = dict(id=f"fairway/{n:02}", name=name.replace("_", " "), licence=LICENCE,
                author="WURLD, MakeHuman community and Microsoft",
                source=f"legacy/public/people/{name}.bin and .webp, legacy/figures/players.py, "
                       "legacy/public/credits.html. Fitted by tools/characters/fairway.py.")
    header = dict(wurld=1, kind="character", meta=meta, joints=joints, min=lo.tolist(), max=hi.tolist(),
                  lods=len(lods), parts=parts)
    text = json.dumps(header, separators=(",", ":"), allow_nan=False).encode()
    f = folder / f"{n:02}.wchar"
    f.write_bytes(struct.pack("<I", len(text)) + text + data)
    print(f, len(p), "vertices,", [a.size // 3 for a in lods], "triangles")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=Path("library/characters/fairway"))
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    wardrobe, cap = outfits()
    for actor in PLAYERS:
        write_actor(actor, wardrobe[str(actor)], cap, args.out)
