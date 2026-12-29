//! Simpler copies of a mesh, for when it is small on screen.
//!
//! A plant is thousands of separate pieces: limbs, twigs, leaves, blades. Welding vertices
//! together, the usual way to simplify, makes nothing of a crown of leaves. So each level
//! treats a piece by its size on screen. A piece many pixels long keeps its shape, with its
//! vertices gathered into cells of a pixel. A smaller piece, or one that thin, becomes a card:
//! two triangles of the same length, area, colour and facing. Where there are still too many
//! cards, some are left out at random and the rest are enlarged to cover the same area in
//! total, so a crown keeps its density and colour all the way out (Cook et al. 2007,
//! "Stochastic simplification of aggregate detail").
//!
//! The levels of a mesh are appended to its own vertex and index buffers.

use crate::scene::Vertex;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Range;
use wurld_core::hash::mix32;
use wurld_core::{Mat4, Vec3};

/// The sizes on screen, in pixels across, that a mesh gets simpler copies for.
pub(crate) const MESH: [f32; 6] = [256.0, 128.0, 64.0, 32.0, 16.0, 8.0];
/// Those of a whole plant. Larger than the first it is drawn leaf by leaf.
const PLANT: [f32; 6] = [384.0, 192.0, 96.0, 48.0, 24.0, 12.0];
/// Those of the wood of a plant that is drawn leaf by leaf.
pub(crate) const WOOD: [f32; 2] = [768.0, 512.0];
/// Triangles a level aims for, for each pixel of the square round the thing.
const DENSITY: f32 = 0.12;
const DENSITY_PLANT: f32 = 0.2;
/// How much of the area of its leaves a crown keeps: they hide one another many deep, and
/// smaller leaves look more like leaves.
const THICK: f32 = 0.5;
/// A piece shorter than this many pixels is a card.
const CARD: f32 = 6.0;
/// A card grows at most this much at one level, in length and in width.
const GROWTH: f32 = 3.0;

/// One simpler copy.
#[derive(Clone, Debug)]
pub(crate) struct Level {
    /// The level is for a mesh at most this many pixels across.
    pub pixels: f32,
    /// Its triangles in the index buffer: all, then those of each part.
    pub indices: Range<u32>,
    pub parts: Vec<Range<u32>>,
}

impl Level {
    pub fn triangles(&self) -> u32 {
        (self.indices.end - self.indices.start) / 3
    }
}

/// A hash for keys that are small integers already.
#[derive(Default)]
struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(*b as u64);
        }
    }
    fn write_u64(&mut self, v: u64) {
        let x = (self.0 ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = x ^ (x >> 32);
    }
}

type Table<K, V> = HashMap<K, V, BuildHasherDefault<Mix>>;

/// A piece that keeps its shape: its triangles in `State::triangles`.
struct Shape {
    part: usize,
    triangles: Range<usize>,
}

/// A piece that has become two triangles.
#[derive(Clone, Copy)]
struct Card {
    part: usize,
    centre: Vec3,
    /// Unit vectors along the card and out of it.
    along: Vec3,
    normal: Vec3,
    length: f32,
    area: f32,
    color: Vec3,
}

fn v(a: [f32; 3]) -> Vec3 {
    Vec3::from_array(a)
}

/// Twice the area of a triangle, as a vector along its normal.
fn cross(vertices: &[Vertex], t: &[u32; 3]) -> Vec3 {
    let [a, b, c] = t.map(|i| v(vertices[i as usize].position));
    (b - a).cross(c - a)
}

fn find(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        let up = parent[parent[i as usize] as usize];
        parent[i as usize] = up;
        i = up;
    }
    i
}

