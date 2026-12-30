//! Stream ground-cover clumps around the eye, or fix them along the
//! camera path of an offline take. Store only primitive numbers
//! for the course at large. A cached cell is independent of the camera and
//! its neighbours, including where a triangle crosses a cell boundary.

use crate::cull::FilmRail;
use crate::scene::{Chunk, InstanceRaw, MeshDraw, blade_height};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use wurld_core::hash::{hash_coords, mix32, unit_f32};
use wurld_core::math::{cos, sin};
use wurld_core::{Aabb, Geometry, PrimKind, Vec2, Vec3, names};

const CELL: f32 = 4.0;
const SIDE: usize = 16;
const SLOTS: usize = SIDE * SIDE;
const INNER: f32 = 15.0;
const REACH: f32 = 27.0;
pub(crate) const FRINGE: f32 = 54.0;
// Increasing the fade distances together preserves each cell tier's roots.
const FILM: f32 = 4.0 / 3.0;
const MAX_MARGIN: f32 = 15.0;
const THIN_DENSITY: f32 = 0.36;
type Key = (i32, i32);

#[derive(Default)]
pub(crate) struct Grass {
    fields: Vec<Field>,
    library: Library,
    window: Option<([i32; 3], i32)>,
    reach: f32,
    per_cell: usize,
    film: Option<FilmRail>,
    spare: usize,
    tall: usize,
}

#[derive(Default)]
struct Library {
    prototypes: Vec<Prototype>,
    turf: Vec<usize>,
    rough: Vec<usize>,
    fringe: Vec<usize>,
}

struct Prototype {
    draw: usize,
    height: f32,
    radius: f32,
    // Keep the authored prefix of each draw exactly where it was.
    instances: usize,
    chunks: usize,
    roots: usize,
}

#[derive(Default)]
struct Bin {
    faces: Vec<u32>,
    bounds: Aabb,
}

struct Field {
    ground: Arc<Geometry>,
    mean: Vec3,
    bins: HashMap<Key, Bin>,
    // A single large polygon must not allocate a grid across the world.
    large: Bin,
    cells: HashMap<Key, Cell>,
}

