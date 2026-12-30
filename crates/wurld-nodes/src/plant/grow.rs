//! The yearly growth simulation behind `tree_grow`.
//!
//! A tree is a list of nodes (one length of shoot each) that only ever
//! grows at the end, so a parent always comes before its children. Every
//! year: buds measure the light that reaches them through a grid of shade
//! cast by the leaves above; branches that earn too little are shed, some
//! leaving stubs; the light a branch gathers flows down to the base and is
//! handed back up as vigour, the leader keeping the larger share (apical
//! dominance, after Borchert and Honda); each bud then extends by as many
//! nodes as its vigour buys, turning towards open sky and against or with
//! gravity. Afterwards limbs are thickened by the pipe model and sag under
//! their own weight. The method follows Palubicki et al., "Self-organizing
//! tree models for image synthesis" (2009).

use super::species::Species;
use std::f32::consts::TAU;
use wurld_core::math::{cos, exp, pow, sin};
use wurld_core::{Quat, Rng, Vec3};

pub const NONE: u32 = u32::MAX;
pub const ALIVE: u8 = 0;
pub const DEAD: u8 = 1;
pub const STUB: u8 = 2;

#[derive(Clone, Debug)]
pub struct Node {
    /// The far end of this length of shoot.
    pub pos: Vec3,
    pub parent: u32,
    pub axis: u32,
    /// Year of the tree's life in which it grew, from 1.
    pub year: u16,
    /// Position along its axis, from 0.
    pub step: u16,
    pub state: u8,
    /// Whether its leaves are in the shade grid.
    shading: bool,
    /// Light at this node, 0 to 1.
    pub light: f32,
    pub radius: f32,
    q: f32,
    q_main: f32,
    weight: f32,
    v: f32,
    count: u32,
}

#[derive(Clone, Debug)]
pub struct Axis {
    /// The node this axis sprouts from; `NONE` for a trunk.
    pub attach: u32,
    pub order: u8,
    pub year: u16,
    phyllo: f32,
    shed: bool,
    keep: u16,
    /// The way this limb is wandering: it changes slowly, so a limb bends
    /// in long curves and elbows rather than trembling.
    drift: Vec3,
}

struct Bud {
    node: u32,
    dir: Vec3,
    terminal: bool,
    born: u16,
    /// Buds near a shoot's end are favoured.
    rank: f32,
    light: f32,
    dead: bool,
}

/// What the simulation hands to the mesher.
#[derive(Clone, Debug, Default)]
pub struct Skeleton {
    pub nodes: Vec<Node>,
    pub axes: Vec<Axis>,
    pub height: f32,
    pub age: u16,
}

/// Shade cast by leaves: each leafy node darkens a pyramid of cells below it.
struct Shade {
    origin: Vec3,
    cell: f32,
    n: [i32; 3],
    data: Vec<f32>,
    amount: f32,
}

const DEPTH: i32 = 4;

impl Shade {
    fn new(radius: f32, height: f32, cell: f32, amount: f32) -> Self {
        let n = [
            (2.0 * radius / cell).ceil() as i32 + 2,
            (height / cell).ceil() as i32 + 2,
            (2.0 * radius / cell).ceil() as i32 + 2,
        ];
        Self {
            origin: Vec3::new(-radius - cell, -cell, -radius - cell),
            cell,
            n,
            data: vec![0.0; (n[0] * n[1] * n[2]) as usize],
            amount,
        }
    }

