//! Instancing resolved for drawing, within a budget.
//!
//! [`Geometry::flatten`] lists every placement of every mesh, which for a
//! forest (trees × leaves) can be tens of millions of entries: more than a
//! realtime frame can draw and, in a browser, more than fits in memory. This
//! module flattens to at most `budget` placements. Meshes placed a few times
//! are kept whole; the ones placed most often share what is left evenly and
//! are thinned at random. A thinned placement is enlarged so that the mesh
//! covers the same area in total: half the leaves, each twice the area.
//!
//! A plant that a place has several of, with leaves that are plain meshes, is not taken apart:
//! it is one placement (see [`Plant`]), and its leaves are only listed where it is near.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use wurld_core::{AttribClass, FlatInstance, Geometry, Mat4, PrimKind, Vec3, names};

/// A tree or a bush placed as a whole. Places have the same tree in several poses of the wind;
/// they are one plant, and an instance's `id` is the number of its pose.
#[derive(Clone, Debug)]
pub struct Plant {
    pub poses: Vec<Pose>,
    /// The mesh of each of its instance prototypes.
    pub sprays: Vec<u32>,
}

/// A plant as it stands in one gust.
#[derive(Clone, Debug)]
pub struct Pose {
    pub geometry: Arc<Geometry>,
    /// The mesh of its wood, if it has any.
    pub wood: Option<u32>,
}

/// What two poses of one plant have in common: the same leaves on as much wood.
fn stature(geo: &Geometry) -> u64 {
    let mut hasher = wurld_core::StableHasher::new();
    for n in [geo.num_points(), geo.num_prims(), geo.instances.len()] {
        hasher.bytes(&(n as u64).to_le_bytes());
    }
    for prototype in geo.instances.prototypes() {
        hasher.bytes(&(Arc::as_ptr(prototype) as u64).to_le_bytes());
    }
    for id in geo.instances.prototype_ids() {
        hasher.bytes(&id.to_le_bytes());
    }
    hasher.finish()
}

/// A scene's meshes and where they go, thinned to a budget.
#[derive(Clone, Debug, Default)]
pub struct Flat {
    pub meshes: Vec<Arc<Geometry>>,
    /// Plants placed whole: an instance whose `mesh` is `meshes.len() + n` is plant `n`.
    pub plants: Vec<Plant>,
    pub instances: Vec<FlatInstance>,
    /// For each instance, the plant it is part of: where the plant stands (xyz) and its
    /// height (w). 0 for what is not part of a plant; the wind moves the rest.
    pub anchors: Vec<[f32; 4]>,
    /// Placements in the scene before thinning.
    pub placed: u64,
}

/// A thinned placement grows by at most this factor.
const MAX_GROWTH: f32 = 4.0;

/// The largest per-mesh count `cap` for which `Σ min(count, cap) <= budget`.
fn water_fill(counts: &[u64], budget: u64) -> u64 {
    if counts.iter().fold(0u64, |s, c| s.saturating_add(*c)) <= budget {
        return u64::MAX;
    }
    let mut sorted = counts.to_vec();
    sorted.sort_unstable();
    let mut left = budget;
    for (i, count) in sorted.iter().enumerate() {
        let share = left / (sorted.len() - i) as u64;
        if *count > share {
            return share;
        }
        left -= count;
    }
    u64::MAX
}