struct Cell {
    // Outside the inner window the only possible survivors are the
    // longer stems and fringe. A change of tier preserves their roots.
    distant: bool,
    plants: Vec<Plant>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Plant {
    prototype: usize,
    scale: f32,
    raw: InstanceRaw,
}

#[derive(Clone, Copy)]
enum Cut {
    Mown,
    Rough,
    Understorey,
    Fringe,
}

// One low-cost clump grown from the rough prototype's height, pigment
// and material. It lives in the same place at all ranges. Thin triangles
// give the bank a broken silhouette without a camera-facing grass card.
pub(crate) fn fringe_source(meshes: &[Arc<Geometry>]) -> Option<&Arc<Geometry>> {
    if !meshes.iter().any(|g| g.points().has("rough_fill")) {
        return None;
    }
    meshes
        .iter()
        .find(|g| blade_height(g) >= 0.07 && !g.materials.is_empty())
}

pub(crate) fn fringe_mesh(source: &Geometry) -> Arc<Geometry> {
    let height = blade_height(source);
    let pigment = source
        .points()
        .get::<Vec3>(names::CD)
        .map_or(Vec3::ONE, |c| c.iter().copied().sum::<Vec3>() / c.len() as f32);
    let mut points = Vec::new();
    let mut colours = Vec::new();
    let mut normals = Vec::new();
    let mut flex = Vec::new();
    let radial = |angle| Vec3::new(cos(angle), 0.0, sin(angle));
    for clump in 0..5u32 {
        let root = radial(2.4 * clump as f32) * (0.093 * (clump as f32).sqrt());
        for leaf in 0..4 {
            let seed = mix32(4 * clump + leaf + 132);
            let r = |n| unit_f32(mix32(seed ^ n));
            let out = radial(2.4 * leaf as f32 + clump as f32 + 0.62 * r(13));
            let side = out.cross(Vec3::Y);
            let base = root + out * (0.041 * r(17));
            let wide = side * (0.0036 + 0.0026 * r(33));
            let tip = base + (Vec3::Y * (0.61 + 0.51 * r(41)) + out * (0.09 + 0.46 * r(55))) * height;
            points.extend([base - wide, base + wide, tip]);
            let n = (Vec3::Y * 0.67 - out).normalize();
            normals.extend([(n - side * 0.3).normalize(), (n + side * 0.3).normalize(), n]);
            let tint = pigment * (0.76 + 0.48 * r(71));
            colours.extend([tint * 0.54, tint * 0.54, tint * Vec3::new(1.57, 1.31, 1.01)]);
            flex.extend([0.0f32, 0.0, 1.0]);
        }
    }
    let count = points.len() as u32;
    let mut g = Geometry::from_points(points);
    for i in (0..count).step_by(3) {
        g.add_polygon(&[i, i + 1, i + 2]);
    }
    g.points_mut().set(names::N, normals).expect("one normal per point");
    g.points_mut().set(names::CD, colours).expect("one colour per point");
    g.points_mut().set("flex", flex).expect("one weight per point");
    g.attribs_mut(wurld_core::AttribClass::Detail)
        .set("grass_blade_points", vec![count as i32])
        .expect("one marker per clump");
    g.materials = source.materials.clone();
    if let Some(name) = source.materials.keys().next() {
        g.prims_mut().set_constant_str(names::MATERIAL, name);
    }
    Arc::new(g)
}

fn key(p: Vec3) -> Key {
    ((p.x / CELL).floor() as i32, (p.z / CELL).floor() as i32)
}

fn rank(id: u32) -> f32 {
    unit_f32(mix32(id ^ 93))
}

// Retain a thin fringe of seed heads over a much larger area than the
// short leaves. The mean square radius controls the total number drawn.
fn rough_end(rank: f32) -> f32 {
    let q = 1.0 - rank;
    let q2 = q * q;
    let q4 = q2 * q2;
    9.5 + 6.5 * q2 + (REACH - 16.0) * q4 * q4 * q2
}

impl Field {
    fn new(ground: Arc<Geometry>) -> Self {
        let mut bins = HashMap::<Key, Bin>::new();
        let mut large = Bin::default();
        let turf = ground.points().get::<f32>("turf_density");
        let rough = ground.points().get::<f32>("rough_density");
        let fill = ground.points().get::<f32>("rough_fill").or(rough);
        let positions = ground.positions();
        // Match ground_cover's local tint, without allowing a road or pond
        // to change the reference colour of a whole field.
        let density = |i: usize| {
            turf.map_or(0.0, |v| v[i])
                .max(rough.map_or(0.0, |v| v[i]))
                .max(fill.map_or(0.0, |v| v[i]))
                .clamp(0.0, 1.0)
        };
        let mean = ground.points().get::<Vec3>(names::CD).map_or(Vec3::ONE, |colours| {
            let mut sum = Vec3::ZERO;
            let mut total = 0.0;
            for (i, &colour) in colours.iter().enumerate() {
                let weight = density(i);
                sum += (colour - colours[0]) * weight;
                total += weight;
            }
            (colours.first().copied().unwrap_or_default() + sum / total.max(1e-6)).max(Vec3::splat(0.02))
        });
        for face in 0..ground.num_prims() {
            if ground.prim_kind(face) != PrimKind::Polygon {
                continue;
            }
            let ids = ground.prim_points(face);
            if !ids.iter().any(|&i| density(i as usize) > 0.0) {
                continue;
            }
            let bounds = Aabb::from_points(ids.iter().map(|&i| &positions[i as usize]));
            let first = key(bounds.min);
            // No stratum touches the far edge of its cell.
            let last = ((bounds.max.x / CELL).ceil() as i32, (bounds.max.z / CELL).ceil() as i32);
            let add = |b: &mut Bin| {
                b.faces.push(face as u32);
                b.bounds = b.bounds.union(&bounds);
            };
            if first.0.abs_diff(last.0) > 4 || first.1.abs_diff(last.1) > 4 {
                add(&mut large);
            } else {
                for z in first.1..last.1 {
                    for x in first.0..last.0 {
                        add(bins.entry((x, z)).or_default());
                    }
                }
            }
        }
        Self {
            ground,
            mean,
            bins,
            large,
            cells: HashMap::new(),
        }
    }

