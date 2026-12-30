# CMU motion capture data

The golf strokes in `golf.wclips` were derived from the Carnegie Mellon University Graphics Lab Motion Capture Database, <https://mocap.cs.cmu.edu/>, subject 64 (takes `64_01`, the drive, and `64_12`, the putt). They were resampled and retargeted to the Rocketbox skeleton.

`fairway.wclips` uses CMU takes `64_01` and `64_15` from `legacy/src/engine/players/captures.json`. WURLD fits the shoulders, hands, shoes and club to Fairway 01 on Teven's first tee and Fairway 03 on its ninth green. Each 120 Hz clip carries a shaft track (`Club`, local +Y towards the head) and a separately levelled face (`ClubHead`, origin at the ball centre at impact). The fitted clips use their recorded grip. The first drive strikes at frame 188 and the putt at frame 140, counting from zero.

The same pack includes `ninth_hip` and `ninth_rest`, procedural spectator poses for Fairway 04 and 05. They use the [company poses](../../../legacy/src/engine/players/company.js) over the [Rocketbox idle](../rocketbox/LICENSE-ROCKETBOX.md), MIT, © 2020 Microsoft. Each pose follows the putt at 12 Hz for 4.5 seconds and holds its last frame.

To reproduce after syncing Teven, install the web dependencies and run `node web/scripts/fairway-motion.mjs` from the repository root with Node 24. Use `--check` for a byte comparison. Playback uses the packed clips directly.

The database states its terms of use as follows (check the site for the current wording):

> This data is free for use in research projects. You may include this data in commercially-sold products, but you may not resell this data directly, even in converted form. If you publish results obtained using this data, we would appreciate it if you would send the citation to your published paper to jkh+mocap@cs.cmu.edu, and also would add this text to your acknowledgments section:
>
> The data used in this project was obtained from mocap.cs.cmu.edu. The database was created with funding from NSF EIA-0196217.

The data used in this project was obtained from mocap.cs.cmu.edu. The database was created with funding from NSF EIA-0196217.
