//! A bounding volume hierarchy built with binned surface-area splits. The
//! same tree serves triangles, curve segments, spheres and instances.

use wurld_core::{Aabb, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub min: Vec3,
    pub max: Vec3,
    /// For a leaf, the first item in [`Bvh::order`]; otherwise the left child (the right is next to it).
    pub first: u32,
    /// Number of items; 0 marks an inner node.
    pub count: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Bvh {
    pub nodes: Vec<Node>,
    /// Item indices in leaf order.
    pub order: Vec<u32>,
}

const BINS: usize = 12;
const LEAF: usize = 4;

fn area(min: Vec3, max: Vec3) -> f32 {
    let d = (max - min).max(Vec3::ZERO);
    d.x * d.y + d.y * d.z + d.z * d.x
}

impl Bvh {
    /// Builds a tree over items given by their bounds.
    pub fn build(bounds: &[Aabb]) -> Self {
        let mut bvh = Bvh {
            nodes: Vec::with_capacity(bounds.len() / 2 + 2),
            order: (0..bounds.len() as u32).collect(),
        };
        if bounds.is_empty() {
            return bvh;
        }
        let centres: Vec<Vec3> = bounds.iter().map(|b| (b.min + b.max) * 0.5).collect();
        bvh.nodes.push(Node {
            min: Vec3::ZERO,
            max: Vec3::ZERO,
            first: 0,
            count: bounds.len() as u32,
        });
        // Explicit stack: deep trees must not overflow the call stack.
        let mut stack = vec![0usize];
        while let Some(index) = stack.pop() {
            let (first, count) = (bvh.nodes[index].first as usize, bvh.nodes[index].count as usize);
            let items = &mut bvh.order[first..first + count];
            let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            let (mut cmin, mut cmax) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            for &i in items.iter() {
                min = min.min(bounds[i as usize].min);
                max = max.max(bounds[i as usize].max);
                cmin = cmin.min(centres[i as usize]);
                cmax = cmax.max(centres[i as usize]);
            }
            bvh.nodes[index].min = min;
            bvh.nodes[index].max = max;
            if count <= LEAF {
                continue;
            }
            let extent = cmax - cmin;
            let mut best = (f32::MAX, 0usize, 0usize);
            for axis in 0..3 {
                if extent[axis] <= 0.0 {
                    continue;
                }
                let scale = BINS as f32 / extent[axis];
                let mut bin_min = [Vec3::splat(f32::MAX); BINS];
                let mut bin_max = [Vec3::splat(f32::MIN); BINS];
                let mut bin_count = [0u32; BINS];
                for &i in items.iter() {
                    let b = (((centres[i as usize][axis] - cmin[axis]) * scale) as usize).min(BINS - 1);
                    bin_min[b] = bin_min[b].min(bounds[i as usize].min);
                    bin_max[b] = bin_max[b].max(bounds[i as usize].max);
                    bin_count[b] += 1;
                }
                let mut right_cost = [0.0f32; BINS];
                let (mut rmin, mut rmax, mut n) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN), 0);
                for b in (1..BINS).rev() {
                    rmin = rmin.min(bin_min[b]);
                    rmax = rmax.max(bin_max[b]);
                    n += bin_count[b];
                    right_cost[b] = if n == 0 { 0.0 } else { n as f32 * area(rmin, rmax) };
                }
                let (mut lmin, mut lmax, mut n) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN), 0);
                for b in 0..BINS - 1 {
                    lmin = lmin.min(bin_min[b]);
                    lmax = lmax.max(bin_max[b]);
                    n += bin_count[b];
                    if n == 0 || n as usize == count {
                        continue;
                    }
                    let cost = n as f32 * area(lmin, lmax) + right_cost[b + 1];
                    if cost < best.0 {
                        best = (cost, axis, b + 1);
                    }
                }
            }
            let mid = if best.0 == f32::MAX {
                // All centres coincide: split down the middle.
                count / 2
            } else {
                let (_, axis, split) = best;
                let scale = BINS as f32 / extent[axis];
                let side = |i: u32| (((centres[i as usize][axis] - cmin[axis]) * scale) as usize).min(BINS - 1) < split;
                let (mut a, mut b) = (0, count);
                while a < b {
                    if side(items[a]) {
                        a += 1;
                    } else {
                        b -= 1;
                        items.swap(a, b);
                    }
                }
                a
            };
            if mid == 0 || mid == count {
                continue;
            }
            // Keep big leaves only when splitting would not pay.
            if best.0 != f32::MAX && count <= 2 * LEAF && best.0 >= count as f32 * area(min, max) {
                continue;
            }
            let left = bvh.nodes.len();
            bvh.nodes.push(Node {
                min: Vec3::ZERO,
                max: Vec3::ZERO,
                first: first as u32,
                count: mid as u32,
            });
            bvh.nodes.push(Node {
                min: Vec3::ZERO,
                max: Vec3::ZERO,
                first: (first + mid) as u32,
                count: (count - mid) as u32,
            });
            bvh.nodes[index].first = left as u32;
            bvh.nodes[index].count = 0;
            stack.push(left);
            stack.push(left + 1);
        }
        bvh
    }

    pub fn bounds(&self) -> Aabb {
        match self.nodes.first() {
            Some(root) => Aabb::new(root.min, root.max),
            None => Aabb::default(),
        }
    }

    /// Visits the items whose boxes the ray enters before `*t_max`, nearest
    /// boxes first. `visit` may shorten `*t_max`; returning `true` stops.
    #[inline]
    pub fn traverse(
        &self,
        origin: Vec3,
        inv_dir: Vec3,
        t_min: f32,
        t_max: &mut f32,
        mut visit: impl FnMut(u32, &mut f32) -> bool,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        // `f32::min` and `max` also sort out NaNs, at several instructions each; no NaN can
        // arise here (see `inverse_direction`), so plain comparisons do, at one instruction each.
        #[inline(always)]
        fn lo(a: f32, b: f32) -> f32 {
            if a < b { a } else { b }
        }
        #[inline(always)]
        fn hi(a: f32, b: f32) -> f32 {
            if a > b { a } else { b }
        }
        let slab = |node: &Node, t_max: f32| -> f32 {
            let (x0, x1) = ((node.min.x - origin.x) * inv_dir.x, (node.max.x - origin.x) * inv_dir.x);
            let (y0, y1) = ((node.min.y - origin.y) * inv_dir.y, (node.max.y - origin.y) * inv_dir.y);
            let (z0, z1) = ((node.min.z - origin.z) * inv_dir.z, (node.max.z - origin.z) * inv_dir.z);
            let near = hi(hi(lo(x0, x1), lo(y0, y1)), hi(lo(z0, z1), t_min));
            let far = lo(lo(hi(x0, x1), hi(y0, y1)), lo(hi(z0, z1), t_max));
            if near <= far { near } else { f32::MAX }
        };
        if slab(&self.nodes[0], *t_max) == f32::MAX {
            return false;
        }
        // Nodes still to visit, each with the distance at which the ray enters it.
        let mut stack = [(0u32, 0.0f32); 64];
        let mut top = 0usize;
        let mut current = 0u32;
        loop {
            let node = &self.nodes[current as usize];
            if node.count > 0 {
                for &item in &self.order[node.first as usize..(node.first + node.count) as usize] {
                    if visit(item, t_max) {
                        return true;
                    }
                }
            } else {
                let (a, b) = (node.first, node.first + 1);
                let (ta, tb) = (
                    slab(&self.nodes[a as usize], *t_max),
                    slab(&self.nodes[b as usize], *t_max),
                );
                let (near, far, t_far) = if ta <= tb { (a, b, tb) } else { (b, a, ta) };
                if lo(ta, tb) != f32::MAX {
                    if t_far != f32::MAX && top < stack.len() {
                        stack[top] = (far, t_far);
                        top += 1;
                    }
                    current = near;
                    continue;
                }
            }
            // Pop until a node is still within reach.
            loop {
                if top == 0 {
                    return false;
                }
                top -= 1;
                let (node, enters) = stack[top];
                if enters <= *t_max {
                    current = node;
                    break;
                }
            }
        }
    }
}

