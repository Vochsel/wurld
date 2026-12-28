# /// script
# requires-python = ">=3.11"
# dependencies = ["rasterio", "numpy", "scipy"]
# ///
"""Bakes the real-world inputs of a world: `uv run tools/bake-geo.py teven`.

Reads worlds/<id>/site.json, writes public/worlds/<id>/geo.json and geo.bin.
Only measurements come out of here (heights, outlines, tree tops). Everything
you see is generated from them in the browser. Sources and quirks are listed in
.agents/skills/wurld-worlds/references/sources.md.
"""

import argparse
import json
import math
import os
import time
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import rasterio
from rasterio.io import MemoryFile
from rasterio.transform import from_origin
from rasterio.warp import Resampling, reproject, transform_bounds
from rasterio.windows import from_bounds
from scipy import ndimage as ndi

os.environ.update(
    AWS_NO_SIGN_REQUEST="YES",
    GDAL_NUM_THREADS="ALL_CPUS",
    GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR",
    GDAL_HTTP_MERGE_CONSECUTIVE_RANGES="YES",
    VSI_CACHE="TRUE",
)
ROOT = Path(__file__).resolve().parent.parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("world", help="folder name under worlds/")
parser.add_argument(
    "--output",
    type=Path,
    help="write to a review directory instead of public/worlds/<id>/",
)
parser.add_argument("--cache", type=Path, help="per-world cache, default .cache/<id>")
parser.add_argument(
    "--offline",
    action="store_true",
    help="only use already cached source rasters and outlines",
)
parser.add_argument(
    "--terrain-only",
    action="store_true",
    help="use global Terrarium elevation without the Australian LiDAR service",
)
parser.add_argument(
    "--dem",
    type=Path,
    help="use an authorised local elevation GeoTIFF in metres with a CRS and a valid nodata mask",
)
args = parser.parse_args()
if not args.world or Path(args.world).name != args.world or args.world in (".", ".."):
    parser.error("supply a world folder name")
site = json.loads((ROOT / "worlds" / args.world / "site.json").read_text())
if site.get("id") != args.world or not {"near", "far", "lat", "lng"} <= site.keys():
    parser.error("this world needs a measured site with lat, lng, near and far")
if args.terrain_only and args.dem:
    parser.error("choose either --dem or --terrain-only")
LAT, LNG, NEAR, FAR = site["lat"], site["lng"], site["near"], site["far"]
if not (
    isinstance(NEAR, int)
    and 1600 <= NEAR <= 6550
    and NEAR <= FAR
    and -84 <= LAT <= 84
    and -180 <= LNG <= 180
):
    parser.error("check site extent and centre, near must be 1600–6550 metres")
CACHE = args.cache or ROOT / ".cache" / site["id"]
CACHE.mkdir(parents=True, exist_ok=True)
OUT = args.output or ROOT / "public" / "worlds" / site["id"]
OUT.mkdir(parents=True, exist_ok=True)
# metres per degree on the ellipsoid, at this latitude. x is east, z is south.
f = math.radians(LAT)
MY = 111132.954 - 559.822 * math.cos(2 * f) + 1.175 * math.cos(4 * f)
MX = 111412.84 * math.cos(f) - 93.5 * math.cos(3 * f)
local = f"+proj=aeqd +lat_0={LAT} +lon_0={LNG} +datum=WGS84 +units=m"


def cached(name, get):
    p = CACHE / name
    if not p.exists():
        if args.offline:
            raise FileNotFoundError(f"Not cached: {p}")
        p.write_bytes(get())
    return p.read_bytes()


def fetch(url, data=None, tries=3):
    for i in range(tries):
        try:
            q = urllib.request.Request(
                url, data=data, headers={"User-Agent": "wurld-bake/0.1"}
            )
            return urllib.request.urlopen(q, timeout=180).read()
        except Exception:
            if i == tries - 1:
                raise
            time.sleep(4 * (i + 1))


