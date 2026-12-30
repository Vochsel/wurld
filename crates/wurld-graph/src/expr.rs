//! The expression language of parameters and per-element code.
//!
//! ```text
//! $F * 0.1 + ch("../height")          a parameter expression
//! @P.y += noise(@P * 0.3) * 2;        per-element code (a wrangle)
//! ```
//!
//! Values are numbers (f64), 3-vectors and strings. `$NAME` reads a cook
//! variable (`$F` frame, `$T` seconds, `$FPS`, `$SEED`, loop variables such as
//! `$ITER`). `ch("path")` reads another parameter. `@name` reads or writes an
//! attribute of the current element and is only allowed in code. All maths
//! goes through `libm`, so results are the same natively and in wasm.

use std::fmt;
use std::sync::Arc;
use wurld_core::hash::{mix64, unit_f32};
use wurld_core::{AttribType, Vec3, noise};

pub(super) mod numeric;

#[derive(Clone, Debug, PartialEq)]
pub enum ExprValue {
    Num(f64),
    Vec3([f64; 3]),
    Str(Arc<str>),
}

impl ExprValue {
    pub fn type_name(&self) -> &'static str {
        match self {
            ExprValue::Num(_) => "number",
            ExprValue::Vec3(_) => "vector",
            ExprValue::Str(_) => "string",
        }
    }

    fn num(&self) -> Result<f64, String> {
        match self {
            ExprValue::Num(n) => Ok(*n),
            other => Err(format!("expected a number, found a {}", other.type_name())),
        }
    }

    fn vec(&self) -> Result<[f64; 3], String> {
        match self {
            ExprValue::Vec3(v) => Ok(*v),
            ExprValue::Num(n) => Ok([*n; 3]),
            other => Err(format!("expected a vector, found a {}", other.type_name())),
        }
    }

    fn truthy(&self) -> Result<bool, String> {
        Ok(self.num()? != 0.0)
    }
}

impl From<f64> for ExprValue {
    fn from(n: f64) -> Self {
        ExprValue::Num(n)
    }
}

impl From<bool> for ExprValue {
    fn from(b: bool) -> Self {
        ExprValue::Num(b as u8 as f64)
    }
}