/// The connected pieces of a list of triangles, and the triangles sorted by piece.
fn pieces(vertices: &[Vertex], triangles: &[[u32; 3]]) -> (Vec<[u32; 3]>, Vec<Range<usize>>) {
    let Some(&[first, ..]) = triangles.first() else {
        return (Vec::new(), Vec::new());
    };
    // The vertices of a part are close together in the buffer.
    let (low, high) = triangles
        .iter()
        .flatten()
        .fold((first, first), |(l, h), &i| (l.min(i), h.max(i)));
    let mut parent: Vec<u32> = (0..=high - low).collect();
    let join = |parent: &mut Vec<u32>, a: u32, b: u32| {
        let (a, b) = (find(parent, a), find(parent, b));
        // The lower number is the root, so the pieces come out in the order of the mesh.
        parent[a.max(b) as usize] = a.min(b);
    };
    for t in triangles {
        join(&mut parent, t[0] - low, t[1] - low);
        join(&mut parent, t[0] - low, t[2] - low);
    }
    let count = |parent: &mut Vec<u32>| {
        let mut seen = vec![false; parent.len()];
        let mut n = 0;
        for t in triangles {
            let root = find(parent, t[0] - low) as usize;
            n += !std::mem::replace(&mut seen[root], true) as usize;
        }
        n
    };
    if count(&mut parent) * 3 > triangles.len() * 2 {
        // Every face has corners of its own, as on a faceted rock: join them by where they are.
        let mut at: Table<(u32, u32, u32), u32> = Table::default();
        for t in triangles {
            for &i in t {
                let p = vertices[i as usize].position.map(f32::to_bits);
                let other = *at.entry((p[0], p[1], p[2])).or_insert(i - low);
                join(&mut parent, i - low, other);
            }
        }
    }
    let mut number = vec![u32::MAX; parent.len()];
    let mut sizes: Vec<usize> = Vec::new();
    let of: Vec<u32> = triangles
        .iter()
        .map(|t| {
            let slot = &mut number[find(&mut parent, t[0] - low) as usize];
            if *slot == u32::MAX {
                *slot = sizes.len() as u32;
                sizes.push(0);
            }
            sizes[*slot as usize] += 1;
            *slot
        })
        .collect();
    let mut ranges = Vec::with_capacity(sizes.len());
    let mut start = 0;
    for size in sizes {
        ranges.push(start..start + size);
        start += size;
    }
    let mut next: Vec<usize> = ranges.iter().map(|r| r.start).collect();
    let mut sorted = vec![[0u32; 3]; triangles.len()];
    for (t, piece) in triangles.iter().zip(of) {
        sorted[next[piece as usize]] = *t;
        next[piece as usize] += 1;
    }
    (sorted, ranges)
}