    fn index(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && z >= 0 && x < self.n[0] && y < self.n[1] && z < self.n[2])
            .then(|| ((y * self.n[2] + z) * self.n[0] + x) as usize)
    }

    fn cell_of(&self, p: Vec3) -> (i32, i32, i32) {
        let q = (p - self.origin) / self.cell;
        (q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32)
    }

    fn add(&mut self, p: Vec3, sign: f32) {
        let (x, y, z) = self.cell_of(p);
        let [nx, ny, nz] = self.n;
        let mut amount = self.amount * sign;
        for j in 0..DEPTH {
            // The shadow widens as it falls, and thins by as much.
            let each = amount / ((2 * j + 1) * (2 * j + 1)) as f32;
            amount *= 0.7;
            // Clip the whole square once, keeping the same order of additions.
            let (left, right) = ((x - j).max(0), (x + j + 1).min(nx));
            if left >= right || !(0..ny).contains(&(y - j)) {
                continue;
            }
            for row in (z - j).max(0)..(z + j + 1).min(nz) {
                let start = ((y - j) * nz + row) * nx;
                for shade in &mut self.data[(start + left) as usize..(start + right) as usize] {
                    *shade += each;
                }
            }
        }
    }

    fn at(&self, p: Vec3) -> f32 {
        let q = (p - self.origin) / self.cell - 0.5;
        let (x, y, z) = (q.x.floor(), q.y.floor(), q.z.floor());
        let (fx, fy, fz) = (q.x - x, q.y - y, q.z - z);
        let (x, y, z) = (x as i32, y as i32, z as i32);
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let [nx, ny, nz] = self.n;
        // Almost every probe lies wholly inside the grid. Check the cube
        // once instead of clipping each of the eight corners separately.
        if (0..nx - 1).contains(&x) && (0..ny - 1).contains(&y) && (0..nz - 1).contains(&z) {
            let first = ((y * nz + z) * nx + x) as usize;
            let row = |i: usize| lerp(self.data[i], self.data[i + 1], fx);
            let plane = |i: usize| lerp(row(i), row(i + nx as usize), fz);
            return lerp(plane(first), plane(first + (nx * nz) as usize), fy);
        }
        let get = |dx: i32, dy: i32, dz: i32| self.index(x + dx, y + dy, z + dz).map_or(0.0, |i| self.data[i]);
        lerp(
            lerp(
                lerp(get(0, 0, 0), get(1, 0, 0), fx),
                lerp(get(0, 0, 1), get(1, 0, 1), fx),
                fz,
            ),
            lerp(
                lerp(get(0, 1, 0), get(1, 1, 0), fx),
                lerp(get(0, 1, 1), get(1, 1, 1), fx),
                fz,
            ),
            fy,
        )
    }
}

/// Everything the caller may set besides the species.
#[derive(Clone, Debug)]
pub struct GrowParams {
    pub age: u16,
    pub seed: u32,
    /// 0 is a tree in the open; 1 one hemmed in by neighbours of its own height.
    pub crowding: f32,
    /// Scales the species' vigour: a poor or a rich site.
    pub vigor: f32,
    /// Scales how much limbs wander.
    pub gnarl: f32,
    /// Compass-free lean: metres the top is carried sideways per metre of height.
    pub lean: f32,
    /// Hard cap on the nodes alive at once, to bound time and memory.
    pub budget: usize,
    /// Cap on the nodes grown in one year.
    pub yearly: usize,
}

struct Sim<'a> {
    sp: &'a Species,
    p: &'a GrowParams,
    nodes: Vec<Node>,
    axes: Vec<Axis>,
    buds: Vec<Bud>,
    fine: Shade,
    coarse: Shade,
    rng: Rng,
    alive: usize,
    canopy: f32,
    /// Size of the pockets of poor light that break up the crown, in metres.
    pocket: f32,
    lean: Vec3,
}

/// Height of the species at an age, in metres.
pub fn height_at(sp: &Species, age: f32, vigor: f32) -> f32 {
    sp.max_height * vigor * pow(1.0 - exp(-sp.rate * age.max(0.0)), sp.shape)
}

/// Many neighbouring twigs have the same age and carry identical branches.
/// Reuse the exact positive inputs to one power in the pipe model. A collision
/// merely replaces a slot. No rounding or approximation of the cross-section.
fn pipe_power(exponent: f32) -> impl FnMut(f32) -> f32 {
    let mut slots = [(f32::NAN, 0.0); 256];
    move |value| {
        let index = value.to_bits().wrapping_mul(0x9e37_79b9) >> 24;
        let slot = &mut slots[index as usize];
        if slot.0 != value {
            *slot = (value, pow(value, exponent));
        }
        slot.1
    }
}