/// `1 / d` per axis, with zeros replaced by a huge number of the right sign.
#[inline]
pub fn inverse_direction(d: Vec3) -> Vec3 {
    let inv = |v: f32| if v.abs() < 1e-20 { 1e20f32.copysign(v) } else { 1.0 / v };
    Vec3::new(inv(d.x), inv(d.y), inv(d.z))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::Rng;

    #[test]
    fn finds_the_same_boxes_as_brute_force() {
        let mut rng = Rng::new(3);
        let boxes: Vec<Aabb> = (0..500)
            .map(|_| {
                let c = Vec3::new(rng.range(-10.0, 10.0), rng.range(-10.0, 10.0), rng.range(-10.0, 10.0));
                let r = Vec3::splat(rng.range(0.05, 0.6));
                Aabb::new(c - r, c + r)
            })
            .collect();
        let bvh = Bvh::build(&boxes);
        assert_eq!(bvh.order.len(), 500);
        let hit = |b: &Aabb, o: Vec3, inv: Vec3| {
            let (t0, t1) = ((b.min - o) * inv, (b.max - o) * inv);
            t0.min(t1).max_element().max(0.0) <= t0.max(t1).min_element()
        };
        for _ in 0..200 {
            let o = Vec3::new(rng.range(-12.0, 12.0), rng.range(-12.0, 12.0), -15.0);
            let d = (Vec3::new(rng.range(-5.0, 5.0), rng.range(-5.0, 5.0), 0.0) - o).normalize();
            let inv = inverse_direction(d);
            let mut found = Vec::new();
            let mut t_max = f32::MAX;
            bvh.traverse(o, inv, 0.0, &mut t_max, |i, _| {
                if hit(&boxes[i as usize], o, inv) {
                    found.push(i);
                }
                false
            });
            found.sort_unstable();
            let expect: Vec<u32> = (0..500).filter(|&i| hit(&boxes[i as usize], o, inv)).collect();
            assert_eq!(found, expect);
        }
    }

    #[test]
    fn handles_empty_and_identical_items() {
        assert!(Bvh::build(&[]).nodes.is_empty());
        let same = vec![Aabb::new(Vec3::ZERO, Vec3::ONE); 100];
        let bvh = Bvh::build(&same);
        let mut count = 0;
        let mut t = f32::MAX;
        bvh.traverse(
            Vec3::new(0.5, 0.5, -1.0),
            inverse_direction(Vec3::Z),
            0.0,
            &mut t,
            |_, _| {
                count += 1;
                false
            },
        );
        assert_eq!(count, 100);
    }
}