    // One jittered sample per stratum, evaluated against the same triangle
    // fan as Geometry::tri_mesh. Neither density nor the seed depends on
    // the resolution or diagonal of the height-field mesh.
    fn plant(&self, cell: Key, library: &Library, per_cell: usize, distant: bool) -> Vec<Plant> {
        let mut filled = [false; SLOTS];
        let mut plants = Vec::new();
        let corner = Vec2::new(cell.0 as f32, cell.1 as f32) * CELL;
        let seed = hash_coords(797, cell.0, 0, cell.1);
        let positions = self.ground.positions();
        let points = self.ground.points();
        let turf = points.get::<f32>("turf_density");
        let rough = points.get::<f32>("rough_density");
        let fringe = !library.fringe.is_empty() && points.has("rough_fill");
        if distant && !fringe && (rough.is_none() || library.rough.is_empty()) {
            return plants;
        }
        let fill = points.get::<f32>("rough_fill").or(rough);
        let height = points.get::<f32>("turf_height");
        let colours = points.get::<Vec3>(names::CD);
        let local = self.bins.get(&cell).into_iter().flat_map(|b| &b.faces);
        for &face in local.chain(&self.large.faces) {
            let ids = self.ground.prim_points(face as usize);
            for pair in ids[1..].windows(2) {
                let [i, j, k] = [ids[0], pair[0], pair[1]].map(|n| n as usize);
                let [a, b, c] = [i, j, k].map(|n| positions[n]);
                let cross = (b - a).cross(c - a);
                let normal = cross.normalize_or_zero() * cross.y.signum();
                if normal.y < 0.2 {
                    continue;
                }
                let horizontal = |p: Vec3| Vec2::new(p.x, p.z);
                let grid =
                    |p| ((horizontal(p) - corner) * (SIDE as f32 / CELL)).clamp(Vec2::ZERO, Vec2::splat(SIDE as f32));
                let min = grid(a.min(b).min(c)).as_uvec2();
                let max = grid(a.max(b).max(c)).ceil().as_uvec2();
                let ab = horizontal(b - a);
                let ac = horizontal(c - a);
                let inv = -cross.y.recip();
                for z in min.y..max.y {
                    for x in min.x..max.x {
                        let slot = x as usize + z as usize * SIDE;
                        if filled[slot] || (slot * 157 + (seed as usize % SLOTS)) % SLOTS >= per_cell {
                            continue;
                        }
                        let id = mix32(seed ^ slot as u32);
                        let stem = mix32(id ^ 107);
                        // Reject the shorter plants before barycentrics or
                        // interpolation. The decision is per slot, so all
                        // triangles overlapping the same slot can skip it.
                        let thin = unit_f32(mix32(id ^ 741));
                        let candidate = fringe && thin < THIN_DENSITY;
                        let long_stem = !distant || rough_end(rank(stem)) > INNER;
                        if !long_stem && !candidate {
                            filled[slot] = true;
                            continue;
                        }
                        let jitter = Vec2::new(unit_f32(id), unit_f32(mix32(id ^ 17))) * 0.88 + 0.06;
                        let at = corner + (Vec2::new(x as f32, z as f32) + jitter) * (CELL / SIDE as f32);
                        let delta = at - horizontal(a);
                        let u = delta.perp_dot(ac) * inv;
                        let v = ab.perp_dot(delta) * inv;
                        if u < 0.0 || v < 0.0 || u + v > 1.0 {
                            continue;
                        }
                        filled[slot] = true;
                        let sample = |s: &[f32]| s[i] + (s[j] - s[i]) * u + (s[k] - s[i]) * v;
                        let cut = turf.map_or(0.0, sample).clamp(0.0, 1.0);
                        let wild = rough.map_or(0.0, sample).clamp(0.0, 1.0);
                        let roll = unit_f32(mix32(id ^ 41));
                        // Rough has two layers. Retain its sparse, tall
                        // flowering stalks and put a denser mat of shorter
                        // leaves between them, all within the same budget.
                        let bunch = roll >= cut && roll < cut + 0.48 * wild;
                        let mat = fill.map_or(0.0, sample).clamp(0.0, 1.0);
                        // Keep the slim blades in the openings between coarse
                        // stems. A hidden short stem still reserves its slot,
                        // so changing the cell tier cannot plant a new root.
                        let fine = candidate && !bunch && roll >= cut && thin < THIN_DENSITY * mat;
                        let growth = if distant {
                            None
                        } else if roll < cut {
                            Some(Cut::Mown)
                        } else if roll < cut + mat {
                            Some(Cut::Understorey)
                        } else {
                            None
                        };
                        if !(bunch && long_stem || fine) && growth.is_none() {
                            continue;
                        }
                        let tall = height.map_or(1.0, sample);
                        if tall <= 0.0 {
                            continue;
                        }
                        let colour = colours.map_or(Vec3::ONE, |s| {
                            let local = s[i] + (s[j] - s[i]) * u + (s[k] - s[i]) * v;
                            Vec3::ONE
                                + 0.67 * ((local - self.mean) / self.mean).clamp(Vec3::splat(-0.6), Vec3::splat(0.8))
                        });
                        let point = a + (b - a) * u + (c - a) * v;
                        if let Some(growth) = growth
                            && let Some(plant) = library.place(id, point, normal, tall, colour, growth)
                        {
                            plants.push(plant);
                        }
                        // A stem grows through the understorey. Vary its
                        // bearing independently without moving either root.
                        if bunch
                            && long_stem
                            && let Some(plant) = library.place(stem, point, normal, tall, colour, Cut::Rough)
                        {
                            plants.push(plant);
                        } else if fine
                            && let Some(plant) = library.place(stem, point, normal, tall, colour, Cut::Fringe)
                        {
                            plants.push(plant);
                        }
                    }
                }
            }
        }
        plants
    }
}

impl Library {
    fn place(&self, id: u32, at: Vec3, n: Vec3, height: f32, tint: Vec3, growth: Cut) -> Option<Plant> {
        let random = |seed| unit_f32(mix32(id ^ seed));
        let rank = rank(id);
        let q = 1.0 - rank;
        let q2 = q * q;
        let q4 = q2 * q2;
        let (choices, end, stretch, pigment) = match growth {
            Cut::Mown => (&self.turf, 12.0 - 6.0 * rank, 1.0, Vec3::ONE),
            Cut::Rough => (&self.rough, rough_end(rank), 1.0, Vec3::ONE),
            Cut::Fringe => (
                &self.fringe,
                26.0 + (FRINGE - 26.0) * q,
                0.8 + 0.5 * random(67),
                Vec3::new(1.27, 1.06, 0.82),
            ),
            // The turf prototype has fine, numerous young shoots. Let them
            // grow to 6–9 cm under the coarser, widely spaced seed heads.
            Cut::Understorey => (
                &self.turf,
                5.7 + 4.6 * q2 + 4.7 * q4 * q4,
                1.78 + 1.06 * random(59),
                Vec3::new(1.04, 0.86, 0.75),
            ),
        };
        if choices.is_empty() {
            return None;
        }
        let prototype = choices[mix32(id ^ 37) as usize % choices.len()];
        let angle = random(23) * std::f32::consts::TAU;
        let tangent = n.cross(Vec3::Z).normalize_or(Vec3::X);
        let width = 0.92 + 0.21 * random(61);
        let length = height * stretch * (0.86 + 0.29 * random(73));
        let x = (cos(angle) * tangent + sin(angle) * tangent.cross(n)) * width;
        let y = n * length;
        let z = x.cross(n);
        let tone = tint * pigment * (0.87 + 0.24 * random(19));
        let raw = InstanceRaw {
            rows: [[x.x, y.x, z.x, at.x], [x.y, y.y, z.y, at.y], [x.z, y.z, z.z, at.z]],
            tint: [tone.x, tone.y, tone.z, 0.0],
            anchor: at
                .extend(length * self.prototypes[prototype].height.max(0.05))
                .to_array(),
            detail: [rank, end],
        };
        Some(Plant {
            prototype,
            scale: width.max(length),
            raw,
        })
    }
}

// Cover each chord with overlapping squares, then clip them to its exact
// horizontal footprint. The nearest sample is at most half a radius away.
// Sorting fixes emission order where the two legs overlap or double back.
// The returned value bounds the squared distance of every root from below.
fn film_cells(rail: FilmRail, reach: f32, spare: usize) -> Vec<(Key, f32)> {
    let [a, b, c] = rail.0.map(|p| Vec2::new(p.x, p.z));
    let mut cells = BTreeMap::new();
    let rings = (1.5 * reach / CELL).ceil() as i32;
    let half_diagonal = std::f32::consts::FRAC_1_SQRT_2 * CELL;
    for (start, end) in [(a, b), (b, c)] {
        let delta = end - start;
        let steps = (delta.length() / reach).ceil().max(1.0) as usize;
        // Even one slot per cell would exceed the placement budget.
        if steps > spare {
            return Vec::new();
        }
        let inv = delta.length_squared().max(1e-12).recip();
        for i in 0..=steps {
            let centre = ((start + delta * (i as f32 / steps as f32)) / CELL).floor().as_ivec2();
            for z in centre.y.saturating_sub(rings)..=centre.y.saturating_add(rings) {
                for x in centre.x.saturating_sub(rings)..=centre.x.saturating_add(rings) {
                    let p = (Vec2::new(x as f32, z as f32) + Vec2::splat(0.5)) * CELL;
                    let relative = p - start;
                    let t = (relative.dot(delta) * inv).clamp(0.0, 1.0);
                    let distance = ((relative - t * delta).length() - half_diagonal).max(0.0);
                    if distance <= reach {
                        let d = cells.entry((z, x)).or_insert(f32::INFINITY);
                        *d = d.min(distance * distance);
                        if cells.len() > spare {
                            return Vec::new();
                        }
                    }
                }
            }
        }
    }
    cells.into_iter().map(|((z, x), d)| ((x, z), d)).collect()
}

impl Grass {
    /// Keep a terrain's index as long as the renderer keeps the same
    /// geometry. Releasing a landscape frees its cells before the next upload.
    pub fn retain(&mut self, wanted: impl Fn(usize) -> bool) {
        self.fields.retain(|field| wanted(Arc::as_ptr(&field.ground) as usize));
    }

