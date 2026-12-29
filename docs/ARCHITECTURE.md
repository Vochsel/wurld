# WURLD architecture

WURLD builds 3D content procedurally: virtual worlds, animation and effects. A scene is described by a graph of nodes, in the spirit of Houdini SOPs and Blender geometry nodes. Cooking the graph produces a `Scene`, which the renderers draw. Everything is Rust, and everything except the CLI also builds for `wasm32-unknown-unknown`.

This document is the contract between the crates. If the code and this document disagree, fix one of them in the same change.

## Crates and who owns them

| Crate | What it is | State | Depends on |
| --- | --- | --- | --- |
| `wurld-core` | Data model: geometry, fields, volumes, noise, materials, scene, rig data | Finished and tested | glam, libm |
| `wurld-graph` | Graph files, expressions, assets, the evaluator | Finished and tested | core |
| `wurld-nodes` | The node library, and `register_all` | 12 nodes prove the pattern; about 100 to add | core, graph, anim, fx |
| `wurld-anim` | Skeletons, clips, skinning, IK, camera rails, stories | Rails and stories work; the skeletal functions are signatures | core, graph |
| `wurld-fx` | Particles, smoke, ribbons, debris | Signatures, and the rules for simulations | core, graph |
| `wurld-render` | CPU path tracer | Signature | core |
| `wurld-gpu` | wgpu realtime renderer | Signatures | core |
| `wurld-io` | glTF, OBJ, PNG, EXR, legacy surveys | OBJ and surveys work; the rest are signatures | core |
| `wurld-cli` | The `wurld` binary | `new`, `cook`, `check`, `nodes`, `assets` and `export` (OBJ) work; `film` lists shots; `render` and `thumbs` are not implemented | all |
| `wurld-web` | wasm-bindgen API | Cooking and OBJ export work; `render` is not implemented | all but cli |

The folder `legacy/` holds the previous Three.js renderer. Read it for ideas and do not change it.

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
| `v` | vec3 | point, instance | Velocity in metres per second. |
| `age`, `life` | f32 | point | Seconds a particle has lived, and will live. |
| `width` | f32 | point | Width of a ribbon or path at a curve point, in metres. |
| `bone_index`, `bone_weight` | vec4 | point | Skinning: four joint indices (whole numbers) and weights. |
| `group:<name>` | i32 | any | Group membership, 0 or 1. |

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

A `Pattern` is a mask in 0..1 over 3D space: `noise`, `bricks`, `wood`, `grain` or `checker`. A `PatternLayer` says what the mask blends towards (a colour, a roughness, a bump height) and whether it is evaluated in object or world space. `Material::sample(object_position, world_position)` returns the base colour, roughness and bump height at a point. The CPU renderer calls it; the GPU renderer ports `Pattern::eval` to WGSL and must match it. To add a pattern, add the variant, its `eval` arm and a test in `material.rs`, then tell the renderer owners.

Material names are global in a scene. Prefix them with the asset or place: `rock/boulder`, `pebble-flat/sand`. Two different materials under one name is an error when the scene is built. If an asset's parameters change its material, put the varying part in the name, or vary the instance tint `Cd` instead.

### Scene

`Scene` is what a place cooks to and what renderers consume: `root` (geometry, usually mostly instances), `materials` (collected from the whole instance tree), `lights`, `environment` (`sun`, `sky`, `sky_intensity`, `fog`, `clouds`, `exposure`), `volumes`, `water` surfaces, `cameras` and `routes`. Cameras are also the named views: each has a name, a pose, `fov`, `fstop` (0 is a pinhole) and `focus`. A `Route` is a named camera path; `wurld_anim::rail::sample_route` turns it into a camera at a time.

### Rig data

`Skeleton`, `Joint`, `Pose`, `Trs`, `Clip` and `Track` are plain data in `wurld_core::rig`. They live in core so graph values can carry them without `wurld-graph` depending on `wurld-anim`. The algorithms are in `wurld-anim`.

## Graphs (`wurld-graph`)

### Values on wires

`Value` is one of `Geometry`, `Field`, `HeightField`, `Volume`, `Scene`, `Material`, `Skeleton`, `Clip`, `Number`, `Vec3` or `String`. The large ones are `Arc`s. A node has named inputs and exactly one output. A node that needs several results returns one geometry with attributes or groups, or a `HeightField` with layers.

### The file format

A graph is a JSON file. Nodes are a map from name to node, kept sorted, so files diff well. `Graph::from_json` rejects unknown fields, so a typo is an error with a line number. Only parameters that differ from the defaults are written.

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

