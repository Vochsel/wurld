//! Heightfields: generation, layer maths, masks, erosion, shaping along
//! curves and outlines, surveys, and meshing into geometry.
//!
//! A `HeightField` is a set of named layers on one grid. `height` is the
//! ground in metres; every other layer is a mask or a measure that later
//! nodes read by name. Nodes are named `hf_*`; they take a heightfield, change
//! or add layers, and return it. See "Terrain and water" in
//! `docs/ARCHITECTURE.md` for the conventions.

mod erode;
mod mesh;
mod recipe;
pub(crate) mod shape;
mod survey;

use std::sync::Arc;
use wurld_core::field::Grid;
use wurld_core::math::{atan2, lerp, pow, smoothstep};
use wurld_core::noise::{perlin2, value2, worley2};
use wurld_core::{AttribSet, Column, Field, HeightField, Vec2, Vec3};
use wurld_graph::{Cook, CookError, NodeDef, ParamDef, Registry, ValueType};

/// The most cells a heightfield may have: 8192 squared.
const MAX_CELLS: usize = 8192 * 8192;

pub fn register(registry: &mut Registry) {
    register_basics(registry);
    register_masks(registry);
    erode::register(registry);
    shape::register(registry);
    mesh::register(registry);
    recipe::register(registry);
    survey::register(registry);
}

/// The heightfield wired to an input.
pub(crate) fn heightfield(c: &Cook, name: &str) -> Result<Arc<HeightField>, CookError> {
    c.get(name)
}

/// A layer by name, or an error that lists the layers there are.
pub(crate) fn layer<'a>(terrain: &'a HeightField, name: &str) -> Result<&'a Arc<Field>, CookError> {
    terrain.layer(name).ok_or_else(|| {
        let known: Vec<&str> = terrain.layers().map(|(name, _)| name).collect();
        format!("there is no layer `{name}`; these exist: {}", known.join(", ")).into()
    })
}

/// The layer a `mask` parameter names, or `None` when it is empty.
pub(crate) fn mask<'a>(terrain: &'a HeightField, name: &str) -> Result<Option<&'a [f32]>, CookError> {
    match name {
        "" => Ok(None),
        name => Ok(Some(layer(terrain, name)?.data())),
    }
}

/// Layer names are identifiers, so code can read them as `@name`.
pub(crate) fn check_name(name: &str) -> Result<(), CookError> {
    let mut chars = name.chars();
    let ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    match ok {
        true => Ok(()),
        false => Err(format!("`{name}` is not a layer name; use letters, digits and `_`").into()),
    }
}

/// Adds or replaces a layer from samples on the terrain's grid.
pub(crate) fn set_layer(terrain: &mut HeightField, name: &str, data: Vec<f32>) -> Result<(), CookError> {
    check_name(name)?;
    let field = Field::from_data(terrain.grid(), data).ok_or("internal: a layer has the wrong number of samples")?;
    terrain
        .set_layer(name, Arc::new(field))
        .map_err(|_| "internal: a layer has the wrong grid".into())
}

/// The samples of a layer to edit, or zeros if it does not exist yet.
pub(crate) fn layer_or_zero(terrain: &HeightField, name: &str) -> Vec<f32> {
    terrain
        .layer(name)
        .map_or_else(|| vec![0.0; terrain.grid().len()], |f| f.data().to_vec())
}

/// The layers a `layers` parameter names: `*` is all but `height`, and
/// otherwise names are separated by spaces or commas.
pub(crate) fn named_layers<'a>(
    terrain: &'a HeightField,
    names: &str,
) -> Result<Vec<(&'a str, &'a Arc<Field>)>, CookError> {
    if names.trim() == "*" {
        return Ok(terrain
            .layers()
            .filter(|(name, _)| *name != HeightField::HEIGHT)
            .collect());
    }
    names
        .split([' ', ','])
        .filter(|name| !name.is_empty())
        .map(|name| {
            let (key, field) = terrain.layers().find(|(key, _)| *key == name).ok_or_else(|| {
                layer(terrain, name)
                    .err()
                    .unwrap_or_else(|| "internal: layer lookup".into())
            })?;
            Ok((key, field))
        })
        .collect()
}

