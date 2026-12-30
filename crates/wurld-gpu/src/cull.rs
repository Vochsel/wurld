//! What a view draws: which instances are in it, with how much detail, packed into one buffer.
//!
//! The scene keeps the instances of each mesh as a tree of chunks (see [`crate::scene::Chunk`]).
//! A view walks the trees, and copies what it wants into a buffer of its own, sorted by mesh and
//! level of detail, so a wood is a few hundred draw calls however its trees stand.

use crate::lod::{Level, PRINT_PIXELS};
use crate::scene::{FADE, InstanceRaw, MeshDraw, Patch, keep, turn};
use std::ops::Range;
use wurld_core::{Aabb, Mat4, Vec3, Vec4};

/// Instances of one mesh, all with the same detail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Run {
    pub draw: u32,
    /// 0 for the mesh itself, 1 and up for its simpler copies.
    pub level: u32,
    /// Where in the view's instances.
    pub first: u32,
    pub count: u32,
    /// An instance in this run uses a complementary tree cross-fade.
    pub fading: bool,
    /// A slice of the index buffer, or the full address space for a normal run.
    slice: [u32; 2],
    /// Cost per instance before splitting this run into the surviving patches.
    weight: usize,
}

impl Run {
    pub fn indices(&self, part: Range<u32>) -> Range<u32> {
        part.start.max(self.slice[0])..part.end.min(self.slice[1])
    }
}

/// How large an instance looks, for leaving out what is too small to see.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Lens {
    /// From the camera.
    Perspective,
    /// A parallel projection of so many pixels per metre, for shadows: nothing needs more
    /// detail there than it has in the picture.
    Parallel(f32),
}

/// The swept eye of a take. The two chords include the apex of a flight.
/// Only distance-dependent mesh choices use these points. Clipping always
/// uses the actual camera, as does the continuous turf blend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FilmRail(pub [Vec4; 3]);

impl FilmRail {
    pub fn new(path: &[wurld_core::Camera]) -> Option<Self> {
        let first = path.first()?.position;
        let mid = path[path.len() / 2].position;
        let last = path.last()?.position;
        let start = |a: Vec3, b: Vec3| a.extend(1.0 / a.distance_squared(b).max(1e-12));
        Some(Self([start(first, mid), start(mid, last), last.extend(1.0)]))
    }

    pub fn packed(rail: Option<Self>) -> [[f32; 4]; 3] {
        rail.map_or([[0.0; 4]; 3], |r| r.0.map(|v| v.to_array()))
    }

    fn distance(self, p: Vec3) -> f32 {
        let segment = |a: Vec4, b: Vec4| {
            let relative = p - a.truncate();
            let delta = b.truncate() - a.truncate();
            let t = (relative.dot(delta) * a.w).clamp(0.0, 1.0);
            (relative - delta * t).length_squared()
        };
        let [a, b, c] = self.0;
        segment(a, b).min(segment(b, c)).sqrt()
    }
}

/// What a view is culled for.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Culling {
    /// The clip volume.
    pub matrix: Mat4,
    pub lens: Lens,
    /// Where the camera is, and how many pixels a radian has there. Small things thin out by
    /// this in every view, so that a leaf that is not drawn has no shadow either.
    pub eye: Vec3,
    pub pixels: f32,
    /// Triangles to aim for by using less detail, and never to pass. 0 is no such number.
    pub budget: usize,
    pub limit: usize,
    /// The detail to start from, where 1 draws the copy of a mesh made for its size on screen,
    /// and the least to go down to for the budget.
    pub finest: f32,
    pub coarsest: f32,
    /// Cache allowances for camera travel (metres) and rotation (per metre
    /// from the camera in perspective, metres on the parallel shadow map).
    pub margin: [f32; 2],
    pub film: Option<FilmRail>,
}

impl Culling {
    fn distance(&self, p: Vec3) -> f32 {
        self.film.map_or_else(|| self.eye.distance(p), |rail| rail.distance(p))
    }

    /// Turning the camera sweeps a plane, but doesn't bring a blade
    /// of grass closer. Distance checks only need the travel allowance.
    pub fn plane_margin(&self, distance: f32) -> f32 {
        self.margin[0]
            + match self.lens {
                Lens::Perspective => self.margin[1] * distance,
                Lens::Parallel(_) => self.margin[1],
            }
    }
}

/// Below this many pixels an instance is left out, and its shadow.
const GONE: f32 = 0.6;
const GONE_SHADOW: f32 = 2.5;
// Tree canopies overlap, and even a single shadow texel contributes to a distant treeline.
const GONE_CANOPY: f32 = 1.0;
/// Two levels of a mesh are drawn as one, the finer, if that costs at most this many triangles
/// in all: about what a draw call costs.
const JOIN: usize = 3000;

/// The planes of a clip volume, pointing inwards. Planes at infinity are left out.
pub(crate) fn frustum_planes(m: &Mat4) -> Vec<Vec4> {
    let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2]
        .into_iter()
        .filter_map(|p| {
            let length = p.truncate().length();
            (length > 1e-12).then(|| p / length)
        })
        .collect()
}

/// World-space bounds against an exact view, including its subpixel jitter.
pub(crate) fn in_view(planes: &[Vec4], bounds: &Aabb) -> bool {
    let centre = bounds.centre().extend(1.0);
    let half = 0.5 * bounds.size();
    planes
        .iter()
        .all(|p| p.dot(centre) + p.truncate().abs().dot(half) >= 0.0)
}

/// A mesh as culling sees it: its instances, and the triangles of each level of detail.
#[derive(Clone, Copy)]
pub(crate) struct Stock<'a> {
    pub draw: &'a MeshDraw,
    pub levels: &'a [Level],
    pub patches: &'a [Patch],
}

impl Stock<'_> {
    fn weight(&self, level: usize) -> usize {
        match level {
            0 => self.draw.triangles as usize,
            level => self.levels[level - 1].triangles() as usize,
        }
    }

    /// The level for a size on screen. 0 is the mesh itself; of a plant, leaf by leaf.
    fn level(&self, pixels: f32) -> usize {
        self.levels.iter().take_while(|l| l.pixels >= pixels).count()
    }

    /// Reserve enough resolution to separate narrow leaflets on the
    /// densest standalone crowns. Scale by the square root of the compact
    /// triangle count because each level's budget is quadratic in size.
    /// The shadow grid already imposes its own limit.
    fn tree_detail(&self, culling: &Culling, detail: f32) -> f32 {
        if self.draw.plant.is_none()
            && culling.lens == Lens::Perspective
            && let Some(first) = self.levels.first()
        {
            let reserve = (first.triangles() as f32).sqrt() / 180.0;
            return detail.max(reserve.min(0.8).min(culling.finest));
        }
        detail
    }

    fn printed_shoot(&self) -> bool {
        crate::scene::printed_shoot(self.draw.whole, self.levels)
    }

    /// Rare trees are flattened into separate shoots. Applying the
    /// loose-prop cutoff to every shoot can erase the whole crown in the
    /// landscape cascade. Reserve the same light footprint as a whole
    /// plant, keeping the camera's detail for the geometry choice.
    fn piece_visible(&self, lens: Lens, radius: f32, pixels: f32) -> bool {
        match lens {
            Lens::Perspective => pixels >= GONE,
            Lens::Parallel(texels) => {
                pixels >= GONE_SHADOW || (self.printed_shoot() && 2.0 * radius * texels >= GONE_CANOPY)
            }
        }
    }
}

