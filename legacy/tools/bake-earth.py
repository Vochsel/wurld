# /// script
# requires-python = ">=3.10"
# dependencies = ["numpy", "Pillow", "scipy", "rasterio"]
# ///
"""Bakes the globe's pictures: the whole planet, then four closer layers centred on each world.

    uv run tools/bake-earth.py [world ...] [--layers global,regional,area,local]

A world asks for them with an "earth" entry in its site.json: the NASA 500 m tile it sits in, and the
Sentinel-2 scenes to use nearest first (find clear ones at https://earth-search.aws.element84.com/v1).
Everything is reprojected once, here, to the tangent plane the shader uses. Sources and rights are in
.agents/skills/wurld-worlds/references/sources.md
"""

import argparse
import itertools
import json
import math
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import rasterio as rio
from affine import Affine
from PIL import Image, ImageDraw
from rasterio.transform import from_bounds
from rasterio.warp import Resampling, reproject, transform_bounds
from rasterio.windows import Window
from scipy import ndimage

ROOT = Path(__file__).resolve().parent.parent


def site(p):
    d = json.loads(p.read_text())
    return (
        {
            "id": d["id"],
            "name": d["name"],
            "lat": d["lat"],
            "lng": d["lng"],
            **d["earth"],
        }
        if "earth" in d
        else None
    )


SITES = [s for s in map(site, sorted(ROOT.glob("worlds/*/site.json"))) if s]
OUTPUT = ROOT / "public/earth"
NASA = "https://assets.science.nasa.gov/content/dam/science/esd/eo/images/"
MODIS = NASA + "bmng/bmng-topography-bathymetry/december/"
VIIRS = NASA + "imagerecords/144000/144897/"
COGS = "https://sentinel-cogs.s3.us-west-2.amazonaws.com/sentinel-s2-l2a-cogs/"
CLOUDS = "https://www.solarsystemscope.com/textures/download/8k_earth_clouds.jpg"
RADIUS = 6371000
# extent in metres, pixels, nominal resolution of the source data
REGION = (1228800, 2560)
SURROUND = (262144, 2048)
DISTRICT = (81920, 2048)
DETAIL = (24576, 2560)
Image.MAX_IMAGE_PIXELS = None  # NASA's 500 m tiles are 21,600 pixels square.


def fetch(url):
    dest = CACHE / url.split("/")[-1]
    if not dest.exists():
        if args.offline:
            raise FileNotFoundError(f"Not cached: {dest}")
        p = dest.with_suffix(".part")
        subprocess.run(
            ["curl", "-fsSL", "--retry", "3", "--max-time", "600", "-o", str(p), url],
            check=True,
        )
        p.replace(dest)
    return dest


def projection(site):
    return rio.CRS.from_proj4(
        f"+proj=ortho +lat_0={site['lat']} +lon_0={site['lng']} "
        f"+R={RADIUS} +units=m +no_defs"
    )


def raster(site, spec, src, band=None):
    """Request only intersecting COG windows at the closest matching overview."""
    span, n = spec
    half = span / 2
    bounds = (-half, -half, half, half)
    crs = projection(site)
    dst = from_bounds(*bounds, n, n)
    native = src.window(*transform_bounds(crs, src.crs, *bounds))
    left, top = math.floor(native.col_off) - 6, math.floor(native.row_off) - 6
    win = Window(left, top, math.ceil(native.width) + 14, math.ceil(native.height) + 14)
    if not rio.windows.intersect(win, Window(0, 0, src.width, src.height)):
        return None
    win = win.intersection(Window(0, 0, src.width, src.height))
    bands = [band] if band else list(range(1, src.count + 1))
    ratio = min(1, n / native.width)
    w, h = math.ceil(win.width * ratio), math.ceil(win.height * ratio)
    raw = src.read(bands, window=win, out_shape=(len(bands), h, w))
    dest = np.zeros((len(bands), n, n), dtype=raw.dtype)
    method = Resampling.nearest if band else Resampling.bilinear
    reproject(
        raw,
        dest,
        src_transform=src.window_transform(win)
        * Affine.scale(win.width / w, win.height / h),
        src_crs=src.crs,
        dst_transform=dst,
        dst_crs=crs,
        resampling=method,
    )
    return dest


