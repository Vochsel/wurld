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

use crate::grain::Print;
use crate::scene::Vertex;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Range;
use wurld_core::hash::mix32;
use wurld_core::{Aabb, Mat4, Vec3};

/// The sizes on screen, in pixels across, that a mesh gets simpler copies for.
pub(crate) const MESH: [f32; 6] = [256.0, 128.0, 64.0, 32.0, 16.0, 8.0];
/// At roughly two pixels across a leaflet, keep the entire rib, bark
/// and each attached pinna. Below that, decimate in smaller steps than
/// a generic mesh so individual leaflets do not turn into broad slabs.
const FROND_FULL: f32 = 720.0;
const FRONDS: [f32; 8] = [188.0, 120.0, 76.0, 48.0, 30.0, 18.0, 11.0, 6.0];
/// Start blending a unit shoot to its own filtered print while the
/// 128-pixel texture still has enough samples for its finest edges.
pub(crate) const PRINT_PIXELS: f32 = 96.0;
/// Those of a whole plant. Larger than the first it is drawn leaf by leaf.
const PLANT: [f32; 7] = [384.0, 192.0, 96.0, 48.0, 24.0, 12.0, DISTANT];
/// Four or five area-weighted sprays for a crown covering only a few
/// pixels. This last level uses physical screen size, even under load.
pub(crate) const DISTANT: f32 = 7.0;
/// Those of the wood of a plant that is drawn leaf by leaf.
pub(crate) const WOOD: [f32; 2] = [768.0, 512.0];
/// Triangles a level aims for, for each pixel of the square round the thing.
const DENSITY: f32 = 0.12;
const DENSITY_PLANT: f32 = 0.2;
/// A printed shoot covers about three quarters of its supporting card.
/// Recover most of the missing area before budgeting the cards, letting
/// overlapping leaves in the original crown account for the rest.
const THICK: f32 = 0.92;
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
    kind: CardKind,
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
    /// Where the widest part of the original blade sat, as a fraction of its length.
    waist: f32,
    /// Variation from the base to the tip, kept as the card gets larger.
    gradient: Vec3,
    kind: CardKind,
    /// Access to the sky through neighbouring boughs of this tree.
    openness: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum CardKind {
    Blade,
    /// A single ribbon on a frond. The tip's share of the total width.
    Leaflet(f32),
    Spray,
    /// The original shoot print and how many shoots this copy represents.
    Shoot(Print, f32),
    Trunk,
    Limb,
    Other,
}

impl Print {
    /// Restore the unit frame used by grain::project. The surface area
    /// for thinning and occlusion is the printed area, not the whole sheet.
    fn card(self, part: usize) -> Card {
        Card {
            part,
            centre: self.centre.extend(0.0),
            along: Vec3::Y,
            normal: Vec3::Z,
            length: self.size.y,
            area: self.cover * self.size.x * self.size.y,
            color: self.tint,
            waist: 0.0,
            gradient: Vec3::ZERO,
            kind: CardKind::Shoot(self, 1.0),
            openness: 1.0,
        }
    }

    fn write(self, card: &Card, shoots: f32, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
        let base = vertices.len() as u32;
        // Stacking increasingly many transparent sheets makes a distant
        // clump as wide as the whole tree. Collapse groups of four into a
        // denser sample (the union of two masks) with a smaller footprint.
        // The intermediate growth accounts for the overlap of those masks.
        let group = usize::from(shoots >= 3.0) + usize::from(shoots >= 12.0) + usize::from(shoots >= 48.0);
        // The clustered mask feathers its corners. Restore the lost
        // projected area in the shoulders, without enlarging single shoots.
        let scale = [1.0, 0.782, 0.611, 0.474][group];
        let width = scale * card.area / (self.cover * card.length).max(1e-9);
        let side = card.along.cross(card.normal);
        // Layer zero uses the old diamond. Each additional group of four
        // corner codes denotes a rectangular photograph of a real shoot.
        let marker = 2.0 + 4.0 * self.layer as f32 + 64.0 * group as f32 + 0.25 * (1.0 - card.openness);
        for (i, (u, v)) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)]
            .into_iter()
            .enumerate()
        {
            let p = card.centre + side * (width * u) + card.along * (scale * card.length * v);
            let n = (card.normal + side * (0.61 * u) + card.along * (0.24 * v)).normalize_or(card.normal);
            vertices.push(Vertex {
                position: p.to_array(),
                normal: (n * (marker + i as f32)).to_array(),
                color: card.color.to_array(),
            });
        }
        indices.extend([0, 1, 2, 2, 1, 3].map(|i| base + i));
    }

    /// Below the size of the print itself, draw the original shoot with
    /// its entire stem, instead of replacing individual leaves by kites.
    pub fn level(self, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>, parts: &[(Range<u32>, bool)]) -> Level {
        let first = indices.len() as u32;
        self.write(&self.card(0), 1.0, vertices, indices);
        let range = first..indices.len() as u32;
        Level {
            pixels: PRINT_PIXELS,
            indices: range.clone(),
            parts: parts
                .iter()
                .map(|(_, leaf)| if *leaf { range.clone() } else { 0..0 })
                .collect(),
        }
    }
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
    let (mut base, mut tip) = (color, color);
    for &i in triangles.iter().flatten() {
        let vertex = &vertices[i as usize];
        let d = (v(vertex.position) - centre).dot(along);
        if d < low {
            low = d;
            base = v(vertex.color);
        }
        if d > high {
            high = d;
            tip = v(vertex.color);
        }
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
    let length = high - low;
    let middle = 0.5 * (low + high);
    let foot = centre.y + (along.y * low).min(along.y * high);
    let blade = flat > 0.3 && along.y.abs() > 0.4 && foot.abs() < 0.1 * length && length * length > area * 2.0;
    Some(Card {
        part,
        centre: centre + along * middle,
        along,
        normal,
        length,
        area: area * flat.max(0.35),
        color,
        // The centroid of a kite lies one third of the way from its middle to its waist.
        waist: (-3.0 * middle / length.max(1e-9)).clamp(-0.36, 0.36),
        gradient: (0.5 * (tip - base)).clamp(-color.abs(), color.abs()),
        kind: if blade { CardKind::Blade } else { CardKind::Other },
        openness: 1.0,
    })
}

/// A frond is already divided into its leaflets. Fit a strip before
/// spatial clustering loses the junction at the rib. Each pair of
/// triangles shares one edge with the next pair, in either winding.
fn leaflet(vertices: &[Vertex], piece: &[[u32; 3]], part: usize) -> Option<Card> {
    let end = |pair: &[[u32; 3]], neighbour: &[[u32; 3]]| {
        let mut ids = [u32::MAX; 2];
        let mut n = 0;
        for &i in pair.iter().flatten() {
            if !ids.contains(&i) && !neighbour.iter().any(|t| t.contains(&i)) {
                *ids.get_mut(n)? = i;
                n += 1;
            }
        }
        if n != 2 {
            return None;
        }
        let [a, b] = ids.map(|i| vertices[i as usize]);
        let (p, q) = (v(a.position), v(b.position));
        Some(((p + q) * 0.5, p.distance(q), (v(a.color) + v(b.color)) * 0.5))
    };
    let n = piece.len();
    if !matches!(n, 4 | 6) {
        return None;
    }
    let (root, base, lo) = end(&piece[..2], &piece[2..4])?;
    let (tip, point, hi) = end(&piece[n - 2..], &piece[n - 4..n - 2])?;
    let length = root.distance(tip);
    let shape = card(vertices, piece, part)?;
    if length * length < 6.0 * shape.area || length < 3.0 * base.max(point) {
        return None;
    }
    let along = (tip - root).try_normalize()?;
    let normal = (shape.normal - along * shape.normal.dot(along)).try_normalize()?;
    let taper = (point / (point + base).max(1e-9)).clamp(0.08, 0.92);
    Some(Card {
        kind: CardKind::Leaflet(taper),
        centre: (root + tip) * 0.5,
        along,
        normal,
        length,
        gradient: (hi - lo) * 0.5,
        waist: 0.0,
        ..shape
    })
}

