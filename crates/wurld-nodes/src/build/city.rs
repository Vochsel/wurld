//! Streets from map data: the footprints, roads and trees of a `geo.json`
//! in the style of OpenStreetMap and Overture extracts, the ground they
//! stand on, kerbed streets with footpaths and lane markings painted by the
//! rules of a country, points along the kerb for poles, lamps, trees and
//! parked cars, and sagging wires between poles.
//!
//! A map file is in metres about a pin, x east and y north, so a map
//! position (x, y) is the world position (x, -y).

use super::joinery::{Kit, v3};
use crate::util::kit::prim_centres;
use serde_json::Value;
use std::sync::Arc;
use wurld_core::field::Grid;
use wurld_core::field::point_in_polygon;
use wurld_core::math::atan2;
use wurld_core::{AttribClass, Field, Geometry, HeightField, PrimKind, Quat, TilePlane, Vec2, Vec3, Vec4, hash};
use wurld_graph::{Cook, CookError, NodeDef, ParamDef, Registry, ValueType};

/// Countries that drive on the left.
const LEFT: [&str; 6] = ["au", "nz", "uk", "ie", "jp", "in"];
pub const COUNTRIES: [&str; 9] = ["au", "nz", "uk", "ie", "jp", "in", "us", "ca", "eu"];

fn floats(v: &Value) -> Vec<f32> {
    v.as_array()
        .map(|a| a.iter().filter_map(|n| n.as_f64().map(|n| n as f32)).collect())
        .unwrap_or_default()
}

fn ring(flat: &[f32]) -> Vec<Vec2> {
    flat.as_chunks::<2>().0.iter().map(|c| Vec2::new(c[0], c[1])).collect()
}

fn map(c: &Cook<'_>) -> Result<Value, CookError> {
    let path = c.str("path");
    let bytes = c.data(path)?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{path} is not a map file: {e}").into())
}

/// The world position of a drawing position on the ground.
fn ground(p: Vec2) -> Vec3 {
    v3(p, 0.0)
}

/// Cuts a polyline to the parts within `radius` of `centre`.
fn clip(line: &[Vec2], centre: Vec2, radius: f32) -> Vec<Vec<Vec2>> {
    let mut out: Vec<Vec<Vec2>> = Vec::new();
    let mut current: Vec<Vec2> = Vec::new();
    let inside = |p: Vec2| p.distance(centre) <= radius;
    // Where the segment a..b crosses the circle, nearest to `a` first.
    let crossings = |a: Vec2, b: Vec2| -> Vec<Vec2> {
        let (d, f) = (b - a, a - centre);
        let (qa, qb, qc) = (d.length_squared(), 2.0 * f.dot(d), f.length_squared() - radius * radius);
        let disc = qb * qb - 4.0 * qa * qc;
        if qa < 1e-9 || disc <= 0.0 {
            return Vec::new();
        }
        let root = disc.sqrt();
        [(-qb - root) / (2.0 * qa), (-qb + root) / (2.0 * qa)]
            .into_iter()
            .filter(|t| *t > 0.0 && *t < 1.0)
            .map(|t| a + d * t)
            .collect()
    };
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        if inside(a) && current.is_empty() {
            current.push(a);
        }
        for x in crossings(a, b) {
            current.push(x);
            if current.len() >= 2 && !inside((a + b) * 0.5 + (x - (a + b) * 0.5) * 1.001) {
                out.push(std::mem::take(&mut current));
            }
        }
        if inside(b) {
            current.push(b);
        } else if current.len() >= 2 {
            out.push(std::mem::take(&mut current));
        } else {
            current.clear();
        }
    }
    if current.len() >= 2 {
        out.push(current);
    }
    out
}

/// A road's centreline, resampled: positions with the unit direction at each.
struct Road {
    line: Vec<Vec2>,
    half: f32,
    oneway: bool,
}

/// The roads wired to a node: polylines with a prim or point `width` (half-width in metres).
fn roads_of(geo: &Geometry, default_half: f32) -> Vec<Road> {
    let widths = geo.prims().get::<f32>("width");
    let point_widths = geo.points().get::<f32>("width");
    let oneway = geo.prims().get::<i32>("oneway");
    let positions = geo.positions();
    (0..geo.num_prims())
        .filter(|&p| geo.prim_kind(p) == PrimKind::Polyline)
        .filter_map(|p| {
            let points = geo.prim_points(p);
            let line: Vec<Vec2> = points
                .iter()
                .map(|&i| Vec2::new(positions[i as usize].x, -positions[i as usize].z))
                .collect();
            (line.len() >= 2).then(|| Road {
                half: widths
                    .map(|w| w[p])
                    .or_else(|| point_widths.map(|w| w[points[0] as usize]))
                    .unwrap_or(default_half),
                oneway: oneway.is_some_and(|o| o[p] != 0),
                line,
            })
        })
        .collect()
}

/// Stations every `step` metres along a line: position, direction, distance from the start.
fn stations(line: &[Vec2], step: f32) -> Vec<(Vec2, Vec2, f32)> {
    let mut out = Vec::new();
    let mut travelled = 0.0;
    for (i, w) in line.windows(2).enumerate() {
        let len = w[0].distance(w[1]);
        if len < 1e-4 {
            continue;
        }
        let dir = (w[1] - w[0]) / len;
        let n = (len / step).ceil().max(1.0) as usize;
        for k in 0..n {
            let t = k as f32 / n as f32;
            out.push((w[0].lerp(w[1], t), dir, travelled + len * t));
        }
        travelled += len;
        if i + 2 == line.len() {
            out.push((w[1], dir, travelled));
        }
    }
    // Soften the direction at bends so offsets do not kink.
    let dirs: Vec<Vec2> = out.iter().map(|s| s.1).collect();
    for i in 1..out.len().saturating_sub(1) {
        out[i].1 = (dirs[i - 1] + dirs[i] + dirs[i + 1]).normalize_or(dirs[i]);
    }
    out
}

fn distance_to_line(p: Vec2, line: &[Vec2]) -> f32 {
    line.windows(2)
        .map(|w| {
            let d = w[1] - w[0];
            let t = ((p - w[0]).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
            p.distance(w[0] + d * t)
        })
        .fold(f32::MAX, f32::min)
}

/// How far `p` is inside the carriageway of any road but `skip`: negative outside all of them.
fn in_other_road(p: Vec2, roads: &[Road], skip: usize, margin: f32) -> bool {
    roads
        .iter()
        .enumerate()
        .any(|(i, r)| i != skip && distance_to_line(p, &r.line) < r.half + margin)
}

struct Heights<'a>(Option<&'a Field>);