def sentinel(job):
    site, key, spec, product = job
    target = CACHE / f"{site['id'][:8]}-{key}-{spec[0]}-{product}.npy"
    if not target.exists():
        if args.offline:
            raise FileNotFoundError(f"Not cached: {target}")
        _, tile, date, *_ = key.split("_")
        zone = f"{tile[:2]}/{tile[2]}/{tile[3:]}"
        url = f"{COGS}{zone}/{date[:4]}/{int(date[4:6])}/{key}/{product}.tif"
        with (
            rio.Env(
                GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR",
                CPL_VSIL_CURL_ALLOWED_EXTENSIONS=".tif",
                GDAL_HTTP_TIMEOUT=90,
                GDAL_HTTP_MAX_RETRY=3,
            ),
            rio.open(url) as src,
        ):
            data = raster(site, spec, src, 1 if product == "SCL" else None)
        np.save(target, np.array([], dtype=np.uint8) if data is None else data)
        print("Sampled", target.name, flush=True)
    return np.load(target, mmap_mode="r")


def surveys(site):
    jobs = [
        (site, key, spec, band)
        for spec, band in [(DETAIL, "TCI"), (DISTRICT, "TCI"), (DISTRICT, "SCL")]
        for key in site["data"]
    ]
    with ThreadPoolExecutor(3) as pool:
        list(pool.map(sentinel, jobs))


def elevation(site):
    span, n = DISTRICT
    half = span / 2
    west, south, east, north = transform_bounds(
        projection(site), "EPSG:4326", -half, -half, half, half
    )
    grid = np.zeros((n, n), np.float32)
    land = set(
        fetch("https://copernicus-dem-30m.s3.amazonaws.com/tileList.txt")
        .read_text()
        .splitlines()
    )
    for lat, lon in itertools.product(
        range(math.floor(south), math.ceil(north)),
        range(math.floor(west), math.ceil(east)),
    ):
        pos = f"{'S' if lat < 0 else 'N'}{abs(lat):02d}_00_{'W' if lon < 0 else 'E'}{abs(lon):03d}_00"
        key = f"Copernicus_DSM_COG_10_{pos}_DEM"
        if key not in land:  # Open sea has no DEM tile.
            continue
        file = fetch(f"https://copernicus-dem-30m.s3.amazonaws.com/{key}/{key}.tif")
        with rio.open(file) as src:
            part = raster(site, DISTRICT, src)
        if part is not None:
            np.maximum(part[0], grid, out=grid)
    return grid


def save(name, data, quality=90):
    target = OUTPUT / f"{name}.webp"
    if isinstance(data, np.ndarray):
        data = Image.fromarray(data.clip(0, 255).astype(np.uint8))
    data.save(target, quality=quality, method=5)
    print(target.name, data.size, f"{target.stat().st_size / 1024:.0f} KiB", flush=True)