pub(crate) fn mix(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// A plant is placed whole if a place has at least this many of it, and it at least so many
/// leaves.
const PLANT_USES: u64 = 3;
const PLANT_LEAVES: usize = 32;

/// Whether a geometry is triangles alone: no curves, which are drawn as ribbons, and no
/// particles.
fn solid(geo: &Geometry) -> bool {
    geo.num_points() > 0
        && geo.num_prims() > 0
        && !geo.points().has(names::PSCALE)
        && (0..geo.num_prims()).all(|p| geo.prim_kind(p) == PrimKind::Polygon)
}

/// How often each mesh is placed on its own, and each plant whole.
#[derive(Default)]
struct Count {
    meshes: HashMap<*const Geometry, u64>,
    plants: Vec<(Arc<Geometry>, u64)>,
    whole: HashMap<*const Geometry, Option<usize>>,
}

impl Count {
    /// The number of a geometry that can be placed whole.
    fn plant(&mut self, geo: &Arc<Geometry>) -> Option<usize> {
        if let Some(plant) = self.whole.get(&Arc::as_ptr(geo)) {
            return *plant;
        }
        let whole = sways(geo)
            && geo.instances.len() >= PLANT_LEAVES
            && (geo.num_points() == 0 || solid(geo))
            && geo
                .instances
                .prototypes()
                .iter()
                .all(|p| p.instances.is_empty() && solid(p));
        let plant = whole.then(|| {
            self.plants.push((geo.clone(), 0));
            self.plants.len() - 1
        });
        self.whole.insert(Arc::as_ptr(geo), plant);
        plant
    }

    fn visit(&mut self, geo: &Arc<Geometry>, uses: u64, split: &HashSet<*const Geometry>) {
        if !split.contains(&Arc::as_ptr(geo))
            && let Some(plant) = self.plant(geo)
        {
            self.plants[plant].1 = self.plants[plant].1.saturating_add(uses);
            return;
        }
        if geo.num_points() > 0 {
            let count = self.meshes.entry(Arc::as_ptr(geo)).or_default();
            *count = count.saturating_add(uses);
        }
        let mut each = vec![0u64; geo.instances.prototypes().len()];
        for id in geo.instances.prototype_ids() {
            each[*id as usize] += 1;
        }
        for (prototype, n) in geo.instances.prototypes().iter().zip(each) {
            if n > 0 {
                self.visit(prototype, uses.saturating_mul(n), split);
            }
        }
    }
}

struct Walk<'a> {
    index: &'a HashMap<*const Geometry, u32>,
    /// The mesh and pose numbers of plants placed whole.
    whole: &'a HashMap<*const Geometry, (u32, i32)>,
    /// Per mesh: placements are kept when their hash is below this.
    keep: &'a [u32],
    /// Per mesh: how much a kept placement grows.
    growth: &'a [f32],
    out: Vec<FlatInstance>,
    anchors: Vec<[f32; 4]>,
    /// Per geometry: its height if the wind moves it.
    plants: HashMap<*const Geometry, f32>,
}

/// Whether wind moves this geometry itself: a grown tree's rig, or weights on a herb.
fn sways(geo: &Geometry) -> bool {
    geo.attribs(AttribClass::Detail).has("wind_joints") || geo.points().has("flex") || geo.instances.attribs.has("flex")
}

impl Walk<'_> {
    /// The height of a plant, or 0 for anything else. A plant is the outermost geometry
    /// that sways: a trunk with its sprays, a tussock with its blades.
    fn plant(&mut self, geo: &Arc<Geometry>) -> f32 {
        let key = Arc::as_ptr(geo);
        if let Some(height) = self.plants.get(&key) {
            return *height;
        }
        let height = if sways(geo) {
            let bounds = geo.bounds();
            if bounds.is_empty() { 0.0 } else { bounds.max.y.max(0.05) }
        } else {
            0.0
        };
        self.plants.insert(key, height);
        height
    }

    #[allow(clippy::too_many_arguments)]
    fn visit(
        &mut self,
        geo: &Arc<Geometry>,
        transform: Mat4,
        tint: Vec3,
        id: i32,
        seed: u32,
        grow: f32,
        mut anchor: [f32; 4],
    ) {
        if anchor[3] == 0.0 {
            let height = self.plant(geo);
            if height > 0.0 {
                let base = transform.transform_point3(Vec3::ZERO);
                let scale = transform.transform_vector3(Vec3::Y).length();
                anchor = [base.x, base.y, base.z, height * scale];
            }
        }
        if let Some(&(mesh, pose)) = self.whole.get(&Arc::as_ptr(geo)) {
            self.out.push(FlatInstance {
                mesh,
                transform,
                tint,
                id: pose,
            });
            self.anchors.push(anchor);
            return;
        }
        if geo.num_points() > 0 {
            let mesh = self.index[&Arc::as_ptr(geo)];
            let transform = if grow > 1.0 {
                transform * Mat4::from_scale(Vec3::splat(grow))
            } else {
                transform
            };
            self.out.push(FlatInstance {
                mesh,
                transform,
                tint,
                id,
            });
            self.anchors.push(anchor);
        }
        let instances = &geo.instances;
        if instances.is_empty() {
            return;
        }
        let tints = instances.attribs.get::<Vec3>(names::CD);
        let ids = instances.attribs.get::<i32>(names::ID);
        let prototypes = instances.prototypes();
        // A prototype that is a plain mesh can be thinned before any arithmetic.
        let leaves: Vec<Option<u32>> = prototypes
            .iter()
            .map(|p| (p.instances.is_empty() && p.num_points() > 0).then(|| self.index[&Arc::as_ptr(p)]))
            .collect();
        let transforms = instances.transforms();
        for (i, prototype) in instances.prototype_ids().iter().enumerate() {
            let hash = mix(seed ^ (i as u32).wrapping_mul(0x9e37_79b9));
            let mut grow = 1.0;
            if let Some(mesh) = leaves[*prototype as usize] {
                let keep = self.keep[mesh as usize];
                if keep != u32::MAX {
                    if hash >= keep {
                        continue;
                    }
                    grow = self.growth[mesh as usize];
                }
            }
            self.visit(
                &prototypes[*prototype as usize],
                transform * transforms[i],
                tints.map_or(tint, |t| tint * t[i]),
                ids.map_or(id, |ids| ids[i]),
                hash,
                grow,
                anchor,
            );
        }
    }
}

