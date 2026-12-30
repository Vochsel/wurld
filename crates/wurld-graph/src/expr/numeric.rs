//! Lower a statically numeric wrangle once for a long run of rows. An
//! assignment just gives a name to the result of a previous instruction.
//! Reject the *whole* plan on uncertain types, so the ordinary interpreter
//! still owns all diagnostics, short circuits in ill-typed code and strings.

use super::{BinOp, ExprValue, Node, Program, dot, fbm, number_op, smooth_step, to_vec3};
use wurld_core::{AttribType, Column, noise};

type R = usize;

#[derive(Clone, Copy)]
enum Value {
    Number(R),
    Vector([R; 3]),
}
use Value::{Number, Vector};

impl Value {
    fn scalar(self) -> Option<R> {
        match self {
            Number(i) => Some(i),
            Vector(_) => None,
        }
    }

    fn vector(self) -> [R; 3] {
        match self {
            Number(i) => [i; 3],
            Vector(v) => v,
        }
    }

    fn zip(self, b: Self, mut emit: impl FnMut(R, R) -> R) -> Self {
        match (self, b) {
            (Number(x), Number(y)) => Number(emit(x, y)),
            _ => Vector(std::array::from_fn(|k| emit(self.vector()[k], b.vector()[k]))),
        }
    }
}

#[derive(Clone, Copy)]
enum Op {
    Index,
    Binary(BinOp, R, R),
    Skip(R, bool, usize),
    Select(R, R, R),
    Length([R; 3]),
    Noise([R; 3]),
    Fbm([R; 3], R),
    Abs(R),
    Sin(R),
    Cos(R),
    Min(R, R),
    Max(R, R),
    Smooth(R, R, R),
    Lerp(R, R, R),
}

#[derive(Default)]
pub(crate) struct Plan {
    values: Vec<f64>,
    slots: Vec<Value>,
    loads: Vec<(usize, Value)>,
    ops: Vec<(R, Op)>,
}

impl Plan {
    pub fn new(program: &Program, inputs: &[Option<Column>], len: usize) -> Option<Self> {
        let mut plan = Self::default();
        plan.constant(0.0); // Register zero is immutable, also for unary minus.
        for (s, slot) in program.slots.iter().enumerate() {
            let v = match (&inputs[s], slot.name.as_str()) {
                (Some(column), _) => {
                    let v = match column {
                        Column::F32(_) | Column::I32(_) => Number(plan.constant(0.0)),
                        Column::Vec2(_) | Column::Vec3(_) => Vector([(); 3].map(|_| plan.constant(0.0))),
                        _ => return None,
                    };
                    plan.loads.push((s, v));
                    v
                }
                (None, "elemnum" | "ptnum") if slot.is_attr => Number(plan.emit(Op::Index)),
                (None, "numelem") if slot.is_attr => Number(plan.constant(len as f64)),
                _ if slot.hint == Some(AttribType::Vec3) => Vector([0; 3]),
                _ if slot.hint == Some(AttribType::Str) => return None,
                _ => Number(0),
            };
            plan.slots.push(v);
        }
        for statement in &program.statements {
            let v = plan.lower(&statement.value)?;
            let s = statement.slot;
            plan.slots[s] = if let Some(component) = statement.component {
                let mut lanes = match plan.slots[s] {
                    Vector(v) => v,
                    Number(_) if inputs[s].is_none() => [0; 3],
                    _ => return None,
                };
                lanes[component] = v.scalar()?;
                Vector(lanes)
            } else {
                v
            };
        }
        Some(plan)
    }

    fn constant(&mut self, value: f64) -> R {
        self.values.push(value);
        self.values.len() - 1
    }

    fn emit(&mut self, op: Op) -> R {
        let r = self.constant(0.0);
        self.ops.push((r, op));
        r
    }

    // Do not evaluate an unchosen branch, even if all its types are known.
    fn arm(&mut self, condition: R, when: bool, node: &Node) -> Option<Value> {
        let start = self.ops.len();
        self.ops.push((0, Op::Skip(condition, when, 0)));
        let v = self.lower(node)?;
        self.ops[start].1 = Op::Skip(condition, when, self.ops.len());
        Some(v)
    }

