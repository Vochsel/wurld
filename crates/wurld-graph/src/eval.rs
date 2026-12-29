//! Cooking a graph: plan, then execute.
//!
//! Planning walks the graph from the output, resolves every parameter and
//! gives each node a content hash of its type, version, resolved parameters
//! and input hashes. Nothing is cooked while planning. Executing then cooks
//! only the nodes whose hash is not in the cache, level by level, so nodes of
//! a level can run in parallel. Time, loop variables and asset parameters need
//! no special cases: they reach a node through its resolved parameters, so a
//! node that does not depend on them keeps its hash and its cached result.

use crate::asset::AssetResolver;
use crate::error::GraphError;
use crate::expr::{Expr, ExprValue, Program, Reference};
use crate::graph::Graph;
use crate::node::{Cook, NodeDef, Registry, State};
use crate::param::{PValue, ParamDef, ParamSpec, ParamType, Params};
use crate::value::{Value, ValueType};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;
use wurld_core::StableHasher;

/// The settings of one cook.
#[derive(Clone, Debug, PartialEq)]
pub struct CookContext {
    /// `$F`. Frames count from 0 and may be fractional.
    pub frame: f64,
    /// `$FPS`. `$T` is `$F / $FPS`.
    pub fps: f64,
    /// `$SEED`: the world seed, mixed into every node's randomness.
    pub seed: u32,
    /// Values for the graph's own parameters, replacing their defaults.
    pub overrides: BTreeMap<String, ParamSpec>,
}

impl Default for CookContext {
    fn default() -> Self {
        Self {
            frame: 0.0,
            fps: 24.0,
            seed: 0,
            overrides: BTreeMap::new(),
        }
    }
}

impl CookContext {
    pub fn at_frame(frame: f64) -> Self {
        Self {
            frame,
            ..Default::default()
        }
    }
}

/// How one node cooked.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NodeStat {
    /// The node's path, such as `forest/trunk`.
    pub path: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub hash: u64,
    pub seconds: f64,
    /// What it produced, such as `geometry: 8 points, 6 prims`.
    pub summary: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CookStats {
    /// The nodes that cooked, in the order they ran.
    pub nodes: Vec<NodeStat>,
    /// Distinct node results the output depends on.
    pub planned: usize,
    /// Results taken from the cache instead of cooking.
    pub cached: usize,
    pub plan_seconds: f64,
    pub cook_seconds: f64,
}

/// The result of a cook.
#[derive(Clone, Debug)]
pub struct Cooked {
    pub value: Value,
    pub stats: CookStats,
}

#[derive(Clone)]
struct Entry {
    value: Value,
    state: Option<State>,
    /// Inherited results in a fork remain available until the fork is dropped.
    last_used: Option<u64>,
}

/// Cooks graphs and remembers results between cooks.
pub struct Evaluator {
    registry: Arc<Registry>,
    resolver: Arc<dyn AssetResolver>,
    cache: HashMap<u64, Entry>,
    generation: u64,
    /// Results unused for this many cooks are dropped. The default is 4.
    pub keep_generations: u64,
    /// Check every geometry a node produces. On by default in debug builds.
    pub validate: bool,
}

impl Evaluator {
    pub fn new(registry: Arc<Registry>, resolver: Arc<dyn AssetResolver>) -> Self {
        Self {
            registry,
            resolver,
            cache: HashMap::new(),
            generation: 0,
            keep_generations: 4,
            validate: cfg!(debug_assertions),
        }
    }

    pub fn registry(&self) -> &Arc<Registry> {
        &self.registry
    }

    pub fn resolver(&self) -> &Arc<dyn AssetResolver> {
        &self.resolver
    }

    /// Starts an independent run with the current results pinned. Values and
    /// feedback states are shared by reference. A short-lived animation can
    /// then use the same terrain even if it first needs it on a later frame.
    pub fn fork(&self) -> Self {
        let mut fork = Self::new(self.registry.clone(), self.resolver.clone());
        fork.validate = self.validate;
        fork.keep_generations = self.keep_generations;
        fork.cache = self.cache.clone();
        for entry in fork.cache.values_mut() {
            entry.last_used = None;
        }
        fork
    }

