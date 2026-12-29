# WURLD

Procedural 3D in Rust and WASM: places, assets, animation, effects, rendering, and an automated
film pipeline. A scene is a graph of nodes in a JSON file; cooking it gives a `Scene`; the
renderers draw it; `wurld make` turns a brief and a story into a finished film with sound.

**Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) before changing code.** It is the contract between
the crates; if code and document disagree, fix one in the same change.

## Layout

| Path | What |
| --- | --- |
| `crates/wurld-core`, `wurld-graph` | data model; graph files, expressions, evaluator. Shared: add, do not change |
| `crates/wurld-nodes`, `wurld-anim`, `wurld-fx` | the node library; characters, cameras, stories; simulations |
| `crates/wurld-render`, `wurld-gpu`, `wurld-io` | CPU path tracer and grading; realtime renderer; GLB, OBJ, PNG, EXR, surveys |
| `crates/wurld-pipeline` | productions: stage graph, caching, QC, shot templates, sound |
| `crates/wurld-cli` | the `wurld` binary and its library |
| `crates/wurld-web`, `web/` | the wasm API and WURLD Studio (browser) |
| `library/assets`, `places`, `productions` | everything made with WURLD: graphs as JSON, one folder per place and production |
| `tools/camera` | camera paths from real footage (Python) |
| `.agents/skills` | how to do each job; start with `wurld-film` |
| `legacy/` | the previous renderer. Read for ideas; never change |
| `renders/` | output of `wurld make`; not source, never edit |

## Commands

```sh
cargo build --release -p wurld-cli                  # target/release/wurld
wurld nodes scatter                                 # find node types
wurld check library/places/*/place.json             # instant: types, wires, parameters
wurld cook  library/places/pebble-flat/place.json   # what each node made
wurld render library/places/pebble-flat/place.json -o /tmp/flat.png --size 320x180 --samples 8
wurld make tiny --dry-run && wurld make tiny && wurld review tiny    # a whole film, about 5 s

cargo test -p <crate>
cargo clippy -p <crate> --all-targets -- -D warnings
cargo fmt --check
python3 tools/camera/test_solve_to_route.py
```

`cargo test -p wurld-nodes --test library` cooks every library file; `cargo test --release -p wurld-cli --test make`
runs the tiny production through every pipeline stage (needs ffmpeg).

## Rules

- **Look at what you make.** Open renders, storyboards and contact sheets with the Read tool; numbers alone do not show a bad picture.
- **Deterministic.** The same graph, seed and frame give the same bits everywhere. No `f32::sin`, `powf`, `exp` and the like (clippy rejects them): use `wurld_core::math` or `libm`. Seed everything; no clocks, no `HashMap` order. See "Determinism".
- **Units and axes.** Metres, seconds, degrees. Y up, X east, Z south. Compass bearings clockwise from north. Linear colour.
- **Draft first.** Small and few samples (320x180, 4 to 8) until the content is right. Rendering is CPU path tracing and is the cost of everything.
- **Library files state their licence and source** in `meta`. Do not copy third-party or generated media in without both.
- **British spelling** in prose and names where the two differ (`centre`, `colour`); `base_color` and `Cd` keep their industry names.
- Tests, `clippy -D warnings` and `cargo fmt --check` pass before a change is done. Document new behaviour in ARCHITECTURE.md in the same change.
- Working beside others: stay in the crate or folder you were given, use your own `CARGO_TARGET_DIR`, scope cargo with `-p`.

## Skills

`.agents/skills/` (also `.claude/skills/`): `wurld-film` runs a whole production and points to the rest:
`wurld-story`, `wurld-place`, `wurld-asset`, `wurld-animate`, `wurld-fx`, `wurld-camera`, `wurld-render`, `wurld-review`.