    fn lower(&mut self, node: &Node) -> Option<Value> {
        Some(match node {
            Node::Const(ExprValue::Num(x)) => Number(self.constant(*x)),
            Node::Const(ExprValue::Vec3(v)) => Vector(v.map(|x| self.constant(x))),
            Node::Slot(s) => self.slots[*s],
            Node::Member(a, k) => {
                let Vector(v) = self.lower(a)? else { return None };
                Number(v[*k])
            }
            Node::Neg(a) => self
                .lower(a)?
                .zip(Number(0), |x, zero| self.emit(Op::Binary(BinOp::Sub, zero, x))),
            Node::Not(a) => {
                let x = self.lower(a)?.scalar()?;
                Number(self.emit(Op::Binary(BinOp::Eq, x, 0)))
            }
            Node::Binary(op, a, b) => {
                let x = self.lower(a)?;
                let y = match op {
                    BinOp::And | BinOp::Or => self.arm(x.scalar()?, *op == BinOp::And, b)?,
                    _ => self.lower(b)?,
                };
                match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem | BinOp::Pow => {
                        x.zip(y, |a, b| self.emit(Op::Binary(*op, a, b)))
                    }
                    _ => Number(self.emit(Op::Binary(*op, x.scalar()?, y.scalar()?))),
                }
            }
            Node::Ternary(condition, yes, no) => {
                let c = self.lower(condition)?.scalar()?;
                let yes = self.arm(c, true, yes)?;
                let no = self.arm(c, false, no)?;
                if yes.scalar().is_some() != no.scalar().is_some() {
                    return None;
                }
                yes.zip(no, |x, y| self.emit(Op::Select(c, x, y)))
            }
            Node::Call(f, args) => {
                let args = args.iter().map(|a| self.lower(a)).collect::<Option<Vec<_>>>()?;
                let op = match (f.name, args.as_slice()) {
                    ("vec3", &[Number(x), Number(y), Number(z)]) => return Some(Vector([x, y, z])),
                    ("length", &[p]) => Op::Length(p.vector()),
                    ("noise", &[p]) => Op::Noise(p.vector()),
                    ("fbm", &[p, Number(n)]) => Op::Fbm(p.vector(), n),
                    ("abs", &[Number(x)]) => Op::Abs(x),
                    ("sin", &[Number(x)]) => Op::Sin(x),
                    ("cos", &[Number(x)]) => Op::Cos(x),
                    ("min", &[Number(x), Number(y)]) => Op::Min(x, y),
                    ("max", &[Number(x), Number(y)]) => Op::Max(x, y),
                    ("clamp", &[Number(x), Number(lo), Number(hi)]) => Op::Min(self.emit(Op::Max(x, lo)), hi),
                    ("smoothstep", &[Number(a), Number(b), Number(t)]) => Op::Smooth(a, b, t),
                    ("lerp", &[a, b, Number(t)]) => return Some(a.zip(b, |x, y| self.emit(Op::Lerp(x, y, t)))),
                    _ => return None,
                };
                Number(self.emit(op))
            }
            _ => return None,
        })
    }

    pub fn run(&mut self, i: usize, inputs: &[Option<Column>]) {
        let r = &mut self.values;
        for &(s, dst) in &self.loads {
            match (&inputs[s], dst) {
                (Some(Column::F32(v)), Number(at)) => r[at] = v[i] as f64,
                (Some(Column::I32(v)), Number(at)) => r[at] = v[i] as f64,
                (Some(Column::Vec2(v)), Vector([x, y, _])) => {
                    r[x] = v[i].x as f64;
                    r[y] = v[i].y as f64;
                }
                (Some(Column::Vec3(v)), Vector([x, y, z])) => {
                    r[x] = v[i].x as f64;
                    r[y] = v[i].y as f64;
                    r[z] = v[i].z as f64;
                }
                _ => unreachable!("input columns are fixed for the run"),
            }
        }
        let mut pc = 0;
        while let Some(&(dst, op)) = self.ops.get(pc) {
            pc += 1;
            r[dst] = match op {
                Op::Index => i as f64,
                Op::Binary(op, a, b) => number_op(op, r[a], r[b]),
                Op::Skip(c, when, after) => {
                    if (r[c] != 0.0) != when {
                        pc = after;
                    }
                    continue;
                }
                Op::Select(c, a, b) => r[if r[c] != 0.0 { a } else { b }],
                Op::Length(p) => {
                    let v = p.map(|j| r[j]);
                    libm::sqrt(dot(v, v))
                }
                Op::Noise(p) => noise::perlin3(to_vec3(p.map(|j| r[j])), 0) as f64,
                Op::Fbm(p, n) => fbm(p.map(|j| r[j]), r[n], 0),
                Op::Abs(x) => libm::fabs(r[x]),
                Op::Sin(x) => libm::sin(r[x]),
                Op::Cos(x) => libm::cos(r[x]),
                Op::Min(x, y) => r[x].min(r[y]),
                Op::Max(x, y) => r[x].max(r[y]),
                Op::Smooth(a, b, t) => smooth_step(r[a], r[b], r[t]),
                Op::Lerp(a, b, t) => r[a] + (r[b] - r[a]) * r[t],
            };
        }
    }

    pub fn output(&self, s: usize) -> ExprValue {
        match self.slots[s] {
            Number(i) => ExprValue::Num(self.values[i]),
            Vector(v) => ExprValue::Vec3(v.map(|i| self.values[i])),
        }
    }
}
