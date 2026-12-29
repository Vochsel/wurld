//! Triangles and round curves in one tree, with linear motion over the shutter.
use rayon::prelude::*;
use wurld_core::Vec3;

#[derive(Clone, Copy)]
pub struct Prim {
    pub v: [u32; 3],
    /// Radius of a curve segment; negative for a triangle.
    pub r: f32,
    pub mat: u16,
    pub obj: u16,
}

#[derive(Clone, Copy)]
struct Node {
    lo: [f32; 3],
    first: u32,
    hi: [f32; 3],
    count: u32,
}

#[derive(Clone, Copy)]
pub struct Hit {
    pub t: f32,
    pub prim: u32,
    pub u: f32,
    pub v: f32,
}

#[derive(Default)]
pub struct Bvh {
    nodes: Vec<Node>,
    pub prims: Vec<Prim>,
    pub ids: Vec<u32>,
    pub p: Vec<Vec3>,
    pub m: Vec<Vec3>,
}

#[derive(Clone, Copy)]
struct Box3(Vec3, Vec3);
impl Box3 {
    const NONE: Box3 = Box3(Vec3::MAX, Vec3::MIN);
    fn add(&mut self, b: Box3) {
        self.0 = self.0.min(b.0);
        self.1 = self.1.max(b.1);
    }
    fn area(&self) -> f32 {
        let d = (self.1 - self.0).max(Vec3::ZERO);
        d.x * d.y + d.y * d.z + d.z * d.x
    }
}

type Item = (Box3, Vec3, u32);

fn build(items: &mut [Item], base: usize) -> Vec<Node> {
    let mut all = Box3::NONE;
    let mut mid = Box3::NONE;
    for i in items.iter() {
        all.add(i.0);
        mid.add(Box3(i.1, i.1));
    }
    let node = |first: u32, count: u32| Node {
        lo: all.0.to_array(),
        hi: all.1.to_array(),
        first,
        count,
    };
    let n = items.len();
    let size = mid.1 - mid.0;
    if n <= 3 || size.max_element() < 1e-9 {
        return vec![node(base as u32, n as u32)];
    }
    const BINS: usize = 16;
    let mut best = (f32::MAX, 0, 0.0);
    for axis in 0..3 {
        if size[axis] < 1e-9 {
            continue;
        }
        let k = BINS as f32 * 0.9999 / size[axis];
        let mut bins = [(Box3::NONE, 0usize); BINS];
        for i in items.iter() {
            let b = ((i.1[axis] - mid.0[axis]) * k) as usize;
            bins[b].0.add(i.0);
            bins[b].1 += 1;
        }
        let mut right = [0.0f32; BINS];
        let (mut b, mut c) = (Box3::NONE, 0);
        for i in (1..BINS).rev() {
            b.add(bins[i].0);
            c += bins[i].1;
            right[i] = if c == 0 { 0.0 } else { b.area() * c as f32 };
        }
        let (mut b, mut c) = (Box3::NONE, 0);
        for i in 0..BINS - 1 {
            b.add(bins[i].0);
            c += bins[i].1;
            if c == 0 || c == n {
                continue;
            }
            let cost = b.area() * c as f32 + right[i + 1];
            if cost < best.0 {
                best = (cost, axis, mid.0[axis] + (i + 1) as f32 / k);
            }
        }
    }
    if best.0 == f32::MAX || (n <= 6 && best.0 >= all.area() * n as f32) {
        return vec![node(base as u32, n as u32)];
    }
    let (axis, at) = (best.1, best.2);
    let mut s = 0;
    for i in 0..n {
        if items[i].1[axis] < at {
            items.swap(i, s);
            s += 1;
        }
    }
    if s == 0 || s == n {
        s = n / 2;
    }
    let (l, r) = items.split_at_mut(s);
    let (a, b) = if n > 20_000 {
        rayon::join(|| build(l, base), || build(r, base + s))
    } else {
        (build(l, base), build(r, base + s))
    };
    // Left child follows its parent; `first` holds the offset to the right one.
    let mut out = Vec::with_capacity(1 + a.len() + b.len());
    out.push(node(1 + a.len() as u32, 0));
    out.extend(a);
    out.extend(b);
    out
}

impl Bvh {
    pub fn new(p: Vec<Vec3>, m: Vec<Vec3>, prims: Vec<Prim>) -> Self {
        let mut items: Vec<Item> = prims
            .par_iter()
            .enumerate()
            .map(|(i, q)| {
                let mut b = Box3::NONE;
                let n = if q.r < 0.0 { 3 } else { 2 };
                for &v in &q.v[..n] {
                    for x in [p[v as usize], p[v as usize] + m[v as usize]] {
                        b.add(Box3(x - q.r.max(0.0), x + q.r.max(0.0)));
                    }
                }
                (b, (b.0 + b.1) * 0.5, i as u32)
            })
            .collect();
        let nodes = if items.is_empty() { vec![] } else { build(&mut items, 0) };
        let ids: Vec<u32> = items.iter().map(|i| i.2).collect();
        let prims = ids.iter().map(|&i| prims[i as usize]).collect();
        Self {
            nodes,
            prims,
            ids,
            p,
            m,
        }
    }