/// A fixed mesh is still a single choice under the triangle ceiling. Its surviving
/// stretches use the same instance in all their draws. Empty means no clipping.
#[derive(Default)]
struct Coverage {
    spans: Vec<[u32; 2]>,
    triangles: usize,
}

fn clip_patches(patches: &[Patch], at: &InstanceRaw, planes: &[Vec4], culling: &Culling) -> Coverage {
    let rows = at.rows.map(Vec4::from_array);
    let mut visible = Coverage::default();
    for patch in patches {
        let centre = patch.bounds.centre().extend(1.0);
        let half = patch.bounds.size().extend(0.0) * 0.5;
        let world = Vec3::from_array(rows.map(|r| r.dot(centre)));
        let extent = Vec3::from_array(rows.map(|r| r.abs().dot(half)));
        let margin = culling.plane_margin(world.distance(culling.eye) + extent.length());
        if !patch.preserve
            && planes
                .iter()
                .any(|p| p.dot(world.extend(1.0)) + p.truncate().abs().dot(extent) < -margin)
        {
            continue;
        }
        let range = &patch.indices;
        if let Some([_, last]) = visible.spans.last_mut()
            && range.start - *last <= 3 * JOIN as u32
        {
            // A small gap costs less than another draw. Charge it to the budget.
            visible.triangles += ((range.end - *last) / 3) as usize;
            *last = range.end;
        } else {
            visible.spans.push([range.start, range.end]);
            visible.triangles += range.len() / 3;
        }
    }
    visible
}

/// A tree's centre stays the same across the crown, the wood and all the separate sprays.
/// This is also the centre used in `tree_fade` while the GPU reuses a view.
fn tree_centre(at: &InstanceRaw) -> Vec3 {
    let [x, y, z, height] = at.anchor;
    Vec3::new(x, y + 0.5 * height.abs(), z)
}

/// Decide once, before both budget estimation and submission. A small
/// distant crown can project several texels along the light even when
/// the camera is looking away from it or has just reduced its detail.
fn crown_visible(culling: &Culling, radius: f32, distance: f32) -> bool {
    match culling.lens {
        Lens::Perspective => 2.0 * radius / (distance - radius).max(1e-3) * culling.pixels >= GONE,
        Lens::Parallel(texels) => 2.0 * radius * texels >= GONE_CANOPY,
    }
}

/// The finer level, the end of its fade if paired, and how far the
/// eye may move before an unlisted level can become visible.
#[inline]
fn tree_choice(
    levels: &[Level],
    radius: f32,
    distance: f32,
    culling: &Culling,
    detail: f32,
    moving: bool,
) -> (usize, f32, f32) {
    let near = (distance - radius).max(1e-3);
    let scale = culling.pixels / near;
    let diameter = 2.0 * radius;
    let pixels = match culling.lens {
        Lens::Perspective => diameter * scale * detail,
        Lens::Parallel(texels) => {
            // Keep a stable silhouette even under camera budget pressure.
            // In a landscape map sampling at half a metre or coarser,
            // filtering integrates adjacent texels. Allocate one detail sample
            // per texel pair, leaving room for the whole stand under the hard
            // ceiling. Restore full crown detail on the fine maps.
            let density = 0.5 + 0.15 * ((texels - 2.0) * 0.25).clamp(0.0, 1.0);
            let silhouette = (diameter * texels * density).min(48.0);
            (diameter * texels.min(scale) * detail).max(silhouette)
        }
    };
    // Hundreds of thousands of distant leaves can crowd the visible
    // reflection out of its budget. Use the last cluster only for truly
    // tiny crowns. Preserve shadow silhouettes and the normal fade when
    // the adaptive level would put it on a much larger tree.
    let threshold = |level: &Level| {
        if level.pixels == crate::lod::DISTANT {
            match culling.lens {
                Lens::Perspective => level.pixels * detail.min(1.0),
                Lens::Parallel(_) => 0.0,
            }
        } else {
            level.pixels
        }
    };
    let mut level = levels.iter().take_while(|l| threshold(l) >= pixels).count();
    let mut travel = culling.margin[0];
    if culling.film.is_some() || culling.lens != Lens::Perspective {
        return (level, 0.0, travel);
    }
    // Book the same pair when approaching either side of the 16% fade.
    // The shader still uses the true endpoints. Bound the extra work to
    // a quarter of a fade so a fast flight cannot request whole forests
    // of individual shoots in anticipation of the next camera position.
    let ahead = if moving { travel.min(0.04 * distance) } else { 0.0 };
    let end = |i: usize| radius * (1.0 + 2.0 * culling.pixels * detail / threshold(&levels[i]));
    let mut fade = 0.0;
    if level < levels.len() && distance + ahead > 0.84 * end(level) {
        fade = end(level);
    } else if level > 0 && ahead > 0.0 && distance - ahead < end(level - 1) {
        level -= 1;
        fade = end(level);
    }
    // Renew before crossing either neighbouring *unbooked* transition.
    // This also protects a still selection when the camera starts moving.
    if level > 0 {
        travel = travel.min(distance - end(level - 1));
    }
    let next = level + usize::from(fade > 0.0);
    if next < levels.len() {
        travel = travel.min(0.84 * end(next) - distance);
    }
    (level, fade, travel.max(0.0))
}

/// Keep a moving view's level populations steady across small changes
/// in offscreen coverage. A still or a cut always starts at full detail.
fn budget_detail(culling: &Culling, previous: Option<f32>, weigh: impl Fn(f32) -> f64) -> f32 {
    let limit = if culling.limit == 0 {
        f64::INFINITY
    } else {
        culling.limit as f64
    };
    let aim = if culling.budget == 0 {
        limit
    } else {
        (culling.budget as f64).min(limit)
    };
    if !aim.is_finite() {
        return culling.finest;
    }
    let mut low = culling.coarsest;
    let mut high = culling.finest;
    if let Some(last) = previous {
        high = last.clamp(low, high);
        let cost = weigh(high);
        let upper = (1.06 * aim).min(limit);
        if cost <= upper {
            if cost >= 0.90 * aim || high == culling.finest {
                return high;
            }
            // Recover detail gradually, particularly as the camera
            // passes a large foreground tree. Check the new pair cost.
            let step = if cost < 0.5 * aim { 1.12 } else { 1.05 };
            let next = (high * step).min(culling.finest);
            return if weigh(next) <= upper { next } else { high };
        }
    } else if weigh(high) <= aim {
        return high;
    }
    for _ in 0..6 {
        let middle = (low * high).sqrt();
        if weigh(middle) > aim {
            high = middle;
        } else {
            low = middle;
        }
    }
    low
}

