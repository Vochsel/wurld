//! Placing points on terrain and in regions: blue-noise scattering, thinning,
//! relaxing and keeping clear of paths and outlines.

use crate::curve::shapes::{Shape, nearest_on_path, shapes};
use std::collections::BTreeMap;
use std::sync::Arc;
use wurld_core::field::point_in_polygon;
use wurld_core::hash::{hash_coords, unit_f32};
use wurld_core::{AttribClass, Geometry, HeightField, Vec2, Vec3, names};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

/// A point cloud of the chosen points of `geo`, with their attributes.
pub(crate) fn keep_points(geo: &Geometry, keep: &[u32]) -> Geometry {
    let mut out = Geometry::new();
    *out.attribs_mut(AttribClass::Point) = geo.points().gather(keep);
    *out.attribs_mut(AttribClass::Detail) = geo.attribs(AttribClass::Detail).clone();
    out.materials = geo.materials.clone();
    out
}

/// A shape with its ground-plane outline and box, for quick rejection.
struct Zone {
    flat: Vec<Vec2>,
    closed: bool,
    half: f32,
    lo: Vec2,
    hi: Vec2,
}

impl Zone {
    fn new(shape: &Shape, half_width: f32) -> Self {
        let flat = shape.flat();
        let (lo, hi) = flat
            .iter()
            .fold((flat[0], flat[0]), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        Self {
            closed: shape.closed,
            half: if shape.closed {
                0.0
            } else {
                shape.width.map_or(half_width, |w| w / 2.0)
            },
            flat,
            lo,
            hi,
        }
    }

    /// True if `p` is inside the outline or within the path's half width, grown by `margin`.
    fn covers(&self, p: Vec2, margin: f32) -> bool {
        let reach = (self.half + margin).max(0.0);
        if p.cmplt(self.lo - reach).any() || p.cmpgt(self.hi + reach).any() {
            return false;
        }
        if self.closed {
            let inside = point_in_polygon(&self.flat, p);
            match margin {
                m if m > 0.0 => inside || nearest_on_path(&self.flat, true, p).0 < m,
                m if m < 0.0 => inside && nearest_on_path(&self.flat, true, p).0 >= -m,
                _ => inside,
            }
        } else {
            nearest_on_path(&self.flat, false, p).0 < reach
        }
    }
}

fn id_of(geo: &Geometry) -> Vec<i32> {
    geo.points()
        .get::<i32>(names::ID)
        .map_or_else(|| (0..geo.num_points() as i32).collect(), <[i32]>::to_vec)
}

pub(super) fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "scatter_poisson",
            "scatter",
            "Blue-noise points: evenly spread, never closer than `spacing`. On a `terrain` they stand on the ground and a mask layer thins them; a `region` of outlines keeps them inside. Points get `id`, and `N` on terrain.",
        )
        .optional_input("terrain", ValueType::HeightField)
        .optional_input("region", ValueType::Geometry)
        .param(ParamDef::float("spacing", 5.0).range(0.05, 500.0).doc("The least distance between two points, in metres."))
        .param(ParamDef::string("density", "").doc("A terrain layer read as the chance (0 to 1) of keeping each point: a forest mask, a `canopy` layer. Empty keeps all."))
        .param(ParamDef::float("density_scale", 1.0).range(0.0, 100.0).doc("Multiplies the density layer before it is read as a chance."))
        .param(ParamDef::vec3("size", [100.0, 0.0, 100.0]).doc("Extent along x and z when neither input is wired, in metres."))
        .param(ParamDef::vec3("centre", [0.0; 3]).doc("Middle of that extent."))
        .param(ParamDef::string("layers", "").doc("Terrain layers to sample into point attributes of the same name: `*` for all but `height`, or names separated by spaces."))
        .param(ParamDef::int("seed", 0).doc("Changes the positions."))
        .cook(|c| {
            let terrain = c.opt::<Arc<HeightField>>("terrain")?;
            let region = c.opt::<Arc<Geometry>>("region")?;
            let spacing = c.f32("spacing");
            if spacing <= 0.0 {
                return Err("`spacing` must be above 0".into());
            }
            let zones: Vec<Zone> = region
                .iter()
                .flat_map(|r| shapes(r))
                .filter(|s| s.closed && s.points.len() >= 3)
                .map(|s| Zone::new(&s, 0.0))
                .collect();
            if region.is_some() && zones.is_empty() {
                return Err("input `region` has no outline (polygon) to scatter in".into());
            }
            // The area to cover: the outlines' box, else the terrain, else `size`.
            let (mut lo, mut hi) = match (&terrain, zones.is_empty()) {
                (_, false) => zones.iter().fold((zones[0].lo, zones[0].hi), |(lo, hi), z| (lo.min(z.lo), hi.max(z.hi))),
                (Some(t), true) => (t.grid().min, t.grid().min + t.grid().size()),
                (None, true) => {
                    let (centre, half) = (c.vec3("centre"), c.vec3("size") / 2.0);
                    (Vec2::new(centre.x - half.x, centre.z - half.z), Vec2::new(centre.x + half.x, centre.z + half.z))
                }
            };
            if let Some(t) = &terrain {
                (lo, hi) = (lo.max(t.grid().min), hi.min(t.grid().min + t.grid().size()));
            }
            let density = match (&terrain, c.str("density")) {
                (_, "") => None,
                (Some(t), name) => Some(crate::terrain::layer(t, name)?.clone()),
                (None, _) => return Err("`density` names a layer, but no `terrain` is wired".into()),
            };
            let (density_scale, seed) = (c.f32("density_scale"), c.seed("seed"));

            // A world-anchored grid of cells that can hold one point each: growing
            // the area does not move the points already there.
            let cell = spacing / std::f32::consts::SQRT_2;
            let (i0, j0) = ((lo.x / cell).floor() as i64, (lo.y / cell).floor() as i64);
            let (i1, j1) = ((hi.x / cell).ceil() as i64, (hi.y / cell).ceil() as i64);
            let (w, h) = ((i1 - i0).max(0) as usize, (j1 - j0).max(0) as usize);
            if w.saturating_mul(h) > 40_000_000 {
                return Err(format!("{w} by {h} cells of points is too many; raise `spacing`").into());
            }
            let mut taken: Vec<Option<Vec2>> = vec![None; w * h];
            let (mut positions, mut ids) = (Vec::new(), Vec::new());
            for j in 0..h {
                for i in 0..w {
                    let (ci, cj) = ((i0 + i as i64) as i32, (j0 + j as i64) as i32);
                    let random = |k: i32| unit_f32(hash_coords(seed, ci, cj, k));
                    'tries: for attempt in 0..5 {
                        let p = Vec2::new(ci as f32 + random(attempt * 2 + 1), cj as f32 + random(attempt * 2 + 2)) * cell;
                        if p.cmplt(lo).any() || p.cmpge(hi).any() {
                            continue;
                        }
                        if !zones.is_empty() && !zones.iter().any(|z| z.covers(p, 0.0)) {
                            continue;
                        }
                        if let Some(density) = &density {
                            // One draw per cell, so a rising mask adds points without moving others.
                            if random(0) >= density.linear(p.x, p.y) * density_scale {
                                break;
                            }
                        }
                        for nj in j.saturating_sub(2)..(j + 3).min(h) {
                            for ni in i.saturating_sub(2)..(i + 3).min(w) {
                                if taken[nj * w + ni].is_some_and(|q| q.distance_squared(p) < spacing * spacing) {
                                    continue 'tries;
                                }
                            }
                        }
                        taken[j * w + i] = Some(p);
                        positions.push(p);
                        ids.push((hash_coords(0, ci, cj, 0) & 0x7fff_ffff) as i32);
                        break;
                    }
                }
            }
            let ground = terrain.as_ref().map(|t| t.height());
            let mut geo = Geometry::from_points(
                positions
                    .iter()
                    .map(|p| Vec3::new(p.x, ground.map_or(0.0, |g| g.cubic(p.x, p.y)), p.y))
                    .collect(),
            );
            geo.points_mut().set(names::ID, ids)?;
            if let Some(t) = &terrain {
                let normals = positions.iter().map(|p| t.height().normal(p.x, p.y)).collect::<Vec<_>>();
                geo.points_mut().set(names::N, normals)?;
                for (name, field) in crate::terrain::named_layers(t, c.str("layers"))? {
                    let values = positions.iter().map(|p| field.linear(p.x, p.y)).collect::<Vec<f32>>();
                    geo.points_mut().set(name, values)?;
                }
            }
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "scatter_thin",
            "scatter",
            "Keeps a random share of the points, optionally weighted by an attribute. The choice is keyed on `id`, so a point's fate does not depend on the others.",
        )
        .input("points", ValueType::Geometry)
        .param(ParamDef::float("keep", 0.5).range(0.0, 1.0).doc("Chance of keeping each point."))
        .param(ParamDef::string("attribute", "").doc("A number attribute that multiplies the chance point by point: a mask sampled with `hf_project`. Empty uses `keep` alone."))
        .param(ParamDef::int("seed", 0).doc("Changes which points stay."))
        .cook(|c| {
            let points = c.geometry("points")?;
            let (keep, seed) = (c.f32("keep"), c.seed("seed"));
            let weights = match c.str("attribute") {
                "" => None,
                name => Some(
                    points
                        .points()
                        .get::<f32>(name)
                        .ok_or_else(|| format!("the points have no number attribute `{name}`"))?,
                ),
            };
            let ids = id_of(&points);
            let kept: Vec<u32> = (0..points.num_points())
                .filter(|&i| unit_f32(hash_coords(seed, ids[i], 7, 0)) < keep * weights.map_or(1.0, |w| w[i]))
                .map(|i| i as u32)
                .collect();
            Ok(keep_points(&points, &kept).into())
        }),
    );
    registry.add(
        NodeDef::new(
            "scatter_exclude",
            "scatter",
            "Removes the points inside outlines or along curves: trees off the fairway, rocks out of the stream. A curve's `width` attribute overrides `half_width`. Returns points only.",
        )
        .input("points", ValueType::Geometry)
        .input("shapes", ValueType::Geometry)
        .param(ParamDef::float("half_width", 1.0).range(0.0, 100.0).doc("Half the width kept clear along open curves, in metres."))
        .param(ParamDef::float("margin", 0.0).range(-50.0, 50.0).doc("Extra clearance around every shape, in metres. Negative lets points in at the edges."))
        .param(ParamDef::string("margin_attribute", "").doc("A number attribute added to the margin point by point: a crown radius keeps whole trees clear, not just their trunks."))
        .param(ParamDef::bool("invert", false).doc("Keep only the points the shapes cover, instead of removing them."))
        .cook(|c| {
            let points = c.geometry("points")?;
            let geometry = c.geometry("shapes")?;
            let (margin, invert) = (c.f32("margin"), c.bool("invert"));
            let extra = match c.str("margin_attribute") {
                "" => None,
                name => Some(
                    points
                        .points()
                        .get::<f32>(name)
                        .ok_or_else(|| format!("the points have no number attribute `{name}`"))?,
                ),
            };
            let zones: Vec<Zone> = shapes(&geometry).iter().map(|s| Zone::new(s, c.f32("half_width"))).collect();
            let kept: Vec<u32> = points
                .positions()
                .iter()
                .enumerate()
                .filter(|(i, p)| {
                    let m = margin + extra.map_or(0.0, |e| e[*i]);
                    zones.iter().any(|z| z.covers(Vec2::new(p.x, p.z), m)) == invert
                })
                .map(|(i, _)| i as u32)
                .collect();
            Ok(keep_points(&points, &kept).into())
        }),
    );
    registry.add(
        NodeDef::new(
            "scatter_relax",
            "scatter",
            "Pushes points apart on the ground plane until none is closer than `radius` to another, evening out clumps. With a `terrain`, points are put back on the ground.",
        )
        .input("points", ValueType::Geometry)
        .optional_input("terrain", ValueType::HeightField)
        .param(ParamDef::float("radius", 2.0).range(0.01, 500.0).doc("The distance to open up between points, in metres. A point's `pscale` multiplies it."))
        .param(ParamDef::int("iterations", 10).range(0.0, 100.0).doc("Passes. Each moves a point at most half the overlap."))
        .cook(|c| {
            let mut geo = (*c.geometry("points")?).clone();
            let terrain = c.opt::<Arc<HeightField>>("terrain")?;
            let radius = c.f32("radius");
            if radius <= 0.0 {
                return Err("`radius` must be above 0".into());
            }
            let scales = geo.points().get::<f32>(names::PSCALE).map(<[f32]>::to_vec);
            let reach_of = |i: usize| radius * scales.as_ref().map_or(1.0, |s| s[i].max(0.0));
            let largest = (0..geo.num_points()).map(reach_of).fold(radius, f32::max);
            let mut flat: Vec<Vec2> = geo.positions().iter().map(|p| Vec2::new(p.x, p.z)).collect();
            for _ in 0..c.usize("iterations") {
                // Bucket the points, then move each by the overlaps computed from one snapshot.
                let mut buckets: BTreeMap<(i32, i32), Vec<u32>> = BTreeMap::new();
                let key = |p: Vec2| ((p.x / largest).floor() as i32, (p.y / largest).floor() as i32);
                for (i, p) in flat.iter().enumerate() {
                    buckets.entry(key(*p)).or_default().push(i as u32);
                }
                let moved: Vec<Vec2> = (0..flat.len())
                    .map(|i| {
                        let (p, (bi, bj)) = (flat[i], key(flat[i]));
                        let mut push = Vec2::ZERO;
                        for nj in bj - 1..=bj + 1 {
                            for ni in bi - 1..=bi + 1 {
                                for &other in buckets.get(&(ni, nj)).map_or(&[][..], Vec::as_slice) {
                                    let o = other as usize;
                                    if o == i {
                                        continue;
                                    }
                                    let want = (reach_of(i) + reach_of(o)) / 2.0;
                                    let away = p - flat[o];
                                    let d = away.length();
                                    if d < want {
                                        // Coincident points part along a direction of their own.
                                        let direction = if d > 1e-6 {
                                            away / d
                                        } else {
                                            let a = unit_f32(hash_coords(0, i as i32, 0, 0)) * std::f32::consts::TAU;
                                            Vec2::new(wurld_core::math::cos(a), wurld_core::math::sin(a)) * if i < o { 1.0 } else { -1.0 }
                                        };
                                        push += direction * (want - d) * 0.5;
                                    }
                                }
                            }
                        }
                        p + push
                    })
                    .collect();
                flat = moved;
            }
            let ground = terrain.as_ref().map(|t| t.height());
            for (p, q) in geo.positions_mut().iter_mut().zip(&flat) {
                *p = Vec3::new(q.x, ground.map_or(p.y, |g| g.cubic(q.x, q.y)), q.y);
            }
            Ok(geo.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use crate::testing::{cook_error, cook_geometry};
    use wurld_core::Vec3;

    fn least_distance(points: &[Vec3]) -> f32 {
        let mut least = f32::MAX;
        for (i, a) in points.iter().enumerate() {
            for b in &points[i + 1..] {
                least = least.min((a.x - b.x).hypot_xz(a.z - b.z));
            }
        }
        least
    }

    trait HypotXz {
        fn hypot_xz(self, other: f32) -> f32;
    }
    impl HypotXz for f32 {
        fn hypot_xz(self, other: f32) -> f32 {
            (self * self + other * other).sqrt()
        }
    }

    #[test]
    fn poisson_points_keep_their_distance() {
        let nodes = |params: &str| format!(r#"{{ "out": {{ "type": "scatter_poisson", "params": {{ {params} }} }} }}"#);
        let geo = cook_geometry(&nodes(r#""spacing": 4, "size": [100, 0, 60], "seed": 5"#));
        let p = geo.positions();
        assert!(least_distance(p) >= 4.0, "closest pair {}", least_distance(p));
        // Dense enough to be useful: a perfect packing would give 433.
        assert!((230..433).contains(&p.len()), "{} points", p.len());
        assert!(p.iter().all(|q| q.x.abs() <= 50.0 && q.z.abs() <= 30.0 && q.y == 0.0));
        let ids = geo.points().get::<i32>("id").unwrap();
        let mut unique = ids.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "ids are distinct");
        assert_eq!(
            *geo,
            *cook_geometry(&nodes(r#""spacing": 4, "size": [100, 0, 60], "seed": 5"#))
        );
        assert_ne!(
            geo.positions(),
            cook_geometry(&nodes(r#""spacing": 4, "size": [100, 0, 60], "seed": 6"#)).positions()
        );
    }

    #[test]
    fn poisson_follows_terrain_mask_and_region() {
        let geo = cook_geometry(
            r#"{ "flat": { "type": "hf_create", "params": { "size": [200, 0, 200], "cell": 2, "height": 7 } },
                 "east": { "type": "hf_wrangle", "inputs": { "in": "flat" }, "params": { "code": "@wood = @P.x > 0 ? 1 : 0; @height += @P.x * 0.1;" } },
                 "out": { "type": "scatter_poisson", "inputs": { "terrain": "east" }, "params": { "spacing": 6, "density": "wood", "layers": "wood" } } }"#,
        );
        let p = geo.positions();
        assert!(p.len() > 150, "{}", p.len());
        assert!(p.iter().all(|q| q.x > -2.0), "the mask keeps the west empty");
        assert!(
            p.iter()
                .filter(|q| q.x < 94.0)
                .all(|q| (q.y - (7.0 + q.x * 0.1)).abs() < 0.05),
            "points stand on the ground"
        );
        let n = geo.points().get::<Vec3>("N").unwrap();
        assert!(n.iter().all(|n| n.y > 0.9 && n.x < 0.0));
        assert_eq!(geo.points().get::<f32>("wood").unwrap().len(), p.len());

        let inside = cook_geometry(
            r#"{ "ring": { "type": "curve", "params": { "points": "0 0, 30 0, 30 10, 10 10, 10 30, 0 30", "closed": true } },
                 "out": { "type": "scatter_poisson", "inputs": { "region": "ring" }, "params": { "spacing": 1.5 } } }"#,
        );
        assert!(inside.num_points() > 100);
        assert!(
            inside
                .positions()
                .iter()
                .all(|q| q.x >= 0.0 && q.z >= 0.0 && (q.x <= 10.0 || q.z <= 10.0))
        );
        assert!(
            cook_error(r#"{ "out": { "type": "scatter_poisson", "params": { "density": "wood" } } }"#)
                .contains("no `terrain`")
        );
    }

    const CLOUD: &str =
        r#""cloud": { "type": "scatter_poisson", "params": { "spacing": 2, "size": [60, 0, 60], "seed": 2 } }"#;

    #[test]
    fn thinning_is_stable_by_id() {
        let nodes = |keep: f32| {
            format!(
                r#"{{ {CLOUD}, "out": {{ "type": "scatter_thin", "inputs": {{ "points": "cloud" }}, "params": {{ "keep": {keep} }} }} }}"#
            )
        };
        let all = cook_geometry(&nodes(1.0));
        let (half, quarter) = (cook_geometry(&nodes(0.5)), cook_geometry(&nodes(0.25)));
        let share = half.num_points() as f32 / all.num_points() as f32;
        assert!((0.4..0.6).contains(&share), "kept {share}");
        // Lowering the share only removes points: the quarter is a subset of the half.
        let ids = |g: &wurld_core::Geometry| g.points().get::<i32>("id").unwrap().to_vec();
        let half_ids = ids(&half);
        assert!(ids(&quarter).iter().all(|id| half_ids.contains(id)));
        let weighted = cook_geometry(&format!(
            r#"{{ {CLOUD}, "w": {{ "type": "wrangle", "inputs": {{ "in": "cloud" }}, "params": {{ "code": "@w = @P.x > 0 ? 1 : 0;" }} }},
                 "out": {{ "type": "scatter_thin", "inputs": {{ "points": "w" }}, "params": {{ "keep": 1, "attribute": "w" }} }} }}"#
        ));
        assert!(weighted.num_points() > 50 && weighted.positions().iter().all(|p| p.x > 0.0));
    }

    #[test]
    fn exclusion_clears_paths_and_outlines() {
        let nodes = |params: &str| {
            format!(
                r#"{{ {CLOUD},
                "road": {{ "type": "curve", "params": {{ "points": "-30 0, 30 0", "width": 8 }} }},
                "pond": {{ "type": "curve", "params": {{ "points": "10 10, 20 10, 20 20, 10 20", "closed": true }} }},
                "both": {{ "type": "merge", "inputs": {{ "in": ["road", "pond"] }} }},
                "out": {{ "type": "scatter_exclude", "inputs": {{ "points": "cloud", "shapes": "both" }}, "params": {{ {params} }} }} }}"#
            )
        };
        let covered = |p: &Vec3, margin: f32| {
            p.z.abs() < 4.0 + margin
                || (p.x > 10.0 - margin && p.x < 20.0 + margin && p.z > 10.0 - margin && p.z < 20.0 + margin)
        };
        let clear = cook_geometry(&nodes(""));
        assert!(clear.num_points() > 300);
        assert!(clear.positions().iter().all(|p| !covered(p, 0.0)));
        assert!(clear.points().has("id"));
        let wide = cook_geometry(&nodes(r#""margin": 3"#));
        assert!(wide.num_points() < clear.num_points());
        assert!(wide.positions().iter().all(|p| !covered(p, 2.9)));
        let only = cook_geometry(&nodes(r#""invert": true"#));
        assert!(only.num_points() > 50 && only.positions().iter().all(|p| covered(p, 0.01)));
    }

    #[test]
    fn relax_opens_up_clumps() {
        let nodes = |iterations: u32| {
            format!(
                r#"{{ "g": {{ "type": "grid", "params": {{ "size": [10, 0, 10], "columns": 2, "rows": 2 }} }},
                     "clump": {{ "type": "scatter", "inputs": {{ "surface": "g" }}, "params": {{ "count": 60 }} }},
                     "out": {{ "type": "scatter_relax", "inputs": {{ "points": "clump" }}, "params": {{ "radius": 1.2, "iterations": {iterations} }} }} }}"#
            )
        };
        let (before, after) = (cook_geometry(&nodes(0)), cook_geometry(&nodes(40)));
        assert_eq!(before.num_points(), after.num_points());
        assert!(least_distance(before.positions()) < 0.3);
        assert!(
            least_distance(after.positions()) > 0.9,
            "{}",
            least_distance(after.positions())
        );
        assert_eq!(
            after.points().get::<i32>("id").unwrap(),
            before.points().get::<i32>("id").unwrap()
        );
    }
}
