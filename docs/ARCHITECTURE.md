# WURLD architecture

WURLD builds 3D content procedurally: virtual worlds, animation and effects. A scene is described by a graph of nodes, in the spirit of Houdini SOPs and Blender geometry nodes. People and agents write the graph as code (a JavaScript module, or Rust); the JSON graph file is what that code compiles to, and what is cached, cooked and drawn. Cooking the graph produces a `Scene`, which the renderers draw. Everything is Rust, and everything except the CLI also builds for `wasm32-unknown-unknown`.

This document is the contract between the crates. If the code and this document disagree, fix one of them in the same change.

## Crates and who owns them

| Crate | What it is | State | Depends on |
| --- | --- | --- | --- |
| `wurld-core` | Data model: geometry, fields, volumes, noise, materials, scene, rig data | Finished and tested | glam, libm |
| `wurld-graph` | Graph files, expressions, assets, the evaluator | Finished and tested | core |
| `wurld-script` | Graphs as code: the script library (`wurld.js`, `wurld.d.ts`), the JavaScript host, a typed Rust builder, and `to_js` | Works and tested; see "Scripts" | core, graph, boa_engine (native only) |
| `wurld-nodes` | The node library, and `register_all` | Works and tested; `wurld nodes` lists every type | core, graph, anim, fx |
| `wurld-anim` | Skeletons, clips, skinning, IK, crowds, cameras and framing, stories | Works and tested; see "Animation and effects" | core, graph |
| `wurld-fx` | Particles, weather, smoke, trails, debris, flocks, cloth | Works and tested; see "Animation and effects" | core, graph, anim |
| `wurld-render` | CPU path tracer, denoiser, grading and titles | Works; see "Rendering and compositing" | core |
| `wurld-gpu` | wgpu realtime renderer: native (headless) and browser (WebGPU, WebGL2); the GPU path tracer (`pt`) | Works and tested; see "Realtime and studio" and "GPU path tracing" | core, render, wgpu |
| `wurld-io` | glTF, OBJ, PNG, EXR, legacy surveys | All work, written here with no codec dependencies; GLB has no skins or animation | core |
| `wurld-pipeline` | Productions: the stage graph of a film with caching, shot templates, continuity, QC, procedural sound | Works and tested; see "Pipeline" | core, graph, nodes, anim, render, io |
| `wurld-cli` | The `wurld` binary, and the library behind it (`wurld_cli`) | `new`, `cook`, `check`, `build`, `to-js`, `hash`, `script-api`, `nodes`, `assets`, `export` (GLB, OBJ), `render`, `film`, `thumbs`, `make`, `status` and `review` work | all but gpu, web |
| `wurld-web` | wasm-bindgen API: sessions, viewports, stories, export | Works and tested; see "Realtime and studio" | all but cli |

The folder `web/` holds the site built on `wurld-web` (TypeScript and Vite, no framework): the landing page, WURLD Studio and the viewer. What the project is for, and what comes next, is in [GOALS.md](GOALS.md). The site also builds the original Three.js viewer from the read-only `legacy/` tree. Keep integration code in `web/`.

Rules for working in parallel:

- You own your crate: its code, tests and dependencies. Add dependencies to the root `Cargo.toml` under `[workspace.dependencies]`, and check the current version on crates.io first.
- `wurld-core` and `wurld-graph` are shared. Additions with tests are welcome (a new `Pattern`, a new expression function, a helper on `Geometry`). Changing or removing something public, or anything listed under "Determinism", needs the lead's agreement, because every other crate builds on it.
- `wurld-nodes` has one file per module (`source`, `modify`, `curve`, `scatter`, `terrain`, `plant`, `build`, `water`, `material`, `scene`, `util`). If several people add nodes, split by module so files do not conflict.
- Nodes that belong to animation or effects live in `wurld-anim` and `wurld-fx`, in their `register` function. `wurld_nodes::register_all` calls both.
- A function that is not written yet is `todo!("crate: name")`. Replace the body; keep the signature unless you have a reason, and then update its callers in `wurld-cli` and `wurld-web`.

## Conventions

- Units are metres, seconds and degrees (in files and parameters; radians inside maths).
- Y is up. The frame is right-handed: X is east, Z is south, so north is -Z. Compass bearings run clockwise from north: 0 is -Z, 90 is +X.
- Polygons wind anticlockwise seen from the front.
- Colour is linear RGB everywhere. Only `Image::to_srgb8` and the exporters encode sRGB.
- Frames count from 0 and may be fractional. `$T = $F / $FPS`.
- Grids (`Field`) store samples at cell centres, row by row from north to south, each row from west to east. This is the layout of the legacy survey grids.
- Spelling in code and files is British where the two differ (`centre`, `colour` in prose; the fields `base_color` and `Cd` keep the industry names).

## Data model (`wurld-core`)

### Geometry

`Geometry` is points, primitives and attributes, as in Houdini.

- A **point** has a position. A **primitive** is a `Polygon` (closed face) or a `Polyline` (open curve; a curve value is just geometry made of polylines). A primitive lists **vertices**, and each vertex refers to a point, so points are shared between primitives.
- **Attributes** are typed columns on one of four classes: `Point`, `Vertex`, `Prim` and `Detail` (one value for the whole geometry). Types are `f32`, `vec2`, `vec3`, `vec4`, `i32` and interned strings.
- Columns are `Arc`s that copy on write. `geometry.clone()` costs a few pointer copies; a node pays only for the columns it changes. The usual start of a cook is `let mut geo = (*c.geometry("in")?).clone();`.
- **Groups** are `i32` attributes named `group:<name>` holding 0 or 1. Use `Geometry::group` and `group_mut`.
- **Packed instances** (`geometry.instances`) place shared prototypes (`Arc<Geometry>`) many times, with a `Mat4` and attributes per instance. A forest of 100,000 trees stores a few trees and 100,000 transforms. Prototypes may hold instances themselves.
- **Materials** travel with geometry: `geometry.materials` maps a name to a `Material`, and the prim attribute `material` selects one. So an asset is self-contained.

Main operations: `add_points`, `add_polygon`, `add_polyline`, `merge`, `transform`, `bounds`, `compute_normals`, `triangulate`, `validate`, and for consumers:

- `flatten()` resolves nested instancing into distinct meshes and a flat list of placements (`FlatScene`). Renderers build one bottom-level structure per mesh and one top-level structure over placements.
- `tri_mesh()` gives indexed triangles with normals, optional `uv` and `Cd`, and a material index per triangle (`TriMesh`).
- `realize()` bakes instances into real geometry, for export and tests.

### Attribute names

Use these names and types. A consumer may rely on them; anything else is yours to define, in `snake_case`.

| Name | Type | Class | Meaning |
| --- | --- | --- | --- |
| `P` | vec3 | point | Position. Always present. |
| `N` | vec3 | point, vertex | Unit normal. Vertex wins over point. Missing normals are computed smooth. |
| `uv` | vec2 | vertex, point | Texture coordinate. |
| `Cd` | vec3 | point, vertex, prim, instance | Linear colour. On instances it is a tint multiplied down the instance tree. Fill value 1. |
| `Alpha` | f32 | point, prim | Coverage. Fill value 1. |
| `pscale` | f32 | point | Uniform scale of a copy, or radius of a swept curve. Fill value 1. |
| `scale` | vec3 | point | Per-axis scale of a copy. Fill value 1. |
| `orient` | vec4 | point | Rotation of a copy as a quaternion (x, y, z, w). Fill value identity. |
| `id` | i32 | point, instance | Stable identity. Randomness is keyed on it, so it survives reordering. |
| `variant` | i32 | point, instance | Which prototype a copy uses. |
| `material` | string | prim | Name in `geometry.materials`. Empty is the default material. |
| `v` | vec3 | point, instance | Velocity in metres per second. On points it is in the geometry's own space; on an instance it is in the space the instance is placed in (its parent's). See "Motion" below. |
| `w` | vec3 | instance | Angular velocity in radians per second: the axis is the vector's direction (right-handed), in the parent's space, and the pivot is the instance's origin (the translation of its transform). |
| `age`, `life` | f32 | point | Seconds a particle has lived, and will live. |
| `width` | f32 | point | Width of a ribbon or path at a curve point, in metres. |
| `bone_index`, `bone_weight` | vec4 | point | Skinning: four joint indices (whole numbers) and weights. |
| `group:<name>` | i32 | any | Group membership, 0 or 1. |

### Motion

Anything that moves says so with velocities, and the renderers turn them into true 3D motion blur (and the `motion` image). There are no second transforms or second point lists: a node that knows where something is at `$T` writes how fast it is moving at `$T`.

- **Deforming geometry**: point attribute `v` (vec3, metres per second, object space). A vertex is at `P + v * t` during the shutter, `t` seconds after the frame time. Use it for skinned characters, cloth, water, and a branch bending in wind.
- **Moving instances**: instance attributes `v` (vec3, metres per second) and `w` (vec3, radians per second), both in the parent's space. During the shutter the instance's transform `M` becomes `translate(v * t) * rotate_about(origin of M, axis w, angle |w| * t) * M`. Either may be absent. A leaf that flutters has `w`; a car has `v`; a thrown club has both.
- **Nesting composes.** Each level's `v` and `w` are in its parent's space, so leaves on a twig on a branch on a tree each carry only their own motion relative to what they hang from, and the renderer adds them up down the instance tree, per ray, at that ray's time. A prototype shared by many instances may itself contain moving instances and deforming points.
- **Shutter.** The shutter opens at the frame time and stays open `shutter` seconds (`RenderSettings::shutter`; a 180 degree shutter at 24 fps is 1/48 s). Velocities are taken as constant over it, so keep `|w| * shutter` under about a radian.
- Static things cost nothing: without `v` and `w`, or with the shutter at 0, no motion data is built.

When geometries are merged and one side lacks an attribute, the missing values are filled with zero, except for the fill values above.

`copy_to_points` keeps copies upright unless told otherwise: it uses `orient` if present, or tilts +Y to `N` only when `align_to_normal` is on. (This differs from Houdini on purpose: scattering trees on a slope should not lay them down.)

### Field, HeightField, Volume

- `Field` is a 2D scalar grid over the ground: a `Grid` (`nx`, `nz`, the `min` corner in x and z, square `cell` size) and samples. `Grid::square(span, n)` is the legacy layout, centred on the origin. `linear(x, z)` is a bilinear read; `cubic(x, z)` is the smooth cubic B-spline of `legacy/src/engine/geo.js`. Both clamp at the edges. `Field::sdf_polygons` and `Field::sdf_polylines` make signed distance fields, negative inside.
- `HeightField` is named `Field` layers on one grid. The layer `height` is the terrain in metres; other layers are masks (`water`, `sand`, `flow`).
- `Volume` is a dense 3D scalar grid with trilinear `sample`, zero outside.

### Noise and random numbers

- `Rng` is PCG32. `hash::rand01(seed, index)` is a stateless random number per element; prefer it whenever elements are independent, so results do not depend on order or count.
- `noise` has `value2/3` (0..1), `perlin2/3` and `simplex2` (about -1..1), `worley2/3` (distance, 0..about 1), `curl2/3` and `fbm`. `NoiseSpec` is the serialisable recipe (kind, seed, frequency, octaves, ridged) that nodes, materials and renderers share; `NoiseSpec::sample` is always in about 0..1.

### Material

`Material` is a principled surface: `base_color`, `roughness`, `metallic`, `transmission`, `ior`, `emission`, `subsurface` (light through thin surfaces such as leaves), `alpha`, `double_sided`, optional image textures, and an optional procedural `pattern`.

A `Pattern` is a mask in 0..1 over 3D space: `noise`, `bricks`, `wood`, `grain`, `checker` or `stripes` (parallel bands across a direction; the `material` node also offers it as `boards`, wide bands with narrow grooves). A `PatternLayer` says what the mask blends towards (a colour, a roughness, a bump height) and whether it is evaluated in object or world space. `Material::sample(object_position, world_position)` returns the base colour, roughness and bump height at a point. The CPU renderer calls it; the GPU renderer ports `Pattern::eval` to WGSL and must match it. To add a pattern, add the variant, its `eval` arm and a test in `material.rs`, then tell the renderer owners.

Material names are global in a scene. Prefix them with the asset or place: `rock/boulder`, `pebble-flat/sand`. Two different materials under one name is an error when the scene is built. If an asset's parameters change its material, put the varying part in the name, or vary the instance tint `Cd` instead.

### Scene

`Scene` is what a place cooks to and what renderers consume: `root` (geometry, usually mostly instances), `materials` (collected from the whole instance tree), `lights`, `environment` (`sun`, `sky`, `sky_intensity`, `fog`, `clouds`, `exposure`), `volumes`, `water` surfaces, `cameras` and `routes`. Cameras are also the named views: each has a name, a pose, `fov`, `fstop` (0 is a pinhole) and `focus`. A `Route` is a named camera path; `wurld_anim::rail::sample_route` turns it into a camera at a time.

### Rig data

`Skeleton`, `Joint`, `Pose`, `Trs`, `Clip` and `Track` are plain data in `wurld_core::rig`. They live in core so graph values can carry them without `wurld-graph` depending on `wurld-anim`. The algorithms are in `wurld-anim`.

## Graphs (`wurld-graph`)

### Values on wires

`Value` is one of `Geometry`, `Field`, `HeightField`, `Volume`, `Scene`, `Material`, `Skeleton`, `Clip`, `Number`, `Vec3` or `String`. The large ones are `Arc`s. A node has named inputs and exactly one output. A node that needs several results returns one geometry with attributes or groups, or a `HeightField` with layers.

### The file format

A graph is a JSON file. It is the compiled form: most library files are written by hand in it, new ones are written as a script beside it (see "Scripts"), and either way this is what the evaluator, the pipeline and the browser read. Nodes are a map from name to node, kept sorted, so files diff well. `Graph::from_json` rejects unknown fields, so a typo is an error with a line number. Only parameters that differ from the defaults are written.

```json
{
  "wurld": 1,
  "kind": "asset",
  "meta": { "id": "prop/crate", "name": "Crate", "category": "prop", "tags": ["wood"], "licence": "CC0-1.0" },
  "params": [{ "name": "size", "type": "float", "default": 1, "min": 0.2, "max": 3, "doc": "Edge length in metres." }],
  "nodes": {
    "body": { "type": "box", "params": { "size": "=ch(\"../size\")", "centre": [0, "=ch(\"../size\") / 2", 0] } },
    "out": { "type": "null", "inputs": { "in": "body" }, "note": "Optional note for readers.", "ui": [200, 0] }
  },
  "output": "out"
}
```

- `kind` is `graph`, `asset` or `place`.
- `inputs` on a node maps an input name to a node name, or to a list of names for a multi input.
- A parameter is a number, a boolean, a string, a list of three numbers, or an **expression**: a string that starts with `=`. Each component of a list may be an expression.
- `params` on the graph are its promoted parameters. Types are `float`, `int`, `bool`, `vec3`, `color`, `string`, `enum` (with `choices`) and `code`. `min` and `max` are slider ranges and are not enforced.
- `output` is the node whose value is the graph's result. `display` optionally names the node an editor shows.

### Expressions

Parameters and `wrangle` code share one small language. Values are numbers (f64), 3-vectors and strings.

- Operators: `+ - * / %`, `^` (power), comparisons, `&& || !`, and `a ? b : c`. `.x .y .z` take a component.
- `$F` (frame), `$T` (seconds), `$FPS`, `$SEED` (world seed), and loop variables such as `$ITER`.
- `ch("path")` reads another parameter, already evaluated: `ch("name")` is a parameter of the same node, `ch("../node/name")` of a sibling node, and `ch("../name")` of the graph itself. Inside an asset that is a promoted parameter; in a top-level graph it is a graph parameter, which `wurld cook --set` and stories override.
- Functions: `sin cos tan asin acos atan atan2 sqrt abs floor ceil round fract sign exp log pow rad deg min max clamp lerp smoothstep fit if vec3 length distance dot cross normalize noise fbm rand`, and the constants `PI` and `TAU`.
- In code (a `code` parameter, run per element by a node such as `wrangle`), `@name` reads and writes an attribute: `@P.y += noise(@P * 0.3) * 2; @Cd = vec3(1, 0, 0);`. Statements are assignments separated by `;`. A plain name is a local variable. `@elemnum` is the element index and `@numelem` the count. A new attribute takes its type from a prefix (`f@`, `i@`, `v@`, `s@`) or from the first value assigned. vec4 attributes cannot be read or written in code yet.

For runs of 128 or more elements, numeric code with known types can compile into a short list of scalar operations once per run. Vector components occupy separate registers. Conditional branches and logical operators still skip unneeded expressions. Programs with strings, mixed branch types or unsupported operations use the general evaluator. The `group` and `blast` nodes can pass primitive centres and normals straight to the evaluator. An empty `blast` predicate skips their construction.

Any node can run code over attributes: declare a `ParamDef::code` parameter and call `c.program("name").run(geo.attribs_mut(class))`.

### Assets

An asset is a graph file with a header, used as a node in other graphs with the type `asset:<id>`. It is the HDA idea.

- The id is `<category>/<name>` and the file is `library/assets/<category>/<name>.json`.
- The header (`meta`) has `id`, `name`, `category`, `tags`, `licence` (SPDX), `author`, `source`, `description`, `preview.camera` and a `bounds` hint. The library test requires name, licence and description, and checks the bounds hint against the cooked geometry.
- The asset's `params` are the parameters of the node that instances it. Nodes inside read them with `ch("../name")`.
- An asset may declare `inputs`. Inside, an `input` node with `"params": { "name": "curve" }` yields what is wired to that input. Wire the `input` node's own `default` input to stand-in geometry so the asset also cooks on its own.
- Assets are found through the `AssetResolver` trait: `FsResolver` reads a library folder natively, `MemoryResolver` holds them in memory for wasm and tests.
- `wurld_graph::read_graph_file(path)` reads any graph file. When a script loader is installed (`set_script_loader`; `wurld_script::install()` does it, and the CLI calls that), a `.js` file, or a `.js` beside the `.json` asked for, is evaluated instead of reading the JSON, so `asset:` references always see the script's current graph. `FsResolver` reads through it and lists `.js` files too. Without a loader (wasm, the pipeline's own tests) the compiled JSON is read.

### Evaluation

`Evaluator::cook(&graph, &CookContext)` works in two phases.

1. **Plan.** Walk from the output, resolve every parameter, and give each node a content hash of its type name, its `version`, the world seed, its resolved parameters and the hashes of its inputs. Nothing cooks. Every structural error is found here: unknown node types, bad wires, type mismatches, bad expressions and cycles. `Evaluator::check` and `wurld check` stop after this phase.
2. **Execute.** Cook the nodes whose hash is not in the cache, level by level. Nodes in a level do not depend on each other, so with the `parallel` feature they cook on rayon. Without it (wasm) they cook in order. Results are the same either way.

What follows from hashing resolved values:

- **Laziness.** Only nodes that the output depends on are planned or cooked.
- **Time.** A node whose parameters do not change with `$F` keeps its hash across frames and is not recooked. Nothing has to be declared. Only a node that reads the frame directly with `c.frame()` or `c.time()` must be declared `.time_dependent()`.
- **Sharing.** Two nodes with the same type, parameters and inputs are one result, also across assets and loop iterations.
- **Loops.** `foreach` cooks its `body` input once per iteration with `$ITER` and `$NITER` set. Anything upstream may use them, including the parameters of an asset node, which is how an asset varies per copy. Iterations that come out equal are cooked once. `"mode": "pack"` returns one packed instance per iteration, which `copy_to_points` treats as variants. To write another loop node, use `NodeDef::stamped`.
- **Simulations.** A `.feedback()` node receives its own result one frame earlier (`c.previous()`, and private state through `c.state()` and `c.set_state()`), back to its `start_frame` parameter. The chain is planned like any other dependency and every frame is cached, so playing forward costs one step per frame, and jumping to a frame gives the same result as playing to it. See the top of `wurld-fx/src/lib.rs` for the rules.
- **Cache.** Results stay in the evaluator between cooks and are dropped after `keep_generations` cooks without use (4 by default).

Errors name the node by path and the parameter: ``node `forest/trunk`, parameter `radius`: expected a value (at column 4)``. A node inside an asset has the asset node's name as a prefix; inside a loop it also shows the iteration, as in `boulder/lumps [ITER=2, NITER=5]`. `CookStats` lists each node that cooked, with its time and a one-line summary of what it made.

## Scripts (`wurld-script`)

A graph is written as code. A script is an ES module whose default export is a graph; evaluating it gives exactly the `Graph` a JSON file would. `library/places/pebble-flat/place.js` is the complete example; its heart:

```js
import { $ITER, asset, expr, grid, material, params, place } from "wurld"

const p = params({
  hour: { default: 8, min: 0, max: 24, doc: "Local hour of day." },
  stones: { type: "int", default: 400, min: 0, max: 20000, doc: "Number of boulders." },
})
export const sand = material({ name: "pebble-flat/sand", base_color: [0.62, 0.55, 0.42], roughness: 0.95 })
export const ground = grid({ size: [80, 0, 80], columns: 80, rows: 80 })
  .noiseDisplace({ amplitude: 0.6, frequency: 0.06, direction: "up", seed: 3 })
  .materialAssign({ material: sand })
export const variants = asset("rock/boulder", { seed: $ITER }).foreach({ count: 5, mode: "pack" })
export const spots = ground.scatter({ count: p.stones, seed: 7 })
export const stones = variants.copyToPoints({ points: spots, random_yaw: true })

export default place({
  id: "pebble-flat", name: "Pebble Flat", licence: "CC0-1.0", source: "Invented.", description: "…",
  params: p,
  scene: [ground, stones],
  environment: { sun_elevation: expr`max(2, 62 - abs(${p.hour} - 12) * 9)` },
  cameras: { high: { position: [0, 30, 40], target: [0, 0, 0] } },
})
```