/// A chunk in view.
struct Seen {
    draw: u32,
    chunk: u32,
    /// Distance from the camera to its middle and to its nearest side.
    from: f32,
    near: f32,
    /// Whether all of it is in the clip volume.
    whole: bool,
}

/// One instance to draw. Its number is that in its draw, or with [`LISTED`] that among the
/// leaves and wood listed for this view.
#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
struct Pick {
    instance: u32,
    pixels: f32,
    /// Zero, or the signed end distance of a tree transition. Opposite signs select
    /// complementary samples of the same dither pattern in the opaque pass.
    fade: f32,
}

/// One list per (draw, level), including level zero. A nearby tree's wood
/// and sprays can go straight to their final lists, even when the owning
/// draw comes earlier in the scene. Only the small list headers are dense.
struct PickLists {
    draws: Vec<Range<usize>>,
    lists: Vec<Vec<Pick>>,
}

impl PickLists {
    fn new(levels: impl Iterator<Item = usize>, previous: &[Run]) -> Self {
        let mut end = 0;
        let draws: Vec<_> = levels
            .map(|levels| {
                let start = end;
                end += levels + 1;
                start..end
            })
            .collect();
        let mut lists = Vec::with_capacity(end);
        lists.resize_with(end, Vec::<Pick>::new);
        // A moving camera typically sees most of the same instances. Reuse
        // counts, never contents, and allow for a different scene or LOD set.
        for run in previous {
            if run.count >= 64
                && let Some(span) = draws.get(run.draw as usize)
                && let Some(list) = lists[span.clone()].get_mut(run.level as usize)
            {
                let n = run.count as usize;
                list.reserve(n + n / 8);
            }
        }
        Self { draws, lists }
    }

    fn draw(&mut self, d: u32) -> &mut [Vec<Pick>] {
        &mut self.lists[self.draws[d as usize].clone()]
    }
}

const LISTED: u32 = 1 << 31;
/// A handover centred on the shoot's own origin. The tree's anchor
/// remains intact for wind, shading and any whole-tree transitions.
const SHOOT_FADE: u32 = 1 << 30;

fn raw_of<'a>(draw: &'a MeshDraw, listed: &'a [InstanceRaw], instance: u32) -> &'a InstanceRaw {
    let instance = instance & !SHOOT_FADE;
    match instance & LISTED {
        0 => &draw.instances[instance as usize],
        _ => &listed[(instance ^ LISTED) as usize],
    }
}

/// An inactive shoot partner, closest crossing first. The sign of the
/// endpoint identifies the already listed side, as in tree_fade.
struct PendingShoot {
    gap: f32,
    draw: u32,
    index: usize,
    end: f32,
}

struct ShootGuard {
    detail: f32,
    moving: bool,
    travel: f32,
    pending: Vec<PendingShoot>,
}

impl ShootGuard {
    fn new(detail: f32, moving: bool, travel: f32) -> Self {
        Self {
            detail,
            moving,
            travel,
            pending: Vec::new(),
        }
    }

    fn pair(lists: &mut [Vec<Pick>], index: usize, end: f32) {
        let level = usize::from(end < 0.0);
        let pick = &mut lists[level][index];
        pick.fade = end;
        pick.instance |= SHOOT_FADE;
        let partner = Pick { fade: -end, ..*pick };
        lists[1 - level].push(partner);
    }

    /// Only printed shoots in a perspective view. Use the same distance
    /// as the level test, without walking the instance buffers again.
    fn push(&mut self, lists: &mut [Vec<Pick>], draw: u32, pick: Pick, distance: f32) {
        let pixels = pick.pixels * self.detail;
        let level = usize::from(pixels <= PRINT_PIXELS);
        let index = lists[level].len();
        lists[level].push(pick);
        if pick.fade != 0.0 {
            // Whole-tree transitions already own the complementary samples.
            return;
        }
        let end = pixels / PRINT_PIXELS * distance;
        let gap = if level == 0 {
            0.84 * end - distance
        } else {
            distance - end
        };
        if gap < 0.0 {
            Self::pair(lists, index, end);
        } else if gap < self.travel {
            if self.moving && gap < 0.04 * distance {
                self.pending.push(PendingShoot {
                    gap,
                    draw,
                    index,
                    end: if level == 0 { end } else { -end },
                });
            } else {
                self.travel = gap;
            }
        }
    }

    /// Preload only after charging all visible geometry. One extra
    /// detailed shoot can cost thousands of triangles. Never let a
    /// dormant partner force the budget to drop a visible transition.
    fn finish(
        mut self,
        picks: &mut PickLists,
        culling: &Culling,
        weight: impl Fn(u32, usize) -> usize,
        out: &mut Selection,
    ) {
        out.travel = out.travel.min(self.travel);
        if self.pending.is_empty() {
            return;
        }
        let mut spare = if culling.limit == 0 {
            usize::MAX
        } else {
            culling.limit.saturating_sub(out.triangles)
        };
        if culling.budget > 0 {
            spare = spare.min(culling.budget / 32);
        }
        self.pending.sort_by(|a, b| a.gap.total_cmp(&b.gap));
        for p in self.pending {
            if p.gap >= out.travel {
                break;
            }
            let cost = weight(p.draw, usize::from(p.end > 0.0));
            if cost > spare {
                // Renew before the closest missing side becomes visible.
                out.travel = p.gap;
                break;
            }
            Self::pair(picks.draw(p.draw), p.index, p.end);
            spare -= cost;
            out.triangles += cost;
        }
    }
}

/// What was chosen.
#[derive(Default)]
pub(crate) struct Selection {
    pub runs: Vec<Run>,
    pub instances: Vec<InstanceRaw>,
    pub triangles: usize,
    /// The detail the budget allowed, between `coarsest` and `finest`.
    pub detail: f32,
    /// Distance to the next tree or shoot fade outside this list.
    pub travel: f32,
    /// How much temporary storage the last view used for individual sprays
    /// and wood. Don't retain a second transform buffer in every shadow view.
    listed_count: usize,
}

#[cfg(test)]
pub(crate) fn select(stocks: &[Stock], culling: &Culling, out: &mut Selection) {
    let planes = frustum_planes(&culling.matrix);
    select_clipped(stocks, culling, &planes, None, out);
}