    pub fn configure<'a>(
        &mut self,
        draws: &[MeshDraw],
        mesh: impl Fn(usize) -> (&'a Arc<Geometry>, f32),
        spare: usize,
    ) {
        let mut previous = std::mem::take(self);
        let mut ground = Vec::new();
        for (index, draw) in draws.iter().enumerate() {
            let (geo, radius) = mesh(draw.mesh);
            if draw.grass_end > 0.0 {
                let height = blade_height(geo);
                // Leave millimetre stubble on its authored tee or green.
                if height < 0.026 {
                    continue;
                }
                let lib = &mut self.library;
                // Only the renderer's own clump starts without placements.
                let choices = if draw.instances.is_empty() {
                    &mut lib.fringe
                } else if height < 0.07 {
                    &mut lib.turf
                } else {
                    &mut lib.rough
                };
                choices.push(lib.prototypes.len());
                lib.prototypes.push(Prototype {
                    draw: index,
                    height,
                    radius,
                    instances: draw.instances.len(),
                    chunks: draw.chunks.len(),
                    roots: draw.roots.len(),
                });
            } else if let [one] = draw.instances.as_slice()
                && one.rows == [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]
                && (geo.points().has("turf_density")
                    || geo.points().has("rough_density")
                    || geo.points().has("rough_fill"))
            {
                ground.push(geo.clone());
            }
        }
        if ground.is_empty() || self.library.prototypes.is_empty() {
            return;
        }
        // Leave the smaller window and its full density to a mown lawn.
        // Even if every root grows, both tiers fit the instance budget.
        self.reach = if !self.library.fringe.is_empty() {
            FRINGE
        } else if !self.library.rough.is_empty() && ground.iter().any(|g| g.points().has("rough_density")) {
            REACH
        } else {
            INNER
        };
        // Charge the full window for tall stems and just the inner
        // window for their understorey. Never vary density with motion.
        self.spare = spare;
        self.tall = ground
            .iter()
            .filter(|g| {
                g.points().has("rough_density") || (g.points().has("rough_fill") && !self.library.fringe.is_empty())
            })
            .count();
        let rings = ((self.reach + MAX_MARGIN) / CELL).ceil() as usize;
        let pad = rings as f32 * CELL - self.reach + 0.5 * 3.0_f32.sqrt() * CELL;
        let inner = (((INNER + pad) / CELL + 0.5).floor() as usize).min(rings);
        let layers = ground.len() * (2 * inner + 1).pow(2) + self.tall * (2 * rings + 1).pow(2);
        self.per_cell = (spare / layers).min(SLOTS);
        if spare == 0 {
            return;
        }
        for geo in ground {
            if let Some(i) = previous.fields.iter().position(|f| Arc::ptr_eq(&f.ground, &geo)) {
                let mut field = previous.fields.swap_remove(i);
                // Prototype order, size or budget may have changed.
                field.cells.clear();
                self.fields.push(field);
            } else {
                self.fields.push(Field::new(geo));
            }
        }
    }

