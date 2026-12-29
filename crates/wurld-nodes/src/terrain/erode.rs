//! Erosion: water that carries soil downhill, and slopes that slump.

use super::{heightfield, layer_or_zero, mask, set_layer};
use wurld_core::hash::rand01;
use wurld_core::math::{lerp, tan};
use wurld_core::{HeightField, Vec2};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

pub(super) fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "hf_erode",
            "terrain",
            "Hydraulic erosion: raindrops run downhill, cut gullies where they speed up and drop silt where they slow. Writes the masks `flow` (where water ran, 0 to 1) and `sediment` (metres of silt laid down).",
        )
        .input("in", ValueType::HeightField)
        .output(ValueType::HeightField)
        .param(ParamDef::int("droplets", 50_000).range(0.0, 2_000_000.0).doc("Number of raindrops. About one per five cells gives visible gullies."))
        .param(ParamDef::float("erosion", 0.3).range(0.0, 1.0).doc("How readily water picks soil up."))
        .param(ParamDef::float("deposition", 0.3).range(0.0, 1.0).doc("How readily it drops soil when overloaded."))
        .param(ParamDef::float("capacity", 4.0).range(0.1, 20.0).doc("How much soil fast water can carry."))
        .param(ParamDef::float("inertia", 0.05).range(0.0, 0.95).doc("How much a drop keeps its direction: low follows every dip, high runs straight."))
        .param(ParamDef::float("evaporation", 0.02).range(0.0, 0.5).doc("Fraction of a drop lost per step. Higher gives shorter gullies."))
        .param(ParamDef::float("radius", 2.0).range(1.0, 8.0).doc("Width of the cut, in cells. Wider is smoother."))
        .param(ParamDef::int("max_steps", 64).range(1.0, 512.0).doc("Longest path of one drop, in cells."))
        .param(ParamDef::string("mask", "").doc("A layer that scales erosion cell by cell: 0 protects the ground."))
        .param(ParamDef::int("seed", 0).doc("Changes where the rain falls."))
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let grid = terrain.grid();
            let (nx, nz) = (grid.nx as usize, grid.nz as usize);
            if nx < 3 || nz < 3 {
                return Err("the heightfield is too small to erode".into());
            }
            let weights = mask(&terrain, c.str("mask"))?.map(<[f32]>::to_vec);
            // Work in units where a slope of 1 in 32 falls one unit a cell. The
            // constants of this method were tuned on gentle, normalised terrain;
            // this keeps them meaning the same at any cell size.
            let unit = grid.cell * 32.0;
            let mut h: Vec<f32> = terrain.height().data().iter().map(|v| v / unit).collect();
            let mut flow = layer_or_zero(&terrain, "flow");
            flow.fill(0.0);
            let mut sediment_layer = vec![0.0f32; h.len()];
            let (erosion, deposition, capacity) = (c.f32("erosion"), c.f32("deposition"), c.f32("capacity"));
            let (inertia, evaporation) = (c.f32("inertia").clamp(0.0, 0.99), c.f32("evaporation").clamp(0.0, 1.0));
            let (max_steps, seed) = (c.usize("max_steps"), c.seed("seed"));
            let brush = Brush::new(c.f32("radius").clamp(1.0, 16.0));
            const MIN_SLOPE: f32 = 0.01;
            const GRAVITY: f32 = 4.0;

            // Height and gradient at a position in cell coordinates.
            let sample = |h: &[f32], p: Vec2| {
                let (i, j) = (p.x as usize, p.y as usize);
                let (u, v) = (p.x - i as f32, p.y - j as f32);
                let k = j * nx + i;
                let (nw, ne, sw, se) = (h[k], h[k + 1], h[k + nx], h[k + nx + 1]);
                let gradient = Vec2::new(lerp(ne - nw, se - sw, v), lerp(sw - nw, se - ne, u));
                (lerp(lerp(nw, ne, u), lerp(sw, se, u), v), gradient)
            };
            let inside = |p: Vec2| p.x >= 0.0 && p.y >= 0.0 && p.x < (nx - 1) as f32 && p.y < (nz - 1) as f32;

            for drop in 0..c.usize("droplets") as u32 {
                // Each drop starts where its own index says, so more drops keep the earlier ones.
                let mut p = Vec2::new(
                    rand01(seed, drop * 2) * (nx - 1) as f32 * 0.9999,
                    rand01(seed, drop * 2 + 1) * (nz - 1) as f32 * 0.9999,
                );
                let (mut direction, mut speed, mut water, mut carried) = (Vec2::ZERO, 1.0f32, 1.0f32, 0.0f32);
                for _ in 0..max_steps {
                    let (i, j) = (p.x as usize, p.y as usize);
                    let (u, v) = (p.x - i as f32, p.y - j as f32);
                    let k = j * nx + i;
                    let (height, gradient) = sample(&h, p);
                    direction = direction * inertia - gradient * (1.0 - inertia);
                    let Some(unit) = direction.try_normalize() else { break };
                    direction = unit;
                    let next = p + direction;
                    if !inside(next) {
                        break;
                    }
                    flow[k] += water;
                    let fall = sample(&h, next).0 - height;
                    let can_carry = (-fall).max(MIN_SLOPE) * speed * water * capacity;
                    if carried > can_carry || fall > 0.0 {
                        // Fill the hollow it climbs out of, or drop the excess.
                        let amount = if fall > 0.0 { fall.min(carried) } else { (carried - can_carry) * deposition };
                        carried -= amount;
                        for (cell, weight) in [(k, (1.0 - u) * (1.0 - v)), (k + 1, u * (1.0 - v)), (k + nx, (1.0 - u) * v), (k + nx + 1, u * v)] {
                            h[cell] += amount * weight;
                            sediment_layer[cell] += amount * weight;
                        }
                    } else {
                        // Never dig deeper than the step down, so no pits form.
                        let amount = ((can_carry - carried) * erosion).min(-fall);
                        let mut taken = 0.0;
                        for &(di, dj, weight) in &brush.cells {
                            let (ci, cj) = (i as i32 + di, j as i32 + dj);
                            if ci < 0 || cj < 0 || ci >= nx as i32 || cj >= nz as i32 {
                                continue;
                            }
                            let cell = cj as usize * nx + ci as usize;
                            let cut = amount * weight * weights.as_ref().map_or(1.0, |w| w[cell]);
                            h[cell] -= cut;
                            sediment_layer[cell] -= cut;
                            taken += cut;
                        }
                        carried += taken;
                    }
                    speed = (speed * speed - fall * GRAVITY).max(0.0).sqrt();
                    water *= 1.0 - evaporation;
                    p = next;
                }
                // Where the drop dries up or pools, it leaves what it still carries.
                if carried > 0.0 && inside(p) {
                    let (i, j) = (p.x as usize, p.y as usize);
                    let (u, v) = (p.x - i as f32, p.y - j as f32);
                    let k = j * nx + i;
                    for (cell, weight) in [(k, (1.0 - u) * (1.0 - v)), (k + 1, u * (1.0 - v)), (k + nx, (1.0 - u) * v), (k + nx + 1, u * v)] {
                        h[cell] += carried * weight;
                        sediment_layer[cell] += carried * weight;
                    }
                }
            }
            for v in &mut h {
                *v *= unit;
            }
            // Flow spans orders of magnitude: compress it, then scale the busiest percentile to 1.
            let mut sorted: Vec<f32> = flow.iter().copied().filter(|&f| f > 0.0).collect();
            sorted.sort_by(f32::total_cmp);
            let top = sorted.get(sorted.len().saturating_sub(1) * 99 / 100).copied().unwrap_or(1.0).max(1e-6);
            for f in &mut flow {
                *f = (*f / top).min(1.0).sqrt();
            }
            for s in &mut sediment_layer {
                *s = (*s * unit).max(0.0);
            }
            set_layer(&mut terrain, HeightField::HEIGHT, h)?;
            set_layer(&mut terrain, "flow", flow)?;
            set_layer(&mut terrain, "sediment", sediment_layer)?;
            Ok(terrain.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "hf_thermal",
            "terrain",
            "Thermal erosion: slopes steeper than the talus angle slump until they rest. Softens cliffs into scree. Writes the mask `debris` (metres of material that came to rest).",
        )
        .input("in", ValueType::HeightField)
        .output(ValueType::HeightField)
        .param(ParamDef::float("talus", 35.0).range(1.0, 80.0).doc("The steepest slope that holds, in degrees."))
        .param(ParamDef::int("iterations", 30).range(0.0, 500.0).doc("Passes. Each moves material one cell."))
        .param(ParamDef::float("rate", 0.5).range(0.01, 1.0).doc("Fraction of the excess moved per pass."))
        .param(ParamDef::string("mask", "").doc("A layer that scales the effect cell by cell: 0 holds the ground."))
        .cook(|c| {
            let mut terrain = (*heightfield(c, "in")?).clone();
            let grid = terrain.grid();
            let (nx, nz) = (grid.nx as usize, grid.nz as usize);
            let weights = mask(&terrain, c.str("mask"))?.map(<[f32]>::to_vec);
            let rest = tan(c.f32("talus").clamp(0.1, 89.0).to_radians()) * grid.cell;
            let rate = c.f32("rate").clamp(0.0, 1.0);
            let mut h = terrain.height().data().to_vec();
            let mut debris = vec![0.0f32; h.len()];
            let mut delta = vec![0.0f32; h.len()];
            for _ in 0..c.usize("iterations") {
                delta.fill(0.0);
                // Every transfer is computed from the same heights, then applied at once.
                for j in 0..nz {
                    for i in 0..nx {
                        let k = j * nx + i;
                        let hold = weights.as_ref().map_or(1.0, |w| w[k]);
                        for (other, edge) in [(k + 1, i + 1 < nx), (k + nx, j + 1 < nz)] {
                            if !edge {
                                continue;
                            }
                            let difference = h[k] - h[other];
                            let excess = difference.abs() - rest;
                            if excess > 0.0 {
                                // A quarter each way keeps four neighbours stable.
                                let moved = excess * rate * 0.25 * hold * difference.signum();
                                delta[k] -= moved;
                                delta[other] += moved;
                            }
                        }
                    }
                }
                for k in 0..h.len() {
                    h[k] += delta[k];
                    debris[k] += delta[k];
                }
            }
            for d in &mut debris {
                *d = d.max(0.0);
            }
            set_layer(&mut terrain, HeightField::HEIGHT, h)?;
            set_layer(&mut terrain, "debris", debris)?;
            Ok(terrain.into())
        }),
    );
}

/// The cells a drop digs from, with weights that sum to 1.
struct Brush {
    cells: Vec<(i32, i32, f32)>,
}

impl Brush {
    fn new(radius: f32) -> Self {
        let reach = radius.ceil() as i32;
        let mut cells = Vec::new();
        for dj in -reach..=reach {
            for di in -reach..=reach {
                let weight = 1.0 - ((di * di + dj * dj) as f32).sqrt() / radius;
                if weight > 0.0 {
                    cells.push((di, dj, weight));
                }
            }
        }
        let total: f32 = cells.iter().map(|c| c.2).sum();
        for cell in &mut cells {
            cell.2 /= total;
        }
        Self { cells }
    }
}
