# WURLD architecture

WURLD builds 3D content procedurally: virtual worlds, animation and effects. A scene is described by a graph of nodes, in the spirit of Houdini SOPs and Blender geometry nodes. Cooking the graph produces a `Scene`, which the renderers draw. Everything is Rust, and everything except the CLI also builds for `wasm32-unknown-unknown`.

This document is the contract between the crates. If the code and this document disagree, fix one of them in the same change.

## Crates and who owns them

| Crate | What it is | State | Depends on |
| --- | --- | --- | --- |
| `wurld-core` | Data model: geometry, fields, volumes, noise, materials, scene, rig data | Finished and tested | glam, libm |
| `wurld-graph` | Graph files, expressions, assets, the evaluator | Finished and tested | core |
| `wurld-nodes` | The node library, and `register_all` | 12 nodes prove the pattern; about 100 to add | core, graph, anim, fx |
| `wurld-anim` | Skeletons, clips, skinning, IK, crowds, cameras and framing, stories | Works and tested; see "Animation and effects" | core, graph |
| `wurld-fx` | Particles, weather, smoke, trails, debris, flocks, cloth | Works and tested; see "Animation and effects" | core, graph, anim |
| `wurld-render` | CPU path tracer, denoiser, grading and titles | Works; see "Rendering and compositing" | core |
| `wurld-gpu` | wgpu realtime renderer: native (headless) and browser (WebGPU, WebGL2) | Works and tested; see "Realtime and studio" | core, wgpu |
| `wurld-io` | glTF, OBJ, PNG, EXR, legacy surveys | All work, written here with no codec dependencies; GLB has no skins or animation | core |
| `wurld-cli` | The `wurld` binary, and the library behind it (`wurld_cli`) | `new`, `cook`, `check`, `nodes`, `assets`, `export` (GLB, OBJ), `render`, `film` and `thumbs` work | all but gpu, web |
| `wurld-web` | wasm-bindgen API: sessions, viewports, stories, export | Works and tested; see "Realtime and studio" | all but cli |

The folder `web/` holds WURLD Studio, the browser app built on `wurld-web` (TypeScript and Vite, no framework). The folder `legacy/` holds the previous Three.js renderer. Read it for ideas and do not change it.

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

### Asset authoring

Rules learned building the first forty assets (`library/assets/{plant,building,structure,vehicle,furniture,street,light,golf,prop,rock}`):

- **Materials whose settings come from parameters need hashed names.** Material names are global, so two cars of different colours must not both be `vehicle/car/paint`. End the name with `*` in a `material` or `surface` node (`vehicle/car/paint-*`) and the `*` becomes a hash of the settings. The generator nodes (`tree`, `building`, `fence`, ...) take a `materials` prefix and name their materials this way themselves.
- **`surface` is `material` plus `material_assign`** in one node, with an optional `group`. Most assets need nothing else.
- **Flat or smooth shading is decided by shared points.** A mesh without the vertex attribute `N` shades smooth across faces that share points. Primitives such as `box` share points, so end a hard-surface asset with `normals` (crease 40 is a good default); it keeps round parts round and makes corners hard. The building and plant nodes already shade correctly. Run `fuse` before `bevel`, `subdivide` or `smooth` on parts whose faces do not share points.
- **Parts by group.** Generator nodes put each part in a primitive group (`wall`, `frame`, `glass`, `door`, `roof`, `voussoir`, `road`, ...) so `blast`, `surface` and `extrude` can pick them out. `group` with `where` code selects faces by position and normal: the car's roof and pillars are faces of its cabin picked this way.
- **Plants carry `flex`**, a point attribute from 0 at the anchored base to 1 at leaf tips, and instance their sprays and fronds, so a large tree stores about 20k triangles while drawing over a million. Every plant asset promotes `lod` (0 full, 1 about half, 2 a distant stand-in); use it for anything scattered beyond the foreground. Leaves a little over life size read better than true size.
- **Glass in buildings is an opaque dark gloss**, not transmission: there is no interior behind it, and it renders fast and without noise.
- **Curved inputs.** `fence` and `railing` follow a wired polyline, with posts at its corners and at even spacing between them. An asset can pass this through with an `input` node whose `default` is a straight `line`, as `structure/timber-fence` does.
- **Look at it.** `wurld thumbs <filter> -o /tmp/thumbs` renders each asset in the studio in a few seconds. An asset is done when a stranger can name it from the thumbnail.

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