    pub fn at(&self, v: u32, time: f32) -> Vec3 {
        self.p[v as usize] + self.m[v as usize] * time
    }

    /// The nearest hit. With `any` set, the first one found. `skip(material)` ignores a primitive.
    pub fn trace(&self, o: Vec3, d: Vec3, tmax: f32, time: f32, any: bool, skip: impl Fn(u16) -> bool) -> Option<Hit> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = Vec3::ONE / d;
        let (inv, oi) = (inv.to_array(), (o * inv).to_array());
        let mut best = Hit {
            t: tmax,
            prim: u32::MAX,
            u: 0.0,
            v: 0.0,
        };
        let mut stack = [(0u32, 0.0f32); 96];
        let mut sp = 0;
        let mut at = 0u32;
        let slab = |n: &Node, t: f32| -> f32 {
            let (mut near, mut far) = (0.0f32, t);
            for k in 0..3 {
                let a = n.lo[k] * inv[k] - oi[k];
                let b = n.hi[k] * inv[k] - oi[k];
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
            if near <= far * 1.000001 { near } else { f32::MAX }
        };
        if slab(&self.nodes[0], tmax) == f32::MAX {
            return None;
        }
        loop {
            let n = &self.nodes[at as usize];
            if n.count > 0 {
                for i in n.first..n.first + n.count {
                    let q = &self.prims[i as usize];
                    let hit = if q.r < 0.0 {
                        self.tri(q, o, d, best.t, time)
                    } else {
                        self.curve(q, o, d, best.t, time)
                    };
                    if let Some((t, u, v)) = hit {
                        if !skip(q.mat) {
                            best = Hit { t, prim: i, u, v };
                            if any {
                                return Some(best);
                            }
                        }
                    }
                }
            } else {
                let (l, r) = (at + 1, at + n.first);
                let (a, b) = (
                    slab(&self.nodes[l as usize], best.t),
                    slab(&self.nodes[r as usize], best.t),
                );
                let ((near, tn), (far, tf)) = if a <= b { ((l, a), (r, b)) } else { ((r, b), (l, a)) };
                if tn < f32::MAX {
                    if tf < f32::MAX {
                        stack[sp] = (far, tf);
                        sp += 1;
                    }
                    at = near;
                    continue;
                }
            }
            loop {
                if sp == 0 {
                    return (best.prim != u32::MAX).then_some(best);
                }
                sp -= 1;
                if stack[sp].1 < best.t {
                    at = stack[sp].0;
                    break;
                }
            }
        }
    }

    fn tri(&self, q: &Prim, o: Vec3, d: Vec3, tmax: f32, time: f32) -> Option<(f32, f32, f32)> {
        let [a, b, c] = q.v.map(|v| self.at(v, time));
        let (e1, e2) = (b - a, c - a);
        let h = d.cross(e2);
        let det = e1.dot(h);
        if det.abs() < 1e-14 {
            return None;
        }
        let f = 1.0 / det;
        let s = o - a;
        let u = f * s.dot(h);
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let k = s.cross(e1);
        let v = f * d.dot(k);
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        let t = f * e2.dot(k);
        (t > 1e-4 && t < tmax).then_some((t, u, v))
    }

    /// Entry into a capsule. A ray that starts inside one never hits it, so light can leave a fibre.
    fn curve(&self, q: &Prim, o: Vec3, d: Vec3, tmax: f32, time: f32) -> Option<(f32, f32, f32)> {
        let (a, b) = (self.at(q.v[0], time), self.at(q.v[1], time));
        // Work near the closest approach, so thin fibres keep their precision far from the camera.
        let shift = (a - o).dot(d);
        let o = o + d * shift;
        let (ba, oa) = (b - a, o - a);
        let (baba, bard, baoa) = (ba.length_squared(), ba.dot(d), ba.dot(oa));
        let (rdoa, oaoa) = (d.dot(oa), oa.length_squared());
        let r2 = q.r * q.r;
        let k2 = baba - bard * bard;
        let k1 = baba * rdoa - baoa * bard;
        let k0 = baba * oaoa - baoa * baoa - r2 * baba;
        let h = k1 * k1 - k2 * k0;
        if h < 0.0 {
            return None;
        }
        let t = (-k1 - h.sqrt()) / k2.max(1e-12);
        let y = baoa + t * bard;
        let t = if y > 0.0 && y < baba {
            t
        } else {
            let oc = if y <= 0.0 { oa } else { o - b };
            let k = d.dot(oc);
            let h = k * k - (oc.length_squared() - r2);
            if h <= 0.0 {
                return None;
            }
            -k - h.sqrt()
        };
        let u = ((baoa + t * bard) / baba).clamp(0.0, 1.0);
        let t = t + shift;
        (t > 1e-5 && t < tmax).then_some((t, u, 0.0))
    }
}
