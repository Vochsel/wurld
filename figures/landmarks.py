# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["mediapipe==1.5.0", "numpy>=2"]
# ///
"""Measure the neutral mesh and frontal view of each generated portrait.

Run figures/front.mjs first. Review files in .cache/portraits/neutral
before replacing the matching json in figures/references. Profile eye
and ear anchors are marked manually on the right half of each sheet.
"""

import argparse
import hashlib
import json
import urllib.request
from pathlib import Path

import numpy as np
from mediapipe import Image, ImageFormat, tasks

HERE = Path(__file__).resolve().parent
CACHE = HERE.parent / ".cache/portraits"
MODEL = "https://storage.googleapis.com/mediapipe-models/face_landmarker/face_landmarker/float16/1/face_landmarker.task"
SHA256 = "64184e229b263107bc2b804c6625db1341ff2bb731874b0bcc2fe6544e0bc9ff"


def measure(detector, path, paired=False):
    view = Image.create_from_file(str(path))
    width, height = view.width, view.height
    w = width
    if paired:
        if width < height * 1.4:
            raise ValueError(f"Expected two views side by side in {path}")
        w //= 2
        view = Image(
            image_format=ImageFormat.SRGB,
            data=np.ascontiguousarray(view.numpy_view()[:, :w, :3]),
        )
    elif (width, height) != (1000, 1000):
        raise ValueError(f"Expected a 1000 by 1000 orthographic view in {path}")
    face = detector.detect(view)
    if not face.face_landmarks or len(face.face_landmarks[0]) != 478:
        raise ValueError(f"No complete face in {path}")
    pts = np.array([(s.x * w, s.y * height, s.z * w) for s in face.face_landmarks[0]])
    return [width, height], pts.round(3).tolist()


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("actors", nargs="*", type=int, choices=range(1, 7))
    cli.add_argument("--out", type=Path, default=CACHE / "neutral")
    cli.add_argument(
        "--profile",
        type=int,
        nargs=4,
        metavar=("EYE_X", "EYE_Y", "EAR_X", "EAR_Y"),
        help="Set profile anchors in pixels from top left for a single actor",
    )
    args = cli.parse_args()
    if args.profile and len(args.actors) != 1:
        cli.error("Use --profile with one actor index")
    args.out.mkdir(parents=True, exist_ok=True)
    model = CACHE / "landmarks.task"
    if model.exists():
        data = model.read_bytes()
    else:
        with urllib.request.urlopen(MODEL, timeout=60) as src:
            data = src.read()
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise ValueError(f"Verify the face model at {model}")
    if not model.exists():
        model.parent.mkdir(parents=True, exist_ok=True)
        model.write_bytes(data)
    opts = tasks.vision.FaceLandmarkerOptions(
        base_options=tasks.BaseOptions(model_asset_path=str(model))
    )
    with tasks.vision.FaceLandmarker.create_from_options(opts) as detector:
        for i in args.actors or range(1, 7):
            ref = HERE / "references" / f"actor{i}"
            size, front = measure(detector, ref.with_suffix(".png"), True)
            _, mesh = measure(detector, CACHE / "neutral" / f"base{i}.png")
            if args.profile:
                eye, ear = args.profile[:2], args.profile[2:]
            else:
                old = json.loads(ref.with_suffix(".json").read_text())
                eye, ear = old["outer"], old["ear"]
                if old["size"] != size:
                    cli.error(
                        f"Remeasure the profile anchors for {ref.name} with --profile"
                    )
            for x, y in (eye, ear):
                if not (size[0] / 2 <= x < size[0] and 0 <= y < size[1]):
                    cli.error(f"Anchor outside the profile of {ref.name}")
            out = args.out / f"actor{i}.json"
            out.write_text(
                json.dumps(
                    {
                        "size": size,
                        "outer": eye,
                        "ear": ear,
                        "mesh": mesh,
                        "front": front,
                    },
                    separators=(",", ":"),
                )
            )
            print(out)


if __name__ == "__main__":
    main()