## Terrain and water

The land nodes live in `wurld-nodes` under `terrain/`, `curve/`, `scatter/`, `water/` and `scene/`. `library/places/fernwater` (all from a seed) and `library/places/teven` (from a survey) use most of them.

**Heightfields.** `hf_create` makes a flat `HeightField`; every other `hf_*` node takes one and returns one. The ground is the layer `height`, in metres. Any other layer is a mask or a quantity on the same grid, named in lower snake case: `hf_noise` and `hf_wrangle` write any layer, `hf_mask_slope`, `hf_mask_altitude`, `hf_mask_curvature`, `hf_mask_shapes` and `hf_distance` write masks, `hf_erode` leaves `flow` and `sediment`, `hf_thermal` leaves `debris`, and `hf_carve` and `hf_flatten` can leave a mask of what they touched. Masks run from 0 to 1. A node with a `mask` parameter works only where that layer is non-zero. `hf_wrangle` runs code per cell with `@height`, each layer as `@name`, the cell centre `@P` and the indices `@ix`, `@iz`; assigning to a new `@name` makes a layer.

**Shapes on the ground.** Curves and outlines are ordinary geometry: polylines and polygons whose x and z matter and whose y is ignored unless a parameter says otherwise. `curve` takes a literal (`"0 0, 10 0, 10 5"`, shapes separated by `;`, pasted JSON lists also work). A number attribute `width` on a curve's points or primitives is its half-width in metres and overrides the `half_width` of `hf_carve`, `hf_mask_shapes` and `scatter_exclude`. Outlines may be concave; fill them with `curve_fill`, never by rendering the polygon. Water runs downhill: `hf_carve` with `elevation` = `downhill` and `water_river` both force levels along the curve to fall monotonically, whichever way the curve was drawn.

**Meshing.** `hf_mesh` puts one vertex at each cell centre, so the mesh stops half a cell inside the heightfield's edge. `uniform` numbers points row by row, north to south. `clipmap` keeps full density within `inner` metres of `centre` and halves it `levels` times beyond, without cracks. Layers named in `layers` become point attributes of the same name, which is how a `wrangle` colours the ground (`@Cd`) and how scatter reads density. `hf_project` puts points on the ground and samples layers at them.

**Scatter.** `scatter_poisson` lays blue-noise points on a grid anchored to the world, so the same seed gives the same points wherever the region's edge lies; point `id` comes from the grid cell and survives changes of region. `density` names a layer read as the chance of keeping each point. `scatter_exclude`, `scatter_thin` and `scatter_relax` work on any points.

**Water.** A water surface is geometry carrying detail attributes: `water_name` (string), `water_color` (linear RGB the water takes on with depth), `water_clarity` (metres of depth at which the bed is half hidden), `wave_height`, `wave_length` (metres) and `water_flow` (x and z velocity in metres per second). `water_river`, `water_lake` and `water_ocean` write them; wire the results into the `water` input of `scene_output`, which turns each into a `WaterSurface` of `Scene.water`. Both renderers read that list, not the scene's root. The surface sits above a bed that the terrain nodes carved: carve first, then make the water from the carved heightfield. Rivers also carry point `v` (velocity) and `uv` (u across, v along in metres).