def grid(src, span, n, how=Resampling.bilinear, dtype="float32", fill=np.nan):
    """Resample an open raster to an n x n grid of cell centres spanning `span` metres. Row 0 is north."""
    out = np.full((n, n), fill, dtype)
    s = span / n
    b = transform_bounds(
        local, src.crs, -span / 2 - 50, -span / 2 - 50, span / 2 + 50, span / 2 + 50
    )
    w = from_bounds(*b, src.transform).round_offsets().round_lengths()
    # Read no finer than needed: big windows then come from the file's overviews, in seconds rather than minutes.
    metres = (span + 100) / w.width
    k = max(1, int(s / metres / 2))
    shape = (max(1, int(w.height / k)), max(1, int(w.width / k)))
    a = src.read(
        1,
        window=w,
        boundless=k == 1,
        out_shape=shape,
        resampling=how,
        **({"fill_value": src.nodata or 0} if k == 1 else {}),
    )
    t = src.window_transform(w) * rasterio.Affine.scale(
        w.width / shape[1], w.height / shape[0]
    )
    reproject(
        a,
        out,
        src_transform=t,
        src_crs=src.crs,
        src_nodata=src.nodata,
        dst_transform=from_origin(-span / 2, span / 2, s, s),
        dst_crs=local,
        dst_nodata=fill,
        resampling=how,
    )
    return out


def lidar(span, n, name):
    d, e = span / 2 / MX + 0.001, span / 2 / MY + 0.001
    size = min(2000, int(span / 5))
    # This service rejects EPSG:4326 requests. Ask in its native GDA94.
    q = {
        "service": "WCS",
        "request": "GetCoverage",
        "version": "1.0.0",
        "coverage": "1",
        "CRS": "EPSG:4283",
        "RESPONSE_CRS": "EPSG:4283",
        "BBOX": f"{LNG - d},{LAT - e},{LNG + d},{LAT + e}",
        "WIDTH": size,
        "HEIGHT": size,
        "FORMAT": "GeoTIFF",
    }
    raw = cached(
        name,
        lambda: fetch(
            "https://services.ga.gov.au/gis/services/DEM_LiDAR_5m_2025/MapServer/WCSServer?"
            + urllib.parse.urlencode(q)
        ),
    )
    with MemoryFile(raw) as m, m.open() as src:
        a = src.read(1).astype("float32")
        a[(a < -50) | (a > 3000)] = np.nan
        with MemoryFile() as mm:
            with mm.open(
                driver="GTiff",
                width=a.shape[1],
                height=a.shape[0],
                count=1,
                dtype="float32",
                crs="EPSG:4326",
                transform=src.transform,
                nodata=np.nan,
            ) as t:
                t.write(a, 1)
            with mm.open() as t:
                return grid(t, span, n)


def srtm(span, n):
    """30 m satellite heights, for wherever there is no LiDAR."""
    z = 13
    k = 2**z
    tx = lambda lng: (lng + 180) / 360 * k
    ty = lambda lat: (1 - math.asinh(math.tan(math.radians(lat))) / math.pi) / 2 * k
    d, e = span / 2 / MX + 0.004, span / 2 / MY + 0.004
    x0, x1, y0, y1 = (
        int(tx(LNG - d)),
        int(tx(LNG + d)),
        int(ty(LAT + e)),
        int(ty(LAT - e)),
    )
    big = np.zeros(((y1 - y0 + 1) * 256, (x1 - x0 + 1) * 256), "float32")
    for x in range(x0, x1 + 1):
        for y in range(y0, y1 + 1):
            raw = cached(
                f"terrarium-{z}-{x}-{y}.png",
                lambda x=x, y=y: fetch(
                    f"https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png"
                ),
            )
            with MemoryFile(raw) as m, m.open() as t:
                r, g, b = t.read()[:3].astype("float32")
            big[
                (y - y0) * 256 : (y - y0 + 1) * 256, (x - x0) * 256 : (x - x0 + 1) * 256
            ] = r * 256 + g + b / 256 - 32768
    c = 2 * math.pi * 6378137 / k
    with MemoryFile() as mm:
        with mm.open(
            driver="GTiff",
            width=big.shape[1],
            height=big.shape[0],
            count=1,
            dtype="float32",
            crs="EPSG:3857",
            transform=from_origin(
                x0 * c - math.pi * 6378137, math.pi * 6378137 - y0 * c, c / 256, c / 256
            ),
        ) as t:
            t.write(big, 1)
        with mm.open() as t:
            return grid(t, span, n)