/// World position (x, z) of every cell, row by row.
pub(crate) fn cell_centres(grid: Grid) -> impl Iterator<Item = Vec2> {
    (0..grid.nz).flat_map(move |j| (0..grid.nx).map(move |i| grid.centre(i, j)))
}

/// One fractal noise sample in 0..1 at a position already multiplied by the frequency.
fn fractal(kind: &str, mut q: Vec2, octaves: u32, lacunarity: f32, gain: f32, seed: u32) -> f32 {
    let (mut sum, mut amplitude, mut total) = (0.0, 1.0, 0.0);
    for octave in 0..octaves.max(1) {
        let s = seed.wrapping_add(octave.wrapping_mul(0x9E37_79B9));
        let n = match kind {
            "ridged" => {
                let r = 1.0 - perlin2(q, s).abs().min(1.0);
                r * r
            }
            "billow" => perlin2(q, s).abs().min(1.0),
            "worley" => worley2(q, s).min(1.0),
            "value" => value2(q, s),
            _ => (perlin2(q, s) * 0.5 + 0.5).clamp(0.0, 1.0),
        };
        sum += amplitude * n;
        total += amplitude;
        amplitude *= gain;
        q *= lacunarity;
    }
    sum / total
}

/// Blends `new` over `old` by an operation, an amount and an optional mask value.
fn apply(op: &str, old: f32, new: f32, amount: f32) -> f32 {
    let result = match op {
        "add" => old + new,
        "subtract" => old - new,
        "multiply" => old * new,
        "min" => old.min(new),
        "max" => old.max(new),
        _ => new, // set, replace, blend
    };
    lerp(old, result, amount)
}

const OPS: [&str; 6] = ["add", "set", "multiply", "max", "min", "subtract"];