**Data files.** A node reads a file with `Cook::data(path)`, which asks the `AssetResolver`. Paths are relative to the library root, use `/`, and may not contain `..`. `FsResolver` reads `<library>/<path>`; `MemoryResolver::insert_data` holds bytes for the browser and for tests. The bytes are part of nothing's hash, so change the path (or a parameter) when the file changes. The survey nodes (`survey_terrain`, `survey_features`, `survey_trees`) take the folder of a legacy survey, such as `places/teven/survey`, and read `geo.json` and `geo.bin` from it.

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
let picture = Grade::still().apply(&frame.beauty, scene.environment.exposure, None, 0); // display-referred sRGB
let png = wurld_io::encode_png(&picture)?;
```

### What is drawn

| In the scene | How it renders |
| --- | --- |
| Polygons | Triangles (fanned). Smooth normals from `N`; the shadow terminator of coarse meshes is corrected. `Cd` tints the base colour. |
| Instances | Never copied. Each distinct `Geometry` gets one BVH (binned SAH); a geometry's instances are leaves of its own BVH, to any depth. 100 000 trees of 300 instanced leaves each is six BVHs and builds in well under a second. Instance `Cd` tints, `id` fills the id image, `v` blurs. |
| Polylines | Drawn only when the point attribute `width` (diameter, metres) exists: round tapered tubes between points. |
| Bare points | A geometry with no primitives and a point attribute `pscale` (radius, metres) draws as true spheres; its material is the detail attribute `material`. |
| Materials | One principled surface: diffuse under a GGX coat (`ior`), metal, glass (`transmission`, rough or clear), thin translucency for leaves (`subsurface`), `emission`, `alpha` cut-outs, and the procedural `pattern` in colour, roughness and bump. Image textures are **not** drawn yet. |
| Sun and sky | The `Physical` sky is single scattering through a Rayleigh and Mie atmosphere, with a multiple-scattering lift. The sun is a disc of its `size`, sampled directly; the sky is importance-sampled from a table. Sun, sky and surface sampling are combined by multiple importance sampling. |
| Lights | Point and spot (with `radius` for soft shadows) and one-sided rectangular area lights, which are also visible. |
| Fog | Height fog as a scattering medium with closed-form distance sampling: shafts of light and shadow come out of it. Clear air adds haze with distance (aerial perspective) from the sky's `turbidity`. |
| Clouds | The cloud layer is baked around the camera into a grid (44 km across) with procedural detail, and delta-tracked. Its light is not path traced: where a ray stops in a cloud, sunlight is taken from a baked grid of optical depth towards the sun and summed over eight "octaves" of scattering, each dimmer, less shadowed and less directional (Wrenninge, Kulla and Fajardo 2013). The ground below is shadowed through a baked shadow map. Clouds show to the camera and in mirrors and glass; diffuse bounces see the sky without them. |
| Volumes | `VolumeObject`s are delta-tracked with ratio-tracked shadows, with albedo and emission (smoke and fire). |
| Water | A `WaterSurface` is a dielectric interface (index 1.333) with procedural waves: Fresnel reflection, refraction, the sun's glitter, and a body of water below that absorbs and scatters by `color` and `clarity`. No caustics: light reaches the bed straight through the surface. |
| Camera | Thin lens (`fstop`, `focus`) for depth of field. `shutter` blurs the camera (`camera_close`), instances and points (`v`). |

### The light scale

On this scale **a white surface facing the full sun has radiance 1** when `sun.intensity` is 1. The sky's brightness follows `sun.color` and `sky_intensity`, not `sun.intensity`, so weather can dim the sun and leave the sky. Point and spot lights give `color * intensity` as radiant intensity and area lights as radiance, on the same scale. `comp::KEY` (1.6) is the exposure applied before tone mapping; `environment.exposure` and `Grade::exposure` add stops to it.

### A frame

`Frame` holds `beauty` (linear, scene-referred), `albedo`, `normal`, `depth` (metres along the ray, infinite for sky), `motion` (pixels moved over the shutter, or over 1/24 s without one), `object_id` and `material_id`. The auxiliary images describe the first surface along the camera ray, also when haze lies in front of it. Object ids are the innermost instance `id` attribute; without one, 0 for geometry in the root and 1 + index for a top-level instance; -1 is sky and -2 and below is water.

`RenderSettings::clamp` (24 by default) caps the light a path may bring from beyond its first hit, trading a little energy for far fewer speckles. Light the camera sees directly is never clamped. Set it to 0 for reference renders, as the furnace tests do.

`denoise` is an edge-avoiding à-trous filter: it divides out albedo, caps isolated speckles, then blurs in five passes stopped by normal, depth, albedo and a local estimate of the noise. It runs in about 0.3 s per megapixel. The command line uses Intel's Open Image Denoise instead when `WURLD_OIDN` names its `oidnDenoise` program, which keeps hair and fur much cleaner (`clean.rs` in `wurld-cli`).

### Grading (`wurld_render::comp`)

A `Grade` is data (serde, unknown fields rejected), so a look is a JSON file:

```json
{ "grade": { "exposure": 0.3, "temperature": 0.15, "contrast": 1.1, "bloom": 0.2, "vignette": 0.25, "grain": 0.02, "lut": "warm.cube" },
  "shots": { "rise": { "saturation": 0.8 } } }
