"""One picture per person: body on the left, head top right, hair and lashes below it. Run make.mjs first.
uv run --with pillow --with numpy python -I pictures.py <folder with the unzipped people>
In the body, transparency says how much a spot is cloth (255) or skin (128), so outfits can change colour and skin doesn't."""
import json
import struct
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import numpy as np
from PIL import Image, ImageFilter
COVERED = {"Female_Adult_06", "Male_Adult_05"}  # clothes the colour of skin, with only hands showing
RAW = Path(sys.argv[1]) / "pictures"; OUT = Path(__file__).resolve().parent.parent / "public/people"

def lift(im):
    """Brighter, a little richer, and calmer in the fine grain: painted rather than photographed."""
    im = im.convert("RGB"); soft = im.filter(ImageFilter.MedianFilter(3)); a = np.asarray(im, float) / 255 * .4 + np.asarray(soft, float) / 255 * .6
    a = a ** .8; g = a @ [.3, .59, .11]; return np.clip(g[..., None] + (a - g[..., None]) * 1.14, 0, 1)

def wear(id, body, skin):
    """Marks every point of the clothes as top (0), trousers or skirt (3), or never recoloured: hands and shoes (4). A shirt's hem hangs from the hips but belongs with the shirt, so each piece goes with whichever it matches."""
    f = OUT / f"{id}.bin"; b = bytearray(f.read_bytes()); n = struct.unpack("<I", b[:4])[0]; h = json.loads(b[4:4 + n]); T = {"Uint16Array": "<u2", "Uint8Array": "u1", "Int8Array": "i1"}; a = {p["k"]: np.frombuffer(b, T[p["t"]], p["n"], 4 + n + p["at"]) for p in h["parts"]}
    kind = a["kind"].copy(); kind[kind > 2] = 0; bone = np.take_along_axis(a["bone"].reshape(-1, 4), a["weight"].reshape(-1, 4).argmax(1)[:, None], 1)[:, 0]; uv = a["uv"].reshape(-1, 2) / 65535 * [1536, 1024]; x, y = np.clip(uv.astype(int).T, 0, 1023); c, bare = body[y, x], skin[y, x] > .5
    ends = ((bone > 16) & (bone < 24)) | (bone > 26) | np.isin(bone, [8, 9, 12, 13]); on = kind == 0; torso = np.median(c[on & ~bare & np.isin(bone, [1, 2, 3])], 0) if (on & ~bare & np.isin(bone, [1, 2, 3])).any() else np.zeros(3); lower = np.isin(bone, [6, 7, 10, 11]) & on & ~bare; legs = np.median(c[np.isin(bone, [7, 11]) & on & ~bare], 0) if (np.isin(bone, [7, 11]) & on & ~bare).sum() > 20 else np.median(c[lower], 0) if lower.any() else torso
    root = np.arange(len(kind)); t = a["tri0"].reshape(-1, 3).astype(int)
    for _ in range(200):  # pieces: whatever is joined up in the picture
        m = root[t].min(1); new = root.copy(); np.minimum.at(new, t.ravel(), np.repeat(m, 3)); new = new[new]
        if (new == root).all(): break
        root = new
    out = kind.copy(); out[on & ends] = 4
    for q in np.unique(root[on]):
        i = on & ~ends & (root == q)
        if i.any() and bare[i].mean() > .6: out[i] = 4; continue
        low = i & ((bone == 0) | ((bone > 5) & (bone < 14)))
        if low.any(): mid = np.median(c[low & ~bare], 0) if (low & ~bare).any() else legs; out[low] = 0 if np.abs(mid - torso).sum() < np.abs(mid - legs).sum() * .9 else 3
    at = 4 + n + next(p["at"] for p in h["parts"] if p["k"] == "kind"); b[at:at + len(out)] = out.astype("u1").tobytes(); f.write_bytes(b); return round(float((out == 3).mean()), 2)

