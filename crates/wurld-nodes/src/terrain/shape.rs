//! Shaping the ground along curves and inside outlines: channels, roads,
//! pads, and the masks that say where they are.

use super::{heightfield, layer_or_zero, set_layer};
use crate::curve::shapes::{Shape, centroid, nearest_on_path, resample, shapes, xz};
use wurld_core::field::{Grid, point_in_polygon};
use wurld_core::math::{lerp, smoothstep};
use wurld_core::{Field, HeightField, Vec2};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

/// The cell columns and rows whose centres lie within `reach` of a box.
fn cells_near(grid: Grid, lo: Vec2, hi: Vec2, reach: f32) -> (std::ops::Range<u32>, std::ops::Range<u32>) {
    let origin = grid.min + grid.cell / 2.0;
    let a = (lo - reach - origin) / grid.cell;
    let b = (hi + reach - origin) / grid.cell;
    let clamp = |v: f32, n: u32| v.clamp(0.0, n as f32) as u32;
    (
        clamp(a.x.floor(), grid.nx)..clamp(b.x.ceil() + 1.0, grid.nx),
        clamp(a.y.floor(), grid.nz)..clamp(b.y.ceil() + 1.0, grid.nz),
    )
}

/// Calls `hit(cell, signed distance)` for every cell within `reach` metres of
/// a shape. For outlines the distance is negative inside; for open paths it
/// is the distance to the line.
pub(crate) fn near_shape(grid: Grid, flat: &[Vec2], closed: bool, reach: f32, mut hit: impl FnMut(usize, f32)) {
    if flat.is_empty() {
        return;
    }
    let (lo, hi) = flat
        .iter()
        .fold((flat[0], flat[0]), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let (columns, rows) = cells_near(grid, lo, hi, reach.max(0.0));
    // Rows are measured on every core and handed over in order, so the
    // result does not depend on how the work was split.
    let rows: Vec<u32> = rows.collect();
    let found = crate::plant::par_map(&rows, |_, &j| {
        let mut row = Vec::new();
        for i in columns.clone() {
            let p = grid.centre(i, j);
            let mut d = nearest_on_path(flat, closed, p).0;
            if closed && point_in_polygon(flat, p) {
                d = -d;
            }
            if d < reach {
                row.push(((j * grid.nx + i) as usize, d));
            }
        }
        row
    });
    for (k, d) in found.into_iter().flatten() {
        hit(k, d);
    }
}

/// For each cell within `reach` of a path, the nearest distance and the
/// value interpolated along the path there. Segment by segment, so long
/// paths cost only the cells beside them.
fn near_path(grid: Grid, flat: &[Vec2], values: &[f32], reach: f32, mut hit: impl FnMut(usize, f32, f32)) {
    for (s, pair) in flat.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let (columns, rows) = cells_near(grid, a.min(b), a.max(b), reach);
        let ab = b - a;
        let length_squared = ab.length_squared().max(1e-9);
        for j in rows {
            for i in columns.clone() {
                let p = grid.centre(i, j) - a;
                let t = (p.dot(ab) / length_squared).clamp(0.0, 1.0);
                let d = (p - ab * t).length();
                if d < reach {
                    hit((j * grid.nx + i) as usize, d, lerp(values[s], values[s + 1], t));
                }
            }
        }
    }
}

/// The elevations a carved way follows, one per point of `path`.
fn way_levels(height: &Field, path: &[wurld_core::Vec3], elevation: &str, half: f32, smooth: usize) -> Vec<f32> {
    let mut levels: Vec<f32> = match elevation {
        "curve" => path.iter().map(|p| p.y).collect(),
        "downhill" => {
            // Water finds the lowest ground about the line, and only runs down.
            let mut v: Vec<f32> = path
                .iter()
                .map(|p| {
                    let ring = (0..8).map(|a| {
                        let (dx, dz) = [
                            (1.0, 0.0),
                            (0.7, 0.7),
                            (0.0, 1.0),
                            (-0.7, 0.7),
                            (-1.0, 0.0),
                            (-0.7, -0.7),
                            (0.0, -1.0),
                            (0.7, -0.7),
                        ][a];
                        height.cubic(p.x + dx * half * 1.2, p.z + dz * half * 1.2)
                    });
                    ring.fold(height.cubic(p.x, p.z), f32::min)
                })
                .collect();
            let flip = v.first() < v.last();
            if flip {
                v.reverse();
            }
            let mut low = f32::MAX;
            for level in &mut v {
                low = low.min(*level);
                *level = low;
            }
            if flip {
                v.reverse();
            }
            v
        }
        _ => path.iter().map(|p| height.cubic(p.x, p.z)).collect(),
    };
    smooth_levels(&mut levels, smooth);
    levels
}

