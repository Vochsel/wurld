# Characters

A character file (`.wchar`) holds one skinned figure: skeleton, mesh with `joints` and `weights`, materials and a small base-colour texture. The node `character_load` reads one by id, for example `rocketbox/male-adult-01`; `skin` poses it with a clip.

| Folder | What | Licence |
| --- | --- | --- |
| `rocketbox/` | Four figures from the Microsoft Rocketbox avatar library, at the lowest level of detail: `male-adult-01`, `female-adult-02`, `business-male-01`, `sports-female-02` | MIT, Copyright (c) 2020 Microsoft. See [rocketbox/LICENSE-ROCKETBOX.md](rocketbox/LICENSE-ROCKETBOX.md) |

## Credits

The avatars come from the **Microsoft Rocketbox** library (<https://github.com/microsoft/Microsoft-Rocketbox>), released under the MIT License. The licence is kept unchanged beside the files. The authors ask that research using the avatars consider citing:

> Gonzalez-Franco M, et al. (2020). *The Rocketbox Library and the Utility of Freely Available Rigged Avatars.* Frontiers in Virtual Reality 1:561558. doi:10.3389/frvir.2020.561558

This project is not affiliated with or endorsed by Microsoft.

## Converting more

These four are a sample. The packed figures of the previous renderer (`legacy/public/people`, about 57 MB, all Rocketbox) convert with:

```sh
cargo run --release -p wurld-anim --example convert_legacy -- \
    --legacy legacy --out library --people all --clips all
```

`--people` takes a comma-separated list of legacy names (`Male_Adult_01,Female_Adult_02`) or `all`; `--clips` takes clip names (`walk,idle`) or `all`. Figures are written to `library/characters/rocketbox/` and their clips to `library/motions/rocketbox/`. The MakeHuman-derived `Fairway_*` figures of the legacy folder are not converted.

A character that needs no file at all is the node `mannequin`, which builds a jointed figure on the procedural humanoid skeleton.