fn register_basics(registry: &mut Registry) {
    registry.add(
        NodeDef::new("hf_create", "terrain", "A flat heightfield: the start of a terrain.")
            .output(ValueType::HeightField)
            .param(
                ParamDef::vec3("size", [1000.0, 0.0, 1000.0])
                    .doc("Extent in metres along x and z. The y component is ignored."),
            )
            .param(
                ParamDef::float("cell", 2.0)
                    .range(0.1, 100.0)
                    .doc("Size of one square cell in metres."),
            )
            .param(
                ParamDef::vec3("centre", [0.0; 3])
                    .doc("Where the middle of the grid lies. The y component is ignored."),
            )
            .param(ParamDef::float("height", 0.0).doc("Starting height in metres."))
            .cook(|c| {
                let (size, cell, centre) = (c.vec3("size"), c.f32("cell"), c.vec3("centre"));
                if cell <= 0.0 || size.x <= 0.0 || size.z <= 0.0 {
                    return Err("`size` and `cell` must be above 0".into());
                }
                let (nx, nz) = ((size.x / cell).round().max(1.0), (size.z / cell).round().max(1.0));
                if nx * nz > MAX_CELLS as f32 {
                    return Err(format!("{nx} by {nz} cells is too many; raise `cell`").into());
                }
                let grid = Grid {
                    nx: nx as u32,
                    nz: nz as u32,
                    min: Vec2::new(centre.x - nx * cell / 2.0, centre.z - nz * cell / 2.0),
                    cell,
                };
                Ok(HeightField::from_height(Field::new(grid, c.f32("height"))).into())
            }),
    );
    registry.add(
        NodeDef::new(
            "hf_noise",
            "terrain",
            "Adds fractal noise to a layer: rolling fbm, sharp ridges, billows or cells, optionally with a warped domain.",
        )
        .input("in", ValueType::HeightField)
        .output(ValueType::HeightField)
        .param(ParamDef::string("layer", "height").doc("The layer to change. It is created (as zeros) if missing."))
        .param(ParamDef::choice("kind", &["fbm", "ridged", "billow", "worley", "value"]).doc(
            "`fbm` rolls, `ridged` makes sharp crests, `billow` makes rounded mounds with creases, `worley` makes cells, `value` is the legacy lattice noise.",
        ))
        .param(ParamDef::float("amplitude", 50.0).range(-1000.0, 1000.0).doc("Height of the noise in metres (or in mask units)."))
        .param(ParamDef::float("frequency", 0.002).range(0.0001, 1.0).doc("Features per metre: 0.002 gives hills about 500 m across."))
        .param(ParamDef::int("octaves", 5).range(1.0, 10.0).doc("Layers of detail, each finer than the last."))
        .param(ParamDef::float("lacunarity", 2.0).range(1.5, 3.0).doc("How much finer each octave is."))
        .param(ParamDef::float("gain", 0.5).range(0.1, 0.9).doc("How much weaker each octave is."))
        .param(ParamDef::float("power", 1.0).range(0.2, 5.0).doc("Raises the 0 to 1 signal to this power: above 1 widens valleys and sharpens peaks."))
        .param(ParamDef::bool("signed", false).doc("Centre the noise on zero (-amplitude to amplitude) instead of 0 to amplitude."))
        .param(ParamDef::float("warp", 0.0).range(0.0, 1000.0).doc("Metres by which a second noise bends the domain. 0 is off."))
        .param(ParamDef::float("warp_frequency", 0.001).range(0.0001, 1.0).doc("Features per metre of the bending noise."))
        .param(ParamDef::vec3("offset", [0.0; 3]).doc("Slides the pattern: metres added to x and z before sampling."))
        .param(ParamDef::choice("mode", &OPS).doc("How the noise meets what the layer holds."))
        .param(ParamDef::string("mask", "").doc("A layer that scales the effect cell by cell. Empty applies it everywhere."))
        .param(ParamDef::int("seed", 0).doc("Changes the pattern."))
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let grid = terrain.grid();
            let name = c.str("layer");
            let mut data = layer_or_zero(&terrain, name);
            let (kind, mode, seed) = (c.str("kind"), c.str("mode"), c.seed("seed"));
            let (amplitude, frequency, power) = (c.f32("amplitude"), c.f32("frequency"), c.f32("power"));
            let (octaves, lacunarity, gain) = (c.usize("octaves").clamp(1, 16) as u32, c.f32("lacunarity"), c.f32("gain"));
            let (warp, warp_frequency, signed) = (c.f32("warp"), c.f32("warp_frequency"), c.bool("signed"));
            let offset = Vec2::new(c.vec3("offset").x, c.vec3("offset").z);
            let weights = mask(&terrain, c.str("mask"))?;
            for (k, centre) in cell_centres(grid).enumerate() {
                let weight = weights.map_or(1.0, |w| w[k]);
                if weight == 0.0 {
                    continue;
                }
                let mut p = centre + offset;
                if warp > 0.0 {
                    let w = p * warp_frequency;
                    p += warp
                        * Vec2::new(
                            perlin2(w, seed ^ 0x5bd1_e995),
                            perlin2(w + Vec2::new(31.7, -12.3), seed ^ 0x1b87_3593),
                        );
                }
                let mut n = fractal(kind, p * frequency, octaves, lacunarity, gain, seed);
                if power != 1.0 {
                    n = pow(n.max(0.0), power);
                }
                if signed {
                    n = n * 2.0 - 1.0;
                }
                data[k] = apply(mode, data[k], n * amplitude, weight);
            }
            set_layer(&mut terrain, name, data)?;
            Ok(terrain.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "hf_combine",
            "terrain",
            "Combines a layer of heightfield `b` into `a`: add, subtract, multiply, min, max or blend. `b` may have another grid; it is read at `a`'s cells.",
        )
        .input("a", ValueType::HeightField)
        .input("b", ValueType::HeightField)
        .output(ValueType::HeightField)
        .param(ParamDef::string("layer", "height").doc("The layer of `a` to change. It is created (as zeros) if missing."))
        .param(ParamDef::string("source", "").doc("The layer of `b` to read. Empty reads the layer of the same name."))
        .param(ParamDef::choice("op", &["add", "subtract", "multiply", "min", "max", "blend"]).doc("`blend` fades from `a` to `b` by `amount`."))
        .param(ParamDef::float("amount", 1.0).range(0.0, 1.0).doc("Strength: 0 leaves `a` as it is."))
        .param(ParamDef::string("mask", "").doc("A layer of `a` that scales the effect cell by cell."))
        .cook(|c| {
            let (a, b) = (heightfield(c, "a")?, heightfield(c, "b")?);
            let mut terrain = (*a).clone();
            let name = c.str("layer");
            let source = layer(&b, if c.str("source").is_empty() { name } else { c.str("source") })?;
            let (op, amount) = (c.str("op"), c.f32("amount"));
            let weights = mask(&a, c.str("mask"))?;
            let mut data = layer_or_zero(&terrain, name);
            let same = source.grid() == terrain.grid();
            for (k, centre) in cell_centres(terrain.grid()).enumerate() {
                let other = if same { source.data()[k] } else { source.linear(centre.x, centre.y) };
                data[k] = apply(op, data[k], other, amount * weights.map_or(1.0, |w| w[k]));
            }
            set_layer(&mut terrain, name, data)?;
            Ok(terrain.into())
        }),
    );
    registry.add(
        NodeDef::new("hf_layer", "terrain", "Copies, renames, deletes or fills a layer.")
            .input("in", ValueType::HeightField)
            .output(ValueType::HeightField)
            .param(ParamDef::choice("op", &["copy", "rename", "delete", "fill"]).doc("What to do with `layer`."))
            .param(ParamDef::string("layer", "mask").doc("The layer to read, delete or fill."))
            .param(ParamDef::string("to", "copy").doc("The new name, for `copy` and `rename`."))
            .param(ParamDef::float("value", 0.0).doc("The value `fill` writes everywhere."))
            .cook(|c| {
                let input = heightfield(c, "in")?;
                let (op, name, to) = (c.str("op"), c.str("layer"), c.str("to"));
                if op == "fill" {
                    let mut terrain = (*input).clone();
                    set_layer(&mut terrain, name, vec![c.f32("value"); input.grid().len()])?;
                    return Ok(terrain.into());
                }
                let source = layer(&input, name)?.clone();
                if op != "copy" && name == HeightField::HEIGHT {
                    return Err("the layer `height` cannot be renamed or deleted".into());
                }
                // A heightfield cannot drop a layer, so rebuild it from the ones kept.
                let mut terrain = HeightField::from_height(input.height().clone());
                for (key, field) in input.layers().filter(|(key, _)| op == "copy" || *key != name) {
                    terrain
                        .set_layer(key, field.clone())
                        .map_err(|_| "internal: grid mismatch")?;
                }
                if op != "delete" {
                    check_name(to)?;
                    terrain.set_layer(to, source).map_err(|_| "internal: grid mismatch")?;
                }
                Ok(terrain.into())
            }),
    );
    registry.add(
        NodeDef::new(
            "hf_remap",
            "terrain",
            "Remaps a layer from one range to another: normalise a measure into a mask, invert it, sharpen it.",
        )
        .input("in", ValueType::HeightField)
        .output(ValueType::HeightField)
        .param(ParamDef::string("layer", "mask").doc("The layer to read."))
        .param(ParamDef::string("to", "").doc("The layer to write. Empty writes back to `layer`."))
        .param(ParamDef::float("from_min", 0.0).doc("The input value that becomes `to_min`."))
        .param(ParamDef::float("from_max", 1.0).doc("The input value that becomes `to_max`."))
        .param(ParamDef::float("to_min", 0.0).doc("Output at `from_min`. Swap the two outputs to invert."))
        .param(ParamDef::float("to_max", 1.0).doc("Output at `from_max`."))
        .param(ParamDef::bool("clamp", true).doc("Hold values outside the input range at the ends."))
        .param(ParamDef::bool("smooth", false).doc("Ease in and out of the range (smoothstep). Implies `clamp`."))
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let name = c.str("layer");
            let to = if c.str("to").is_empty() { name } else { c.str("to") };
            let (a, b, lo, hi) = (c.f32("from_min"), c.f32("from_max"), c.f32("to_min"), c.f32("to_max"));
            if a == b {
                return Err("`from_min` and `from_max` are equal".into());
            }
            let (clamp, smooth) = (c.bool("clamp"), c.bool("smooth"));
            let data = layer(&terrain, name)?
                .data()
                .iter()
                .map(|&v| {
                    let t = match (smooth, clamp) {
                        (true, _) => smoothstep(a, b, v),
                        (false, true) => ((v - a) / (b - a)).clamp(0.0, 1.0),
                        (false, false) => (v - a) / (b - a),
                    };
                    lerp(lo, hi, t)
                })
                .collect();
            set_layer(&mut terrain, to, data)?;
            Ok(terrain.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "hf_wrangle",
            "terrain",
            "Runs code on every cell. `@height` and every other layer are numbers to read and write; assigning a new name makes a layer: `@snow = smoothstep(900, 1100, @height) * (1 - @slope);`",
        )
        .input("in", ValueType::HeightField)
        .output(ValueType::HeightField)
        .param(ParamDef::code("code", "").doc(
            "Assignments separated by `;`. `@P` is the cell's position (x, height, z) and is read-only, as are `@ix` and `@iz`, the cell's column and row. `@elemnum` is the cell index, row by row from the north-west.",
        ))
        .cook(|c| {
            let input = heightfield(c, "in")?;
            let grid = input.grid();
            let mut cells = AttribSet::with_len(grid.len());
            let heights = input.height().data();
            let positions: Vec<Vec3> = cell_centres(grid)
                .zip(heights)
                .map(|(p, &h)| Vec3::new(p.x, h, p.y))
                .collect();
            cells.set("P", positions)?;
            cells.set("ix", (0..grid.len()).map(|k| (k % grid.nx as usize) as i32).collect())?;
            cells.set("iz", (0..grid.len()).map(|k| (k / grid.nx as usize) as i32).collect())?;
            for (name, field) in input.layers() {
                cells.set(name, field.data().to_vec())?;
            }
            c.program("code").run(&mut cells)?;
            let mut terrain = (*input).clone();
            for (name, column) in cells.columns() {
                if matches!(name, "P" | "ix" | "iz") {
                    continue;
                }
                let Column::F32(values) = column else {
                    return Err(format!("@{name} is not a number; layers hold one number per cell").into());
                };
                if input.layer(name).is_some_and(|old| old.data() == values.as_slice()) {
                    continue;
                }
                set_layer(&mut terrain, name, values.to_vec())?;
            }
            Ok(terrain.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "hf_blur",
            "terrain",
            "Blurs a layer: softens a mask's edge or smooths the ground.",
        )
        .input("in", ValueType::HeightField)
        .output(ValueType::HeightField)
        .param(ParamDef::string("layer", "height").doc("The layer to blur."))
        .param(
            ParamDef::float("radius", 4.0)
                .range(0.0, 200.0)
                .doc("Blur radius in metres."),
        )
        .param(
            ParamDef::int("passes", 3)
                .range(1.0, 6.0)
                .doc("Box blur passes. Three is close to a Gaussian."),
        )
        .param(ParamDef::string("mask", "").doc("A layer that scales the effect cell by cell."))
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let grid = terrain.grid();
            let name = c.str("layer");
            let source = layer(&terrain, name)?.data().to_vec();
            let radius = (c.f32("radius") / grid.cell).round().max(0.0) as usize;
            let mut data = source.clone();
            if radius > 0 {
                for _ in 0..c.usize("passes").clamp(1, 16) {
                    data = box_blur(&data, grid.nx as usize, grid.nz as usize, radius);
                }
            }
            if let Some(weights) = mask(&terrain, c.str("mask"))? {
                for (k, v) in data.iter_mut().enumerate() {
                    *v = lerp(source[k], *v, weights[k]);
                }
            }
            set_layer(&mut terrain, name, data)?;
            Ok(terrain.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "hf_terrace",
            "terrain",
            "Cuts the ground into level steps, like rice terraces or layered rock.",
        )
        .input("in", ValueType::HeightField)
        .output(ValueType::HeightField)
        .param(
            ParamDef::float("step", 10.0)
                .range(0.1, 200.0)
                .doc("Height of one terrace in metres."),
        )
        .param(
            ParamDef::float("sharpness", 0.7)
                .range(0.0, 1.0)
                .doc("0 leaves the slope alone; 1 makes flat treads and vertical risers."),
        )
        .param(ParamDef::float("offset", 0.0).doc("Height of a tread edge, to slide the steps up or down, in metres."))
        .param(ParamDef::string("mask", "").doc("A layer that scales the effect cell by cell."))
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let (step, sharpness, offset) = (c.f32("step"), c.f32("sharpness").clamp(0.0, 1.0), c.f32("offset"));
            if step <= 0.0 {
                return Err("`step` must be above 0".into());
            }
            let weights = mask(&terrain, c.str("mask"))?;
            let exponent = 1.0 + sharpness * sharpness * 24.0;
            let mut data = terrain.height().data().to_vec();
            for (k, h) in data.iter_mut().enumerate() {
                let v = (*h - offset) / step;
                let (tread, t) = (v.floor(), v - v.floor());
                // Flat near the tread's level, steep in the middle of the riser.
                let shaped = if t < 0.5 {
                    0.5 * pow(2.0 * t, exponent)
                } else {
                    1.0 - 0.5 * pow(2.0 * (1.0 - t), exponent)
                };
                let stepped = (tread + shaped) * step + offset;
                *h = lerp(*h, stepped, weights.map_or(1.0, |w| w[k]));
            }
            set_layer(&mut terrain, HeightField::HEIGHT, data)?;
            Ok(terrain.into())
        }),
    );
}