/// The two triangles that stand for a piece, or nothing if it has no area.
fn card(vertices: &[Vertex], triangles: &[[u32; 3]], part: usize) -> Option<Card> {
    let (mut area, mut facing, mut centre, mut color) = (0.0f32, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
    let mut shading = Vec3::ZERO;
    for t in triangles {
        let c = cross(vertices, t);
        let a = c.length();
        area += a;
        facing += c;
        for &i in t {
            let vertex = &vertices[i as usize];
            centre += v(vertex.position) * a;
            color += v(vertex.color) * a;
            shading += v(vertex.normal) * a;
        }
    }
    if area <= 1e-14 {
        return None;
    }
    centre /= area * 3.0;
    color /= area * 3.0;
    let flat = facing.length() / area;
    area *= 0.5;
    // Along the piece: towards its farthest vertex.
    let mut far = Vec3::ZERO;
    for &i in triangles.iter().flatten() {
        let d = v(vertices[i as usize].position) - centre;
        if d.length_squared() > far.length_squared() {
            far = d;
        }
    }
    let along = far.normalize_or(Vec3::Y);
    let (mut low, mut high) = (0.0f32, 0.0f32);
    for &i in triangles.iter().flatten() {
        let d = (v(vertices[i as usize].position) - centre).dot(along);
        low = low.min(d);
        high = high.max(d);
    }
    // A sheet faces where it faced. Something closed, such as a twig, shows about a third of
    // its surface from any side; its card faces any way round it.
    let normal = if flat > 0.3 {
        if shading.dot(facing) < 0.0 { -facing } else { facing }
    } else {
        let h = mix32(centre.x.to_bits() ^ centre.y.to_bits().rotate_left(11) ^ centre.z.to_bits().rotate_left(22));
        let any = along.any_orthonormal_vector();
        let turn = (h & 0xffff) as f32 / 65536.0 * 2.0 - 1.0;
        any * turn + along.cross(any) * (1.0 - turn.abs())
    };
    let normal = (normal - along * normal.dot(along)).normalize_or(along.any_orthonormal_vector());
    Some(Card {
        part,
        centre: centre + along * (low + high) * 0.5,
        along,
        normal,
        length: high - low,
        area: area * flat.max(0.35),
        color,
    })
}

/// Gathers the vertices of a piece into cells of the size `cell`, and leaves out the
/// triangles that close up. Returns the area left.
fn gather(vertices: &mut Vec<Vertex>, piece: &[[u32; 3]], cell: f32, out: &mut Vec<[u32; 3]>) -> f32 {
    let mut cells: Table<u64, u32> = Table::default();
    let mut sums: Vec<(Vec3, Vec3, Vec3, f32)> = Vec::new();
    let base = vertices.len() as u32;
    let start = out.len();
    let origin = v(vertices[piece[0][0] as usize].position);
    let mut seen: Table<(u32, u64), ()> = Table::default();
    for t in piece {
        let ids = t.map(|i| {
            let vertex = vertices[i as usize];
            let q = ((v(vertex.position) - origin) / cell + Vec3::splat(1_048_576.5)).floor();
            let key = (q.x as u64) << 42 | (q.y as u64) << 21 | q.z as u64;
            let id = *cells.entry(key).or_insert_with(|| {
                sums.push((Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 0.0));
                sums.len() as u32 - 1
            });
            let sum = &mut sums[id as usize];
            sum.0 += v(vertex.position) - origin;
            sum.1 += v(vertex.normal);
            sum.2 += v(vertex.color);
            sum.3 += 1.0;
            id
        });
        if ids[0] == ids[1] || ids[1] == ids[2] || ids[0] == ids[2] {
            continue;
        }
        // Where a thin limb closes up, its two sides are the same triangle.
        let mut key = ids;
        key.sort_unstable();
        if seen
            .insert((key[0], (key[1] as u64) << 32 | key[2] as u64), ())
            .is_none()
        {
            out.push(ids.map(|i| base + i));
        }
    }
    vertices.extend(sums.iter().map(|(p, n, c, w)| Vertex {
        position: (origin + *p / *w).to_array(),
        normal: n.normalize_or(Vec3::Y).to_array(),
        color: (*c / *w).to_array(),
    }));
    out[start..].iter().map(|t| cross(vertices, t).length() * 0.5).sum()
}

/// Leaves out cards until `budget` are left, the small ones first to go, and enlarges the
/// ones that stay by as much as was lost.
fn thin(cards: &mut Vec<Card>, budget: usize, pixel: f32) {
    if cards.len() <= budget || budget == 0 {
        return;
    }
    // Each stays with a chance of `k` times its area, at most 1: find `k`.
    let expected = |k: f32| cards.iter().map(|c| (c.area * k).min(1.0) as f64).sum::<f64>();
    let (mut low, mut high) = (0.0f32, 1.0f32);
    while expected(high) < budget as f64 && high < 1e30 {
        high *= 4.0;
    }
    for _ in 0..30 {
        let k = (low + high) * 0.5;
        if expected(k) > budget as f64 {
            high = k;
        } else {
            low = k;
        }
    }
    // Taken evenly along the mesh, where neighbours are neighbours in space.
    let mut sum = 0.5f64;
    cards.retain_mut(|card| {
        let chance = (card.area * low).min(1.0);
        let before = sum as u64;
        sum += chance as f64;
        if sum as u64 == before {
            return false;
        }
        let more = 1.0 / chance;
        if card.length > CARD * pixel {
            // A twig or a blade grows only in width.
            card.area *= more.min(GROWTH);
        } else {
            let grow = more.sqrt().min(GROWTH);
            card.length *= grow;
            card.area *= grow * grow;
        }
        true
    });
}

/// A mesh on its way down through the levels.
#[derive(Default)]
struct State {
    triangles: Vec<[u32; 3]>,
    shapes: Vec<Shape>,
    cards: Vec<Card>,
}

impl State {
    /// Adds the pieces of a list of triangles.
    fn add(&mut self, vertices: &[Vertex], indices: &[u32], part: usize) {
        let (sorted, ranges) = pieces(vertices, indices.as_chunks::<3>().0);
        let start = self.triangles.len();
        self.triangles.extend(sorted);
        self.shapes.extend(ranges.into_iter().map(|r| Shape {
            part,
            triangles: start + r.start..start + r.end,
        }));
    }

    /// Simplifies step by step to each of `sizes`, and appends the result where it is worth it.
    /// `last` is how many triangles there are now.
    fn levels(
        mut self,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
        parts: usize,
        radius: f32,
        mut last: usize,
        (density, sizes): (f32, &[f32]),
    ) -> Vec<Level> {
        let mut levels = Vec::new();
        for &pixels in sizes {
            let target = (density * pixels * pixels) as usize;
            if target * 3 > last * 2 {
                continue;
            }
            let pixel = 2.0 * radius / pixels;
            self.step(vertices, target, pixel);
            let total = self.triangles.len() + self.cards.len() * 2;
            if total * 4 > last * 3 || total == 0 {
                continue;
            }
            last = total;
            levels.push(self.write(vertices, indices, parts, pixels));
        }
        levels
    }

    /// Simplifies to about `target` triangles, for a size on screen of `pixel` metres a pixel.
    fn step(&mut self, vertices: &mut Vec<Vertex>, target: usize, pixel: f32) {
        let original = vertices.len();
        let already = self.cards.len();
        // Cells of a pixel leave a smooth stone far more triangles than it needs, so where the
        // shapes alone are over the target the cells grow.
        let mut cell = pixel;
        loop {
            let mut kept: Vec<[u32; 3]> = Vec::new();
            let mut next: Vec<Shape> = Vec::new();
            for shape in &self.shapes {
                let piece = &self.triangles[shape.triangles.clone()];
                let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
                for &i in piece.iter().flatten() {
                    let p = v(vertices[i as usize].position);
                    low = low.min(p);
                    high = high.max(p);
                }
                let start = kept.len();
                let before: f32 = piece.iter().map(|t| cross(vertices, t).length() * 0.5).sum();
                let long = (high - low).max_element();
                let stays =
                    long > CARD * pixel && gather(vertices, piece, cell.min(long / 2.5), &mut kept) > 0.3 * before;
                if stays {
                    next.push(Shape {
                        part: shape.part,
                        triangles: start..kept.len(),
                    });
                } else {
                    kept.truncate(start);
                    self.cards.extend(card(vertices, piece, shape.part));
                }
            }
            cell *= 1.5;
            if kept.len() <= target || cell > pixel * 8.0 {
                self.triangles = kept;
                self.shapes = next;
                break;
            }
            // Again from the start with larger cells.
            vertices.truncate(original);
            self.cards.truncate(already);
        }
        let budget = target.saturating_sub(self.triangles.len()).max(target / 3) / 2;
        thin(&mut self.cards, budget.max(1), pixel);
    }

    fn write(&self, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>, parts: usize, pixels: f32) -> Level {
        let first = indices.len() as u32;
        let mut ranges = Vec::with_capacity(parts);
        for part in 0..parts {
            let start = indices.len() as u32;
            for shape in self.shapes.iter().filter(|s| s.part == part) {
                indices.extend(self.triangles[shape.triangles.clone()].iter().flatten());
            }
            for card in self.cards.iter().filter(|c| c.part == part) {
                let base = vertices.len() as u32;
                let side = card.normal.cross(card.along) * (card.area / card.length.max(1e-9));
                let half = card.along * (card.length * 0.5);
                for at in [-half, side, half, -side] {
                    vertices.push(Vertex {
                        position: (card.centre + at).to_array(),
                        // Short normals are rough: see `rougher` in `shaders/mesh.wgsl`.
                        normal: (card.normal * 0.45).to_array(),
                        color: card.color.to_array(),
                    });
                }
                // Anticlockwise about the normal.
                indices.extend([0, 2, 1, 0, 3, 2].map(|i| base + i));
            }
            ranges.push(start..indices.len() as u32);
        }
        Level {
            pixels,
            indices: first..indices.len() as u32,
            parts: ranges,
        }
    }
}

/// Appends simpler copies of a mesh to its vertices and indices, one for each of `sizes` that
/// is worth having, and returns where they are. `parts` are the index ranges of its materials,
/// and `radius` that of the whole mesh.
pub(crate) fn levels(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    parts: &[Range<u32>],
    radius: f32,
    sizes: &[f32],
) -> Vec<Level> {
    let last = indices.len() / 3;
    if last < 24 || radius <= 0.0 {
        return Vec::new();
    }
    let original = vertices.len();
    let mut state = State::default();
    for (part, range) in parts.iter().enumerate() {
        state.add(vertices, &indices[range.start as usize..range.end as usize], part);
    }
    let levels = state.levels(vertices, indices, parts.len(), radius, last, (DENSITY, sizes));
    drop_unused(vertices, indices, original);
    levels
}

/// A mesh as triangles sorted by material.
pub(crate) struct Mesh<'a> {
    pub vertices: &'a [Vertex],
    pub indices: &'a [u32],
    /// The index range of each material, and its number in the plant.
    pub parts: Vec<(Range<u32>, usize)>,
}