/// Preserve projected area by widening the surviving leaflets around
/// their own axes. Unit-range normals leave the two solid triangles
/// unperforated in colour, reflection and shadow passes.
fn write_leaflet(card: &Card, taper: f32, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let first = vertices.len() as u32;
    let across = card.normal.cross(card.along);
    let width = card.area / card.length;
    // The centroid moves towards the wider end of the trapezoid.
    let centre = (1.0 + taper) / 3.0;
    for (t, w) in [(0.0, 1.0 - taper), (1.0, taper)] {
        let axis = card.centre + card.along * ((t - 0.5) * card.length);
        let colour = (card.color + card.gradient * (2.0 * (t - centre))).max(Vec3::ZERO);
        for side in [-1.0, 1.0] {
            let normal = card.normal + across * (side * 0.18) + card.along * ((t - 0.5) * 0.25);
            vertices.push(Vertex {
                position: (axis + across * (width * w * side)).to_array(),
                normal: (normal * 0.84).to_array(),
                color: colour.to_array(),
            });
        }
    }
    indices.extend([0, 2, 1, 1, 2, 3].map(|i| first + i));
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
    // Probability proportional to area, saturated at one for large leaves. Allocate one
    // slot for each saturated leaf and distribute the remainder over the rest. Usually
    // one or two passes, even for crowns with hundreds of thousands of leaves.
    let mut k = budget as f64 / cards.iter().map(|c| c.area as f64).sum::<f64>();
    let mut fixed = 0;
    loop {
        let (mut whole, mut area) = (0, 0.0);
        for card in &*cards {
            if card.area as f64 * k >= 1.0 {
                whole += 1;
            } else {
                area += card.area as f64;
            }
        }
        if whole <= fixed || whole >= budget || area == 0.0 {
            break;
        }
        k = (budget - whole) as f64 / area;
        fixed = whole;
    }
    // Taken evenly along the mesh, where neighbours are neighbours in space.
    let mut sum = 0.5f64;
    // A large printed bough represents neighbouring shoots. Preserve its
    // original bearing and blend in the lost pigment and light, weighted
    // by leaf area. Never transfer this colour between different materials.
    let mut tint = Vec3::ZERO;
    let mut open = 0.0;
    let mut area = 0.0;
    let mut part = usize::MAX;
    cards.retain_mut(|card| {
        let printed = matches!(card.kind, CardKind::Shoot(..));
        if printed {
            if card.part != part {
                (tint, open, area, part) = (Vec3::ZERO, 0.0, 0.0, card.part);
            }
            tint += card.color * card.area;
            open += card.openness * card.area;
            area += card.area;
        }
        let chance = (card.area as f64 * k).min(1.0);
        let before = sum as u64;
        sum += chance;
        if sum as u64 == before {
            return false;
        }
        // Missing neighbouring branches do not make this limb thicker.
        // Preserving the area of all twigs turns distant woods into
        // disconnected sticks as broad and bright as the trunk.
        if matches!(card.kind, CardKind::Limb | CardKind::Trunk) {
            return true;
        }
        if printed && area > 0.0 {
            let blend = 0.68 * (1.0 - chance as f32);
            card.color = card.color.lerp(tint / area, blend);
            card.openness += (open / area - card.openness) * blend;
            (tint, open, area) = (Vec3::ZERO, 0.0, 0.0);
        }
        let more = (1.0 / chance) as f32;
        if matches!(card.kind, CardKind::Leaflet(_)) {
            // An omitted neighbour adds width, never length. Moving the
            // base away from its rib would open gaps along every frond.
            card.area *= more;
        } else if matches!(card.kind, CardKind::Spray | CardKind::Shoot(..)) {
            // Preserve the sampling weight through all levels. The footprint
            // is limited separately as each level is written. Repeatedly
            // capping here would leave only twigs on trees with heavy wood.
            card.area *= more;
            card.length *= more.sqrt();
            if let CardKind::Shoot(_, ref mut shoots) = card.kind {
                *shoots *= more;
            }
        } else if card.kind == CardKind::Blade {
            // Stacked levels of widening AND lengthening turn mown grass into rushes.
            // Preserve the root and the tip, and hand coverage back to the ground once
            // even the wider blade falls below a pixel.
            let cap = card.area.max(0.28 * card.length * card.length);
            card.area = (card.area * more).min(cap);
        } else if card.length > CARD * pixel {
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

/// Two measured sections through a rooted shaft. Below a pixel in
/// radius, clustering opposite sides of the bole can cut it in half.
#[derive(Clone, Copy)]
struct Trunk {
    base: Vec3,
    top: Vec3,
    lower: f32,
    upper: f32,
    color: Vec3,
}

impl Trunk {
    fn measure(vertices: &[Vertex], triangles: &[[u32; 3]], radius: f32) -> Option<Self> {
        let bounds = triangles.iter().flatten().fold(Aabb::EMPTY, |mut b, &i| {
            b.add(v(vertices[i as usize].position));
            b
        });
        let height = bounds.max.y;
        if bounds.min.y > 0.0 || height < (0.17 * radius).max(0.75) || bounds.min.y < -0.5 * height {
            return None;
        }
        // Sample above the root flare and below the first fork.
        let section = |y: f32| {
            let mut ring = Aabb::EMPTY;
            let mut colour = Vec3::ZERO;
            let mut n = 0;
            for &[a, b, c] in triangles {
                for (i, j) in [(a, b), (b, c), (c, a)] {
                    let (u, w) = (vertices[i as usize], vertices[j as usize]);
                    let (p, q) = (v(u.position), v(w.position));
                    if p.y <= y && y < q.y {
                        let t = (y - p.y) / (q.y - p.y);
                        ring.add(p.lerp(q, t));
                        colour += v(u.color).lerp(v(w.color), t);
                        n += 1;
                    }
                }
            }
            if n < 3 {
                return None;
            }
            let d = ring.size();
            let r = 0.25 * (d.x + d.z);
            (r > 0.0 && r < 0.31 * height && d.x.min(d.z) > r).then_some((ring.centre(), r, colour / n as f32))
        };
        let (a, lower, lo) = section(0.24 * height)?;
        let (b, upper, hi) = section(0.84 * height)?;
        let centre = |y| a.lerp(b, (y - a.y) / (b.y - a.y));
        Some(Self {
            base: centre(bounds.min.y),
            top: centre(height),
            lower: 1.13 * lower,
            upper: 0.92 * upper,
            color: (lo + hi) * 0.5,
        })
    }

    fn write(self, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
        // Two crossed tapers have a mean projected width of 2 sqrt(2)/pi
        // times the diameter. Keep the same four faces in all passes.
        for (side, front) in [(Vec3::X, Vec3::Z), (Vec3::Z, -Vec3::X)] {
            let first = vertices.len() as u32;
            for (centre, radius) in [(self.base, self.lower), (self.top, self.upper)] {
                for sign in [-1.0, 1.0] {
                    vertices.push(Vertex {
                        position: (centre + side * (1.11 * sign * radius)).to_array(),
                        normal: (0.8 * front + side * (0.6 * sign)).to_array(),
                        color: self.color.to_array(),
                    });
                }
            }
            indices.extend([0, 1, 2, 2, 1, 3].map(|i| first + i));
        }
    }
}

/// A mesh on its way down through the levels.
#[derive(Default)]
struct State {
    triangles: Vec<[u32; 3]>,
    shapes: Vec<Shape>,
    cards: Vec<Card>,
    trunk: Option<Trunk>,
}

impl State {
    /// Adds the pieces of a list of triangles.
    fn add(&mut self, vertices: &[Vertex], indices: &[u32], part: usize, kind: CardKind) {
        let (sorted, ranges) = pieces(vertices, indices.as_chunks::<3>().0);
        let start = self.triangles.len();
        self.triangles.extend(sorted);
        // Only a leafy surface composed of many short strips can be a
        // collection of individual pinnae. Exclude prints and branch meshes.
        let strips = kind == CardKind::Spray && ranges.len() >= 96 && ranges.iter().all(|r| matches!(r.len(), 4 | 6));
        for r in ranges {
            let triangles = start + r.start..start + r.end;
            if strips && let Some(leaf) = leaflet(vertices, &self.triangles[triangles.clone()], part) {
                self.cards.push(leaf);
            } else {
                self.shapes.push(Shape { part, triangles, kind });
            }
        }
    }

    /// Look for a single rooted section on a mesh with a known crown.
    /// Its bark can include hundreds of disconnected frond bases. Thin
    /// those as wood, otherwise each survivor expands into a large spike.
    fn mark_trunk(&mut self, vertices: &[Vertex], radius: f32) {
        let mut shafts = self.shapes.iter_mut().filter_map(|shape| {
            if !matches!(shape.kind, CardKind::Limb | CardKind::Other) {
                return None;
            }
            let trunk = Trunk::measure(vertices, &self.triangles[shape.triangles.clone()], radius)?;
            Some((shape, trunk))
        });
        if let Some((shape, trunk)) = shafts.next()
            && shafts.next().is_none()
        {
            shape.kind = CardKind::Trunk;
            let bark = shape.part;
            self.trunk = Some(trunk);
            for other in &mut self.shapes {
                if other.part == bark && other.kind == CardKind::Other {
                    other.kind = CardKind::Limb;
                }
            }
        }
    }

    /// Simplifies step by step to each of `sizes`, and appends the result where it is worth it.
    /// `last` is how many triangles there are now.
    fn levels(
        &mut self,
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
            levels.push(self.write(vertices, indices, parts, pixels, pixel));
        }
        levels
    }

    /// Simplifies to about `target` triangles, for a size on screen of `pixel` metres a pixel.
    fn step(&mut self, vertices: &mut Vec<Vertex>, target: usize, pixel: f32) {
        let original = vertices.len();
        let already = self.cards.len();
        // Reserve room for the crown before simplifying the supporting
        // wood. A very branchy tree can spend most of a level on its limbs.
        let woody = self
            .shapes
            .first()
            .is_some_and(|s| matches!(s.kind, CardKind::Limb | CardKind::Trunk));
        let shape_budget = if woody && already > 0 { target / 2 } else { target };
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
                        kind: shape.kind,
                    });
                } else {
                    kept.truncate(start);
                    if let Some(mut replacement) = card(vertices, piece, shape.part) {
                        if shape.kind != CardKind::Other {
                            replacement.kind = shape.kind;
                        }
                        self.cards.push(replacement);
                    }
                }
            }
            cell *= 1.5;
            if kept.len() <= shape_budget || cell > pixel * 8.0 {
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

    fn write(
        &self,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
        parts: usize,
        pixels: f32,
        pixel: f32,
    ) -> Level {
        let first = indices.len() as u32;
        let mut ranges = Vec::with_capacity(parts);
        // Keep the original mesh while its cross-section can resolve.
        // Replace only at emission, leaving all later selection weights,
        // transition distances and occupied material ranges unchanged.
        let trunk = self
            .trunk
            .filter(|t| pixel >= t.upper || !self.shapes.iter().any(|s| s.kind == CardKind::Trunk));
        // Spend two sheltered cards on the bole in the same draw when
        // all that survives is a crown of printed shoots or leaflets.
        let mut hidden = [usize::MAX; 2];
        if trunk.is_some()
            && self.shapes.is_empty()
            && self.cards.len() >= 10
            && self
                .cards
                .iter()
                .all(|c| c.part == self.cards[0].part && matches!(c.kind, CardKind::Shoot(..) | CardKind::Leaflet(_)))
        {
            for (i, c) in self.cards.iter().enumerate() {
                if hidden[0] == usize::MAX || c.openness < self.cards[hidden[0]].openness {
                    hidden = [i, hidden[0]];
                } else if hidden[1] == usize::MAX || c.openness < self.cards[hidden[1]].openness {
                    hidden[1] = i;
                }
            }
        }
        for part in 0..parts {
            let start = indices.len() as u32;
            for shape in self.shapes.iter().filter(|s| s.part == part) {
                if let Some(t) = trunk
                    && shape.kind == CardKind::Trunk
                {
                    t.write(vertices, indices);
                } else {
                    indices.extend(self.triangles[shape.triangles.clone()].iter().flatten());
                }
            }
            for (slot, card) in self.cards.iter().enumerate().filter(|(_, c)| c.part == part) {
                if slot == hidden[1] {
                    continue;
                }
                if let Some(t) = trunk
                    && (card.kind == CardKind::Trunk || slot == hidden[0])
                {
                    t.write(vertices, indices);
                    continue;
                }
                if let CardKind::Shoot(print, shoots) = card.kind {
                    if hidden[0] < self.cards.len() {
                        let count = self.cards.len() as f32;
                        let share = count / (count - 2.0);
                        let restored = Card {
                            length: card.length * share.sqrt(),
                            area: card.area * share,
                            ..*card
                        };
                        print.write(&restored, shoots, vertices, indices);
                    } else {
                        print.write(card, shoots, vertices, indices);
                    }
                    continue;
                }
                let base = vertices.len() as u32;
                // Leaves in a dense crown overlap many times. Preserving all that area
                // in just a handful of cards creates huge kites and triangular shadows.
                // Limit the footprint in this copy only, keeping the original weights for
                // selecting the next one.
                // Once several leaflets would be broader together than
                // a third of their length, resolve them as one spray.
                let spray = match card.kind {
                    CardKind::Leaflet(taper) if card.area * 3.0 < card.length * card.length => {
                        write_leaflet(card, taper, vertices, indices);
                        continue;
                    }
                    CardKind::Spray | CardKind::Leaflet(_) => true,
                    _ => false,
                };
                let (length, area) = if spray {
                    let area = card.area.min(10.0 * pixel * pixel);
                    let aspect = (card.length * card.length / card.area).clamp(1.35, 3.5);
                    ((area * aspect).sqrt(), area)
                } else {
                    (card.length, card.area)
                };
                let across = card.normal.cross(card.along);
                let side = across * (area / length.max(1e-9));
                let half = card.along * (length * 0.5);
                // Recentring the waist prevents narrow leaf tips from
                // distorting an entire branch into one elongated triangle.
                let fraction = if spray {
                    card.waist.clamp(-0.12, 0.12)
                } else {
                    card.waist
                };
                let waist = card.along * (fraction * length);
                // Roll a spray's shading around both axes while keeping its
                // two-triangle silhouette. Blades retain their own tip gradient.
                let roll = across * if spray { 0.34 } else { 0.24 };
                let curl = if spray { card.along * 0.32 } else { Vec3::ZERO };
                // Leave room for the original tip gradient on dark leaves.
                let tint = (card.color - card.gradient.abs()) * Vec3::new(0.18, 0.14, 0.08);
                // The normal's length is spare on a spray. The integer
                // part gives the corner 2..5. Up to a quarter more records
                // sky occlusion. See sprig_corner in wind.wgsl.
                let right = if card.along.x >= 0.0 { 3.0 } else { 5.0 };
                let shelter = 0.25 * (1.0 - card.openness);
                for (at, normal, color, corner) in [
                    (-half, card.normal - curl, card.color - card.gradient, 2.0),
                    (waist + side, card.normal + roll, card.color, right),
                    (half, card.normal + curl, card.color + card.gradient, 4.0),
                    (waist - side, card.normal - roll, card.color, 8.0 - right),
                ] {
                    let (normal, color) = if spray {
                        // Lower leaves receive less warm light. Centre the tint
                        // at the kite's centroid to preserve mean crown colour.
                        let rise = (at.y - waist.y / 3.0) / length.max(1e-9);
                        (normal.normalize_or(card.normal), color + tint * rise)
                    } else {
                        (normal, color)
                    };
                    vertices.push(Vertex {
                        position: (card.centre + at).to_array(),
                        // Both kinds retain the same roughness in mesh.wgsl.
                        normal: (normal * if spray { corner + shelter } else { 0.45 }).to_array(),
                        color: color.to_array(),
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
/// is worth having, and returns where they are. `parts` lists each material's index range
/// and whether it is a leafy shoot. `radius` is that of the whole mesh.
/// Also identifies a standalone rooted crown for whole-tree handovers.
pub(crate) fn levels(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    parts: &[(Range<u32>, bool)],
    radius: f32,
    sizes: &[f32],
) -> (Vec<Level>, bool) {
    let last = indices.len() / 3;
    if sizes.is_empty() || last < 24 || radius <= 0.0 {
        return (Vec::new(), false);
    }
    let original = vertices.len();
    let mut state = State::default();
    for (part, (range, leafy)) in parts.iter().enumerate() {
        let kind = if *leafy { CardKind::Spray } else { CardKind::Other };
        state.add(vertices, &indices[range.start as usize..range.end as usize], part, kind);
    }
    // Before the first level the only pre-fitted cards here are leaflets.
    if state.cards.len() >= 96 {
        state.mark_trunk(vertices, radius);
    }
    let whole = state.trunk.is_some();
    let levels = if whole {
        // Reuse the source indices for the supporting wood. Even the
        // smallest old frond bases are still visible on a nearby trunk.
        let mut levels = Vec::new();
        let compact = state.cards.len() * 2 + state.shapes.iter().map(|s| s.triangles.len()).sum::<usize>();
        let last = if compact * 4 <= last * 3 {
            levels.push(state.write(vertices, indices, parts.len(), FROND_FULL, 2.0 * radius / FROND_FULL));
            compact
        } else {
            last
        };
        levels.extend(state.levels(vertices, indices, parts.len(), radius, last, (0.22, &FRONDS)));
        levels
    } else {
        state.levels(vertices, indices, parts.len(), radius, last, (DENSITY, sizes))
    };
    drop_unused(vertices, indices, original);
    (levels, whole)
}

/// The surveyed bank clumps consist of curved ribbons, plus the short
/// bracts on flowering rushes. Cluster neither the thin tips nor the two
/// sides of a blade. Follow the original bends with fewer pairs of points.
pub(crate) fn bank_levels(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) -> Option<Vec<Level>> {
    let (triangles, ranges) = pieces(vertices, indices.as_chunks::<3>().0);
    let steps = ranges.iter().map(|r| r.len() / 2).max()?;
    let tiers: &[(f32, usize, usize)] = match steps {
        12 => &[(120., 86, 4), (50., 41, 3), (25., 19, 2), (12., 9, 2), (6., 4, 1)],
        6 => &[(62., 13, 3), (27., 8, 2), (12., 4, 2), (6., 3, 1)],
        _ => return None,
    };
    let mut blades = Vec::new();
    for range in ranges {
        let piece = &triangles[range];
        if steps == 12 && piece.len() == 6 {
            continue; // Delicate bracts stay with the original close mesh.
        }
        if piece.len() != 2 * steps {
            return None;
        }
        let mut rows = vec![[piece[0][0], piece[0][1]]];
        for &[[a, b, c], [x, y, d]] in piece.as_chunks::<2>().0 {
            if [c, b] != [x, y] || rows.last()? != &[a, b] {
                return None;
            }
            rows.push([c, d]);
        }
        blades.push(rows);
    }
    if blades.len() <= tiers[0].1 {
        return None;
    }
    // One nested sample across the fans at every level. A missing
    // neighbour adds breadth, never height or displacement at the base.
    blades.sort_by_key(|strip| strip[0][0].reverse_bits());
    let mut levels = Vec::new();
    for &(pixels, count, segments) in tiers {
        let width = wurld_core::math::pow(blades.len() as f32 / count as f32, 0.695).min(7.0);
        let start = indices.len() as u32;
        for strip in &blades[..count] {
            for row in 0..=segments {
                let [a, b] = strip[row * steps / segments].map(|i| vertices[i as usize]);
                let centre = (v(a.position) + v(b.position)) * 0.5;
                let i = vertices.len() as u32;
                for mut corner in [a, b] {
                    corner.position = centre.lerp(v(corner.position), width).to_array();
                    vertices.push(corner);
                }
                if row > 0 {
                    indices.extend([i - 2, i - 1, i, i, i - 1, i + 1]);
                }
            }
        }
        let indices = start..indices.len() as u32;
        levels.push(Level {
            pixels,
            parts: vec![indices.clone()],
            indices,
        });
    }
    Some(levels)
}

/// A flower head shares one shoot. Simplifying its petals, filaments and
/// anthers independently leaves enlarged specks of pollen in mid-air.
/// Keep a scalloped outline on the actual axis of each corolla instead.
/// Small green strips support the flowers and the rest are companion leaves.
pub(crate) fn flower_level(vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>, radius: f32) -> Option<Level> {
    let (triangles, ranges) = pieces(vertices, indices.as_chunks::<3>().0);
    let mut degree = vec![0usize; vertices.len()];
    let mut heads = Vec::new();
    let mut strips = Vec::new();
    for range in ranges {
        let piece = &triangles[range];
        if piece.len() == 2 {
            let c = v(vertices[piece[0][0] as usize].color);
            if c.y > c.x {
                strips.push(piece);
            }
        } else if piece.len() >= 30 {
            // A separate disc per flower. The meeting point of all the
            // petals has the most incident triangles and bears the axis.
            for &i in piece.iter().flatten() {
                degree[i as usize] += 1;
            }
            let &i = piece.iter().flatten().max_by_key(|&&i| degree[i as usize])?;
            // In a survey head one sepal and two sides of the claw
            // join the hub per lobe. Leave other topologies alone.
            if !degree[i as usize].is_multiple_of(3) {
                return None;
            }
            let lobes = degree[i as usize] / 3;
            if !(3..=12).contains(&lobes) {
                return None;
            }
            let core = vertices[i as usize];
            heads.push((core, card(vertices, piece, 0)?, lobes));
        }
    }
    if heads.is_empty() {
        return None;
    }
    let mut support = Vec::new();
    let mut s = State::default();
    for strip in strips {
        let connected = strip.iter().flatten().any(|&i| {
            let p = v(vertices[i as usize].position);
            p.length_squared() < 0.000025
                || heads
                    .iter()
                    .any(|(hub, _, _)| p.distance_squared(v(hub.position)) < 0.000025)
        });
        if connected {
            support.extend_from_slice(strip);
        } else if let Some(leaf) = card(vertices, strip, 0) {
            s.cards.push(leaf);
        }
    }
    let pixel = radius / 16.0;
    thin(&mut s.cards, 24, pixel);
    let mut level = s.write(vertices, indices, 1, PRINT_PIXELS, pixel);
    indices.extend(support.into_iter().flatten());
    for (hub, flower, lobes) in heads {
        let n = v(hub.normal).normalize_or(flower.normal);
        let mut dir = (flower.along - n * n.dot(flower.along)).normalize_or(n.any_orthonormal_vector());
        let angle = std::f32::consts::PI / lobes as f32;
        let (sin, cos) = (wurld_core::math::sin(angle), wurld_core::math::cos(angle));
        // Match projected surface area. Recover part of the narrowing
        // of the tips and the sub-pixel spaces between neighbouring petals.
        let r = 1.27 * (flower.area / (lobes as f32 * sin * 0.47)).sqrt();
        let pigment = flower.color * Vec3::new(0.625, 0.60, 0.62);
        let base = vertices.len() as u32;
        let count = 2 * lobes as u32;
        vertices.push(Vertex {
            position: hub.position,
            normal: (n * 0.63).to_array(),
            color: (pigment * 0.75).to_array(),
        });
        for i in 0..count {
            let (edge, curl) = if i % 2 == 0 { (1.0, 0.06) } else { (0.47, 0.24) };
            vertices.push(Vertex {
                position: (v(hub.position) + (dir * edge + n * curl) * r).to_array(),
                normal: ((n + dir * 0.31).normalize_or(n) * 0.63).to_array(),
                color: pigment.to_array(),
            });
            indices.extend([base, base + 1 + i, base + 1 + (i + 1) % count]);
            dir = dir * cos + n.cross(dir) * sin;
        }
    }
    level.indices.end = indices.len() as u32;
    level.parts[0] = level.indices.clone();
    Some(level)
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
    /// Cumulative area: a tiny twig must not stand in for an entire leafy spray.
    cumulative: Vec<f32>,
    area: f32,
    triangles: usize,
}

impl Spray {
    pub fn printed(print: Print, part: usize, triangles: usize) -> Self {
        let card = print.card(part);
        Self {
            area: card.area,
            cumulative: vec![card.area],
            triangles,
            cards: vec![card],
        }
    }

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
        let mut area = 0.0;
        let cumulative = cards
            .iter()
            .map(|c| {
                area += c.area;
                area
            })
            .collect();
        Self {
            area,
            cumulative,
            triangles: mesh.indices.len() / 3,
            cards,
        }
    }
}

/// Approximate skylight through the actual branches. Splat their projected
/// leaf area once per tree template, then propagate the unobstructed fraction
/// downwards from the sky. Lateral taps admit light from gaps between boughs.
/// The full crown drives every level, so thinning cannot brighten the tree.
fn branch_light(cards: &mut [Card]) {
    if cards.len() < 32 {
        return;
    }
    const SIDE: usize = 20;
    const LAYER: usize = SIDE * SIDE;
    let bounds = Aabb::from_points(cards.iter().map(|c| &c.centre));
    let scale = (SIDE - 4) as f32 / bounds.size().max_element().max(0.1);
    let corners = |at: Vec3| {
        let p = ((at - bounds.min) * scale + 1.0).clamp(Vec3::ONE, Vec3::splat((SIDE - 3) as f32));
        let base = p.x as usize + SIDE * p.z as usize + LAYER * p.y as usize;
        let d = p - p.floor();
        let e = Vec3::ONE - d;
        let xz = [e.x * e.z, d.x * e.z, e.x * d.z, d.x * d.z];
        [0, 1, SIDE, SIDE + 1]
            .into_iter()
            .zip(xz)
            .flat_map(move |(i, weight)| [(base + i, weight * e.y), (base + i + LAYER, weight * d.y)])
    };
    let mut opacity = vec![0.0; LAYER * SIDE];
    for card in cards.iter() {
        // Half the area of randomly oriented sheets faces an incident
        // ray. Part of that light also scatters through the leaves.
        let amount = card.area * (0.4 * scale * scale);
        for (index, weight) in corners(card.centre) {
            opacity[index] += amount * weight;
        }
    }
    let mut sky = vec![1.0; opacity.len()];
    for y in (1..SIDE - 1).rev() {
        for z in 1..SIDE - 1 {
            for x in 1..SIDE - 1 {
                let i = x + z * SIDE + y * LAYER;
                let up = i + LAYER;
                let sides = sky[up - 1] + sky[up + 1] + sky[up - SIDE] + sky[up + SIDE];
                sky[i] = (0.5 * sky[up] + 0.125 * sides) / (1.0 + opacity[i]);
            }
        }
    }
    for card in cards {
        card.openness = corners(card.centre)
            .map(|(index, weight)| weight * sky[index])
            .sum::<f32>()
            .clamp(0.0, 1.0);
    }
}

/// Simpler copies of a whole plant: its wood and a sample of each spray. Leaves that stand
/// for others keep the way they face, so a crown is as rough and
/// as deep as it was. `leaves` are the sprays by number with their transforms and tints.
/// Returns vertices, indices and levels.
pub(crate) fn plant(
    wood: &Mesh,
    sprays: &[Spray],
    leaves: impl ExactSizeIterator<Item = (usize, Mat4, Vec3)>,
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
            CardKind::Limb,
        );
    }
    let mut last = wood.indices.len() / 3;
    // A sparse tree can afford several smaller, differently oriented leaves per spray.
    // Dense ones start with just one to avoid building geometry we would discard.
    let budget = (DENSITY_PLANT * PLANT[0] * PLANT[0] * 0.5) as usize;
    let per_spray = (budget / leaves.len().max(1)).clamp(1, 4);
    for (i, (spray, transform, tint)) in leaves.enumerate() {
        let spray = &sprays[spray];
        last += spray.triangles;
        if spray.cards.is_empty() {
            continue;
        }
        let count = per_spray.min(spray.cards.len());
        let stride = spray.area / count as f32;
        let offset = (mix32(i as u32 ^ 0x51ab) >> 8) as f32 * (1.0 / 16_777_216.0);
        let mut j = 0;
        while j < count {
            let first = j;
            let sample = (j as f32 + offset) * stride;
            let index = spray
                .cumulative
                .partition_point(|&a| a <= sample)
                .min(spray.cards.len() - 1);
            let card = spray.cards[index];
            j += 1;
            // A leaf large enough to span multiple strata is drawn just once.
            while j < count && (j as f32 + offset) * stride < spray.cumulative[index] {
                j += 1;
            }
            let along = transform.transform_vector3(card.along);
            let scale = along.length();
            let along = along / scale.max(1e-9);
            // Transform both axes, so a non-uniformly scaled spray keeps its projected area.
            let side = transform.transform_vector3(card.normal.cross(card.along));
            let normal = along.cross(side);
            let projected = stride * (j - first) as f32 * scale * normal.length();
            let area = THICK * projected;
            if area <= 1e-14 {
                continue;
            }
            if matches!(card.kind, CardKind::Shoot(..)) {
                state.cards.push(Card {
                    centre: transform.transform_point3(card.centre),
                    along,
                    normal: normal.normalize(),
                    length: scale * card.length,
                    area: projected,
                    color: card.color * tint,
                    ..card
                });
                continue;
            }
            // At canopy scale an entire spray should not become a single giant needle. Keep
            // leaf proportions within the spread of an actual cluster.
            let aspect = (card.length * card.length / card.area.max(1e-12)).clamp(1.2, 5.0);
            let normal = normal.normalize();
            state.cards.push(Card {
                part: card.part,
                centre: transform.transform_point3(card.centre),
                along,
                normal,
                length: (area * aspect).sqrt(),
                area,
                color: card.color * tint,
                waist: card.waist,
                gradient: card.gradient * tint,
                kind: CardKind::Spray,
                openness: 1.0,
            });
        }
    }
    if !state.cards.is_empty() && state.cards.iter().all(|c| matches!(c.kind, CardKind::Shoot(..))) {
        state.mark_trunk(&vertices, radius);
    }
    branch_light(&mut state.cards);
    let mut indices = Vec::new();
    let mut levels = state.levels(
        &mut vertices,
        &mut indices,
        parts,
        radius,
        last,
        (DENSITY_PLANT, &PLANT),
    );
    if levels.is_empty() && last > 0 {
        // A sparse plant can already cost less than the smallest target. It still needs
        // one drawable copy, otherwise it would have no GPU buffers at any distance.
        let pixels = PLANT[PLANT.len() - 1];
        levels.push(state.write(&mut vertices, &mut indices, parts, pixels, 2.0 * radius / pixels));
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn blade() -> [Vertex; 3] {
        [
            ([-0.01, 0.0, 0.0], 0.4),
            ([0.01, 0.0, 0.0], 0.4),
            ([0.0, 0.1, 0.0], 1.0),
        ]
        .map(|(position, shade)| Vertex {
            position,
            normal: Vec3::Z.to_array(),
            color: [shade; 3],
        })
    }

    #[test]
    fn bank_ribbons_keep_their_bend_taper_and_tip_colour() {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for i in 0..26 {
            for j in 0..=6 {
                let t = j as f32 / 6.0;
                let k = vertices.len() as u32;
                for sign in [-1.0, 1.0] {
                    vertices.push(Vertex {
                        position: [i as f32 + sign * (0.02 - t * 0.019), t, t * t],
                        normal: Vec3::Z.to_array(),
                        color: [t; 3],
                    });
                }
                if j > 0 {
                    indices.extend([k - 2, k - 1, k, k, k - 1, k + 1]);
                }
            }
        }
        let mut broken = indices.clone();
        broken.swap(3, 4);
        assert!(bank_levels(&mut vertices, &mut broken).is_none());
        let levels = bank_levels(&mut vertices, &mut indices).unwrap();
        assert_eq!(levels[0].triangles(), 78);
        let at = indices[levels[0].indices.start as usize] as usize;
        let b = &vertices[at..at + 8];
        assert!(b[2].position[2] < 0.15 && b[4].position[2] > 0.4);
        assert_eq!(b[0].color, [0.0; 3]);
        assert_eq!(b[6].color, [1.0; 3]);
        assert!(b[7].position[0] - b[6].position[0] < 0.1 * (b[1].position[0] - b[0].position[0]));
        assert!(levels.windows(2).all(|pair| pair[0].triangles() > pair[1].triangles()));
    }

    #[test]
    fn blossom_keeps_the_throat_and_petal_count_without_magnifying_anthers() {
        let mut vertices = vec![Vertex {
            position: [0.0, 0.1, 0.0],
            normal: Vec3::Y.to_array(),
            color: [0.8, 0.04, 0.02],
        }];
        let mut indices = Vec::new();
        for ring in [0.019, 0.05] {
            for i in 0..15 {
                let a = std::f32::consts::TAU * i as f32 / 15.0;
                vertices.push(Vertex {
                    position: [ring * wurld_core::math::cos(a), 0.1, ring * wurld_core::math::sin(a)],
                    ..vertices[0]
                });
            }
        }
        for i in 1..=15 {
            let j = i % 15 + 1;
            indices.extend([0, j, i, i, j, i + 15, i + 15, j, j + 15]);
        }
        // A small, disconnected yellow triangle next to the flower.
        vertices.extend(blade().map(|point| Vertex {
            color: [1.0, 0.9, 0.3],
            ..point
        }));
        indices.extend([31, 32, 33]);
        let first = indices.len();
        let level = flower_level(&mut vertices, &mut indices, 0.08).unwrap();
        assert_eq!(level.triangles(), 10);
        assert_eq!(level.indices.start as usize, first);
        assert_eq!(level.pixels, PRINT_PIXELS);
        for tri in indices[first..].as_chunks::<3>().0 {
            assert_eq!(vertices[tri[0] as usize].position, vertices[0].position);
            for &i in tri {
                let c = vertices[i as usize].color;
                assert!(c[0] > 4.0 * c[1]);
            }
        }
        let mut strip = vec![0, 1, 2];
        assert!(flower_level(&mut vertices, &mut strip, 0.08).is_none());
        assert_eq!(strip, [0, 1, 2]);
    }

    #[test]
    fn printed_spray_preserves_root_axes_and_pigment_at_tree_scale() {
        let print = Print {
            layer: 15,
            cover: 0.12,
            tint: Vec3::new(0.3, 0.5, 0.1),
            centre: wurld_core::Vec2::new(0.08, 0.46),
            size: wurld_core::Vec2::new(0.67, 0.82),
        };
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let level = print.level(&mut vertices, &mut indices, &[(0..3, false), (3..6, true)]);
        assert_eq!(level.parts, [0..0, 0..6]);
        let wood = Mesh {
            vertices: &[],
            indices: &[],
            parts: vec![],
        };
        let transform = Mat4::from_cols(
            Vec3::Z.extend(0.0),
            (Vec3::Y * 2.0).extend(0.0),
            (-Vec3::X).extend(0.0),
            Vec3::ONE.extend(1.0),
        );
        let tint = Vec3::new(0.8, 0.5, 0.7);
        let (whole, _, _) = plant(
            &wood,
            &[Spray::printed(print, 0, 2000)],
            std::iter::once((0, transform, tint)),
            1,
            3.0,
        );
        assert_eq!(whole.len(), vertices.len());
        for (i, (a, b)) in whole.iter().zip(&vertices).enumerate() {
            assert!((v(a.position) - transform.transform_point3(v(b.position))).length() < 1e-6);
            assert_eq!(v(a.color), tint * print.tint);
            assert_eq!(v(a.normal).length().round() as usize, 62 + i);
        }
    }

    #[test]
    fn thinning_a_printed_crown_compacts_the_overlap_and_keeps_the_layer() {
        let print = Print {
            layer: 13,
            cover: 0.17,
            tint: Vec3::ONE,
            centre: wurld_core::Vec2::Y * 0.5,
            size: wurld_core::Vec2::ONE,
        };
        let mut cards = vec![print.card(0); 256];
        for (step, count) in [64, 16, 4].into_iter().enumerate() {
            thin(&mut cards, count, 0.1);
            let card = cards[0];
            let CardKind::Shoot(_, shoots) = card.kind else {
                panic!("lost print")
            };
            let (mut verts, mut indices) = (Vec::new(), Vec::new());
            print.write(&card, shoots, &mut verts, &mut indices);
            let span = v(verts[1].position).distance(v(verts[0].position));
            assert!(span < card.length * 0.8 && span > card.length * 0.4);
            for vtx in &verts {
                let key = (v(vtx.normal).length().round() as u32 - 2) / 4;
                assert_eq!(key % 16, 13);
                assert_eq!(key / 16, step as u32 + 1);
            }
        }
    }

    #[test]
    fn leaflet_lods_stay_attached_to_the_rib_and_retain_projected_area() {
        let mut vertices = Vec::new();
        let mut source = Vec::new();
        for i in 0..128 {
            let base = vertices.len() as u32;
            for (y, r) in [(0.0, 0.012), (0.2, 0.019), (0.4, 0.013), (0.6, 0.0015)] {
                for sign in [-1.0, 1.0] {
                    vertices.push(Vertex {
                        position: [sign * r, y, i as f32 * 0.02],
                        normal: Vec3::Z.to_array(),
                        color: [0.3 + 0.5 * y; 3],
                    });
                }
            }
            for a in [base, base + 2, base + 4] {
                source.extend([a, a + 2, a + 1, a + 1, a + 2, a + 3]);
            }
        }
        let mut state = State::default();
        state.add(&vertices, &source, 0, CardKind::Spray);
        assert!(state.shapes.is_empty());
        assert_eq!(state.cards.len(), 128);
        let area: f32 = state.cards.iter().map(|c| c.area).sum();
        thin(&mut state.cards, 64, 0.035);
        assert_eq!(state.cards.len(), 64);
        let (mut reduced, mut indices) = (Vec::new(), Vec::new());
        let level = state.write(&mut reduced, &mut indices, 1, 256.0, 0.035);
        assert_eq!(level.triangles(), 128);
        for q in reduced.as_chunks::<4>().0 {
            assert!(q[0].position[1].abs() < 1e-6);
            assert!((q[2].position[1] - 0.6).abs() < 1e-6);
            assert!(q[0].position[0].abs() > q[2].position[0].abs());
            assert!(q[0].color[0] < q[2].color[0]);
            assert!(q.iter().all(|p| v(p.normal).length() < 1.0));
        }
        let actual: f32 = indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| cross(&reduced, t).length() * 0.5)
            .sum();
        assert!((area - actual).abs() < area * 1e-4);
        let mut solid = State::default();
        solid.add(&vertices, &source, 0, CardKind::Other);
        assert!(solid.cards.is_empty());

        // A ribbon mesh by itself is not a tree. A rooted stem adds
        // one intact intermediate copy before the other levels thin.
        let leaves = source.len() as u32;
        let (_, whole) = levels(
            &mut vertices.clone(),
            &mut source.clone(),
            &[(0..leaves, true)],
            4.0,
            &MESH,
        );
        assert!(!whole);
        let start = vertices.len() as u32;
        for y in [-0.1, 4.0] {
            for (x, z) in [(-0.1, -0.1), (0.1, -0.1), (0.1, 0.1), (-0.1, 0.1)] {
                vertices.push(Vertex {
                    position: [x, y, z],
                    normal: Vec3::X.to_array(),
                    color: [0.18; 3],
                });
            }
        }
        for i in 0..4 {
            let a = start + i;
            let b = start + (i + 1) % 4;
            source.extend([a, b, a + 4, b, b + 4, a + 4]);
        }
        let end = source.len() as u32;
        let parts = [(0..leaves, true), (leaves..end, false)];
        let (copies, whole) = levels(&mut vertices, &mut source, &parts, 4.0, &MESH);
        assert!(whole);
        let first = &copies[0];
        assert_eq!(first.pixels, FROND_FULL);
        assert_eq!(first.triangles(), 128 * 2 + 8);
        assert_eq!(
            source[first.parts[1].start as usize..first.parts[1].end as usize],
            source[leaves as usize..end as usize]
        );
        assert!(
            copies
                .windows(2)
                .all(|p| p[0].pixels > p[1].pixels && p[0].triangles() > p[1].triangles())
        );
    }

    #[test]
    fn repeated_thinning_preserves_blade_height_and_colour_gradient() {
        let original = card(&blade(), &[[0, 1, 2]], 0).unwrap();
        let mut cards = vec![original; 256];
        for budget in [64, 16, 4] {
            thin(&mut cards, budget, 0.05);
            assert_eq!(cards.len(), budget);
            assert!(
                cards
                    .iter()
                    .all(|c| c.length == original.length && c.centre == original.centre)
            );
        }
        let state = State {
            cards,
            ..State::default()
        };
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        state.write(&mut vertices, &mut indices, 1, 8.0, 0.05);
        assert!(vertices[0].position[1].abs() < 1e-6);
        assert!((vertices[2].position[1] - 0.1).abs() < 1e-6);
        assert!(vertices[0].color[0] < vertices[2].color[0]);
    }

    #[test]
    fn a_measured_trunk_survives_at_the_same_cost_as_two_sheltered_prints() {
        let vertices: Vec<_> = [-0.5, 6.0]
            .into_iter()
            .flat_map(|y| {
                [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, z)| Vertex {
                    position: [0.1 * y + x * 0.3, y, z * 0.3],
                    normal: Vec3::X.to_array(),
                    color: [0.15; 3],
                })
            })
            .collect();
        let mut faces = Vec::new();
        for i in 0..4 {
            let j = (i + 1) % 4;
            faces.extend([[i, j, i + 4], [j, j + 4, i + 4]]);
        }
        let mut stem = State::default();
        stem.add(&vertices, faces.as_flattened(), 0, CardKind::Other);
        stem.add(&vertices, &[4, 5, 6], 0, CardKind::Other);
        stem.add(&vertices, &[4, 5, 6], 1, CardKind::Other);
        stem.mark_trunk(&vertices, 7.0);
        assert!(stem.shapes[0].kind == CardKind::Trunk);
        assert!(stem.shapes[1].kind == CardKind::Limb);
        assert!(stem.shapes[2].kind == CardKind::Other);
        let trunk = stem.trunk.unwrap();
        assert!((trunk.top.x - 0.6).abs() < 1e-5 && trunk.base.y < 0.0);
        assert!(trunk.lower > trunk.upper && trunk.upper > 0.25);
        let mut elevated = vertices.clone();
        for v in &mut elevated {
            v.position[1] += 2.0;
        }
        assert!(Trunk::measure(&elevated, &faces, 7.0).is_none());
        let print = Print {
            layer: 1,
            cover: 0.18,
            tint: Vec3::ONE,
            centre: wurld_core::Vec2::Y * 0.5,
            size: wurld_core::Vec2::ONE,
        };
        let state = State {
            trunk: Some(trunk),
            cards: vec![print.card(1); 14],
            ..State::default()
        };
        let (mut verts, mut indices) = (Vec::new(), Vec::new());
        let out = state.write(&mut verts, &mut indices, 2, 12.0, 1.0);
        assert_eq!(out.triangles(), 28);
        assert!(out.parts[0].is_empty());
        let wood: Vec<_> = verts.iter().filter(|p| v(p.normal).length() < 1.5).collect();
        assert_eq!(wood.len(), 8);
        for axis in [0, 2] {
            assert!(wood.iter().any(|p| p.position[1] < 0.0 && p.position[axis] < -0.2));
            assert!(wood.iter().any(|p| p.position[1] < 0.0 && p.position[axis] > 0.2));
        }
    }

    #[test]
    fn grouped_shoots_share_light_only_with_the_same_material() {
        let print = Print {
            layer: 1,
            cover: 0.18,
            tint: Vec3::ONE,
            centre: wurld_core::Vec2::Y * 0.5,
            size: wurld_core::Vec2::ONE,
        };
        let mut cards = vec![print.card(0); 16];
        for (i, card) in cards.iter_mut().enumerate() {
            card.part = usize::from(i >= 8);
            card.color = if i >= 8 {
                Vec3::Y
            } else if i % 2 == 0 {
                Vec3::Z
            } else {
                Vec3::X
            };
            card.openness = (i % 2) as f32;
        }
        thin(&mut cards, 4, 0.1);
        assert_eq!(cards.len(), 4);
        assert!(cards[0].color.z > 0.1 && cards[0].color.x > 0.1);
        assert!(cards[0].openness < 0.95 && cards[0].openness > 0.05);
        assert!(cards[2..].iter().all(|c| c.color.x == 0.0 && c.color.z == 0.0));
    }

    #[test]
    fn a_simplified_shoot_prints_only_its_leaves_and_does_not_inflate_the_wood() {
        let mut vertices = blade().to_vec();
        // Same source geometry, different material classifications.
        let mut state = State::default();
        state.add(&vertices, &[0, 1, 2], 0, CardKind::Spray);
        state.add(&vertices, &[0, 1, 2], 1, CardKind::Limb);
        state.step(&mut vertices, 24, 0.1);
        let mut indices = Vec::new();
        let out = state.write(&mut vertices, &mut indices, 2, 12.0, 0.1);
        for (part, range) in out.parts.into_iter().enumerate() {
            assert_eq!(range.len(), 6);
            for i in range {
                let marker = v(vertices[indices[i as usize] as usize].normal).length();
                assert_eq!(marker > 1.5, part == 0);
            }
        }
        let limb = state.cards[1];
        let mut wood = vec![limb; 128];
        thin(&mut wood, 5, 0.1);
        assert_eq!(wood.len(), 5);
        assert!(wood.iter().all(|c| c.area == limb.area && c.length == limb.length));
    }

    #[test]
    fn boughs_shelter_leaves_below_them_and_preserve_the_corner_code() {
        let probe = Card {
            centre: Vec3::ZERO,
            kind: CardKind::Spray,
            area: 1e-5,
            ..card(&blade(), &[[0, 1, 2]], 0).unwrap()
        };
        let mut cards = vec![
            probe,
            Card {
                centre: Vec3::X,
                ..probe
            },
        ];
        cards.extend(
            [Card {
                centre: 0.0625 * Vec3::Y,
                area: 0.005,
                ..probe
            }; 32],
        );
        branch_light(&mut cards);
        assert!(cards[1].openness > 0.95);
        assert!(cards[0].openness + 0.3 < cards[1].openness);
        let state = State {
            cards: vec![cards[0]],
            ..State::default()
        };
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        state.write(&mut vertices, &mut indices, 1, 32.0, 1.0);
        for (i, vertex) in vertices.iter().enumerate() {
            let code = v(vertex.normal).length();
            assert_eq!(code.round() as usize, i + 2);
            let openness = 1.0 - 4.0 * (code - code.round());
            assert!((openness - cards[0].openness).abs() < 1e-5);
        }
    }

    #[test]
    fn a_spray_rolls_both_normals_without_losing_coverage_or_mean_colour() {
        let spray = Card {
            part: 0,
            centre: Vec3::ZERO,
            along: Vec3::Y,
            normal: Vec3::Z,
            length: 1.0,
            area: 0.5,
            color: Vec3::new(0.7, 0.8, 0.5),
            waist: 0.18,
            gradient: Vec3::new(0.7, 0.0, -0.3),
            kind: CardKind::Spray,
            openness: 1.0,
        };
        let state = State {
            cards: vec![spray],
            ..State::default()
        };
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let level = state.write(&mut vertices, &mut indices, 1, 32.0, 1.0);
        assert_eq!(level.triangles(), 2);
        assert_eq!(vertices.len(), 4);
        let normal = |i: usize| v(vertices[i].normal).normalize();
        assert!(normal(0).y < -0.1 && normal(2).y > 0.1);
        assert!(normal(1).x < -0.1 && normal(3).x > 0.1);
        for (i, vertex) in vertices.iter().enumerate() {
            let marker = v(vertex.normal).length();
            assert!((marker - (2 + i) as f32).abs() < 1e-5 && normal(i).z > 0.8);
        }
        assert!(vertices[0].color[1] < vertices[2].color[1]);
        assert_eq!(vertices[0].color[0], 0.0);
        let mut area = 0.0;
        let mut colour = Vec3::ZERO;
        for triangle in indices.as_chunks::<3>().0 {
            let a = cross(&vertices, triangle).length() * 0.5;
            area += a;
            for &i in triangle {
                colour += v(vertices[i as usize].color) * (a / 3.0);
            }
        }
        assert!((area - spray.area).abs() < 1e-6);
        assert!((colour / area - spray.color).length() < 1e-6);
    }

    #[test]
    fn an_already_sparse_plant_still_gets_buffers() {
        let wood = Mesh {
            vertices: &[],
            indices: &[],
            parts: Vec::new(),
        };
        let leaves = Spray::new(&Mesh {
            vertices: &blade(),
            indices: &[0, 1, 2],
            parts: vec![(0..3, 0)],
        });
        let placements = (0..32).map(|_| (0, Mat4::IDENTITY, Vec3::ONE));
        let (vertices, indices, levels) = plant(&wood, &[leaves], placements, 1, 1.0);
        assert_eq!(levels.len(), 1);
        assert!(levels[0].triangles() > 0);
        assert!(indices.iter().all(|&i| (i as usize) < vertices.len()));
    }

    #[test]
    fn thinning_preserves_large_pieces_and_spends_the_card_budget() {
        let small = card(&blade(), &[[0, 1, 2]], 0).unwrap();
        let mut cards = vec![small; 1024];
        for i in 0..8 {
            let mut large = small;
            large.area *= (2048 >> i) as f32;
            large.part = 1;
            cards.push(large);
        }
        thin(&mut cards, 100, 0.1);
        assert_eq!(cards.len(), 100);
        assert_eq!(cards.iter().filter(|c| c.part == 1).count(), 8);
    }
}