    /// Forgets every cached result.
    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }

    /// Checks everything that can be checked without cooking: node types,
    /// wires, value types, parameters, expressions, assets and cycles.
    /// Returns the number of distinct node results the output depends on.
    pub fn check(&self, graph: &Arc<Graph>, context: &CookContext) -> Result<usize, GraphError> {
        Ok(self.plan(graph, &graph.output, context)?.0.len())
    }

    /// Cooks the graph's output node.
    pub fn cook(&mut self, graph: &Arc<Graph>, context: &CookContext) -> Result<Cooked, GraphError> {
        self.cook_node(graph, &graph.output, context)
    }

    /// Cooks any node of the graph, for example the one an editor displays.
    pub fn cook_node(&mut self, graph: &Arc<Graph>, node: &str, context: &CookContext) -> Result<Cooked, GraphError> {
        let plan_start = now();
        let (jobs, target) = self.plan(graph, node, context)?;
        let mut stats = CookStats {
            planned: jobs.len(),
            plan_seconds: seconds_since(plan_start),
            ..Default::default()
        };
        self.generation += 1;

        // Collect the jobs to run: those reachable from the target without
        // passing through a cached result.
        let index: HashMap<u64, usize> = jobs.iter().enumerate().map(|(i, job)| (job.hash, i)).collect();
        let mut needed = Vec::new();
        let mut visited = vec![false; jobs.len()];
        let mut stack = vec![index[&target]];
        while let Some(i) = stack.pop() {
            if std::mem::replace(&mut visited[i], true) {
                continue;
            }
            if let Some(entry) = self.cache.get_mut(&jobs[i].hash) {
                if let Some(last_used) = &mut entry.last_used {
                    *last_used = self.generation;
                }
                stats.cached += 1;
            } else {
                needed.push(i);
                stack.extend(jobs[i].dependencies().map(|hash| index[&hash]));
            }
        }
        needed.sort_by_key(|&i| (jobs[i].level, i));

        let cook_start = now();
        for level in needed.chunk_by(|&a, &b| jobs[a].level == jobs[b].level) {
            let resolver = &*self.resolver;
            let run = |&i: &usize| run_job(&jobs[i], &self.cache, context, self.validate, resolver);
            #[cfg(feature = "parallel")]
            let results: Vec<_> = {
                use rayon::prelude::*;
                level.par_iter().map(run).collect()
            };
            #[cfg(not(feature = "parallel"))]
            let results: Vec<_> = level.iter().map(run).collect();
            for (&i, result) in level.iter().zip(results) {
                let (value, state, seconds) = result?;
                let job = &jobs[i];
                stats.nodes.push(NodeStat {
                    path: job.path.clone(),
                    ty: job.def.name.clone(),
                    hash: job.hash,
                    seconds,
                    summary: value.summary(),
                });
                self.cache.insert(
                    job.hash,
                    Entry {
                        value,
                        state,
                        last_used: Some(self.generation),
                    },
                );
            }
        }
        stats.cook_seconds = seconds_since(cook_start);

        let value = self.cache[&target].value.clone();
        let oldest = self.generation.saturating_sub(self.keep_generations);
        self.cache
            .retain(|_, entry| entry.last_used.is_none_or(|generation| generation > oldest));
        Ok(Cooked { value, stats })
    }

    fn plan(&self, graph: &Arc<Graph>, node: &str, context: &CookContext) -> Result<(Vec<Job>, u64), GraphError> {
        graph.check()?;
        if let Some(unknown) = context
            .overrides
            .keys()
            .find(|name| !graph.params.iter().any(|p| p.name == **name))
        {
            let known: Vec<&str> = graph.params.iter().map(|p| p.name.as_str()).collect();
            return Err(GraphError::File(format!(
                "the graph has no parameter `{unknown}` to override; it has: {}",
                known.join(", ")
            )));
        }
        if !graph.nodes.contains_key(node) {
            return Err(GraphError::Node {
                node: node.to_owned(),
                message: "there is no such node".into(),
            });
        }
        let vars = BTreeMap::from([
            ("F".to_owned(), context.frame),
            ("T".to_owned(), context.frame / context.fps),
            ("FPS".to_owned(), context.fps),
            ("SEED".to_owned(), context.seed as f64),
        ]);
        let mut planner = Planner {
            registry: &self.registry,
            resolver: &*self.resolver,
            context,
            jobs: Vec::new(),
            index: HashMap::new(),
            nodes: HashMap::new(),
            params: HashMap::new(),
            children: HashMap::new(),
            shifted: HashMap::new(),
            node_stack: Vec::new(),
            param_stack: Vec::new(),
            next_uid: 1,
        };
        let root = Rc::new(Scope {
            uid: 0,
            graph: graph.clone(),
            prefix: String::new(),
            parent: None,
            asset: None,
            vars,
            stamp: String::new(),
            unshifted: None,
        });
        let target = planner.plan_node(&root, node)?;
        Ok((planner.jobs, target))
    }
}