**The script is the source; the `.json` beside it is its compiled graph, and both are checked in.** `wurld build` compiles (every script in the library, or the files named); `wurld build --check` fails when a compiled file is stale, as does `cargo test -p wurld-script --test library`. Every CLI command that takes a graph file takes the `.js` or the `.json` and evaluates the script when there is one; `wurld make` compiles a production's scripts and the library's before it plans. The pipeline, `wurld-nodes`' library test and the studio's library index read the JSON and need no JavaScript engine.

### The script library

`wurld.js` is one module: a hand-written runtime (`crates/wurld-script/js/runtime.js`), the node catalogue, and one function per node type, generated from the registry. `wurld.d.ts` describes it for editors, with each parameter's documentation, default, range, choices and units (units are read from the documentation text). Both are checked in under `crates/wurld-script/js/`, as is the Rust builder's `src/nodes.rs`; `wurld script-api` regenerates all three and `cargo test -p wurld-script --test generated` fails when they are stale (`WURLD_BLESS=1` rewrites them). **After adding or changing a node, run `wurld script-api`.**

- **Nodes.** A node type `copy_to_points` is the function `copyToPoints`; parameters keep their catalogue names (`random_yaw`). Arguments are the inputs in order, then an object of parameters; an input may also be named in that object (`characterOnPath({ skeleton: bones, path })`). `node("type", …)` reaches any type by name, and `asset("rock/boulder", { seed: 3 })` instances a library asset.
- **Chains.** `a.transform({…})` is `transform(a, {…})`: the node becomes the first input. Further nodes given to a chain call join a trailing multi input (`a.merge(b, c)`).
- **Names.** A node is named by `.as("name")`, else by the name it is exported under in the entry module, else by its type (`grid`, `grid_2`; an asset by the last part of its id). Exported nodes are kept even if the output does not read them. `.note("…")`, `.ui(x, y)` and `.set(name, value)` do what the file format's fields do.
- **Parameters and expressions.** `params({...})` declares the graph's own parameters and returns a reference to each; a reference used as a value writes `=ch("../name")`. The tag `expr` writes an expression, with references and other expressions spliced in. `$F $T $FPS $SEED $ITER $NITER` and `ch(path)` are expressions. A JavaScript number is a constant computed when the script runs; an expression is computed at each cook.
- **Graphs.** `place({...})`, `asset({...})` and `graph({...})` take the header fields (`id`, `name`, `licence`, `source`, …), `params`, and `output`. A place's `scene` is a scene node, or a list of geometry to give `scene_output` with `environment` as its parameters; `cameras` and `routes` add `scene_camera` and `scene_route` nodes by name; `stories` and `survey` fill the `place` block.
- **Plain JavaScript.** Loops, functions, conditionals and modules work as usual: `import { tower } from "./parts/tower.js"` reads a file beside the script, and nothing above the script's root (the library, or the script's own folder).

### Determinism in scripts

A script has no files, network, clock or random numbers: `Date`, `performance`, `Math.random`, `fetch`, timers and the like are removed (`js/harden.js`), and using one is an error on its line. `random(seed)` and `rand(seed, index)` are seeded generators. Every `Math` function that a platform may round differently (`sin`, `pow`, `exp`, `hypot`, …) is replaced by the host's `libm` function, the same code natively and in wasm (`wurld_script::math`), and the `**` operator is refused with a pointer to `Math.pow`, because it cannot be replaced. A script that loops more than 20 million times or recurses deeper than 2,000 calls is stopped natively; in the studio it is stopped after 4 seconds.

So the same script gives the same graph everywhere. `graph_hash` (16 hex digits over the canonical JSON; `wurld hash file`) is the proof: `crates/wurld-script/tests/hashes.json` pins the hash of every library script and of a script that exercises the maths, the native test checks them, and `web/test/parity.mjs` (part of `npm test`) evaluates the same files in Node through the browser host and the wasm maths and checks the same numbers. The smoke test checks one again in Chromium.

### Hosts