def merge(a, b):
    """LiDAR where there is any, eased into the satellite heights at its edge."""
    ok = np.isfinite(a)
    if ok.all():
        return a
    gap = np.where(ok, a - b, 0)
    if ok.any():
        i = ndi.distance_transform_edt(~ok, return_distances=False, return_indices=True)
        d = ndi.distance_transform_edt(~ok)
        b = b + gap[tuple(i)] * np.exp(-d / 12)
    return np.where(ok, a, b)


r = NEAR / 2 + 700
d, e = r / MX, r / MY
box = f"{LAT - e},{LNG - d},{LAT + e},{LNG + d}"
keys = [
    "building",
    "highway",
    "waterway",
    "natural",
    "landuse",
    "golf",
    "barrier",
    "power",
    "leisure",
]
q = (
    "[out:json][timeout:120];("
    + "".join(f'nwr["{k}"]({box});' for k in keys)
    + ");out body geom;"
)
pool = ThreadPoolExecutor(6)
osm = pool.submit(
    cached,
    "osm.json",
    lambda: fetch(
        "https://overpass-api.de/api/interpreter",
        urllib.parse.urlencode({"data": q}).encode(),
    ),
)
print("ground")


def elevations(span, n, label):
    if args.terrain_only:
        return srtm(span, n)
    if args.dem:
        with rasterio.open(args.dem) as src:
            if not src.crs:
                raise ValueError("Missing CRS on local elevation grid")
            primary = grid(src, span, n)
    else:
        primary = lidar(span, n, f"lidar-{label}.tif")
    if np.isfinite(primary).all():
        return primary
    return merge(primary, srtm(span, n))


hn = elevations(NEAR, 400, "near")
hf = elevations(FAR, 512, "far")
if not np.isfinite(hn).all() or not np.isfinite(hf).all():
    raise ValueError("Elevation coverage has gaps")
print(f"  near {hn.min():.1f}..{hn.max():.1f} m, far {hf.min():.1f}..{hf.max():.1f} m")

print("canopy and land cover")


def quad(z):
    n = 2**z
    x = int((LNG + 180) / 360 * n)
    y = int((1 - math.asinh(math.tan(math.radians(LAT))) / math.pi) / 2 * n)
    return "".join(str((x >> i & 1) + 2 * (y >> i & 1)) for i in range(z - 1, -1, -1))


def remote(url, name, span, n, how, dtype):
    p = CACHE / name
    if not p.exists():
        if args.offline:
            raise FileNotFoundError(f"Not cached: {p}")
        with rasterio.open(url) as src:
            np.save(p, grid(src, span, n, how, dtype, 0))
    return np.load(p)


CHM = f"https://dataforgood-fb-data.s3.amazonaws.com/forests/v1/alsgedi_global_v6_float/chm/{quad(9)}.tif"
la, lo = math.floor(LAT / 3) * 3, math.floor(LNG / 3) * 3
WC = f"https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/ESA_WorldCover_10m_2021_v200_{'S' if la < 0 else 'N'}{abs(la):02d}{'W' if lo < 0 else 'E'}{abs(lo):03d}_Map.tif"
chm, chf, cover = [
    j.result()
    for j in (
        pool.submit(
            remote, CHM, "chm-near.npy", NEAR, NEAR, Resampling.bilinear, "float32"
        ),
        pool.submit(
            remote, CHM, "chm-far.npy", FAR, 960, Resampling.average, "float32"
        ),
        pool.submit(remote, WC, "cover-far.npy", FAR, 960, Resampling.nearest, "uint8"),
    )
]

# Tree tops: high points of the smoothed canopy, no closer than their crowns allow.
soft = ndi.gaussian_filter(chm, 1.3)
order = [
    (soft[y, x], x, y)
    for y, x in zip(*np.where((soft == ndi.maximum_filter(soft, 5)) & (soft > 2.2)))
]
order.sort(reverse=True)
taken = np.zeros_like(chm, bool)
trees = []
Y, X = np.ogrid[-9:10, -9:10]
R2 = X * X + Y * Y
for h, x, y in order:
    if taken[y, x]:
        continue
    r = min(8.5, max(1.3, 1.0 + h * 0.23))
    trees.append((x + 0.5 - NEAR / 2, y + 0.5 - NEAR / 2, float(chm[y, x]), r))
    y0, y1, x0, x1 = max(0, y - 9), min(NEAR, y + 10), max(0, x - 9), min(NEAR, x + 10)
    taken[y0:y1, x0:x1] |= (
        R2[y0 - y + 9 : y1 - y + 9, x0 - x + 9 : x1 - x + 9] <= (r * 0.82) ** 2
    )