/// Smooths levels along a line with `passes` of a 1-2-1 filter. The ends are
/// held, so a slope is not pulled level where the line stops.
pub(crate) fn smooth_levels(levels: &mut Vec<f32>, passes: usize) {
    let n = levels.len();
    for _ in 0..passes {
        *levels = (0..n)
            .map(|i| match i {
                i if i == 0 || i == n - 1 => levels[i],
                i => (levels[i - 1] + 2.0 * levels[i] + levels[i + 1]) / 4.0,
            })
            .collect();
    }
}

/// The level each outline is flattened to.
fn pad_level(height: &Field, shape: &Shape, level: &str, value: f32) -> f32 {
    let on_ground = |p: &wurld_core::Vec3| height.cubic(p.x, p.z);
    let heights = || shape.points.iter().map(on_ground);
    match level {
        "centre" => on_ground(&centroid(&shape.points)),
        "min" => heights().fold(f32::MAX, f32::min),
        "max" => heights().fold(f32::MIN, f32::max),
        "shape" => centroid(&shape.points).y,
        "value" => value,
        _ => heights().sum::<f32>() / shape.points.len() as f32,
    }
}

pub(super) fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "hf_carve",
            "terrain",
            "Cuts or grades the ground along curves: a stream bed that only runs downhill, a road or path that follows the land, a ramp at the curve's own heights. A curve's `width` attribute (metres, on points or primitives) overrides `half_width`.",
        )
        .input("in", ValueType::HeightField)
        .input("curves", ValueType::Geometry)
        .output(ValueType::HeightField)
        .param(ParamDef::float("half_width", 2.0).range(0.1, 100.0).doc("Half the width of the level bed, in metres."))
        .param(ParamDef::float("falloff", 4.0).range(0.0, 100.0).doc("Width of the bank on each side, where the bed eases into the ground, in metres."))
        .param(ParamDef::choice("elevation", &["terrain", "downhill", "curve"]).doc(
            "The level the bed follows: `terrain` is the ground under the line, smoothed; `downhill` is the lowest ground about the line and never climbs, for water; `curve` is the curve's own y.",
        ))
        .param(ParamDef::float("offset", 0.0).range(-20.0, 20.0).doc("Metres added to the level: negative sinks the bed, positive raises a causeway."))
        .param(ParamDef::float("depth", 0.0).range(0.0, 20.0).doc("Extra depth in the middle of the bed, rounding it into a channel, in metres."))
        .param(ParamDef::choice("mode", &["grade", "cut", "fill"]).doc("`grade` moves the ground to the bed both ways; `cut` only lowers it; `fill` only raises it."))
        .param(ParamDef::int("smooth", 8).range(0.0, 64.0).doc("Passes of smoothing of the level along the line."))
        .param(ParamDef::float("spacing", 3.0).range(0.2, 50.0).doc("Distance between the samples of the level along the line, in metres."))
        .param(ParamDef::string("mask", "").doc("If named, a layer that receives 1 on the bed fading to 0 across the bank (the larger of this and what it held)."))
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let curves = c.geometry("curves")?;
            let grid = terrain.grid();
            let source = terrain.height().clone();
            let (falloff, offset, depth) = (c.f32("falloff").max(0.0), c.f32("offset"), c.f32("depth"));
            let (elevation, mode, spacing) = (c.str("elevation"), c.str("mode"), c.f32("spacing").max(0.05));
            // The nearest way wins each cell: its distance, level and half width.
            let mut nearest = vec![f32::MAX; grid.len()];
            let mut level = vec![0.0f32; grid.len()];
            let mut halves = vec![0.0f32; grid.len()];
            for shape in shapes(&curves) {
                let half = shape.width.map_or(c.f32("half_width"), |w| w / 2.0).max(0.01);
                let mut path = resample(&shape.points, shape.closed, spacing);
                if shape.closed {
                    path.push(path[0]);
                }
                let levels = way_levels(&source, &path, elevation, half, c.usize("smooth"));
                let flat: Vec<Vec2> = path.iter().map(|&p| xz(p)).collect();
                near_path(grid, &flat, &levels, half + falloff, |k, d, v| {
                    // Compare by distance beyond the bed, so a wide way is not hidden by a narrow one.
                    if d - half < nearest[k] - halves[k] {
                        (nearest[k], level[k], halves[k]) = (d, v, half);
                    }
                });
            }
            let mut heights = source.data().to_vec();
            let mask_name = c.str("mask");
            let mut coverage = (!mask_name.is_empty()).then(|| layer_or_zero(&terrain, mask_name));
            for k in 0..heights.len() {
                let (d, half) = (nearest[k], halves[k]);
                if d == f32::MAX {
                    continue;
                }
                let weight = if d <= half { 1.0 } else { 1.0 - smoothstep(half, half + falloff, d) };
                let across = (d / half).min(1.0);
                let bed = level[k] + offset - depth * (1.0 - across * across);
                let target = match mode {
                    "cut" => heights[k].min(bed),
                    "fill" => heights[k].max(bed),
                    _ => bed,
                };
                heights[k] = lerp(heights[k], target, weight);
                if let Some(coverage) = &mut coverage {
                    coverage[k] = coverage[k].max(weight);
                }
            }
            set_layer(&mut terrain, HeightField::HEIGHT, heights)?;
            if let Some(coverage) = coverage {
                set_layer(&mut terrain, mask_name, coverage)?;
            }
            Ok(terrain.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "hf_flatten",
            "terrain",
            "Levels the ground inside each outline into a pad (a green, a tee, a building platform) and eases it into the land around.",
        )
        .input("in", ValueType::HeightField)
        .input("shapes", ValueType::Geometry)
        .output(ValueType::HeightField)
        .param(ParamDef::choice("level", &["mean", "centre", "min", "max", "shape", "value"]).doc(
            "The height of each pad: the `mean`, `min` or `max` of the ground under its outline, the ground at its `centre`, the outline's own y (`shape`), or `value`.",
        ))
        .param(ParamDef::float("value", 0.0).doc("The height for `level` = `value`, in metres."))
        .param(ParamDef::float("lift", 0.0).range(-10.0, 10.0).doc("Metres added to the level: raises a green above its surrounds."))
        .param(ParamDef::float("falloff", 4.0).range(0.0, 100.0).doc("Width of the bank outside the outline, in metres."))
        .param(ParamDef::float("inset", 0.0).range(0.0, 20.0).doc("Start easing this far inside the outline, for a rounded shoulder, in metres."))
        .param(ParamDef::float("strength", 1.0).range(0.0, 1.0).doc("How flat the pad becomes: below 1 keeps some of the original roll."))
        .param(ParamDef::string("mask", "").doc("If named, a layer that receives 1 on the pad fading to 0 across the bank (the larger of this and what it held)."))
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let outlines = c.geometry("shapes")?;
            let grid = terrain.grid();
            let source = terrain.height().clone();
            let (falloff, inset, strength) = (c.f32("falloff").max(0.0), c.f32("inset").max(0.0), c.f32("strength"));
            let (lift, value, mode) = (c.f32("lift"), c.f32("value"), c.str("level"));
            let mut heights = source.data().to_vec();
            let mask_name = c.str("mask");
            let mut coverage = (!mask_name.is_empty()).then(|| layer_or_zero(&terrain, mask_name));
            for shape in shapes(&outlines).into_iter().filter(|s| s.points.len() >= 3) {
                let target = pad_level(&source, &shape, mode, value) + lift;
                near_shape(grid, &shape.flat(), true, falloff, |k, d| {
                    let weight = if falloff + inset > 0.0 { 1.0 - smoothstep(-inset, falloff, d) } else { 1.0 };
                    heights[k] = lerp(heights[k], target, weight * strength);
                    if let Some(coverage) = &mut coverage {
                        coverage[k] = coverage[k].max(weight);
                    }
                });
            }
            set_layer(&mut terrain, HeightField::HEIGHT, heights)?;
            if let Some(coverage) = coverage {
                set_layer(&mut terrain, mask_name, coverage)?;
            }
            Ok(terrain.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "hf_mask_shapes",
            "terrain",
            "Paints a mask from shapes: 1 inside outlines and along curves, 0 elsewhere, with a soft edge. A curve's `width` attribute overrides `half_width`.",
        )
        .input("in", ValueType::HeightField)
        .input("shapes", ValueType::Geometry)
        .output(ValueType::HeightField)
        .param(ParamDef::string("layer", "mask").doc("The layer to write."))
        .param(ParamDef::float("half_width", 1.0).range(0.0, 100.0).doc("Half the width painted along open curves, in metres."))
        .param(ParamDef::float("grow", 0.0).range(-50.0, 50.0).doc("Moves the edge outwards by this many metres; negative shrinks."))
        .param(ParamDef::float("feather", 1.0).range(0.0, 100.0).doc("Width of the soft edge, centred on the outline, in metres."))
        .param(ParamDef::choice("combine", &["max", "replace", "subtract", "multiply"]).doc(
            "How the shapes meet what the layer holds: `max` adds them, `replace` starts from zero, `subtract` cuts them out, `multiply` keeps only where both are.",
        ))
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let geometry = c.geometry("shapes")?;
            let grid = terrain.grid();
            let (grow, feather, combine) = (c.f32("grow"), c.f32("feather").max(0.0), c.str("combine"));
            let mut painted = vec![0.0f32; grid.len()];
            for shape in shapes(&geometry) {
                let half = if shape.closed { 0.0 } else { shape.width.map_or(c.f32("half_width"), |w| w / 2.0) };
                let edge = half + grow;
                near_shape(grid, &shape.flat(), shape.closed, edge + feather / 2.0, |k, d| {
                    let cover = if feather > 0.0 { 1.0 - smoothstep(-feather / 2.0, feather / 2.0, d - edge) } else { 1.0 };
                    painted[k] = painted[k].max(cover);
                });
            }
            let name = c.str("layer");
            let data = match (combine, terrain.layer(name)) {
                ("replace", _) | ("max", None) => painted,
                (_, None) => vec![0.0; grid.len()],
                (_, Some(old)) => old
                    .data()
                    .iter()
                    .zip(&painted)
                    .map(|(&old, &new)| match combine {
                        "subtract" => old * (1.0 - new),
                        "multiply" => old * new,
                        _ => old.max(new),
                    })
                    .collect(),
            };
            set_layer(&mut terrain, name, data)?;
            Ok(terrain.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "hf_distance",
            "terrain",
            "Writes a layer of distance in metres to the nearest shape: to curves, and to the edges of outlines (negative inside). Code can turn it into banks, shores and clearings.",
        )
        .input("in", ValueType::HeightField)
        .input("shapes", ValueType::Geometry)
        .output(ValueType::HeightField)
        .param(ParamDef::string("layer", "distance").doc("The layer to write."))
        .param(ParamDef::float("max_distance", 50.0).range(1.0, 5000.0).doc("Distances are measured up to this many metres and held there beyond. Lower is faster."))
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let geometry = c.geometry("shapes")?;
            let grid = terrain.grid();
            let reach = c.f32("max_distance").max(0.0);
            let mut data = vec![reach; grid.len()];
            for shape in shapes(&geometry) {
                let flat = shape.flat();
                if shape.closed {
                    near_shape(grid, &flat, true, reach, |k, d| {
                        // The smallest signed distance is the distance to the union.
                        data[k] = data[k].min(d);
                    });
                } else {
                    let zeros = vec![0.0; flat.len()];
                    near_path(grid, &flat, &zeros, reach, |k, d, _| data[k] = data[k].min(d));
                }
            }
            set_layer(&mut terrain, c.str("layer"), data)?;
            Ok(terrain.into())
        }),
    );
}
