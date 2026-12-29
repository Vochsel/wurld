//! Graphs written in Rust: a [`Script`] hands out nodes, nodes chain, and
//! [`Script::finish`] gives the [`Graph`]. The typed methods for every node
//! type are generated into `nodes.rs`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;
use wurld_graph::{
    Graph, GraphError, GraphInput, GraphKind, Meta, Node, ParamDef, ParamSpec, PlaceInfo, ValueType, Wire,
};

#[derive(Default)]
struct NodeData {
    ty: String,
    inputs: BTreeMap<String, (bool, Vec<usize>)>,
    params: BTreeMap<String, ParamSpec>,
    name: Option<String>,
    note: String,
    ui: Option<[f32; 2]>,
}

struct Inner {
    kind: GraphKind,
    meta: Meta,
    params: Vec<ParamDef>,
    inputs: Vec<GraphInput>,
    place: Option<PlaceInfo>,
    nodes: Vec<NodeData>,
    display: Option<usize>,
    keep: Vec<usize>,
}

/// A graph being written. Cheap to clone: clones share the graph.
#[derive(Clone)]
pub struct Script(Rc<RefCell<Inner>>);

/// A node of a [`Script`]. The typed nodes in [`crate::nodes`] wrap one.
#[derive(Clone)]
pub struct NodeRef {
    script: Script,
    index: usize,
}

/// An expression the engine evaluates when it cooks, such as `$F * 2`.
#[derive(Clone, Debug, PartialEq)]
pub struct Expr(pub String);

/// An expression from its source: `expr("max(2, $F / 10)")`.
pub fn expr(source: impl Into<String>) -> Expr {
    Expr(source.into())
}

impl fmt::Display for Expr {
    /// Inside another expression, in brackets: `format!("{hour} * 15")`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({})", self.0)
    }
}

/// A promoted parameter of the graph. As a value it is `ch("../name")`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamRef(pub String);

impl fmt::Display for ParamRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ch(\"../{}\")", self.0)
    }
}