```

`Grade::apply` runs, in order: lens distortion and fringing, bloom, exposure and white balance, the tone map (`agx` by default, `agx_punchy`, `aces`, `clip`), contrast and saturation, the LUT (`.cube`, 3D, trilinear), vignette and grain. `Grade::still()` is the default for `wurld render` and `Grade::film()` for `wurld film`. Also in `comp`: `over` and `merge` (add, multiply, screen, lighten) for layers, `dissolve`, `fade`, `resize` and `paste`. `wurld_render::text` parses TrueType and rasterises titles and captions with the bundled Liberation Sans (SIL OFL 1.1; licence beside the font in `crates/wurld-render/fonts/`).

### Files (`wurld-io`)

- **PNG**: 8-bit RGB and RGBA out, any non-interlaced PNG in. `encode_png` expects display-referred values and only quantises.
- **EXR**: scanline, ZIP-compressed, half or float channels, any number of layers. `wurld render -o frame.exr` writes `R G B A`, `albedo.RGB`, `normal.XYZ`, `depth.Z`, `motion.XY`, `id.object` and `id.material` in one file.
- **GLB**: `export_glb` writes every distinct geometry once, with materials (factors, plus the transmission, ior, emissive-strength and diffuse-transmission extensions), cameras, the sun and lights (`KHR_lights_punctual`). A mesh placed eight or more times becomes one node with `EXT_mesh_gpu_instancing`; `GlbOptions { instancing: None }` writes plain nodes instead. glTF cannot nest instances, so a repeated prototype that holds instances (a tree and its leaves) is baked into one mesh if it has fewer than 200 000 triangles, and multiplied out otherwise. `import_glb` reads meshes, materials, the node tree, instancing and cameras back. Curves, points, volumes, water, patterns, instance tints, skins and animation are not written.
- **OBJ**: `export_obj` (instances baked) and `import_obj` (points, faces, lines, material names, corner normals and texture coordinates).

The codecs are written here (deflate, inflate, CRC, half floats, TrueType), so nothing in the output path depends on C libraries or on crates that differ between native and wasm.

### Stills, thumbnails and films (`wurld-cli`)

All of it is library code in `wurld_cli` (`shoot`, `studio`, `thumbs`, `film`); `main.rs` only parses arguments.

- `wurld render <file>` cooks a place and renders a camera, or cooks an asset and puts it in the **studio**: a large matte floor, a soft sun at 42°, a clear sky, and the asset's preview camera or one framed on its bounds. `.png` output is denoised and graded; `.exr` is the linear frame with every layer.
- `wurld thumbs` renders every asset in the library in the studio to `library/thumbs/<id>.png`, with `index.json` and a captioned `contact.png`. Thumbnails whose asset has not changed are skipped unless `--force`.
- `wurld film <story>` renders a story. Each picture needed is a *take* (a shot at a moment): cooked through the story, rendered, denoised, and stored as a linear EXR in `.wurld-cache/<story id>/` under a hash of everything that decides its pixels (the cooked scene's content, camera, size, samples, shutter and the renderer version, `RENDER_VERSION` in `film.rs`). A run that is stopped, or a story that is edited, renders only what is new; changing a grade or a caption renders nothing. Frames are then graded per shot, dissolved or faded across transitions, captioned, and piped as raw RGB to `ffmpeg` (H.264, BT.709 tagged, yuv420p, `+faststart`). `--draft` halves the size and uses 8 samples; `--shot`, `--frames a..b` and `--jobs n` select and parallelise; `--frames-dir` also keeps PNG frames; `--titles` shows beat titles. `ffmpeg` must be on the path only when `-o` is given.

### Speed

On four cores, `pebble-flat` at 960x540 and 64 samples renders in about 14 s (2.4 million paths a second), plus 1.2 s to denoise and grade. Cloud-filled skies add about a third. A scene's BVHs build in parallel per geometry; 100 000 instanced trees take under a second to build and render at the speed of a few hundred.

### Known gaps

Image textures; caustics under water and through glass (glass shadows are approximated as tinted); light from clouds onto the ground beyond their shadow; spectral effects. The denoiser is spatial only, so very low sample counts can shimmer between frames of a film.

## Animation and effects

Animation nodes are in `wurld-anim` and effect nodes in `wurld-fx`; `wurld-fx` depends on `wurld-anim` for paths and ground. Both crates are plain functions first (`step_particles`, `step_smoke`, `two_bone`, `frame`) and nodes second, so a host can call them without a graph. Time comes from a `time` parameter that defaults to the expression `$T`, so any node can be slowed, offset or frozen by writing another expression there.

### Characters

A character is three wires: geometry with point attributes `joints` and `weights`, a `Skeleton` and a `Clip`. `skin` joins them at `time`.

| Node | What it does |
| --- | --- |
| `skeleton_humanoid`, `skeleton_load`, `character_load`, `mannequin`, `skeleton_geometry` | The procedural 22-joint humanoid; the skeleton or the body of a library character (`rocketbox/male-adult-01`); a jointed figure that needs no file; a skeleton drawn as bones for checking |
| `clip_load`, `clip_procedural` | A recorded clip by id (`rocketbox/male/walk`, `cmu/golf/drive`, `wurld/walk.bvh`); a walk, run, idle or breathe cycle made from parameters, with no capture behind it |
| `clip_blend`, `clip_layer`, `clip_retarget`, `clip_retime`, `clip_in_place` | Mix two clips (with stride sync), lay one over some joints of another, move a clip to another skeleton by joint names and rest poses, cut/loop/reverse/rescale, remove or keep root motion |
| `clip_ik`, `clip_look_at`, `clip_foot_plant` | Two-bone, FABRIK or CCD reach to a target; turn head and spine to a point; keep feet on the ground and hips above them |
| `skin`, `joint_attach` | Linear blend or dual quaternion skinning; ride a prop on a joint or on a clip track that is not a joint (the golf `Club`) |
| `character_on_path`, `follow_path`, `crowd` | Walk a figure along a curve over a heightfield, clip speed locked to travel so feet do not slide; move any geometry along a curve; many people on paths with varied bodies, clips, pace, size, tint and timing, stepping aside from each other |
| `transform_keys`, `sway` | Keyframed translate, rotate and scale written as `time:x,y,z` keys with easing and noise; wind that bends points by their `flex` attribute and leans packed instances |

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

One renderer, built on wgpu 31, runs in three places: headless on a native device (`Renderer::new_headless`, read back with `read_image` or `read_rgba8`), on a browser canvas with WebGPU, and on a browser canvas with WebGL2 where WebGPU is missing. In a browser the canvas can be an `OffscreenCanvas` inside a worker. Everything is written for the smallest of the three: no base vertex or first instance, no compute, no storage buffers, and uniform data in buffers with dynamic offsets.

```rust
let mut renderer = pollster::block_on(Renderer::new_headless(GpuSettings::default()))?;
renderer.set_scene(&scene)?;              // uploads only what changed
renderer.render(&scene.cameras[0], time)?;
let image = renderer.read_image()?;       // display-referred, linear
```

What a frame holds:

- Instanced meshes with per-instance tint. Materials are the principled `Material` (GGX specular, diffuse, metal), with emission, opacity by dither, thin sheets lit from both sides, and the procedural `Pattern` evaluated in the shader for colour and bump. `shaders/noise.wgsl` is a port of `Pattern::eval`; `tests/pattern.rs` evaluates every pattern on the GPU and compares it with the CPU.
- The sun's shadows from four cascades in one atlas, filtered with rotated taps. Local lights without shadows, up to eight.
- The sky of the scene's `Environment`: the same single-scattering table as the path tracer (`sky.rs`, 128 by 64), drawn as the background with the sun's disc and the cloud layer, and reduced to nine spherical-harmonic coefficients for ambient light. Haze with distance comes from the same numbers, as does fog.
- Water surfaces with moving waves, Fresnel reflection of the sky, and depth tint read from the depth buffer (not on WebGL2, where water is tinted evenly).
- Loose points as camera-facing sprites (`pscale`, `Cd`, `Alpha`, `age` and `life`, `emission`), and polylines with `width` as ribbons: particles, rain, trails and curves.
- HDR in half floats, 4x multisampling where the device allows it for float targets, and the AgX tone curve of `wurld_render::comp`, so exposure and colour match a graded path-traced frame.

The light scale is the path tracer's: a white surface facing the sun at intensity 1 has radiance 1. Depth is reversed and infinite, so a 3 km golf course and a daisy in front of the lens both resolve.

**Updates.** `set_scene` compares what it is given with what it holds. Meshes are kept by the address of their `Arc<Geometry>`, so a geometry the evaluator's cache returned again is not uploaded again; materials are one buffer, rewritten only if a byte changed; each mesh's instances are hashed and their buffer kept when the hash is the same. Moving the sun or changing one material uploads a few hundred bytes. `RenderStats` reports what was uploaded and drawn.

**Large scenes.** A place can hold more than fits on a GPU: `teven` places 38 million meshes (trees with their leaves). Three steps bring that down to a frame:

1. `flat::flatten(root, budget)` resolves nested instancing to at most `GpuSettings::instance_budget` placements (3 million natively, 1 million in a browser). It counts first (`Geometry::census`, which never builds the list) and shares the budget by water-filling: meshes placed a few times are kept whole, and the commonest (leaves, blades) are thinned at random and enlarged, at most four times, so their total area stays what it was.
2. Each mesh's instances are sorted along a Morton curve and cut into chunks of about 128 with a bounding sphere, shuffled inside. Per view (the camera and each shadow cascade) chunks outside the frustum are skipped, and a chunk whose instances are small on screen draws only a leading part of itself: nothing below 0.6 pixels, everything above 4.
3. If the frame is still over `triangle_budget`, small instances are thinned further.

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
| `cookOpen(frame, fps, seed, node)` | Cook the output, or any node: summary, type, per-node times, and what the scene holds (bounds, cameras, routes, counts) |
| `loadStory(json)`, `storyFrame(time)`, `closeStory()` | A story's shots; cook the shot at a time and get its camera, captions and fade |
| `exportObj()`, `exportGlb()`, `render(...)` | The last result as OBJ or GLB; a path-traced still as RGBA bytes |
| `createViewport(canvas, w, h, webgl)` then `render(session, camera, time)`, `resize`, `setExposure`, `setShadows`, `stats` | The realtime renderer on a canvas or an offscreen canvas |

A value that is not a scene still shows: geometry in a neutral studio, a height field as its mesh, a material on a ball (`preview.rs`).

Cooking is one call that runs to completion, so a host keeps its interface live by running the session in a worker and drawing to an `OffscreenCanvas` from there. Results are cached by hash between cooks, so an edit recooks only what depends on it, and a cook whose scene is the same `Arc` as before uploads nothing. Cook times in the browser come from `performance.now` through `wurld_graph::set_clock`, because wasm has no clock of its own.

`tools/check-wasm.mjs` still proves the wasm build computes what the native build does. wasm-bindgen is pinned (`=0.2.131` in `crates/wurld-web/Cargo.toml`) and the CLI must be the same version.

### WURLD Studio (`web/`)

```sh
cd web
npm install
npm run dev        # cargo (wasm32, release) + wasm-bindgen + library index, then Vite on :5173
npm run build      # the same, then a type check and a static site in web/dist
npm test           # the smoke test, against web/dist
```

`scripts/build-wasm.mjs` builds the engine into `src/engine/pkg`; `scripts/build-library.mjs` copies `library/` into `public/library` and writes `index.json`: every asset, place and story with its header and parameters, and every data file with its size. The app fetches the index and the graph files at start and data files (a survey, a character) when a graph names their folder.

The pieces, all plain TypeScript:

| File | What it is |
| --- | --- |
| `src/engine/host.ts`, `worker.ts`, `client.ts` | The engine's host (session and viewport), the worker that runs it, and the promise API the app uses. With no `OffscreenCanvas` the same host runs on the main thread (`?inline`). Only one cook runs at a time; while it runs the newest request waits and older ones are dropped. |
| `src/state.ts` | The document (the graph file itself is the source of truth), selection, undo, overrides, cook results. Every edit goes through `Store.edit`. |
| `src/layout.ts` | Places nodes that have no `ui` position: sources at the top, each node below what it reads. |
| `src/ui/graph.ts`, `palette.ts` | The node editor and the add-node search |
| `src/ui/params.ts`, `controls.ts` | The parameters panel, generated from schemas |
| `src/ui/viewport.ts` | The canvas, the orbit camera, the scene's views, the heads-up display |
| `src/ui/library.ts`, `timeline.ts` | The library browser; frames and story shots |

How it reads: data flows down the graph, inputs on a node's top edge and its output on the bottom. The coloured edge is the node's category. The blue tab is the display flag (the node the viewport shows; any node can be looked at), the amber underline is the graph's output. Cook times sit to the right of each node, bright if it cooked in the last cook and amber if it was slow; an error turns its node red with the message under it and in the status at the top, which jumps to the node. With nothing selected the parameters panel shows the graph: its header, its promoted parameters (edited as overrides for the session, not written to the file) and what the scene holds. A number is a field to type in, a slider if the schema gives a range, and something to scrub by dragging sideways; `=` starts an expression, and `ƒ` switches between the two. The dot beside a changed parameter resets it.

Keys: `Tab` add a node, `Delete`, `D` display, `O` output, `Enter` rename, arrows walk the wires, `F` frame, `L` tidy, `Ctrl+C/V/D`, `Ctrl+Z` and `Ctrl+Shift+Z`, `Space` play, `,` and `.` step, `/` search the library, `[` and `]` hide the side panels, `Ctrl+S` and `Ctrl+O` for files, `?` for the list. Below 860 pixels wide the panels become tabs under the viewport.

URL options: `?open=<library id>` opens an asset or place, `?story=<id>` plays a story, `?webgl` forces WebGL2, `?inline` runs the engine on the main thread, `?fresh` ignores the remembered session.

`web/test/smoke.mjs` drives the built app in headless Chromium with software GL: it waits for `pebble-flat` to cook and draw, edits a place parameter and a node parameter and checks the picture changes each time, checks an expression error lands on its node and undo clears it, adds a node by search, plays a story frame, loads the phone layout, and fails on any console error. Screenshots go to `web/test/out/`. Playwright must be installed already; the script does not install it.

### Known limits

- No hierarchical level of detail: a forest over the instance budget is thinned evenly everywhere, so near trees lose leaves too, and nothing is merged into impostors. A place the size of `teven` draws about 20 million triangles a frame, which wants a real GPU.
- Not drawn in real time: volumes (smoke, clouds as bodies), depth of field, motion blur, reflections of anything but the sky, shadows from local lights, image textures. Clouds are a flat layer. Antialiasing is 4x MSAA; there is no temporal pass.
- The sky table and tone curve are copies of `wurld-render`'s (`wurld-gpu` does not depend on it); they belong in `wurld-core` once, shared.
- A cook cannot be interrupted or sliced: the worker keeps the interface live, but the viewport waits for the cook, and in `?inline` mode the page waits too. `wasm32` has four gigabytes at most; a place can cook natively and still be too large for a tab.
- WebGPU has not been run in a browser here (headless Chromium offers none without a GPU); the same code is tested natively on Vulkan and in the browser on WebGL2.
- The studio does not edit a graph's promoted parameter list, its header or its inputs; it does not draw thumbnails in the library, show routes, or look inside an asset node (open the asset instead). Story files are played, not edited. Wires are not type-checked while dragging; the cook says what is wrong.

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
(cd web && npm install && npm run build && npm test)                                              # the studio, and its smoke test

cargo run -p wurld-cli -- cook library/places/pebble-flat/place.json
cargo run -p wurld-cli -- cook library/places/pebble-flat/place.json --set stones=100000 --frame 24
cargo run -p wurld-cli -- check library/places/*/place.json library/assets/*/*.json
cargo run -p wurld-cli -- nodes scatter
cargo run -p wurld-cli -- assets
cargo run -p wurld-cli -- export library/assets/rock/boulder.json -o boulder.obj
cargo run --release -p wurld-cli -- export library/places/pebble-flat/place.json -o pebble-flat.glb
cargo run --release -p wurld-cli -- render library/places/pebble-flat/place.json -o pebble.png --size 1920x1080 --samples 128
cargo run --release -p wurld-cli -- render library/assets/rock/boulder.json -o boulder.exr      # an asset, in the studio, all layers
cargo run --release -p wurld-cli -- thumbs                                                      # every asset to library/thumbs/
cargo run --release -p wurld-cli -- film library/places/pebble-flat/morning.story.json --draft -o morning.mp4
cargo run --release -p wurld-cli -- film library/places/pebble-flat/morning.story.json --shot rise --frames 240..264 --jobs 2
cargo run --release -p wurld-render --features parallel --example gallery -- out/gallery all 64 # the renderer's test scenes
cargo run -p wurld-cli -- new asset plant/fern
```