tops = len(trees)
# A closed canopy is smooth from above and hides most of its own tops. Fill what's left of it at the spacing its height implies.
rng = np.random.default_rng(7)
g = np.stack(
    np.meshgrid(np.arange(9, NEAR - 10, 2.4), np.arange(9, NEAR - 10, 2.4)), -1
).reshape(-1, 2) + rng.uniform(-1.1, 1.1, (int(np.ceil((NEAR - 19) / 2.4)) ** 2, 2))
rng.shuffle(g)
for x, y in np.clip(g, 9, NEAR - 10).astype(int):
    h = soft[y, x]
    if h < 3 or taken[y, x]:
        continue
    r = min(8.5, max(1.5, 1.2 + h * 0.3))
    trees.append(
        (x + 0.5 - NEAR / 2, y + 0.5 - NEAR / 2, float(h * rng.uniform(0.86, 1.1)), r)
    )
    taken[y - 9 : y + 10, x - 9 : x + 10] |= R2 <= (r * 0.95) ** 2
trees = np.array(trees, "float32").reshape(-1, 4)
print(
    f"  {tops} tree tops seen, {len(trees)} with the canopy filled, tallest {trees[:, 2].max(initial=0):.0f} m"
)

print("outlines")
osm = json.loads(osm.result())
if osm.get("remark"):
    raise ValueError(
        f"Overpass result incomplete: {osm['remark']}. Inspect {CACHE / 'osm.json'}"
    )
P = lambda g: [
    [round((p["lon"] - LNG) * MX, 2), round((LAT - p["lat"]) * MY, 2)] for p in g
]
feats = []
keep = set(keys) | {
    "name",
    "ref",
    "par",
    "surface",
    "lanes",
    "width",
    "height",
    "building:levels",
    "bridge",
    "species",
    "genus",
    "leaf_type",
    "handicap",
}
for el in osm["elements"]:
    t = {k: v for k, v in el.get("tags", {}).items() if k in keep}
    if not t:
        continue
    if el["type"] == "node":
        feats.append({"id": el["id"], "t": t, "p": P([el])[0]})
    elif el["type"] == "way":
        feats.append({"id": el["id"], "t": t, "l": P(el["geometry"])})
    else:
        rings = [
            P(m["geometry"])
            for m in el["members"]
            if m["type"] == "way" and m["role"] == "outer"
        ]
        if rings:
            feats.append({"id": el["id"], "t": t, "rings": rings})
print(f"  {len(feats)} features")

parts, at = {}, 0
with open(OUT / "geo.bin", "wb") as o:

    def put(name, a, **more):
        global at
        b = a.tobytes()
        pad = -len(b) % 4
        o.write(b + b"\0" * pad)
        parts[name] = dict(at=at, type=a.dtype.name, shape=list(a.shape), **more)
        at += len(b) + pad

    put(
        "near",
        np.round(hn * 100).astype("int16")
        if np.abs(hn).max() < 320
        else hn.astype("float32"),
        span=NEAR,
        scale=0.01 if np.abs(hn).max() < 320 else 1,
    )
    put(
        "far",
        np.round(hf * 20).astype("int16")
        if np.abs(hf).max() < 1600
        else hf.astype("float32"),
        span=FAR,
        scale=0.05 if np.abs(hf).max() < 1600 else 1,
    )
    put(
        "canopy",
        np.clip(np.round(chf * 5), 0, 255).astype("uint8"),
        span=FAR,
        scale=0.2,
    )
    put("cover", cover, span=FAR)
    put("trees", np.round(trees * 10).astype("int16"), scale=0.1)
with (OUT / "geo.json").open("w") as meta:
    json.dump(
        {
            "id": site["id"],
            "name": site["name"],
            "lat": LAT,
            "lng": LNG,
            "parts": parts,
            "features": feats,
        },
        meta,
        separators=(",", ":"),
    )
print(f"wrote {at / 1e6:.2f} MB + {os.path.getsize(OUT / 'geo.json') / 1e3:.0f} kB")