impl Sim<'_> {
    fn shade_at(&self, p: Vec3) -> f32 {
        let below = ((self.canopy - p.y) / (0.4 * self.canopy).max(0.5)).clamp(0.0, 1.0);
        self.fine.at(p) + self.coarse.at(p) + self.p.crowding * 1.15 * below
    }

    fn light_at(&self, p: Vec3) -> f32 {
        let open = (1.0 + self.fine.amount + self.coarse.amount - self.shade_at(p)).clamp(0.0, 1.0);
        // Near the ground there is grass, browsing and half a sky.
        let clear = self.sp.clear * self.canopy;
        let bole = if clear > 0.0 {
            // A seedling is all in the light: the bole clears as the tree rises.
            let young = 1.0 - wurld_core::math::smoothstep(1.5, 5.0, self.canopy);
            (1.6 * p.y / clear - 0.6).clamp(0.0, 1.0).max(young)
        } else {
            1.0
        };
        // Crowns are not even shells: wind, neighbours and lost boughs leave
        // pockets where nothing thrives, and foliage gathers in masses
        // between them. The trunk's own line is spared.
        let pocket = if self.sp.clump > 0.0 {
            let n = wurld_core::noise::perlin3(p / self.pocket + Vec3::splat(17.3), self.p.seed ^ 0x51ab);
            let away = wurld_core::math::smoothstep(0.4, 1.3, Vec3::new(p.x, 0.0, p.z).length() / self.pocket);
            1.0 - self.sp.clump * away * wurld_core::math::smoothstep(-0.05, 0.3, n)
        } else {
            1.0
        };
        open * bole * pocket
    }

    /// The direction in which shade falls off fastest.
    fn open_sky(&self, p: Vec3) -> Vec3 {
        let h = self.fine.cell * 1.5;
        let s = |d: Vec3| self.fine.at(p + d) + self.coarse.at(p + d);
        Vec3::new(
            s(Vec3::NEG_X * h) - s(Vec3::X * h),
            s(Vec3::NEG_Y * h) - s(Vec3::Y * h),
            s(Vec3::NEG_Z * h) - s(Vec3::Z * h),
        )
        .max(Vec3::new(f32::MIN, -0.2, f32::MIN))
        .normalize_or_zero()
    }

    fn cast(&mut self, node: usize, sign: f32) {
        let p = self.nodes[node].pos;
        self.fine.add(p, sign);
        self.coarse.add(p, sign);
        self.nodes[node].shading = sign > 0.0;
    }

    fn apical(&self, order: u8, year: u16) -> f32 {
        if order > 0 {
            return self.sp.apical_branch;
        }
        if self.sp.decline <= 0.0 {
            return self.sp.apical;
        }
        let t = (year as f32 / self.sp.decline).clamp(0.0, 1.0);
        self.sp.apical + (self.sp.apical_branch.min(0.5) - self.sp.apical) * t * t
    }

    /// Sums bud light down the tree, and counts nodes.
    fn gather(&mut self) {
        for node in &mut self.nodes {
            (node.q, node.q_main, node.weight, node.count) = (0.0, 0.0, 0.0, 1);
        }
        for bud in &self.buds {
            if bud.dead {
                continue;
            }
            let node = &mut self.nodes[bud.node as usize];
            let w = 0.35 + 0.65 * bud.rank;
            node.q += bud.light * w;
            node.weight += w;
            if bud.terminal {
                node.q_main += bud.light * w;
            }
        }
        for i in (1..self.nodes.len()).rev() {
            if self.nodes[i].state != ALIVE || self.nodes[i].parent == NONE {
                continue;
            }
            let (q, weight, count, axis, parent) = {
                let n = &self.nodes[i];
                (n.q, n.weight, n.count, n.axis, n.parent as usize)
            };
            let p = &mut self.nodes[parent];
            p.q += q;
            p.weight += weight;
            p.count += count;
            if p.axis == axis {
                p.q_main += q;
            }
        }
    }

    /// Sheds branches that earn too little light for the buds they carry.
    fn shed(&mut self, year: u16) -> bool {
        let mut any = false;
        let keep_years = self.sp.leaf.years.max(2);
        let mut first_of = vec![NONE; self.axes.len()];
        for (i, node) in self.nodes.iter().enumerate() {
            if node.state == ALIVE && node.step == 0 {
                first_of[node.axis as usize] = i as u32;
            }
        }
        // Thresholds are relative to the tree as a whole, so a dense evergreen
        // and an airy birch each shed their own worst branches.
        let (mut light, mut weight, mut count) = (0.0f32, 0.0f32, 0u32);
        for node in self.nodes.iter().filter(|n| n.parent == NONE) {
            light += node.q;
            weight += node.weight;
            count += node.count;
        }
        let mean = light / weight.max(1e-6);
        let shed_below = self.sp.shed * mean;
        let _ = count;
        let poor_below = self.sp.upkeep;
        for (a, axis) in self.axes.iter_mut().enumerate() {
            let first = first_of[a];
            if axis.shed || axis.order == 0 || first == NONE {
                continue;
            }
            let node = &self.nodes[first as usize];
            let age = year - axis.year;
            let barren = node.weight <= 0.0 && age >= keep_years;
            // The crown lifts: limbs that set out from the shaded bole are
            // pruned as the tree rises above them.
            let low = axis.order == 1
                && age >= 3
                && self.sp.clear > 0.0
                && self.nodes[axis.attach as usize].pos.y < 0.3 * self.sp.clear * self.canopy;
            // The darker a branch, the likelier this is its last year.
            let want = if age >= 3 && node.weight > 0.0 {
                ((shed_below - node.q / node.weight) / shed_below.max(1e-6)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            // Wood costs upkeep: a long bare stick with one lit tip does not pay.
            let poor = age >= 3 && node.count < 400 && node.q / (node.count as f32) < poor_below;
            let starved = (want > 0.0 && self.rng.chance((4.0 * want * want).min(1.0)))
                || (poor && self.rng.chance(0.5))
                || (low && self.rng.chance(0.2));
            if barren || starved {
                axis.shed = true;
                any = true;
                // A bough of some size may leave a stub behind.
                axis.keep = if node.count >= 40 && self.rng.chance(self.sp.stubs) {
                    1 + (node.count / 150).min(2) as u16 + self.rng.below(2) as u16
                } else {
                    0
                };
            }
        }
        if !any {
            return false;
        }
        let twig = self.sp.twig_radius;
        for i in 0..self.nodes.len() {
            let (state, parent, axis, step, count) = {
                let n = &self.nodes[i];
                (n.state, n.parent, n.axis, n.step, n.count)
            };
            if state == STUB && parent != NONE && self.nodes[parent as usize].state == DEAD {
                // A stub goes with the limb it was left on.
                self.nodes[i].state = DEAD;
                continue;
            }
            if state != ALIVE {
                continue;
            }
            let axis = &self.axes[axis as usize];
            let parent_gone = parent != NONE && self.nodes[parent as usize].state != ALIVE;
            let new = if axis.shed {
                let chain = parent_gone && self.nodes[parent as usize].state == STUB && step > 0;
                if step < axis.keep && (!parent_gone || chain) {
                    STUB
                } else {
                    DEAD
                }
            } else if parent_gone {
                DEAD
            } else {
                continue;
            };
            if self.nodes[i].shading {
                self.cast(i, -1.0);
            }
            self.nodes[i].state = new;
            if new == STUB {
                self.nodes[i].radius = twig * pow(count as f32, 1.0 / self.sp.pipe) * 0.85;
            }
            self.alive -= 1;
        }
        for bud in &mut self.buds {
            if self.nodes[bud.node as usize].state != ALIVE {
                bud.dead = true;
            }
        }
        true
    }

    /// Hands vigour up the tree from the base, by the light each part gathered.
    fn distribute(&mut self, year: u16) {
        for i in 0..self.nodes.len() {
            if self.nodes[i].state != ALIVE {
                continue;
            }
            let parent = self.nodes[i].parent;
            if parent == NONE {
                self.nodes[i].v = 1.0;
                continue;
            }
            let p = &self.nodes[parent as usize];
            let lambda = self.apical(self.axes[p.axis as usize].order, year);
            let (qm, ql) = (p.q_main, (p.q - p.q_main).max(0.0));
            let denominator = lambda * qm + (1.0 - lambda) * ql;
            let n = &self.nodes[i];
            let v = if denominator <= 1e-9 {
                0.0
            } else if n.axis == p.axis {
                p.v * lambda * qm / denominator
            } else {
                p.v * (1.0 - lambda) * n.q / denominator
            };
            self.nodes[i].v = v;
        }
    }

    fn bud_vigor(&self, bud: &Bud, year: u16) -> f32 {
        let p = &self.nodes[bud.node as usize];
        let lambda = self.apical(self.axes[p.axis as usize].order, year);
        let (qm, ql) = (p.q_main, (p.q - p.q_main).max(0.0));
        let denominator = lambda * qm + (1.0 - lambda) * ql;
        if denominator <= 1e-9 {
            return 0.0;
        }
        let q = bud.light * (0.35 + 0.65 * bud.rank);
        if bud.terminal {
            p.v * lambda * q / denominator
        } else {
            p.v * (1.0 - lambda) * q / denominator
        }
    }

    /// Pipe model: a limb's cross-section carries all the twigs above it.
    /// Wood never thins, so a limb keeps the girth of its best years.
    fn thicken(&mut self, year: u16) {
        let sp = self.sp;
        let unit = pow(sp.twig_radius, sp.pipe);
        let mut to_radius = pipe_power(1.0 / sp.pipe);
        let mut to_area = pipe_power(sp.pipe);
        for node in &mut self.nodes {
            node.q = 0.0;
        }
        for i in (0..self.nodes.len()).rev() {
            if self.nodes[i].state != ALIVE {
                continue;
            }
            let years = (year - self.nodes[i].year.min(year)) as f32;
            let area = (self.nodes[i].q + unit * 0.04).max(unit * (1.0 + 0.3 * years));
            let radius = to_radius(area);
            let node = &mut self.nodes[i];
            node.radius = node.radius.max(radius);
            let carried = to_area(node.radius).min(area * 1.5);
            let parent = node.parent;
            if parent != NONE {
                self.nodes[parent as usize].q += carried;
            }
        }
    }

    /// Extends a bud by `count` nodes of `length`.
    fn shoot(&mut self, bud: usize, count: usize, length: f32, year: u16, vigor: f32) {
        let (start, mut dir, terminal) = {
            let b = &self.buds[bud];
            (b.node, b.dir, b.terminal)
        };
        self.buds[bud].dead = true;
        let parent_axis = self.nodes[start as usize].axis;
        let (axis, mut step) = if terminal {
            (parent_axis, self.nodes[start as usize].step + 1)
        } else {
            self.axes.push(Axis {
                attach: start,
                order: self.axes[parent_axis as usize].order.saturating_add(1),
                year,
                phyllo: self.rng.f32() * TAU,
                shed: false,
                keep: 0,
                drift: Vec3::ZERO,
            });
            (self.axes.len() as u32 - 1, 0)
        };
        let order = self.axes[axis as usize].order;
        let sp = self.sp;
        let leader = order == 0;
        let gnarl = sp.gnarl * self.p.gnarl * if leader { 0.4 } else { 1.0 };
        let tropism = if leader { sp.tropism } else { sp.tropism_branch };
        let weep = if order >= 2 || (order == 1 && sp.weep > 1.0) {
            sp.weep * (1.0 - 0.7 * vigor)
        } else {
            0.0
        };
        // A limb holds a bend for a few years, then takes another.
        let drift = {
            let turn = self.rng.on_sphere();
            let d = &mut self.axes[axis as usize].drift;
            *d = (*d * 0.72 + turn * 0.7).clamp_length_max(1.0);
            *d
        };
        // The angle to the horizon a side branch settles at.
        let settle = sp.rise + (0.92 - sp.rise) * vigor * vigor;
        let mut prev = start;
        let mut alive = true;
        for k in 0..count {
            let from = self.nodes[prev as usize].pos;
            let sky = self.open_sky(from + dir * length);
            let wander = self.rng.on_sphere() * (0.18 * gnarl) + drift * (0.2 * gnarl);
            let mut pull = Vec3::Y * (tropism - 0.25 * weep);
            if leader {
                pull += self.lean * 0.25;
            } else if sp.level > 0.0 && weep <= 0.0 {
                pull.y += sp.level * (settle - dir.y);
            }
            dir = (dir + sky * sp.seek + pull + wander).normalize_or(dir);
            let pos = from + dir * length;
            if pos.y < 0.12 && !leader {
                alive = false;
                break;
            }
            self.nodes.push(Node {
                pos,
                parent: prev,
                axis,
                year,
                step,
                state: ALIVE,
                shading: false,
                // Buds sample their own light. The mesher needs only final
                // canopy light, evaluated once in finish after shedding.
                light: 0.0,
                radius: 0.0,
                q: 0.0,
                q_main: 0.0,
                weight: 0.0,
                v: 0.0,
                count: 1,
            });
            self.alive += 1;
            let node = self.nodes.len() - 1;
            self.cast(node, 1.0);
            prev = node as u32;
            step += 1;
            let last = k + 1 == count;
            let rank = (k + 1) as f32 / count as f32;
            let jitter = self.rng.range(-8.0, 8.0);
            let angle = (sp.angle + jitter).clamp(12.0, 110.0).to_radians();
            let side = dir.cross(Vec3::Y).normalize_or(dir.any_orthonormal_vector());
            if sp.whorl > 0 {
                if leader && last {
                    // A tier of branches at the end of the year's shoot.
                    let spin = self.rng.f32() * TAU;
                    let tier = sp.whorl + self.rng.below(2) as usize - 1;
                    for i in 0..tier.max(2) {
                        let turn = spin + i as f32 / tier.max(2) as f32 * TAU + self.rng.range(-0.2, 0.2);
                        let out = Quat::from_axis_angle(dir, turn) * dir.any_orthonormal_vector();
                        self.buds.push(Bud {
                            node: prev,
                            dir: (dir * cos(angle) + out * sin(angle)).normalize(),
                            terminal: false,
                            born: year,
                            rank: 1.0,
                            light: 0.0,
                            dead: false,
                        });
                    }
                } else if leader && self.rng.chance(sp.buds * 0.3) {
                    // Lesser branches between the tiers.
                    let out = Quat::from_axis_angle(dir, self.rng.f32() * TAU) * dir.any_orthonormal_vector();
                    self.buds.push(Bud {
                        node: prev,
                        dir: (dir * cos(angle) + out * sin(angle)).normalize(),
                        terminal: false,
                        born: year,
                        rank: rank * 0.6,
                        light: 0.0,
                        dead: false,
                    });
                } else if !leader && (last || self.rng.chance(sp.buds * 0.5)) {
                    let pairs = if last { 2 } else { 1 };
                    for i in 0..pairs {
                        let flip = if (step as usize + i).is_multiple_of(2) {
                            1.0
                        } else {
                            -1.0
                        };
                        let spiral = Quat::from_axis_angle(dir, self.rng.f32() * TAU) * dir.any_orthonormal_vector();
                        let out = (side * flip).lerp(spiral, 1.0 - sp.flat).normalize_or(side);
                        let a = angle * 0.7;
                        self.buds.push(Bud {
                            node: prev,
                            dir: (dir * cos(a) + out * sin(a)).normalize(),
                            terminal: false,
                            born: year,
                            rank,
                            light: 0.0,
                            dead: false,
                        });
                    }
                }
            } else if self.rng.chance(
                sp.buds
                    * if count == 1 {
                        0.6
                    } else if k + 2 >= count {
                        1.0
                    } else {
                        0.22
                    },
            ) {
                let turn = {
                    let a = &mut self.axes[axis as usize];
                    a.phyllo += 2.399_963;
                    a.phyllo
                };
                let spiral = Quat::from_axis_angle(dir, turn) * dir.any_orthonormal_vector();
                let flip = if step % 2 == 0 { 1.0 } else { -1.0 };
                let flat = if leader { 0.0 } else { sp.flat };
                let out = spiral.lerp(side * flip, flat).normalize_or(spiral);
                self.buds.push(Bud {
                    node: prev,
                    dir: (dir * cos(angle) + out * sin(angle)).normalize(),
                    terminal: false,
                    born: year,
                    rank,
                    light: 0.0,
                    dead: false,
                });
            }
        }
        let loss = sp.tip_loss * if leader && sp.decline <= 0.0 { 0.0 } else { 1.0 };
        let loss = if leader {
            loss * (year as f32 / sp.decline.max(1.0)).clamp(0.15, 1.0)
        } else {
            loss
        };
        if alive && prev != start && !self.rng.chance(loss) {
            self.buds.push(Bud {
                node: prev,
                dir,
                terminal: true,
                born: year,
                rank: 1.0,
                light: 0.0,
                dead: false,
            });
        }
    }
}

/// Grows a tree of the species to the given age.
pub fn grow(sp: &Species, p: &GrowParams) -> Skeleton {
    let age = p.age.max(1);
    let full = height_at(sp, age as f32, p.vigor).max(sp.internode * 2.0);
    let reach = full * if sp.whorl > 0 { 0.55 } else { 0.95 } + 1.0;
    let cell = (sp.internode * 2.6).max(2.0 * reach / 120.0).max(full * 1.2 / 150.0);
    // How much of a cell's sky one node's leaves cover.
    let leaf = &sp.leaf;
    let needles = matches!(
        leaf.kind,
        super::species::LeafKind::Needle | super::species::LeafKind::Bristle
    );
    let area = leaf.per_node as f32 * leaf.length * leaf.width * if needles { 4.5 } else { 0.6 };
    let opacity = 0.26 * area / (cell * cell) / sp.leafiness.max(0.05);
    let mut rng = Rng::new(p.seed as u64 ^ 0x6a09_e667_f3bc_c908);
    let lean_turn = rng.f32() * TAU;
    let mut sim = Sim {
        sp,
        p,
        nodes: Vec::new(),
        axes: Vec::new(),
        buds: Vec::new(),
        fine: Shade::new(reach, full * 1.2 + 1.0, cell, opacity),
        coarse: Shade::new(reach, full * 1.2 + 1.0, cell * 4.0, opacity / 90.0),
        rng,
        alive: 0,
        canopy: 0.0,
        pocket: (0.1 * sp.max_height * p.vigor).max(0.6),
        lean: Vec3::new(cos(lean_turn), 0.0, sin(lean_turn)) * p.lean,
    };
    let stems = sp.stems.max(1);
    for stem in 0..stems {
        let (base, dir) = if stems > 1 {
            let a = stem as f32 / stems as f32 * TAU + sim.rng.range(-0.4, 0.4);
            let out = Vec3::new(cos(a), 0.0, sin(a));
            (
                out * (0.04 + 0.01 * stems as f32),
                (Vec3::Y + out * sim.rng.range(0.25, 0.6)).normalize(),
            )
        } else {
            (Vec3::ZERO, (Vec3::Y + sim.lean).normalize())
        };
        sim.axes.push(Axis {
            attach: NONE,
            order: 0,
            year: 0,
            phyllo: sim.rng.f32() * TAU,
            shed: false,
            keep: 0,
            drift: Vec3::ZERO,
        });
        sim.nodes.push(Node {
            pos: base,
            parent: NONE,
            axis: stem as u32,
            year: 0,
            step: 0,
            state: ALIVE,
            shading: false,
            light: 1.0,
            radius: 0.0,
            q: 0.0,
            q_main: 0.0,
            weight: 0.0,
            v: 1.0,
            count: 1,
        });
        sim.alive += 1;
        sim.buds.push(Bud {
            node: stem as u32,
            dir,
            terminal: true,
            born: 0,
            rank: 1.0,
            light: 1.0,
            dead: false,
        });
    }
    let mut year_start = vec![0usize; age as usize + 2];
    let mut vigors = Vec::new();
    for year in 1..=age {
        year_start[year as usize] = sim.nodes.len();
        let (before, now) = (
            height_at(sp, year as f32 - 1.0, p.vigor),
            height_at(sp, year as f32, p.vigor),
        );
        sim.canopy = now;
        let rise = (now - before).max(sp.internode * 0.3);
        // An old tree still makes a node or two on its best shoots, only shorter.
        let pace = (rise / sp.internode).clamp(1.4, 10.0);
        let most = pace.ceil() as usize;
        let length = (rise / pace).clamp(sp.internode * 0.3, sp.internode * 1.6);

        // Light at every bud.
        sim.buds.retain(|b| !b.dead);
        for i in 0..sim.buds.len() {
            let (node, dir) = (sim.buds[i].node, sim.buds[i].dir);
            let at = sim.nodes[node as usize].pos + dir * (cell * 0.5);
            sim.buds[i].light = sim.light_at(at);
        }
        sim.gather();
        if year > 2 && sim.shed(year) {
            sim.buds.retain(|b| !b.dead);
            sim.gather();
        }
        // Buds were measured in last summer's shade. Now leaves that have had
        // their years fall, and their shade goes with them.
        if year > sp.leaf.years {
            let old = (year - sp.leaf.years) as usize;
            for i in year_start[old]..year_start[old + 1] {
                if sim.nodes[i].shading {
                    sim.cast(i, -1.0);
                }
            }
        }

        sim.distribute(year);
        vigors.clear();
        vigors.extend(sim.buds.iter().map(|b| sim.bud_vigor(b, year)));
        let strongest = vigors.iter().fold(0.0f32, |a, &b| a.max(b));
        if strongest <= 0.0 {
            continue;
        }
        // A year's growth is bounded, which bounds the time a tree takes.
        // Reuse the power, leaving both products in their original order.
        let mut wanted = 0.0f32;
        for v in &mut vigors {
            *v = pow(*v / strongest, sp.even);
            wanted += pace * *v;
        }
        let ration = (p.yearly as f32 / wanted.max(1.0)).min(1.0);
        for (b, &power) in vigors.iter().enumerate() {
            let v = ration * pace * power;
            let terminal = sim.buds[b].terminal;
            // Whole nodes only: the fraction is the chance of one more, so a
            // weak bud still extends now and then instead of never.
            let n = if sim.alive < p.budget {
                (v.floor() as usize + sim.rng.chance(v.fract()) as usize).min(most)
            } else {
                0
            };
            if n >= 1 {
                sim.shoot(b, n, length, year, (v / pace).min(1.0));
            } else if terminal {
                if v < 0.06 && sim.rng.chance(0.5) {
                    sim.buds[b].dead = true;
                }
            } else if year - sim.buds[b].born >= 2 {
                sim.buds[b].dead = true;
            }
        }
        sim.thicken(year);
    }
    year_start[age as usize + 1] = sim.nodes.len();
    finish(sim, age)
}

/// Drops dead wood, thickens and sags the limbs.
fn finish(sim: Sim, age: u16) -> Skeleton {
    let sp = sim.sp;
    let mut remap = vec![NONE; sim.nodes.len()];
    let mut nodes: Vec<Node> = Vec::with_capacity(sim.alive);
    for (i, node) in sim.nodes.iter().enumerate() {
        if node.state == DEAD {
            continue;
        }
        remap[i] = nodes.len() as u32;
        let mut node = node.clone();
        if node.parent != NONE {
            node.parent = remap[node.parent as usize];
        }
        node.light = if node.state == ALIVE {
            sim.light_at(node.pos)
        } else {
            0.0
        };
        nodes.push(node);
    }
    let mut axes = sim.axes;
    for axis in &mut axes {
        if axis.attach != NONE {
            axis.attach = remap[axis.attach as usize];
        }
    }

    let n = nodes.len();

    // Sag: every length of limb turns down a little, thin wood most, and
    // carries everything beyond it along.
    if sp.sag > 0.0 {
        let rest: Vec<Vec3> = nodes.iter().map(|n| n.pos).collect();
        let mut turn = vec![Quat::IDENTITY; n];
        // How far each node has been turned down, in radians.
        let mut tilt = vec![0.0f32; n];
        for i in 0..n {
            let parent = nodes[i].parent;
            if parent == NONE {
                continue;
            }
            let p = parent as usize;
            let along = turn[p] * (rest[i] - rest[p]);
            let dir = along.normalize_or(Vec3::Y);
            let flat = (1.0 - dir.y * dir.y).max(0.0).sqrt();
            let order = axes[nodes[i].axis as usize].order;
            let thin = (sp.twig_radius / nodes[i].radius.max(1e-4)).sqrt();
            // Old wood has carried its load for years; this year's shoots
            // have not, and grow back towards the light from wherever the
            // limb has sunk to: the upturned ends of a heavy bough.
            let years = age.saturating_sub(nodes[i].year) as f32;
            let young = years <= 2.0;
            let mut angle = if order == 0 {
                0.0
            } else {
                (sp.sag
                    * flat
                    * 0.016
                    * (0.12 + thin)
                    * if young {
                        0.35
                    } else {
                        0.6 + 0.9 * (years / 14.0).min(1.0)
                    })
                .min(0.05)
            };
            if young && order > 0 {
                angle -= (tilt[p] * 0.22 * sp.upturn * flat).min(0.07);
            }
            tilt[i] = (tilt[p] + angle).max(0.0);
            let axis = dir.cross(Vec3::NEG_Y).normalize_or_zero();
            let bend = if axis == Vec3::ZERO || angle == 0.0 {
                Quat::IDENTITY
            } else {
                Quat::from_axis_angle(axis, angle)
            };
            turn[i] = (bend * turn[p]).normalize();
            let mut pos = nodes[p].pos + bend * along;
            // Limbs come to rest on the ground, not under it.
            pos.y = pos.y.max(nodes[i].radius + 0.02);
            nodes[i].pos = pos;
        }
    }
    // Girth. The pipe model gives the proportions of the wood; how thick
    // the trunk has grown is a matter of years in the open. Twigs keep
    // their size and the structural wood takes up the difference.
    if sp.ring > 0.0 {
        let trunk = nodes
            .iter()
            .filter(|n| n.parent == NONE)
            .fold(0.0f32, |r, n| r.max(n.radius));
        let stems = sp.stems.max(1) as f32;
        let target = sp.ring
            * pow(age as f32, 0.8)
            * pow(sim.p.vigor.clamp(0.05, 4.0), 0.6)
            * (1.0 - 0.3 * sim.p.crowding.clamp(0.0, 1.0))
            / stems.sqrt();
        if trunk > 1e-4 {
            let scale = (target / trunk).clamp(0.8, 2.4);
            for node in &mut nodes {
                let w = wurld_core::math::smoothstep(sp.twig_radius * 2.0, sp.twig_radius * 16.0, node.radius);
                node.radius *= 1.0 + (scale - 1.0) * w;
            }
        }
    }
    let height = nodes.iter().fold(0.0f32, |h, n| h.max(n.pos.y));
    Skeleton {
        nodes,
        axes,
        height,
        age,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::math::lerp;

    #[test]
    fn repeated_pipe_powers_match_libm_even_after_slot_replacement() {
        for exponent in [2.17, 1.0 / 2.17] {
            let mut cached = pipe_power(exponent);
            for i in (1..1024).chain((1..1024).rev()) {
                let area = i as f32 * 0.000001;
                let direct = pow(area, exponent);
                assert_eq!(cached(area).to_bits(), direct.to_bits());
                assert_eq!(cached(area).to_bits(), direct.to_bits());
            }
        }
    }

    #[test]
    fn shade_spans_and_probes_match_clipping_every_cell() {
        let mut shade = Shade::new(1.45, 2.0, 0.29, 0.315);
        let mut expected = vec![0.0f32; shade.data.len()];
        for (p, sign) in [
            (Vec3::new(-1.5, 0.25, -1.66), 1.0),
            (Vec3::new(0.04, 1.2, -0.23), 1.0),
            (Vec3::new(1.78, 2.45, 1.41), 1.0),
            (Vec3::new(0.5, 1.57, -0.41), 1.0),
            (Vec3::new(0.04, 1.2, -0.23), -1.0),
        ] {
            shade.add(p, sign);
            let (x, y, z) = shade.cell_of(p);
            let mut amount = shade.amount * sign;
            for j in 0..DEPTH {
                let each = amount / ((2 * j + 1) * (2 * j + 1)) as f32;
                for dz in -j..=j {
                    for dx in -j..=j {
                        if let Some(i) = shade.index(x + dx, y - j, z + dz) {
                            expected[i] += each;
                        }
                    }
                }
                amount *= 0.7;
            }
            assert_eq!(shade.data, expected);
        }
        let mut rng = Rng::new(37);
        for _ in 0..1024 {
            let p = Vec3::new(rng.range(-2.0, 2.0), rng.range(-0.6, 2.6), rng.range(-2.0, 2.0));
            let q = (p - shade.origin) / shade.cell - 0.5;
            let (x, y, z) = (q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32);
            let t = q - q.floor();
            let corner = |x, y, z| shade.index(x, y, z).map_or(0.0, |i| expected[i]);
            let row = |y, z| lerp(corner(x, y, z), corner(x + 1, y, z), t.x);
            let plane = |y| lerp(row(y, z), row(y, z + 1), t.z);
            let direct = lerp(plane(y), plane(y + 1), t.y);
            assert_eq!(shade.at(p).to_bits(), direct.to_bits());
        }
    }
}