def global_maps():
    def resize(url, width, mode="L"):
        with Image.open(fetch(url)) as img:
            img.draft(mode, (width, width // 2))
            return img.convert(mode).resize(
                (width, width // 2), Image.Resampling.LANCZOS
            )

    save(
        "day",
        resize(MODIS + "world.topo.bathy.200412.3x21600x10800.jpg", 10800, "RGB"),
        89,
    )
    # Preserve radiance in small villages and over the thin continental shelf.
    # Fit the data to 8 bits before storing the three fields together.
    width = 8192
    night = resize(VIIRS + "BlackMarble_2016_3km_gray.jpg", width)
    alt = resize(NASA + "bmng/topography/gebco_08_rev_elev_21600x10800.jpg", width)
    depth = resize(NASA + "bmng/bathymetry/gebco_08_rev_bath_21600x10800.jpg", width)
    save(
        "relief",
        Image.merge(
            "RGB", [alt, night.point(lambda a: (a / 255) ** 0.58 * 255), depth]
        ),
        95,
    )
    save("clouds", resize(CLOUDS, 6144), 79)


def regional(site):
    """Sample NASA's 500 m geographic tiles at orthographic pixel centres."""
    size, n = REGION
    tile = site["tile"]
    lon = -180 + "ABCD".index(tile[0]) * 90
    top = 90 if tile[1] == "1" else 0
    lat = math.radians(site["lat"])
    x = (np.arange(n, dtype=np.float32) + 0.5 - n * 0.5) * (size / n / RADIUS)
    y = -x[:, None]
    z = np.sqrt(1 - x * x - y * y)
    u = (
        site["lng"]
        - lon
        + np.degrees(np.arctan2(x, math.cos(lat) * z - math.sin(lat) * y))
    ) * 240 - 0.5
    v = (top - np.degrees(np.arcsin(math.sin(lat) * z + math.cos(lat) * y))) * 240 - 0.5
    i, j, k, l = (
        math.floor(u.min()) - 1,
        math.floor(v.min()) - 1,
        math.ceil(u.max()) + 2,
        math.ceil(v.max()) + 2,
    )
    if not (0 <= i < k <= 21600 and 0 <= j < l <= 21600):
        raise ValueError(f"Choose adjacent 500 m tiles for {site['name']}")
    coords = (v - j, u - i)

    def crop(url):
        with Image.open(fetch(url)) as layer:
            a = np.asarray(layer.crop((i, j, k, l)))
        if a.ndim == 2:
            return ndimage.map_coordinates(a, coords, order=1)
        return np.dstack(
            [ndimage.map_coordinates(c, coords, order=1) for c in a.transpose(2, 0, 1)]
        )

    region = crop(MODIS + f"world.topo.bathy.200412.3x21600x21600.{tile}.jpg")
    lights = crop(VIIRS + f"BlackMarble_2016_{tile}_gray.jpg")
    # Nonzero alpha preserves RGB in premultiplied browser decoders.
    radiance = 128 + np.round(127 * (lights.astype(np.float32) / 255) ** 0.59)
    save(site["id"][:8] + "-region", np.dstack([region, radiance]), 88)


def mosaic(site, spec):
    """Feather overlaps, keeping the preferred acquisition wherever valid."""
    n = spec[1]
    colour = np.zeros((3, n, n), dtype=np.float32)
    valid = np.zeros((n, n), dtype=np.float32)
    water = np.zeros_like(valid)
    for key in site["data"]:
        rgb = sentinel((site, key, spec, "TCI"))
        if not rgb.size:
            continue
        # A pixel can be legitimately black in building shadows or a lake.
        # Only treat contiguous empty borders as gaps between acquisitions.
        good = ndimage.binary_fill_holes(rgb.max(axis=0) > 0)
        if not good.any():
            continue
        # Sentinel's SCL water class helps separate dark forest from water.
        if spec == DISTRICT:
            scl = sentinel((site, key, spec, "SCL"))[0]
        if valid.min() == 1:
            break
        if not valid.any():
            valid[good] = 1
            colour[:] = rgb
            if spec == DISTRICT:
                water[:] = scl == 6
            continue
        edge = ndimage.distance_transform_edt(valid)
        blend = good * np.clip(1 - edge.astype(np.float32) / 90, 0, 1)
        colour += (rgb - colour) * blend
        if spec == DISTRICT:
            water += ((scl == 6) - water) * blend
        valid[good] = 1
    used = int(n * 0.465)
    square = slice(n // 2 - used, n // 2 + used)
    missing = 1 - valid[square, square].mean()
    if missing > 0.0001:
        raise ValueError(f"{site['name']} is missing {missing:.2%} at {spec[0]} m")
    return colour.transpose(1, 2, 0), water


def surroundings(site):
    """The scale at which city lights must break up into city blocks.

    Combine adjacent flyovers with a smooth roll-off at each valid image
    edge, avoiding rectangular seams. Mask water independently so the
    ocean shader can suppress sunglint baked into different acquisitions.
    """
    n = SURROUND[1]
    layer = np.zeros((3, n, n), np.float32)
    weight = np.zeros((n, n), np.float32)
    water = np.zeros_like(weight)
    for key in site["wide"]:
        photo = sentinel((site, key, SURROUND, "TCI"))
        mask = sentinel((site, key, SURROUND, "SCL"))
        if not photo.size or not mask.size:
            continue
        valid = ndimage.binary_fill_holes(photo.max(axis=0) > 0)
        if not valid.any():
            continue
        box = ndimage.find_objects(valid.astype(np.uint8))[0]
        dist = ndimage.distance_transform_edt(np.pad(valid[box], 1))[1:-1, 1:-1]
        w = np.minimum(dist.astype(np.float32) / 68.0, 1.0) ** 1.4
        if key in site["data"]:
            w *= 2.5
        scl = mask[0][box]
        w *= np.where((scl >= 8) | (scl == 3), 0.06, 1.0)
        water[box] += w * (scl == 6)
        layer[:, box[0], box[1]] += w * photo[:, box[0], box[1]]
        weight[box] += w
    total = np.maximum(weight, 0.00001)
    colour = (layer / total).transpose(1, 2, 0)
    water /= total
    # Adjacent orbits can leave strips of open sea or distant corners
    # unobserved. Use the next coarser layer there, with a feathered edge.
    margin = (REGION[1] - SURROUND[0] / (REGION[0] / REGION[1])) * 0.5
    with Image.open(OUTPUT / (site["id"][:8] + "-region.webp")) as src:
        extent = (margin, margin, src.width - margin, src.height - margin)
        base = np.asarray(
            src.convert("RGB").resize((n, n), Image.Resampling.BICUBIC, box=extent)
        ).astype(np.float32)
    blend = np.minimum(
        ndimage.distance_transform_edt(weight > 0).astype(np.float32) / 52.0, 1.0
    )
    colour = base + blend[..., None] * (colour - base)
    ocean = np.clip((base[:, :, 2] - base[:, :, 0] - 3) / 19, 0, 1)
    water = blend * water + (1.0 - blend) * ocean
    water = ndimage.gaussian_filter(water, 0.53)
    alpha = 128 + np.rint(127 * water)
    save(site["id"][:8] + "-area", np.dstack([colour, alpha]), 90)


def roads(site):
    """Major roads within 40 km of the illuminated stops. © OpenStreetMap
    contributors. Cache each request locally. See README for attribution."""
    path = CACHE / (site["id"][:8] + "-roads.json")
    if not path.exists():
        if args.offline:
            raise FileNotFoundError(f"Not cached: {path}")
        lat, lon = site["lat"], site["lng"]
        dy = 0.36
        dx = dy / math.cos(math.radians(lat))
        box = f"({lat - dy:.6f},{lon - dx:.6f},{lat + dy:.6f},{lon + dx:.6f})"
        query = (
            '[out:json][timeout:120];way["highway"~"^(motorway|trunk|primary|'
            f'secondary|tertiary)(_link)?$"]{box};out tags geom qt;'
        )
        tmp = path.with_suffix(".part")
        subprocess.run(
            [
                "curl",
                "-fsSL",
                "--compressed",
                "--max-time",
                "160",
                "-A",
                "wurld-bake/1.0",
                "--data-urlencode",
                "data=" + query,
                "https://overpass-api.de/api/interpreter",
                "-o",
                str(tmp),
            ],
            check=True,
        )
        tmp.replace(path)
    data = json.loads(path.read_text())
    if data.get("remark"):
        raise ValueError(data["remark"])
    lat0, lon0 = math.radians(site["lat"]), math.radians(site["lng"])
    east = RADIUS
    south = -RADIUS * math.cos(lat0)
    offset = RADIUS * math.sin(lat0)

    def ortho(pt):
        lat, dl = math.radians(pt["lat"]), math.radians(pt["lon"]) - lon0
        return (
            east * math.cos(lat) * math.sin(dl),
            south * math.sin(lat) + offset * math.cos(lat) * math.cos(dl),
        )

    types = ["tertiary", "secondary", "primary", "trunk", "motorway"]
    groups = [[] for _ in types]
    for way in data["elements"]:
        tags = way["tags"]
        if tags.get("tunnel") == "yes":
            continue
        road = tags["highway"]
        kind = types.index(road.split("_")[0])
        intensity = (
            0.3 if tags.get("lit") == "no" else 0.66 if road.endswith("_link") else 1.0
        )
        points = [ortho(p) for p in way["geometry"]]
        if len(points) >= 2:
            groups[kind].append((points, intensity))
    return groups


def streetlights(lines, spec):
    span, n = spec
    s = n * 3
    mask = Image.new("L", (s, s))
    draw = ImageDraw.Draw(mask)
    for i, group in enumerate(lines):
        width = max(1, round((9 + 3 * i) * s / span))
        for points, power in group:
            if spec == DETAIL and all(
                abs(x) > span * 0.52 or abs(y) > span * 0.52 for x, y in points
            ):
                continue
            path = [(s * (0.5 + x / span), s * (0.5 + y / span)) for x, y in points]
            draw.line(path, round((126 + 32 * i) * power), width)
    bulbs = (
        np.asarray(mask.resize((n, n), Image.Resampling.LANCZOS)).astype(np.float32)
        / 255
    )
    short = ndimage.gaussian_filter(bulbs, 1.45)
    long = ndimage.gaussian_filter(bulbs, 6)
    return 128 + np.rint(
        np.minimum(1.0, bulbs * 0.88 + short * 0.72 + long * 0.48) * 127
    )


def local_maps(site):
    surveys(site)
    key = site["id"][:8]
    district, water = mosaic(site, DISTRICT)
    detail = mosaic(site, DETAIL)[0]
    if site.get("roads"):
        lines = roads(site)
        district = np.dstack([district, streetlights(lines, DISTRICT)])
        detail = np.dstack([detail, streetlights(lines, DETAIL)])
    save(key + "-district", district, 89)
    save(key + "-detail", detail, 92)
    floor = elevation(site)
    # Green is elevation. Square-root encoding keeps low relief in the flats.
    encoded = np.sqrt(floor / 3600) * 255
    # GLO-30 resolves shadowed estuaries which SCL marks as dark features.
    sea = ndimage.gaussian_filter(water, 0.9)
    sea = np.maximum(sea, (floor < 0.2) * ndimage.maximum_filter(sea, size=9))
    # Signed proximity to water in units of 40 m, for shoals and inlets.
    shore = ndimage.distance_transform_edt(sea < 0.5) - ndimage.distance_transform_edt(
        sea >= 0.5
    )
    save(key + "-terrain", np.dstack([sea * 255, encoded, 128 + shore * 3]), 95)


if __name__ == "__main__":
    arg = argparse.ArgumentParser(description=__doc__)
    arg.add_argument("--cache", type=Path, default=ROOT / ".cache/earth")
    arg.add_argument(
        "--offline", action="store_true", help="use previously cached inputs only"
    )
    arg.add_argument("--output", type=Path, default=OUTPUT)
    arg.add_argument("--layers", default="regional,area,local")
    arg.add_argument("worlds", nargs="*")
    args = arg.parse_args()
    unknown = set(args.worlds) - {site["id"] for site in SITES}
    if unknown:
        arg.error(f"Missing Earth metadata for {sorted(unknown)}")
    unknown = set(args.layers.split(",")) - {"regional", "area", "local", "global"}
    if unknown:
        arg.error(f"Unknown Earth layers {sorted(unknown)}")
    OUTPUT = args.output
    CACHE = args.cache
    CACHE.mkdir(parents=True, exist_ok=True)
    OUTPUT.mkdir(parents=True, exist_ok=True)
    layers = args.layers.split(",")
    if "global" in layers:
        global_maps()
    for index, site in enumerate(SITES):
        if args.worlds and site["id"] not in args.worlds:
            continue
        if "regional" in layers:
            regional(site)
        if "area" in layers:
            surroundings(site)
        if "local" in layers:
            local_maps(site)