/// The pieces of a spray as cards, for standing in for all of it.
pub(crate) struct Spray {
    cards: Vec<Card>,
    area: f32,
    triangles: usize,
}

impl Spray {
    pub fn new(mesh: &Mesh) -> Self {
        let mut cards = Vec::new();
        for (range, part) in &mesh.parts {
            let part_indices = &mesh.indices[range.start as usize..range.end as usize];
            let (sorted, ranges) = pieces(mesh.vertices, part_indices.as_chunks::<3>().0);
            cards.extend(
                ranges
                    .into_iter()
                    .filter_map(|r| card(mesh.vertices, &sorted[r], *part)),
            );
        }
        Self {
            area: cards.iter().map(|c| c.area).sum(),
            triangles: mesh.indices.len() / 3,
            cards,
        }
    }
}

/// Simpler copies of a whole plant: its wood, and one leaf for each of its sprays, as large as
/// the spray. Leaves that stand for others keep the way they face, so a crown is as rough and
/// as deep as it was. `leaves` are the sprays by number with their transforms and tints.
/// Returns vertices, indices and levels.
pub(crate) fn plant(
    wood: &Mesh,
    sprays: &[Spray],
    leaves: impl Iterator<Item = (usize, Mat4, Vec3)>,
    parts: usize,
    radius: f32,
) -> (Vec<Vertex>, Vec<u32>, Vec<Level>) {
    let mut state = State::default();
    let mut vertices = wood.vertices.to_vec();
    for (range, part) in &wood.parts {
        state.add(
            &vertices,
            &wood.indices[range.start as usize..range.end as usize],
            *part,
        );
    }
    let mut last = wood.indices.len() / 3;
    for (i, (spray, transform, tint)) in leaves.enumerate() {
        let spray = &sprays[spray];
        last += spray.triangles;
        if spray.cards.is_empty() {
            continue;
        }
        let card = spray.cards[mix32(i as u32 ^ 0x51ab) as usize % spray.cards.len()];
        let along = transform.transform_vector3(card.along);
        let scale = along.length();
        let along = along / scale.max(1e-9);
        // The shape of the leaf, with the area of the spray.
        let grow = scale * (THICK * spray.area / card.area.max(1e-12)).sqrt();
        let normal = transform.transform_vector3(card.normal);
        let normal = (normal - along * normal.dot(along)).normalize_or(along.any_orthonormal_vector());
        state.cards.push(Card {
            part: card.part,
            centre: transform.transform_point3(card.centre),
            along,
            normal,
            length: card.length * grow,
            area: card.area * grow * grow,
            color: card.color * tint,
        });
    }
    let mut indices = Vec::new();
    let levels = state.levels(
        &mut vertices,
        &mut indices,
        parts,
        radius,
        last,
        (DENSITY_PLANT, &PLANT),
    );
    drop_unused(&mut vertices, &mut indices, 0);
    (vertices, indices, levels)
}

/// Removes the vertices after `original` that no triangle uses: those of shapes that went on
/// to be simplified further or became cards.
fn drop_unused(vertices: &mut Vec<Vertex>, indices: &mut [u32], original: usize) {
    let mut used = vec![false; vertices.len() - original];
    for &i in indices.iter() {
        if i as usize >= original {
            used[i as usize - original] = true;
        }
    }
    let mut to = vec![0u32; used.len()];
    let mut next = original;
    for (i, used) in used.iter().enumerate() {
        if *used {
            vertices[next] = vertices[original + i];
            to[i] = next as u32;
            next += 1;
        }
    }
    vertices.truncate(next);
    for i in indices.iter_mut() {
        if *i as usize >= original {
            *i = to[*i as usize - original];
        }
    }
}
