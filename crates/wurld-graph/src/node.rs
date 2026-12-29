//! Node types: their schema, their cook function, and the registry.

use crate::param::{ParamDef, Params};
use crate::value::{FromValue, Value, ValueType};
use serde::Serialize;
use std::any::Any;
use std::collections::BTreeMap;
use std::sync::Arc;
use wurld_core::hash::mix64;
use wurld_core::{Geometry, Mat4, Vec3, names};

/// Any error. Write `Err("message".into())`, or use `?` on other errors.
pub type CookError = Box<dyn std::error::Error + Send + Sync>;
pub type CookResult = Result<Value, CookError>;

/// State a feedback node hands to its next frame, besides its value.
pub(crate) type State = Arc<dyn Any + Send + Sync>;

/// The variables of each iteration of a stamped input: see [`NodeDef::stamped`].
pub type Stamps = Vec<Vec<(String, f64)>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    Required,
    Optional,
    /// Any number of wires, in order.
    Multi,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InputDef {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: ValueType,
    pub kind: InputKind,
}

type CookFn = Arc<dyn Fn(&mut Cook) -> CookResult + Send + Sync>;
type StampFn = fn(&Params) -> Result<Stamps, String>;
/// The data files a node reads, given its resolved parameters.
type DataFilesFn = fn(&Params) -> Vec<String>;

/// A node type: schema and cook function in one place.
///
/// ```
/// use wurld_graph::{NodeDef, ParamDef, ValueType};
/// use wurld_core::Geometry;
///
/// let def = NodeDef::new("point", "source", "A single point.")
///     .output(ValueType::Geometry)
///     .param(ParamDef::vec3("position", [0.0; 3]).doc("Where the point is, in metres."))
///     .cook(|c| Ok(Geometry::from_points(vec![c.vec3("position")]).into()));
/// assert_eq!(def.name, "point");
/// ```
#[derive(Clone, Serialize)]
pub struct NodeDef {
    /// The type name used in graph files, in `snake_case`.
    pub name: String,
    /// The module it belongs to, such as `source` or `scatter`.
    pub category: String,
    pub doc: String,
    /// Bump when the node's results change, so cached results are not reused.
    pub version: u32,
    pub inputs: Vec<InputDef>,
    pub output: ValueType,
    pub params: Vec<ParamDef>,
    /// The result depends on the frame even when no parameter does.
    pub time_dependent: bool,
    /// The node reads its own result of the previous frame: a simulation.
    pub feedback: bool,
    #[serde(skip)]
    pub(crate) stamps: Option<StampFn>,
    #[serde(skip)]
    pub(crate) data_files: Option<DataFilesFn>,
    #[serde(skip)]
    pub(crate) cook: CookFn,
}

impl std::fmt::Debug for NodeDef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NodeDef({})", self.name)
    }
}

impl NodeDef {
    pub fn new(name: &str, category: &str, doc: &str) -> Self {
        Self {
            name: name.to_owned(),
            category: category.to_owned(),
            doc: doc.to_owned(),
            version: 1,
            inputs: Vec::new(),
            output: ValueType::Geometry,
            params: Vec::new(),
            time_dependent: false,
            feedback: false,
            stamps: None,
            data_files: None,
            cook: Arc::new(|c| Err(format!("the node type `{}` has no cook function", c.def.name).into())),
        }
    }

    pub fn version(mut self, version: u32) -> Self {
        self.version = version;
        self
    }

    fn with_input(mut self, name: &str, ty: ValueType, kind: InputKind) -> Self {
        self.inputs.push(InputDef {
            name: name.to_owned(),
            ty,
            kind,
        });
        self
    }

    /// An input that must be wired.
    pub fn input(self, name: &str, ty: ValueType) -> Self {
        self.with_input(name, ty, InputKind::Required)
    }

    pub fn optional_input(self, name: &str, ty: ValueType) -> Self {
        self.with_input(name, ty, InputKind::Optional)
    }

    /// An input that takes any number of wires.
    pub fn multi_input(self, name: &str, ty: ValueType) -> Self {
        self.with_input(name, ty, InputKind::Multi)
    }

    /// The output type. The default is geometry.
    pub fn output(mut self, ty: ValueType) -> Self {
        self.output = ty;
        self
    }

    pub fn param(mut self, param: ParamDef) -> Self {
        self.params.push(param);
        self
    }

    /// Marks the result as depending on the frame even when no parameter does.
    pub fn time_dependent(mut self) -> Self {
        self.time_dependent = true;
        self
    }

    /// Declares the data files the node reads with [`Cook::data`], as library
    /// paths worked out from its resolved parameters. Their contents become
    /// part of the node's hash, so a changed file is a changed result: the
    /// node recooks, and caches keyed on the scene (film takes, thumbnails)
    /// notice. Without this a node's hash covers only the path.
    pub fn reads_data(mut self, files: fn(&Params) -> Vec<String>) -> Self {
        self.data_files = Some(files);
        self
    }

