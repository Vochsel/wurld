# Characters

A character file (`.wchar`) stores a skeleton, weighted mesh, vertex colours and three levels of detail. Use `character_load` with an id such as `fairway/01` and pose the result with `skin`.

| Folder | What | Licence |
| --- | --- | --- |
| `rocketbox/` | Four figures from the Microsoft Rocketbox avatar library, at the lowest level of detail: `male-adult-01`, `female-adult-02`, `business-male-01`, `sports-female-02` | MIT, Copyright (c) 2020 Microsoft. See [rocketbox/LICENSE-ROCKETBOX.md](rocketbox/LICENSE-ROCKETBOX.md) |
| `fairway/` | The Teven driver (`01`), putter (`03`) and two observers (`04`, `05`) | CC0 bodies, MIT rig, original WURLD sportswear and fictional portraits |

## Fairway golfers

The source models are the packed [Fairway figures](../../legacy/public/people) built by [players.py](../../legacy/figures/players.py). The [production credits](../../legacy/public/credits.html) identify the CC0 MPFB and MakeHuman bodies, hair and textures, WURLD sportswear and ImageGen portraits of fictional adults. Each figure uses an adapted [Microsoft Rocketbox rig](rocketbox/LICENSE-ROCKETBOX.md) from the [optimised conversion by bassem chagra](../../legacy/public/people/LICENSE). Keep both MIT notices with the figures.

With Node 24, the web dependencies and `uv`, run this from the repository root to regenerate all four.

```sh
uv run --python 3.13 tools/characters/fairway.py
```

Use `--out <folder>` to check a separate copy. The converter bakes the panel colours, face projections, gloves, cap and ambient occlusion into the mesh. All three levels share the same four-weight skin. The driver and putter keep the site's [closed finger shapes](../../legacy/figures/grip.py), with three extra joints per arm for the grip and [forearm twist](../../legacy/src/kit/life/skin.js). Use their [fitted motions](../motions/cmu/LICENCE.md) to play the swing. The two observers use the standard 34 joints and hold putters in their watch poses. The browser's moving fabric folds, hair and expressions are omitted. Set `dressed` to `true` on `golf/golfer` to use the built-in clothing with a CMU drive or putt.

## Rocketbox credits

The avatars come from the **Microsoft Rocketbox** library (<https://github.com/microsoft/Microsoft-Rocketbox>), released under the MIT License. The licence is kept unchanged beside the files. The authors ask that research using the avatars consider citing:

> Gonzalez-Franco M, et al. (2020). *The Rocketbox Library and the Utility of Freely Available Rigged Avatars.* Frontiers in Virtual Reality 1:561558. doi:10.3389/frvir.2020.561558

This project is not affiliated with or endorsed by Microsoft.

## Converting more

To convert more Rocketbox figures, run the following from the repository root.

```sh
cargo run --release -p wurld-anim --example convert_legacy -- \
    --legacy legacy --out library --people all --clips all
```

`--people` takes a comma-separated list of legacy names (`Male_Adult_01,Female_Adult_02`) or `all`; `--clips` takes clip names (`walk,idle`) or `all`. Figures are written to `library/characters/rocketbox/` and their clips to `library/motions/rocketbox/`. Use the Fairway converter above for the MakeHuman models.

A character that needs no file at all is the node `mannequin`, which builds a jointed figure on the procedural humanoid skeleton.