Any node can run code over attributes: declare a `ParamDef::code` parameter and call `c.program("name").run(geo.attribs_mut(class))`.

### Assets

An asset is a graph file with a header, used as a node in other graphs with the type `asset:<id>`. It is the HDA idea.

- The id is `<category>/<name>` and the file is `library/assets/<category>/<name>.json`.
- The header (`meta`) has `id`, `name`, `category`, `tags`, `licence` (SPDX), `author`, `source`, `description`, `preview.camera` and a `bounds` hint. The library test requires name, licence and description, and checks the bounds hint against the cooked geometry.
- The asset's `params` are the parameters of the node that instances it. Nodes inside read them with `ch("../name")`.
- An asset may declare `inputs`. Inside, an `input` node with `"params": { "name": "curve" }` yields what is wired to that input. Wire the `input` node's own `default` input to stand-in geometry so the asset also cooks on its own.
- Assets are found through the `AssetResolver` trait: `FsResolver` reads a library folder natively, `MemoryResolver` holds them in memory for wasm and tests.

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

`wurld new asset rock/boulder` writes a starter file. The complete example is `library/assets/rock/boulder.json`: a subdivided box is pushed onto a sphere by a `wrangle`, squashed, displaced by noise and given a procedural stone material. Its header and parameters look like this:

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

## Writing a place

A place is a graph whose output is a `Scene`. It lives at `library/places/<id>/place.json`, and its `meta.id` is the folder name. The optional `place` block names a legacy survey (`geo.json` beside `geo.bin`, read with `wurld_io::survey::read_survey`) and the story files shot in the place. The complete example is `library/places/pebble-flat/place.json`. Its heart:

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
| `camera` | The move, chosen by `move`: `view` (hold a named camera), `route` (travel a named route of the scene from fraction `from` to `to`, with `ease`), `orbit` (circle `target` at `distance` and `height` from bearing `from` to `to`), or `keys` (an inline route; key times are seconds into the shot). |
| `time`, `speed` | The place's time in seconds when the shot starts, and place seconds per film second (0 freezes, 0.5 is slow motion). Defaults 0 and 1. |
| `hour`, `weather` | Set the place parameters `hour` and `weather`. |
| `seed` | The world seed. |
| `params` | Other place parameters to override. Values may be `=expressions`. |
| `captions` | Text shown from `at` seconds into the shot for `duration` seconds. |
| `transition` | How the shot begins: `{ "kind": "cut" }` (default) or `{ "kind": "fade", "seconds": 0.5 }`. |

To shoot a frame at film time `t`: `story.at(t)` gives the shot and the local time; `shot.cook_context(local, fps)` gives the frame and overrides to cook the place with; `shot.camera(&scene, local)` gives the camera to render the cooked scene through.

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

cargo run -p wurld-cli -- cook library/places/pebble-flat/place.json
cargo run -p wurld-cli -- cook library/places/pebble-flat/place.json --set stones=100000 --frame 24
cargo run -p wurld-cli -- check library/places/*/place.json library/assets/*/*.json
cargo run -p wurld-cli -- nodes scatter
cargo run -p wurld-cli -- assets
cargo run -p wurld-cli -- export library/assets/rock/boulder.json -o boulder.obj
cargo run -p wurld-cli -- new asset plant/fern
```

`cargo test -p wurld-nodes --test library` cooks every asset and place in `library/` and shoots the first and last frame of every story, so a new library file is tested as soon as it is added.

## Not done yet

- Rendering: `wurld_render::render` and `wurld_gpu::Renderer` are signatures, so `wurld render`, `film` (beyond listing shots), `thumbs` and `Session::render` do nothing yet.
- `wurld-io`: glTF, PNG and EXR are signatures.
- `wurld-anim`: `sample_clip`, `blend`, `world_matrices`, `skin` and `two_bone` are signatures. `wurld-fx`: every step function is a signature, and no simulation node exists; the feedback mechanism they will use is tested in `wurld-graph` with a toy node.
- No node yet makes or meshes a `HeightField`, makes a `Volume`, or adds lights, cameras, routes, water or volumes to a `Scene`. `scene_output` makes one camera, `main`.
- `Geometry::triangulate` and `tri_mesh` fan polygons and so assume they are convex. Polylines are not rendered as curves.
- Expressions have no vec4 type, so code cannot set `orient`.
- A simulation plans one job per frame back to its start on every cook. That is cheap for shots of a few thousand frames; a checkpoint scheme would be needed beyond that. Cache eviction is by age only, with no memory budget.
- The cache is in memory. The hashes are stable, so a disk cache is possible, but none exists.