impl Heights<'_> {
    fn at(&self, p: Vec2) -> f32 {
        self.0.map_or(0.0, |f| f.linear(p.x, -p.y))
    }
}

fn right(dir: Vec2) -> Vec2 {
    Vec2::new(dir.y, -dir.x)
}

#[allow(clippy::too_many_lines)]
pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "map_features",
            "build",
            "Reads one kind of thing from a street map file (`geo.json`): building footprints with `height`, road centrelines with `width`, footways, trees with `height`, or parks.",
        )
        .optional_input("exclude", ValueType::Geometry)
        .param(ParamDef::string("path", "").doc("The map file in the library, such as `places/warrenview/survey/geo.json`."))
        .param(ParamDef::choice("what", &["buildings", "roads", "paths", "trees", "green"]).doc("`buildings` are closed outlines with the prim attributes `height` and `id`; `roads` are polylines with `width` (half the carriageway) and `oneway`; `paths` are the ways too narrow to drive; `trees` are points with `height`; `green` are park outlines."))
        .param(ParamDef::vec3("centre", [0.0, 0.0, 0.0]).doc("Centre of the area to keep, in world metres. y is ignored."))
        .param(ParamDef::float("radius", 150.0).range(10.0, 5000.0).doc("Keep what lies within this distance of the centre. Roads are cut at it."))
        .param(ParamDef::float("min_width", 3.0).range(0.0, 20.0).doc("Ways at least this wide are `roads`; narrower ones are `paths`."))
        .param(ParamDef::float("width_scale", 1.0).range(0.2, 3.0).doc("Scales the mapped road widths, which are estimates by rule."))
        .cook(|c| {
            let map = map(c)?;
            let centre = Vec2::new(c.vec3("centre").x, -c.vec3("centre").z);
            let radius = c.f32("radius");
            // Outlines wired to `exclude` clear what stands in them.
            let exclude: Vec<Vec<Vec2>> = match c.opt::<Arc<Geometry>>("exclude")? {
                None => Vec::new(),
                Some(g) => (0..g.num_prims())
                    .map(|p| g.prim_points(p).iter().map(|&i| Vec2::new(g.positions()[i as usize].x, -g.positions()[i as usize].z)).collect())
                    .collect(),
            };
            let excluded = |p: Vec2| exclude.iter().any(|e| point_in_polygon(e, p));
            let mut geo = Geometry::new();
            match c.str("what") {
                "buildings" => {
                    let (mut heights, mut ids) = (Vec::new(), Vec::new());
                    for (index, b) in map.get("buildings").and_then(Value::as_array).into_iter().flatten().enumerate() {
                        let flat = floats(b);
                        if flat.len() < 9 {
                            continue;
                        }
                        let mut outline = ring(&flat[3..]);
                        let middle = outline.iter().copied().sum::<Vec2>() / outline.len() as f32;
                        if middle.distance(centre) > radius || excluded(middle) || outline.iter().any(|p| excluded(*p)) {
                            continue;
                        }
                        // Anticlockwise seen from above.
                        let area: f32 = (0..outline.len()).map(|i| outline[i].perp_dot(outline[(i + 1) % outline.len()])).sum();
                        if area < 0.0 {
                            outline.reverse();
                        }
                        let first = geo.add_points(outline.iter().map(|p| ground(*p)));
                        geo.add_prim(PrimKind::Polygon, &(first..first + outline.len() as u32).collect::<Vec<_>>());
                        heights.push(flat[0]);
                        ids.push(index as i32);
                    }
                    geo.prims_mut().set("height", heights)?;
                    geo.prims_mut().set("id", ids)?;
                }
                what @ ("roads" | "paths") => {
                    let oneways = map.get("oneway").map(floats).unwrap_or_default();
                    let (mut widths, mut one) = (Vec::new(), Vec::new());
                    for (index, r) in map.get("road").and_then(Value::as_array).into_iter().flatten().enumerate() {
                        let flat = floats(r);
                        if flat.len() < 5 || (flat[0] >= c.f32("min_width")) != (what == "roads") {
                            continue;
                        }
                        for part in clip(&ring(&flat[1..]), centre, radius) {
                            let first = geo.add_points(part.iter().map(|p| ground(*p)));
                            geo.add_polyline(&(first..first + part.len() as u32).collect::<Vec<_>>());
                            widths.push(flat[0] * 0.5 * c.f32("width_scale"));
                            one.push(oneways.get(index).copied().unwrap_or(0.0) as i32);
                        }
                    }
                    geo.prims_mut().set("width", widths)?;
                    geo.prims_mut().set("oneway", one)?;
                }
                "trees" => {
                    let trees: Vec<Vec<f32>> = map
                        .get("trees")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .map(floats)
                        .filter(|t| t.len() >= 4 && Vec2::new(t[0], t[1]).distance(centre) <= radius && !excluded(Vec2::new(t[0], t[1])))
                        .collect();
                    geo.add_points(trees.iter().map(|t| ground(Vec2::new(t[0], t[1]))));
                    geo.points_mut().set("height", trees.iter().map(|t| t[3]).collect::<Vec<f32>>())?;
                    geo.points_mut().set("id", (0..trees.len() as i32).collect::<Vec<i32>>())?;
                }
                _ => {
                    for area in map.get("area").and_then(|a| a.get("green")).and_then(Value::as_array).into_iter().flatten() {
                        let Some(outer) = area.as_array().and_then(|rings| rings.first()) else { continue };
                        let outline = ring(&floats(outer));
                        if outline.len() < 3 || outline.iter().all(|p| p.distance(centre) > radius) {
                            continue;
                        }
                        let first = geo.add_points(outline.iter().map(|p| ground(*p)));
                        geo.add_prim(PrimKind::Polygon, &(first..first + outline.len() as u32).collect::<Vec<_>>());
                    }
                }
            }
            Ok(geo.into())
        }),
    );

    registry.add(
        NodeDef::new(
            "map_terrain",
            "build",
            "The ground of a street map file as a heightfield: its rings of measured heights about the pin, relative to the height it calls `ground`.",
        )
        .output(ValueType::HeightField)
        .param(ParamDef::string("path", "").doc("The map file in the library."))
        .param(ParamDef::float("span", 400.0).range(10.0, 8000.0).doc("Width of the square of ground, in metres, centred on the pin."))
        .param(ParamDef::float("cell", 1.0).range(0.1, 50.0).doc("Size of a cell in metres."))
        .cook(|c| {
            let map = map(c)?;
            let rings = map.get("rings").map(floats).unwrap_or_default();
            let heights: Vec<Vec<f32>> = map.get("heights").and_then(Value::as_array).into_iter().flatten().map(floats).collect();
            let datum = map.get("ground").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let n = (c.f32("span") / c.f32("cell")).round().clamp(2.0, 4096.0) as u32;
            let grid = Grid::square(c.f32("span"), n);
            let field = Field::from_fn(grid, |x, z| {
                if rings.len() < 2 || heights.len() < rings.len() {
                    return 0.0;
                }
                // Bilinear in distance and bearing. The map's y is north, so its angle runs from east through north.
                let r = Vec2::new(x, z).length();
                let mut i = 0;
                while i + 2 < rings.len() && rings[i + 1] < r {
                    i += 1;
                }
                let t = ((r - rings[i]) / (rings[i + 1] - rings[i]).max(1e-6)).clamp(0.0, 1.0);
                let at = |ring: &[f32]| -> f32 {
                    let m = ring.len().max(1);
                    let a = (atan2(-z, x) / std::f32::consts::TAU).rem_euclid(1.0) * m as f32;
                    let (j, f) = (a.floor() as usize % m, a.fract());
                    ring[j] + (ring[(j + 1) % m] - ring[j]) * f
                };
                at(&heights[i]) + (at(&heights[i + 1]) - at(&heights[i])) * t - datum
            });
            Ok(HeightField::from_height(field).into())
        }),
    );

    registry.add(
        NodeDef::new(
            "streets",
            "build",
            "Builds streets along road centrelines: an asphalt carriageway a kerb's height below the ground, gutters and kerbs, footpaths, and the paint of a country's roads (centre and lane lines, give-way lines). Where roads meet, each gives way to the other's carriageway. Groups: `road`, `kerb`, `footpath`, `marking`, `driveway`.",
        )
        .input("roads", ValueType::Geometry)
        .optional_input("terrain", ValueType::HeightField)
        .optional_input("driveways", ValueType::Geometry)
        .param(ParamDef::string("materials", "street").doc("Prefix of the material names this node makes."))
        .param(ParamDef::choice("country", &COUNTRIES).doc("Whose rules paint the road and say which side is driven on: `au`, `nz`, `uk`, `ie`, `jp` and `in` drive on the left with white lines; `us` and `ca` on the right with yellow centre lines; `eu` on the right with white."))
        .param(ParamDef::float("half_width", 3.5).range(1.0, 20.0).doc("Half the carriageway of roads that carry no `width`, in metres."))
        .param(ParamDef::float("kerb", 0.15).range(0.0, 0.4).doc("Height of the kerb in metres. The carriageway lies this far below the ground it is given."))
        .param(ParamDef::float("footpath", 3.0).range(0.0, 10.0).doc("Width of the footpath behind each kerb, in metres. 0 leaves it off."))
        .param(ParamDef::float("step", 1.5).range(0.25, 10.0).doc("Length of each piece along a road, in metres: shorter follows the ground and the bends more closely."))
        .param(ParamDef::bool("markings", true).doc("Paint lines on the road."))
        .param(ParamDef::float("wear", 0.5).range(0.0, 1.0).doc("How much of the paint has worn away."))
        .cook(|c| {
            let roads = roads_of(&*c.geometry("roads")?, c.f32("half_width"));
            let terrain = c.opt::<Arc<HeightField>>("terrain")?;
            let heights = Heights(terrain.as_ref().map(|t| t.height()));
            let driveways: Vec<Vec2> = c
                .opt::<Arc<Geometry>>("driveways")?
                .map(|g| g.positions().iter().map(|p| Vec2::new(p.x, -p.z)).collect())
                .unwrap_or_default();
            let (kerb, footpath, step) = (c.f32("kerb"), c.f32("footpath"), c.f32("step"));
            let left = LEFT.contains(&c.str("country"));
            let yellow = matches!(c.str("country"), "us" | "ca");
            let mut kit = Kit::new(c.str("materials"), 0.0);
            let paint = format!("#{}|chalk", if c.f32("wear") > 0.6 { "b9b9b2" } else { "e4e4dc" });
            let centre_paint = if yellow { "#d2a41c|chalk".to_owned() } else { paint.clone() };
            for (index, road) in roads.iter().enumerate() {
                let st = stations(&road.line, step);
                let w = road.half;
                let y_road = |p: Vec2| heights.at(p) - kerb;
                for pair in st.windows(2) {
                    let ((p0, d0, s0), (p1, d1, _)) = (pair[0], pair[1]);
                    let (n0, n1) = (right(d0), right(d1));
                    let mid = (p0 + p1) * 0.5;
                    // The carriageway, crowned a little: two quads from the centre out.
                    kit.mesh.group("road");
                    kit.ink("#1c1c1e|asphalt", TilePlane::Xz);
                    for side in [-1.0f32, 1.0] {
                        let (a, b) = (p0 + n0 * w * side, p1 + n1 * w * side);
                        let q = [v3(p0, y_road(p0) + 0.03), v3(p1, y_road(p1) + 0.03), v3(b, y_road(b)), v3(a, y_road(a))];
                        if side > 0.0 {
                            kit.mesh.quad_p(q[1], q[0], q[3], q[2]);
                        } else {
                            kit.mesh.quad_p(q[0], q[1], q[2], q[3]);
                        }
                    }
                    for side in [-1.0f32, 1.0] {
                        let edge = mid + right((d0 + d1).normalize_or(d0)) * (w + 0.4) * side;
                        if in_other_road(edge, &roads, index, 0.0) {
                            continue;
                        }
                        let off = |p: Vec2, n: Vec2, o: f32| p + n * o * side;
                        let quad = |kit: &mut Kit, a: Vec3, b: Vec3, c: Vec3, d: Vec3| {
                            if side > 0.0 {
                                kit.mesh.quad_p(b, a, d, c);
                            } else {
                                kit.mesh.quad_p(a, b, c, d);
                            }
                        };
                        // A driveway drops the kerb to a lip.
                        let drive = driveways.iter().any(|d| d.distance(off(mid, n0, w)) < 2.2);
                        let up = if drive { 0.03 } else { kerb };
                        let (g0, g1, k0, k1, f0, f1) = (off(p0, n0, w - 0.32), off(p1, n1, w - 0.32), off(p0, n0, w), off(p1, n1, w), off(p0, n0, w + 0.16), off(p1, n1, w + 0.16));
                        // The gutter: a concrete channel against the kerb.
                        kit.mesh.group("kerb");
                        kit.ink("#8a8a84|concrete", TilePlane::Xz);
                        quad(&mut kit, v3(g0, y_road(g0) + 0.004), v3(g1, y_road(g1) + 0.004), v3(k1, y_road(k1) - 0.012), v3(k0, y_road(k0) - 0.012));
                        // The kerb's face and top.
                        kit.ink("#9a9a93|concrete", TilePlane::Xz);
                        let top = |p: Vec2| y_road(p) + up;
                        quad(&mut kit, v3(k0, y_road(k0) - 0.012), v3(k1, y_road(k1) - 0.012), v3(k1, top(k1)), v3(k0, top(k0)));
                        quad(&mut kit, v3(k0, top(k0)), v3(k1, top(k1)), v3(f1, heights.at(f1) - if drive { kerb - 0.06 } else { 0.0 }), v3(f0, heights.at(f0) - if drive { kerb - 0.06 } else { 0.0 }));
                        if footpath > 0.0 {
                            let (e0, e1) = (off(p0, n0, w + 0.16 + footpath), off(p1, n1, w + 0.16 + footpath));
                            kit.mesh.group(if drive { "driveway" } else { "footpath" });
                            kit.ink(if drive { "#77777a|concrete" } else { "#a5a39b|tile" }, TilePlane::Xz);
                            let dip = if drive { kerb - 0.06 } else { 0.0 };
                            quad(&mut kit, v3(f0, heights.at(f0) - dip), v3(f1, heights.at(f1) - dip), v3(e1, heights.at(e1) + 0.01), v3(e0, heights.at(e0) + 0.01));
                        }
                    }
                    if !c.bool("markings") || in_other_road(mid, &roads, index, 1.5) {
                        continue;
                    }
                    // Paint: strips a few millimetres over the asphalt.
                    kit.mesh.group("marking");
                    let strip = |kit: &mut Kit, offset: f32, width: f32, spec: &str| {
                        kit.ink(spec, TilePlane::Xz);
                        let (a, b, cc, d) = (p0 + n0 * (offset - width * 0.5), p1 + n1 * (offset - width * 0.5), p1 + n1 * (offset + width * 0.5), p0 + n0 * (offset + width * 0.5));
                        let lift = 0.034 - 0.03 * (offset.abs() / w);
                        kit.mesh.quad_p(v3(d, y_road(d) + lift), v3(cc, y_road(cc) + lift), v3(b, y_road(b) + lift), v3(a, y_road(a) + lift));
                    };
                    // Worn paint: some pieces are missing.
                    let worn = |salt: u32| hash::rand01(index as u32 * 7919 + salt, (s0 / step) as u32) < c.f32("wear") * 0.35;
                    let dash = |period: f32, on: f32| (s0 % period) < on;
                    if road.oneway {
                        if w >= 4.5 && dash(12.0, 3.0) && !worn(1) {
                            strip(&mut kit, 0.0, 0.1, &paint);
                        }
                    } else if w >= 5.0 {
                        // A main road: a double centre line, and lane lines in each direction.
                        for o in [-0.11, 0.11] {
                            if !worn(2) {
                                strip(&mut kit, o, 0.1, &centre_paint);
                            }
                        }
                        for o in [-w * 0.5, w * 0.5] {
                            if dash(12.0, 3.0) && !worn(3) {
                                strip(&mut kit, o, 0.1, &paint);
                            }
                        }
                    } else if w >= 2.6 && dash(12.0, 3.0) && !worn(4) {
                        strip(&mut kit, 0.0, 0.1, &centre_paint);
                    }
                    // Parking lanes on wider streets: a broken edge line.
                    if w >= 4.2 {
                        for o in [-(w - 2.3), w - 2.3] {
                            if dash(2.0, 1.0) && !worn(5) {
                                strip(&mut kit, o, 0.08, &paint);
                            }
                        }
                    }
                }
                // A give-way line where this road ends at another.
                if c.bool("markings") {
                    for (end, sign) in [(0usize, 1.0f32), (road.line.len() - 1, -1.0)] {
                        let p = road.line[end];
                        let dir = if end == 0 { (road.line[1] - p).normalize_or_zero() } else { (road.line[end - 1] - p).normalize_or_zero() };
                        let Some(other) = roads.iter().enumerate().filter(|(i, r)| *i != index && distance_to_line(p, &r.line) < 1.0 && r.half >= w).map(|(_, r)| r.half).reduce(f32::max) else {
                            continue;
                        };
                        let at = p + dir * (other + 0.9);
                        // Across the lane that arrives: on the left of the way in for left-hand traffic.
                        let n = right(dir) * sign * sign;
                        let lane = if left { n } else { -n };
                        let (a, b) = if road.oneway { (at - n * (w - 0.3), at + n * (w - 0.3)) } else { (at + lane * 0.15, at + lane * (w - 0.3)) };
                        kit.mesh.group("marking");
                        kit.ink(&paint, TilePlane::Xz);
                        let pieces = (a.distance(b) / 0.9).round().max(1.0) as usize;
                        for k in 0..pieces {
                            let (s, e) = (a.lerp(b, k as f32 / pieces as f32), a.lerp(b, (k as f32 + 0.62) / pieces as f32));
                            let q = [s - dir * 0.15, e - dir * 0.15, e + dir * 0.15, s + dir * 0.15].map(|p| v3(p, y_road(p) + 0.03));
                            kit.mesh.quad_p(q[0], q[1], q[2], q[3]);
                            kit.mesh.quad_p(q[1], q[0], q[3], q[2]);
                        }
                    }
                }
            }
            kit.mesh.group("");
            Ok(kit.mesh.into_geometry().into())
        }),
    );

    registry.add(
        NodeDef::new(
            "street_terrain",
            "build",
            "Lowers a heightfield under road carriageways by a kerb's height and a little more, so that the ground lies under the streets that `streets` builds on the same roads.",
        )
        .input("in", ValueType::HeightField)
        .input("roads", ValueType::Geometry)
        .output(ValueType::HeightField)
        .param(ParamDef::float("half_width", 3.5).range(1.0, 20.0).doc("Half the carriageway of roads that carry no `width`."))
        .param(ParamDef::float("depth", 0.3).range(0.0, 2.0).doc("How far the ground drops under a road, in metres."))
        .param(ParamDef::float("margin", 0.6).range(0.0, 5.0).doc("How far beyond the kerb the ground starts to drop: it must stay under the footpath."))
        .cook(|c| {
            let mut terrain: HeightField = (*c.get::<Arc<HeightField>>("in")?).clone();
            let roads = roads_of(&*c.geometry("roads")?, c.f32("half_width"));
            let grid = terrain.grid();
            let old = terrain.height().clone();
            let (depth, margin) = (c.f32("depth"), c.f32("margin"));
            let lines: Vec<(Vec<Vec2>, f32)> = roads.iter().map(|r| (r.line.iter().map(|p| Vec2::new(p.x, -p.y)).collect(), r.half)).collect();
            let refs: Vec<(&[Vec2], f32)> = lines.iter().map(|(l, h)| (l.as_slice(), *h)).collect();
            let sdf = Field::sdf_polylines(grid, &refs, margin + grid.cell * 2.0 + 1.0);
            let field = Field::from_fn(grid, |x, z| {
                let d = sdf.linear(x, z);
                old.linear(x, z) - depth * (1.0 - wurld_core::math::smoothstep(margin * 0.3, margin, d))
            });
            terrain.set_layer(HeightField::HEIGHT, Arc::new(field)).map_err(|_| "the height layer does not fit its grid")?;
            Ok(terrain.into())
        }),
    );

    registry.add(
        NodeDef::new(
            "street_points",
            "build",
            "Points along the kerbs of roads, for what stands in a street: power poles, lamps, trees in the footpath, parked cars. Each has `orient` (facing along the road, or across it), `id`, `pscale` 1 and the prim-less attributes `road` and `side`. Nothing is put in a junction.",
        )
        .input("roads", ValueType::Geometry)
        .optional_input("terrain", ValueType::HeightField)
        .optional_input("avoid", ValueType::Geometry)
        .param(ParamDef::choice("country", &COUNTRIES).doc("Sets the side of the road traffic keeps to, which parked cars face along."))
        .param(ParamDef::float("half_width", 3.5).range(1.0, 20.0).doc("Half the carriageway of roads that carry no `width`."))
        .param(ParamDef::float("offset", 0.8).range(-10.0, 20.0).doc("Distance from the kerb line, in metres: positive is onto the footpath, negative into the road (parked cars at -1.1)."))
        .param(ParamDef::float("spacing", 35.0).range(1.0, 500.0).doc("Distance between points along a road, in metres."))
        .param(ParamDef::float("jitter", 0.0).range(0.0, 1.0).doc("How far each may stray along the road, as a fraction of the spacing."))
        .param(ParamDef::float("keep", 1.0).range(0.0, 1.0).doc("Chance of keeping each point: below 1 leaves gaps, as in a row of parked cars."))
        .param(ParamDef::choice("side", &["both", "left", "right", "alternate"]).doc("Which side of each road, looking the way it was drawn."))
        .param(ParamDef::choice("face", &["along", "road", "away"]).doc("`along` faces the way traffic on that side goes (cars); `road` turns to face the carriageway (lamps, whose arms reach along +X, reach over it); `away` faces the lots."))
        .param(ParamDef::float("min_width", 0.0).range(0.0, 20.0).doc("Only roads whose half-width is at least this."))
        .param(ParamDef::float("clear", 6.0).range(0.0, 60.0).doc("Distance to keep from junctions, in metres."))
        .param(ParamDef::float("above", 0.0).range(-5.0, 20.0).doc("Height above the ground, in metres. In the road, the ground is a kerb lower."))
        .param(ParamDef::int("seed", 0).doc("Changes the jitter and the gaps."))
        .cook(|c| {
            let roads = roads_of(&*c.geometry("roads")?, c.f32("half_width"));
            let terrain = c.opt::<Arc<HeightField>>("terrain")?;
            let heights = Heights(terrain.as_ref().map(|t| t.height()));
            let avoid: Vec<Vec<Vec2>> = match c.opt::<Arc<Geometry>>("avoid")? {
                None => Vec::new(),
                Some(g) => (0..g.num_prims())
                    .map(|p| g.prim_points(p).iter().map(|&i| Vec2::new(g.positions()[i as usize].x, -g.positions()[i as usize].z)).collect())
                    .collect(),
            };
            let left = LEFT.contains(&c.str("country"));
            let seed = c.seed("seed");
            let (offset, spacing) = (c.f32("offset"), c.f32("spacing"));
            let (mut positions, mut orients, mut ids, mut road_of, mut side_of) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for (index, road) in roads.iter().enumerate() {
                if road.half < c.f32("min_width") {
                    continue;
                }
                let st = stations(&road.line, 0.5);
                let length = st.last().map_or(0.0, |s| s.2);
                let count = (length / spacing).floor() as usize;
                for k in 0..=count {
                    for (s, side) in [(0u32, 1.0f32), (1, -1.0)] {
                        // `side` 1 is the right of the way the road was drawn.
                        let wanted = match c.str("side") {
                            "left" => side < 0.0,
                            "right" => side > 0.0,
                            "alternate" => (k % 2 == 0) == (side > 0.0),
                            _ => true,
                        };
                        let key = (index as u32 * 4099 + k as u32) * 2 + s;
                        if !wanted || hash::rand01(seed, key) > c.f32("keep") {
                            continue;
                        }
                        let along = (k as f32 + 0.5 + (hash::rand01(seed + 1, key) - 0.5) * c.f32("jitter")) * spacing;
                        if along >= length {
                            continue;
                        }
                        let i = st.partition_point(|x| x.2 < along).min(st.len() - 1);
                        let (p, dir, _) = st[i];
                        let at = p + right(dir) * side * (road.half + offset);
                        if in_other_road(at, &roads, index, c.f32("clear")) || avoid.iter().any(|a| point_in_polygon(a, at)) {
                            continue;
                        }
                        // Traffic on the right of the drawn way goes with it where they drive on the right.
                        let forward = if (side > 0.0) == left { -dir } else { dir };
                        let facing = match c.str("face") {
                            "road" => -right(dir) * side,
                            "away" => right(dir) * side,
                            _ => forward,
                        };
                        // Things are built facing +Z; a lamp's arm reaches along +X, which is what `road` turns to the carriageway.
                        let yaw = if c.str("face") == "road" { atan2(facing.y, facing.x) } else { atan2(facing.x, -facing.y) };
                        let q = Quat::from_rotation_y(yaw);
                        let y = heights.at(at) + c.f32("above") - if offset < 0.0 { 0.15 } else { 0.0 };
                        positions.push(v3(at, y));
                        orients.push(Vec4::new(q.x, q.y, q.z, q.w));
                        ids.push(key as i32);
                        road_of.push(index as i32);
                        side_of.push(side as i32);
                    }
                }
            }
            let mut geo = Geometry::new();
            let n = positions.len();
            geo.add_points(positions);
            let points = geo.points_mut();
            points.set("orient", orients)?;
            points.set("id", ids)?;
            points.set("pscale", vec![1.0f32; n])?;
            points.set("road", road_of)?;
            points.set("side", side_of)?;
            Ok(geo.into())
        }),
    );

    registry.add(
        NodeDef::new(
            "power_lines",
            "build",
            "Hangs wires between poles: for each run of points that share `road` and `side`, sagging conductors from crossarm to crossarm, a lower bundle, and service drops to the nearest corner of nearby buildings. The wires are polylines with `width`, which render as round cables.",
        )
        .input("poles", ValueType::Geometry)
        .optional_input("buildings", ValueType::Geometry)
        .param(ParamDef::string("material", "street/wire").doc("Name of the cable material."))
        .param(ParamDef::float("height", 8.6).range(2.0, 30.0).doc("Height of the crossarm above each pole's foot, in metres."))
        .param(ParamDef::float("spread", 1.9).range(0.1, 6.0).doc("Length of the crossarm, in metres."))
        .param(ParamDef::int("wires", 4).range(1.0, 8.0).doc("Conductors on the crossarm."))
        .param(ParamDef::float("sag", 0.025).range(0.0, 0.2).doc("How far a wire sags at mid-span, as a fraction of the span."))
        .param(ParamDef::float("drop_reach", 22.0).range(0.0, 60.0).doc("Service drops go to buildings within this distance of a pole, in metres."))
        .param(ParamDef::float("thickness", 0.022).range(0.004, 0.2).doc("Diameter of the cables, in metres."))
        .cook(|c| {
            let poles = c.geometry("poles")?;
            let positions = poles.positions();
            let roads = poles.points().get::<i32>("road");
            let sides = poles.points().get::<i32>("side");
            let orients = poles.points().get::<Vec4>("orient");
            let mut geo = Geometry::new();
            let mut widths: Vec<f32> = Vec::new();
            let (height, spread, wires, sag) = (c.f32("height"), c.f32("spread"), c.usize("wires").max(1), c.f32("sag"));
            let across = |i: usize| -> Vec3 {
                // The crossarm lies across the road: along the pole's local X.
                let q = orients.map_or(Quat::IDENTITY, |o| Quat::from_xyzw(o[i].x, o[i].y, o[i].z, o[i].w));
                q * Vec3::X
            };
            let hang = |geo: &mut Geometry, widths: &mut Vec<f32>, a: Vec3, b: Vec3, sag: f32, thickness: f32| {
                let n = 10;
                let dip = a.distance(b) * sag;
                let first = geo.add_points((0..=n).map(|k| {
                    let t = k as f32 / n as f32;
                    a.lerp(b, t) - Vec3::Y * dip * 4.0 * t * (1.0 - t)
                }));
                geo.add_polyline(&(first..=first + n).collect::<Vec<_>>());
                widths.extend(std::iter::repeat_n(thickness, n as usize + 1));
            };
            let thickness = c.f32("thickness");
            for i in 0..positions.len() {
                // The next pole of the same run: the nearest one further along the points.
                let next = (i + 1..positions.len()).find(|&j| {
                    roads.is_none_or(|r| r[i] == r[j]) && sides.is_none_or(|s| s[i] == s[j])
                });
                if let Some(j) = next.filter(|&j| positions[i].distance(positions[j]) < 90.0) {
                    let (xi, mut xj) = (across(i), across(j));
                    if xi.dot(xj) < 0.0 {
                        xj = -xj;
                    }
                    for w in 0..wires {
                        let o = if wires == 1 { 0.0 } else { (w as f32 / (wires - 1) as f32 - 0.5) * spread };
                        hang(&mut geo, &mut widths, positions[i] + Vec3::Y * (height + 0.12) + xi * o, positions[j] + Vec3::Y * (height + 0.12) + xj * o, sag, thickness);
                    }
                    // The low-voltage bundle and a telephone cable under it.
                    hang(&mut geo, &mut widths, positions[i] + Vec3::Y * (height - 1.5) + xi * 0.2, positions[j] + Vec3::Y * (height - 1.5) + xj * 0.2, sag * 1.3, thickness * 1.6);
                    hang(&mut geo, &mut widths, positions[i] + Vec3::Y * (height - 2.6), positions[j] + Vec3::Y * (height - 2.6), sag * 1.8, thickness * 1.3);
                }
            }
            // Service drops: from each building's nearest corner to its nearest pole.
            if let Some(buildings) = c.opt::<Arc<Geometry>>("buildings")? {
                let tops = buildings.prims().get::<f32>("height");
                for (p, centre) in prim_centres(&buildings).iter().enumerate() {
                    let Some((pole, d)) = positions.iter().enumerate().map(|(i, q)| (i, Vec2::new(q.x - centre.x, q.z - centre.z).length())).min_by(|a, b| a.1.total_cmp(&b.1)) else {
                        continue;
                    };
                    if d > c.f32("drop_reach") {
                        continue;
                    }
                    let corner = buildings
                        .prim_points(p)
                        .iter()
                        .map(|&i| buildings.positions()[i as usize])
                        .min_by(|a, b| a.distance(positions[pole]).total_cmp(&b.distance(positions[pole])));
                    if let Some(corner) = corner {
                        let eave = tops.map_or(3.0, |t| (t[p] - 0.4).clamp(2.6, height - 1.0));
                        hang(&mut geo, &mut widths, positions[pole] + Vec3::Y * (height - 1.5), Vec3::new(corner.x, positions[pole].y + eave, corner.z), 0.05, thickness * 0.8);
                    }
                }
            }
            geo.points_mut().set("width", widths)?;
            let name = c.str("material").to_owned();
            if geo.num_prims() > 0 {
                geo.attribs_mut(AttribClass::Prim).set_constant_str("material", &name);
            }
            geo.materials.insert(
                name.clone(),
                Arc::new(wurld_core::Material {
                    name,
                    base_color: Vec3::splat(0.02),
                    roughness: 0.6,
                    ..Default::default()
                }),
            );
            Ok(geo.into())
        }),
    );

    registry.add(
        NodeDef::new(
            "lights_at_points",
            "build",
            "Adds a light to a scene at every point: the lanterns of a street of lamp posts, the lamps of a row of tables. `offset` is in each point's own frame, turned by its `orient` and scaled by its `pscale`, so it can name where on a copied asset the lamp is.",
        )
        .input("scene", ValueType::Scene)
        .input("points", ValueType::Geometry)
        .output(ValueType::Scene)
        .param(ParamDef::string("name", "lamp").doc("Name of the lights; each gets its number after it."))
        .param(ParamDef::vec3("offset", [0.0, 3.0, 0.0]).doc("Where the lamp is on each point's copy, in metres."))
        .param(ParamDef::choice("kind", &["spot", "point"]).doc("`spot` shines down in a cone; `point` shines all round."))
        .param(ParamDef::color("color", [1.0, 0.85, 0.7]).doc("Colour of the light."))
        .param(ParamDef::float("intensity", 50.0).range(0.0, 100_000.0).doc("Strength, on the scale where sunlight is 1. 0 adds no lights."))
        .param(ParamDef::float("cone", 150.0).range(1.0, 179.0).doc("Full angle of a spot's beam in degrees."))
        .param(ParamDef::float("radius", 0.08).range(0.0, 2.0).doc("Radius of a point light's bulb in metres."))
        .cook(|c| {
            let mut scene: wurld_core::Scene = (*c.get::<Arc<wurld_core::Scene>>("scene")?).clone();
            let points = c.geometry("points")?;
            let intensity = c.f32("intensity");
            if intensity <= 0.0 {
                return Ok(scene.into());
            }
            let orients = points.points().get::<Vec4>("orient");
            let scales = points.points().get::<f32>("pscale");
            for (i, p) in points.positions().iter().enumerate() {
                let q = orients.map_or(Quat::IDENTITY, |o| Quat::from_xyzw(o[i].x, o[i].y, o[i].z, o[i].w));
                let position = *p + q * (c.vec3("offset") * scales.map_or(1.0, |s| s[i]));
                scene.lights.push(wurld_core::Light {
                    name: format!("{}-{i}", c.str("name")),
                    kind: if c.str("kind") == "spot" {
                        wurld_core::LightKind::Spot { position, direction: -Vec3::Y, cone: c.f32("cone"), blend: 0.6 }
                    } else {
                        wurld_core::LightKind::Point { position, radius: c.f32("radius") }
                    },
                    color: c.vec3("color"),
                    intensity,
                });
            }
            Ok(scene.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_graph::{CookContext, Evaluator, Graph, MemoryResolver, Value};

    const MAP: &str = r#"{ "ground": 10, "rings": [0, 100], "heights": [[10, 10, 10, 10], [12, 14, 12, 10]],
        "buildings": [[6, 1, 10, 10, 10, 20, 10, 20, 22, 10, 22], [4, 1, 10, 300, 300, 310, 300, 310, 310, 300, 310], [5, 1, 10, 30, 10, 30, 20, 40, 20, 40, 10]],
        "road": [[8, -200, 0, 200, 0], [6, 0, -4, 0, -80], [1.6, 5, 5, 50, 50]], "oneway": [0, 1, 0],
        "trees": [[5, 30, 10, 9], [500, 0, 10, 7]], "area": { "green": [[[40, 40, 60, 40, 60, 60, 40, 60]]] } }"#;

    fn value(nodes: &str) -> Value {
        let mut resolver = MemoryResolver::new();
        resolver.insert_data("m/geo.json", MAP.as_bytes().to_vec());
        let graph = Graph::from_json(&format!(r#"{{ "wurld": 1, "nodes": {nodes}, "output": "out" }}"#)).unwrap();
        let mut evaluator = Evaluator::new(Arc::new(crate::registry()), Arc::new(resolver));
        evaluator.validate = true;
        evaluator
            .cook(&Arc::new(graph), &CookContext::at_frame(0.0))
            .unwrap_or_else(|e| panic!("{e}"))
            .value
    }

    fn cook(nodes: &str) -> Arc<Geometry> {
        match value(nodes) {
            Value::Geometry(g) => g,
            other => panic!("expected geometry, got {}", other.summary()),
        }
    }

    #[test]
    fn a_map_gives_footprints_roads_and_trees() {
        let b = cook(r#"{ "out": { "type": "map_features", "params": { "path": "m/geo.json", "radius": 100 } } }"#);
        assert_eq!(b.num_prims(), 2, "the far building is left out");
        assert_eq!(b.prims().get::<f32>("height").unwrap(), &[6.0, 5.0]);
        // North on the map is -z, and both outlines wind anticlockwise seen from above.
        assert!(b.positions().iter().all(|p| p.z < 0.0));
        let roads = cook(
            r#"{ "out": { "type": "map_features", "params": { "path": "m/geo.json", "what": "roads", "radius": 100 } } }"#,
        );
        assert_eq!(roads.num_prims(), 2);
        assert_eq!(roads.prims().get::<f32>("width").unwrap(), &[4.0, 3.0]);
        let bounds = roads.bounds();
        assert!(
            (bounds.min.x + 100.0).abs() < 0.01 && (bounds.max.x - 100.0).abs() < 0.01,
            "cut at the radius: {bounds:?}"
        );
        let paths =
            cook(r#"{ "out": { "type": "map_features", "params": { "path": "m/geo.json", "what": "paths" } } }"#);
        assert_eq!(paths.num_prims(), 1);
        let trees =
            cook(r#"{ "out": { "type": "map_features", "params": { "path": "m/geo.json", "what": "trees" } } }"#);
        assert_eq!(trees.num_points(), 1);
        assert_eq!(trees.points().get::<f32>("height").unwrap(), &[9.0]);
        let cleared = cook(
            r#"{ "lot": { "type": "curve", "params": { "points": "5 -5, 25 -5, 25 -25, 5 -25", "closed": true } },
                 "out": { "type": "map_features", "inputs": { "exclude": "lot" }, "params": { "path": "m/geo.json", "radius": 100 } } }"#,
        );
        assert_eq!(cleared.num_prims(), 1);
    }

    #[test]
    fn streets_have_kerbs_paint_and_room_for_each_other() {
        let nodes = |extra: &str| {
            format!(
                r#"{{ "roads": {{ "type": "map_features", "params": {{ "path": "m/geo.json", "what": "roads", "radius": 100 }} }},
                      "out": {{ "type": "streets", "inputs": {{ "roads": "roads" }}, "params": {{ {extra} }} }} }}"#
            )
        };
        let geo = cook(&nodes(r#""country": "au""#));
        for group in ["road", "kerb", "footpath", "marking"] {
            assert!(
                geo.group(AttribClass::Prim, group)
                    .is_some_and(|g| g.iter().any(|v| *v != 0)),
                "no {group}"
            );
        }
        let b = geo.bounds();
        // The carriageway is a kerb below the ground; the footpath is on it.
        assert!((b.min.y + 0.162).abs() < 0.01 && b.max.y < 0.02, "{b:?}");
        // 8 m of road, kerbs and 3 m footpaths each side of the main road.
        assert!((b.min.z + 7.16).abs() < 0.05, "{b:?}");
        // No kerb of the side road crosses the main road's carriageway.
        let kerb = geo.group(AttribClass::Prim, "kerb").unwrap();
        let centres = prim_centres(&geo);
        assert!(
            centres
                .iter()
                .zip(kerb)
                .filter(|(_, k)| **k != 0)
                .all(|(p, _)| p.z.abs() > 3.5 || p.x.abs() > 3.5)
        );
        // Yellow centre lines where they are painted yellow.
        let us = cook(&nodes(r#""country": "us""#));
        assert!(
            us.materials
                .values()
                .any(|m| m.base_color.x > 0.5 && m.base_color.z < 0.05)
        );
        assert!(
            !geo.materials
                .values()
                .any(|m| m.base_color.x > 0.5 && m.base_color.z < 0.05)
        );
    }

    #[test]
    fn points_keep_out_of_junctions_and_cars_face_the_traffic() {
        let nodes = |params: &str| {
            format!(
                r#"{{ "roads": {{ "type": "curve", "params": {{ "points": "-60 0, 60 0; 0 0, 0 50" }} }},
                      "out": {{ "type": "street_points", "inputs": {{ "roads": "roads" }}, "params": {{ {params} }} }} }}"#
            )
        };
        let cars = cook(&nodes(r#""offset": -1.1, "spacing": 6, "country": "au""#));
        assert!(cars.num_points() > 20);
        let orient = cars.points().get::<Vec4>("orient").unwrap();
        for (p, o) in cars.positions().iter().zip(orient) {
            // Nothing within the clearance of the other road.
            assert!(p.x.abs() > 3.5 + 5.9 || p.z < -3.5 - 5.9 || p.z > 3.4, "{p}");
            if p.z.abs() < 3.0 {
                // On the east-west road: a car on its south side (+z) in a country that drives on the left faces west.
                let forward = Quat::from_xyzw(o.x, o.y, o.z, o.w) * Vec3::Z;
                assert!(
                    (forward.x - if p.z > 0.0 { -1.0 } else { 1.0 }).abs() < 1e-3,
                    "{p} faces {forward}"
                );
            }
        }
        let us = cook(&nodes(r#""offset": -1.1, "spacing": 6, "country": "us""#));
        let o = us.points().get::<Vec4>("orient").unwrap()[0];
        let p = us.positions()[0];
        let forward = Quat::from_xyzw(o.x, o.y, o.z, o.w) * Vec3::Z;
        assert!(p.z.abs() < 3.0 && (forward.x - if p.z > 0.0 { 1.0 } else { -1.0 }).abs() < 1e-3);
        // A lamp's arm (+X) reaches over the road.
        let lamps = cook(&nodes(r#""offset": 0.6, "spacing": 30, "face": "road""#));
        for (p, o) in lamps
            .positions()
            .iter()
            .zip(lamps.points().get::<Vec4>("orient").unwrap())
        {
            if p.z.abs() < 6.0 && p.x.abs() > 10.0 {
                let arm = Quat::from_xyzw(o.x, o.y, o.z, o.w) * Vec3::X;
                assert!((arm.z + p.z.signum()).abs() < 1e-3, "{p} reaches {arm}");
            }
        }
    }

    #[test]
    fn wires_sag_between_poles() {
        let geo = cook(
            r#"{ "roads": { "type": "curve", "params": { "points": "-100 0, 100 0" } },
                 "poles": { "type": "street_points", "inputs": { "roads": "roads" }, "params": { "spacing": 40, "side": "left", "face": "road" } },
                 "out": { "type": "power_lines", "inputs": { "poles": "poles" } } }"#,
        );
        // Five poles, four spans, six cables each.
        assert_eq!(geo.num_prims(), 24);
        let b = geo.bounds();
        assert!(
            b.max.y > 8.6 && b.max.y < 8.8 && b.min.y < 6.0 - 40.0 * 0.045 + 0.2,
            "{b:?}"
        );
        assert!(geo.points().get::<f32>("width").is_some());
        assert_eq!(geo.prims().strings("material").unwrap().get(0), "street/wire");
    }

    #[test]
    fn the_ground_follows_the_map_and_drops_under_roads() {
        let Value::HeightField(hf) = value(
            r#"{ "land": { "type": "map_terrain", "params": { "path": "m/geo.json", "span": 240, "cell": 2 } },
                 "roads": { "type": "map_features", "params": { "path": "m/geo.json", "what": "roads", "radius": 110 } },
                 "out": { "type": "street_terrain", "inputs": { "in": "land", "roads": "roads" } } }"#,
        ) else {
            panic!("expected a heightfield")
        };
        let h = hf.height();
        // Under the main road the ground is 0.3 lower; north of it the map says it rises 4 m in 100.
        assert!((h.linear(50.0, 0.0) - (h.linear(50.0, -20.0) - 0.3)).abs() < 0.9);
        assert!(h.linear(1.0, 0.0) < -0.25 && h.linear(1.0, 0.0) > -0.35);
        assert!((h.linear(0.0, -99.0) - 3.9).abs() < 0.3, "{}", h.linear(0.0, -99.0));
        assert!((h.linear(99.0, 30.0) - 2.0).abs() < 0.8);
    }
}