    /// Makes this a simulation: each frame cooks from the node's own result
    /// one frame earlier, back to the frame in its `start_frame` parameter
    /// (0 if it has none). Read the earlier frame with [`Cook::previous`] and
    /// [`Cook::state`]; both are empty on the first frame.
    pub fn feedback(mut self) -> Self {
        self.feedback = true;
        self.time_dependent = true;
        self
    }

    /// Makes the first input a loop body. It is cooked once per entry of
    /// `stamps(params)`, each time with those variables set (read upstream as
    /// `$NAME`), and the node receives every result through [`Cook::all`].
    pub fn stamped(mut self, stamps: fn(&Params) -> Result<Stamps, String>) -> Self {
        self.stamps = Some(stamps);
        self
    }

    pub fn cook(mut self, cook: impl Fn(&mut Cook) -> CookResult + Send + Sync + 'static) -> Self {
        self.cook = Arc::new(cook);
        self
    }
}

/// What a cook function sees: its parameters and inputs, already resolved.
pub struct Cook<'a> {
    pub(crate) def: &'a NodeDef,
    pub(crate) params: &'a Params,
    /// The values of each input, in schema order.
    pub(crate) inputs: Vec<Vec<Value>>,
    pub(crate) frame: f64,
    pub(crate) fps: f64,
    pub(crate) seed: u32,
    pub(crate) previous: Option<(&'a Value, Option<&'a State>)>,
    pub(crate) next_state: Option<State>,
    pub(crate) resolver: &'a dyn crate::AssetResolver,
}

impl<'a> Cook<'a> {
    /// All resolved parameters.
    pub fn params(&self) -> &'a Params {
        self.params
    }

    /// A float, int or bool parameter as `f32`. The parameter getters panic
    /// if the schema declares no such parameter of that type.
    pub fn f32(&self, name: &str) -> f32 {
        self.params.f64(name) as f32
    }

    pub fn f64(&self, name: &str) -> f64 {
        self.params.f64(name)
    }

    pub fn i32(&self, name: &str) -> i32 {
        self.params.f64(name) as i32
    }

    /// An int parameter as a count; negative values give 0.
    pub fn usize(&self, name: &str) -> usize {
        self.params.f64(name).max(0.0) as usize
    }

    pub fn bool(&self, name: &str) -> bool {
        self.params.f64(name) != 0.0
    }

    pub fn vec3(&self, name: &str) -> Vec3 {
        self.params.vec3(name)
    }

    /// A string or enum parameter.
    pub fn str(&self, name: &str) -> &'a str {
        self.params.str(name)
    }

    /// A code parameter, ready to run.
    pub fn program(&self, name: &str) -> &'a crate::Program {
        self.params.program(name)
    }

    /// A random seed from an int parameter and the world seed (`$SEED`).
    pub fn seed(&self, name: &str) -> u32 {
        mix64(((self.seed as u64) << 32) | self.params.f64(name) as i64 as u32 as u64) as u32
    }

    /// The frame being cooked. Reading it requires [`NodeDef::time_dependent`],
    /// or the node would be cached across frames.
    pub fn frame(&self) -> f64 {
        debug_assert!(
            self.def.time_dependent,
            "`{}` reads the frame but is not time_dependent",
            self.def.name
        );
        self.frame
    }

    /// Seconds: `frame / fps`.
    pub fn time(&self) -> f64 {
        self.frame() / self.fps
    }

    pub fn fps(&self) -> f64 {
        self.fps
    }

    /// The bytes of a data file of the library, such as a survey. `path` is
    /// relative to the library folder: `places/teven/survey/geo.bin`. It is
    /// read through the evaluator's [`crate::AssetResolver`], so the same node
    /// works natively (files) and in wasm (bytes the host put in memory).
    pub fn data(&self, path: &str) -> Result<Arc<[u8]>, CookError> {
        Ok(self.resolver.data(path)?)
    }

    fn port(&self, name: &str) -> &[Value] {
        match self.def.inputs.iter().position(|i| i.name == name) {
            Some(i) => &self.inputs[i],
            None => panic!("the node type `{}` declares no input `{name}`", self.def.name),
        }
    }

    fn convert<T: FromValue>(&self, name: &str, value: &Value) -> Result<T, CookError> {
        T::from_value(value).ok_or_else(|| format!("input `{name}` is {:?}, expected {:?}", value.ty(), T::TYPE).into())
    }

    /// The value of a required input, as `T`.
    pub fn get<T: FromValue>(&self, name: &str) -> Result<T, CookError> {
        self.opt(name)?
            .ok_or_else(|| format!("input `{name}` is not connected").into())
    }

    /// The value of an optional input, or `None` if it is not wired.
    pub fn opt<T: FromValue>(&self, name: &str) -> Result<Option<T>, CookError> {
        self.port(name).first().map(|v| self.convert(name, v)).transpose()
    }

    /// Every value of a multi or stamped input, in order.
    pub fn all<T: FromValue>(&self, name: &str) -> Result<Vec<T>, CookError> {
        self.port(name).iter().map(|v| self.convert(name, v)).collect()
    }

    pub fn geometry(&self, name: &str) -> Result<Arc<Geometry>, CookError> {
        self.get(name)
    }

    /// The untyped value of an input, for nodes that accept any type.
    pub fn value(&self, name: &str) -> Option<&Value> {
        self.port(name).first()
    }

    /// A feedback node's own value one frame earlier; `None` on the first frame.
    pub fn previous<T: FromValue>(&self) -> Option<T> {
        self.previous.and_then(|(value, _)| T::from_value(value))
    }

    /// The state a feedback node stored one frame earlier with [`Cook::set_state`].
    pub fn state<S: Any + Send + Sync>(&self) -> Option<&'a S> {
        self.previous.and_then(|(_, state)| state?.downcast_ref())
    }

    /// Stores state for the next frame of a feedback node: whatever the
    /// simulation needs beyond its visible value, such as a velocity grid.
    pub fn set_state<S: Any + Send + Sync>(&mut self, state: S) {
        self.next_state = Some(Arc::new(state));
    }
}

