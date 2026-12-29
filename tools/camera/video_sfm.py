# /// script
# requires-python = ">=3.11,<3.15"
# dependencies = ["pycolmap==4.2.1", "numpy"]
# ///
"""Sparse COLMAP reconstruction of a flyover, with optional lens calibration.

    python3 tools/camera/video_sfm.py video.mp4 work/h1 2 672 --radial .015

Needs pycolmap (`pip install pycolmap==4.2.1`) and ffmpeg.

Use a fresh output folder. --from-matches DIR reuses a prior feature database
and frames from the same video, avoiding expensive feature extraction.
The output points.npz uses COLMAP's arbitrary scale and orientation.
"""

import argparse
import shutil
import subprocess
from pathlib import Path

import numpy as np
import pycolmap


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("video", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("fps", type=float, nargs="?", default=2)
    parser.add_argument(
        "focal", type=float, nargs="?", default=0, help="focal length in pixels"
    )
    parser.add_argument(
        "--radial", type=float, help="fix the first radial distortion coefficient"
    )
    parser.add_argument("--from-matches", type=Path, metavar="DIR")
    parser.add_argument(
        "--pair",
        nargs=2,
        type=int,
        help="initial pair of frame numbers, counting from one",
    )
    parser.add_argument("--threads", type=int, default=6)
    args = parser.parse_args()
    if args.fps <= 0 or args.focal < 0 or args.threads < 1:
        parser.error(
            "expected positive frame rate/thread count and nonnegative focal length"
        )
    if args.radial is not None and not args.focal:
        parser.error("--radial requires a focal length")
    video, out = args.video, args.out
    img, db, sparse = out / "frames", out / "db.db", out / "sparse"
    if any(path.exists() for path in (img, db, sparse, out / "points.npz")):
        parser.error(
            f"{out} already contains reconstruction data. Choose another output folder."
        )
    w, h = map(
        int,
        subprocess.check_output(
            [
                "ffprobe",
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height",
                "-of",
                "csv=p=0",
                str(video),
            ],
            text=True,
        )
        .strip()
        .split(","),
    )
    out.mkdir(parents=True, exist_ok=True)
    radial = args.radial if args.radial is not None else 0
    intrinsics = [args.focal, w / 2, h / 2, radial]
    pycolmap.set_random_seed(1)
    if args.from_matches:
        source = args.from_matches
        shutil.copytree(source / "frames", img)
        shutil.copy2(source / "db.db", db)
        with pycolmap.Database.open(db) as stored:
            cameras = stored.read_all_cameras()
            if len(cameras) != 1 or not args.focal:
                parser.error(
                    "match reuse needs one camera and an explicit focal length"
                )
            camera = cameras[0]
            if (camera.width, camera.height) != (
                w,
                h,
            ) or camera.model.name != "SIMPLE_RADIAL":
                parser.error("the image dimensions or camera model differ")
            camera.params = np.array(intrinsics)
            stored.update_camera(camera)
    else:
        img.mkdir()
        subprocess.run(
            [
                "ffmpeg",
                "-v",
                "error",
                "-nostdin",
                "-i",
                str(video),
                "-an",
                "-vf",
                f"fps={args.fps}",
                "-q:v",
                "2",
                str(img / "%04d.jpg"),
            ],
            check=True,
        )
        reader = pycolmap.ImageReaderOptions(camera_model="SIMPLE_RADIAL")
        if args.focal:
            reader.camera_params = ",".join(map(str, intrinsics))
        pycolmap.extract_features(
            db, img, camera_mode=pycolmap.CameraMode.SINGLE, reader_options=reader
        )
        pycolmap.match_sequential(db)
    sparse.mkdir()
    opt = pycolmap.IncrementalPipelineOptions()
    opt.num_threads = args.threads
    if args.focal:
        opt.mapper.init_min_tri_angle = 4
        opt.mapper.init_max_forward_motion = 1
        opt.mapper.abs_pose_min_num_inliers = 20
        opt.mapper.abs_pose_refine_focal_length = False
        opt.ba_refine_focal_length = False
    if args.radial is not None:
        opt.mapper.abs_pose_refine_extra_params = False
        opt.ba_refine_extra_params = False
    if args.pair:
        with pycolmap.Database.open(db) as stored:
            ids = {int(Path(i.name).stem): i.image_id for i in stored.read_all_images()}
        opt.init_image_id1, opt.init_image_id2 = (ids[n] for n in args.pair)
        opt.mapper.init_min_tri_angle = 1
        opt.mapper.init_min_num_inliers = 45
    maps = pycolmap.incremental_mapping(db, img, sparse, options=opt)
    if not maps:
        raise SystemExit("No reconstruction. Check overlap and calibration.")
    m = max(maps.values(), key=lambda r: r.num_reg_images())
    points = list(m.points3D.values())
    images = sorted((i for i in m.images.values() if i.has_pose), key=lambda i: i.name)
    camera = next(iter(m.cameras.values()))
    error = m.compute_mean_reprojection_error()
    frames = len(list(img.glob("*.jpg")))
    np.savez_compressed(
        out / "points.npz",
        P=[p.xyz for p in points],
        C=[p.color for p in points],
        T=[p.track.length() for p in points],
        cams=[i.projection_center() for i in images],
        names=[i.name for i in images],
        f=camera.params[0],
        radial=camera.params[3],
        R=[i.cam_from_world().rotation.matrix() for i in images],
        fps=args.fps,
        frames=frames,
        error=error,
        dimensions=[w, h],
    )
    print(
        video.name,
        frames,
        "frames",
        len(images),
        "placed",
        len(points),
        "points",
        f"error {error:.2f}px",
        len(maps),
        "models",
        "lens",
        camera.params,
    )


if __name__ == "__main__":
    main()