/// One pass of a box blur of `radius` cells, with edges held.
pub(crate) fn box_blur(data: &[f32], nx: usize, nz: usize, radius: usize) -> Vec<f32> {
    let window = (2 * radius + 1) as f32;
    let pass = |source: &[f32], n: usize, lines: usize, at: &dyn Fn(usize, usize) -> usize| {
        let mut out = vec![0.0; source.len()];
        for line in 0..lines {
            let read = |i: isize| source[at(line, i.clamp(0, n as isize - 1) as usize)];
            let mut sum: f32 = (-(radius as isize)..=radius as isize).map(read).sum();
            for i in 0..n {
                out[at(line, i)] = sum / window;
                sum += read(i as isize + radius as isize + 1) - read(i as isize - radius as isize);
            }
        }
        out
    };
    let rows = pass(data, nx, nz, &|j, i| j * nx + i);
    pass(&rows, nz, nx, &|i, j| j * nx + i)
}

/// Slope (d/dx, d/dz) of a layer at a cell, by central differences.
pub(crate) fn gradient(field: &Field, i: i32, j: i32) -> Vec2 {
    Vec2::new(
        field.at(i + 1, j) - field.at(i - 1, j),
        field.at(i, j + 1) - field.at(i, j - 1),
    ) / (2.0 * field.grid().cell)
}

