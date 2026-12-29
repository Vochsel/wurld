//! Parameter schemas, the values written in graph files, and resolved values.

use crate::expr::{ExprValue, Program};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::sync::Arc;
use wurld_core::{StableHasher, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParamType {
    Float,
    Int,
    Bool,
    Vec3,
    /// A linear RGB colour; a `Vec3` that editors show as a swatch.
    Color,
    String,
    /// One of `choices`.
    Enum,
    /// Per-element code in the expression language, run by the node.
    Code,
}

/// The schema of one parameter of a node type or of a graph.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParamDef {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: ParamType,
    pub default: ParamSpec,
    /// Suggested range for sliders. Not enforced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub doc: String,
}

impl ParamDef {
    fn new(name: &str, ty: ParamType, default: ParamSpec) -> Self {
        Self {
            name: name.to_owned(),
            ty,
            default,
            min: None,
            max: None,
            choices: Vec::new(),
            doc: String::new(),
        }
    }

    pub fn float(name: &str, default: f64) -> Self {
        Self::new(name, ParamType::Float, ParamSpec::Num(default))
    }

    pub fn int(name: &str, default: i64) -> Self {
        Self::new(name, ParamType::Int, ParamSpec::Num(default as f64))
    }

    pub fn bool(name: &str, default: bool) -> Self {
        Self::new(name, ParamType::Bool, ParamSpec::Bool(default))
    }

    pub fn vec3(name: &str, default: [f64; 3]) -> Self {
        Self::new(
            name,
            ParamType::Vec3,
            ParamSpec::List(default.map(ParamSpec::Num).to_vec()),
        )
    }

    pub fn color(name: &str, default: [f64; 3]) -> Self {
        Self {
            ty: ParamType::Color,
            ..Self::vec3(name, default)
        }
    }

    pub fn string(name: &str, default: &str) -> Self {
        Self::new(name, ParamType::String, ParamSpec::Str(default.to_owned()))
    }

    /// An enum. The first choice is the default.
    pub fn choice(name: &str, choices: &[&str]) -> Self {
        let mut def = Self::new(name, ParamType::Enum, ParamSpec::Str(choices[0].to_owned()));
        def.choices = choices.iter().map(|c| (*c).to_owned()).collect();
        def
    }

    pub fn code(name: &str, default: &str) -> Self {
        Self::new(name, ParamType::Code, ParamSpec::Str(default.to_owned()))
    }

    pub fn range(mut self, min: f64, max: f64) -> Self {
        (self.min, self.max) = (Some(min), Some(max));
        self
    }

    pub fn doc(mut self, doc: &str) -> Self {
        self.doc = doc.to_owned();
        self
    }
}

/// A parameter as written in a graph file: a number, a boolean, a string, a
/// list of these, or an expression (a string that starts with `=`).
#[derive(Clone, Debug, PartialEq)]
pub enum ParamSpec {
    Num(f64),
    Bool(bool),
    Str(String),
    /// Expression source, without the leading `=`.
    Expr(String),
    List(Vec<ParamSpec>),
}

impl Serialize for ParamSpec {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            // Whole numbers are written without a fraction, as people write them.
            ParamSpec::Num(n) if n.fract() == 0.0 && n.abs() < 9e15 => serializer.serialize_i64(*n as i64),
            ParamSpec::Num(n) => serializer.serialize_f64(*n),
            ParamSpec::Bool(b) => serializer.serialize_bool(*b),
            // A literal that starts with `=` is written as a string expression.
            ParamSpec::Str(s) if s.starts_with('=') => serializer.serialize_str(&format!("=\"{s}\"")),
            ParamSpec::Str(s) => serializer.serialize_str(s),
            ParamSpec::Expr(e) => serializer.serialize_str(&format!("={e}")),
            ParamSpec::List(items) => items.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for ParamSpec {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Bool(bool),
            Num(f64),
            Str(String),
            List(Vec<ParamSpec>),
        }
        Ok(match Raw::deserialize(deserializer)? {
            Raw::Bool(b) => ParamSpec::Bool(b),
            Raw::Num(n) => ParamSpec::Num(n),
            Raw::Str(s) => match s.strip_prefix('=') {
                Some(expr) => ParamSpec::Expr(expr.to_owned()),
                None => ParamSpec::Str(s),
            },
            Raw::List(items) => ParamSpec::List(items),
        })
    }
}

