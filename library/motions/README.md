# Motions

Clip files hold joint rotations over time. `clip_load` reads a clip by id: the file path without its extension, then the clip name, for example `rocketbox/male/walk` or `cmu/golf/drive`. A BVH file holds one clip and loads by its path with the extension (`wurld/walk.bvh`). `clip_retarget` moves a clip onto another skeleton.

| File | Clips | Source | Licence |
| --- | --- | --- | --- |
| `rocketbox/male.wclips`, `rocketbox/female.wclips` | `walk`, `idle` | Microsoft Rocketbox animations, resampled | MIT, Copyright (c) 2020 Microsoft. See [rocketbox/LICENSE-ROCKETBOX.md](rocketbox/LICENSE-ROCKETBOX.md) |
| `cmu/golf.wclips` | `drive` and `putt`, with a `Club` track, on the Rocketbox skeleton | Carnegie Mellon University Graphics Lab motion capture database, subject 64 (takes `64_01` and `64_12`), retargeted | `LicenseRef-CMU-Mocap`. See [cmu/LICENCE.md](cmu/LICENCE.md) |
| `wurld/walk.bvh` | The procedural walk cycle of `clip_procedural`, written as BVH by `cargo run -p wurld-anim --example write_bvh` | Made by this project | CC0-1.0 |

Not brought over from the previous renderer: its `round.json` and the `chip` capture, which derive from Adobe Mixamo animations. Mixamo's terms do not allow redistributing the animation data on its own, so the library does not carry them.

More Rocketbox clips convert with the command in [../characters/README.md](../characters/README.md).