/// The node types a graph may use, by name.
#[derive(Clone, Debug)]
pub struct Registry {
    defs: BTreeMap<String, Arc<NodeDef>>,
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl Registry {
    /// A registry with the built-in nodes: `null`, `input` and `foreach`.
    pub fn new() -> Self {
        let mut registry = Self { defs: BTreeMap::new() };
        builtins(&mut registry);
        registry
    }

    /// Adds a node type. Panics if the name is taken: two nodes of one name
    /// is a bug to fix at startup, not an error to handle.
    pub fn add(&mut self, def: NodeDef) -> &mut Self {
        assert!(
            !def.name.contains([':', '/', ' ']),
            "`{}` is not a valid node type name",
            def.name
        );
        let name = def.name.clone();
        assert!(
            self.defs.insert(name.clone(), Arc::new(def)).is_none(),
            "the node type `{name}` is registered twice"
        );
        self
    }

    pub fn get(&self, name: &str) -> Option<&Arc<NodeDef>> {
        self.defs.get(name)
    }

    /// Every node type, sorted by name.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<NodeDef>> {
        self.defs.values()
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }

    /// The schema of every node type as JSON, for editors and `wurld nodes --json`.
    pub fn catalog_json(&self) -> String {
        let defs: Vec<&NodeDef> = self.iter().map(|d| &**d).collect();
        serde_json::to_string_pretty(&defs).expect("node schemas always serialise")
    }
}

fn builtins(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "null",
            "util",
            "Passes its input through. Use it to name a point in the graph.",
        )
        .input("in", ValueType::Any)
        .output(ValueType::Any)
        .cook(|c| {
            c.value("in")
                .cloned()
                .ok_or_else(|| "input `in` is not connected".into())
        }),
    );
    registry.add(
        NodeDef::new(
            "input",
            "util",
            "Inside an asset, the value wired to the asset's input `name`. Falls back to `default`, so the asset also cooks on its own.",
        )
        .optional_input("default", ValueType::Any)
        .output(ValueType::Any)
        .param(ParamDef::string("name", "in").doc("Which input of the asset to read.")),
        // Resolved by the evaluator: it never cooks.
    );
    registry.add(
        NodeDef::new(
            "foreach",
            "util",
            "Cooks `body` `count` times with $ITER set to 0, 1, 2… and $NITER to the count, so anything upstream can vary per copy.",
        )
        .input("body", ValueType::Geometry)
        .param(ParamDef::int("count", 1).range(1.0, 64.0).doc("Number of iterations."))
        .param(ParamDef::choice("mode", &["merge", "pack"]).doc(
            "`merge` joins the results into one geometry. `pack` keeps each as a packed instance with a `variant` attribute, ready for copy_to_points.",
        ))
        .stamped(|params| {
            let count = params.f64("count");
            if !(0.0..=100_000.0).contains(&count) {
                return Err(format!("count is {count}; it must be between 0 and 100000"));
            }
            Ok((0..count as u32).map(|i| vec![("ITER".to_owned(), i as f64), ("NITER".to_owned(), count)]).collect())
        })
        .cook(|c| {
            let bodies = c.all::<Arc<Geometry>>("body")?;
            let mut out = Geometry::new();
            if c.str("mode") == "merge" {
                for body in &bodies {
                    out.merge(body)?;
                }
            } else {
                // One instance per iteration, so the variant is the iteration
                // number even when two iterations share a geometry.
                for body in bodies.iter() {
                    let id = out.instances.add_prototype(body.clone());
                    out.instances.push(id, Mat4::IDENTITY);
                }
                let variants = (0..bodies.len() as i32).collect();
                out.instances.attribs.set(names::VARIANT, variants)?;
            }
            Ok(out.into())
        }),
    );
}