/// A parse error with the byte offset it was found at.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("{message} (at column {})", .pos + 1)]
pub struct ExprError {
    pub message: String,
    pub pos: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Const(ExprValue),
    /// `$NAME`, replaced by a constant when the expression is bound.
    Var(String),
    /// `ch("path")`, replaced by a constant when the expression is bound.
    Channel(String),
    /// An attribute or local variable of per-element code.
    Slot(usize),
    Member(Box<Node>, usize),
    Neg(Box<Node>),
    Not(Box<Node>),
    Binary(BinOp, Box<Node>, Box<Node>),
    Ternary(Box<Node>, Box<Node>, Box<Node>),
    Call(&'static Function, Vec<Node>),
}

/// Something an expression refers to outside itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reference<'a> {
    /// `$NAME`
    Var(&'a str),
    /// `ch("path")`
    Channel(&'a str),
}

struct Function {
    name: &'static str,
    min_args: usize,
    max_args: usize,
    call: fn(&[ExprValue]) -> Result<ExprValue, String>,
}

fn map1(args: &[ExprValue], f: fn(f64) -> f64) -> Result<ExprValue, String> {
    Ok(match &args[0] {
        ExprValue::Num(n) => ExprValue::Num(f(*n)),
        ExprValue::Vec3(v) => ExprValue::Vec3(v.map(f)),
        ExprValue::Str(_) => return Err("expected a number or vector, found a string".into()),
    })
}

fn number_op(op: BinOp, x: f64, y: f64) -> f64 {
    match op {
        BinOp::Add => x + y,
        BinOp::Sub => x - y,
        BinOp::Mul => x * y,
        BinOp::Div => x / y,
        BinOp::Rem => libm::fmod(x, y),
        BinOp::Pow => libm::pow(x, y),
        BinOp::Lt => (x < y) as u8 as f64,
        BinOp::Le => (x <= y) as u8 as f64,
        BinOp::Gt => (x > y) as u8 as f64,
        BinOp::Ge => (x >= y) as u8 as f64,
        BinOp::Eq => (x == y) as u8 as f64,
        BinOp::Ne => (x != y) as u8 as f64,
        BinOp::And => (x != 0.0 && y != 0.0) as u8 as f64,
        BinOp::Or => (x != 0.0 || y != 0.0) as u8 as f64,
    }
}

fn arithmetic(op: BinOp, a: &ExprValue, b: &ExprValue) -> Result<ExprValue, String> {
    let f = |x, y| number_op(op, x, y);
    Ok(match (a, b) {
        (ExprValue::Num(x), ExprValue::Num(y)) => ExprValue::Num(f(*x, *y)),
        (ExprValue::Str(x), ExprValue::Str(y)) if op == BinOp::Add => ExprValue::Str(format!("{x}{y}").into()),
        (ExprValue::Str(_), _) | (_, ExprValue::Str(_)) => {
            return Err("strings only support + with another string".into());
        }
        _ => {
            let (x, y) = (a.vec()?, b.vec()?);
            ExprValue::Vec3([f(x[0], y[0]), f(x[1], y[1]), f(x[2], y[2])])
        }
    })
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn to_vec3(v: [f64; 3]) -> Vec3 {
    Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32)
}

fn seed_arg(args: &[ExprValue], index: usize) -> Result<u32, String> {
    Ok(args.get(index).map(ExprValue::num).transpose()?.unwrap_or(0.0) as i64 as u32)
}

fn smooth_step(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn fbm(point: [f64; 3], octaves: f64, seed: u32) -> f64 {
    noise::fbm(to_vec3(point), octaves as u32, 2.0, 0.5, |p, octave| {
        noise::perlin3(p, seed ^ (octave << 16))
    }) as f64
}

macro_rules! functions {
    ($($name:literal, $min:literal, $max:literal, $call:expr;)*) => {
        const FUNCTIONS: &[Function] = &[$(Function { name: $name, min_args: $min, max_args: $max, call: $call },)*];
    };
}

functions! {
    "sin", 1, 1, |a| map1(a, libm::sin);
    "cos", 1, 1, |a| map1(a, libm::cos);
    "tan", 1, 1, |a| map1(a, libm::tan);
    "asin", 1, 1, |a| map1(a, libm::asin);
    "acos", 1, 1, |a| map1(a, libm::acos);
    "atan", 1, 1, |a| map1(a, libm::atan);
    "atan2", 2, 2, |a| Ok(libm::atan2(a[0].num()?, a[1].num()?).into());
    "sqrt", 1, 1, |a| map1(a, libm::sqrt);
    "abs", 1, 1, |a| map1(a, libm::fabs);
    "floor", 1, 1, |a| map1(a, libm::floor);
    "ceil", 1, 1, |a| map1(a, libm::ceil);
    "round", 1, 1, |a| map1(a, libm::round);
    "fract", 1, 1, |a| map1(a, |x| x - libm::floor(x));
    "sign", 1, 1, |a| map1(a, |x| if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 });
    "exp", 1, 1, |a| map1(a, libm::exp);
    "log", 1, 1, |a| map1(a, libm::log);
    "rad", 1, 1, |a| map1(a, f64::to_radians);
    "deg", 1, 1, |a| map1(a, f64::to_degrees);
    "pow", 2, 2, |a| arithmetic(BinOp::Pow, &a[0], &a[1]);
    "min", 2, 8, |a| a[1..].iter().try_fold(a[0].num()?, |m, v| Ok(m.min(v.num()?))).map(ExprValue::Num);
    "max", 2, 8, |a| a[1..].iter().try_fold(a[0].num()?, |m, v| Ok(m.max(v.num()?))).map(ExprValue::Num);
    "clamp", 3, 3, |a| Ok(a[0].num()?.max(a[1].num()?).min(a[2].num()?).into());
    // lerp(a, b, t): numbers or vectors.
    "lerp", 3, 3, |a| {
        let span = arithmetic(BinOp::Sub, &a[1], &a[0])?;
        arithmetic(BinOp::Add, &a[0], &arithmetic(BinOp::Mul, &span, &a[2])?)
    };
    "smoothstep", 3, 3, |a| {
        let (e0, e1, x) = (a[0].num()?, a[1].num()?, a[2].num()?);
        Ok(smooth_step(e0, e1, x).into())
    };
    // fit(x, from_lo, from_hi, to_lo, to_hi), clamped.
    "fit", 5, 5, |a| {
        let n = |i: usize| a[i].num();
        let t = ((n(0)? - n(1)?) / (n(2)? - n(1)?)).clamp(0.0, 1.0);
        Ok((n(3)? + (n(4)? - n(3)?) * t).into())
    };
    "if", 3, 3, |a| Ok(if a[0].truthy()? { a[1].clone() } else { a[2].clone() });
    "vec3", 3, 3, |a| Ok(ExprValue::Vec3([a[0].num()?, a[1].num()?, a[2].num()?]));
    "length", 1, 1, |a| { let v = a[0].vec()?; Ok(libm::sqrt(dot(v, v)).into()) };
    "distance", 2, 2, |a| {
        let (p, q) = (a[0].vec()?, a[1].vec()?);
        let d = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        Ok(libm::sqrt(dot(d, d)).into())
    };
    "dot", 2, 2, |a| Ok(dot(a[0].vec()?, a[1].vec()?).into());
    "cross", 2, 2, |a| {
        let (p, q) = (a[0].vec()?, a[1].vec()?);
        Ok(ExprValue::Vec3([p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]]))
    };
    "normalize", 1, 1, |a| {
        let v = a[0].vec()?;
        let length = libm::sqrt(dot(v, v));
        Ok(ExprValue::Vec3(if length > 0.0 { v.map(|c| c / length) } else { v }))
    };
    // noise(p [, seed]): perlin noise in -1..1 at a number or vector.
    "noise", 1, 2, |a| Ok((noise::perlin3(to_vec3(a[0].vec()?), seed_arg(a, 1)?) as f64).into());
    // fbm(p, octaves [, seed]): layered perlin noise in -1..1.
    "fbm", 2, 3, |a| {
        let seed = seed_arg(a, 2)?;
        Ok(fbm(a[0].vec()?, a[1].num()?, seed).into())
    };
    // rand(x [, seed]): a hash of a number or vector in 0..1.
    "rand", 1, 2, |a| {
        let v = a[0].vec()?;
        let h = v.iter().fold(seed_arg(a, 1)? as u64, |h, c| mix64(h ^ (*c as f32).to_bits() as u64));
        Ok((unit_f32(h as u32) as f64).into())
    };
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num(f64),
    Str(String),
    Ident(String),
    Var(String),
    Attr(Option<AttribType>, String),
    Punct(&'static str),
    End,
}

const PUNCT: &[&str] = &[
    "+=", "-=", "*=", "/=", "==", "!=", "<=", ">=", "&&", "||", "+", "-", "*", "/", "%", "^", "<", ">", "!", "?", ":",
    "(", ")", ",", ".", "=", ";",
];

fn lex(source: &str) -> Result<Vec<(Token, usize)>, ExprError> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    let word = |start: usize| {
        let len = bytes[start..]
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric() || **c == b'_')
            .count();
        (source[start..start + len].to_owned(), start + len)
    };
    while i < bytes.len() {
        let (start, c) = (i, bytes[i]);
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let token = if c.is_ascii_digit() || (c == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit)) {
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] | 32) == b'e' {
                i += 1;
                if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                    i += 1;
                }
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let text = &source[start..i];
            Token::Num(text.parse().map_err(|_| ExprError {
                message: format!("`{text}` is not a number"),
                pos: start,
            })?)
        } else if c == b'"' || c == b'\'' {
            let len = bytes[i + 1..].iter().position(|&b| b == c).ok_or(ExprError {
                message: "this string is never closed".into(),
                pos: start,
            })?;
            i += len + 2;
            Token::Str(source[start + 1..start + 1 + len].to_owned())
        } else if c == b'$' {
            let (name, end) = word(i + 1);
            i = end;
            Token::Var(name)
        } else if c == b'@' || (bytes.get(i + 1) == Some(&b'@') && b"fivs".contains(&c)) {
            let hint = match c {
                b'f' => Some(AttribType::F32),
                b'i' => Some(AttribType::I32),
                b'v' => Some(AttribType::Vec3),
                b's' => Some(AttribType::Str),
                _ => None,
            };
            let name_start = i + 1 + hint.is_some() as usize;
            // Attribute names may contain a colon, as in `group:roof`.
            let len = bytes[name_start..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || **c == b'_' || **c == b':')
                .count();
            i = name_start + len;
            Token::Attr(hint, source[name_start..i].to_owned())
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let (name, end) = word(i);
            i = end;
            Token::Ident(name)
        } else if let Some(p) = PUNCT.iter().find(|p| source[i..].starts_with(**p)) {
            i += p.len();
            Token::Punct(p)
        } else {
            let found = source[i..].chars().next().unwrap_or(' ');
            return Err(ExprError {
                message: format!("unexpected character `{found}`"),
                pos: start,
            });
        };
        if matches!(&token, Token::Var(n) | Token::Attr(_, n) if n.is_empty()) {
            return Err(ExprError {
                message: "expected a name here".into(),
                pos: i,
            });
        }
        tokens.push((token, start));
    }
    tokens.push((Token::End, source.len()));
    Ok(tokens)
}