fn register_masks(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "hf_mask_slope",
            "terrain",
            "Writes a mask of how steep the ground is: 0 at or below `from` degrees, 1 at or above `to`.",
        )
        .input("in", ValueType::HeightField)
        .output(ValueType::HeightField)
        .param(ParamDef::string("layer", "slope").doc("The layer to write."))
        .param(
            ParamDef::float("from", 15.0)
                .range(0.0, 90.0)
                .doc("Slope in degrees where the mask starts to rise."),
        )
        .param(
            ParamDef::float("to", 40.0)
                .range(0.0, 90.0)
                .doc("Slope in degrees where the mask reaches 1. Below `from` inverts the mask: 1 on flat ground."),
        )
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let grid = terrain.grid();
            let (from, to) = (c.f32("from"), c.f32("to"));
            if from == to {
                return Err("`from` and `to` are equal".into());
            }
            let height = terrain.height().clone();
            let mut data = Vec::with_capacity(grid.len());
            for j in 0..grid.nz as i32 {
                for i in 0..grid.nx as i32 {
                    let angle = atan2(gradient(&height, i, j).length(), 1.0).to_degrees();
                    data.push(smoothstep(from, to, angle));
                }
            }
            set_layer(&mut terrain, c.str("layer"), data)?;
            Ok(terrain.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "hf_mask_altitude",
            "terrain",
            "Writes a mask of height: 0 at or below `from` metres, 1 at or above `to`.",
        )
        .input("in", ValueType::HeightField)
        .output(ValueType::HeightField)
        .param(ParamDef::string("layer", "altitude").doc("The layer to write."))
        .param(ParamDef::float("from", 0.0).doc("Height in metres where the mask starts to rise."))
        .param(
            ParamDef::float("to", 100.0)
                .doc("Height in metres where the mask reaches 1. Below `from` inverts the mask."),
        )
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let (from, to) = (c.f32("from"), c.f32("to"));
            if from == to {
                return Err("`from` and `to` are equal".into());
            }
            let data = terrain
                .height()
                .data()
                .iter()
                .map(|&h| smoothstep(from, to, h))
                .collect();
            set_layer(&mut terrain, c.str("layer"), data)?;
            Ok(terrain.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "hf_mask_curvature",
            "terrain",
            "Writes a mask of how the ground bends: ridges and crests (`convex`), gullies and hollows (`concave`), or both.",
        )
        .input("in", ValueType::HeightField)
        .output(ValueType::HeightField)
        .param(ParamDef::string("layer", "curvature").doc("The layer to write."))
        .param(ParamDef::choice("kind", &["convex", "concave", "both"]).doc("Which way of bending counts."))
        .param(ParamDef::float("radius", 8.0).range(0.5, 200.0).doc("The scale of the features to find, in metres."))
        .param(ParamDef::float("strength", 1.0).range(0.01, 100.0).doc("Multiplies the mask. At 1, ground that rises or falls away by a tenth of `radius` reads as 1."))
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let grid = terrain.grid();
            let step = (c.f32("radius") / grid.cell).round().max(1.0) as i32;
            let reach = step as f32 * grid.cell;
            let (kind, strength) = (c.str("kind"), c.f32("strength"));
            let height = terrain.height().clone();
            let mut data = Vec::with_capacity(grid.len());
            for j in 0..grid.nz as i32 {
                for i in 0..grid.nx as i32 {
                    let around = height.at(i - step, j) + height.at(i + step, j) + height.at(i, j - step) + height.at(i, j + step);
                    // Metres the cell stands above the mean of its surroundings.
                    let proud = height.at(i, j) - around / 4.0;
                    let v = match kind {
                        "convex" => proud,
                        "concave" => -proud,
                        _ => proud.abs(),
                    };
                    data.push((v / (0.1 * reach) * strength).clamp(0.0, 1.0));
                }
            }
            set_layer(&mut terrain, c.str("layer"), data)?;
            Ok(terrain.into())
        }),
    );
}

#[cfg(test)]
mod tests;