/// Choose from the region that can actually contribute to the pass. The
/// planes include the water line or the shadow receivers when applicable.
pub(crate) fn select_clipped(
    stocks: &[Stock],
    culling: &Culling,
    planes: &[Vec4],
    previous: Option<f32>,
    out: &mut Selection,
) {
    let mut seen: Vec<Seen> = Vec::new();
    let mut stack: Vec<u32> = Vec::new();
    let mut coverage = Vec::new();
    coverage.resize_with(stocks.len(), Coverage::default);
    for (d, stock) in stocks.iter().enumerate() {
        stack.extend(stock.draw.roots.iter().rev());
        'chunks: while let Some(c) = stack.pop() {
            let chunk = &stock.draw.chunks[c as usize];
            let (centre, radius) = (chunk.sphere.truncate(), chunk.sphere.w);
            let from = if stock.draw.grass_end > 0.0 {
                culling.eye.distance(centre)
            } else {
                culling.distance(centre)
            };
            // The distance test in the vertex shader is from each root. Allow
            // for the offset from that root and all travel in a cached view.
            let grass = stock.draw.grass_end > 0.0;
            if grass && from > stock.draw.grass_end + radius + chunk.instance_reach + culling.margin[0] {
                continue;
            }
            // What thins also grows. The round radius used to choose a
            // tree's detail can miss the longest shoots by 6% on surveyed
            // crowns. Leave them and their sway room at every clip plane.
            let tree = stock.draw.whole;
            let grown = if chunk.thin != 0.0 {
                chunk.instance_radius
            } else if tree {
                0.1 * chunk.instance_radius
            } else {
                0.0
            };
            let margin = culling.plane_margin(from);
            // Extra planes are cheap if rejected branches stop at the
            // first separating plane, before descending into the leaves.
            let mut inside = f32::INFINITY;
            for p in planes {
                let side = p.dot(centre.extend(1.0));
                if side < -(radius + grown + margin) {
                    continue 'chunks;
                }
                inside = inside.min(side);
            }
            if inside < radius
                && !stock.patches.is_empty()
                && stock.levels.is_empty()
                && let [at] = stock.draw.instances.as_slice()
                && at.anchor[3] == 0.0
                // A later material override may have turned a tiled
                // surface into glass. Only clip around unbroken panes.
                && stock.draw.parts.iter().filter(|p| p.material.transmissive).all(|part|
                    stock.patches.iter().any(|p| p.preserve && p.indices == part.indices)
                )
            {
                coverage[d] = clip_patches(stock.patches, at, planes, culling);
                if coverage[d].spans.is_empty() {
                    continue;
                }
            }
            // A chunk that is wide for its distance is partly out of view or partly near.
            // Use the hierarchy to reject a forest, but choose each remaining tree by its
            // own radius and distance. Switching a whole Morton cell is visible for miles.
            if !chunk.children.is_empty() && (tree || grass || culling.film.is_some() || radius > 0.4 * from) {
                stack.extend(chunk.children.clone().rev());
                continue;
            }
            let from = if tree {
                debug_assert_eq!(chunk.count, 1);
                let distance = culling.distance(tree_centre(&stock.draw.instances[chunk.first as usize]));
                if !crown_visible(culling, chunk.instance_radius, distance) {
                    continue;
                }
                distance
            } else {
                from
            };
            seen.push(Seen {
                draw: d as u32,
                chunk: c,
                from,
                near: (from - radius).max(1e-3),
                whole: chunk.count == 1 || inside > radius,
            });
        }
    }

    let weight = |draw: u32, level: usize| {
        let clipped = &coverage[draw as usize];
        if level == 0 && !clipped.spans.is_empty() {
            clipped.triangles
        } else {
            stocks[draw as usize].weight(level)
        }
    };
    // Pixels across at a distance, for something of a radius.
    let size = |radius: f32, distance: f32| match culling.lens {
        Lens::Perspective => 2.0 * radius / distance * culling.pixels,
        Lens::Parallel(scale) => 2.0 * radius * scale.min(culling.pixels / distance),
    };
    let moving = previous.is_some();
    // About how many triangles the view has at some detail.
    let weigh = |detail: f32| -> f64 {
        seen.iter()
            .map(|s| {
                let stock = &stocks[s.draw as usize];
                let chunk = &stock.draw.chunks[s.chunk as usize];
                let tree = stock.draw.whole;
                let distance = if tree {
                    s.near
                } else {
                    s.from.max(0.5 * chunk.sphere.w).max(1e-3)
                };
                let mut pixels = size(chunk.instance_radius, distance);
                let mut count = chunk.count as f32;
                if chunk.thin != 0.0 {
                    let share = keep(chunk.thin, culling.pixels * detail / distance);
                    pixels /= share.sqrt();
                    let [low, high] = chunk.ranks;
                    count *= ((share * FADE - low) / (high - low)).clamp(0.0, 1.0);
                }
                if !tree && !stock.piece_visible(culling.lens, chunk.instance_radius, pixels) {
                    return 0.0;
                }
                // A coarse grouping can span very different shoot sizes.
                // Charge the actual crossings near the eye. A distant
                // group is all prints, so its cost remains constant time.
                if !tree && culling.lens == Lens::Perspective && chunk.thin == 0.0 && stock.printed_shoot() {
                    let card = stock.weight(1);
                    let near = (s.near - chunk.instance_reach).max(1e-3);
                    if size(chunk.instance_radius, near) * detail <= PRINT_PIXELS {
                        return count as f64 * card as f64;
                    }
                    let places = &stock.draw.places[chunk.first as usize..][..chunk.count as usize];
                    return places
                        .iter()
                        .map(|&[x, y, z, radius]| {
                            let distance = Vec3::new(x, y, z).distance(culling.eye).max(1e-3);
                            let px = size(radius, distance) * detail;
                            let model = if px > PRINT_PIXELS { stock.weight(0) } else { 0 };
                            let print = if px * 0.84 < PRINT_PIXELS { card } else { 0 };
                            (model + print) as f64
                        })
                        .sum();
                }
                if !tree {
                    return count as f64 * weight(s.draw, stock.level(pixels * detail)) as f64;
                }
                let detail = stock.tree_detail(culling, detail);
                let (level, fade, _) =
                    tree_choice(stock.levels, chunk.instance_radius, s.from, culling, detail, moving);
                let blend = if fade > 0.0 { stock.weight(level + 1) } else { 0 };
                let Some(plant) = stock.draw.plant.as_ref().filter(|_| level == 0) else {
                    return (stock.weight(level) + blend) as f64;
                };
                // Leaf by leaf: as if all were as far as the middle, and as large.
                let (geometry, wood) = &plant.poses[0];
                let wood = wood.map_or(0, |w| {
                    let wood = &stocks[w as usize];
                    wood.weight(wood.level(pixels * detail))
                });
                let Some(&(spray, radius)) = plant.sprays.iter().find(|(spray, _)| *spray != u32::MAX) else {
                    return (wood + blend) as f64;
                };
                let spray = &stocks[spray as usize];
                let distance = s.from.max(0.5 * chunk.sphere.w).max(1e-3);
                let share = keep(
                    2.0 * radius / crate::scene::SPRAY_PIXELS,
                    culling.pixels * detail / distance,
                );
                let level = spray.level(size(radius, distance) / share.sqrt() * detail);
                let leaves = geometry.instances.len() as f64 * share as f64;
                (wood + blend) as f64 + leaves * spray.weight(level) as f64
            })
            .sum()
    };
    let detail = budget_detail(culling, previous, weigh);
    out.detail = detail;
    out.travel = culling.margin[0];
    let mut shoots = ShootGuard::new(detail, moving, out.travel);
    out.triangles = 0;
    let mut picks = PickLists::new(stocks.iter().map(|s| s.levels.len()), &out.runs);
    out.runs.clear();
    out.instances.clear();
    // Whole plants, including both representations during a transition. Where near enough
    // for individual sprays, list the wood and leaves for the draws they belong to.
    let mut listed: Vec<InstanceRaw> = Vec::with_capacity(out.listed_count + out.listed_count / 8);
    let in_view = |at: Vec3, margin: f32| planes.iter().all(|p| p.dot(at.extend(1.0)) > -margin);
    for s in &seen {
        let stock = &stocks[s.draw as usize];
        if !stock.draw.whole {
            continue;
        }
        let detail = stock.tree_detail(culling, detail);
        let chunk = &stock.draw.chunks[s.chunk as usize];
        let pixels = size(chunk.instance_radius, s.near);
        let (level, fade, travel) = tree_choice(stock.levels, chunk.instance_radius, s.from, culling, detail, moving);
        out.travel = out.travel.min(travel);
        let instance = chunk.first;
        if fade > 0.0 {
            picks.draw(s.draw)[level + 1].push(Pick {
                instance,
                pixels,
                fade: -fade,
            });
        }
        if let Some(plant) = stock.draw.plant.as_ref().filter(|_| level == 0) {
            let at = &stock.draw.instances[instance as usize];
            if let Some(wood) = plant.pose(at).1 {
                let instance = listed.len() as u32 | LISTED;
                listed.push(InstanceRaw {
                    detail: [0.0; 2],
                    ..*at
                });
                let level = stocks[wood as usize].level(pixels * detail);
                picks.draw(wood)[level].push(Pick { instance, pixels, fade });
            }
            for (spray, radius, raw) in plant.leaves(at) {
                let at = Vec3::new(raw.rows[0][3], raw.rows[1][3], raw.rows[2][3]);
                let distance = culling.distance(at).max(1e-3);
                let per_metre = culling.pixels * detail / distance;
                if spray == u32::MAX || per_metre < turn(raw.detail) {
                    continue;
                }
                let pixels = size(radius, distance) / keep(raw.detail[1], per_metre).sqrt();
                let margin = 5.0 * radius + culling.plane_margin(distance);
                let shoot = &stocks[spray as usize];
                if !shoot.piece_visible(culling.lens, radius, pixels) || !in_view(at, margin) {
                    continue;
                }
                let instance = listed.len() as u32 | LISTED;
                listed.push(raw);
                let pick = Pick { instance, pixels, fade };
                if culling.film.is_none() && culling.lens == Lens::Perspective && shoot.printed_shoot() {
                    shoots.push(picks.draw(spray), spray, pick, distance);
                } else {
                    picks.draw(spray)[shoot.level(pixels * detail)].push(pick);
                }
            }
        } else {
            // Rank intact casters by the size of their shadow, even if
            // the tree itself is small in the camera or out of frame.
            let pixels = match culling.lens {
                Lens::Perspective => pixels,
                Lens::Parallel(texels) => 2.0 * chunk.instance_radius * texels,
            };
            picks.draw(s.draw)[level].push(Pick { instance, pixels, fade });
        }
    }

    out.listed_count = listed.len();
    let mut groups = seen.chunk_by(|a, b| a.draw == b.draw).peekable();
    for (d, stock) in stocks.iter().enumerate() {
        let d = d as u32;
        let group = groups.next_if(|g| g[0].draw == d).unwrap_or(&[]);
        let lists = picks.draw(d);
        if group.is_empty() && lists.iter().all(Vec::is_empty) {
            continue;
        }
        let group = if stock.draw.whole { &[] } else { group };
        let printed = stock.printed_shoot();
        for s in group {
            let chunk = &stock.draw.chunks[s.chunk as usize];
            let radius = chunk.instance_radius;
            let places = &stock.draw.places[chunk.first as usize..][..chunk.count as usize];
            let margin = 2.0 * chunk.instance_reach + culling.plane_margin(s.from);
            let numbered = (chunk.first..).zip(places).filter(|(_, place)| {
                s.whole
                    || planes
                        .iter()
                        .all(|p| p.x * place[0] + p.y * place[1] + p.z * place[2] + p.w > -margin)
            });
            let share_at = |distance: f32| match chunk.thin {
                0.0 => 1.0,
                thin => keep(thin, culling.pixels * detail / distance),
            };
            if culling.film.is_some()
                || printed
                || stock.draw.grass_end > 0.0
                || (chunk.count > 1 && chunk.sphere.w > 0.12 * s.from)
            {
                // Each by its own distance, as the shader will see it.
                for (instance, &[x, y, z, measure]) in numbered {
                    let point = Vec3::new(x, y, z);
                    let distance = if stock.draw.grass_end > 0.0 {
                        point.distance(culling.eye)
                    } else {
                        culling.distance(point)
                    }
                    .max(1e-3);
                    let pixels = if printed {
                        // The chunk's largest radius can change when a
                        // Morton cell splits. A shoot's own radius cannot.
                        let mut pixels = size(measure, distance);
                        if chunk.thin != 0.0 {
                            let rank = stock.draw.instances[instance as usize].detail;
                            let per_metre = culling.pixels * detail / distance;
                            if per_metre < turn(rank) {
                                continue;
                            }
                            if rank[1] != 0.0 {
                                pixels /= keep(rank[1], per_metre).sqrt();
                            }
                        }
                        pixels
                    } else {
                        if stock.draw.grass_end > 0.0 {
                            if distance > measure + culling.margin[0] {
                                continue;
                            }
                        } else if culling.pixels * detail < measure * distance {
                            continue;
                        }
                        size(radius, (distance - radius).max(1e-3)) / share_at(distance).sqrt()
                    };
                    // Retain the conservative light-space reserve of the group.
                    if stock.piece_visible(culling.lens, radius, pixels) {
                        let pick = Pick {
                            instance,
                            pixels,
                            fade: 0.0,
                        };
                        if culling.film.is_none() && printed && culling.lens == Lens::Perspective {
                            shoots.push(lists, d, pick, distance);
                        } else {
                            // The blade clump is a single authored shape throughout the shot.
                            let level = if culling.film.is_some() && stock.draw.grass_end > 0.0 {
                                0
                            } else {
                                stock.level(pixels * detail)
                            };
                            lists[level].push(pick);
                        }
                    }
                }
            } else {
                let share = share_at(s.near);
                let pixels = size(radius, s.near) / share.sqrt();
                if chunk.ranks[0] >= share * FADE || !stock.piece_visible(culling.lens, radius, pixels) {
                    continue;
                }
                let list = &mut lists[stock.level(pixels * detail)];
                let per_metre = culling.pixels * detail / s.near;
                let kept = numbered.filter(|(_, place)| place[3] <= per_metre);
                list.extend(kept.map(|(instance, _)| Pick {
                    instance,
                    pixels,
                    fade: 0.0,
                }));
            }
        }
        // Keep the two models of a tree separate. Joining by draw cost would also make a
        // tree's detail jump as other trees enter and leave the view.
        let join = if culling.film.is_some() || stock.draw.whole || printed {
            0
        } else {
            stock.levels.len()
        };
        for level in (1..=join).rev() {
            let finer = (0..level).rev().find(|&l| !lists[l].is_empty());
            if let Some(finer) = finer
                && lists[level].len() * stock.weight(finer) <= JOIN
            {
                let moved = std::mem::take(&mut lists[level]);
                lists[finer].extend(moved);
            }
        }
        for (level, list) in lists.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
            out.triangles += list.len() * weight(d, level);
        }
    }
    if culling.lens == Lens::Perspective {
        shoots.finish(&mut picks, culling, weight, out);
    } else if culling.limit > 0 && out.triangles > culling.limit {
        relax_crowns(stocks, &mut picks, &mut out.triangles, culling.limit);
    }
    let mut picked: Vec<(Run, Vec<Pick>)> = Vec::new();
    for (d, span) in picks.draws.into_iter().enumerate() {
        let d = d as u32;
        for (level, list) in picks.lists[span].iter_mut().enumerate().filter(|(_, l)| !l.is_empty()) {
            let run = Run {
                draw: d,
                level: level as u32,
                first: 0,
                count: list.len() as u32,
                fading: false,
                slice: [0, u32::MAX],
                weight: weight(d, level),
            };
            picked.push((run, std::mem::take(list)));
        }
    }
    if culling.limit > 0 && out.triangles > culling.limit {
        // Leave a complete tree when the ceiling is too low for both models. Removing just
        // one side of a complementary dither would punch holes in the surviving model.
        for (run, list) in &mut picked {
            let before = list.len();
            list.retain_mut(|pick| {
                let keep = pick.fade <= 0.0;
                pick.fade = 0.0;
                keep
            });
            out.triangles -= (before - list.len()) * run.weight;
        }
        if out.triangles > culling.limit {
            out.triangles = bound(stocks, &listed, &mut picked, culling.limit);
        }
    }
    for (mut run, list) in picked {
        let draw = stocks[run.draw as usize].draw;
        run.first = out.instances.len() as u32;
        run.count = list.len() as u32;
        if run.count > 0 {
            out.instances.extend(list.iter().map(|p| {
                let mut raw = *raw_of(draw, &listed, p.instance);
                // The pose number is only needed while enumerating a plant on the CPU.
                raw.tint[3] = p.fade;
                run.fading |= p.fade != 0.0;
                if p.instance & SHOOT_FADE != 0 {
                    // No thinning at this size. The spare rank identifies
                    // the origin used to update the fade in a cached view.
                    raw.detail = [2.0, 0.0];
                }
                if draw.grass_end > 0.0 {
                    // Mark the grass only after the triangle budget has used
                    // the ordinary rank, including rank zero.
                    raw.detail[0] = -1.0 - raw.detail[0];
                    if culling.film.is_some() {
                        raw.detail[1] = draw.places[p.instance as usize][3];
                    }
                }
                raw
            }));
            let spans = &coverage[run.draw as usize].spans;
            if spans.is_empty() {
                out.runs.push(run);
            } else {
                out.runs.extend(spans.iter().map(|&slice| Run { slice, ..run }));
            }
        }
    }
}