    pub fn update(&mut self, draws: &mut [MeshDraw], eye: Vec3, margin: f32, film: Option<FilmRail>) {
        let scale = if film.is_some() { FILM } else { 1.0 };
        if film.is_some() && self.film == film {
            return;
        }
        if self.film != film {
            self.film = film;
            self.window = None;
            for field in &mut self.fields {
                field.cells.clear();
            }
            // InstanceRaw retains the exact original endpoint. The active
            // distance in places is also packed for every GPU pass by cull.
            // Include authored grass even on terrain without streamed turf.
            for draw in draws.iter_mut().filter(|d| d.grass_end > 0.0) {
                let mut end = 0.0f32;
                for (raw, place) in draw.instances.iter().zip(&mut draw.places) {
                    place[3] = raw.detail[1] * scale;
                    end = end.max(place[3]);
                }
                if end > 0.0 {
                    draw.grass_end = end;
                }
            }
        }
        if self.fields.is_empty() {
            return;
        }
        let centre = (eye / CELL).floor();
        let reach = self.reach * scale;
        let rings = ((reach + margin.clamp(0.0, MAX_MARGIN)) / CELL).ceil() as i32;
        let window = (centre.as_ivec3().to_array(), rings);
        if self.window.replace(window) == Some(window) {
            return;
        }
        let snap = (centre + Vec3::splat(0.5)) * CELL;
        // The whole take gets one density. Reserve an extra layer only
        // for the inner corridor where the shorter plants can survive.
        let (cells, pad, per_cell) = if let Some(rail) = film {
            let cells = film_cells(rail, reach, self.spare);
            let inner_reach = INNER * scale;
            let inner = cells.iter().filter(|(_, d)| *d <= inner_reach * inner_reach).count();
            let layers = self.fields.len() * inner + self.tall * cells.len();
            (cells, 0.0, (self.spare / layers.max(1)).min(SLOTS))
        } else {
            // The eye can be half the cell diagonal from its snapped centre.
            let pad = rings as f32 * CELL - reach + 0.5 * 3.0_f32.sqrt() * CELL;
            let mut cells = Vec::with_capacity((2 * rings + 1).pow(2) as usize);
            for z in -rings..=rings {
                for x in -rings..=rings {
                    let cell = (window.0[0].saturating_add(x), window.0[2].saturating_add(z));
                    let offset = (Vec2::new(x as f32, z as f32).abs() - Vec2::splat(0.5)).max(Vec2::ZERO) * CELL;
                    cells.push((cell, offset.length_squared()));
                }
            }
            (cells, pad, self.per_cell)
        };
        let templates = &self.library.prototypes;
        for p in templates {
            let draw = &mut draws[p.draw];
            draw.instances.truncate(p.instances);
            draw.places.truncate(p.instances);
            draw.chunks.truncate(p.chunks);
            draw.roots.truncate(p.roots);
            let range = if p.instances == 0 {
                FRINGE
            } else if p.height < 0.07 {
                INNER
            } else {
                REACH
            };
            draw.grass_end = draw.grass_end.max(range * scale);
        }
        let mut spans = vec![(0, Aabb::EMPTY, 0.0f32); templates.len()];
        for field in &mut self.fields {
            let mut next = HashMap::with_capacity(field.cells.len());
            for &(cell, horizontal) in &cells {
                let bounds = field
                    .bins
                    .get(&cell)
                    .map_or(field.large.bounds, |b| b.bounds.union(&field.large.bounds));
                if bounds.is_empty() {
                    continue;
                }
                // A single polygon can span many cells. Intersect the
                // terrain's vertical range with this cell's footprint.
                let dy = if let Some(rail) = film {
                    let [a, b, c] = rail.0.map(|v| v.y);
                    (a.min(b).min(c) - bounds.max.y)
                        .max(bounds.min.y - a.max(b).max(c))
                        .max(0.0)
                } else {
                    snap.y - snap.y.clamp(bounds.min.y, bounds.max.y)
                };
                let distance2 = horizontal + dy * dy;
                if distance2 > (reach + pad) * (reach + pad) {
                    continue;
                }
                let distant = distance2 > (INNER * scale + pad) * (INNER * scale + pad);
                let cached = field
                    .cells
                    .remove(&cell)
                    .filter(|c| c.distant == distant)
                    .unwrap_or_else(|| Cell {
                        distant,
                        plants: field.plant(cell, &self.library, per_cell, distant),
                    });
                if cached.plants.is_empty() {
                    if film.is_none() {
                        next.insert(cell, cached);
                    }
                    continue;
                }
                for (span, p) in spans.iter_mut().zip(templates) {
                    *span = (draws[p.draw].instances.len(), Aabb::EMPTY, 0.0);
                }
                for plant in &cached.plants {
                    let raw = &plant.raw;
                    let at = Vec3::new(raw.rows[0][3], raw.rows[1][3], raw.rows[2][3]);
                    let end = raw.detail[1] * scale;
                    if film.map_or_else(
                        || at.distance_squared(snap) > (end + pad) * (end + pad),
                        |rail| rail.distance(at) > end,
                    ) {
                        continue;
                    }
                    let proto = &templates[plant.prototype];
                    let draw = &mut draws[proto.draw];
                    draw.instances.push(*raw);
                    draw.places.push(at.extend(end).to_array());
                    let (_, bounds, scale) = &mut spans[plant.prototype];
                    bounds.add(at);
                    *scale = scale.max(plant.scale);
                }
                for (&(first, bounds, scale), p) in spans.iter().zip(templates) {
                    let draw = &mut draws[p.draw];
                    let count = draw.instances.len() - first;
                    if count == 0 {
                        continue;
                    }
                    let radius = p.radius * scale;
                    let reach = radius + p.height * scale;
                    draw.roots.push(draw.chunks.len() as u32);
                    draw.chunks.push(Chunk {
                        first: first as u32,
                        count: count as u32,
                        sphere: bounds.centre().extend(0.5 * bounds.size().length() + reach),
                        instance_radius: radius,
                        instance_reach: reach,
                        thin: 0.0,
                        ranks: [0.0, 1.0],
                        children: 0..0,
                    });
                }
                if film.is_none() {
                    next.insert(cell, cached);
                }
            }
            field.cells = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> Library {
        Library {
            prototypes: [0.04, 0.12]
                .map(|height| Prototype {
                    draw: 0,
                    height,
                    radius: 0.3,
                    instances: 0,
                    chunks: 0,
                    roots: 0,
                })
                .into(),
            turf: vec![0],
            rough: vec![1],
            fringe: vec![],
        }
    }

    fn plot(layer: &str, density: f32, height: f32) -> Field {
        // A polygon spanning more than the full camera window.
        let mut geo = Geometry::from_points(vec![
            Vec3::new(-100.0, 0.0, -100.0),
            Vec3::new(-100.0, 0.0, 100.0),
            Vec3::new(100.0, 0.0, 100.0),
            Vec3::new(100.0, 0.0, -100.0),
        ]);
        geo.add_polygon(&[0, 1, 2, 3]);
        geo.points_mut().set(layer, vec![density; 4]).unwrap();
        geo.points_mut().set("turf_height", vec![height; 4]).unwrap();
        Field::new(Arc::new(geo))
    }

    #[test]
    fn film_tiles_follow_both_chords_on_either_side_of_zero() {
        let shots = [
            Vec3::new(-81.5, 2.0, 2.0),
            Vec3::new(-7.0, 10.0, 66.5),
            Vec3::new(113.5, -3.0, -70.0),
        ]
        .map(|position| wurld_core::Camera {
            position,
            ..Default::default()
        });
        let rail = FilmRail::new(&shots).unwrap();
        let reach = INNER * FILM;
        let tiles = film_cells(rail, reach, 1_000_000);
        assert!(tiles.windows(2).all(|t| {
            let ((x, z), _) = t[0];
            let ((u, v), _) = t[1];
            (z, x) < (v, u)
        }));
        let tiles = tiles.into_iter().collect::<BTreeMap<_, _>>();
        for pair in shots.windows(2) {
            for i in 0..=72 {
                let eye = pair[0].position.lerp(pair[1].position, i as f32 / 72.0);
                for x in -7..=7 {
                    for z in -7..=7 {
                        let root = eye + Vec3::new(x as f32, 0.0, z as f32) * (reach / 7.0);
                        let distance = rail.distance(root);
                        if distance < reach {
                            assert!(tiles[&key(root)] <= distance * distance + 1e-3);
                        }
                    }
                }
            }
        }
        assert!(film_cells(rail, reach, 4).is_empty());
        let fixed = FilmRail::new(&shots[..1]).unwrap();
        assert!(film_cells(fixed, reach, 1000).contains(&(key(shots[0].position), 0.0)));
    }

    #[test]
    fn the_fine_clump_requires_a_mask_and_reuses_the_rough_material() {
        let mut blade = Geometry::from_points(vec![-0.01 * Vec3::X, 0.01 * Vec3::X, 0.12 * Vec3::Y]);
        blade.add_polygon(&[0, 1, 2]);
        blade
            .materials
            .insert("hay".into(), Arc::new(wurld_core::Material::default()));
        blade.prims_mut().set_constant_str(names::MATERIAL, "hay");
        blade
            .points_mut()
            .set(names::CD, vec![Vec3::new(0.18, 0.14, 0.05); 3])
            .unwrap();
        blade
            .attribs_mut(wurld_core::AttribClass::Detail)
            .set("grass_blade_points", vec![3i32])
            .unwrap();
        let mut meshes = vec![Arc::new(blade), plot("rough_density", 1.0, 1.0).ground];
        assert!(fringe_source(&meshes).is_none());
        meshes.push(plot("rough_fill", 1.0, 1.0).ground);
        let g = fringe_mesh(fringe_source(&meshes).unwrap());
        assert!(Arc::ptr_eq(&g.materials["hay"], &meshes[0].materials["hay"]));
        assert_eq!((g.num_points(), g.num_prims()), (60, 20));
        assert!((0.1..0.14).contains(&blade_height(&g)));
        assert!(
            g.points()
                .get::<Vec3>(names::CD)
                .unwrap()
                .iter()
                .all(|v| v.x > v.y && v.y > v.z)
        );
        for leaf in g.positions().as_chunks::<3>().0 {
            assert_eq!((leaf[0].y, leaf[1].y), (0.0, 0.0));
            assert!(leaf[2].y > 0.0 && leaf[0] != leaf[1]);
        }
    }

    #[test]
    fn fine_blades_keep_their_roots_colour_and_lifetime_through_the_outer_window() {
        let lib = Library {
            fringe: vec![1],
            ..library()
        };
        let mut field = plot("rough_fill", 1.0, 1.0);
        for wild in [0.0f32, 0.46, 1.0] {
            Arc::make_mut(&mut field.ground)
                .points_mut()
                .set("rough_density", vec![wild; 4])
                .unwrap();
            for budget in [71, SLOTS] {
                let near = field.plant((1, -1), &lib, budget, false);
                assert!(near.len() <= 2 * budget);
                let far = field.plant((1, -1), &lib, budget, true);
                assert_eq!(
                    far,
                    near.into_iter().filter(|p| p.raw.detail[1] > INNER).collect::<Vec<_>>()
                );
                assert!(far.iter().any(|p| p.raw.detail[1] > 42.0));
                assert!(far.iter().all(|p| p.raw.detail[1] <= FRINGE));
            }
        }
        for (layer, value) in [("rough_fill", 0.0), ("turf_density", 1.0)] {
            assert!(plot(layer, value, 1.0).plant((0, 0), &lib, SLOTS, true).is_empty());
        }
    }

    #[test]
    fn the_outer_cache_keeps_exactly_the_same_long_stems() {
        let field = plot("rough_density", 1.0, 1.0);
        let lib = library();
        for cell in [(-2, 0), (0, 0), (1, -5)] {
            for budget in [19, SLOTS] {
                let near = field.plant(cell, &lib, budget, false);
                let far = field.plant(cell, &lib, budget, true);
                let stems: Vec<_> = near.into_iter().filter(|p| p.raw.detail[1] > INNER).collect();
                assert_eq!(far, stems);
                assert!(far.iter().all(|p| p.prototype == 1));
            }
        }
        assert!(
            field
                .plant((0, 0), &lib, SLOTS, true)
                .iter()
                .any(|p| p.raw.detail[1] > 21.0)
        );
        assert!(plot("rough_fill", 1.0, 1.0).plant((0, 0), &lib, SLOTS, true).is_empty());
    }

    #[test]
    fn extended_stalk_range_limits_total_visible_area() {
        assert_eq!(rough_end(0.0), REACH);
        let mut area = 0.0;
        for i in 0..1024 {
            let end = rough_end(i as f32 / 1024.0);
            assert!((9.5..=REACH).contains(&end));
            area += end * end;
        }
        // Previous uniform 10–15 m distribution averaged 158.33 m²
        // before the common factor of pi. Keep growth below 15%.
        assert!(area / 1024.0 <= 182.0);
    }

    #[test]
    fn only_enabled_surfaces_grow_and_the_mask_can_stop_growth() {
        let lib = library();
        for (name, density, height) in [
            ("unknown", 1.0, 1.0),
            ("turf_density", 0.0, 1.0),
            ("rough_density", 1.0, 0.0),
        ] {
            assert!(plot(name, density, height).plant((0, 0), &lib, SLOTS, false).is_empty());
        }
        let rough = plot("rough_density", 1.0, 1.0).plant((0, 0), &lib, SLOTS, false);
        assert!(rough.len() > SLOTS && rough.len() < SLOTS * 2);
        assert!(rough.iter().any(|p| p.prototype == 1));
        assert!(rough.iter().any(|p| p.prototype == 0));
        let fill = plot("rough_fill", 1.0, 1.0).plant((0, 0), &lib, SLOTS, false);
        assert_eq!(fill.len(), SLOTS);
        assert!(fill.iter().all(|p| p.prototype == 0 && p.raw.anchor[3] > 0.075));
        assert!(fill.iter().all(|p| rough.contains(p)));
        let taller = plot("rough_density", 1.0, 2.0).plant((0, 0), &lib, SLOTS, false);
        assert_eq!(rough.len(), taller.len());
        for (a, b) in rough.iter().zip(&taller) {
            assert_eq!(a.raw.anchor[..3], b.raw.anchor[..3]);
            assert_eq!(a.raw.anchor[3] * 2.0, b.raw.anchor[3]);
        }
    }

    #[test]
    fn neighbouring_cells_share_no_roots_and_tight_budgets_only_remove_plants() {
        let field = plot("turf_density", 1.0, 1.0);
        assert!(field.bins.is_empty());
        let lib = library();
        let a = field.plant((-1, 0), &lib, SLOTS, false);
        let b = field.plant((0, 0), &lib, SLOTS, false);
        assert_eq!((a.len(), b.len()), (SLOTS, SLOTS));
        assert!(a.iter().all(|p| p.raw.anchor[0] < 0.0));
        assert!(b.iter().all(|p| p.raw.anchor[0] >= 0.0));
        let sparse = field.plant((-1, 0), &lib, 41, false);
        assert_eq!(sparse.len(), 41);
        assert!(sparse.iter().all(|p| a.contains(p)));
    }

    #[test]
    fn a_blended_cut_retains_one_lower_layer_across_both_triangles() {
        let mut ground = Geometry::from_points(vec![
            Vec3::ZERO,
            Vec3::Z * CELL,
            (Vec3::X + Vec3::Z) * CELL,
            Vec3::X * CELL,
        ]);
        ground.add_polygon(&[0, 1, 2]);
        ground.add_polygon(&[0, 2, 3]);
        let points = ground.points_mut();
        points.set("turf_density", vec![1.0f32, 1.0, 0.0, 0.0]).unwrap();
        points.set("rough_density", vec![0.0f32, 0.0, 1.0, 1.0]).unwrap();
        let field = Field::new(Arc::new(ground));
        let lib = library();
        let all = field.plant((0, 0), &lib, SLOTS, false);
        let mut shoots = all.iter().filter(|p| p.prototype == 0);
        assert_eq!(shoots.clone().count(), SLOTS);
        assert!(shoots.clone().any(|p| p.raw.anchor[3] > 0.075));
        assert!(shoots.any(|p| p.raw.anchor[3] < 0.075));
        // Every stalk is rooted within that lower layer, and a smaller
        // budget leaves the surviving pairs together.
        let reduced = field.plant((0, 0), &lib, 53, false);
        assert!((53..=106).contains(&reduced.len()));
        assert!(reduced.iter().all(|p| all.contains(p)));
        for stem in reduced.iter().filter(|p| p.prototype == 1) {
            assert!(
                reduced
                    .iter()
                    .any(|p| p.prototype == 0 && p.raw.anchor[..3] == stem.raw.anchor[..3])
            );
        }
    }
}