/// A parameter after expressions are evaluated and the type is checked.
#[derive(Clone, Debug, PartialEq)]
pub enum PValue {
    /// Float, Int (already rounded) and Bool (0 or 1).
    Num(f64),
    Vec3([f64; 3]),
    Str(Arc<str>),
    Code(Arc<Program>),
}

impl PValue {
    /// Converts an expression result to the type of `def`.
    pub(crate) fn coerce(def: &ParamDef, value: ExprValue) -> Result<PValue, String> {
        let mismatch = |want: &str| Err(format!("expected {want}, found a {}", value.type_name()));
        match (def.ty, &value) {
            (ParamType::Float, ExprValue::Num(n)) => Ok(PValue::Num(*n)),
            (ParamType::Int, ExprValue::Num(n)) if n.is_finite() => Ok(PValue::Num(n.round())),
            (ParamType::Bool, ExprValue::Num(n)) => Ok(PValue::Num((*n != 0.0) as u8 as f64)),
            (ParamType::Vec3 | ParamType::Color, ExprValue::Vec3(v)) => Ok(PValue::Vec3(*v)),
            (ParamType::Vec3 | ParamType::Color, ExprValue::Num(n)) => Ok(PValue::Vec3([*n; 3])),
            (ParamType::String, ExprValue::Str(s)) => Ok(PValue::Str(s.clone())),
            (ParamType::Enum, ExprValue::Str(s)) if def.choices.iter().any(|c| **c == **s) => {
                Ok(PValue::Str(s.clone()))
            }
            (ParamType::Enum, ExprValue::Str(s)) => Err(format!("`{s}` is not one of: {}", def.choices.join(", "))),
            (ParamType::Float | ParamType::Int | ParamType::Bool, _) => mismatch("a number"),
            (ParamType::Vec3 | ParamType::Color, _) => mismatch("a vector"),
            (ParamType::String | ParamType::Enum | ParamType::Code, _) => mismatch("a string"),
        }
    }

    pub(crate) fn to_expr(&self) -> Result<ExprValue, String> {
        match self {
            PValue::Num(n) => Ok(ExprValue::Num(*n)),
            PValue::Vec3(v) => Ok(ExprValue::Vec3(*v)),
            PValue::Str(s) => Ok(ExprValue::Str(s.clone())),
            PValue::Code(_) => Err("a code parameter has no value".into()),
        }
    }

    pub(crate) fn hash(&self, hasher: &mut StableHasher) {
        fn value(v: &ExprValue, hasher: &mut StableHasher) {
            match v {
                ExprValue::Num(n) => hasher.u64(1).f64(*n),
                ExprValue::Vec3(v) => hasher.u64(2).f64(v[0]).f64(v[1]).f64(v[2]),
                ExprValue::Str(s) => hasher.u64(3).str(s),
            };
        }
        match self {
            PValue::Num(n) => value(&ExprValue::Num(*n), hasher),
            PValue::Vec3(v) => value(&ExprValue::Vec3(*v), hasher),
            PValue::Str(s) => value(&ExprValue::Str(s.clone()), hasher),
            PValue::Code(program) => {
                hasher.u64(4).str(program.source());
                program.bound_values().iter().for_each(|v| value(v, hasher));
            }
        }
    }
}

/// The resolved parameters of one node, by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Params(pub(crate) BTreeMap<String, PValue>);