/// Flattens `root` to at most about `budget` placements. The result is the
/// same every time for the same scene and budget.
pub fn flatten(root: &Arc<Geometry>, budget: usize) -> Flat {
    let census = root.census();
    // Plants that a place has only one or two of are taken apart like everything else.
    let mut split = HashSet::from([Arc::as_ptr(root)]);
    let mut count = Count::default();
    count.visit(root, 1, &split);
    let mut uses: HashMap<u64, u64> = HashMap::new();
    for (geo, n) in &count.plants {
        *uses.entry(stature(geo)).or_default() += n;
    }
    let few = count.plants.iter().filter(|(geo, _)| uses[&stature(geo)] < PLANT_USES);
    let rare: Vec<*const Geometry> = few.map(|(geo, _)| Arc::as_ptr(geo)).collect();
    if !rare.is_empty() {
        split.extend(rare);
        count = Count::default();
        count.visit(root, 1, &split);
    }
    let counts: Vec<u64> = census
        .meshes
        .iter()
        .map(|(mesh, _)| count.meshes.get(&Arc::as_ptr(mesh)).copied().unwrap_or(0))
        .collect();
    let cap = water_fill(&counts, budget.max(1) as u64);
    let mut index = HashMap::new();
    let mut keep = Vec::with_capacity(counts.len());
    let mut growth = Vec::with_capacity(counts.len());
    for (i, (mesh, count)) in census.meshes.iter().enumerate() {
        index.insert(Arc::as_ptr(mesh), i as u32);
        if *count <= cap {
            keep.push(u32::MAX);
            growth.push(1.0);
        } else {
            let fraction = cap as f64 / *count as f64;
            keep.push((fraction * u32::MAX as f64) as u32);
            growth.push(((1.0 / fraction).sqrt() as f32).min(MAX_GROWTH));
        }
    }
    let mut plants: Vec<Plant> = Vec::new();
    let mut whole = HashMap::new();
    let mut by_stature: HashMap<u64, usize> = HashMap::new();
    for (geo, _) in &count.plants {
        let plant = *by_stature.entry(stature(geo)).or_insert_with(|| {
            plants.push(Plant {
                poses: Vec::new(),
                sprays: geo
                    .instances
                    .prototypes()
                    .iter()
                    .map(|p| index[&Arc::as_ptr(p)])
                    .collect(),
            });
            plants.len() - 1
        });
        let poses = &mut plants[plant].poses;
        whole.insert(Arc::as_ptr(geo), ((counts.len() + plant) as u32, poses.len() as i32));
        poses.push(Pose {
            geometry: geo.clone(),
            wood: (geo.num_points() > 0).then(|| index[&Arc::as_ptr(geo)]),
        });
    }
    let placed = census.meshes.iter().fold(0, |s: u64, (_, c)| s.saturating_add(*c));
    let kept: u64 = counts.iter().map(|c| (*c).min(cap)).sum();
    let mut walk = Walk {
        index: &index,
        whole: &whole,
        keep: &keep,
        growth: &growth,
        out: Vec::with_capacity(kept as usize + kept as usize / 64 + 16),
        anchors: Vec::with_capacity(kept as usize + kept as usize / 64 + 16),
        plants: HashMap::new(),
    };
    // The root is the whole place, never one plant.
    walk.plants.insert(Arc::as_ptr(root), 0.0);
    walk.visit(root, Mat4::IDENTITY, Vec3::ONE, -1, 0x5eed, 1.0, [0.0; 4]);
    Flat {
        meshes: census.meshes.into_iter().map(|(mesh, _)| mesh).collect(),
        plants,
        instances: walk.out,
        anchors: walk.anchors,
        placed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(size: f32) -> Geometry {
        let mut geo = Geometry::new();
        let first = geo.add_points([
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, size),
            Vec3::new(size, 0.0, size),
            Vec3::new(size, 0.0, 0.0),
        ]);
        geo.add_polygon(&[first, first + 1, first + 2, first + 3]);
        geo
    }

    fn forest(trees: usize, leaves: usize) -> Arc<Geometry> {
        let leaf = Arc::new(quad(0.1));
        let mut tree = quad(1.0);
        let id = tree.instances.add_prototype(leaf);
        tree.instances
            .extend((0..leaves).map(|i| (id, Mat4::from_translation(Vec3::Y * i as f32))));
        let mut forest = quad(100.0);
        let id = forest.instances.add_prototype(Arc::new(tree));
        forest
            .instances
            .extend((0..trees).map(|i| (id, Mat4::from_translation(Vec3::X * i as f32))));
        Arc::new(forest)
    }

    #[test]
    fn within_budget_nothing_changes() {
        let root = forest(20, 30);
        let flat = flatten(&root, 10_000);
        let whole = root.flatten();
        assert_eq!(flat.placed, whole.instances.len() as u64);
        assert_eq!(flat.instances.len(), whole.instances.len());
        let mut a: Vec<[i32; 3]> = flat
            .instances
            .iter()
            .map(|i| i.transform.w_axis.truncate().as_ivec3().to_array())
            .collect();
        let mut b: Vec<[i32; 3]> = whole
            .instances
            .iter()
            .map(|i| i.transform.w_axis.truncate().as_ivec3().to_array())
            .collect();
        a.sort_unstable();
        b.sort_unstable();
        assert_eq!(a, b);
    }

    #[test]
    fn over_budget_thins_only_the_commonest_mesh() {
        let root = forest(200, 500);
        let flat = flatten(&root, 5_000);
        assert_eq!(flat.placed, 1 + 200 + 100_000);
        let count = |mesh: usize| flat.instances.iter().filter(|i| i.mesh as usize == mesh).count();
        let leaf = flat.meshes.iter().position(|m| m.bounds().max.x < 0.5).unwrap();
        let tree = flat
            .meshes
            .iter()
            .position(|m| m.bounds().max.x == 1.0 && m.num_points() == 4 && !m.instances.is_empty())
            .unwrap();
        // The ground and every tree are kept; the leaves share the rest.
        assert_eq!(count(tree), 200);
        assert_eq!(flat.instances.len() - count(leaf), 201);
        let leaves = count(leaf) as f64;
        assert!((leaves - 4799.0).abs() < 4799.0 * 0.06, "{leaves}");
        // Thinned leaves grow to cover what was removed, up to the limit.
        let grown = flat.instances.iter().find(|i| i.mesh as usize == leaf).unwrap();
        assert!((grown.transform.x_axis.length() - MAX_GROWTH).abs() < 1e-4);
        // The same scene thins the same way.
        let again = flatten(&root, 5_000);
        assert_eq!(again.instances.len(), flat.instances.len());
        assert_eq!(again.instances[1234].transform, flat.instances[1234].transform);
    }

    #[test]
    fn water_filling_shares_the_budget() {
        assert_eq!(water_fill(&[1, 2, 3], 10), u64::MAX);
        assert_eq!(water_fill(&[1, 100, 100], 21), 10);
        assert_eq!(water_fill(&[5, 5, 1000], 110), 100);
        assert_eq!(water_fill(&[1000], 10), 10);
    }
}