`cargo test -p wurld-nodes --test library` cooks every asset and place in `library/` and shoots the first and last frame of every story, so a new library file is tested as soon as it is added.

## Not done yet

- Rendering: the CPU renderer does not draw image textures, caustics or skinned characters' motion blur; see "Known gaps" under "Rendering and compositing". For the realtime renderer and the studio see "Known limits" under "Realtime and studio".
- `wurld-io`: GLB has no skins, animation, curves or textures. EXR reads and writes ZIP and uncompressed scanline files only.
- `wurld-anim` and `wurld-fx`: see "Known limits" under "Animation and effects". Faces, fingers and cloth on characters are not animated; there is no fluid surface simulation.
- No node yet makes or meshes a `HeightField`, makes a `Volume`, or adds lights, cameras, routes, water or volumes to a `Scene`. `scene_output` makes one camera, `main`.
- `Geometry::triangulate` and `tri_mesh` fan polygons and so assume they are convex. Polylines render as curves only with a `width` attribute.
- Expressions have no vec4 type, so code cannot set `orient`.
- A simulation plans one job per frame back to its start on every cook. That is cheap for shots of a few thousand frames; a checkpoint scheme would be needed beyond that. Cache eviction is by age only, with no memory budget.
- The cache is in memory. The hashes are stable, so a disk cache is possible, but none exists.