| Host | Engine | Where |
| --- | --- | --- |
| Native | [Boa](https://boajs.dev) 0.22: pure Rust, Unlicense or MIT, behind the crate feature `js` (off for wasm) | `src/js.rs`: `compile_file(path)`, `compile_source(name, source, read)` |
| Browser, Node | the platform's own engine, running the same `wurld.js` | `js/host.js`: `new ScriptHost({ wurld, harden, math })`, `run(entry, read)` |

Both call three functions of the runtime: `__lint(source)`, `__compile(namespace)`, which returns the graph and the script line that made each node, and `__where(error)`. An error names the script, the line and the node: `place.js:33:27: scatter: unknown parameter `cont`; did you mean `count`?`. Lines come from `Error().stack`, which both engines write the same way. `Compiled::locate` maps a later `GraphError` (a bad wire, an expression that fails to cook) from its node back to the line, and `wurld check` and `wurld cook` print it.

### From Rust

The same graphs from Rust, typed: every node type is a method that returns a builder with one method per parameter and input, and `Chain` gives every builder the methods that wire it into the next node.

```rust
let s = Script::place("flat");
let stones = s.param(ParamDef::int("stones", 40));
let ground = s.grid().size([80, 0, 80]).columns(8).noise_displace().amplitude(0.6).named("ground");
let spots = ground.scatter().count(&stones).seed(7);
let copies = s.asset_node("rock/boulder").set("seed", expr("$ITER")).foreach().count(5).copy_to_points().points(&spots);
let graph = s.finish(&s.scene_output().geometry([ground.as_ref(), copies.as_ref()]))?;
```

Nodes the output does not read are left out unless `keep` names them. A test builds one place both ways and compares the graphs.

### From JSON to script

`wurld to-js file.json` (`wurld_script::to_js`) writes the script that makes a graph: parameters first, nodes in dependency order with chains where a node has one reader, `ch("../name")` turned back into references, notes and positions kept. `cargo test -p wurld-script --test library` converts every graph in `library/`, evaluates the script and requires an equal graph and hash. The studio uses it to open JSON files as code.

### Known limits

- The compiled JSON must be checked in beside a library script: the pipeline, the library tests of other crates and the browser index read it. A script with no JSON works in the CLI only.
- `**` is refused rather than made deterministic. There are no noise functions in scripts; noise belongs in nodes and expressions.
- In a browser a syntax error has no line from the engine; the studio takes it from its editor's parser. `web/test/parity.mjs` therefore checks the line of thrown errors only.
- The Rust builder has no counterpart of `place({ scene: [...], cameras })`: write `scene_output` and `scene_camera` yourself.

## Adding a node

A node is one `NodeDef` expression in a module's `register` function. The schema and the cook function sit together, and nothing else needs to change.

```rust
registry.add(
    NodeDef::new("bend", "modify", "Bends geometry around the Z axis.")
        .input("in", ValueType::Geometry)
        .param(ParamDef::float("angle", 45.0).range(-180.0, 180.0).doc("Degrees of bend per metre of height."))
        .param(ParamDef::int("seed", 0).doc("Changes the wobble."))
        .cook(|c| {
            let mut geo = (*c.geometry("in")?).clone();
            let angle = c.f32("angle").to_radians();
            for p in geo.positions_mut() {
                // ...
            }
            Ok(geo.into())
        }),
);
```

- Inputs: `.input`, `.optional_input`, `.multi_input`. The output is geometry unless you call `.output(ValueType::…)`.
- Parameters: `ParamDef::float`, `int`, `bool`, `vec3`, `color`, `string`, `choice`, `code`, each with `.doc(…)` and optionally `.range(…)`. Read them with `c.f32`, `c.i32`, `c.usize`, `c.bool`, `c.vec3`, `c.str`, `c.program`. These getters panic if the schema has no such parameter, so a mismatch shows up in the node's first test.
- Read inputs with `c.geometry("in")?`, `c.get::<Arc<Material>>("material")?`, `c.opt::<T>(…)?` and `c.all::<T>(…)?`.
- Return `Err("message".into())` or use `?` on any error. The evaluator adds the node's path.
- For randomness, take a `seed` parameter and call `c.seed("seed")`, which mixes in the world seed.
- Bump `.version(n)` when a node's results change.
- Every node has a test. `wurld_nodes::testing::cook_geometry(r#"{ "out": { "type": "bend", … } }"#)` cooks a small graph and validates every geometry on the way. Test the shape of the result (counts, bounds, facing) rather than exact floats.
- Every node and every parameter has a doc line; a test in `wurld-nodes` enforces it. The docs are what `wurld nodes` and editors show.

Names are `snake_case` and unique across the library. The built-in nodes are `null`, `input` and `foreach`. The library has `box`, `grid`, `line`, `sweep`, `transform`, `merge`, `noise_displace`, `scatter`, `copy_to_points`, `material`, `material_assign`, `scene_output` and `wrangle`. Run `wurld nodes` for the list and `wurld nodes <word>` for inputs and parameters.

## Writing an asset

`wurld new asset rock/boulder` writes a starter script, `boulder.js`, and its compiled `boulder.json`. Write the script (see "Scripts"); `wurld build` or any command given the file recompiles it. The complete example is `library/assets/rock/boulder.js`, and `boulder.json` beside it is what it compiles to: a subdivided box is pushed onto a sphere by a `wrangle`, squashed, displaced by noise and given a procedural stone material. Its header and parameters look like this:

```json
{
  "wurld": 1,
  "kind": "asset",
  "meta": {
    "id": "rock/boulder",
    "name": "Boulder",
    "category": "rock",
    "tags": ["rock", "stone", "natural", "ground cover"],
    "licence": "CC0-1.0",
    "author": "WURLD",
    "source": "Procedural: a rounded block, squashed and displaced by noise.",
    "description": "A weathered boulder that sits slightly sunk into the ground.",
    "preview": { "camera": { "name": "preview", "position": [2.2, 1.3, 2.6], "target": [0, 0.3, 0], "fov": 35 } },
    "bounds": { "min": [-0.65, -0.2, -0.65], "max": [0.65, 0.65, 0.65] }
  },
  "params": [
    { "name": "size", "type": "float", "default": 1, "min": 0.1, "max": 10, "doc": "Width in metres." },
    { "name": "seed", "type": "int", "default": 0, "doc": "Changes the shape." }
  ],
  "nodes": {
    "block": { "type": "box", "params": { "divisions": 6 } },
    "round": { "type": "wrangle", "inputs": { "in": "block" }, "params": { "code": "@P = normalize(@P) * ch(\"../size\") * 0.5;" } },
    "lumps": { "type": "noise_displace", "inputs": { "in": "round" }, "params": { "amplitude": "=ch(\"../size\") * 0.18", "seed": "=ch(\"../seed\")" } },
    "stone": { "type": "material", "params": { "name": "rock/boulder", "base_color": [0.42, 0.4, 0.37], "pattern": "noise" } },
    "out": { "type": "material_assign", "inputs": { "in": "lumps", "material": "stone" } }
  },
  "output": "out"
}
```

Guidelines for assets:

- Build at real size, standing on the ground plane, with the origin at the base and +Y up.
- Promote the parameters a user would want (`size`, `seed`, a few shape controls) with honest ranges and docs. Always promote a `seed` if the asset has randomness.
- The output is geometry with materials assigned. Keep the triangle count modest: assets are instanced by the thousand.
- Use procedural materials. Reach for image textures only when a pattern cannot do the job.

### Asset authoring

Rules learned building the first forty assets (`library/assets/{plant,building,structure,vehicle,furniture,street,light,golf,prop,rock}`):

- **Materials whose settings come from parameters need hashed names.** Material names are global, so two cars of different colours must not both be `vehicle/car/paint`. End the name with `*` in a `material` or `surface` node (`vehicle/car/paint-*`) and the `*` becomes a hash of the settings. The generator nodes (`tree`, `building`, `fence`, ...) take a `materials` prefix and name their materials this way themselves.
- **`surface` is `material` plus `material_assign`** in one node, with an optional `group`. Most assets need nothing else.
- **Flat or smooth shading is decided by shared points.** A mesh without the vertex attribute `N` shades smooth across faces that share points. Primitives such as `box` share points, so end a hard-surface asset with `normals` (crease 40 is a good default); it keeps round parts round and makes corners hard. The building and plant nodes already shade correctly. Run `fuse` before `bevel`, `subdivide` or `smooth` on parts whose faces do not share points.
- **Parts by group.** Generator nodes put each part in a primitive group (`wall`, `frame`, `glass`, `door`, `roof`, `voussoir`, `road`, ...) so `blast`, `surface` and `extrude` can pick them out. `group` with `where` code selects faces by position and normal: the car's roof and pillars are faces of its cabin picked this way.
- **Plants carry `flex`**, a point attribute from 0 at the anchored base to 1 at leaf tips, and instance their leaves, sprays and fronds, so a large tree stores far fewer triangles than it draws. Every plant asset promotes `lod`; use 2 or 3 for anything scattered beyond the foreground (the grown trees go to 3, a few thousand polygons; palms and herbs stop at 2). Grown trees cost a growth simulation per distinct `seed`, `age` and `height`, whatever the `lod`, so scatter a handful of variants, not one per tree. See "Plants and wind".
- **Loft in triangles where a section changes quickly.** A quad between two unlike cross-sections twists, and a twisted quad has no one normal: `normals` then shades alternate halves black. The `car` node lofts its body in triangles, rounds each section with a spline whose tangents are limited to the shorter span beside them, and closes nose and tail in a quarter round.
- **Glass in buildings is an opaque dark gloss**, not transmission: there is no interior behind it, and it renders fast and without noise.
- **Curved inputs.** `fence` and `railing` follow a wired polyline, with posts at its corners and at even spacing between them. An asset can pass this through with an `input` node whose `default` is a straight `line`, as `structure/timber-fence` does.
- **Look at it.** `wurld thumbs <filter> -o /tmp/thumbs` renders each asset in the studio in a few seconds. An asset is done when a stranger can name it from the thumbnail.

## Plants and wind

Everything here lives in `crates/wurld-nodes/src/plant/` and `library/assets/plant/`.

### Grown trees (`tree_grow`)

`tree_grow` simulates a tree year by year (`grow.rs`, after Palubicki et al. 2009): buds measure light in a voxel shade grid that every leafy shoot darkens beneath itself; vigour flows from the roots towards the best-lit buds with apical dominance; shoots bend to gravity and open sky; shaded or unprofitable branches are shed and may leave dead stubs; wood thickens each year by the pipe model and never thins; limbs sag under their load. The same `seed` at a greater `age` is the same tree, older, so `age` 5, 15, 40 and 120 are four stages of one individual. A species' leaf colour is the leaf's reflectance (a green leaf measures about 0.05 in red and blue and 0.10 to 0.15 in green): the leaf material's base colour is that colour over `1 - subsurface`, since the surface shares its base between what it turns back and what it lets through (0.5 for broad leaves, tinted 0.85, 1, 0.3; 0.15 for needles).

| Parameter | Meaning |
|---|---|
| `species` | A preset from `species.rs`: `english-oak`, `silver-birch`, `plane`, `scots-pine`, `spruce`, `eucalyptus`, `camphor`, `fig`, `poinciana`, `willow`, `rainforest-tree`, `shrub`, `sapling` |
| `age` | Years. Cost grows with the number of shoots: a 40-year broadleaf is 100k to 300k internodes |
| `height` | Metres at this age; 0 lets the species decide. Assets promote it so places keep choosing sizes |
| `vigor`, `crowding`, `gnarl`, `lean` | Site quality; neighbours on all sides (tall, bare below); how much limbs wander; trunk lean |
| `foliage` | Fraction of the leaves kept; 0 is a winter tree |
| `lod` | 0 hero (bark relief, every twig, every leaf), 1 mid, 2 far (small twigs dropped, about a third of the leaf clusters, enlarged), 3 distant (a few thousand polygons). All four share one skeleton, silhouette and colour |
| `detail` | Fineness of the bark mesh at `lod` 0 |

A species is data: growth curve (`max_height`, `rate`, `shape`), internode length, apical dominance on trunk and branches and the age it declines, branch angle, whorls, tropisms, weeping, shedding thresholds, clear bole, `clump` (pockets of poor light, a few metres across, that break the crown into separate masses with sky between instead of an even shell), pipe exponent, flare and buttress, stiffness, a `LeafSpec` (outline, size, petiole, leaves per node, droop, curl, years held, sun and shade colours) and a `BarkSpec` (fissured, plated, scaly, papery, patchy, smooth or ridged; two colours, depth, scale, and the radius at which bark matures). To add a species, add a name to `NAMES` and an arm to `Species::named` that overrides the oak.

The mesh (`skin.rs`): one continuous tube per limb, built in parallel in a fixed order; a child starts narrow inside its parent and swells into a collar; the trunk runs into the ground through a lobed root flare (fins for a buttress) with surface roots; bark is displaced geometry where the mesh is fine enough and colour from point `Cd` everywhere (`bark.rs`). Leaves are instanced clusters, a few prototypes per tree, one per leafy internode, tinted and sized by the light they grew in (`leaves.rs`: lobed, ovate, toothed, palmate, lance, sickle, glossy, feather, needle, bristle). Detail attributes report what was made: `tree_species`, `tree_nodes`, `tree_wood_triangles`, `tree_leaf_triangles`, `tree_leaf_clusters`, `tree_height`, `tree_trunk_radius`.

Poincianas grow pairs of pinnae. Separate seed-driven clusters carry five-petalled flowers, with a pale standard petal above the red ones. Teven keeps the hand-placed tree at least at level 1 on the usual level 2 setting. See [NSW Flora Online](https://plantnet.rbgsyd.nsw.gov.au/cgi-bin/NSWfl.pl?lvl=sp&name=Delonix~regia&page=nswfl) for the leaf and flower structure. Growth reuses the pipe powers and corner weights within a step and updates contiguous ranges of the light grid, preserving the order of the sums.

The older `tree` node (a crown outline filled with branches) still works and is cheap; `plant/bangalow-palm`, `plant/fan-palm`, `plant/fern` and the small herbs use `palm`, `frond`, `grass_tuft`, `reed` and `flower` as before. The tree assets (`plant/gum`, `camphor`, `fig`, `rainforest-tree`, `poinciana`, `pine`, `shrub`, and the new `english-oak`, `silver-birch`, `plane`, `scots-pine`, `spruce`, `eucalyptus`, `willow`) all use `tree_grow` and promote `age`, `height`, `seed` and `lod`.

### The wind rig

`tree_grow` writes a rig that `wind` reads. It is stored in the geometry so it survives caching and files:

| Name | Class | Meaning |
|---|---|---|
| `wind_joint` | point (i32) | The joint a mesh point rides. On a joint's own two points, its parent joint (-1 for the trunk) |
| `flex` | point | Where along its joint a point sits, 0 at the pivot to 1 at the tip. On a joint's base point, where it attaches along its parent |
| `wind_data` | point (vec3) | On joint points: natural frequency in Hz, compliance (radians per unit of wind load), phase |
| `wind_first`, `wind_joints` | detail (i32) | Index of the first joint point, and the number of joints. Each joint is two loose points, pivot then tip, after the mesh points |
| `wind_joint`, `flex` | instance | The joint and position a leaf cluster rides |

Joint indices are absolute point numbers, so apply `wind` to a tree before merging it with other geometry, or pack it (instances keep their own numbering).

### Wind (`wind`)

`wind` is a function of time: any frame is evaluated directly, with no simulation state, so shots can be rendered out of order and in parallel. `speed` (m/s), `direction` (compass bearing the wind blows towards; 90 is +X), `gustiness` and `turbulence` are each a number or keys written `seconds:value` (`"0:3 5:16"`), which is how a story or place keys a storm: wire or set those strings per shot. A gust field travels downwind at the mean speed (`gust_size` metres between gusts), so a wave of bending crosses a meadow or a forest.

- **Rigged trees** bend joint by joint down the hierarchy: trunk, limb, branch, twig. Each joint is a cantilever with its own natural frequency (`400 * sqrt(stiffness) * r / L^2`, clamped to 0.22 to 9 Hz), compliance from its slenderness, phase, and a lag in the wind it feels; deflection saturates rather than folding. Leaf clusters ride their joint and flutter.
- **Loose plants** (anything with point `flex` and no rig) bend by `flex`.
- **Packed copies** lean about their own base with the gust passing over them. Copies of a rigged tree share `variants` bent versions of each prototype (per direction bin), out of step with each other, so a forest costs a handful of tree bends per frame.
- **Velocities**: with `shutter` above 0 (default 1/48 s) the node writes point `v`, and instance `v` and `w`, by differencing the pose one shutter later, so `P + v * shutter` is exactly the next pose. Render with `--shutter` for motion blur; see "Motion".

Places promote the wind: Fernwater and Teven have `wind`, `wind_direction` and `gustiness` (strings, so they take keys), wired to a `wind` node on each scatter of trees, reeds, ferns and tussocks. A story shot keys a gust with `"params": { "wind": "0:4 0.8:13 2:9" }`.

`sway` in `wurld-anim` is the older, simpler node (one sine per point by `flex`); it still works on anything with `flex`, including grown trees, but knows nothing of the rig.

### Ground cover (`ground_cover`)

Builds a few life-size clumps of a `kind` and instances them over the wired `surface` (or a flat square of `size`): `turf` (mown, 3.5 cm, 42 clumps per square metre), `meadow` (0.42 m grass with seed heads; `flowers` is the fraction of wildflower clumps), `rough`, `wildflowers`, `litter` (fallen leaves and twigs), `moss`, `ferns`, `reeds` (1.2 m) and `forest_floor` (a mix). `density` scales the count, `patchiness` and `patch_size` leave bare ground between patches, `mask` names a 0 to 1 point attribute on the surface that thins the cover (paint fairways, paths, shade), `tint` multiplies the colours, `lod` 0 to 3 swaps to fewer, wider blades, and `limit` caps the count. Slopes steeper than about 60 degrees stay bare. Clumps carry `flex`, so wiring the result through `wind` leans every copy with the passing gust and writes `v` and `w`. A hectare of meadow is about 90 000 placements of a dozen prototypes.

Turf uses area-weighted sampling and a stratified scatter within clumps. The optional float point attribute `cover_height` on the surface multiplies the local height independently of density. It interpolates across triangles, defaults to 1 and skips a clump at zero. Teven tapers both height and density through the edge of each detailed patch. The grass changes from dark roots to sunlit tips. Turf and rough inherit local variation in the ground's point colour relative to its masked mean. The detail attribute `grass_blade_points` records the size of a single clump. The realtime renderer checks it against the point count before applying a staggered, height-dependent fade. A clump lowers its blades faster than it narrows its footprint. View and shadow draws use the same distance, independent of the triangle budget. Whole groups beyond that distance and the camera travel margin are skipped.

## Writing a place

A place is a graph whose output is a `Scene`. It lives at `library/places/<id>/place.json`, and its `meta.id` is the folder name. The optional `place` block names a legacy survey (`geo.json` beside `geo.bin`, read with `wurld_io::survey::read_survey`) and the story files shot in the place. New places are written as `place.js` beside it (see "Scripts", which shows this place as code); `place.json` is the compiled graph. The complete example is `library/places/pebble-flat/place.js`. The heart of its graph:

```json
"boulder": { "type": "asset:rock/boulder", "params": { "seed": "=$ITER" } },
"variants": { "type": "foreach", "inputs": { "body": "boulder" }, "params": { "count": 5, "mode": "pack" } },
"spots": { "type": "scatter", "inputs": { "surface": "ground" }, "params": { "count": "=ch(\"../stones\")", "seed": 7 } },
"sized": { "type": "wrangle", "inputs": { "in": "spots" }, "params": { "code": "r = rand(@id); @pscale = 0.25 + 1.6 * r * r * r;" } },
"stones": { "type": "copy_to_points", "inputs": { "geometry": "variants", "points": "sized" }, "params": { "random_yaw": true } },
"out": { "type": "scene_output", "inputs": { "geometry": ["ground", "stones"] }, "params": { "sun_elevation": "=max(2, 62 - abs(ch(\"../hour\") - 12) * 9)" } }
```

Five variants of the boulder asset are cooked once each, then instanced on scattered points. With 100,000 stones the cook takes about 0.1 s and still stores six meshes.

A place should promote `hour` (local hour, 0 to 24) and `weather` (an enum), because stories set them. `pebble-flat` shows both.

A town place is built from a street map and rules (`library/places/warrenview`). `streets` lays carriageways, kerbs and footpaths along road centrelines; `lot_buildings` stands a building on each footprint, choosing terrace, shop, house, flats, pub, warehouse or shed by size and street. Its front is the long edge that looks at a road, and of two such edges the one on the wider road; another long edge on a street makes it a corner, and a corner shop has a row of shopfronts and awnings on both. A front is on a shopping street when the widest road within 9 m of its kerb is at least `main_road` wide, since maps often draw a road's footpath as a line of its own. Where the map leaves open ground between a shop and the footpath, the shop paves it.

A measured building is a venue file read by `venue`, `venue_points`, `venue_lights` and `venue_terrain`: walls with openings, finishes written `#rrggbb|kind`, and named parts of operations (`library/places/warrenview/docs/venue-format.md`). Things it stands about (`put`) come out of `venue_points` by kind, for `copy_to_points` with a library asset.

## Terrain and water

The land nodes live in `wurld-nodes` under `terrain/`, `curve/`, `scatter/`, `water/` and `scene/`. `library/places/fernwater` (all from a seed) and `library/places/teven` (from a survey) use most of them.

**Heightfields.** `hf_create` makes a flat `HeightField`; every other `hf_*` node takes one and returns one. The ground is the layer `height`, in metres. Any other layer is a mask or a quantity on the same grid, named in lower snake case: `hf_noise` and `hf_wrangle` write any layer, `hf_mask_slope`, `hf_mask_altitude`, `hf_mask_curvature`, `hf_mask_shapes` and `hf_distance` write masks, `hf_erode` leaves `flow` and `sediment`, `hf_thermal` leaves `debris`, and `hf_carve` and `hf_flatten` can leave a mask of what they touched. Masks run from 0 to 1. A node with a `mask` parameter works only where that layer is non-zero. `hf_wrangle` runs code per cell with `@height`, each layer as `@name`, the cell centre `@P` and the indices `@ix`, `@iz`; assigning to a new `@name` makes a layer.

**Shapes on the ground.** Curves and outlines are ordinary polylines and polygons in x and z. Their y is ignored unless a parameter says otherwise. `curve` takes a literal (`"0 0, 10 0, 10 5"`, shapes separated by `;`, pasted JSON lists also work). A number attribute `width` on a curve's points or primitives gives its **full** width in metres. Half that value overrides `half_width` in `hf_carve`, `hf_mask_shapes`, `scatter_exclude` and `hf_drape`. Fill concave outlines with `curve_fill` before drawing. By default `sweep` follows polylines. With `outlines` enabled it also follows polygon boundaries. The closing span reuses the first ring with its own texture coordinates and no caps. The frame follows the tangent around the seam. When using parallel transport, residual twist is spread by arc length. Both `hf_carve` with `elevation` set to `downhill` and `water_river` force levels along the curve to fall monotonically, whichever way the curve was drawn. For `hf_mask_shapes`, a row sweep counts crossings using the polygon's even–odd rule. Only cells in an expanded band around each segment need the exact distance for the feather. Negative growth also keeps the inner band. A wrangle folds constant numeric subexpressions once after binding and keeps calls with up to three arguments on the stack. Unchosen branches retain their lazy errors.

**Surfaces with crisp edges.** A heightfield's cells are too coarse for the edge of a bunker or a road. `hf_drape` fills outlines and turns open curves into ribbons twice `half_width` wide, sampled every `spacing` metres and lifted `offset` above the heightfield. Each shape gets its own material. For both closed outlines and open ribbons with positive offset and non-negative crown, the node checks the triangular ground between samples, including grid diagonals. It raises shared vertices only as needed to retain at least a quarter of the offset above the full-resolution terrain. A later wrangle may still lower the edges into the surrounding turf. Paint the same colours underneath to cover any gap where coarser clipmap rings begin. `points` writes hand-placed things as a table (`x z yaw variant pscale`), ready for `hf_project` and `copy_to_points`.

**Teven.** Explore runs the Three.js landscape builders in the browser. The Rust viewer and offline renderer read snapshots of those builders in the place graph. From `web/`, `npm run sync:teven` runs the same landscape, forest, turf and stone passes under Vite, using seed 1 and the high planting density. It updates the survey files, pond elevation and all 22 named camera positions, targets and vertical fields of view. It checks the order of species and variants and the set of structure layers. `npm run sync:teven -- --check` compares all outputs byte for byte without writing. After building, `node test/explore.mjs --only teven --survey` compares a live browser scene with the archive in the working tree, including every tree placement, grade sample, surface mask, channel vertex and shared camera. See the [place skill](../.agents/skills/wurld-place/SKILL.md#survey-sources-and-teven) for sources, footage, camera registration and checks on landmark accuracy.

The library reader supplies the five little-endian files to the same nodes on native and WASM. They describe the outputs of procedural builders. Rebuild them together when an input changes.

- `survey_grade` reads `terrain.bin` (WGD1). Each metre of the central 800 m square stores the finished elevation at the cell centre as a float and 15 byte layers. They are `fairway`, `semi`, `road`, `path`, `tee`, `green`, `collar`, `bunker`, `pond`, `mud`, `bed`, `lawn`, `mow_x`, `mow_z` and `canopy`. The mowing direction decodes to signed components. Each count of canopy height represents 0.2 m. The 2.29 m mowing passes follow the maintenance field and soften where the heading changes. The pasture palette continues across the edges of the course mesh. The two surrounding rings read the original `geo.json` and `geo.bin` through `survey_terrain` out to 4.8 km.
- `survey_channels` reads `channels.bin` (WCH1). Maguires Creek and the three side channels have their own smoothed centre lines, water levels and full widths. `water_river` keeps those levels with zero additional smoothing or depth adjustment. Its skirt extends 1.8 m under the creek banks and 2.05 m under the side channels.
- `survey_planting` reads `stands.bin` (WSP1). Each 32-byte record supplies a root position, height multiplier, yaw, width, tint and form index. The 134,835 plants include the surrounding forest and planted shrubs. `survey_tree_template` reads the 20 source forms and one seasonal graft from `trees.bin` (WTR1). The bridge poinciana carries its 291 summer flower clusters. The 13 shoot meshes remain instanced. `wurld cook` counts the resulting geometry from its prototype census, without expanding the forest into individual leaves.
- `survey_structure` reads `structures.bin` (WSM1). Thirteen independently compressed layers include buried root extensions in the central 534 m square, the two crossings, bank stones, rushes, creek detail, terraces, clubhouse, shop glazing, gate, wires, parked cars and 22 parked two-wheel and three-wheel golf trolleys. The exporter keeps the stationary bags in their original order, samples the triangles under the wheels and stand, and instances the separate bag, trim, club and chassis materials. The survey export carries the bridge mortar, arch exposure, drip and splash marks, moss and bank displacement in the original vertices. The rush prototypes retain the curve of the original strips, with their final lean supplied by each placement. The nursery beside the fourth keeps the planted rows as shaded, closed surfaces. The exporter instances folded shoots on the outer faces at a seeded density per square metre and leaves the dark shade cloth bare. Rebuilding the archive uses the prepared channel levels and the same two noise channels as the Three.js masonry. Both WTR1 and WSM1 store named records with a one-byte name length and a four-byte payload length. Quantised attributes, colour and material conversion bound the precision of the transfer.

The margin planting uses four instanced `flower` prototypes with shaped stems, petals and seed heads. The `m_blooms` mask locates possible clumps. After projecting the points onto the terrain, the graph samples the surface layers again at each root to keep the plants clear of the playing surfaces, paths, roads, beds, mud, bunkers and water.

`web/scripts/teven-actors.mjs` transfers the 27 playing and clubhouse placements with their scale and compass headings. The two moving walkers use identity transforms because their paths supply the world transforms. The first drive and ninth putt use the fitted CMU club tracks to place the balls and time contact at 1.567 and 1.167 seconds into playback. On the ninth the two observers use the original seeded watch poses and carry their own putters. Supporting groups share settled poses and idle gestures. Grass blades, character animation, flags, draped paths, sand, some fittings and surface shading still use renderer-specific procedures. The public rooms, planting and turf finishes interpret site references. Matching survey samples and camera poses do not imply identical pixels. The default is 07:18 AEDT on 28 December with the coastal preset, seed 1036, fog scale 0.168, cloud scale 0.57, sun scale 3.21 and −0.065 stops. `scene_environment.cloud_scale` multiplies the preset's cover, clamped to 0–1, while retaining its wind and height.

The reusable `arch_bridge` node fits seeded Voronoi masonry against an arch, with bevelled faces and darker footings. A single span at most 3.5 m wide with a parapet above zero and at most 0.4 m high gets a cambered deck and low coping without end pillars. The crown keeps the specified height. The `rock/river-stone` asset exposes `wear` and `bedding` to vary the stone profile.

The `tee` and `putting` views use the clothed Fairway 01 and 03 figures. The converter in `tools/characters/fairway.py` packs the original meshes with closed fingers, forearm twist joints and a grip pivot on each wrist. `node web/scripts/fairway-motion.mjs` fits the CMU 64_01 and 64_15 captures at 120 Hz using the Three.js grip and stance solvers, then packs the two observing poses. Add `--check` to compare the resulting bytes with `library/motions/cmu/fairway.wclips`. The fitted clips include `ClubHead`, so `golf_grip` leaves their hand and prop keys intact. The blend weights remain fixed and the faces and clothing have no animated morph targets.

On a stock golfer `golf_grip` still fits the hands to the captured shaft before sampling. `golf_apparel` fits polo colours, collar and headwear to the Rocketbox rest mesh before skinning. The short-sleeved golfer uses the source UV panels to separate cloth from skin at the hems. Matching offsets across seams round the sleeves and fold the shorts. On a Rocketbox golfer, the unchanged colour samples identify bare regions after dyeing. A triangle takes the majority of its three samples. The body keeps its original point colours under a material with an index of refraction of 1.42 and RGB scattering radii of 2.4, 1.0 and 0.6 mm. The dyed cloth and trim share the same fabric material and draw together. Both runs use the original skinning weights and triangle winding. Laces move with each foot. The flag has a folded cloth profile. Drive contact is at 1.567 s, with a 166 m flight. Putt contact is at 1.167 s, with a 2.1 s roll. These clips hold their last pose. They have no hand collision simulation. Two walkers travel along the second fairway at 1.12 m/s with foot IK and come to rest before the burn. The spectators use staggered 12 Hz idle poses.

**Meshing.** `hf_mesh` puts one vertex at each cell centre, so the mesh stops half a cell inside the heightfield's edge. `uniform` numbers points row by row, north to south. `clipmap` keeps full density within `inner` metres of `centre` and halves it `levels` times beyond, without cracks. Layers named in `layers` become point attributes of the same name, which is how a `wrangle` colours the ground (`@Cd`) and how scatter reads density. `hf_project` puts points on the ground and samples layers at them.

**Scatter.** `scatter_poisson` lays blue-noise points on a grid anchored to the world, so the same seed gives the same points wherever the region's edge lies; point `id` comes from the grid cell and survives changes of region. `density` names a layer read as the chance of keeping each point. `scatter_exclude`, `scatter_thin` and `scatter_relax` work on any points.

**Water.** A water surface is geometry carrying detail attributes: `water_name` (string), `water_color` (linear RGB the water takes on with depth), `water_clarity` (metres of depth at which the bed is half hidden), `wave_height`, `wave_length` (metres) and `water_flow` (x and z velocity in metres per second). `water_river`, `water_lake` and `water_ocean` write them; wire the results into the `water` input of `scene_output`, which turns each into a `WaterSurface` of `Scene.water`. Both renderers read that list, not the scene's root. The surface sits above a bed that the terrain nodes carved: carve first, then make the water from the carved heightfield. Rivers carry point `v` (velocity), `uv` (across and along, in widths) and `water_st` (metres from the centre across the flow, metres along the current). Both axes of `water_st` reverse when the source curve runs uphill. Translating a wave in that space follows a bend without stretching it as time passes.

**Data files.** A node reads a file with `Cook::data(path)`, which asks the `AssetResolver`. Paths are relative to the library root, use `/`, and may not contain `..`. `FsResolver` reads `<library>/<path>`; `MemoryResolver::insert_data` holds bytes for the browser and for tests. A node that reads files declares them with `NodeDef::reads_data` (a function from its resolved parameters to library paths), and the planner mixes a fingerprint of each file's bytes (`AssetResolver::data_stamp`) into the node's hash: replace a survey and everything built on it recooks, and film takes and thumbnails keyed on the scene are rendered again. `FsResolver` re-reads a file only when its length or modification time changes; a resolver of your own should override `data_stamp` if hashing the bytes on every plan is too slow. The survey nodes (`survey_terrain`, `survey_features`, `survey_trees`) take the folder of a legacy survey, such as `places/teven/survey`, and read `geo.json` and `geo.bin` from it.

**Sky.** `scene_environment` sets sun, sky, fog and clouds from a `weather` preset (`clear`, `coastal`, `mist`, `overcast`, `rain`, `golden_hour`, `night`) and the sun's position from latitude, longitude, date and local `hour`. Azimuth is a compass bearing. Places wire their promoted `hour` and `weather` into it. `scene_sun`, `scene_fog` and `scene_clouds` override one part each; `scene_camera`, `scene_route`, `scene_light`, `scene_volume` and `scene_merge` add to a scene and pass it on, so a place ends in a chain of them.

## Stories

A story is a film as data: beats of shots. The types are in `wurld_anim::story`. Story files sit beside the place they mostly use and are listed in its `place.stories`. The complete example is `library/places/pebble-flat/morning.story.json`.

```json
{
  "wurld": 1,
  "id": "pebble-flat/morning",
  "title": "Morning on the flat",
  "fps": 24,
  "resolution": [1920, 1080],
  "beats": [
    {
      "id": "arrive",
      "title": "Arrival",
      "shots": [
        {
          "id": "wide",
          "place": "pebble-flat",
          "duration": 6,
          "hour": 6.5,
          "weather": "clear",
          "camera": { "move": "orbit", "target": [0, 0.5, 0], "distance": 24, "height": 6, "from": 150, "to": 210 },
          "captions": [{ "at": 1, "duration": 3, "text": "Pebble Flat" }]
        },
        {
          "id": "low",
          "place": "pebble-flat",
          "duration": 4,
          "time": 6,
          "speed": 0.5,
          "camera": { "move": "view", "view": "main" },
          "params": { "stones": 900 },
          "transition": { "kind": "fade", "seconds": 0.5 }
        }
      ]
    }
  ]
}
```

| Field of a shot | Meaning |
| --- | --- |
| `id` | Unique in the story. |
| `place` | Id of a place in the library. |
| `duration` | Seconds of film. |
| `camera` | The move, chosen by `move`: `view` (hold a named camera), `route` (travel a named route of the scene from fraction `from` to `to`, with `ease`), `orbit` (circle `target` at `distance` and `height` from bearing `from` to `to`), `keys` (an inline route; key times are seconds into the shot), or `frame` (place the camera from the bounds of a `subject` at each frame: `size` and optional `to_size` from `extreme_wide`, `wide`, `full`, `medium`, `close_up`, `extreme_close_up`; `bearing` and optional `to_bearing`; `elevation`; `thirds` and `thirds_vertical` from -1 to 1; `over` and `side` for over the shoulder; `fov`; `ease`). A `subject` is the name of a group made by the `subject` node, or `{ "min": [..], "max": [..] }`. |
| `handheld` | Optional `{ "amount": 0.03, "frequency": 1.2, "seed": 0 }`: adds the drift of a held camera to the move. |
| `time`, `speed` | The place's time in seconds when the shot starts, and place seconds per film second (0 freezes, 0.5 is slow motion). Defaults 0 and 1. |
| `hour`, `weather` | Set the place parameters `hour` and `weather`. |
| `seed` | The world seed. |
| `params` | Other place parameters to override. Values may be `=expressions`. |
| `captions` | Text shown from `at` seconds into the shot for `duration` seconds. |
| `transition` | How the shot begins: `{ "kind": "cut" }` (default) or `{ "kind": "fade", "seconds": 0.5 }`. |

To shoot a frame at film time `t`: `story.at(t)` gives the shot and the local time; `shot.cook_context(local, fps)` gives the frame and overrides to cook the place with; `shot.camera(&scene, local)` gives the camera to render the cooked scene through. `shot.camera_for(&scene, local, aspect)` does the same for a picture that is not 16:9, which matters to `frame` moves.

## Rendering and compositing

`wurld-render` turns a `Scene` into finished frames on the CPU. It has no dependencies beyond core, glam and (natively) rayon, and builds for wasm without rayon. The same seed gives the same bits with any number of threads: every pixel sample draws from its own sequence keyed by (seed, pixel, sample), and rows are computed independently.

```rust
let (frame, stats) = wurld_render::render_frame_stats(&scene, &RenderSettings { samples: 64, ..Default::default() });
wurld_render::denoise(&mut frame, &DenoiseSettings::default());
let grade = Grade::still();
let stops = grade.stops(&frame.beauty, scene.environment.exposure); // the scene's stops plus the meter's
let picture = grade.apply(&frame.beauty, stops, None, 0); // display-referred sRGB
let png = wurld_io::encode_png(&picture)?;
```

### What is drawn

| In the scene | How it renders |
| --- | --- |
| Polygons | Triangles (fanned). Smooth normals from `N`; the shadow terminator of coarse meshes is corrected. `Cd` tints the base colour. |
| Instances | Each distinct `Geometry` gets one BVH (binned SAH); a geometry's instances are leaves of its own BVH, to any depth. Two things are flattened at build time, because a ray that enters a small instance pays more for the change of space than for the triangles: instances of small prototypes (under 4096 triangles: leaves, blades, pebbles) are baked into their parent's mesh, up to 2.5 million triangles a geometry and 10 million a scene (1.5 million in wasm), keeping their tint, `id`, motion and object-space patterns; and a still geometry that only holds instances and is used once is lifted into its parent. Past the budgets instances stay instances, so 100 000 trees still build in about a second. Instance `Cd` tints, `id` fills the id image, `v` and `w` blur. |
| Polylines | Drawn only when the point attribute `width` (diameter, metres) exists: round tapered tubes between points. Point `v` blurs them. |
| Bare points | A geometry with no primitives and a point attribute `pscale` (radius, metres) draws as true spheres; its material is the detail attribute `material`. |
| Materials | One principled surface: diffuse under a GGX coat (`ior`), metal, glass (`transmission`, rough or clear), thin translucency for leaves (`subsurface`), `emission`, `alpha` cut-outs, and the procedural `pattern` in colour, roughness and bump. Image textures are **not** drawn yet. |
| Sun and sky | The `Physical` sky is single scattering through a Rayleigh and Mie atmosphere, with a multiple-scattering lift (a little stronger in blue, as the real one is) set so that a clear sky under a 45° sun averages about 0.15 on the light scale, as measured skies do. `sun.color` is the sun's colour overhead, normally white: the atmosphere reddens the sun and the sky as it sinks, so nodes must not tint it for elevation as well. The sun is a disc of its `size`, sampled directly; the sky is importance-sampled from a table. Sun, sky and surface sampling are combined by multiple importance sampling. Shadow rays that could add under 2% of a white card to the pixel are traced in proportion (Russian roulette). |
| Lights | Point and spot (with `radius` for soft shadows) and one-sided rectangular area lights, which are also visible. |
| Fog | Height fog as a scattering medium. Every path segment gathers one sample of sunlight scattered once inside the fog, at a distance drawn in proportion to the fog in the way, so shafts of light and shadow come out without speckle. Thin fog (catching under 30% of a ray) is never a place where a path turns: the path is dimmed by what the fog catches, and the fog's second and later scatterings are a closed-form brightening. Thick fog (over 60%) scatters paths by chance collisions; between the two the ways are mixed by chance, so no line shows where one takes over. Clear air adds haze with distance (aerial perspective) from the sky's `turbidity`. |
| Clouds | The cloud layer is baked around the camera into a 448 x 448 x 32 grid: cumulus from a tiled inverted-Worley texture under Perlin coverage, with flat bases, a height profile that rounds the tops, turrets, and edges eroded by finer detail at render time; high `cover` flattens into a stratus sheet. Rays the camera sees (also through mirrors, glass and water) are ray-marched, not delta-tracked, so clouds have no noise of their own. Light in a cloud is not path traced: sunlight comes through a short march towards the sun plus a baked far optical depth, summed over eight "octaves" of scattering, each dimmer, less shadowed and less directional (Wrenninge, Kulla and Fajardo 2013), with a two-lobe phase function that gives the silver lining and a powder term that darkens thin edges facing the sun. Sky light on a cloud is split: the tops take the colour of the sky overhead, the sides and bases that of the whole sky. The ground below is shadowed through a baked shadow map. Diffuse bounces and sky sampling use a second sky table with the clouds painted in (`SkyDome::add_clouds`), so an overcast sky lights the ground as one. |
| Volumes | `VolumeObject`s are delta-tracked with ratio-tracked shadows, with albedo and emission (smoke and fire). |
| Water | A `WaterSurface` is a dielectric interface (index 1.333) with procedural waves: Fresnel reflection, refraction, the sun's glitter, and a body of water below that absorbs and scatters by `color` and `clarity`. Waves shorter than a pixel covers are left out with distance, so far water mirrors the sky and the banks instead of sparkling. Seen from the air, the reflection is followed more often than its Fresnel share and weighted to match. No caustics: light reaches the bed straight through the surface. Opaque surfaces under water, and up to 0.28 m above a water surface that lies below them, are wet: base colour times `1 - 0.5 * wet` and roughness times `1 - 0.45 * wet`, where `wet` is 1 under water and `1 - (h / 0.28)^2` at height `h` above it (`WET_REACH`, `WET_DARKENING`, `WET_SMOOTHING` in `integrator.rs`). Leaves, glass and curves are left alone. |
| Camera | Thin lens (`fstop`, `focus`) for depth of field. `shutter` blurs the camera (`camera_close`) and everything that moves: see "Motion blur". |

### Motion blur

Every ray has its own time in the shutter interval, and everything that carries the motion attributes (see "Motion" under the geometry conventions) is where it would be at that time: points, curve points and bare points by their `v`; instances by `v` and `w`, to any depth, so a leaf that flutters on a twig that whips on a tree that sways gets all three. Baked instances keep their motion as per-vertex velocity (`v + w x (p - pivot)`, the turn taken as a straight line over the shutter); instances that stay instances turn exactly. BVH bounds cover the whole shutter, including the bulge of an arc. Geometry with no motion attributes pays nothing: its boxes and triangles are tested as if the shutter were closed. `gallery motion` shows translation, spin, rolling and a nested, wind-whipped sapling.

### The light scale

On this scale **a white surface facing the full sun has radiance 1** when `sun.intensity` is 1. The sky's brightness follows `sun.color` and `sky_intensity`, not `sun.intensity`, so weather can dim the sun and leave the sky. Point and spot lights give `color * intensity` as radiant intensity and area lights as radiance, on the same scale. `comp::KEY` (1.6) is the exposure applied before tone mapping; `environment.exposure` and `Grade::exposure` add stops to it.

### A frame

`Frame` holds `beauty` (linear, scene-referred), `variance` (per pixel, of the mean luminance, from the samples themselves), `albedo`, `normal`, `depth` (metres along the ray, infinite for sky), `motion` (pixels moved over the shutter, or over 1/24 s without one), `object_id` and `material_id`. The auxiliary images describe the first surface along the camera ray, also when haze lies in front of it. Where water is seen first, depth, normal and ids are the water's and `albedo` is that of what the water mirrors or covers. Object ids are the innermost instance `id` attribute; without one, 0 for geometry in the root and 1 + index for a top-level instance; -1 is sky and -2 and below is water.

`RenderSettings::clamp` (24 by default) caps the light a path may bring from beyond its first hit, trading a little energy for far fewer speckles. Light the camera sees directly is never clamped. Set it to 0 for reference renders, as the furnace tests do.

`denoise` is a variance-guided, edge-avoiding à-trous filter: it divides out albedo, caps isolated speckles, then blurs in five passes stopped by normal, depth, albedo and the renderer's own per-pixel `variance`, so clean pixels keep their detail and noisy ones are smoothed. A last pass puts back the antialiasing of edges: a pixel an edge crosses is rebuilt from the filtered pixels on either side, in the proportion its (averaged) albedo and normal show, so denoised edges are not stair-stepped. `denoise_image` is the same filter for a picture without a variance image (it estimates noise from the neighbourhood). `accumulate(centre, others, reach, motion_scale)` steadies a film frame before it is denoised, by sharing samples with the raw frames around it in its shot, after it as well as before (films are rendered offline). Each neighbour is looked up along the centre frame's motion image and counts, by a weight that falls evenly to nothing one frame past `reach`, where the two pictures agree once blurred over five pixels: in light to within twice the measured noise plus 4% (`AGREE`, `AGREE_LEVEL`), in albedo to within 0.05, and where what is found there moves as the pixel does (`PATH_ERROR`, 1 pixel). Nothing is rejected by depth or id, which in foliage are chance. What the neighbours bring is kept within 2.5 standard deviations of the pixel's neighbourhood and 3 of its own noise. The result is a raw frame with averaged albedo and normal and a smaller `variance`, so the denoiser then smooths less. The denoiser itself lets normals and depth stop nothing between two pixels whose averaged normal is shorter than 0.55 (leaves and grass smaller than a pixel; full stops again from 0.85). `reproject(beauty, depth, motion, history, motion_scale, blend)` is the older, one-sided filter for finished frames, which films no longer use: each pixel looks back along `motion`, rejects history whose depth disagrees, and clamps what it takes to the colours within two pixels of it now, so nothing trails. It leaves out places where neighbouring pixels move differently (a lip or eyelid blurring past what is behind it) and those that showed something else a frame ago. The command line uses Intel's Open Image Denoise instead when `WURLD_OIDN` names its `oidnDenoise` program, which keeps hair and fur much cleaner (`clean.rs` in `wurld-cli`).

### Grading (`wurld_render::comp`)

A `Grade` is data (serde, unknown fields rejected), so a look is a JSON file:

```json
{ "grade": { "exposure": 0.3, "temperature": 0.15, "contrast": 1.1, "bloom": 0.2, "vignette": 0.25, "grain": 0.02, "lut": "warm.cube" },
  "shots": { "rise": { "saturation": 0.8 } } }
```

`Grade::apply` runs, in order: lens distortion and fringing, bloom, exposure and white balance, the tone map (`agx` by default, `agx_punchy`, `aces`, `clip`), contrast and saturation, the LUT (`.cube`, 3D, trilinear), vignette and grain. `Grade::still()` is the default for `wurld render` and `Grade::film()` for `wurld film`. Both are deliberately quiet (contrast 1.12, saturation 1.06): sunlit turf should come out near hue 70 to 85° with HSL saturation 0.2 to 0.3, as in photographs; stronger looks belong in a production's grade.

**Exposure is metered.** Both defaults set `auto_exposure`: `comp::meter` reads the linear picture like a camera's centre-weighted meter: the log average goes to 17% grey, counting nothing as darker than six stops under the highlights (so a dark floor and ceiling do not wash out the walls of a room); it is held back so the 97th percentile stays within 2.8 stops of grey and the 80th within 1.8; and scenes dimmer than a sunny day are followed only half of the way down, so overcast is a little darker, dusk is dusk and night is night, and `Grade::stops` adds that to the scene's own `environment.exposure`. `Grade::exposure` still adds on top, so `--exposure` and a look's `exposure` trim the metered picture; `"auto_exposure": false` in a grade turns the meter off and returns to the fixed scale. `wurld film` meters once per shot (the median of five takes spread over it), so exposure never pumps inside a shot. The studio is not metered: it is lit to the scale, so dark assets stay dark. Also in `comp`: `over` and `merge` (add, multiply, screen, lighten) for layers, `dissolve`, `fade`, `resize` and `paste`. `wurld_render::text` parses TrueType and rasterises titles and captions with the bundled Liberation Sans (SIL OFL 1.1; licence beside the font in `crates/wurld-render/fonts/`).

### Files (`wurld-io`)

- **PNG**: 8-bit RGB and RGBA out, any non-interlaced PNG in. `encode_png` expects display-referred values and only quantises.
- **EXR**: scanline, ZIP-compressed, half or float channels, any number of layers. `wurld render -o frame.exr` writes `R G B A`, `albedo.RGB`, `normal.XYZ`, `depth.Z`, `motion.XY`, `id.object` and `id.material` in one file.
- **GLB**: `export_glb` writes every distinct geometry once, with materials (factors, plus the transmission, ior, emissive-strength and diffuse-transmission extensions), cameras, the sun and lights (`KHR_lights_punctual`). A mesh placed eight or more times becomes one node with `EXT_mesh_gpu_instancing`; `GlbOptions { instancing: None }` writes plain nodes instead. glTF cannot nest instances, so a repeated prototype that holds instances (a tree and its leaves) is baked into one mesh if it has fewer than 200 000 triangles, and multiplied out otherwise. `import_glb` reads meshes, materials, the node tree, instancing and cameras back. Curves, points, volumes, water, patterns, instance tints, skins and animation are not written.
- **OBJ**: `export_obj` (instances baked) and `import_obj` (points, faces, lines, material names, corner normals and texture coordinates).

Before expanding nested instances, the OBJ writer counts realised points, vertices and primitives against the geometry's 32-bit index range. The GLB writer checks a conservative lower bound on the space required for placements against the 32-bit file length. A whole high-density forest can exceed either limit. Export a smaller layer or a single prototype in that case.

The codecs are written here (deflate, inflate, CRC, half floats, TrueType), so nothing in the output path depends on C libraries or on crates that differ between native and wasm.

### Stills, thumbnails and films (`wurld-cli`)

All of it is library code in `wurld_cli` (`shoot`, `studio`, `thumbs`, `film`); `main.rs` only parses arguments.

- `wurld render <file>` cooks a place and renders a camera, or cooks an asset and puts it in the **studio**: a pale seamless backdrop that sweeps up behind the asset as the camera sees it (no horizon), a large soft key at 44° over the camera's left shoulder, an even fill a third as bright, and the asset's preview camera or one framed on its bounds. `WURLD_DUMP_SCENE=<path>` makes `wurld render` also write the cooked scene as JSON, which `cargo run --release -p wurld-render --features parallel --example look -- scene.json out.png` renders without the node library (for renderer work). `.png` output is denoised and graded; `.exr` is the linear frame with every layer.
- `wurld thumbs` renders every asset in the library in the studio to `library/thumbs/<id>.png`, with `index.json` and a captioned `contact.png`. Thumbnails whose asset has not changed are skipped unless `--force`.
- `wurld film <story>` renders a story. Each picture needed is a *take* (a shot at a moment): cooked through the story, rendered, and stored raw (with the measured noise as `noise.V`) as a linear EXR in `.wurld-cache/<story id>/` under a hash of everything that decides its pixels (the cooked scene's content, camera, size, samples, seed, shutter and the renderer version, `RENDER_VERSION` in `film.rs`). The takes of a shot share one seed and each starts where the one before stopped in every pixel's sample sequence (`RenderSettings::sample_offset`), so the frames that are averaged sample evenly between them. A run that is stopped, or a story that is edited, renders only what is new; changing a grade or a caption renders nothing. Frames are then finished: each shares samples with up to six takes either side of it in its shot (`TEMPORAL_REACH`; `accumulate` above), with or without motion blur, and is denoised; then exposed and graded per shot, dissolved or faded across transitions, captioned, and piped as raw RGB to `ffmpeg` (H.264, BT.709 tagged, yuv420p, `+faststart`). `--adaptive n` (also on `wurld render`) lets pixels that are still noisy, mostly hair and fur, take up to n times the samples, which steadies hair for less than sampling everything more; `--sound file` puts a sound file under the pictures. `--draft` halves the size and uses 8 samples; `--shot`, `--frames a..b` and `--jobs n` select and parallelise; `--frames-dir` also keeps PNG frames; `--titles` shows beat titles. `ffmpeg` must be on the path only when `-o` is given.

### GPU path tracing (`wurld_gpu::pt`)

The GPU takes the same number of samples in every pixel: `adaptive` has no effect there, and the CLI says so. A picture that changes on one device must change on the other; the tests in `crates/wurld-gpu/tests/pt.rs` compare them feature by feature.

The same integrator as a WGSL compute shader, for `wurld render`, `film`, `make` and the browser. The CPU renderer is the reference; the GPU one is a port of it, function for function (`shaders/pt/*.wgsl`: `common`, `accel`, `shade`, `media`, `trace`), fed by the CPU renderer's own scene.

- **`wurld_render::pack::Packed`** runs the CPU's `prepare` (the same BVHs, baking, lights, sky table, cloud grids) and flattens the result into 32-bit words in quads (`vec4<u32>`): BVH nodes (2 quads), triangles (1), vertices (1: position and an octahedral normal), velocities, instances (8, nested to 8 levels), curves and spheres (3), lights, waters, volumes, the sky and cloud tables. `Slot` names the globals the shader reads; `shader.rs` writes the same names into the WGSL. `wurld_render::tiles` and `pack` are additions: the CPU pictures did not change.
- **Buffers.** The words are split over at most 7 storage buffers ("pages") of a power-of-two size no larger than the device binds (128 MB by WebGPU's default), read through a generated `Q(i)`; with the accumulation buffer that is the 8 a WebGPU stage may bind. A scene over 7 pages is an error (`auto` then uses the CPU). Fernwater (960 000 triangles, 703 000 instances) takes all 7 at 128 MB.
- **Traversal** is one loop with one stack for every level of instancing. Shadow rays are queued (up to 10 a bounce) and traced at the top of the next turn of the path loop, so the shader holds one copy of the traversal for them.
- **Samples** come from the CPU's Owen-scrambled Sobol sequence, ported bit for bit and keyed the same way (`sample_offset` included), so the two pictures have the same noise. Where the CPU draws from its 64-bit PCG (cloud and volume tracking, the skin walk, shadow roulette, the fog blend) the GPU uses a 32-bit one: those decisions differ, and so does rounding.
- **Output** is the CPU's `Frame`: beauty, albedo, normal, depth, motion, object and material ids and variance, accumulated per pixel on the GPU, so denoising and comp run unchanged. `PathTracer::step(n)` adds samples; `read_frame` and `read_beauty` read what there is; `set_camera` moves the camera without packing again (scenes without clouds or water).

Everything the CPU draws is ported: all BSDF lobes, patterns and bump, cutouts and thin leaves, tints, area and local lights, the sun and sky dome, depth of field, motion blur of points and instances, height fields and water (from above and below), clouds and their shadow, fog, smoke and fire, curves with the fibre model, spheres, shells and the skin walk. `cargo test -p wurld-gpu --test pt` renders 14 small scenes on both, one per feature, at 48x32 and compares: luminance in blocks of 4 pixels within a tolerance of 0.03 to 0.08 stated per test (measured 0.0005 to 0.027), albedo within 0.02, normals within 0.03, ids and depth equal in at least 98% of pixels, and a scene split over three small pages bit-identical to itself unsplit. `cargo run --release -p wurld-gpu --example compare -- scene.json out.png` writes any dumped scene side by side, CPU left.

**Devices.** `--device auto|cpu|gpu` (a global flag, default `auto`) chooses for `render`, `film`, `make` and `bench`; `wurld_cli::device` is the code. `cpu` is the reference and the same bits on every machine. `gpu` takes any adapter, a software one included, and fails without one. `auto` takes the GPU only if the adapter is hardware (never lavapipe, SwiftShader or WARP, which are slower than the CPU) and the scene fits, else the CPU. Thumbnails are always CPU. A film take's cache key includes the device that made it, so a GPU take never stands in for a CPU one; the pipeline's stage cache does not know the device, so changing it for a made production wants `--force`. `wurld bench <place>` prints setup seconds, paths per second and samples per second for both.

Measured here, where the only adapter is lavapipe (the CPU pretending to be a GPU): `pebble-flat` at 320x180, 16 samples: CPU 510 000 paths/s, lavapipe 380 000, after 3 s to compile the shader (11 s the first time; drivers cache it); `fernwater` at 160x90: CPU 28 000, lavapipe 16 000. No hardware GPU has run it yet.

Known gaps: not yet run on a hardware GPU or to a picture in a browser (see "Known limits" under Realtime); a scene over 7 pages, or a frame over the binding size divided by 64 bytes a pixel, falls back to the CPU; the traversal stack holds 96 entries across all levels and drops the farthest beyond that; the shader is one large kernel, which software adapters and some drivers compile slowly; water waves use the ray's shutter time, as the CPU does.

### Speed

On four cores, `pebble-flat` at 960x540 and 64 samples renders in about 14 s (2.4 million paths a second), plus 1.2 s to denoise and grade. Cloud-filled skies add about a third. Fernwater (1.5 million triangles, 740 000 instances, clouds, fog, water) at 960x540 and 32 samples renders in about 96 s; Teven (3.6 million triangles) in about 140 s. A scene's BVHs build in parallel per geometry; 100 000 instanced trees take under a second to build and render at the speed of a few hundred.

### Known gaps

Image textures; caustics under water and through glass (glass shadows are approximated as tinted); spectral effects. Motion blur of baked instances treats a turn as a straight line over the shutter. Deforming meshes blur only if they carry `v`. Water has no foam and no caustics; banks are wet only straight above the water's own surface, so a bank is darkened where the water surface runs under it and not by distance from the shore. Reflections in water at low sample counts are softened by the denoiser. Thick fog in front of fine geometry (trunks in mist) still shows some speckle at 16 samples. Very long, thin triangles (hundreds to one) can let grazing rays through. The temporal filter uses only the takes of the frames asked for, so a film rendered in pieces with `--frames` is noisier at the ends of each piece, as is the first and last quarter second of every shot. It holds 13 frames in memory (about 1.3 GB at 1920x1080). Measured on a 40-year oak at 320x320 and 8 samples, crown pixels, 8-bit, no grain: held camera and no wind, neighbouring frames differed by 6.6 before and 1.0 now; in a gale they differ by 15 to 20, nearly all of it the leaves really moving, and leaves that flutter faster than their motion vectors say are averaged less, so they stay noisier than still ones. The film grade's grain (0.018) adds about 2.5 on top by design.

## Animation and effects

Animation nodes are in `wurld-anim` and effect nodes in `wurld-fx`; `wurld-fx` depends on `wurld-anim` for paths and ground. Both crates are plain functions first (`step_particles`, `step_smoke`, `two_bone`, `frame`) and nodes second, so a host can call them without a graph. Time comes from a `time` parameter that defaults to the expression `$T`, so any node can be slowed, offset or frozen by writing another expression there.

### Characters

A character is three wires: geometry with point attributes `joints` and `weights`, a `Skeleton` and a `Clip`. `skin` joins them at `time`.

| Node | What it does |
| --- | --- |
| `character` (crate `wurld-character`) | The stylised cast of `library/characters/*.json`, sculpted from code. `pose` holds the body (`right wave, left hip, weight 0.6`, `sit`, `jump 0.3`, `walk 0.25`), `expression` the face; a `performance` keys both, its `walks` carry the character over the ground without sliding, and its `speech` (timed sounds, written by `scripts/speak.mjs`) moves the mouth, with nods on the beats and blinks in the pauses. `origin` `feet` stands them on the ground |
| `skeleton_humanoid`, `skeleton_load`, `character_load`, `mannequin`, `skeleton_geometry` | The procedural 22-joint humanoid; the skeleton or the body of a library character (`rocketbox/male-adult-01`); a jointed figure that needs no file; a skeleton drawn as bones for checking |
| `clip_load`, `clip_procedural` | A recorded clip by id (`rocketbox/male/walk`, `cmu/golf/drive`, `wurld/walk.bvh`); a walk, run, idle or breathe cycle made from parameters, with no capture behind it |
| `clip_blend`, `clip_layer`, `clip_retarget`, `clip_retime`, `clip_in_place` | Mix two clips (with stride sync), lay one over some joints of another, move a clip to another skeleton by joint names and rest poses, cut/loop/reverse/rescale, remove or keep root motion |
| `clip_ik`, `clip_look_at`, `clip_foot_plant` | Two-bone, FABRIK or CCD reach to a target; turn head and spine to a point; keep feet on the ground and hips above them |
| `skin`, `joint_attach` | Linear blend or dual quaternion skinning; ride a prop on a joint or on a clip track that is not a joint (the golf `Club`) |
| `character_on_path`, `follow_path`, `crowd` | Walk a figure along a curve over a heightfield, clip speed locked to travel so feet do not slide; move any geometry along a curve; many people on paths with varied bodies, clips, pace, size, tint and timing, stepping aside from each other |
| `transform_keys`, `sway` | Keyframed translate, rotate and scale written as `time:x,y,z` keys with easing and noise; simple wind that bends points by their `flex` attribute and leans packed instances (the `wind` node in `wurld-nodes` is the full one: keyed, gusting, rig-aware, with velocities) |

Everything is a function of time alone: a clip is sampled, a crowd agent's place on its path is a closed form, so any frame cooks on its own. Moving things write detail attributes `heading` (compass bearing) and `v`, which cameras and motion blur read.

Recorded data is in `library/characters` (`.wchar`) and `library/motions` (`.wclips`, `.bvh`), read through `Cook::data`. With the `samples` feature (on by default) the small sample set is also compiled in, so tests and the browser need no files. Sources and licences are in the README of each folder; `cargo run --release -p wurld-anim --example convert_legacy` converts more from `legacy/public/people`.

### Cameras

`subject` puts geometry in a named group; the framing functions in `wurld_anim::framing` measure that group's bounds in the cooked scene, through instances, at each frame. The camera nodes take a scene, add a camera called `name` (default `main`) and pass the scene on, like `scene_camera`.

| Node | What it does |
| --- | --- |
| `camera_frame` | A held shot by size (`extreme_wide`, `wide`, `full`, `medium`, `close_up`, `extreme_close_up`), compass `bearing` from subject to camera, `elevation`, rule-of-thirds offsets `thirds` and `thirds_vertical`, and over the shoulder of a second input |
| `camera_dolly`, `camera_crane`, `camera_follow` | Push in or arc round between two sizes or bearings (`hold_size` gives a dolly zoom); rise and swing on an arm; trail a moving subject from behind its `heading` |
| `camera_rail`, `camera_handheld` | Travel a curve, looking ahead, at the subject or at a point, and record the move as a scene route; add the drift and shake of a held camera to one that exists |

Stories use the same code: see the `frame` move and `handheld` under "Stories".

### Simulations

A simulation is a `.feedback()` node: it reads its own previous frame and writes the next, from `start_frame`, in steps of `1 / fps` (with `substeps` inside). All randomness is hashed from the seed, the frame and the element id, never drawn from a running generator, so jumping to a frame gives the bits that playing to it gives; `crates/wurld-fx/tests/nodes.rs` checks this for every simulation. Stateless effects (`rain`, `snow`, `dust`, `ripples`, `splash`, `projectile`) are closed forms of `time`.

| Node | What it does |
| --- | --- |
| `emitter`, `particles`, `streaks`, `trails` | Points to emit from (or wire any geometry: particles leave its points along `N`); the particle simulation with gravity, wind, drag, curl-noise turbulence, collision with ground, heightfield and sphere or box colliders (`on_hit`: bounce, stick, die), sub-emission from particles that hit or die (`emit_from`); motion-length lines; ribbons or tubes through each particle's past positions |
| `rain`, `snow`, `dust` | Weather in a box that can follow the camera; rain and snow land on the ground input |
| `smoke`, `volume_surface` | Stable-fluids smoke and fire on a grid (buoyancy, cooling, vorticity confinement, wind), stepped only inside the box that holds smoke, giving a `Volume` of `density` or `temperature` for `scene_volume`; a skin of a volume as a mesh, for previews and exports |
| `fracture`, `debris` | Voronoi pieces of a convex solid (prim attribute `piece`, group `inside`); rigid pieces thrown by a blast, colliding with ground and colliders and coming to rest |
| `flock` | Boids with separation, alignment and cohesion, a home range and ground clearance, drawn as instanced flapping birds |
| `projectile` | Ballistic flight with drag, bounce and roll, as the object or its path; `golf` mode is the ball flight of the previous renderer |
| `ripples`, `splash` | Rings spreading over a water mesh from drops; a crown of droplets |
| `rope`, `cloth` | Verlet chains and sheets with pins that follow the input, wind and collisions |

Particles are bare points with `pscale`, `v`, `age`, `life`, `id` and `Cd`, which the renderers draw as blurred spheres. A bare-point geometry cannot carry primitive materials, so these nodes take an optional `material` input. Examples: `fx/campfire`, `fx/smoke-plume`, `fx/rain`, `fx/sparks`, `fx/flock`.

Known limits: the smoke projection is on a collocated grid and is only approximately divergence-free; fire needs two `smoke` nodes to output both density and temperature; `fracture` assumes a convex input; `debris` collides box corners and inscribed balls, not exact shapes; `crowd` has no foot IK and, with `poses` above 0, shares quantised poses; flames built from particles (as in `fx/campfire`) read as glowing balls close up.

## Realtime and studio

`wurld-gpu` draws a `Scene` in real time. `wurld-web` puts the engine behind a small JavaScript API. `web/` is WURLD Studio, the editor in the browser. The path tracer is the reference for how a scene should look; the realtime renderer is how you see it while you work, and it follows the same conventions so the two agree.

### The realtime renderer (`wurld-gpu`)

One renderer, built on wgpu 31, runs in three places: headless on a native device (`Renderer::new_headless`, read back with `read_image` or `read_rgba8`), on a browser canvas with WebGPU, and on a browser canvas with WebGL2 where WebGPU is missing. In a browser the canvas can be an `OffscreenCanvas` inside a worker. Everything is written for the smallest of the three: no base vertex or first instance, no compute, no storage buffers, and uniform data (the path tracer in `wurld_gpu::pt` is separate and does need compute: see "GPU path tracing") in buffers with dynamic offsets.

```rust
let mut renderer = pollster::block_on(Renderer::new_headless(GpuSettings::default()))?;
renderer.set_scene(&scene)?;              // uploads only what changed
renderer.render(&scene.cameras[0], time)?;
let image = renderer.read_image()?;       // display-referred, linear
```

What a frame holds:

- Instanced meshes with per-instance tint. Materials are the principled `Material` (GGX specular, diffuse, metal), with emission, opacity by dither, thin sheets lit from both sides, and the procedural `Pattern` evaluated in the shader for colour and bump. `shaders/noise.wgsl` is a port of `Pattern::eval`; `tests/pattern.rs` evaluates every pattern on the GPU and compares it with the CPU.
- The sun's shadows from four overlapping cascades in one atlas. The sixteen local lights that matter most to the camera have no shadow maps.
- The sky of the scene's `Environment`: the same atmospheric scattering and per-channel multiple scattering factors as the path tracer (`sky.rs`, a 128 by 64 table with rows concentrated around the horizon), drawn as the background with the sun's disc, and reduced to nine spherical-harmonic coefficients for ambient light. Haze with distance comes from the same numbers, as does fog.
- Water surfaces with moving waves, Fresnel reflection and depth colour (see "Quality" for what each tier adds).
- Loose points as camera-facing sprites (`pscale`, `Cd`, `Alpha`, `age` and `life`, `emission`), and polylines with `width` as ribbons: particles, rain, trails and curves.
- Hair, fur and yarn as solid curves: any polyline that neither glows nor fades. A material with `fibre` gets two highlights, light from behind and a colour worked out from its pigment; roots are darkened because strands cast no shadows here.
- Approximations of the path tracer's character materials: skin (`scatter_radius` wraps light round the edge of the shadow, most in red), `coat`, `sheen`, and `shell` (a cornea draws only its highlights).
- HDR in half floats and the AgX tone curve and exposure key of `wurld_render::comp`, so exposure and colour match a graded path-traced frame (`tests/parity.rs` compares stills with the CPU path tracer).

**Quality.** `GpuSettings::quality` (and `Renderer::set_quality`, which rebuilds pipelines and targets and keeps the scene) chooses what a frame is made of. Everything is written for WebGL2 as well; where a tier cannot do something there, the table says so.

| | `smooth` | `auto` (default) | `high` |
| --- | --- | --- | --- |
| Antialiasing | 4x MSAA | temporal: jitter, motion vectors, history held to the neighbourhood; a still view averages up to 64 frames | the same |
| Ambient occlusion and contact shadow | no | 6 ambient and 5 towards the sun | 12 ambient and 8 towards the sun |
| Clouds | the flat layer | marched at half size through the path tracer's own baked field; their shadow on the ground and in mist; mirrored in water | more steps, five light taps |
| Mist | fog by distance | sun shafts: fog lit or shadowed along the ray through the cascades, 12 steps | 28 steps |
| Water | waves, sky, depth tint (even tint on WebGL2) | screen-space reflection of banks, trees and buildings; refraction and depth colour from a copy of the scene, on WebGL2 too; sun glitter; rings from taps and rain | longer, finer reflection rays |
| Wet banks, rain on the ground, wind | yes | yes | yes |
| Glow, depth of field | no | yes, 8 or 16 lens taps | yes, 16 or 40 lens taps |
| Triangles | aim up to 2.5 million, ceiling 5 million | aim up to 5 million, ceiling 8 million | `triangle_budget` (12 million), ceiling 20 million |
| Light meter (`set_auto_exposure`) | yes | yes | yes |

How the temporal tiers draw a frame: shadows; the opaque scene and thin glass into colour and a motion target (meshes write how far each point moved on screen, wind included; where nothing wrote, the temporal pass follows the camera through depth); occlusion from depth (`ao.wgsl`); the air at half size, clouds and sunlit mist to two targets (`air.wgsl`); one blended draw lays those over the scene (`composite.wgsl`); the scene is copied and water is drawn reading the copy and the depth buffer (it tests depth in its shader, so nothing is bound twice and WebGL2 can do it); particles; the temporal pass (`taa.wgsl`); glow down and up five levels (`bloom.wgsl`); depth of field if the camera has an `fstop` or `set_focus` gave one (`dof.wgsl`, the path tracer's lens: a 24 mm frame); tone map, scaled to the display. WebGL2 can neither load from a depth texture nor mask its targets separately, so there the passes read depth from the third channel of the motion target (meshes and strands write its square root, which half floats hold evenly) and sky and strands write that target themselves; `crates/wurld-web/test/viewport.mjs` draws pebble-flat, fernwater and warrenview that way in headless Chromium at each quality and fails on an error or a black picture.

- **Clouds** are `wurld_render`'s layer: `field.rs` asks the path tracer's packer for the layer of an empty scene under the same sky and uploads its grids as volumes (448 by 448 by 32, a light grid, the puffs) and a map (sun let through, cover overhead). The field is baked once and read where the air was then, so clouds drift with the wind without baking again until they or the camera have gone 4 km. Baking takes about a second natively. The temporal tiers shear and rotate the small billows, erode the underside and add a ground bounce term. Per-pixel offsets progress by the golden ratio through each march step to break up bands at low angles. Daylight opens gaps along the underside of broken cloud. Two samples of the volume field at 15.7 and 26.3 km carry soft cloud banks to the horizon. In fair weather a thin cirrus layer at 8.3 km stretches two scales of detail along the wind above the cumulus. Only rays with clear sky left behind the lower cloud see it. Under scattered cloud the light reaching land and mist includes some forward scattering at partial transmission. The coarse shadow remains tied to the baked field. The smooth tier uses seeded placement, advection and footprint filtering. For the rendering principles see [Nubis³](https://www.guerrilla-games.com/read/nubis-cubed) and [volumetric cloud lighting](https://dev.epicgames.com/documentation/en-us/unreal-engine/volumetric-cloud-component-in-unreal-engine).
- **Shadows and contact.** WebGPU, native and WebGL2 Auto and High default to 2048 texels per cascade. WebGL2 Smooth uses 1024. The four tiles share an atlas within the device's texture limit. Each slice fits the smallest sphere about its frustum rectangles, with an eight-texel guard for snapping, normal bias and filtered lookups. The projection follows the eye in whole texels. The outer cascade reaches 900 m on large sites with inner boundaries at about 9, 50 and 180 m. The first covers hands, clubs and thin metal rails. The weights ease back to the original distribution on smaller sets. An explicit `shadow_distance` overrides the fit. Four paired bilinear comparisons implement a [tent filter](https://www.ludicon.com/castano/blog/articles/shadow-mapping-summary-part-1/). [Split blending](https://learn.microsoft.com/en-us/windows/win32/dxtecharts/cascaded-shadow-maps) covers the last 12% of each inner slice. On wooded sites the temporal tiers estimate the width of the penumbra from the angular radius of the sun. On WebGPU and native backends a five-point search measures blocker distance in orthographic light space. Taps beyond the reach of a blocker have no weight. The centre tap also checks the far end of the ray so a close contact shadow can survive under a higher branch. WebGL2 uses two depth comparisons and staggers the depth threshold across the solar disc. Opposing samples rotate across a disc capped at 4.5 texels. Scattered cloud keeps a distinct solar core and full cloud spreads it out. High takes a second pair at right angles. Coarse slices, unwooded scenes and Smooth retain the tent filter. The atlas survives frame jitter and is redrawn when caster selection, projection, wind motion or the shadow inputs change. Ambient occlusion samples two spirals in view space, concentrating the taps near the receiver and limiting the two reaches to 1.2 and 6 m.
- **Shadow coverage.** Each cascade projects its visible receivers into the sun's view, including split overlap and the reflected view where needed. An eight-sided bound extends along the entire sun ray so a tree outside the picture can still cast into it. The renderer uses this bound to cull batches and limits writes to a padded rectangle inside the original snapped atlas tile. The texel grid and sample density stay fixed. For a tree split into individual shoots the light tests the size of the whole printed spray, including the reach of the leaves. Its foliage survives down to one light texel, as a complete tree does. Under a hard triangle limit the selection simplifies intact crowns before removing one. Reflections and mist use a single comparison with the same 12% overlap, sampling both slices only in that interval.
- **Small shadow details.** The mesh stores one plus the direct solar fraction of luminance in the fourth motion channel, retaining the opaque flag for the temporal resolve. The occlusion pass traces towards the sun through reversed depth for up to 21 pixels or 1.85 m. It rejects the local slope and large depth gaps, attenuates only the solar fraction and fades out between 175 and 280 m. Off-screen occluders depend on the cascades. See [Bend Studio on screen-space shadows](https://www.bendstudio.com/blog/inside-bend-screen-space-shadows/) for the principle.
- **Broken cloud.** In a physical sky, the solar transmission map returns part of the light intercepted by scattered clouds. A broad forward component still sees the tree and terrain shadows. A diffuse component lights upward-facing surfaces and the reverse of leaves through the sky visibility field. Both depend on the sun's elevation. The water body and reflected scene use the same estimate. The correction fades away under a continuous cloud deck.
- **Forest light.** Before culling, plant roots define a fixed four-tile RGBA16F atlas, at most 1536 × 1536 texels (18 MiB). The upper row stores canopy coverage, weighted crown elevation, height and dense core. The lower row projects crown coverage, nearest depth and height perpendicular to the sun. Each row covers the whole forest and the central quarter at four times the sampling density. The inner map blends into the outer map before its edge. The dense crown centre and horizontal and vertical radii come from each model’s shoots or flexible tips. The field cache follows these measurements, the roots and the sun. The field attenuates skylight below the canopy and supplements detailed sun shadows beyond 25 m. The final 22% of the outer cascade blends resolved visibility directly into whole-stand visibility. This uses forward depth for the main view, water and mirrored geometry. The blend avoids an intervening strip of open sunlight. The light-grid origin compensates the foliage coverage test for the snapped tile translation. Wind fades between 0.18 and 0.04 pixels using the main eye in all three passes.
- **Ridge shadows.** Single world-space survey meshes with a `canopy` field also supply the land profile. `hills.rs` projects their actual triangles onto a grid aligned with the sun. A linear sweep finds both the blocking height and its distance, skipping the nearest 39 m already covered by the detailed maps. The two values occupy spare alpha channels in the forest texture. The angular radius of the sun and the distance to the ridge set the width of its shadow. At the receiver the minimum visibility from the two estimates avoids counting the same ridge twice.
- **Leaf sprays.** At upload the renderer rasterises up to 15 different planar shoot meshes into independent 128 × 128 texture-array layers with a two-texel guard and four samples per texel. Layer zero holds the procedural fallback. Each mip averages coverage and premultiplied shading, curl and tint. A printed shoot stores UV corner, atlas index, density group and up to 0.25 of shelter in its normal length. The vertex shader restores a unit normal. A 20 × 20 × 20 grid estimates shelter once for crowns with at least 32 sprays. The coverage test is shared by the main view, mirror and shadow atlas. Opaque geometry and individual leaves keep the depth-only shadow pass.
- **Grass.** A uniquely placed world mesh can supply point masks `turf_density`, `rough_density`, `rough_fill` and `turf_height`. The GPU scene indexes the supporting triangles into 4 m cells. A moving window draws seeded clumps from the scene's short and tall prototypes, retaining the same roots across moves and changes of budget. Each cell has up to 256 candidate sites. A shorter layer fills gaps between the longer seed heads. The inner 15 m carry both layers. Outer cells retain the same sparse stems and their shadows up to 27 m. When both `rough_fill` and a tall prototype are present, a second type of stem fills some of the remaining gaps. Each tuft uses twenty tapered triangles with the pigment and material of the rough. These plants keep their roots at every distance and taper away individually between 26 and 54 m. At most one tall tuft shares a site with the shorter layer. Each seed controls its own transition. Tips lose height before the root footprint contracts. The main, shadow and reflection passes use the same bending and taper. The ground beneath reads the same world-space patches of vigour and dryness. Filtered bands of overlapping blades, tussocks and larger folds in the terrain continue across the field. Fixed detailed patches can still be placed on top by reducing the corresponding density mask.
- **Clouds.** Broken cloud banks use curl, height-dependent shear and filtered erosion in the volume. A diffuse contribution from below lifts thin edges over land. The cheaper sheet and water reflections use the same cover and horizon fade. For a low sun, a longer path through the valley adds brighter mist towards the skyline and the ACES meter allows more room for cloud highlights.
- **Daylight and mist.** On clear mornings and evenings the sky retains blue away from the sun. The lower hemisphere of the sky probe supplies the terrain bounce once. Bark shares the canopy shade, and the reversed view in the stream uses the same leaf transmission as the main view. A local grid of tree roots darkens the soil on sufficiently fine, uniquely placed terrain meshes at upload. Changes to the anchor list invalidate that bake. The sunlit mist uses two scattering lobes and diffuse fill. Its half-size target stores the square root of reversed depth in alpha. At silhouettes the composite rejects air from the wrong depth among the nearest four samples. Elsewhere it uses one bilinear sample.
- **History.** In a moving view, five bilinear taps reconstruct a Catmull–Rom estimate. The resolver constrains it to the current neighbourhood in compressed YCoCg space and retains the square root of reversed depth in history alpha to reject old silhouettes. A fixed camera and time still accumulate unfiltered samples. See the [temporal antialiasing survey](https://www.leiy.cc/publications/TAA/TemporalAA.pdf) and [FidelityFX denoiser](https://gpuopen.com/manuals/fidelityfx_sdk/techniques/denoiser/).
- **Materials.** The direct lobe uses height-correlated Smith visibility. Fresnel at the viewing angle governs the light escaping the base, as in `wurld_render::bsdf`. Rough metals recover lost energy with [Filament's multiple-scattering approximation](https://google.github.io/filament/Filament.html). Filtered normal variation broadens highlights. Thin foliage receives sky and local light from both sides. A projected footprint filters procedural detail and suppresses unresolved octaves. Passing a zero footprint keeps the CPU pattern values. Glass is drawn back to front by instance run, after the opaque surfaces, without writing depth or casting opaque shadows. A pane uses one luminance transmittance and a sky reflection. Sorting whole runs is approximate when panes overlap. Both `material` and `surface` expose `sheen` (default 0) and `sheen_roughness` (default 0.5). Cloth uses Charlie sheen with the same roughness convention as the path tracer.
- **Fine surface detail.** Each renderer bakes a 256 × 256 tile of short strokes, straw colour, mineral grains and pores into four linear channels. Its nine mip levels take 341 KiB. The mesh shader samples it with explicit gradients and up to 4× anisotropy. Different rotations and scales overlap on matt, patterned surfaces, so cut blades give way to clumps and then broad changes in the lawn. Rough masonry and bark use the mineral channels. A 64³ RG8 volume with mipmaps (585 KiB) carries the two interleaved channels from the Three.js stone generator, seeded with 4787. Bedding follows each rock in object space while weathering follows the waterline. Positive relief on the road and banks resolves aggregate and crossed splinters. The same signal drives colour, roughness and relief. A fourth, wider sample gives the lay of short grass down to grazing angles. Rough green surfaces with sheen and a world-space noise or stripe pattern retain their diffuse colour there. The blade tips catch warm backlight. The effect fades on wet ground, bare soil and vertical faces.
- **Rigid props.** A multi-material model with three or more materials, at most 32 placements and at most 98,304 polygon corners in total keeps its connected panels at all distances. Plants retain their own simplification rules. Large fixed meshes separate opaque groups of 256 triangles for culling while preserving the authored order inside each glass run.
- **Interior light.** The `light_room` primitive mask opts fixed geometry into a world-space grid of sky visibility and indirect lamp light. Barriers close links between neighbouring probes so a thin partition can block a ray. The grid starts at 0.33 m spacing, expanding to fit 320,000 cells. It survives time-of-day changes. Altering tagged geometry, its emitters, the painted terrain or the forest invalidates the bake. Up to eight coplanar window groups transmit sun and reflect a panoramic estimate of the actual terrain and crowns. The shared panorama is seen from the largest opening, so close objects lack exact parallax. Teven marks the clubhouse walls, fittings and glazing. A diffuse return from the ground outside the largest opening follows the projected size of the pane, cloud cover and sky visibility in the room. The satin coating of the shop counters reflects a broad image of the opening. Filtered wood grain follows the length of the boards.
- **Photographic grade.** The viewer and the Three.js landscapes share the ACES SDR table and the exposure gain and foliage chroma compression in `crates/wurld-gpu/src/aces-camera.json`. Both measure the lens radius in picture heights. In scene-linear light the camera applies exposure, a gentle radial fall-off and selective compression of green chroma. It samples the logarithmically shaped 48³ table once. Only sRGB attachments need the result converted to display-linear values before the hardware encodes them. The default native look uses AgX without the lens fall-off.
- **Reflected light on stone.** The water-height map also stores undilated coverage and the two slopes of the surface. A downward-facing overhang can receive reflected daylight. The shader traces the reflection of the sun to the local water plane, checks the actual surface height and coverage there, then samples tree, terrain and cloud shadows. Soft light from the banks and sky follows the visible footprint below the stone. The bank wetness margin cannot reflect the sun. The main and mirrored views use the same approximation. It uses the mean water slope and omits wave caustics.
- **Water optics.** A river transports the wave field in `water_st` and rotates the slope by the local current. Other surfaces use world positions and the uniform flow. Flowing reaches distinguish direct and diffuse returns from suspended sediment. Absorption accounts for the submerged path and vertical depth, and specular highlights on the bed lose strength below the wetting line. The renderer evaluates eight [dispersive waves](https://developer.nvidia.com/gpugems/gpugems/part-i-natural-effects/chapter-1-effective-water-simulation-physical-models) once per fragment. The pixel footprint along each wave determines how much [unresolved slope variance](https://evasion.inrialpes.fr/Membres/Fabrice.Neyret/images/fluids-nuages/waves/Jonathan/articlesCG/real-time-realistic-ocean-lighting-using-seamless-transitions-from-geometry-to-BRDF-10.pdf) goes into the reflection lobe. At the temporal tiers `water_optics.wgsl` projects a reflection ray once, tests depth along it, refines the crossing, and blends uncertain hits into the sky. Rough surfaces need fewer steps, following the [FidelityFX reflection strategy](https://gpuopen.com/manuals/fidelityfx_sdk/techniques/stochastic-screen-space-reflections/). This is a fragment shader with no SDK dependency. The refracted path rejects foreground objects and uses the path tracer's per-channel extinction for the bed. Air-to-water Fresnel averages both polarisations for an index of 1.333. In moving water the current carries a field of filtered short crests. Unresolved energy widens the glints. In clear shallows the refracted hit samples small, fixed gravel deposits which fade as the footprint widens.
- **Off-screen reflection.** On native, WebGPU and WebGL, `auto` and `high` also render opaque geometry from an unjittered mirrored eye near visible water. Before the wet-bank expansion, each occupied 4 by 4 block supplies its mean elevation and two surface derivatives. A continuous fit over the nearby visible channel gives the mirrored eye and clipping plane the same local tilt. Flat stretches keep their exact elevation as the camera moves. The reflection fades with distance from 30 to 55 m and with height error from 0.07 to 0.52 m. Its longest edge is capped at 1024 pixels, with at most half of the main resolution on each axis. The mirrored projection shares the unbounded depth of the main camera. Projecting the shadow box onto its forward axis gives a finite region for selecting casters. The reflected draw list targets 1.85 million triangles at `auto` and 2.85 million at `high`, limited by the main budget. There is room above the target for terrain, buildings and the reflected treeline to coexist. Wet stone retains its mineral colour, staining and diffuse shelter in both views. Unchanged stills reuse the image. The shader blends its coverage with screen-space hits, clouds and sky. One plane approximates sloping reaches and does not reflect glass. Each water mesh stores bounds for successive groups of 32 triangles. When no reach intersects the current view the renderer skips the mirrored view and the HDR copy. Water alone in a temporal tier needs no further transparent pass. Mirror and screen hits return premultiplied light and coverage. An opaque reflection skips both sky samples. Where a ray misses the geometry, its direction picks up the rendered clouds if all four taps are clear sky. The solar disc belongs to the specular highlight. Other misses see the sky sheet, atmospheric extinction and the channel horizon.
- **Wet banks.** `field::WaterLevels` rasterises the water surfaces to a 512 by 512 map of levels, spread a few metres outwards; a surface within 0.28 m above the water beside it darkens and smooths as in the path tracer. `set_rain` wets what faces up and puts rings on water.
- **Wind.** `flat::flatten` gives every placement the plant it belongs to (the outermost geometry with a wind rig or `flex`: where it stands and its height). `wind.wgsl` sways each plant about its cooked pose, sends gust fronts downwind and flutters small parts, from `Renderer::set_wind` and the time given to `render`: no cook. Shadows sway too.
- **Depth of field.** The lens pass samples the local circle of confusion on a golden-angle spiral. It skips discs below one pixel in diameter and uses fewer taps up to a radius of 2.5 pixels. A fixed spatial rotation avoids shimmering after temporal resolve. Signed radii in the focus target’s alpha channel keep opposite sides of focus apart. Four bilinear taps in the final pass smooth neighbouring discs with similar radii. In-focus pixels bypass this filter. The realtime parity test uses two striped charts, one and four metres from the lens. They have the same projected size. Changing focus must reverse which one has greater contrast.
- **Light meter.** `meter.wgsl` reads the finished scene at 48 by 27 points into one pixel, by the rules of `wurld_render::comp::meter`: the middle counts most, highlights are held back, dim light is followed half of the way. Glow and the tone map multiply by it. With photographic grading on the temporal path, the same taps read depth from the history alpha. When there is both a bright low-sun sky and a broad stretch of distant ground, the meter allows up to 0.72 extra stops. The sky and the land share the bright rim of scattered daylight along the horizon. During a continuous move the meter takes ten per cent of the change in stops each frame. A large jump in position, orientation or zoom starts a new exposure, temporal history and detail selection on the first frame. The travel threshold grows with subject distance so a fast aerial move can keep its history. The viewer enables the meter and requests `setLook({ photo: true })`. This calls `Viewport.setPhotoGrade` and `Renderer::set_photo_grade` to select the ACES output transform. Grading and metering can be switched independently, both off by default in the native API.
- **Render scale and timing.** `set_render_scale(0.25..2)` draws the scene smaller and scales it at the end; `RenderStats::passes` gives GPU microseconds for shadows, opaque, effects, transparent, resolve and post where the device has timestamp queries (`measured` is false on WebGL2), a frame or two late; `accumulated` counts frames averaged into a still, so a host can stop drawing at `STILL_FRAMES`.

**Parity with the Three.js renderer in `legacy/`.**

| Feature | Legacy | Now |
| --- | --- | --- |
| Contact shadow, ambient occlusion | depth-based, accumulated | done (`auto`, `high`) |
| Accumulation of jittered frames | many shifted frames averaged | done: temporal pass with motion vectors and clamping; clean still when nothing moves. Moving meshes use the preceding pose and placement. Geometry replaced through `set_scene` still has camera motion only. |
| Water reflection | planar, mirrored camera | local mirror and screen-space rays on native, WebGPU and WebGL2, with sky fallback |
| Water refraction, depth colour, shore | yes | done, WebGL2 too |
| Sun glitter, ripples, rain rings | yes | done; `add_ripple(position, time, strength)` |
| Wet banks | yes | done, as the path tracer |
| Mist with sun shafts | marched through cascades | done; needs the scene's fog |
| Clouds | volumetric, own field | done: the path tracer's field, half size |
| Cloud shadows | advected map | done |
| Tree shadows, leaf translucency | cascades, canopy map | four cascades, canopy field and thin-sheet translucency |
| Distant trees | atlas impostors | whole trees with simplified wood, filtered prints of the leaf shoots and area-weighted cards (see "Large scenes") |
| Wind | vertex shader | done, without the per-joint rig: whole-plant sway, boughs and flutter |
| Depth of field | thin lens | done |
| Glow | yes | done |
| Reflections indoors | mirror texture | missing: glossy surfaces mirror the sky |
| Shadows from local lights | some | missing; lights are now the 16 that matter most to the view, unshadowed |
| Rain | streaks, wet ground, covered spaces | partly: wet ground, puddle gloss, rings; no streaks, no dry under roofs |
| Dynamic resolution | yes | done as a hook: `set_render_scale`; the host decides |

The light scale is the path tracer's: a white surface facing the sun at intensity 1 has radiance 1. Depth is reversed and infinite, so a 3 km golf course and a daisy in front of the lens both resolve.

**Updates.** `set_scene` compares what it is given with what it holds. Meshes are kept by the address of their `Arc<Geometry>`, so a geometry the evaluator's cache returned again is not uploaded again; materials are one buffer, rewritten only if a byte changed; each mesh's instances are hashed and their buffer kept when the hash is the same. Moving the sun or changing one material uploads a few hundred bytes. `RenderStats` reports what was uploaded and drawn.

**Moving meshes.** `scene_output.actors` takes one geometry and includes it in the ordinary scene for exports, Studio and stills. The moving viewer detaches that wire and sends its name to the worker. `Engine::cook_actors` uses `Evaluator::fork` to share immutable terrain results while ageing the pose cache separately. `Viewport.setActors(session, node, frame, fps, seed)` updates a small opaque polygon stream and passing an empty name clears it. `Renderer::set_actors` keeps the stream during relighting and clears it on `None`. It culls the meshes independently in each pass, including shadows and the water mirror. Identical poses retain history. Point-skinned meshes with shared topology and material assignments can update the vertex range alone. A single full joint weight reuses that joint's rigid transform.

For temporal rendering the GPU saves the moving vertices and instance transforms after drawing a changed pose. More than one update can arrive between draws. Only the last submitted pose supplies motion vectors, combining local deformation with the motion of the placement. The static terrain and forest have no extra vertex streams. A changed mesh layout or placement list falls back to camera motion for one frame. Rebuilding an identical prop, for example when a ball starts to roll, keeps the correspondence.

A negative square root of depth in the motion buffer identifies an actor pixel. Squaring still recovers depth on WebGL2. The temporal pass carries the sign into history only for motion greater than one pixel relative to the camera. On the following frame it can discard a passing club’s contribution to newly exposed ground and use colour disagreement to distinguish the shaft from clothing at a similar depth.

Teven streams its golfers and balls at 24 Hz in wide views. During the first three seconds of `tee` and `putting` the viewer samples the closest 120 Hz pose at most once per rendered frame. The renderer advances wind and water independently. The actor evaluator keeps three generations so a held spectator pose can reuse its solved clip and clothing across the next tick, even after a repeated frame. The GPU stream retains triangle indices for point meshes with shared or identical connectivity and material assignments. Bounds follow each pose and only changed placement buffers are uploaded. The first reveal and a glide to a named view hold the action. Selecting a view or resetting restarts it. Flight playback, pause and scrubbing use flight time. A still with `at` uses its exact subframe. Motion vectors for the moving stream currently track the camera only. For the moving viewer, final `wind` passes using the standard place channels feed their rest geometry to the GPU. This avoids bending the vegetation twice. The still and Studio paths keep the graph wind.

After building the site, `cd web && node test/viewer.mjs --teven` exercises the production viewer on WebGPU with Playwright. Set `CHROME` to a specific browser executable if needed. The run checks the change of pose on the tee, restart at the ninth, several camera transitions and seeking a paused flight. It logs the viewer's frame rate at 1280 by 720 with the scale fixed and saves screenshots in `web/test/out`. These are delivered frames including the worker and presentation. The renderer's GPU timestamps measure individual passes and can overlap.

**Large scenes.** A place can hold more than fits on a GPU: `fernwater` places 353 million meshes, counting every leaf. These steps bring that down to a frame:

1. **Flattening** (`flat.rs`). `flat::flatten(root, budget)` resolves nested instancing to at most `GpuSettings::instance_budget` placements (3 million natively, 1 million in a browser). A plant that sways, has 32 leaves or more and stands in at least three places is kept whole: one placement, whose leaves are listed only when a view wants them. Placements of the same plant in the same pose share one `Pose`. The rest are counted first (`Geometry::census`, which never builds the list) and share the budget by water-filling: meshes placed a few times are all kept, and the commonest are thinned at random and enlarged, at most four times, so their total area stays what it was. Fixed opaque meshes of 16,384 triangles or more keep one vertex buffer and split each material into spatial patches in Morton order. Transformed bounds let the camera, each shadow cascade and the reflection skip invisible patches. Neighbouring ranges can merge across a small gap to save a draw. The patches share the instance budget and keep identical geometry along their edges.
2. **Simpler copies** (`lod.rs`). Each mesh of any weight gets up to six copies, for 256 pixels on screen down to 8, by merging the vertices that share a cell of a grid. A whole plant gets its own six, from 384 pixels to 12: its wood simplified the same way, and one to four area-weighted samples from each spray of leaves. The samples have tapered, folded outlines and a normal whose length records the spread of leaf directions. Limiting the projected area of each card keeps large triangles out of the silhouette. Wood that is only seen from close by is uploaded when a view first wants it.
3. **Choosing** (`cull.rs`). Instances are sorted along a Morton curve into a tree of chunks with bounding spheres, in an order that thins evenly when only the first part is drawn. For each view (the camera and each shadow cascade) `cull::select` walks the trees, skips what is outside the frustum or below 0.6 pixels (2.5 in shadows), and picks a copy for each instance by its size on screen. Small instances are thinned, the kept ones growing to cover the same. Near plants retain their individual shoots. A compatible shoot fades from geometry to its own filtered print over the interval from about 114 to 96 detail pixels. Whole-tree transitions take precedence over this fade. The camera chooses each tree individually and cross-fades between adjacent copies with complementary dither over the last 16% of the transition distance. The vertex shader updates the fade even when the selection is reused. A moving camera preselects both sides up to a quarter of a fade early, in either direction, for individual shoots and complete trees. A cached view expires at the next transition that has no partner in the list. The last cluster is for crowns smaller than seven pixels in the camera or its reflection, even at a reduced detail budget. Light views select by projected size on the shadow map. The previous detail budget holds across small cost changes. Stills and hard cuts choose from scratch. At the hard limit the cheaper complete tree wins. Shadow views choose one copy and keep crowns down to one shadow texel. The light grid sets the threshold for retaining trees in both the cost estimate and the draw list. Palm fronds retain their tapered leaflets and original bark before thinning to finer strips and then sprays. Their transitions use the same complementary fade as the other trees. Section samples near the base and farther up the trunk keep the distant stem rooted. Grass clumps spread across the ground as they thin and lower their tips as individual blades fall below a pixel. The sward and terrain share a slope-dependent estimate of how much sun the blades intercept. This keeps a steep cut bank from brightening as the tips disappear. Visible wood and leaf sprays go straight into one list per draw and level. Prior run counts reserve space for large lists and the temporary transforms. No previous transforms are retained for this step.
4. **The budget.** At `smooth` the target is capped at 750,000 triangles plus one per internal pixel, up to 2.5 million. At `auto` both the allowance and the rate double. The viewer therefore saves vertex work as it scales down. The requested `triangle_budget` still takes precedence when smaller, and zero disables the soft target. High uses the requested budget directly. Bisection chooses a detail multiplier for screen sizes. If that is insufficient to meet the hard ceiling `triangle_limit`, the renderer thins the smallest instances first.
5. **Drawing.** A compact buffer holds the selected instances. Each run of the same copy shares a draw. At one sample per pixel the renderer draws solid runs first, then runs with alpha cutouts, aggregate leaf sprays or a live tree fade, all in one render pass. The solid fragment entry point never discards a fragment, enabling [early hidden surface removal on tile GPUs](https://developer.apple.com/videos/play/wwdc2020/10632/?time=676). Both paths share material filtering and lighting. Multisampled views use the original single pass through the runs to preserve edge coverage. A view is kept while the camera moves less than a margin and chosen anew when it rests, so a still depends only on where it was taken from.

**Curves and particles.** Ribbon vertices (two per curve point, 64 bytes each) are made from the geometry at every `set_scene` and streamed into buffers of at most 64 MB, one draw each; nothing relies on a device allowing large buffers, and no second copy is kept. Over `GpuSettings::curve_budget` vertices (16 million natively, 4 million in a browser; the cast's hair is 25 million) every mesh's curves are thinned by the same fraction and the kept ones widened to cover the same, by at most 8 times. Meshes that left the scene are freed before new ones are uploaded.

Tests (`cargo test -p wurld-gpu`) render on any adapter; with no GPU they use Mesa's software Vulkan: `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`. `WURLD_TEST_IMAGES=<dir>` writes the frames they check as PPM files, and `WURLD_REQUIRE_GPU=1` fails instead of skipping when no adapter is found.

### The browser API (`wurld-web`)

`Engine` (plain Rust, tested natively in `tests/session.rs`) does the work; `Session` is its thin wasm-bindgen wrapper. Everything crosses as JSON text. Calls that fail in ordinary use return `{"ok":false,"error":{kind,node,top,param,input,message,text}}` rather than throwing; `top` is the node of the open graph the error is in or under, so an editor can mark it.

| Call | What it does |
| --- | --- |
| `node_catalog()` | The schema of every node type: inputs, output, parameters with ranges, choices and docs |
| `addAsset`, `addPlace`, `addData(path, bytes)` | Load library files; `assetSchema(id)` is an asset as a node type |
| `setGraph(json)`, `updateGraph(json)`, `graphJson()` | Open a graph; replace it after an edit, keeping overrides and the cache |
| `setParam(node, name, json)`, `setOverride(name, json)` | Edit one parameter of a node, or of the graph itself; `null` restores the default |
| `check(frame, seed)` | Validate without cooking |
| `groundMap(n, min_x, min_z, size_x, size_z)`, `routes(step)`, `subjects()` | For a viewer, from the last cook: the ground as three `n` by `n` grids (height; cover, positive for trees and negative for structures; water level or NaN) behind an 8-number header, over the whole scene or a window; every route sampled as poses; the bounds of every subject. `ground.rs` |
| `cookOpen(frame, fps, seed, node)` | Cook the output, or any node: summary, type, per-node times, and what the scene holds (bounds, cameras, routes, counts) |
| `loadStory(json)`, `storyFrame(time)`, `closeStory()` | A story's shots; cook the shot at a time and get its camera, captions and fade |
| `toJs(json)`, `graphHash(json)`, `scriptMathNames()`, `scriptMath(op, a, b)` | Free functions for scripts: a graph as the script that makes it, a graph's hash, and the `libm` maths the script host installs |
| `exportObj()`, `exportGlb()`, `render(...)` | The last result as OBJ or GLB; a path-traced still as RGBA bytes |
| `await createPathTrace(session, w, h, samples, cameraJson, time, device)` | A progressive path trace of the scene on show; see "Path tracing in the browser" |
| `createViewport(canvas, w, h, webgl)` then `render(session, camera, time)`, `resize`, `setExposure`, `setAutoExposure`, `setShadows`, `stats` | The realtime renderer on a canvas or an offscreen canvas |
| `setQuality('smooth'\|'auto'\|'high')`, `setRenderScale(s)`, `setWind(speed, bearing, gustiness)`, `setWindFromPlace(session, time)`, `addRipple(x, y, z, time, strength)`, `setRain(0..1)`, `setFocus(fstop, metres)` | The viewport's settings: see "Quality". `stats()` also gives `quality`, `accumulated`, `render_width`, `render_height` and `passes` |

A value that is not a scene still shows: geometry in a neutral studio, a height field as its mesh, a material on a ball (`preview.rs`).

Cooking is one call that runs to completion, so a host keeps its interface live by running the session in a worker and drawing to an `OffscreenCanvas` from there. Results are cached by hash between cooks, so an edit recooks only what depends on it, and a cook whose scene is the same `Arc` as before uploads nothing. Cook times in the browser come from `performance.now` through `wurld_graph::set_clock`, because wasm has no clock of its own.

**Path tracing in the browser.** `createPathTrace` returns a `PathTrace` (wasm only; the CPU half is `trace::CpuTrace`, tested natively). `device` is `auto`, `gpu` or `cpu`:

- With WebGPU (`gpu`, or `auto` on an adapter that is not software) it is `wurld_gpu::pt`: each `await trace.step(n)` adds `n` samples to every pixel (0 picks: 1, then 4) and resolves to the progress when the GPU has done them; the picture sharpens as a whole.
- Otherwise it is the CPU path tracer in wasm (`wurld_render::tiles`): each `step` traces one more 32-pixel tile at the full sample count. A finished frame is, bit for bit, what `render` gives. `auto` also lands here when the scene does not fit the GPU's buffers.

| Call | What it does |
| --- | --- |
| `device()`, `adapter()` | `gpu` or `cpu`; the adapter's name |
| `await step(budget)` | A little more work; resolves to `progress()` |
| `progress()`, `done()` | 0 to 1: samples of those asked for, or tiles of the frame |
| `await pixels()` | The picture so far through the default grade: RGBA8, sRGB; `putImageData` shows it. CPU tiles not traced yet have alpha 0 |
| `tileCount()`, `tileRect(i)`, `renderTile(i)`, `putTile(i, rgb)` | CPU only, for several workers: each worker cooks the same scene (cooking is deterministic) and makes its own trace; `renderTile` returns a tile's linear RGB as a `Float32Array` without keeping it, and the worker that gathers the frame takes it with `putTile`; `step` skips tiles already there |
| `free()` | Releases the scene and buffers |

`createPathTrace` builds the BVH (and on the GPU compiles the shader), which takes seconds for a large place: call it in a worker. A trace is of the scene as it was when made; make another after a cook. `crates/wurld-web/test/pathtrace.html` is the whole API in a page (`?device=`, `size=`, `samples=`, `workers=`), and `node crates/wurld-web/test/pathtrace.mjs` builds the wasm, serves the page to headless Chromium and checks that tiles, two workers and `auto` give the same bytes; `--gpu` adds WebGPU and compares it with the CPU, for a machine with a GPU.

`tools/check-wasm.mjs` still proves the wasm build computes what the native build does. wasm-bindgen is pinned (`=0.2.131` in `crates/wurld-web/Cargo.toml`) and the CLI must be the same version.

### WURLD Studio (`web/`)

```sh
cd web
npm install
npm run dev        # cargo (wasm32, release) + wasm-bindgen + library index, then Vite on :5173
npm run build      # the same, then a type check and a static site in web/dist
npm test           # script parity with native, then the studio, viewer and landing page tests against web/dist
```

`scripts/build-wasm.mjs` builds the engine into `src/engine/pkg`; `scripts/build-library.mjs` copies `library/` into `public/library` and writes `index.json`: every asset, place and story with its header and parameters, and every data file with its size. The app fetches the index and the graph files at start and data files (a survey, a character) when a graph names their folder.

The studio is a code editor beside a live viewport. The script is the document: it is evaluated as you type (about a fifth of a second after the last key), the graph it makes is cooked, and the viewport and the parameter sliders follow. The graph is a read-only inspector behind a tab.

The pieces, all plain TypeScript:

| File | What it is |
| --- | --- |
| `src/script/host.ts`, `worker.ts`, `runner.ts` | Scripts: `wurld.js`, `harden.js` and `host.js` are imported from `crates/wurld-script/js` as text, so the browser runs the very files the native host embeds. A script runs in its own worker, which is ended and replaced if it has not finished in 4 seconds. With no workers (`?inline`) it runs on the main thread, unhardened and with no time limit. |
| `src/ui/code.ts` | The editor ([CodeMirror 6](https://codemirror.net), MIT). Completions come from the node catalogue: node functions (adding the import), chain methods after a `.`, and a node's parameters inside its `{ }`, each with its documentation, default and range. Hovering a node function shows its documentation. Errors are marked on their line. |
| `src/engine/host.ts`, `worker.ts`, `client.ts` | The engine's host (session and viewport), the worker that runs it, and the promise API the app uses. With no `OffscreenCanvas` the same host runs on the main thread (`?inline`). Only one cook runs at a time; while it runs the newest request waits and older ones are dropped. |
| `src/state.ts` | The document (the script, and the graph it last made), selection, overrides, cook results. `Store.readOnly` is set: edits to the graph are refused with a pointer to the script line that makes the node. |
| `src/layout.ts` | Places nodes that have no `ui` position: sources at the top, each node below what it reads. |
| `src/ui/graph.ts`, `palette.ts` | The graph inspector |
| `src/ui/params.ts`, `controls.ts` | The parameters panel, generated from schemas |
| `src/ui/viewport.ts` | The canvas, the orbit camera, the scene's views, the heads-up display |
| `src/ui/library.ts`, `timeline.ts` | The library browser; frames and story shots |

How it works: a script that evaluates gives a graph and the line of each node; the graph is sent to the session with `updateGraph`, so overrides and the cook cache survive an edit and only what changed recooks. A script error, or a graph error mapped back to its line, is underlined in the editor and shown in the status; the viewport keeps the last graph that worked. The right-hand panel shows the graph's header, its promoted parameters as sliders (overrides for the session; the default is in the script's `params`) and what the scene holds. Opening a library file opens its script if it has one, and otherwise the JSON converted with `toJs`; "Add to script" in the library inserts an `asset("id")` line. Save writes the `.js`; Export also writes the compiled graph JSON, OBJ and GLB.

In the graph tab data flows down, inputs on a node's top edge and its output on the bottom. The coloured edge is the node's category, the blue tab is the display flag (any node can be looked at; this is for the session and is not written to the script), the amber underline is the output. Cook times sit to the right of each node; an error turns its node red. Selecting a node shows its parameters and documentation and moves the editor to its line.

**Render** path traces the current view as a still over the viewport. Its hook is `renderStill` in `src/main.ts` and the `pathTrace` capability in `src/engine/host.ts` (both marked `RENDER HOOK`): the button is hidden when the engine has no render call, and today it calls `Session.render`; a progressive path tracing API replaces the body of that hook.

Keys: `Ctrl+Space` complete, `Ctrl+Z` and `Ctrl+Shift+Z` in the editor, `Ctrl+S` and `Ctrl+O` for files, `?` for the list; with the editor not focused, `Space` play, `,` and `.` step, `F` frame, `/` search the library. Below 860 pixels wide the viewport is on top and Code, Graph, Parameters and Library are tabs under it.

The studio is `studio.html` (it was `index.html` before the landing page). URL options: `?open=<library id>` opens an asset or place, `?story=<id>` plays a story, `?webgl` forces WebGL2, `?inline` runs the engine and scripts on the main thread, `?fresh` ignores the remembered session.

`npm test` runs `web/test/parity.mjs` (see "Scripts"), `web/test/smoke.mjs`, `web/test/viewer.mjs` and `web/test/landing.mjs`. These checks use software GL by default. Set `WURLD_BROWSER_GPU=1` for a local hardware run and optionally point `CHROME` to a browser executable. The smoke test drives the built studio in headless Chromium, where it waits for `pebble-flat` to open as code, cook and draw, checks the script's graph hash against the native one, moves a slider and edits a number in the code and checks the picture changes each time, checks completions for node names and parameters, checks a wrong parameter, a syntax error, an endless loop and a bad expression are each reported on their line while the viewport keeps its picture, looks at the graph tab and checks it refuses edits, renders a still, plays a story frame, opens a JSON asset as a script that makes the same graph, loads the phone layout, and fails on any console error. Screenshots go to `web/test/out/`. Playwright must be installed already; the script does not install it.

### The site and the landing page (`web/index.html`)

The site in `web/dist` includes `index.html` (the landing page), `studio.html` (WURLD Studio), `viewer.html` (the Rust viewer) and `explore/index.html` (the Three.js viewer). Every URL is relative and Vite's `base` is `./`, so the site is plain static files that work from a sub-path such as `/wurld/`. `.github/workflows/pages.yml` builds it with a pinned toolchain and wasm-bindgen and deploys it to GitHub Pages; it runs by hand only (`workflow_dispatch`). `vercel.json` does the same on Vercel at every push, with the repository's root as the project's root directory: its machines have Node but no Rust, so `scripts/vercel.sh install` fetches pinned versions of Rust, wasm-bindgen and ffmpeg, and `scripts/vercel.sh build` runs `npm run build`. Cargo's files are kept in `.vercel/cache`, which Vercel restores at the next build (about 630 MB).

The landing page opens on the second green at Teven. The three selectable panoramas and two details in `web/src/explore/stills/` are frames of the Three.js scenes with the same display transform and camera as each destination. `web/src/landing/worlds.ts` switches the panorama, destination, flight and Rust viewer link together. Buttons, arrow keys and horizontal swipes select a place. Only entering the place loads Three.js. The two detail views open the flowering poinciana and the ninth green during a passing shower.

`web/scripts/build-explore.mjs` uses a separate Vite build for `web/src/explore/`. It imports the original viewer and styles directly from `legacy/`, resolving Three.js and its peers through the web lockfile. Output, surveys, audio, source credits and stills go to the generated `web/public/explore/`. This keeps the venue and landscape shader changes isolated from Studio. Run `npm run explore` in `web/` to rebuild just this part. The world menus link between the two renderers for Teven, Fernwater and the Warren View. Each renderer opens its own initial camera and controls. Vite serves `/explore/` as `explore/index.html` in development so the credits page can link back to its own viewer. In Three.js still mode the loading veil disappears immediately when the world is ready for capture.

**Three.js landscape.** The build passes in `web/scripts/` intercept the original modules in memory. They fail if a hook no longer matches exactly once. `forest.mjs` shares the seeded planting routine with the survey compiler, adds distant wooded ridges to the same template list and uses overlapping, complementary coverage when switching between geometry and the crown atlas. The size of each batch comes from the local peak count for that form. Shadows and the reflection use their own lists.

`web/src/explore/lighting.js` keeps the two moving sun projections on a fixed scale, follows them with a cached map across the course and sweeps the surveyed ground and canopy from the light to shade the surrounding valley. Each cascade derives its bias and penumbra from its texel size. `landscape.mjs` keeps neighbouring terrain for the shadow cameras and extends the reflected reach, tapering the influence of distant sections of the creek on the mirror plane. `sward.mjs` coordinates blade density, the surface beneath the blades and the shadows through the handover. `stone.mjs` applies damp lines, joints, grit and moss to the bridge and river banks. Run `node test/landscape.mjs` in `web/` to check shadow extents, the horizon sweep and planting capacities.

**Three.js display.** The site build installs the landscape and venue output stages in memory. The archive stays read-only. Colour remains scene-linear Rec.709 through lighting and bloom. A luminance-preserving adjustment moderates saturated yellow-greens. The outdoor camera defaults to f/4. Smooth mode uses its pinhole and `fstop` still overrides either mode. Only grain and output dithering follow the landscape transform. The venue keeps its lens vignette.

`tools/colour/aces.py` samples the [OpenColorIO CG config](https://opencolorio.readthedocs.io/en/latest/configurations/aces_cg.html) version 5.0.0 for ACES 2.1. It explicitly converts the scene to [ACEScg](https://docs.acescentral.com/encodings/acescg/), then applies the ACES 2.0 SDR 100 nit Rec.709 view for the sRGB display. The lights and material numbers remain in their authored primaries. `crates/wurld-gpu/src/aces-sdr.rgba` contains the evaluated transform, with red varying fastest. The shaper maps each non-negative channel to `log2(1 + 64 × channel) / 13`. A trilinear sample between texel centres of the 48³ unorm table returns encoded sRGB. Automatic texture decoding would apply the wrong transfer function. The table is 432 KiB. Run `uv run tools/colour/aces.py --check` to compare it with 120,000 OCIO samples and a neutral ramp. Omit `--check` to regenerate it. Site builds need neither OCIO nor Python.

`web/src/explore/stone.js` shades each bank stone in local bedding coordinates. Weathering uses the world-space water line, directional fractures and pore relief. A separate mulch material follows sloping beds. The materials reuse the existing mipmapped mineral volume. Run `cd web && npm run explore && node test/explore.mjs` with Playwright and WebGL2 to check all three places, including failed WebGL draws and empty frames. Add `--stills test/out/explore` to render all five pictures for inspection before replacing `src/explore/stills/`.

When the oak example enters the viewport, `web/src/landing/main.ts` opens `library/places/landing-oak/place.json` (one `plant/english-oak` at `lod` 2 in an 84 m `ground_cover` meadow at `lod` 3, both through `wind`) on the same engine worker as the studio, and shows lines of `place.js` with the defaults of its four parameters (`age`, `seed`, `hour`, `wind`) as number fields; a change is a `setOverride` and a cook. The oak cooks on first view and again after a parameter changes. The renderer advances wind between cooks.

Hardware and unidentified adapters keep the script’s settings and up to two million pixels. When the reported adapter is a software rasteriser such as SwiftShader, llvmpipe or Microsoft Basic Render, the page limits the live picture to about 220,000 pixels, sets the oak to `lod` 3 and caps the meadow at 11,500 clumps. The page labels this preview and waits for the renderer to report a frame before requesting another camera update. Only the landing page applies these overrides. The script in Studio retains its full detail.

- `public/landing/oak-poster.webp` is a path-traced still of the same script and camera (`public/landing/LICENCE.md` has the command). The canvas fades in over the poster on the first frame. The stage sits beside the script on wide screens and above it on phones. The live lens narrows when the stage is wider than 16 by 9 so the pictures line up.
- Drag or the arrow keys orbit; the wheel and vertical swipes are left to the page (`touch-action: pan-y pinch-zoom`). With reduced motion there is no sway and no wind clock: one cook, then one for each change. Off screen or in a hidden tab the page stops cooking.
- With neither WebGPU nor WebGL 2 (`?nogl` pretends) the poster stays and the status line says why.
- **Path trace this view** shows only when the engine has `Session.render`; it traces 512 pixels wide at 8 samples on the CPU in the worker, which blocks the live view until it is done. It does not use `createPathTrace` yet, so it is not progressive and never uses the GPU.
- The gallery features landscapes, architecture and vegetation. The two viewers credit their sources separately in `explore/credits.html` and `credits.html#teven`. The character library remains available in Studio.
- `window.wurldLanding` holds what the test reads: `live`, `error`, `cooks`, `firstFrameMs`, `cookMs`, `stats`, `values`, `paused`, `traced`, `snapshot()`.

`web/test/landing.mjs` (part of `npm test`) serves `dist` under `/wurld/` to headless Chromium at 1440 by 900 and 390 by 844 and checks world selection, flight links, the deferred engine load, the poster, the fade to live, the triangle count, that the wind, `age`, `hour`, a drag and the arrow keys each change the picture, that the wheel scrolls the page, the path trace, the pause off screen, reduced motion, the message without WebGL, that `studio.html` opens, sideways scroll and console errors. `--shots <dir>` chooses where its pictures go.

### The viewer (`web/viewer.html`)

The viewer carries each named camera’s aperture and focus into navigation. A glide interpolates the aperture diameter at a given focal length, treating zero as a pinhole. The distance to the focal plane stays proportional to the distance to the orbit centre during zoom. The first tee, the ninth green and the grass view at Teven use these settings. `?fstop=0` disables blur, and a positive value overrides the aperture for all views. Only the temporal quality modes apply lens blur.

A place full screen, to visit and not to edit: the controls of the previous Three.js viewer (`legacy/`) on the realtime renderer. `viewer.html?world=<place id>`; the studio's **View** button opens the place it has open, and the viewer's Places panel links back (`studio.html?open=<id>`) and to the landing page (`./`). Every URL in the site is relative, so it runs from a sub-path such as `/wurld/`. The code is `web/src/viewer/` (`main.ts` the app, `nav.ts` the camera, `ground.ts` walking and picking, `map.ts`, `ui.ts`, `sound.ts`, `globe.ts`, `viewer.css`), plain TypeScript on the same engine worker as the studio.

How it stays cheap: the place is cooked once. The clock and weather are graph parameters (`hour`, `day`, `weather`; the date is the `sky` node's) set with `setOverride` or `setParam`, and the evaluator's cache then recooks only the `scene_*` nodes: about 13 ms for a new hour in Fernwater. Walking, picking, the map and the water sound read `groundMap` grids (256 cells over the place and 640 over its centre), not the meshes. Glides and flights follow the real clock, so a slow frame rate does not slow them.

Keyboard travel follows the timestamps of the key changes and animation frames. Even a press and release between frames moves the camera. The viewer follows the ground in steps of at most 1/60 s and caps a stall at half a second.

Resolution timing starts at the first submitted frame and restarts after hiding the tab, resizing the window or changing quality. Two one-second readings below 24 fps reduce resolution by one step. Auto only steps below 480 pixels on the short side at less than 16 fps. Four readings above 26 fps restore a step from below that size, above 38 fps restore a step towards native CSS resolution, and above 50 fps restore supersampling. Smooth uses the 24 and 50 fps thresholds throughout. High, stills and an explicit `ratio` keep their requested scale.

Parity with the previous viewer:

| Feature | State |
| --- | --- |
| Orbit, zoom, pan, pinch and two-finger pan; `WASD`, `QE`, arrows, `Shift` to go faster | Done |
| Walk (`T`): eye height 1.68 m over the ground and over water, kept out of the ground | Done |
| Double-click, or click the map, to go there | Done |
| Named views (the scene's cameras) with smooth moves and number keys; `R` and `Escape` return | Done; a glide, not a dissolve |
| Flights along the scene's routes: timeline to scrub, pause (`Space`), take control, rejoin | Done; a place with no route gets a "Look around" orbit |
| Follow a subject | Partly: places with a `subject` (Tiny Walk); moving subjects are recooked live only where a cook takes under 4 s |
| Clock, date and weather | Done for the parameters a place promotes; the weather choices are the new sky's (no "passing showers") |
| Map drawn from the scene, with views, routes and where you are | Done |
| Place chooser; seed and "New landscape" | Done |
| Share link (`world, view, hour, day, weather, seed, quality, ratio, fstop, still, fly, at, people`) | Done for the listed controls except `people`, which stays in the URL for places that may use it later |
| Tap water to ripple and hear it | Done: the realtime renderer's own rings and the splash sound |
| Sound: the previous viewer's loops mixed by where you are (water, trees, rain, hour), footsteps; `M` | Done; `scripts/build-media.mjs` makes MP3s from `legacy/sound` at build time (needs ffmpeg; without it the viewer is silent) |
| `H` hides the interface, `F` full screen, `?` the keys | Done |
| Touch layout; reduced motion (cuts, no drift) | Done |
| Quality smooth, auto, high with adaptive resolution | Done, with the renderer's qualities and render scale; the light meter is on |
| Loading screen with progress; a clear message without WebGPU or WebGL 2 | Done; the bar creeps during a cook, which reports no progress |
| The Earth as intro and outro | Partly: a lazily loaded globe for places from a survey (Teven, Warren View), simpler than the old one (no atmosphere scattering or night lights) |
| Golf, holes and tees, following a ball, stroke sounds | Teven has nine named hole views, captured strokes and moving balls. Automatic ball following and stroke sounds remain open |

Credits and licences of the sounds and Earth pictures are in `web/public/credits.html`, carried over from `legacy/`. `web/test/viewer.mjs` (part of `npm test`) drives the built viewer from a sub-path in headless Chromium, desktop and phone, with one check or more for each row above, and writes pictures to `web/test/out/viewer-*.png`; `--quick` uses the small places only.

### A Teven film from the realtime renderer

The Teven showcase captures the viewer's Rust WebGPU backend at a fixed 30 frames per second. It runs offscreen, with no interface, globe or screen recorder. The camera and scene clock advance by sample time even when one frame takes longer than a thirtieth of a second. The separate `wurld make` pipeline is described below.

From `web/`, with the web dependencies, Playwright and a hardware WebGPU Chromium available, plus ffmpeg with libx264 and ffprobe on the path, run

```sh
npm run wasm
node test/teven-reel.mjs --wasm
node scripts/teven-reel.mjs board
node scripts/teven-reel.mjs film
node scripts/teven-master.mjs
node scripts/teven-master.mjs --short
```

- `teven-edit.mjs` defines the 20 camera moves in metres and seconds. The two cuts that follow a strike use continuous motion capture time. On the first the camera shares the ball's flight equation. The ninth approach starts beyond the overhead wires. Each flag keeps its cup circular, with the ferrule under the turf and a dark insert just below the lip to shade the continuous green. For the film the ball follows the measured line to the ninth cup, rolls over the lip and falls 118 mm. The ball is an icosphere with five subdivisions and dimples up to 0.19 mm deep. Its rotation follows the distance rolled. The drive uses simulated backspin starting at 2,300 rpm and slowing in flight. Other balls stay on the green. The WASM test checks clearance from the liner and stick at 240 Hz.
- The board gives three panels per shot in `.cache/teven-reel/board/` at the repo root. The film writes individual H.264 takes in `.cache/teven-reel/film/`. Append space-separated shot names to either command to work on just those shots, for example `film drive one`. Set `CHROME` for a specific executable or `REEL_DIR` for a different output folder. Use the same film folder for assembly.
- Max is the default for both panels and takes. Each take starts a fresh viewport with shadows, wind, moving actors, camera metering and the ACES SDR grade. Set `QUALITY=high` to compare the interactive renderer at identical poses. High uses its own `.cache/teven-reel/high/` folder. An explicit `REEL_DIR` overrides either location, so use separate directories for different settings.
- At 2560 × 1440 the camera takes 3 to 19 samples per output frame by default. Foreground travel determines the shutter angle and sample count. The fast swing, the chase, the near grasses and the close pass on the seventh get extra samples. The viewport presents graded sRGB. The recorder decodes each sample, averages in linear display light, re-encodes to sRGB and applies the editorial fades. `WIDTH` accepts a multiple of 32 at 16:9. `SAMPLES` can raise the minimum. The recorder adds copy access to its own WebGPU canvas and submits a texture copy before presentation. Mapping the staging buffer waits for that draw, even on a slow frame. It unpacks 256-byte row alignment and converts BGRA surfaces to RGBA. It checks for device errors and empty images, then streams raw frames directly to the encoder over a loopback connection. A take replaces its cached version only when the encoder closes successfully. The log reports exposures and wall time per output frame including warm-up and encoding, excluding browser setup.
- To time both renderers, run `npm run explore` and `node scripts/teven-reel.mjs bench` from `web/` after the WASM build. The test visits `valley` and `bridge` twice in opposite orders on the same GPU. It measures 16 moving frames after three untimed frames in each run. Both backends use the same poses, shutter, linear averaging and full readback. The timings exclude loading, the encoder and writing the frame. The scene implementations and lighting costs differ. Compare `medians` in `.cache/teven-reel/bench/frame-times.json` alongside the sample counts and individual times.
- `teven-mix.mjs` layers the lossless environmental effects in `legacy/sound/` at 48 kHz with sample-timed contact sounds. The master checks the takes, copies the video, adds stereo AAC and credits, then verifies the result. Each camera cut gets a named MP4 chapter at its frame offset. These markers let viewers jump between holes without text over the picture. The social edit omits them. The MP4 and H.264 headers both identify limited-range BT.709 so a player can use the same colour interpretation at every cut. It defaults to `shots/teven-wurld-2k.mp4`, takes an optional output filename and preserves existing films. Set `THROUGH=one` for a review cut ending at the first flight. The 30-second social edit (`--short`) opens on the drive, keeps both strokes at real speed and crossfades the atmosphere around the cuts. It adds the closing title, scales to 1080p and checks the 512 MB limit. It defaults to `shots/teven-wurld-x.mp4` and needs ffmpeg with drawtext. Keep local film exports out of Git.

#### Holding detail through a shot

`createFilmViewport(canvas, width, height, path)` takes a JSON array of camera poses. Pass a new path at a cut. Teven sends 65 samples per move, including the two-frame lead-in before the first encoded picture. Six warm-up draws follow the moving camera, actors and wind through that lead-in so that the temporal filter already has motion history at the cut. Each subframe uses the true camera for visibility, reflections and perspective.

- `GpuSettings.film_path` fixes detail from the narrowest field of view and the nearest approach over two segments connecting the start, middle and end. The direct, reflected and shadow views stop trading detail for a moving triangle budget. They still use size on screen or on the light map to omit subpixel work. For a route with several bends, split it into moves or extend the two-segment approximation in both `FilmRail` and `rail.wgsl`.
- The renderer fits four nested squares in light space around the sampled frusta. Each requests 4096 × 4096 texels, subject to the device texture limit. Within a take, the shadow texels, filter taps and blend bands stay fixed in the world. The next map covers the entire blend. The outer map blends into the canopy field. Light draws keep offscreen casters throughout each square. Wind and actors can still move their shadows.
- Max prepares one set of grass clumps for the entire take. It finds the cells along both camera segments and accounts for the two layers of grass in the instance budget. The closest approach sets the blade height, footprint, shadow and shade at the roots. The three ranges extend from 15, 27 and 54 metres in the interactive viewport to 20, 36 and 72 metres from the camera path in Max. Finer blades still give way to the ground material at the edge of this area. The transition stays in place while the camera moves. A fixed light map can reuse its list of casters. It still redraws their shadows as wind and actors move.

### Known limits

- Interactive shadow and budget-limited tree swaps can still change silhouettes. Terrain patches cull independently but retain their authored tessellation. Realtime checks include native Metal, Chrome WebGPU on Apple silicon and Chromium WebGL2 on SwiftShader.
- Not drawn in real time: smoke volumes, motion blur, shadows from local lights, image textures, reflections off anything but water. See the parity table for what is partly there.
- The realtime renderer's sky table and tone curve are copies of `wurld-render`'s, from before `wurld-gpu` depended on it; they belong in one place, shared.
- A cook cannot be interrupted or sliced: the worker keeps the interface live, but the viewport waits for the cook, and in `?inline` mode the page waits too. `wasm32` has four gigabytes at most; a place can cook natively and still be too large for a tab.
- Browser WebGPU path tracing still needs separate validation. Headless Chromium's only adapter without a GPU is SwiftShader; it accepts the path tracer's shader (Tint compiles it) but needs over 5 GB to build it, and the GPU process is killed. The same code is tested natively on Vulkan; the realtime renderer in the browser on WebGL2 (`node crates/wurld-web/test/viewport.mjs pebble-flat fernwater warrenview` draws each at every quality in headless Chromium and fails on an error or a black frame); the CPU path of `createPathTrace` in Chromium.
- The studio does not draw thumbnails in the library, show routes, or look inside an asset node (open the asset instead). Story files are played, not edited. A script opened from disk in the studio is one file: it can import `wurld` and the library's scripts, but not other files of your own. Completions come from the catalogue, not from a type checker, so they do not know the type of an arbitrary expression. The graph inspector still shows parameter fields, though it refuses changes.

## Pipeline

`wurld-pipeline` turns a **production** into a finished film without anyone at the controls: `wurld make <production>`. It renders nothing itself. It asks a `Backend` (two functions: film a story, thumbnail an asset), which `wurld-cli` implements with `film::film` and `thumbs::thumbs`; that keeps the dependency one-way (`wurld-cli` depends on `wurld-pipeline`). How to use it, step by step, is in `.agents/skills/wurld-film`.

### A production

A folder, by convention `library/productions/<id>/`:

| File | What |
| --- | --- |
| `production.json` | `id`, `title`, `brief`, `story` (default `story.json`), `format` (`resolution`, `fps`, `duration` as [shortest, longest] seconds), `look` (`grade`, per-shot `shots`, `auto_exposure`), `titles` (`opening`, `closing`, `seconds`, `fade_out`), `sound` (`loudness` in LUFS, `seed`, `levels`), `deliverables` (`film`, `poster` shot id, `contact_sheet`, `glb` place ids, `report`), `quality` (patches to the presets, by name) |
| `cast.json` | Optional. Who acts and speaks: `place`, `characters` (each with the place `param` that takes its performance, where the place stands it (`at`, `facing`), a `voice` for Flite, `step` length, `pan`), `shots` (acting by shot id and character: `keys`, `walks`, `blinks`, timed in seconds into the shot, walks in the place's metres) and `lines` (`shot`, `at`, `who`, `text`). See `wurld_pipeline::stages::performance` and `library/productions/pip-and-moss` |
| `story.json` | A treatment: a story (see "Stories") whose shots may use a `template`, plus `subjects` and `side` |
| `overrides/<department>.json` | `{ "all": {...}, "shots": { "<id>": {...} } }`: JSON merge patches onto shots. Each department may set only its own fields: `camera` (camera, handheld), `lighting` (hour, weather, params, and `exposure` in stops), `animation` (time, speed, params, seed), `fx` (params, weather, seed), `edit` (duration, transition, captions). `sound.json` holds `cues` and per-shot levels |
| `places/`, `assets/` | Places and assets of this film alone. When present, the run cooks against an overlay library of symlinks in which they shadow the real one |
| `cameras/*.route.json` | Routes from `tools/camera`; a shot names one with `route_file` and its keys are stretched to the shot's length |

`library/productions/tiny` uses every stage in about 5 s and is the test; `creek-walk` is a 24 s film over three places.

### Stages

```
performance ─ story (and sound)
story ─┬─ layout ─── lighting ──────────┐
       ├─ assets ───┐                   │
       ├─ animation ┼─ render ── comp ──┴─ edit ──┐
       └─ fx ───────┘                             ├─ deliver ── qc
          animation, fx ───────────── sound ──────┘
```

| Stage | Does | Writes (under the run folder) |
| --- | --- | --- |
| `performance` | Lays the cast's acting from `cast.json` on the place's clock, shot after shot, so a pose held at a cut is still held after it; turns walks into each character's own metres; speaks every line with `flite` and `sox` (phoneme times drive the mouths); finds the footfalls of each walk. Without the tools the lines are timed by length and silent (`voice_missing`). Shots that act must run the place's clock on: `"time": "continue"` | `performance/performance.json` (place parameters, lines, footfalls, findings), `performance.md`, `dialogue.wav`, `voices/` |
| `story` | Sets the performances as place parameters of every shot in the cast's place. Expands templates, applies overrides, checks continuity and pacing | `story/story.json`, `notes.json`, `continuity.json`, `shots.md` |
| `layout` | Previz: a draft path-traced animatic at a few frames a second, a storyboard of three panels a shot; measures brightness and which way each subject crosses the screen | `layout/animatic.mp4`, `storyboard.png`, `layout.json` |
| `assets` | Plans every place, walks the assets they use, gathers thumbnails and licences | `assets/assets.json`, `assets.png` |
| `animation` | Tracks each shot's subject at 24 Hz or more: position, speed, heading, footfalls, foot slide | `animation/animation.json` |
| `fx` | Finds simulation and effect nodes, steps simulations through each shot, notes weather, loose particles, distance to water, camera height | `fx/fx.json` |
| `lighting` | Reads the sun of each shot; with `look.auto_exposure`, moves each shot up to 0.7 stops towards the film's median layout brightness; adds exposure asked for in overrides | `lighting/look.json`, `lighting.json` |
| `render` | Path traces every take through the backend, shot by shot | `render/story.json`, `render/shots/<id>.json`; takes in `<root>/cache` |
| `comp` | Grades, dissolves and captions the takes into frames | `comp/frames/*.png` (`comp/shots/<id>/` with `--shot`) |
| `edit` | Title cards, fade-out, the frame order | `edit/picture.mp4`, `edl.json` |
| `sound` | Synthesises ambience and effects from the fx and animation reports | `sound/mix.wav`, `plan.json`, `sound.json` |
| `deliver` | Muxes picture and sound; poster, contact sheet, GLBs, report | `deliver/film.mp4`, `poster.png`, `contact.png`, `<place>.glb`, `report.json`, `report.md` |
| `qc` | Automated review | `qc/qc.json`, `review.png` |

A run lives in `renders/<id>/<quality>/` beside the library (`--out` moves the root), with `manifest.json` recording each stage's key, state, time, outputs and note. `costs.json` and the take cache sit beside the quality folders.

**Caching.** Each stage has a key: a `StableHasher` over exactly what it reads (the production's files, the content of upstream JSON artefacts, a digest of every file of each place it cooks, the quality). A stage runs when its key differs from the manifest's or an output is missing. Because keys hash artefact content, not upstream keys, a change that leaves an artefact the same stops there: changing a caption re-runs story, comp, edit and deliver, and no take is rendered. Rendering is keyed per shot, and takes are cached per frame by the film library, so an interrupted run resumes at the take it stopped on. Stages whose needs are met run in parallel (`--jobs`).

**Time.** `timings.md` in the run folder is rewritten after every run, finished or not: each stage as it was last made, and each shot's takes rendered, reused and seconds a frame. A quality's `play_fps` above its `fps` holds each picture in the film file: `"fps": 12, "play_fps": 24` is animation on twos and halves the rendering.

**Options.** `--stage S` runs S and what it needs. `--shot ID` renders and comps one shot and stops before the edit. `--quality draft|preview|final` picks the preset (1/6 size, 12 fps, 4 samples; 1/2 size, 16 samples; full size, 64 samples), each with its own run folder. `--dry-run` prints what would run and for how long: every stage's seconds per unit of work are recorded after it runs (rendering per place and quality, since a forest costs a hundred times a bare flat), and an estimate says whether it is measured or a guess. `--force` ignores the cache.

### Shot templates and continuity

`wurld_pipeline::grammar` expands a templated shot into a plain one using `wurld_anim::framing` through the story's `frame` move. `subjects` gives each subject's `heading` (compass degrees it faces or travels) and `speed`; that is the action line, and `side` (`right` or `left`) is the side of it the camera keeps to. `angle` arguments are measured round from the subject's front on that side.

| Template | Camera |
| --- | --- |
| `establishing` | A `route` or `view` of the place, or a slow far arc round the subject; the first one fades in |
| `reveal` | Close on the subject, pulling out and round to show the place |
| `follow` | With a moving subject from `behind`, `side` or `front`, with lead room on the rule of thirds |
| `dialogue_ots` | Over the shoulder of `over`, on `subject`, on the story's side of the line |
| `insert` | A close detail |
| `montage` | `count` short held shots of varied size and angle, ids `<id>-N`, optionally at different `hours` |

A templated shot continues the place's clock from the previous shot in the same place. `continuity::check` then reports `line_cross` (180° rule; the fix mirrors the bearing about the line), `jump_cut` (a hard cut under 30° and under two sizes apart on one subject), `pacing`, `caption_time` and `duration`. The layout stage adds `screen_direction`, measured by projecting the subject at two moments.

### QC

`qc/qc.json` is `{ production, quality, summary, findings }`. A finding has `check`, `stage`, `severity` (`error`, `warning`, `note`), `shot`, `frames` ([first, last] in the finished film), `time` (seconds into the shot), `value`, `threshold`, `message` and `fix` (`department`, `suggestion`, and where it is mechanical a `patch` for that department's override file). `wurld review` prints them and exits non-zero on errors; `--json` is for programs; `--apply` merges the patches. So an agent can loop make, review, fix, make.

| Checks | How |
| --- | --- |
| `black_frame`, `blown_frame`, `noisy_frame` | Luma statistics of every delivered frame; noise by Immerkær's estimator on the smoother half of the picture, against what the sample count should leave |
| `flicker` | A frame whose mean luma departs from both neighbours within a shot |
| `camera_below_ground`, `camera_on_ground`, `camera_inside_geometry` | At `qc_probes` moments a shot the scene is cooked and probed with small depth renders: straight down from the camera, and through its lens |
| `subject_missing`, `subject_out_of_frame`, `subject_occluded` | The subject's points projected through the shot's camera and compared with the depth seen |
| `feet_floating`, `feet_sunk`, `feet_sliding` | The subject's lowest points against the ground below them; the slide of the planted foot from the animation track |
| `missing_asset`, `missing_place`, `place_error`, `licence` | From the assets stage |
| `duration`, `duration_mismatch`, `missing_stream` | ffprobe on the film against the story, the edit and the sound |
| `line_overrun`, `line_overlap`, `key_after_shot`, `voice_missing` | From the performance stage: a line cut by the next shot or begun before the speaker's last one ended, a key timed after its shot, lines left silent for want of Flite. Fixed in `cast.json` |
| `silent`, `loudness`, `peak` | BS.1770 gated loudness of the mix against `sound.loudness`; sample peak against -1 dB |

### Sound

`wurld_pipeline::sound` synthesises 48 kHz stereo from seeded noise and filters, with no samples: beds of wind (level by weather), water (by distance from camera to the nearest water surface) and rain, and cues for footsteps (at the animation stage's footfalls, louder when near, panned by screen position), impacts and splashes (from `overrides/sound.json`). A character's walks give footsteps too, and the voices of the performance stage are laid over the mix, with ambience and music stepping back to under half while someone speaks. `sound.music` (`tempo`, `key`, `level`, `busy`, `seed`) adds a small tune made from the seed: a struck melody on a pentatonic scale over four chords and a soft bass, ending on the key note. `sound.levels` also takes `music` and `voices`. The mix is normalised to the target loudness and limited below -1 dB. The same production gives the same samples on every run.

### Known gaps

- Layout draws its animatic with the draft path tracer, not the realtime renderer (`wurld-gpu` needs a GPU or software Vulkan, and the pipeline does not link it).
- The fx stage steps simulations to check and measure them, but writes no cache that the renderer reads: rendering cooks them again.
- Scene probes rebuild a place's acceleration structure for each probe, which takes seconds in a forest; `qc_probes` is 2 a shot at draft.
- `subject_occluded` and the feet checks sample a subject's points sparsely and can miss thin occluders.
- Voices are Flite's: clear, robotic, the same voice for every mood. Music is one generated tune with no knowledge of the story's beats. Effects only happen where the scene reports an event or a cue is written.
- The cast's marks (`at`, `facing`) are written twice, in the place script and in `cast.json`; nothing checks that they agree. Characters walk straight lines on level ground, cannot hold or touch things, and turn back to their facing after every walk.
- The animation stage cooks every subject shot at 24 Hz, which with two characters takes longer than a draft render; QC's occlusion check does not know a character is meant to hide.
- `--shot` re-keys the per-shot stages, so the next full run redoes the cheap stages (not the takes).
- Overrides patch shots only; they cannot add or remove shots. Edit the story for that.
- A place's digest covers its folder and the whole of `library/assets`, `characters` and `motions`, not only the assets it uses, so editing any asset makes every shot stale. While others are changing the library, run a long production against a copy of it (`--library`).

## Determinism

The same graph, seed and frame must give the same bits natively and in wasm, on every machine and every run. Films, caches and tests depend on it. `tools/check-wasm.mjs` verifies it by comparing a digest of noise, random numbers, expression maths and a cooked graph between the two builds.

- Do not call `f32::sin`, `cos`, `powf`, `exp`, `ln` and the like. They use the platform's C library, whose last bits differ. Use `wurld_core::math` (`sin`, `cos`, `tan`, `atan2`, `acos`, `pow`, `exp`, `ln`), the `libm` crate, or glam. `clippy.toml` rejects the std methods. Add, subtract, multiply, divide, `sqrt`, `floor`, `abs` and `mul_add` are exact and fine.
- glam is built with `libm` and `scalar-math`, so its maths is the same on every target. Do not change these features: with SIMD on, native and wasm results differ in the last bit (this was measured).
- Seed everything. Use `c.seed("seed")` in nodes, `hash::rand01(seed, id)` per element, and `Rng` for sequences. Never use the clock, addresses, thread ids or `HashMap` iteration order to decide a result. Iterate `BTreeMap`s, or sort.
- Parallel code must give the result of the serial code: compute elements independently and combine them in index order. Do not sum floats in thread order.
- The pinned values in `hash.rs`, `rng.rs`, `noise.rs` and `wurld-web` (`DIGEST`) change only when results are meant to change. Changing a hash or noise function changes every asset in the library.
- Simulations step a fixed `1 / fps` and take all state from the previous frame.

## Performance

- Clone geometry freely; write through `positions_mut`, `get_mut` and `ensure`, which copy only the column they touch.
- Instance, do not copy. Anything placed more than a few times should be packed: `copy_to_points` and `foreach` in `pack` mode do this. Call `realize()` only for export.
- Keep a node's work proportional to its output. Do not flatten or validate inside nodes; the evaluator validates in debug builds and when `validate` is set.
- Build columns as whole `Vec`s and set them once, rather than pushing through `Arc::make_mut` per element.
- Inside a node, rayon is welcome behind the crate's `parallel` feature, with a serial path for wasm that gives the same result.
- Expressions in `wrangle` are interpreted per element. They are fine for hundreds of thousands of points; write a node for millions.

## Commands

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
cargo build --target wasm32-unknown-unknown -p wurld-web
node tools/check-wasm.mjs                      # wasm results equal native results
(cd web && npm install && npm run build && npm test)      # the site (landing page, studio, viewer) and its browser tests

cargo run -p wurld-cli -- cook library/places/pebble-flat/place.json
cargo run -p wurld-cli -- cook library/places/pebble-flat/place.json --set stones=100000 --frame 24
cargo run -p wurld-cli -- check library/places/*/place.json library/assets/*/*.json
cargo run -p wurld-cli -- nodes scatter
cargo run -p wurld-cli -- assets
cargo run -p wurld-cli -- export library/assets/rock/boulder.json -o boulder.obj
cargo run --release -p wurld-cli -- export library/places/pebble-flat/place.json -o pebble-flat.glb
cargo run --release -p wurld-cli -- render library/places/pebble-flat/place.json -o pebble.png --size 1920x1080 --samples 128
cargo run --release -p wurld-cli -- render library/assets/rock/boulder.json -o boulder.exr      # an asset, in the studio, all layers
cargo run --release -p wurld-cli -- render library/places/pebble-flat/place.json -o pebble.png --device gpu  # the GPU path tracer (auto, cpu, gpu)
cargo run --release -p wurld-cli -- bench library/places/pebble-flat/place.json                 # CPU against GPU, paths per second
node crates/wurld-web/test/pathtrace.mjs                                                        # progressive path tracing in headless Chromium
cargo run --release -p wurld-cli -- thumbs                                                      # every asset to library/thumbs/
cargo run --release -p wurld-cli -- film library/places/pebble-flat/morning.story.json --draft -o morning.mp4
cargo run --release -p wurld-cli -- film library/places/pebble-flat/morning.story.json --shot rise --frames 240..264 --jobs 2
cargo run --release -p wurld-render --features parallel --example gallery -- out/gallery all 64 # the renderer's test scenes
cargo run -p wurld-cli -- new asset plant/fern                                                    # plant/fern.js and its compiled .json
cargo run -p wurld-cli -- build                                                                 # compile every script in the library; --check fails if any is stale
cargo run -p wurld-cli -- to-js library/assets/plant/english-oak.json -o /tmp/oak.js            # a graph as the script that makes it
cargo run -p wurld-cli -- hash library/places/pebble-flat/place.js                              # the same number natively and in the browser
cargo run -p wurld-cli -- script-api                                                            # regenerate wurld.js, wurld.d.ts and nodes.rs after changing nodes
cargo run --release -p wurld-cli -- make tiny --dry-run                                           # a production: the plan and its cost
cargo run --release -p wurld-cli -- make tiny && cargo run --release -p wurld-cli -- review tiny  # the film, then what QC found
cargo test --release -p wurld-cli --test make                                                   # the tiny production through every stage (needs ffmpeg)
python3 tools/camera/test_solve_to_route.py && python3 tools/camera/test_registration.py        # camera routes from solves
```

`cargo test -p wurld-nodes --test library` cooks every asset and place in `library/` and shoots the first and last frame of every story, so a new library file is tested as soon as it is added.

## Not done yet

- Rendering: the CPU renderer does not draw image textures, caustics or skinned characters' motion blur; see "Known gaps" under "Rendering and compositing". For the realtime renderer and the studio see "Known limits" under "Realtime and studio".
- `wurld-io`: GLB has no skins, animation, curves or textures. EXR reads and writes ZIP and uncompressed scanline files only.
- `wurld-anim` and `wurld-fx`: see "Known limits" under "Animation and effects". Faces, fingers and cloth on these characters are not animated (those of `wurld-character` have faces and fingers that act); there is no fluid surface simulation.
- No node yet makes or meshes a `HeightField`, makes a `Volume`, or adds lights, cameras, routes, water or volumes to a `Scene`. `scene_output` makes one camera, `main`.
- `Geometry::triangulate` and `tri_mesh` fan polygons and so assume they are convex. Polylines render as curves only with a `width` attribute.
- Expressions have no vec4 type, so code cannot set `orient`.
- A simulation plans one job per frame back to its start on every cook. That is cheap for shots of a few thousand frames; a checkpoint scheme would be needed beyond that. Cache eviction is by age only, with no memory budget.
- The cache is in memory. The hashes are stable, so a disk cache is possible, but none exists.