static CLOCK: std::sync::OnceLock<fn() -> f64> = std::sync::OnceLock::new();

/// Gives the evaluator a clock for cook times: a function that returns
/// seconds from any fixed start. The standard library has no clock on
/// wasm32-unknown-unknown, where times read as zero until a host sets one
/// (the browser build passes `performance.now`). The first call wins.
pub fn set_clock(clock: fn() -> f64) {
    let _ = CLOCK.set(clock);
}

/// Seconds from a fixed start.
fn now() -> f64 {
    if let Some(clock) = CLOCK.get() {
        return clock();
    }
    #[cfg(target_arch = "wasm32")]
    return 0.0;
    #[cfg(not(target_arch = "wasm32"))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
    }
}

fn seconds_since(start: f64) -> f64 {
    (now() - start).max(0.0)
}

type JobResult = Result<(Value, Option<State>, f64), GraphError>;

fn run_job(
    job: &Job,
    cache: &HashMap<u64, Entry>,
    context: &CookContext,
    validate: bool,
    resolver: &dyn AssetResolver,
) -> JobResult {
    let start = now();
    let fetch = |hash: &u64| cache[hash].value.clone();
    let mut cook = Cook {
        def: &job.def,
        params: &job.params,
        inputs: job.inputs.iter().map(|port| port.iter().map(fetch).collect()).collect(),
        frame: job.frame,
        fps: context.fps,
        seed: context.seed,
        previous: job
            .previous
            .map(|hash| (&cache[&hash].value, cache[&hash].state.as_ref())),
        next_state: None,
        resolver,
    };
    let fail = |message: String| GraphError::Cook {
        node: job.path.clone(),
        message,
    };
    let value = (job.def.cook)(&mut cook).map_err(|e| fail(e.to_string()))?;
    if job.def.output != ValueType::Any && value.ty() != job.def.output {
        return Err(fail(format!(
            "it returned {:?}, but its type declares {:?}",
            value.ty(),
            job.def.output
        )));
    }
    if validate && let Value::Geometry(geometry) = &value {
        geometry
            .validate()
            .map_err(|e| fail(format!("it produced invalid geometry: {e}")))?;
    }
    Ok((value, cook.next_state, seconds_since(start)))
}

/// One node result to compute: a node in a particular scope, at a frame.
struct Job {
    hash: u64,
    path: String,
    def: Arc<NodeDef>,
    params: Params,
    /// The hashes feeding each input, in schema order.
    inputs: Vec<Vec<u64>>,
    /// The same node one frame earlier, for feedback nodes.
    previous: Option<u64>,
    frame: f64,
    /// One more than the deepest dependency: jobs of a level are independent.
    level: u32,
}

impl Job {
    fn dependencies(&self) -> impl Iterator<Item = u64> + '_ {
        self.inputs.iter().flatten().copied().chain(self.previous)
    }
}

