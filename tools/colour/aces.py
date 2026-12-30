# /// script
# requires-python = ">=3.11"
# dependencies = ["opencolorio==2.6.0", "numpy>=1.26,<3"]
# ///
"""Bake the shared SDR display transform with 'uv run tools/colour/aces.py'.

Source: https://opencolorio.readthedocs.io/en/latest/configurations/aces_cg.html
The OCIO CG configuration is built in. The table contains evaluated colours only.
Keep exposure, creative decisions and lens effects out of the reference table.
"""

import argparse
from pathlib import Path

import numpy as np
import PyOpenColorIO as ocio

CONFIG = "ocio://cg-config-v5.0.0_aces-v2.1_ocio-v2.6"
VIEW = "ACES 2.0 - SDR 100 nits (Rec.709)"
DESTINATION = Path(__file__).resolve().parents[2] / "crates/wurld-gpu/src/aces-sdr.rgba"
SIZE = 48
SCALE = 64
STOPS = 13


def processor():
    config = ocio.Config.CreateFromBuiltinConfig(CONFIG)
    # The renderers shade in linear sRGB, with D65 white. The first conversion
    # accounts for both the primaries and the ACES white point.
    transform = ocio.GroupTransform()
    transform.appendTransform(ocio.ColorSpaceTransform(src="Linear Rec.709 (sRGB)", dst="ACEScg"))
    transform.appendTransform(ocio.DisplayViewTransform(src="ACEScg", display="sRGB - Display", view=VIEW))
    return config.getProcessor(transform).getDefaultCPUProcessor()


def reference(cpu, rgb):
    out = np.ascontiguousarray(rgb, dtype=np.float32).copy()
    cpu.applyRGB(out.reshape(-1, 3))
    return np.clip(out, 0, 1) * 255


def bake(cpu):
    # Invert the shader's log2(1 + 64 * scene) / 13. Zero is exact. The
    # final cell reaches the white plateau of the SDR view at 128.
    axis = (np.exp2(np.linspace(0, STOPS, SIZE)) - 1) / SCALE
    b, g, r = np.meshgrid(axis, axis, axis, indexing="ij")
    rgba = np.full((SIZE, SIZE, SIZE, 4), 255, np.uint8)
    rgba[..., :3] = np.rint(reference(cpu, np.stack([r, g, b], axis=-1)))
    return rgba


def lookup(table, rgb):
    # Reproduce the texel-centred trilinear sample of the unorm volume.
    coords = np.log2(1 + SCALE * rgb) * (SIZE - 1) / STOPS
    coords = np.clip(coords, 0, SIZE - 1)
    base = np.minimum(coords.astype(np.int32), SIZE - 2)
    t = coords - base
    out = np.zeros_like(coords)
    for corner in np.ndindex(2, 2, 2):
        r, g, b = (base + corner).T
        weight = np.where(corner, t, 1 - t).prod(axis=1, keepdims=True)
        out += table[b, g, r, :3] * weight
    return out


def check(cpu, table):
    # Include very saturated highlights as well as correlated scene colours.
    rng = np.random.default_rng(1212)
    scene = np.exp2(rng.uniform(-10, 6, (90000, 1))) * rng.uniform(.035, 1, (90000, 3))
    extremes = np.exp2(rng.uniform(-9, 6, (30000, 3)))
    rgb = np.vstack([scene, extremes])
    error = np.abs(lookup(table, rgb) - reference(cpu, rgb))
    p99, p9999 = np.percentile(error, [99, 99.99])
    print(f"120000 colours, absolute error in 8-bit levels, mean {error.mean():.3f}, p99 {p99:.3f}, p99.99 {p9999:.3f}")
    if p99 > 1 or p9999 > 8 or error.mean() > .2:
        raise ValueError("Colour table deviates from the OpenColorIO view")
    ramp = np.geomspace(.0001, 128, 2048)[:, None] * np.ones(3)
    grey = lookup(table, ramp)
    if np.min(np.diff(grey, axis=0)) < -1e-6 or np.ptp(grey, axis=1).max() > 1.01:
        raise ValueError("Non-monotonic or tinted neutral ramp")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Verify the checked-in table without writing")
    args = parser.parse_args()
    cpu = processor()
    table = bake(cpu)
    if args.check:
        # Different OCIO CPU backends can round a boundary value either way.
        stored = np.fromfile(DESTINATION, dtype=np.uint8).reshape(table.shape)
        if np.abs(stored.astype(np.int16) - table).max() > 1:
            raise ValueError("Regenerate the display table")
        table = stored
    check(cpu, table)
    if not args.check:
        table.tofile(DESTINATION)


if __name__ == "__main__":
    main()
