"""A new character from a repainted picture of one we already have: same body and movement, new face, hair and clothes.
uv run --with pillow --with numpy python -I repaint.py <picture> <model it was painted over> <new name>
Then add the new name to BODY in src/kit/life/people.js. The numbers below line up Male_Adult_08_Linen; another picture needs its own."""
import sys
from pathlib import Path
import numpy as np
from PIL import Image, ImageFilter
OUT = Path(__file__).resolve().parent.parent / "public/people"; W, H = 1536, 1024
# how each part of the picture sits over the model's own: scale and shift, across and down
FIT = {"body": (.9915, .9755, 3.94, 10.1), "face": (.9995, .9839, -2.8, 5.5), "eye": (.995, .992, 1.6, 1.5), "hair": (.9955, .9881, 2.7, .75)}
# where each feature is on the model, and where the picture has it: eyes, nose, lips, chin, then points that stay put
FACE = [(1231, 147, 1227, 146), (1258, 147, 1258, 146), (1303, 147, 1301, 146), (1332, 147, 1331, 146), (1242, 126, 1240, 128), (1318, 126, 1319, 128), (1272, 181, 1269, 185), (1287, 181, 1288, 185), (1280, 172, 1279, 176), (1254, 207, 1249, 219), (1306, 207, 1311, 219), (1280, 207, 1279, 217), (1280, 216, 1279, 230), (1280, 201, 1279, 208), (1280, 250, 1279, 262)] + [(x, y, x, y) for x, y in [(1180, 145), (1380, 145), (1180, 235), (1380, 235), (1280, 80), (1200, 310), (1360, 310), (1280, 335), (1100, 60), (1460, 60), (1060, 200), (1500, 200), (1280, 20)]]

def bend(P):
    """The smoothest map that takes every point where it should go."""
    P = np.array(P, float); d, s = P[:, :2], P[:, 2:]; U = lambda r2: r2 * np.log(r2 + 1e-9); n = len(d); K = U(((d[:, None] - d[None]) ** 2).sum(-1)); A = np.c_[np.ones(n), d]
    w = np.linalg.solve(np.block([[K, A], [A.T, np.zeros((3, 3))]]), np.r_[s - d, np.zeros((3, 2))]); y, x = np.mgrid[0:H, 0:W].astype(float); out = np.stack([x, y], -1)
    for i in range(n): out += U((x - d[i, 0]) ** 2 + (y - d[i, 1]) ** 2)[..., None] * w[i]
    return out + w[n] + x[..., None] * w[n + 1] + y[..., None] * w[n + 2]

def look(a, x, y):
    x = np.clip(x, 0, a.shape[1] - 1.001); y = np.clip(y, 0, a.shape[0] - 1.001); i, j = x.astype(int), y.astype(int); u, v = (x - i)[..., None], (y - j)[..., None]
    return (a[j, i] * (1 - u) + a[j, i + 1] * u) * (1 - v) + (a[j + 1, i] * (1 - u) + a[j + 1, i + 1] * u) * v

def box(a, r):
    """Each spot averaged with r either side of it, downwards."""
    c = np.cumsum(np.pad(a, ((r + 1, r), (0, 0), (0, 0)), mode="edge"), 0); return (c[2 * r + 1:] - c[:-2 * r - 1]) / (2 * r + 1)

if __name__ == "__main__":
    im = Image.open(sys.argv[1]).convert("RGB"); src = np.asarray(im, float); base = np.asarray(Image.open(OUT / f"{sys.argv[2]}.webp").convert("RGBA"), float)
    y, x = np.mgrid[0:H, 0:W].astype(float); part = np.where(x < 1024, "body", np.where(y >= 512, "hair", np.where((y > 410) | ((y > 300) & (x < 1105)), "eye", "face"))); fx, fy = np.moveaxis(bend(FACE), -1, 0); A = np.zeros((H, W, 3))
    for k, (sx, sy, tx, ty) in FIT.items():
        m = part == k; u, v = (fx, fy) if k == "face" else (x, y); A[m] = look(src, (u[m] * sx) * im.width / W + tx, (v[m] * sy) * im.height / H + ty)
    # colour carried out past every edge, so nothing black shows along a seam
    ink = (np.asarray(Image.fromarray(((A.max(-1) > 26) * 255).astype("uint8")).filter(ImageFilter.MedianFilter(5)).filter(ImageFilter.MinFilter(5)), float) / 255)[..., None]; full = A * ink; got = ink.copy()
    for r in (1.5, 3, 6, 12):
        blur = lambda a: box(box(a, int(r + .5)).swapaxes(0, 1), int(r + .5)).swapaxes(0, 1)
        w = blur(got); near = blur(full * got) / np.maximum(w, 1e-4); new = (got < .5) & (w > .004); full = np.where(new, near, full); got = np.where(new, 1, got)
    # dark spots inside the picture stay: only what the model leaves empty, or the edge, is filled
    A = np.where(ink > .5, A, full)
    a = base[..., 3].copy(); r, g, b = np.moveaxis(A, -1, 0); chest = (x > 470) & (x < 555) & (y > 465) & (y < 575) & (r > b * 1.35); a[chest] = 128
    # the patch that shows inside an open collar was a T-shirt on the model: the chest from the picture, evened out to match the neck
    q = A[486:526, 494:528]; neck = np.median(A[330:385, 1230:1330].reshape(-1, 3), 0); q = np.clip(q * (neck / q.mean((0, 1))) ** .8, 0, 255).astype("uint8"); q = np.asarray(Image.fromarray(q).resize((170, 134), Image.BICUBIC), float); spot = np.zeros((H, W), bool); spot[912:1024, 428:598] = True; spot &= np.abs(x - 512) < 86 - (y - 912) * .45
    A[spot] = np.pad(q, ((890, 0), (428, W - 598), (0, 0)))[spot]; a[spot] = 128
    Image.fromarray(np.clip(np.dstack([A, a]) + .5, 0, 255).astype("uint8"), "RGBA").save(OUT / f"{sys.argv[3]}.webp", quality=86, method=5, exact=True, alpha_quality=80); print((OUT / f"{sys.argv[3]}.webp").stat().st_size // 1024, "KB")