/// On an overloaded shadow map, release the silhouette reserve before
/// dropping entire trees. Each step trades one intact crown for the next.
/// Rank by light texels per detail sample, independent of camera motion.
/// The small, fixed variation spreads a stand of identical trees through
/// the order instead of changing a whole row at a time.
fn relax_crowns(stocks: &[Stock], picks: &mut PickLists, total: &mut usize, limit: usize) {
    let mut changes = Vec::new();
    let mut trees = Vec::new();
    for (d, stock) in stocks.iter().enumerate().filter(|(_, s)| s.draw.whole) {
        let d = d as u32;
        for (level, list) in picks.draw(d).iter_mut().enumerate().take(stock.levels.len()) {
            list.retain(|&pick| {
                // Parts of a nearer plant can share this mesh. Only
                // change whole silhouettes, never individual branches.
                if pick.instance & LISTED != 0 {
                    return true;
                }
                let rank = stock.draw.instances[pick.instance as usize].detail[0];
                let diameter = pick.pixels * (1.08 - 0.16 * rank);
                for (i, copy) in stock.levels.iter().enumerate().skip(level) {
                    changes.push((diameter / copy.pixels, trees.len() as u32, i as u32 + 1));
                }
                trees.push((d, level, pick));
                false
            });
        }
    }
    // Levels have decreasing pixel thresholds. Each tree's steps are
    // therefore visited in order, with stable ties across neighbouring trees.
    changes.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    for (_, index, next) in changes {
        if *total <= limit {
            break;
        }
        let (d, level, _) = &mut trees[index as usize];
        let stock = &stocks[*d as usize];
        let next = next as usize;
        let before = stock.weight(*level);
        let after = stock.weight(next);
        if after < before {
            *total -= before - after;
            *level = next;
        }
    }
    for (d, level, pick) in trees {
        picks.draw(d)[level].push(pick);
    }
}