/// A variable of per-element code: an attribute (`@name`) or a local.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Slot {
    pub name: String,
    pub is_attr: bool,
    /// Type requested by a prefix such as `i@`.
    pub hint: Option<AttribType>,
    pub written: bool,
}

struct Parser {
    tokens: Vec<(Token, usize)>,
    at: usize,
    /// `None` when parsing a parameter expression, where slots are not allowed.
    slots: Option<Vec<Slot>>,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.at].0
    }

    fn pos(&self) -> usize {
        self.tokens[self.at].1
    }

    fn next(&mut self) -> Token {
        let token = self.tokens[self.at].0.clone();
        self.at = (self.at + 1).min(self.tokens.len() - 1);
        token
    }

    fn error<T>(&self, message: impl Into<String>) -> Result<T, ExprError> {
        Err(ExprError {
            message: message.into(),
            pos: self.pos(),
        })
    }

    fn eat(&mut self, punct: &str) -> bool {
        let hit = matches!(self.peek(), Token::Punct(p) if *p == punct);
        if hit {
            self.next();
        }
        hit
    }

    fn expect(&mut self, punct: &str) -> Result<(), ExprError> {
        if self.eat(punct) {
            Ok(())
        } else {
            self.error(format!("expected `{punct}`"))
        }
    }

    fn slot(&mut self, name: &str, is_attr: bool, hint: Option<AttribType>, pos: usize) -> Result<usize, ExprError> {
        let Some(slots) = &mut self.slots else {
            let what = if is_attr {
                format!("@{name}: attributes are")
            } else {
                format!("`{name}`: variables are")
            };
            return Err(ExprError {
                message: format!("{what} only available in per-element code"),
                pos,
            });
        };
        let index = slots
            .iter()
            .position(|s| s.name == name && s.is_attr == is_attr)
            .unwrap_or_else(|| {
                slots.push(Slot {
                    name: name.to_owned(),
                    is_attr,
                    hint: None,
                    written: false,
                });
                slots.len() - 1
            });
        slots[index].hint = slots[index].hint.or(hint);
        Ok(index)
    }

    fn ternary(&mut self) -> Result<Node, ExprError> {
        let condition = self.binary(0)?;
        if !self.eat("?") {
            return Ok(condition);
        }
        let yes = self.ternary()?;
        self.expect(":")?;
        Ok(Node::Ternary(
            Box::new(condition),
            Box::new(yes),
            Box::new(self.ternary()?),
        ))
    }

    fn binary(&mut self, level: usize) -> Result<Node, ExprError> {
        const LEVELS: &[&[(&str, BinOp)]] = &[
            &[("||", BinOp::Or)],
            &[("&&", BinOp::And)],
            &[
                ("==", BinOp::Eq),
                ("!=", BinOp::Ne),
                ("<=", BinOp::Le),
                (">=", BinOp::Ge),
                ("<", BinOp::Lt),
                (">", BinOp::Gt),
            ],
            &[("+", BinOp::Add), ("-", BinOp::Sub)],
            &[("*", BinOp::Mul), ("/", BinOp::Div), ("%", BinOp::Rem)],
        ];
        if level == LEVELS.len() {
            return self.unary();
        }
        let mut left = self.binary(level + 1)?;
        while let Some(&(_, op)) = LEVELS[level]
            .iter()
            .find(|(p, _)| matches!(self.peek(), Token::Punct(q) if q == p))
        {
            self.next();
            left = Node::Binary(op, Box::new(left), Box::new(self.binary(level + 1)?));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Node, ExprError> {
        if self.eat("-") {
            Ok(Node::Neg(Box::new(self.unary()?)))
        } else if self.eat("!") {
            Ok(Node::Not(Box::new(self.unary()?)))
        } else {
            let base = self.postfix()?;
            // Right associative, and binds tighter than unary minus: -2^2 is -4.
            if self.eat("^") {
                Ok(Node::Binary(BinOp::Pow, Box::new(base), Box::new(self.unary()?)))
            } else {
                Ok(base)
            }
        }
    }

    fn postfix(&mut self) -> Result<Node, ExprError> {
        let mut node = self.primary()?;
        while self.eat(".") {
            node = Node::Member(Box::new(node), self.component()?);
        }
        Ok(node)
    }

    fn component(&mut self) -> Result<usize, ExprError> {
        let pos = self.pos();
        match self.next() {
            Token::Ident(c) if c == "x" || c == "r" => Ok(0),
            Token::Ident(c) if c == "y" || c == "g" => Ok(1),
            Token::Ident(c) if c == "z" || c == "b" => Ok(2),
            _ => Err(ExprError {
                message: "expected a component: x, y or z".into(),
                pos,
            }),
        }
    }

    fn primary(&mut self) -> Result<Node, ExprError> {
        let pos = self.pos();
        match self.next() {
            Token::Num(n) => Ok(Node::Const(ExprValue::Num(n))),
            Token::Str(s) => Ok(Node::Const(ExprValue::Str(s.into()))),
            Token::Var(name) => Ok(Node::Var(name)),
            Token::Attr(hint, name) => Ok(Node::Slot(self.slot(&name, true, hint, pos)?)),
            Token::Punct("(") => {
                let inner = self.ternary()?;
                self.expect(")")?;
                Ok(inner)
            }
            Token::Ident(name) if self.eat("(") => {
                let mut args = Vec::new();
                while !self.eat(")") {
                    if !args.is_empty() {
                        self.expect(",")?;
                    }
                    args.push(self.ternary()?);
                }
                if name == "ch" {
                    return match args.as_slice() {
                        [Node::Const(ExprValue::Str(path))] => Ok(Node::Channel(path.to_string())),
                        _ => Err(ExprError {
                            message: "ch() takes one quoted path, such as ch(\"../height\")".into(),
                            pos,
                        }),
                    };
                }
                let function = FUNCTIONS.iter().find(|f| f.name == name).ok_or(ExprError {
                    message: format!("unknown function `{name}`"),
                    pos,
                })?;
                if args.len() < function.min_args || args.len() > function.max_args {
                    let want = if function.min_args == function.max_args {
                        function.min_args.to_string()
                    } else {
                        format!("{} to {}", function.min_args, function.max_args)
                    };
                    return Err(ExprError {
                        message: format!("{name}() takes {want} arguments, found {}", args.len()),
                        pos,
                    });
                }
                Ok(Node::Call(function, args))
            }
            Token::Ident(name) => match name.as_str() {
                "PI" => Ok(Node::Const(ExprValue::Num(std::f64::consts::PI))),
                "TAU" => Ok(Node::Const(ExprValue::Num(std::f64::consts::TAU))),
                "true" => Ok(Node::Const(true.into())),
                "false" => Ok(Node::Const(false.into())),
                _ => Ok(Node::Slot(self.slot(&name, false, None, pos)?)),
            },
            _ => Err(ExprError {
                message: "expected a value".into(),
                pos,
            }),
        }
    }

    fn statement(&mut self) -> Result<Statement, ExprError> {
        let pos = self.pos();
        let slot = match self.next() {
            Token::Attr(hint, name) => self.slot(&name, true, hint, pos)?,
            Token::Ident(name) => self.slot(&name, false, None, pos)?,
            _ => {
                return Err(ExprError {
                    message: "expected an assignment, such as `@P.y = 0;`".into(),
                    pos,
                });
            }
        };
        let component = if self.eat(".") { Some(self.component()?) } else { None };
        let compound = [
            ("+=", BinOp::Add),
            ("-=", BinOp::Sub),
            ("*=", BinOp::Mul),
            ("/=", BinOp::Div),
        ];
        let op = compound.into_iter().find(|(p, _)| self.eat(p)).map(|(_, op)| op);
        if op.is_none() {
            self.expect("=")?;
        }
        let mut value = self.ternary()?;
        if let Some(op) = op {
            let target = match component {
                Some(c) => Node::Member(Box::new(Node::Slot(slot)), c),
                None => Node::Slot(slot),
            };
            value = Node::Binary(op, Box::new(target), Box::new(value));
        }
        self.slots.as_mut().expect("statements are only parsed in code")[slot].written = true;
        if !self.eat(";") && *self.peek() != Token::End {
            return self.error("expected `;`");
        }
        Ok(Statement { slot, component, value })
    }
}

fn eval(node: &Node, slots: &[ExprValue]) -> Result<ExprValue, String> {
    Ok(match node {
        Node::Const(v) => v.clone(),
        Node::Var(name) => return Err(format!("${name} is not bound")),
        Node::Channel(path) => return Err(format!("ch(\"{path}\") is not bound")),
        Node::Slot(i) => slots[*i].clone(),
        Node::Member(inner, component) => match eval(inner, slots)? {
            ExprValue::Vec3(v) => ExprValue::Num(v[*component]),
            other => return Err(format!("a {} has no components", other.type_name())),
        },
        Node::Neg(inner) => arithmetic(BinOp::Sub, &ExprValue::Num(0.0), &eval(inner, slots)?)?,
        Node::Not(inner) => (!eval(inner, slots)?.truthy()?).into(),
        Node::Binary(op, a, b) => {
            let a = eval(a, slots)?;
            // Short circuit, so `x != 0 && 1 / x > 2` is safe.
            match op {
                BinOp::And if !a.truthy()? => return Ok(false.into()),
                BinOp::Or if a.truthy()? => return Ok(true.into()),
                _ => {}
            }
            let b = eval(b, slots)?;
            match op {
                BinOp::And | BinOp::Or => b.truthy()?.into(),
                BinOp::Eq => (a == b).into(),
                BinOp::Ne => (a != b).into(),
                BinOp::Lt => (a.num()? < b.num()?).into(),
                BinOp::Le => (a.num()? <= b.num()?).into(),
                BinOp::Gt => (a.num()? > b.num()?).into(),
                BinOp::Ge => (a.num()? >= b.num()?).into(),
                _ => arithmetic(*op, &a, &b)?,
            }
        }
        Node::Ternary(condition, yes, no) => eval(if eval(condition, slots)?.truthy()? { yes } else { no }, slots)?,
        Node::Call(function, args) => {
            // A terrain wrangle makes millions of these calls. Small fixed
            // arrays keep the usual scalar and vector calls off the heap.
            let call = function.call;
            match args.as_slice() {
                [a] => call(&[eval(a, slots)?]),
                [a, b] => call(&[eval(a, slots)?, eval(b, slots)?]),
                [a, b, c] => call(&[eval(a, slots)?, eval(b, slots)?, eval(c, slots)?]),
                _ => call(&args.iter().map(|a| eval(a, slots)).collect::<Result<Vec<_>, _>>()?),
            }
            .map_err(|e| format!("{}(): {e}", function.name))?
        }
    })
}

fn visit(node: &mut Node, f: &mut dyn FnMut(&mut Node) -> Result<(), String>) -> Result<(), String> {
    match node {
        Node::Member(a, _) | Node::Neg(a) | Node::Not(a) => visit(a, f)?,
        Node::Binary(_, a, b) => {
            visit(a, f)?;
            visit(b, f)?;
        }
        Node::Ternary(a, b, c) => {
            visit(a, f)?;
            visit(b, f)?;
            visit(c, f)?;
        }
        Node::Call(_, args) => args.iter_mut().try_for_each(|a| visit(a, f))?,
        Node::Const(_) | Node::Var(_) | Node::Channel(_) | Node::Slot(_) => {}
    }
    f(node)
}

fn bind(node: &mut Node, resolve: &mut dyn FnMut(Reference) -> Result<ExprValue, String>) -> Result<(), String> {
    visit(node, &mut |n| {
        let value = match n {
            Node::Var(name) => resolve(Reference::Var(name))?,
            Node::Channel(path) => resolve(Reference::Channel(path))?,
            _ => return Ok(()),
        };
        *n = Node::Const(value);
        Ok(())
    })
}

impl fmt::Debug for Function {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}()", self.name)
    }
}