macro_rules! arg {
    ($(#[$doc:meta])* $name:ident: $($from:ty => |$v:ident| $spec:expr),* $(,)?) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name(pub ParamSpec);
        impl From<Expr> for $name { fn from(e: Expr) -> Self { Self(ParamSpec::Expr(e.0)) } }
        impl From<&Expr> for $name { fn from(e: &Expr) -> Self { Self(ParamSpec::Expr(e.0.clone())) } }
        impl From<ParamRef> for $name { fn from(p: ParamRef) -> Self { Self(ParamSpec::Expr(p.to_string())) } }
        impl From<&ParamRef> for $name { fn from(p: &ParamRef) -> Self { Self(ParamSpec::Expr(p.to_string())) } }
        impl From<ParamSpec> for $name { fn from(spec: ParamSpec) -> Self { Self(spec) } }
        $(impl From<$from> for $name { fn from($v: $from) -> Self { Self($spec) } })*
    };
}

arg!(
    /// A number, or an expression that gives one.
    Num:
    f64 => |v| ParamSpec::Num(v),
    f32 => |v| ParamSpec::Num(f64::from(v)),
    i32 => |v| ParamSpec::Num(f64::from(v)),
    u32 => |v| ParamSpec::Num(f64::from(v)),
    i64 => |v| ParamSpec::Num(v as f64),
    usize => |v| ParamSpec::Num(v as f64),
);
arg!(
    /// True or false, or an expression (0 is false).
    Flag:
    bool => |v| ParamSpec::Bool(v),
);
arg!(
    /// Text: a string, an enum choice or code.
    Text:
    &str => |v| ParamSpec::Str(v.to_owned()),
    String => |v| ParamSpec::Str(v),
    &String => |v| ParamSpec::Str(v.clone()),
);
arg!(
    /// Three numbers (a position, a size, a linear colour), each of which may be an expression.
    Vec3Arg:
    [f64; 3] => |v| ParamSpec::List(v.map(ParamSpec::Num).to_vec()),
    [f32; 3] => |v| ParamSpec::List(v.map(|c| ParamSpec::Num(f64::from(c))).to_vec()),
    [i32; 3] => |v| ParamSpec::List(v.map(|c| ParamSpec::Num(f64::from(c))).to_vec()),
    [Num; 3] => |v| ParamSpec::List(v.map(|c| c.0).to_vec()),
);

/// Any parameter value, for [`NodeRef::set`].
#[derive(Clone, Debug, PartialEq)]
pub struct Arg(pub ParamSpec);

macro_rules! any_arg {
    ($($via:ident: $($from:ty),*;)*) => { $($(impl From<$from> for Arg { fn from(v: $from) -> Self { Self($via::from(v).0) } })*)* };
}
any_arg!(
    Num: f64, f32, i32, u32, i64, usize, Expr, &Expr, ParamRef, &ParamRef, ParamSpec;
    Flag: bool;
    Text: &str, String;
    Vec3Arg: [f64; 3], [f32; 3], [i32; 3], [Num; 3];
);

/// One node or several, for an input.
pub trait Wires {
    fn indices(&self) -> Vec<usize>;
    /// True for lists: a list of one is still written as a list.
    fn many(&self) -> bool {
        false
    }
}

impl<T: AsRef<NodeRef>> Wires for &T {
    fn indices(&self) -> Vec<usize> {
        vec![self.as_ref().index]
    }
}

impl<T: AsRef<NodeRef>, const N: usize> Wires for [&T; N] {
    fn indices(&self) -> Vec<usize> {
        self.iter().map(|n| n.as_ref().index).collect()
    }
    fn many(&self) -> bool {
        true
    }
}

impl Wires for &[NodeRef] {
    fn indices(&self) -> Vec<usize> {
        self.iter().map(|n| n.index).collect()
    }
    fn many(&self) -> bool {
        true
    }
}

impl Wires for Vec<NodeRef> {
    fn indices(&self) -> Vec<usize> {
        self.as_slice().indices()
    }
    fn many(&self) -> bool {
        true
    }
}

impl AsRef<NodeRef> for NodeRef {
    fn as_ref(&self) -> &NodeRef {
        self
    }
}

impl NodeRef {
    fn edit(self, change: impl FnOnce(&mut NodeData)) -> Self {
        change(&mut self.script.0.borrow_mut().nodes[self.index]);
        self
    }

    /// Sets a parameter by name. The typed nodes have a method per parameter instead.
    pub fn set(self, name: &str, value: impl Into<Arg>) -> Self {
        let value = value.into().0;
        self.edit(|n| {
            n.params.insert(name.to_owned(), value);
        })
    }

    /// Wires an input by name to a node, or to several.
    pub fn input(self, name: &str, source: impl Wires) -> Self {
        let wire = (source.many(), source.indices());
        self.edit(|n| {
            n.inputs.insert(name.to_owned(), wire);
        })
    }

    /// Names the node. Unnamed nodes are named after their type.
    pub fn named(self, name: &str) -> Self {
        self.edit(|n| n.name = Some(name.to_owned()))
    }

    /// A note for people reading the graph.
    pub fn note(self, text: &str) -> Self {
        self.edit(|n| n.note = text.to_owned())
    }

    /// Where the node sits in the graph inspector.
    pub fn ui(self, x: f32, y: f32) -> Self {
        self.edit(|n| n.ui = Some([x, y]))
    }

    /// A new node of `ty` whose input `input` reads this one.
    pub fn then(&self, ty: &str, input: &str) -> NodeRef {
        self.script.node(ty).input(input, self)
    }

    pub fn script(&self) -> &Script {
        &self.script
    }
}

impl Script {
    fn new(kind: GraphKind, id: &str) -> Self {
        let meta = Meta {
            id: id.to_owned(),
            ..Meta::default()
        };
        Self(Rc::new(RefCell::new(Inner {
            kind,
            meta,
            params: Vec::new(),
            inputs: Vec::new(),
            place: None,
            nodes: Vec::new(),
            display: None,
            keep: Vec::new(),
        })))
    }

    /// A plain graph.
    pub fn graph() -> Self {
        Self::new(GraphKind::Graph, "")
    }

    /// An asset with the id `category/name`; the category is filled in from it.
    pub fn asset(id: &str) -> Self {
        let script = Self::new(GraphKind::Asset, id);
        script.0.borrow_mut().meta.category = id.split('/').next().unwrap_or_default().to_owned();
        script
    }

    /// A place: its output is a scene.
    pub fn place(id: &str) -> Self {
        Self::new(GraphKind::Place, id)
    }

    /// Edits the header: `script.meta(|m| m.licence = "CC0-1.0".into())`.
    pub fn meta(&self, edit: impl FnOnce(&mut Meta)) -> &Self {
        edit(&mut self.0.borrow_mut().meta);
        self
    }

    /// Promotes a parameter. The result is a value for any node parameter, and
    /// formats as `ch("../name")` inside an expression.
    pub fn param(&self, def: ParamDef) -> ParamRef {
        let name = def.name.clone();
        self.0.borrow_mut().params.push(def);
        ParamRef(name)
    }

    /// Declares an input of an asset, read inside by an `input` node of the same name.
    pub fn declare_input(&self, name: &str, ty: ValueType, doc: &str) -> &Self {
        self.0.borrow_mut().inputs.push(GraphInput {
            name: name.to_owned(),
            ty,
            doc: doc.to_owned(),
        });
        self
    }

    /// The stories shot in a place, as paths beside the place file.
    pub fn stories(&self, stories: &[&str]) -> &Self {
        let mut inner = self.0.borrow_mut();
        inner.place.get_or_insert_with(PlaceInfo::default).stories = stories.iter().map(|s| (*s).to_owned()).collect();
        drop(inner);
        self
    }

    /// The legacy survey a measured place is built from.
    pub fn survey(&self, path: &str) -> &Self {
        self.0.borrow_mut().place.get_or_insert_with(PlaceInfo::default).survey = Some(path.to_owned());
        self
    }

    /// A node of any type by name: a registered type, or `asset:<id>`.
    pub fn node(&self, ty: &str) -> NodeRef {
        let mut inner = self.0.borrow_mut();
        inner.nodes.push(NodeData {
            ty: ty.to_owned(),
            ..NodeData::default()
        });
        NodeRef {
            script: self.clone(),
            index: inner.nodes.len() - 1,
        }
    }

    /// A node that instances the library asset `id`; set its parameters with [`NodeRef::set`].
    pub fn asset_node(&self, id: &str) -> NodeRef {
        self.node(&format!("asset:{id}"))
    }

    /// The node an editor shows, if not the output.
    pub fn display(&self, node: &impl AsRef<NodeRef>) -> &Self {
        self.0.borrow_mut().display = Some(node.as_ref().index);
        self
    }

    /// Keeps a node in the graph though the output does not read it.
    pub fn keep(&self, node: &impl AsRef<NodeRef>) -> &Self {
        self.0.borrow_mut().keep.push(node.as_ref().index);
        self
    }

    /// The graph whose result is `output`: the nodes it reads, named and checked.
    /// Nodes nothing reads are left out. Names not given with `named` come from
    /// the node's type (`grid`, `grid_2`), in the order the output reaches them.
    pub fn finish(&self, output: &impl AsRef<NodeRef>) -> Result<Graph, GraphError> {
        let inner = self.0.borrow();
        let output = output.as_ref().index;
        let mut order = Vec::new();
        let mut seen = BTreeSet::new();
        fn visit(inner: &Inner, index: usize, seen: &mut BTreeSet<usize>, order: &mut Vec<usize>) {
            if !seen.insert(index) {
                return;
            }
            for (_, sources) in inner.nodes[index].inputs.values() {
                for source in sources {
                    visit(inner, *source, seen, order);
                }
            }
            order.push(index);
        }
        for root in std::iter::once(output)
            .chain(inner.display)
            .chain(inner.keep.iter().copied())
        {
            visit(&inner, root, &mut seen, &mut order);
        }
        let mut names: BTreeMap<usize, String> = BTreeMap::new();
        let mut taken = BTreeSet::new();
        for &index in &order {
            if let Some(name) = &inner.nodes[index].name {
                if !taken.insert(name.clone()) {
                    return Err(GraphError::Node {
                        node: name.clone(),
                        message: "two nodes have this name".into(),
                    });
                }
                names.insert(index, name.clone());
            }
        }
        for &index in &order {
            if names.contains_key(&index) {
                continue;
            }
            let ty = &inner.nodes[index].ty;
            let base: String = ty
                .rsplit('/')
                .next()
                .unwrap_or(ty)
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let mut name = base.clone();
            let mut n = 2;
            while !taken.insert(name.clone()) {
                name = format!("{base}_{n}");
                n += 1;
            }
            names.insert(index, name);
        }
        let mut graph = Graph::new(&names[&output]);
        graph.kind = inner.kind;
        graph.meta = inner.meta.clone();
        graph.params = inner.params.clone();
        graph.inputs = inner.inputs.clone();
        graph.place = inner.place.clone();
        graph.display = inner.display.map(|i| names[&i].clone());
        for &index in &order {
            let data = &inner.nodes[index];
            let inputs = data
                .inputs
                .iter()
                .filter(|(_, (_, sources))| !sources.is_empty())
                .map(|(input, (many, sources))| {
                    let wire = if *many {
                        Wire::Many(sources.iter().map(|s| names[s].clone()).collect())
                    } else {
                        Wire::One(names[&sources[0]].clone())
                    };
                    (input.clone(), wire)
                })
                .collect();
            graph.nodes.insert(
                names[&index].clone(),
                Node {
                    ty: data.ty.clone(),
                    inputs,
                    params: data.params.clone(),
                    note: data.note.clone(),
                    ui: data.ui,
                },
            );
        }
        graph.check()?;
        Ok(graph)
    }
}

/// Declares a typed node: a wrapper of [`NodeRef`] that adds one method per
/// parameter and input. Used by the generated `nodes.rs`.
#[macro_export]
#[doc(hidden)]
macro_rules! typed_node {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone)]
        pub struct $name(pub $crate::NodeRef);
        impl AsRef<$crate::NodeRef> for $name {
            fn as_ref(&self) -> &$crate::NodeRef {
                &self.0
            }
        }
        impl From<$name> for $crate::NodeRef {
            fn from(node: $name) -> Self {
                node.0
            }
        }
        impl $name {
            /// Names the node. Unnamed nodes are named after their type.
            pub fn named(self, name: &str) -> Self {
                Self(self.0.named(name))
            }
            /// A note for people reading the graph.
            pub fn note(self, text: &str) -> Self {
                Self(self.0.note(text))
            }
            /// Sets a parameter by name, unchecked.
            pub fn set(self, name: &str, value: impl Into<$crate::Arg>) -> Self {
                Self(self.0.set(name, value))
            }
        }
    };
}