/// A graph being planned with a set of variables. Instancing an asset,
/// stamping a loop iteration and stepping back a frame each make a new scope.
struct Scope {
    uid: usize,
    graph: Arc<Graph>,
    /// Path of the asset node this graph is instanced by, with a trailing `/`.
    prefix: String,
    /// The scope and node that instance this graph as an asset.
    parent: Option<(Rc<Scope>, String)>,
    asset: Option<String>,
    vars: BTreeMap<String, f64>,
    /// The loop variables in force, such as ` [ITER=2]`, for paths in errors and statistics.
    stamp: String,
    /// For a scope moved to another frame, the scope it was moved from.
    unshifted: Option<Rc<Scope>>,
}

impl Scope {
    fn frame(&self) -> f64 {
        self.vars["F"]
    }

    fn path(&self, node: &str) -> String {
        format!("{}{node}{}", self.prefix, self.stamp)
    }

    /// The path of a node without the loop variables, to build paths below it.
    fn plain_path(&self, node: &str) -> String {
        format!("{}{node}", self.prefix)
    }
}

type NodeKey = (usize, String);
type ParamKey = (usize, String, String);

struct Planner<'a> {
    registry: &'a Registry,
    resolver: &'a dyn AssetResolver,
    context: &'a CookContext,
    jobs: Vec<Job>,
    index: HashMap<u64, usize>,
    nodes: HashMap<NodeKey, u64>,
    params: HashMap<ParamKey, PValue>,
    children: HashMap<NodeKey, Rc<Scope>>,
    shifted: HashMap<(usize, u64), Rc<Scope>>,
    node_stack: Vec<(NodeKey, String)>,
    param_stack: Vec<(ParamKey, String)>,
    next_uid: usize,
}