impl PartialEq for Function {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

/// A parsed parameter expression.
#[derive(Clone, Debug, PartialEq)]
pub struct Expr(Node);

impl Expr {
    pub fn parse(source: &str) -> Result<Self, ExprError> {
        let mut parser = Parser {
            tokens: lex(source)?,
            at: 0,
            slots: None,
        };
        let node = parser.ternary()?;
        if *parser.peek() != Token::End {
            return parser.error("unexpected text after the expression");
        }
        Ok(Self(node))
    }

    /// Evaluates the expression, asking `resolve` for each `$NAME` and `ch()`.
    pub fn eval(&self, resolve: &mut dyn FnMut(Reference) -> Result<ExprValue, String>) -> Result<ExprValue, String> {
        let mut node = self.0.clone();
        bind(&mut node, resolve)?;
        eval(&node, &[])
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Statement {
    pub slot: usize,
    pub component: Option<usize>,
    value: Node,
}

impl Statement {
    pub(crate) fn eval(&self, slots: &[ExprValue]) -> Result<ExprValue, String> {
        eval(&self.value, slots)
    }
}

/// Parsed per-element code: a list of assignments to attributes and locals.
/// Run it over attributes with [`Program::run`].
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    source: String,
    pub(crate) statements: Vec<Statement>,
    pub(crate) slots: Vec<Slot>,
    /// The values bound to `$NAME` and `ch()` references, in order of use.
    /// They are part of the program's identity for caching.
    bound: Vec<ExprValue>,
}

impl Program {
    pub fn parse(source: &str) -> Result<Self, ExprError> {
        let mut parser = Parser {
            tokens: lex(source)?,
            at: 0,
            slots: Some(Vec::new()),
        };
        let mut statements = Vec::new();
        while *parser.peek() != Token::End {
            statements.push(parser.statement()?);
        }
        Ok(Self {
            source: source.to_owned(),
            statements,
            slots: parser.slots.unwrap_or_default(),
            bound: Vec::new(),
        })
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    /// Replaces every `$NAME` and `ch()` with the value `resolve` returns.
    /// A program must be bound before it runs.
    pub fn bind(&mut self, resolve: &mut dyn FnMut(Reference) -> Result<ExprValue, String>) -> Result<(), String> {
        let mut bound = std::mem::take(&mut self.bound);
        for statement in &mut self.statements {
            bind(&mut statement.value, &mut |reference| {
                let value = resolve(reference)?;
                bound.push(value.clone());
                Ok(value)
            })?;
            // After binding, fold small numeric constants once per program.
            // Keep errors in the expression, since an arm of a conditional
            // might never execute and diagnostics name the failing element.
            visit(&mut statement.value, &mut |node| {
                let fixed = |n: &Node| matches!(n, Node::Const(ExprValue::Num(_) | ExprValue::Vec3(_)));
                let ready = match &*node {
                    Node::Member(a, _) | Node::Neg(a) | Node::Not(a) => fixed(a),
                    Node::Binary(_, a, b) => fixed(a) && fixed(b),
                    // fbm's octave count is user-supplied. Never start a
                    // potentially long evaluation in an unchosen branch.
                    Node::Call(f, args) => f.name != "fbm" && args.iter().all(fixed),
                    _ => false,
                };
                if ready && let Ok(v) = eval(node, &[]) {
                    *node = Node::Const(v);
                }
                Ok(())
            })?;
        }
        self.bound = bound;
        Ok(())
    }

    /// The values that [`Program::bind`] substituted.
    pub fn bound_values(&self) -> &[ExprValue] {
        &self.bound
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calc(source: &str) -> ExprValue {
        Expr::parse(source)
            .unwrap()
            .eval(&mut |r| Err(format!("{r:?}")))
            .unwrap()
    }

    #[test]
    fn arithmetic_and_precedence() {
        assert_eq!(calc("1 + 2 * 3"), ExprValue::Num(7.0));
        assert_eq!(calc("(1 + 2) * 3"), ExprValue::Num(9.0));
        assert_eq!(calc("-2 ^ 2"), ExprValue::Num(-4.0));
        assert_eq!(calc("2 ^ 3 ^ 2"), ExprValue::Num(512.0));
        assert_eq!(calc("7 % 4 + 1e1 + .5"), ExprValue::Num(13.5));
        assert_eq!(calc("1 < 2 && 2 <= 2 ? 10 : 20"), ExprValue::Num(10.0));
        assert_eq!(calc("0 != 0 && 1 / 0 > 2"), ExprValue::Num(0.0));
        assert_eq!(calc("!0 || 1 / 0 > 2"), ExprValue::Num(1.0));
    }

    #[test]
    fn functions_and_vectors() {
        assert_eq!(
            calc("clamp(5, 0, 1) + min(3, 2, 9) + fit(5, 0, 10, 100, 200)"),
            ExprValue::Num(153.0)
        );
        assert_eq!(calc("vec3(1, 2, 3) * 2 + 1"), ExprValue::Vec3([3.0, 5.0, 7.0]));
        assert_eq!(
            calc("length(vec3(3, 4, 0)) + dot(vec3(1, 2, 3), vec3(1, 1, 1))"),
            ExprValue::Num(11.0)
        );
        assert_eq!(calc("cross(vec3(1, 0, 0), vec3(0, 1, 0)).z"), ExprValue::Num(1.0));
        assert_eq!(calc("lerp(vec3(0, 0, 0), vec3(2, 4, 6), 0.5).y"), ExprValue::Num(2.0));
        assert_eq!(calc("'a' + \"b\" == 'ab'"), ExprValue::Num(1.0));
        assert_eq!(calc("round(sin(PI / 2) * 100) + cos(0)"), ExprValue::Num(101.0));
        assert_eq!(calc("rand(4, 2)"), calc("rand(4, 2)"));
        assert_ne!(calc("rand(4, 2)"), calc("rand(4, 3)"));
        assert!(matches!(calc("noise(vec3(0.5, 1.5, 2.5))"), ExprValue::Num(n) if n.abs() <= 1.0));
    }

    #[test]
    fn references_are_resolved() {
        let expr = Expr::parse("$F * 2 + ch('../height')").unwrap();
        let value = expr.eval(&mut |r| match r {
            Reference::Var("F") => Ok(ExprValue::Num(10.0)),
            Reference::Channel("../height") => Ok(ExprValue::Num(0.5)),
            other => Err(format!("unknown {other:?}")),
        });
        assert_eq!(value, Ok(ExprValue::Num(20.5)));
        assert!(
            expr.eval(&mut |_| Err("nothing here".into()))
                .unwrap_err()
                .contains("nothing here")
        );
    }

    #[test]
    fn errors_point_at_the_problem() {
        let error = |source: &str| Expr::parse(source).unwrap_err();
        assert_eq!(
            error("1 + "),
            ExprError {
                message: "expected a value".into(),
                pos: 4
            }
        );
        assert_eq!(error("1 + frob(2)").message, "unknown function `frob`");
        assert_eq!(error("sin(1, 2)").message, "sin() takes 1 arguments, found 2");
        assert_eq!(
            error("@P.y + 1").message,
            "@P: attributes are only available in per-element code"
        );
        assert_eq!(error("1 2").message, "unexpected text after the expression");
        assert_eq!(error("ch(1)").pos, 0);
        assert_eq!(error("3 # 4").pos, 2);
        assert_eq!(error("'open").message, "this string is never closed");
        assert_eq!(error("1 + ").to_string(), "expected a value (at column 5)");
        let run = |source: &str| {
            Expr::parse(source)
                .unwrap()
                .eval(&mut |_| Ok(ExprValue::Num(0.0)))
                .unwrap_err()
        };
        assert_eq!(run("sin('x')"), "sin(): expected a number or vector, found a string");
        assert_eq!(run("1 < vec3(1, 2, 3)"), "expected a number, found a vector");
    }

    #[test]
    fn wrangles_fold_constants_after_binding_and_keep_lazy_errors() {
        let mut program =
            Program::parse("a = vec3(1 + 2, -$K, max(1, 2, 3, 4)); b = @flag ? dot(a, a) : sin('bad')").unwrap();
        program.bind(&mut |_| Ok(ExprValue::Num(4.0))).unwrap();
        let colour = ExprValue::Vec3([3.0, -4.0, 4.0]);
        assert_eq!(program.statements[0].value, Node::Const(colour.clone()));
        assert_eq!(program.bound_values(), &[ExprValue::Num(4.0)]);
        let mut slots = vec![ExprValue::Num(0.0); program.slots.len()];
        let flag = program.slots.iter().position(|s| s.name == "flag").unwrap();
        slots[program.statements[0].slot] = colour;
        slots[flag] = ExprValue::Num(1.0);
        assert_eq!(program.statements[1].eval(&slots).unwrap(), ExprValue::Num(41.0));
        slots[flag] = ExprValue::Num(0.0);
        assert!(program.statements[1].eval(&slots).unwrap_err().starts_with("sin():"));
    }

    #[test]
    fn programs_track_their_slots() {
        let mut program =
            Program::parse("h = noise(@P * $FREQ); @P.y += h; i@id = @elemnum; @Cd = vec3(h, h, h)").unwrap();
        let names: Vec<_> = program
            .slots
            .iter()
            .map(|s| (s.name.as_str(), s.is_attr, s.written))
            .collect();
        assert_eq!(
            names,
            [
                ("h", false, true),
                ("P", true, true),
                ("id", true, true),
                ("elemnum", true, false),
                ("Cd", true, true)
            ]
        );
        assert_eq!(program.slots[2].hint, Some(AttribType::I32));
        program.bind(&mut |_| Ok(ExprValue::Num(0.25))).unwrap();
        assert_eq!(program.bound_values(), [ExprValue::Num(0.25)]);
        assert_eq!(Program::parse("@P.y = 1 @Cd = 2").unwrap_err().message, "expected `;`");
        assert_eq!(
            Program::parse("3 = 4").unwrap_err().message,
            "expected an assignment, such as `@P.y = 0;`"
        );
    }
}