impl Params {
    pub fn get(&self, name: &str) -> Option<&PValue> {
        self.0.get(name)
    }

    /// A numeric parameter. Panics if the node's schema has no such number:
    /// that is a bug in the node, which its test will catch.
    pub fn f64(&self, name: &str) -> f64 {
        match self.0.get(name) {
            Some(PValue::Num(n)) => *n,
            other => panic!("parameter `{name}` is not a number in this node's schema (found {other:?})"),
        }
    }

    pub fn vec3(&self, name: &str) -> Vec3 {
        match self.0.get(name) {
            Some(PValue::Vec3(v)) => Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32),
            other => panic!("parameter `{name}` is not a vector in this node's schema (found {other:?})"),
        }
    }

    pub fn str(&self, name: &str) -> &str {
        match self.0.get(name) {
            Some(PValue::Str(s)) => s,
            other => panic!("parameter `{name}` is not a string in this node's schema (found {other:?})"),
        }
    }

    pub fn program(&self, name: &str) -> &Program {
        match self.0.get(name) {
            Some(PValue::Code(p)) => p,
            other => panic!("parameter `{name}` is not code in this node's schema (found {other:?})"),
        }
    }

    pub(crate) fn hash(&self, hasher: &mut StableHasher) {
        for (name, value) in &self.0 {
            hasher.str(name);
            value.hash(hasher);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_round_trip_as_plain_json() {
        let json = r#"[1,2.5,true,"oak","=$F * 2",[0,"=ch(\"../height\")",0]]"#;
        let specs: Vec<ParamSpec> = serde_json::from_str(json).unwrap();
        assert_eq!(specs[0], ParamSpec::Num(1.0));
        assert_eq!(specs[3], ParamSpec::Str("oak".into()));
        assert_eq!(specs[4], ParamSpec::Expr("$F * 2".into()));
        assert!(matches!(&specs[5], ParamSpec::List(items) if items[1] == ParamSpec::Expr("ch(\"../height\")".into())));
        assert_eq!(serde_json::to_string(&specs).unwrap(), json);
        // A literal string that starts with `=` survives as a string expression.
        let tricky = serde_json::to_string(&ParamSpec::Str("=x".into())).unwrap();
        assert_eq!(
            serde_json::from_str::<ParamSpec>(&tricky).unwrap(),
            ParamSpec::Expr("\"=x\"".into())
        );
    }

    #[test]
    fn coercion_checks_types() {
        let coerce = |def: &ParamDef, v: ExprValue| PValue::coerce(def, v);
        assert_eq!(
            coerce(&ParamDef::int("n", 0), ExprValue::Num(2.6)),
            Ok(PValue::Num(3.0))
        );
        assert_eq!(
            coerce(&ParamDef::bool("on", false), ExprValue::Num(7.0)),
            Ok(PValue::Num(1.0))
        );
        assert_eq!(
            coerce(&ParamDef::vec3("size", [0.0; 3]), ExprValue::Num(2.0)),
            Ok(PValue::Vec3([2.0; 3]))
        );
        assert_eq!(
            coerce(
                &ParamDef::choice("mode", &["merge", "pack"]),
                ExprValue::Str("stack".into())
            ),
            Err("`stack` is not one of: merge, pack".into())
        );
        assert_eq!(
            coerce(&ParamDef::float("x", 0.0), ExprValue::Str("a".into())),
            Err("expected a number, found a string".into())
        );
    }

    #[test]
    fn schema_json_is_compact() {
        let def = ParamDef::float("height", 6.0)
            .range(1.0, 30.0)
            .doc("Metres to the top.");
        let json = serde_json::to_string(&def).unwrap();
        assert_eq!(
            json,
            r#"{"name":"height","type":"float","default":6,"min":1.0,"max":30.0,"doc":"Metres to the top."}"#
        );
        assert_eq!(serde_json::from_str::<ParamDef>(&json).unwrap(), def);
    }
}
