# /// script
# requires-python = ">=3.11,<3.15"
# dependencies = ["numpy>=2,<3", "opencv-python-headless>=4.10,<6"]
# ///
"""Find frames worth inspecting for abrupt changes in detail or lighting.

    uv run tools/check-motion.py shots/teven-2k.mp4

A flypast, a bird crossing the lens or a ripple can outscore a real pop.
The scores rank candidates for visual review. No images are saved.
"""

import argparse
import json
import subprocess
from pathlib import Path

import cv2
import numpy as np


def residuals(path, count, width, height):
    # Estimate camera and object movement, then compare corresponding pixels.
    # Work at a fixed preview scale and pool the error into 8 px blocks.
    grid = np.stack(np.meshgrid(np.arange(width), np.arange(height)), axis=2).astype(
        "f"
    )
    flow = cv2.DISOpticalFlow_create(cv2.DISOPTICAL_FLOW_PRESET_ULTRAFAST)
    flow.setFinestScale(1)
    command = [
        "ffmpeg",
        "-nostdin",
        "-loglevel",
        "error",
        "-xerror",
        "-threads",
        "3",
        "-i",
        str(path),
        "-map",
        "0:v:0",
        "-filter_threads",
        "1",
        "-vf",
        f"scale={width}:{height}:flags=area,format=gray",
        "-fps_mode",
        "passthrough",
        "-f",
        "rawvideo",
        "-",
    ]
    blocks = (width // 8, height // 8)
    result = np.zeros((count, blocks[1], blocks[0]), dtype=np.uint8)
    previous = None
    with subprocess.Popen(command, stdout=subprocess.PIPE) as proc:
        for i in range(count):
            raw = proc.stdout.read(width * height)
            if len(raw) != width * height:
                raise ValueError(f"Missing video frame {i}")
            current = np.frombuffer(raw, np.uint8).reshape(height, width)
            if previous is not None:
                motion = flow.calc(current, previous, None)
                registered = cv2.remap(
                    previous,
                    grid + motion,
                    None,
                    cv2.INTER_LINEAR,
                    borderMode=cv2.BORDER_REPLICATE,
                )
                error = cv2.GaussianBlur(cv2.absdiff(current, registered), (3, 3), 0.93)
                result[i] = cv2.resize(error, blocks, interpolation=cv2.INTER_AREA)
            previous = current
        if proc.stdout.read(1):
            raise ValueError("Video extends beyond timing file")
        if proc.wait():
            raise RuntimeError("Video decode failed")
    # Pixels entering through the frame edges have no previous observation.
    result[:, (0, -1), :] = 0
    result[:, :, (0, -1)] = 0
    return result


def scores(blocks, i):
    # Compare against the usual error in nearby patches within five frames.
    # Look for both a local jump and a change across a large area.
    a, b = max(0, i - 5), min(len(blocks), i + 6)
    neighbours = np.concatenate((blocks[a:i], blocks[i + 1 : b]))
    baseline = cv2.dilate(np.median(neighbours, axis=0).astype("f"), None)
    extra = np.maximum(blocks[i] - baseline, 0)
    _, peak, _, (x, y) = cv2.minMaxLoc(cv2.blur(extra, (3, 3)))
    return peak, np.count_nonzero(extra > 12) / extra.size * 100, x, y


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file", type=Path)
    path = parser.parse_args().file
    edit = json.loads(Path(str(path) + ".json").read_text())
    count = sum(t["frames"] for t in edit)
    info = subprocess.check_output(
        [
            "ffprobe",
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "json",
            str(path),
        ]
    )
    stream = json.loads(info)["streams"][0]
    w, h = stream["width"], stream["height"]
    scale = min(1, 512 / max(w, h))
    width, height = (max(8, 8 * round(v * scale / 8)) for v in (w, h))
    cv2.setNumThreads(1)
    errors = residuals(path, count, width, height)
    print(
        f"{count} frames. Peak at native x,y. Area over 12 levels at {width}x{height}."
    )
    for shot in edit:
        start = shot["start"]
        first = max(
            1, start + (0 if shot.get("continuous") else max(1, shot.get("blendIn", 0)))
        )
        end = start + shot["frames"]
        if end <= first:
            continue
        events = [(i, *scores(errors, i)) for i in range(first, end)]
        i, peak, _, x, y = max(events, key=lambda e: e[1])
        j, _, area, _, _ = max(events, key=lambda e: e[2])
        px = round((x + 0.5) * 8 * w / width)
        py = round((y + 0.5) * 8 * h / height)
        fps = shot["rate"]
        broad = f"{area:.2f}% at {j / fps:.3f}s" if area else "0%"
        print(
            f"{shot['key']:10} {i / fps:7.3f}s  {peak:4.1f} at {px:4},{py:4}   {broad}"
        )


if __name__ == "__main__":
    main()