impl Planner<'_> {
    fn uid(&mut self) -> usize {
        self.next_uid += 1;
        self.next_uid
    }

    /// Plans a node and everything upstream. Returns the hash of its result.
    fn plan_node(&mut self, scope: &Rc<Scope>, id: &str) -> Result<u64, GraphError> {
        let key = (scope.uid, id.to_owned());
        if let Some(&hash) = self.nodes.get(&key) {
            return Ok(hash);
        }
        if let Some(start) = self.node_stack.iter().position(|(k, _)| *k == key) {
            let mut cycle: Vec<&str> = self.node_stack[start..].iter().map(|(_, path)| path.as_str()).collect();
            cycle.push(cycle[0]);
            return Err(GraphError::Cycle(cycle.join(" -> ")));
        }
        self.node_stack.push((key.clone(), scope.path(id)));
        let result = self.plan_unvisited(scope, id);
        self.node_stack.pop();
        let hash = result?;
        self.nodes.insert(key, hash);
        Ok(hash)
    }

    fn plan_unvisited(&mut self, scope: &Rc<Scope>, id: &str) -> Result<u64, GraphError> {
        let node = &scope.graph.nodes[id];
        let node_error = |message: String| GraphError::Node {
            node: scope.path(id),
            message,
        };
        if let Some(asset) = node.ty.strip_prefix("asset:") {
            let child = self.child_scope(scope, id, asset)?;
            if let Some(unknown) = node
                .inputs
                .keys()
                .find(|name| !child.graph.inputs.iter().any(|i| i.name == **name))
            {
                let known: Vec<&str> = child.graph.inputs.iter().map(|i| i.name.as_str()).collect();
                return Err(self.input_error(
                    scope,
                    id,
                    unknown,
                    format!("the asset has no such input; it has: {}", known.join(", ")),
                ));
            }
            self.check_param_names(scope, id, &child.graph.params)?;
            return self.plan_node(&child, &child.graph.output);
        }
        let Some(def) = self.registry.get(&node.ty).cloned() else {
            return Err(node_error(format!("unknown node type `{}`", node.ty)));
        };
        self.check_param_names(scope, id, &def.params)?;
        if def.name == "input" {
            return self.plan_asset_input(scope, id);
        }
        if !def.feedback {
            return self.plan_job(scope, id, &def, None);
        }
        // A simulation: plan each earlier frame back to the start, oldest first.
        let start = match def.params.iter().any(|p| p.name == "start_frame") {
            true => self.resolve_number(scope, id, "start_frame")?,
            false => 0.0,
        };
        let steps = (scope.frame() - start).ceil().max(0.0);
        if steps > 1e6 {
            return Err(node_error(format!(
                "frame {} is {steps} steps after start_frame {start}",
                scope.frame()
            )));
        }
        let mut previous = None;
        for back in (1..=steps as u64).rev() {
            let earlier = self.shifted_scope(scope, scope.frame() - back as f64);
            let key = (earlier.uid, id.to_owned());
            let hash = match self.nodes.get(&key) {
                Some(&hash) => hash,
                None => {
                    let hash = self.plan_job(&earlier, id, &def, previous)?;
                    self.nodes.insert(key, hash);
                    hash
                }
            };
            previous = Some(hash);
        }
        self.plan_job(scope, id, &def, previous)
    }

    /// Plans a node of a registered type: resolves its parameters, plans its
    /// inputs and records the job.
    fn plan_job(
        &mut self,
        scope: &Rc<Scope>,
        id: &str,
        def: &Arc<NodeDef>,
        previous: Option<u64>,
    ) -> Result<u64, GraphError> {
        let node = &scope.graph.nodes[id];
        let mut params = Params::default();
        for param in &def.params {
            params
                .0
                .insert(param.name.clone(), self.resolve_param(scope, id, &param.name)?);
        }
        if let Some(unknown) = node
            .inputs
            .keys()
            .find(|name| !def.inputs.iter().any(|i| i.name == **name))
        {
            let known: Vec<&str> = def.inputs.iter().map(|i| i.name.as_str()).collect();
            return Err(self.input_error(
                scope,
                id,
                unknown,
                format!("`{}` has no such input; it has: {}", def.name, known.join(", ")),
            ));
        }
        let mut inputs = Vec::new();
        for (i, input) in def.inputs.iter().enumerate() {
            let sources = node.inputs.get(&input.name).map_or(&[][..], |wire| wire.sources());
            match (input.kind, sources.len()) {
                (crate::InputKind::Required, 0) => {
                    return Err(self.input_error(scope, id, &input.name, "this input must be connected".into()));
                }
                (crate::InputKind::Required | crate::InputKind::Optional, 2..) => {
                    return Err(self.input_error(scope, id, &input.name, "this input takes a single wire".into()));
                }
                _ => {}
            }
            // The first input of a stamped node is planned once per iteration.
            let scopes = match def.stamps.filter(|_| i == 0) {
                Some(stamps) => stamps(&params)
                    .map_err(|message| GraphError::Node {
                        node: scope.path(id),
                        message,
                    })?
                    .into_iter()
                    .map(|stamp| self.stamped_scope(scope, stamp))
                    .collect(),
                None => vec![scope.clone()],
            };
            let mut hashes = Vec::new();
            for scope in &scopes {
                for source in sources {
                    let hash = self.plan_node(scope, source)?;
                    let found = self.jobs[self.index[&hash]].def.output;
                    if found != input.ty && found != ValueType::Any && input.ty != ValueType::Any {
                        let message = format!("`{source}` produces {found:?}, but this input takes {:?}", input.ty);
                        return Err(self.input_error(scope, id, &input.name, message));
                    }
                    hashes.push(hash);
                }
            }
            inputs.push(hashes);
        }

        let mut hasher = StableHasher::new();
        hasher
            .str(&def.name)
            .u64(def.version as u64)
            .u64(self.context.seed as u64);
        params.hash(&mut hasher);
        if let Some(files) = def.data_files {
            for path in files(&params) {
                hasher.str(&path).u64(self.resolver.data_stamp(&path));
            }
        }
        for port in &inputs {
            hasher.u64(port.len() as u64);
            for hash in port {
                hasher.u64(*hash);
            }
        }
        hasher.u64(previous.is_some() as u64).u64(previous.unwrap_or(0));
        if def.time_dependent {
            hasher.f64(scope.frame()).f64(self.context.fps);
        }
        let hash = hasher.finish();
        if !self.index.contains_key(&hash) {
            let dependencies = inputs.iter().flatten().chain(&previous);
            let level = dependencies
                .map(|h| self.jobs[self.index[h]].level + 1)
                .max()
                .unwrap_or(0);
            self.index.insert(hash, self.jobs.len());
            self.jobs.push(Job {
                hash,
                path: scope.path(id),
                def: def.clone(),
                params,
                inputs,
                previous,
                frame: scope.frame(),
                level,
            });
        }
        Ok(hash)
    }

    /// An `input` node: the wire into the enclosing asset node, or its own default.
    fn plan_asset_input(&mut self, scope: &Rc<Scope>, id: &str) -> Result<u64, GraphError> {
        let name = match self.resolve_param(scope, id, "name")? {
            PValue::Str(name) => name,
            _ => unreachable!("the schema of `input` makes `name` a string"),
        };
        if !scope.graph.inputs.iter().any(|i| *i.name == *name) {
            let known: Vec<&str> = scope.graph.inputs.iter().map(|i| i.name.as_str()).collect();
            let message = format!(
                "the graph declares no input `{name}`; its `inputs` are: {}",
                known.join(", ")
            );
            return Err(GraphError::Node {
                node: scope.path(id),
                message,
            });
        }
        if let Some((parent, asset_node)) = &scope.parent
            && let Some(wire) = parent.graph.nodes[asset_node].inputs.get(&*name)
        {
            return match wire.sources() {
                [source] => self.plan_node(parent, source),
                _ => Err(self.input_error(parent, asset_node, &name, "an asset input takes a single wire".into())),
            };
        }
        match scope.graph.nodes[id].inputs.get("default").map(|wire| wire.sources()) {
            Some([source]) => self.plan_node(scope, source),
            _ => Err(self.input_error(
                scope,
                id,
                &name,
                "the asset input is not connected and has no default".into(),
            )),
        }
    }

    fn input_error(&self, scope: &Scope, id: &str, input: &str, message: String) -> GraphError {
        GraphError::Input {
            node: scope.path(id),
            input: input.to_owned(),
            message,
        }
    }

    fn check_param_names(&self, scope: &Scope, id: &str, defs: &[ParamDef]) -> Result<(), GraphError> {
        match scope.graph.nodes[id]
            .params
            .keys()
            .find(|name| !defs.iter().any(|d| d.name == **name))
        {
            None => Ok(()),
            Some(unknown) => {
                let known: Vec<&str> = defs.iter().map(|d| d.name.as_str()).collect();
                let message = format!("there is no such parameter; this node has: {}", known.join(", "));
                Err(GraphError::Param {
                    node: scope.path(id),
                    param: unknown.clone(),
                    message,
                })
            }
        }
    }

    /// The scope inside an asset node.
    fn child_scope(&mut self, scope: &Rc<Scope>, id: &str, asset: &str) -> Result<Rc<Scope>, GraphError> {
        let key = (scope.uid, id.to_owned());
        if let Some(child) = self.children.get(&key) {
            return Ok(child.clone());
        }
        let mut ancestor = Some(scope);
        while let Some(s) = ancestor {
            if s.asset.as_deref() == Some(asset) {
                return Err(GraphError::Cycle(format!(
                    "the asset `{asset}` contains itself, at node `{}`",
                    scope.path(id)
                )));
            }
            ancestor = s.parent.as_ref().map(|(parent, _)| parent);
        }
        let graph = self.resolver.resolve(asset).map_err(|e| GraphError::Node {
            node: scope.path(id),
            message: e.to_string(),
        })?;
        graph.check().map_err(|e| GraphError::Asset {
            id: asset.to_owned(),
            message: e.to_string(),
        })?;
        let child = Rc::new(Scope {
            uid: self.uid(),
            graph,
            prefix: format!("{}/", scope.plain_path(id)),
            parent: Some((scope.clone(), id.to_owned())),
            asset: Some(asset.to_owned()),
            vars: scope.vars.clone(),
            stamp: scope.stamp.clone(),
            unshifted: None,
        });
        self.children.insert(key, child.clone());
        Ok(child)
    }

    /// The same scope with loop variables added.
    fn stamped_scope(&mut self, scope: &Rc<Scope>, stamp: Vec<(String, f64)>) -> Rc<Scope> {
        let label: Vec<String> = stamp.iter().map(|(name, value)| format!("{name}={value}")).collect();
        let mut vars = scope.vars.clone();
        vars.extend(stamp);
        Rc::new(Scope {
            uid: self.uid(),
            graph: scope.graph.clone(),
            prefix: scope.prefix.clone(),
            parent: scope.parent.clone(),
            asset: scope.asset.clone(),
            vars,
            stamp: format!(" [{}]", label.join(", ")),
            unshifted: None,
        })
    }

    /// The same scope, and its enclosing scopes, at another frame.
    fn shifted_scope(&mut self, scope: &Rc<Scope>, frame: f64) -> Rc<Scope> {
        let origin = scope.unshifted.as_ref().unwrap_or(scope).clone();
        if origin.frame() == frame {
            return origin;
        }
        let key = (origin.uid, frame.to_bits());
        if let Some(shifted) = self.shifted.get(&key) {
            return shifted.clone();
        }
        let mut vars = origin.vars.clone();
        vars.insert("F".to_owned(), frame);
        vars.insert("T".to_owned(), frame / self.context.fps);
        let parent = origin
            .parent
            .as_ref()
            .map(|(parent, node)| (self.shifted_scope(parent, frame), node.clone()));
        let shifted = Rc::new(Scope {
            uid: self.uid(),
            graph: origin.graph.clone(),
            prefix: origin.prefix.clone(),
            parent,
            asset: origin.asset.clone(),
            vars,
            stamp: origin.stamp.clone(),
            unshifted: Some(origin),
        });
        self.shifted.insert(key, shifted.clone());
        shifted
    }

    fn resolve_number(&mut self, scope: &Rc<Scope>, id: &str, name: &str) -> Result<f64, GraphError> {
        match self.resolve_param(scope, id, name)? {
            PValue::Num(n) => Ok(n),
            _ => Err(GraphError::Param {
                node: scope.path(id),
                param: name.to_owned(),
                message: "expected a number".into(),
            }),
        }
    }

    /// The schema of a node's parameters: its type's, or its asset's promoted ones.
    fn param_def(&mut self, scope: &Rc<Scope>, id: &str, name: &str) -> Result<ParamDef, String> {
        let ty = &scope.graph.nodes[id].ty;
        let def = match ty.strip_prefix("asset:") {
            Some(asset) => {
                let child = self.child_scope(scope, id, asset).map_err(|e| e.to_string())?;
                child.graph.params.iter().find(|p| p.name == name).cloned()
            }
            None => self
                .registry
                .get(ty)
                .and_then(|def| def.params.iter().find(|p| p.name == name).cloned()),
        };
        def.ok_or_else(|| format!("the node `{id}` has no parameter `{name}`"))
    }

    /// Resolves one parameter of a node to a value of its declared type.
    fn resolve_param(&mut self, scope: &Rc<Scope>, id: &str, name: &str) -> Result<PValue, GraphError> {
        let key = (scope.uid, id.to_owned(), name.to_owned());
        if let Some(value) = self.params.get(&key) {
            return Ok(value.clone());
        }
        let label = format!("{}.{name}", scope.path(id));
        if let Some(start) = self.param_stack.iter().position(|(k, _)| *k == key) {
            let mut cycle: Vec<&str> = self.param_stack[start..]
                .iter()
                .map(|(_, label)| label.as_str())
                .collect();
            cycle.push(cycle[0]);
            return Err(GraphError::Cycle(cycle.join(" -> ")));
        }
        self.param_stack.push((key.clone(), label));
        let result = self.param_def(scope, id, name).and_then(|def| {
            let spec = scope.graph.nodes[id].params.get(name).unwrap_or(&def.default).clone();
            self.resolve_spec(scope, Some(id), &def, &spec)
        });
        self.param_stack.pop();
        let value = result.map_err(|message| GraphError::Param {
            node: scope.path(id),
            param: name.to_owned(),
            message,
        })?;
        self.params.insert(key, value.clone());
        Ok(value)
    }

    /// A parameter of the graph itself: `ch("../name")` from inside it.
    fn resolve_graph_param(&mut self, scope: &Rc<Scope>, name: &str) -> Result<PValue, String> {
        let def = scope.graph.params.iter().find(|p| p.name == name).ok_or_else(|| {
            let known: Vec<&str> = scope.graph.params.iter().map(|p| p.name.as_str()).collect();
            format!("the graph has no parameter `{name}`; it has: {}", known.join(", "))
        })?;
        // Inside an asset, the graph's parameters are those of the asset node.
        if let Some((parent, node)) = &scope.parent {
            return self.resolve_param(parent, node, name).map_err(|e| e.to_string());
        }
        let key = (scope.uid, String::new(), name.to_owned());
        if let Some(value) = self.params.get(&key) {
            return Ok(value.clone());
        }
        let spec = self.context.overrides.get(name).unwrap_or(&def.default).clone();
        let value = self
            .resolve_spec(scope, None, def, &spec)
            .map_err(|e| format!("graph parameter `{name}`: {e}"))?;
        self.params.insert(key, value.clone());
        Ok(value)
    }

    /// Evaluates what a file says for a parameter. `id` is the node whose
    /// parameter it is, or `None` for a parameter of the top graph.
    fn resolve_spec(
        &mut self,
        scope: &Rc<Scope>,
        id: Option<&str>,
        def: &ParamDef,
        spec: &ParamSpec,
    ) -> Result<PValue, String> {
        let mut reference = |reference: Reference| match reference {
            Reference::Var(name) => scope.vars.get(name).map(|v| ExprValue::Num(*v)).ok_or_else(|| {
                let known: Vec<String> = scope.vars.keys().map(|k| format!("${k}")).collect();
                format!("unknown variable ${name}; here there are: {}", known.join(", "))
            }),
            Reference::Channel(path) => {
                let parts: Vec<&str> = path.split('/').collect();
                let value = match (id, parts.as_slice()) {
                    (Some(id), [param]) => self.resolve_param(scope, id, param).map_err(|e| e.to_string()),
                    (Some(_), ["..", param]) => self.resolve_graph_param(scope, param),
                    (Some(_), ["..", node, param]) if scope.graph.nodes.contains_key(*node) => {
                        self.resolve_param(scope, node, param).map_err(|e| e.to_string())
                    }
                    (Some(_), ["..", node, _]) => Err(format!("there is no node `{node}`")),
                    (None, _) => Err("a top-level graph parameter cannot refer to other parameters".into()),
                    _ => Err("paths look like \"param\", \"../param\" or \"../node/param\"".into()),
                };
                value
                    .and_then(|v| v.to_expr())
                    .map_err(|e| format!("ch(\"{path}\"): {e}"))
            }
        };
        if def.ty == ParamType::Code {
            let ParamSpec::Str(source) = spec else {
                return Err("code is written as a plain string, without a leading `=`".into());
            };
            let mut program = Program::parse(source).map_err(|e| e.to_string())?;
            program.bind(&mut reference)?;
            return Ok(PValue::Code(Arc::new(program)));
        }
        let mut scalar = |spec: &ParamSpec| -> Result<ExprValue, String> {
            match spec {
                ParamSpec::Num(n) => Ok(ExprValue::Num(*n)),
                ParamSpec::Bool(b) => Ok((*b).into()),
                ParamSpec::Str(s) => Ok(ExprValue::Str(s.as_str().into())),
                ParamSpec::Expr(source) => Expr::parse(source).map_err(|e| e.to_string())?.eval(&mut reference),
                ParamSpec::List(_) => Err("lists cannot be nested".into()),
            }
        };
        let value = match spec {
            ParamSpec::List(items) => {
                let [x, y, z] = items.as_slice() else {
                    return Err(format!("expected 3 components, found {}", items.len()));
                };
                let mut component = |spec| match scalar(spec)? {
                    ExprValue::Num(n) => Ok(n),
                    other => Err(format!("a component must be a number, found a {}", other.type_name())),
                };
                ExprValue::Vec3([component(x)?, component(y)?, component(z)?])
            }
            other => scalar(other)?,
        };
        PValue::coerce(def, value)
    }
}