/// A rank spreads losses across a thicket, but the second copy of a bridge
/// can be the one over the camera. On large rigid silhouettes retire the
/// rank smoothly and choose by projected size just as for a unique mesh.
fn removal_order(instance: &InstanceRaw, pixels: f32) -> f32 {
    let [mut rank, thin] = instance.detail;
    if thin == 0.0 && instance.anchor[3] == 0.0 {
        rank *= 1.0 - wurld_core::math::smoothstep(12.0, 64.0, pixels);
    }
    (rank + 1e-3) / pixels.max(1e-3)
}

/// Leaves instances out until there are at most `limit` triangles, and returns how many. Every
/// kind of thing is thinned, the small on screen the most: a wood keeps its near trees and
/// loses some of the far ones. The largest thing in view is drawn whatever it weighs.
fn bound(stocks: &[Stock], listed: &[InstanceRaw], picked: &mut [(Run, Vec<Pick>)], limit: usize) -> usize {
    // (when it goes, run, place in the run)
    let mut order: Vec<(f32, u32, u32)> = Vec::new();
    for (r, (run, list)) in picked.iter().enumerate() {
        let draw = stocks[run.draw as usize].draw;
        order.extend(list.iter().enumerate().map(|(i, pick)| {
            let at = raw_of(draw, listed, pick.instance);
            (removal_order(at, pick.pixels), r as u32, i as u32)
        }));
    }
    order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut left = limit;
    let mut total = 0;
    for (n, &(_, r, i)) in order.iter().enumerate() {
        let (run, list) = &mut picked[r as usize];
        let each = run.weight;
        if each <= left || n == 0 {
            left = left.saturating_sub(each);
            total += each;
        } else {
            list[i as usize].pixels = -1.0;
        }
    }
    for (_, list) in picked {
        list.retain(|p| p.pixels >= 0.0);
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walking() -> Culling {
        Culling {
            matrix: Mat4::IDENTITY,
            lens: Lens::Perspective,
            eye: Vec3::ZERO,
            pixels: 100.0,
            budget: 1000,
            limit: 1500,
            finest: 1.0,
            coarsest: 0.25,
            margin: [15.0, 0.1],
            film: None,
        }
    }

    #[test]
    fn the_closest_approach_keeps_the_same_tree_in_camera_and_light() {
        let arc = [Vec3::ZERO, Vec3::new(0.0, 6.0, 10.0), Vec3::Z * 20.0].map(|position| wurld_core::Camera {
            position,
            ..Default::default()
        });
        let rail = FilmRail::new(&arc);
        let plant = Vec3::new(2.0, 6.0, 10.0);
        let levels = [48.0, 24.0, 12.0].map(|pixels| Level {
            pixels,
            indices: 0..3,
            parts: vec![],
        });
        for lens in [Lens::Perspective, Lens::Parallel(60.0)] {
            for eye in arc.iter().map(|p| p.position) {
                let c = Culling {
                    eye,
                    lens,
                    film: rail,
                    budget: 0,
                    limit: 0,
                    ..walking()
                };
                let d = c.distance(plant);
                assert!((d - 2.0).abs() < 0.0001);
                let detail = budget_detail(&c, Some(0.2), |_| panic!("film has no moving budget"));
                assert_eq!(detail, c.finest);
                let (level, fade, _) = tree_choice(&levels, 0.5, d, &c, detail, true);
                assert_eq!((level, fade), (0, 0.0));
            }
        }
        assert!(FilmRail::new(&[]).is_none());
        let fixed = FilmRail::new(&arc[0..1]).unwrap();
        assert_eq!(fixed.distance(Vec3::X), 1.0);
    }

    #[test]
    fn last_crown_level_uses_screen_width_instead_of_budget_pressure() {
        let levels = [12.0, crate::lod::DISTANT].map(|pixels| Level {
            pixels,
            indices: 0..3,
            parts: Vec::new(),
        });
        let camera = walking();
        for detail in [0.14, 0.5, 1.0] {
            let choose = |d| tree_choice(&levels, 0.5, d, &camera, detail, false);
            assert_eq!(choose(10.0).0, 1);
            let (level, end, _) = choose(13.5);
            assert_eq!(level, 1);
            assert!((end - (0.5 + camera.pixels / crate::lod::DISTANT)).abs() < 1e-4);
            assert_eq!(choose(16.0).0, 2);
        }
        let light = Culling {
            lens: Lens::Parallel(2.0),
            ..camera
        };
        assert_eq!(tree_choice(&levels, 0.5, 1000.0, &light, 0.14, false).0, 1);
    }

    #[test]
    fn shadow_crown_visibility_and_reserve_follow_the_light_grid() {
        let levels = [96.0, 48.0, 24.0, 12.0].map(|pixels| Level {
            pixels,
            indices: 0..3,
            parts: Vec::new(),
        });
        for pixels in [80.0, 300.0] {
            let far = Culling {
                lens: Lens::Parallel(2.0),
                pixels,
                ..walking()
            };
            // A distant shrub is smaller than one screen pixel in the
            // lower budget but still covers four shadow texels.
            assert!(crown_visible(&far, 1.0, 500.0));
            assert!(!crown_visible(&far, 0.24, 500.0));
            assert!(crown_visible(&far, 0.25, 500.0));
            let direct = Culling {
                lens: Lens::Perspective,
                ..far
            };
            assert_eq!(crown_visible(&direct, 1.0, 500.0), pixels > 150.0);
            let near = Culling {
                lens: Lens::Parallel(10.0),
                ..far
            };
            for detail in [0.1, 1.0] {
                // Reserve the 24-pixel model on the landscape map
                // and retain the 48-pixel crown in the finer slice.
                assert_eq!(tree_choice(&levels, 10.0, 500.0, &far, detail, true).0, 3);
                assert_eq!(tree_choice(&levels, 10.0, 500.0, &near, detail, true).0, 2);
            }
        }
    }

    #[test]
    fn cached_trees_cover_the_same_active_levels_in_both_directions() {
        let camera = walking();
        let levels = [40.0, 20.0, 10.0, 5.0].map(|pixels| Level {
            pixels,
            indices: 0..3,
            parts: Vec::new(),
        });
        let choose = |distance, moving| tree_choice(&levels, 1.0, distance, &camera, 1.0, moving);
        // The third fade runs from 17.64 to 21 metres. Both approaches
        // carry the same endpoints before there is any visible change.
        for distance in [17.3, 21.5] {
            assert_eq!(choose(distance, false).1, 0.0);
            assert_eq!(choose(distance, true).1, 21.0);
        }
        for moving in [false, true] {
            for i in 1..220 {
                let distance = i as f32 * 0.25;
                let (level, fade, travel) = choose(distance, moving);
                for delta in [-0.89, -0.25, 0.25, 0.89] {
                    let at = (distance + delta * travel).max(0.001);
                    let (expected, transition, _) = choose(at, false);
                    if transition > 0.0 {
                        assert_eq!((level, fade), (expected, transition));
                    } else {
                        assert!(level == expected || (fade > 0.0 && level + 1 == expected));
                    }
                }
            }
        }
        let shadow = Culling {
            lens: Lens::Parallel(8.0),
            ..camera
        };
        assert_eq!(tree_choice(&levels, 1.0, 20.0, &shadow, 1.0, true).1, 0.0);
    }

    #[test]
    fn population_changes_obey_the_ceiling_and_settle_without_history() {
        let mut camera = walking();
        let weight = |detail: f32| 2040.0 * detail as f64;
        assert_eq!(budget_detail(&camera, Some(0.5), weight), 0.5);
        let still = budget_detail(&camera, None, weight);
        assert!(weight(still) <= 1000.0 && weight(still) >= 970.0);
        camera.limit = 1000;
        assert!(weight(budget_detail(&camera, Some(0.5), weight)) <= 1000.0);
        let next = budget_detail(&camera, Some(0.5), |d| 1400.0 * d as f64);
        assert!(next > 0.5 && next <= 0.53);
        assert_eq!(budget_detail(&camera, None, weight), still);
        camera.limit = 0;
        camera.budget = 0;
        assert_eq!(budget_detail(&camera, Some(0.5), weight), camera.finest);
    }

    #[test]
    fn adjacent_print_uses_a_shoot_fade_but_preserves_a_tree_transition() {
        let mut lists = [
            vec![
                Pick {
                    instance: LISTED | 6,
                    pixels: 105.0,
                    fade: 0.0,
                },
                Pick {
                    instance: 7,
                    pixels: 109.0,
                    fade: 32.0,
                },
                Pick {
                    instance: 8,
                    pixels: 150.0,
                    fade: 0.0,
                },
            ],
            Vec::new(),
        ];
        let mut guard = ShootGuard::new(1.0, false, 1.0);
        for pick in std::mem::take(&mut lists[0]) {
            guard.push(&mut lists, 0, pick, 3.2);
        }
        let [fine, printed] = lists;
        assert_eq!(printed.len(), 1);
        assert_eq!(printed[0].instance, LISTED | SHOOT_FADE | 6);
        assert_eq!(printed[0].fade, -fine[0].fade);
        assert!((fine[0].fade - 3.5).abs() < 1e-5);
        assert_eq!((fine[1].fade, fine[2].fade), (32.0, 0.0));
    }

    #[test]
    fn cached_shoots_match_a_fresh_camera_in_both_directions() {
        // At 6 m the model covers 115 detail pixels, at 7 m only 99.
        // A print on the way in must be able to make the reverse trip.
        let choose = |distance: f32, moving, budget, limit| {
            let view = Culling {
                budget,
                limit,
                ..walking()
            };
            let mut picks = PickLists::new([1].into_iter(), &[]);
            let mut guard = ShootGuard::new(1.0, moving, view.margin[0]);
            let pick = Pick {
                instance: LISTED | 9,
                pixels: 690.0 / distance,
                fade: 0.0,
            };
            guard.push(picks.draw(0), 0, pick, distance);
            let cost = |_: u32, level| [300, 2][level];
            let mut out = Selection {
                travel: view.margin[0],
                triangles: picks.lists[0].len() * 300 + picks.lists[1].len() * 2,
                ..Selection::default()
            };
            guard.finish(&mut picks, &view, cost, &mut out);
            (picks.lists, out.travel, out.triangles)
        };
        // Reproduce the smoothstep in tree_fade at the current eye.
        let coverage = |list: &[Pick], at: f32| {
            let Some(p) = list.first() else { return 0.0 };
            if p.fade == 0.0 {
                return 1.0;
            }
            assert_ne!(p.instance & SHOOT_FADE, 0);
            let t = ((at / p.fade.abs() - 0.84) / 0.16).clamp(0.0, 1.0);
            let printed = t * t * (3.0 - 2.0 * t);
            if p.fade > 0.0 { 1.0 - printed } else { printed }
        };
        for start in [5.0, 6.0, 6.7, 7.25, 8.0] {
            for moving in [false, true] {
                let (cached, travel, _) = choose(start, moving, 9600, 302);
                for step in -160..=160 {
                    let delta = step as f32 * 0.01;
                    if delta.abs() >= travel {
                        continue;
                    }
                    let at = start + delta;
                    let fresh = choose(at, false, 9600, 302).0;
                    for i in 0..2 {
                        assert!((coverage(&cached[i], at) - coverage(&fresh[i], at)).abs() < 1e-5);
                    }
                }
            }
        }
        for start in [6.0, 7.25] {
            let (_, travel, triangles) = choose(start, true, 9600, 302);
            assert!(travel > 1.0);
            assert_eq!(triangles, 302);
            assert!(choose(start, false, 9600, 302).1 < 0.1);
        }
        // The spare full model would push the visible pair over the hard
        // limit, or exceed its prefetch allowance under the soft budget.
        for (budget, limit) in [(9600, 301), (9000, 302)] {
            let (lists, travel, triangles) = choose(7.25, true, budget, limit);
            assert_eq!(triangles, 2);
            assert_eq!(lists[1][0].fade, 0.0);
            assert!((travel - 0.0625).abs() < 1e-5);
        }
    }

    #[test]
    fn a_second_large_crossing_outranks_a_distant_copy_under_the_ceiling() {
        use bytemuck::Zeroable;
        let first = InstanceRaw::zeroed();
        let mut other = InstanceRaw {
            detail: [0.5, 0.0],
            ..first
        };
        // Smaller keys are retained first. The old rank-only test gave
        // priority to the first instance even at a hundredth the size.
        assert!(removal_order(&other, 400.0) < removal_order(&first, 4.0));
        assert_eq!(removal_order(&first, 90.0), removal_order(&other, 90.0));
        assert!(removal_order(&first, 8.0) < removal_order(&other, 8.0));
        other.anchor[3] = 6.0;
        assert!(removal_order(&first, 90.0) < removal_order(&other, 90.0));
    }

    #[test]
    fn direct_plant_lists_preserve_draw_level_and_instance_order() {
        // A new view can have fewer meshes and levels. A split fixed
        // surface may have several previous runs for one list.
        let run = Run {
            draw: 2,
            level: 1,
            first: 0,
            count: 300,
            fading: false,
            slice: [0, u32::MAX],
            weight: 4,
        };
        let previous = [run, run, Run { level: 4, ..run }, Run { draw: 7, ..run }];
        let levels = [0, 4, 2, 0, 1];
        let mut direct = PickLists::new(levels.into_iter(), &previous);
        let mut extra = vec![Vec::new(); levels.len()];
        for i in 0..2048u32 {
            let d = (i * 7 % 5) as usize;
            let level = i as usize / 3 % (levels[d] + 1);
            let pick = Pick {
                instance: if i.is_multiple_of(3) { i } else { i | LISTED },
                pixels: i as f32 * 0.125,
                fade: if i.is_multiple_of(2) { 21.0 } else { -21.0 },
            };
            extra[d].push((level, pick));
            direct.draw(d as u32)[level].push(pick);
        }
        for (d, queue) in extra.into_iter().enumerate() {
            let mut original = vec![Vec::new(); levels[d] + 1];
            for (level, pick) in queue {
                original[level].push(pick);
            }
            assert_eq!(direct.draw(d as u32), original.as_slice());
        }
    }
}