def one(f):
    id = f.name.split(".")[0]; body = lift(Image.open(f).resize((1024, 1024), Image.LANCZOS)); head = lift(Image.open(RAW / f"{id}.head.webp").resize((512, 512), Image.LANCZOS))
    # skin is whatever has the face's own hue
    face = head[150:360, 160:350].reshape(-1, 3); face = face[(face.sum(1) > .5)]; c = lambda a: np.stack([a[..., 0] / (a.sum(-1) + 1e-3), a[..., 2] / (a.sum(-1) + 1e-3)], -1); mid = np.median(c(face), 0); d = np.abs(c(body) - mid) / [.032, .03]; light = body.sum(-1); skin = np.clip(1.6 - np.hypot(d[..., 0], d[..., 1]), 0, 1) * (light > .6 * np.median(face.sum(1)))
    # settled patch by patch, so a fold in a brown jacket never counts as an arm
    soft = lambda a, r: np.asarray(Image.fromarray((a * 255).astype("uint8")).filter(ImageFilter.BoxBlur(r)), float) / 255
    used = (light > .06).astype(float); near = soft(skin * used, 14) / np.maximum(soft(used, 14), .05); wide = soft(skin * used, 40) / np.maximum(soft(used, 40), .05); skin = np.clip((np.maximum(np.minimum(near, wide + .3), wide * 1.1) - .5) * 5, 0, 1); skin = soft(skin, 2) * (id not in COVERED)
    # where the clothes are nothing like skin, every skin-coloured dot beside bare skin is kept as it is, right up to the cuffs
    off = np.hypot((c(body)[..., 0] - mid[0]) / .06, (c(body)[..., 1] - mid[1]) / .055); lit = light > .42 * np.median(face.sum(1)); cloth = used.astype(bool) & (skin < .5); like = float(((off < 1.15) & lit & cloth).sum() / max(1, cloth.sum()))
    if like < .3 and id not in COVERED: close = np.asarray(Image.fromarray(((skin > .5) * 255).astype("uint8")).resize((256, 256)).filter(ImageFilter.MaxFilter(13)).resize((1024, 1024)), float) > 127; dot = ((off < 1) & lit & close).astype(float); dot = np.asarray(Image.fromarray((dot * 255).astype("uint8")).filter(ImageFilter.MedianFilter(5)).filter(ImageFilter.MaxFilter(5)), float) / 255; skin = np.maximum(skin, soft(dot, 1))
    low = wear(id, body, skin); A = np.zeros((1024, 1536, 4)); A[..., 3] = 1; A[:, :1024, :3] = body; A[:, :1024, 3] = 1 - skin * .5; A[:512, 1024:, :3] = head; o = RAW / f"{id}.opacity.webp"
    if o.exists():
        im = Image.open(o).convert("RGBA").resize((512, 512), Image.LANCZOS); a = np.asarray(im, float) / 255; rgb = lift(im)
        # colour carried out past the edges of the hair, so nothing dark shows round it
        w = a[..., 3:] + 1e-4; s = Image.fromarray((np.clip(rgb * w, 0, 1) * 255).astype("uint8")).filter(ImageFilter.GaussianBlur(6)); t = Image.fromarray((np.clip(w[..., 0], 0, 1) * 255).astype("uint8")).filter(ImageFilter.GaussianBlur(6)); far = np.asarray(s, float) / np.maximum(np.asarray(t, float), 1)[..., None]; rgb = rgb * w + np.clip(far, 0, 1) * (1 - w); A[512:, 1024:] = np.concatenate([rgb, a[..., 3:]], -1)
    Image.fromarray((A * 255 + .5).astype("uint8"), "RGBA").save(OUT / f"{id}.webp", quality=84, method=5, exact=True, alpha_quality=80); return id, round(like, 2), (OUT / f"{id}.webp").stat().st_size // 1024, low

if __name__ == "__main__":
    with ProcessPoolExecutor(6) as p: print(*p.map(one, sorted(RAW.glob("*.body.webp"))), sep="\n")
