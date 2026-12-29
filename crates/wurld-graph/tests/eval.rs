//! The evaluator, exercised with a few toy node types.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use wurld_core::{Geometry, Vec3};
use wurld_graph::{
    CookContext, Evaluator, Graph, GraphError, MemoryResolver, NodeDef, ParamDef, ParamSpec, Registry, Value, ValueType,
};

/// Counts how often each toy node cooks.
#[derive(Default)]
struct Counters {
    number: AtomicUsize,
    add: AtomicUsize,
    points: AtomicUsize,
}

fn registry(counters: &Arc<Counters>) -> Arc<Registry> {
    let mut registry = Registry::new();
    let c = counters.clone();
    registry.add(
        NodeDef::new("number", "test", "A number.")
            .output(ValueType::Number)
            .param(ParamDef::float("value", 0.0))
            .param(ParamDef::choice("unit", &["metres", "feet"]))
            .cook(move |cook| {
                c.number.fetch_add(1, Ordering::Relaxed);
                Ok(Value::Number(
                    cook.f64("value") * if cook.str("unit") == "feet" { 0.3048 } else { 1.0 },
                ))
            }),
    );
    let c = counters.clone();
    registry.add(
        NodeDef::new("add", "test", "Adds numbers.")
            .multi_input("in", ValueType::Number)
            .optional_input("scale", ValueType::Number)
            .output(ValueType::Number)
            .cook(move |cook| {
                c.add.fetch_add(1, Ordering::Relaxed);
                let sum: f64 = cook.all::<f64>("in")?.iter().sum();
                Ok(Value::Number(sum * cook.opt::<f64>("scale")?.unwrap_or(1.0)))
            }),
    );
    let c = counters.clone();
    registry.add(
        NodeDef::new("points", "test", "A row of points.")
            .param(ParamDef::int("count", 1))
            .param(ParamDef::vec3("offset", [0.0; 3]))
            .cook(move |cook| {
                c.points.fetch_add(1, Ordering::Relaxed);
                let offset = cook.vec3("offset");
                Ok(
                    Geometry::from_points((0..cook.usize("count")).map(|i| offset + Vec3::X * i as f32).collect())
                        .into(),
                )
            }),
    );
    registry.add(
        NodeDef::new("clock", "test", "The frame number.")
            .output(ValueType::Number)
            .time_dependent()
            .cook(|cook| Ok(Value::Number(cook.frame()))),
    );
    registry.add(
        NodeDef::new("accumulate", "test", "Adds `step` every frame: a tiny simulation.")
            .optional_input("step", ValueType::Number)
            .output(ValueType::Number)
            .param(ParamDef::int("start_frame", 0))
            .feedback()
            .cook(|cook| {
                let step = cook.opt::<f64>("step")?.unwrap_or(1.0);
                let steps = cook.state::<u32>().copied().unwrap_or(0);
                cook.set_state(steps + 1);
                assert_eq!(cook.previous::<f64>().is_some(), steps > 0);
                Ok(Value::Number(cook.previous::<f64>().unwrap_or(0.0) + step))
            }),
    );
    registry.add(NodeDef::new("broken", "test", "Always fails.").cook(|_| Err("the well is dry".into())));
    Arc::new(registry)
}

struct Fixture {
    counters: Arc<Counters>,
    evaluator: Evaluator,
}

impl Fixture {
    fn new(assets: &[&str]) -> Self {
        let counters = Arc::new(Counters::default());
        let mut resolver = MemoryResolver::new();
        for asset in assets {
            resolver.insert_json(asset).unwrap();
        }
        let evaluator = Evaluator::new(registry(&counters), Arc::new(resolver));
        Self { counters, evaluator }
    }

    fn cook(&mut self, graph: &Arc<Graph>, frame: f64) -> Result<Value, GraphError> {
        self.evaluator
            .cook(graph, &CookContext::at_frame(frame))
            .map(|cooked| cooked.value)
    }

    fn number(&mut self, json: &str, frame: f64) -> f64 {
        match self.cook(&graph(json), frame) {
            Ok(Value::Number(n)) => n,
            other => panic!("expected a number, got {other:?}"),
        }
    }

    fn error(&mut self, json: &str) -> String {
        self.cook(&graph(json), 0.0).unwrap_err().to_string()
    }

    fn cooks(&self) -> (usize, usize, usize) {
        let c = &self.counters;
        (
            c.number.load(Ordering::Relaxed),
            c.add.load(Ordering::Relaxed),
            c.points.load(Ordering::Relaxed),
        )
    }
}

/// A graph from a node list, to keep the tests short.
fn graph(nodes: &str) -> Arc<Graph> {
    Arc::new(Graph::from_json(&format!(r#"{{ "wurld": 1, "nodes": {nodes}, "output": "out" }}"#)).unwrap())
}

#[test]
fn cooks_only_what_changed() {
    let mut f = Fixture::new(&[]);
    let json = r#"{
        "still": { "type": "number", "params": { "value": 2 } },
        "moving": { "type": "number", "params": { "value": "=$F * 10" } },
        "out": { "type": "add", "inputs": { "in": ["still", "moving"] } } }"#;
    let g = graph(json);
    assert_eq!(f.cook(&g, 1.0).unwrap(), Value::Number(12.0));
    assert_eq!(f.cooks(), (2, 1, 0));

    // The same frame again: everything is cached.
    let again = f.evaluator.cook(&g, &CookContext::at_frame(1.0)).unwrap();
    assert_eq!(
        (again.stats.nodes.len(), again.stats.cached, again.stats.planned),
        (0, 1, 3)
    );
    assert_eq!(f.cooks(), (2, 1, 0));

    // Another frame: only the node that reads $F and its dependant cook.
    let next = f.evaluator.cook(&g, &CookContext::at_frame(2.0)).unwrap();
    assert_eq!(next.value, Value::Number(22.0));
    assert_eq!(f.cooks(), (3, 2, 0));
    let cooked: Vec<&str> = next.stats.nodes.iter().map(|n| n.path.as_str()).collect();
    assert_eq!(cooked, ["moving", "out"]);
    assert_eq!(next.stats.nodes[1].summary, "number: 22");

    // An equal graph in a new allocation still hits the cache: hashes are by content.
    assert_eq!(f.cook(&graph(json), 2.0).unwrap(), Value::Number(22.0));
    assert_eq!(f.cooks(), (3, 2, 0));

    // Two nodes with the same type, parameters and inputs are one result.
    let twins = r#"{ "a": { "type": "number", "params": { "value": 5 } }, "b": { "type": "number", "params": { "value": 5 } },
        "out": { "type": "add", "inputs": { "in": ["a", "b"] } } }"#;
    assert_eq!(f.number(twins, 0.0), 10.0);
    assert_eq!(f.cooks().0, 4);
}

#[test]
fn old_results_are_evicted() {
    let mut f = Fixture::new(&[]);
    f.evaluator.keep_generations = 2;
    let g = graph(r#"{ "out": { "type": "number", "params": { "value": "=$F" } } }"#);
    for frame in [0.0, 1.0, 2.0, 0.0] {
        f.cook(&g, frame).unwrap();
    }
    assert_eq!(f.cooks().0, 4, "frame 0 was dropped after two cooks without it");
    f.cook(&g, 2.0).unwrap();
    assert_eq!(f.cooks().0, 4, "frame 2 was still cached");
}

#[test]
fn time_dependent_nodes_recook_each_frame() {
    let mut f = Fixture::new(&[]);
    let json = r#"{ "out": { "type": "clock" } }"#;
    assert_eq!(f.number(json, 3.0), 3.0);
    assert_eq!(f.number(json, 4.5), 4.5);
}

#[test]
fn channels_read_other_parameters() {
    let mut f = Fixture::new(&[]);
    let json = r#"{
        "base": { "type": "number", "params": { "value": 4 } },
        "out": { "type": "points", "params": { "count": "=ch('../base/value') / 2", "offset": ["=ch('count') * 10", 0, "=$T"] } } }"#;
    let Value::Geometry(geo) = f.cook(&graph(json), 48.0).unwrap() else {
        panic!()
    };
    assert_eq!(geo.positions(), [Vec3::new(20.0, 0.0, 2.0), Vec3::new(21.0, 0.0, 2.0)]);
    assert_eq!(f.cooks(), (0, 0, 1), "reading a parameter does not cook its node");
}

#[test]
fn graph_parameters_and_overrides() {
    let mut f = Fixture::new(&[]);
    let g = Arc::new(
        Graph::from_json(
            r#"{ "wurld": 1, "params": [{ "name": "height", "type": "float", "default": 3 }],
                 "nodes": { "out": { "type": "number", "params": { "value": "=ch('../height') * 2" } } }, "output": "out" }"#,
        )
        .unwrap(),
    );
    assert_eq!(f.cook(&g, 0.0).unwrap(), Value::Number(6.0));
    let mut context = CookContext::default();
    context
        .overrides
        .insert("height".into(), ParamSpec::Expr("$FPS".into()));
    assert_eq!(f.evaluator.cook(&g, &context).unwrap().value, Value::Number(48.0));
    context.overrides.insert("hieght".into(), ParamSpec::Num(1.0));
    assert_eq!(
        f.evaluator.cook(&g, &context).unwrap_err().to_string(),
        "the graph has no parameter `hieght` to override; it has: height"
    );
}

const DOUBLER: &str = r#"{
    "wurld": 1, "kind": "asset",
    "meta": { "id": "math/doubler", "name": "Doubler" },
    "params": [{ "name": "bonus", "type": "float", "default": 0 }],
    "inputs": [{ "name": "x", "type": "number" }],
    "nodes": {
        "x": { "type": "input", "params": { "name": "x" }, "inputs": { "default": "one" } },
        "one": { "type": "number", "params": { "value": 1 } },
        "bonus": { "type": "number", "params": { "value": "=ch('../bonus')" } },
        "out": { "type": "add", "inputs": { "in": ["x", "x", "bonus"] } }
    },
    "output": "out" }"#;

#[test]
fn assets_are_nodes() {
    let mut f = Fixture::new(&[DOUBLER]);
    let json = r#"{
        "three": { "type": "number", "params": { "value": 3 } },
        "a": { "type": "asset:math/doubler", "inputs": { "x": "three" }, "params": { "bonus": 0.5 } },
        "b": { "type": "asset:math/doubler", "inputs": { "x": "a" }, "params": { "bonus": "=ch('../a/bonus') * 2" } },
        "out": { "type": "add", "inputs": { "in": ["a", "b"] } } }"#;
    // a = 3 + 3 + 0.5 = 6.5; b = 6.5 + 6.5 + 1 = 14.
    let cooked = f.evaluator.cook(&graph(json), &CookContext::default()).unwrap();
    assert_eq!(cooked.value, Value::Number(20.5));
    let paths: Vec<&str> = cooked.stats.nodes.iter().map(|n| n.path.as_str()).collect();
    assert!(paths.contains(&"a/out") && paths.contains(&"b/bonus"), "{paths:?}");

    // The asset cooks on its own with its default input.
    let asset = Arc::new(Graph::from_json(DOUBLER).unwrap());
    assert_eq!(f.cook(&asset, 0.0).unwrap(), Value::Number(2.0));

    assert_eq!(
        f.error(r#"{ "out": { "type": "asset:math/doubler", "params": { "bonnus": 1 } } }"#),
        "node `out`, parameter `bonnus`: there is no such parameter; this node has: bonus"
    );
    assert_eq!(
        f.error(r#"{ "n": { "type": "number" }, "out": { "type": "asset:math/doubler", "inputs": { "y": "n" } } }"#),
        "node `out`, input `y`: the asset has no such input; it has: x"
    );
    assert_eq!(
        f.error(r#"{ "out": { "type": "asset:math/tripler" } }"#),
        "node `out`: asset `math/tripler`: no such asset"
    );
}

#[test]
fn foreach_stamps_its_body() {
    let mut f = Fixture::new(&[]);
    let json = r#"{
        "fixed": { "type": "points", "params": { "count": 1, "offset": [0, 5, 0] } },
        "varying": { "type": "points", "params": { "count": "=$ITER + 1", "offset": [0, "=$ITER / $NITER", 0] } },
        "both": { "type": "foreach", "inputs": { "body": "varying" }, "params": { "count": 3 } },
        "same": { "type": "foreach", "inputs": { "body": "fixed" }, "params": { "count": 4, "mode": "pack" } },
        "out": { "type": "foreach", "inputs": { "body": "both" }, "params": { "count": 2 } } }"#;
    let g = graph(json);
    let Value::Geometry(geo) = f.cook(&g, 0.0).unwrap() else {
        panic!()
    };
    // The inner loop makes 1 + 2 + 3 points; the outer loop hides the inner
    // $ITER with its own, so its two iterations are the same result.
    assert_eq!(geo.num_points(), 12);
    assert_eq!(geo.positions()[3].y, 2.0 / 3.0);
    assert_eq!(f.cooks().2, 3, "one cook per distinct iteration");

    // A body that ignores $ITER cooks once and is shared by every iteration.
    let Value::Geometry(packed) = f
        .evaluator
        .cook_node(&g, "same", &CookContext::default())
        .unwrap()
        .value
    else {
        panic!()
    };
    assert_eq!((packed.instances.len(), packed.instances.prototypes().len()), (4, 1));
    assert_eq!(packed.instances.attribs.get::<i32>("variant").unwrap(), [0, 1, 2, 3]);
    assert_eq!(f.cooks().2, 4);

    assert_eq!(
        f.error(r#"{ "out": { "type": "points", "params": { "count": "=$ITER" } } }"#),
        "node `out`, parameter `count`: unknown variable $ITER; here there are: $F, $FPS, $SEED, $T"
    );
}

#[test]
fn simulations_step_from_their_start_frame() {
    let mut f = Fixture::new(&[]);
    let json = r#"{
        "step": { "type": "number", "params": { "value": "=$F" } },
        "out": { "type": "accumulate", "inputs": { "step": "step" }, "params": { "start_frame": 2 } } }"#;
    let g = graph(json);
    // Frames 2, 3, 4 and 5 add 2 + 3 + 4 + 5.
    let cold = f.evaluator.cook(&g, &CookContext::at_frame(5.0)).unwrap();
    assert_eq!(cold.value, Value::Number(14.0));
    assert_eq!(cold.stats.nodes.iter().filter(|n| n.ty == "accumulate").count(), 4);
    // Stepping on reuses the cached frame 5 and cooks one step.
    let warm = f.evaluator.cook(&g, &CookContext::at_frame(6.0)).unwrap();
    assert_eq!(warm.value, Value::Number(20.0));
    assert_eq!(warm.stats.nodes.iter().filter(|n| n.ty == "accumulate").count(), 1);
    // Any frame gives the same answer in a fresh evaluator: no hidden state.
    assert_eq!(Fixture::new(&[]).number(json, 6.0), 20.0);
    // At or before the start there is no earlier frame.
    assert_eq!(Fixture::new(&[]).number(json, 1.0), 1.0);
}

#[test]
fn errors_name_the_node_and_parameter() {
    let mut f = Fixture::new(&[DOUBLER]);
    assert_eq!(
        f.error(r#"{ "out": { "type": "nmber" } }"#),
        "node `out`: unknown node type `nmber`"
    );
    assert_eq!(
        f.error(r#"{ "out": { "type": "number", "params": { "value": "=1 +" } } }"#),
        "node `out`, parameter `value`: expected a value (at column 4)"
    );
    assert_eq!(
        f.error(r#"{ "out": { "type": "number", "params": { "value": "tall" } } }"#),
        "node `out`, parameter `value`: expected a number, found a string"
    );
    assert_eq!(
        f.error(r#"{ "out": { "type": "number", "params": { "unit": "yards" } } }"#),
        "node `out`, parameter `unit`: `yards` is not one of: metres, feet"
    );
    assert_eq!(
        f.error(r#"{ "out": { "type": "points", "params": { "offset": [1, 2] } } }"#),
        "node `out`, parameter `offset`: expected 3 components, found 2"
    );
    assert_eq!(
        f.error(r#"{ "out": { "type": "number", "params": { "value": "=ch('../nobody/value')" } } }"#),
        "node `out`, parameter `value`: ch(\"../nobody/value\"): there is no node `nobody`"
    );
    assert_eq!(
        f.error(r#"{ "out": { "type": "foreach" } }"#),
        "node `out`, input `body`: this input must be connected"
    );
    assert_eq!(
        f.error(r#"{ "p": { "type": "points" }, "out": { "type": "add", "inputs": { "in": "p" } } }"#),
        "node `out`, input `in`: `p` produces Geometry, but this input takes Number"
    );
    assert_eq!(
        f.error(
            r#"{ "n": { "type": "number" }, "out": { "type": "add", "inputs": { "in": "n", "scale": ["n", "n"] } } }"#
        ),
        "node `out`, input `scale`: this input takes a single wire"
    );
    assert_eq!(
        f.error(r#"{ "bad": { "type": "broken" }, "out": { "type": "foreach", "inputs": { "body": "bad" } } }"#),
        "node `bad [ITER=0, NITER=1]` failed to cook: the well is dry"
    );
    // Inside an asset the path says where.
    let inner = DOUBLER
        .replace("math/doubler", "math/inner")
        .replace("=ch('../bonus')", "=ch('../bogus')");
    let mut f = Fixture::new(&[&inner]);
    assert_eq!(
        f.error(r#"{ "out": { "type": "asset:math/inner" } }"#),
        "node `out/bonus`, parameter `value`: ch(\"../bogus\"): the graph has no parameter `bogus`; it has: bonus"
    );
}

#[test]
fn cycles_are_detected() {
    let mut f = Fixture::new(&[]);
    assert_eq!(
        f.error(r#"{ "a": { "type": "add", "inputs": { "in": "out" } }, "out": { "type": "add", "inputs": { "in": "a" } } }"#),
        "cycle: out -> a -> out"
    );
    assert_eq!(
        f.error(
            r#"{ "a": { "type": "number", "params": { "value": "=ch('../out/value')" } },
                 "out": { "type": "number", "params": { "value": "=ch('../a/value') + 1" } } }"#
        ),
        "node `out`, parameter `value`: ch(\"../a/value\"): node `a`, parameter `value`: ch(\"../out/value\"): cycle: out.value -> a.value -> out.value"
    );
    let selfish = r#"{ "wurld": 1, "meta": { "id": "bad/selfish" },
        "nodes": { "out": { "type": "asset:bad/selfish" } }, "output": "out" }"#;
    let mut f = Fixture::new(&[selfish]);
    assert_eq!(
        f.error(r#"{ "out": { "type": "asset:bad/selfish" } }"#),
        "cycle: the asset `bad/selfish` contains itself, at node `out/out`"
    );
}

#[test]
fn check_plans_without_cooking() {
    let f = Fixture::new(&[]);
    let g = graph(
        r#"{ "n": { "type": "number" }, "unused": { "type": "broken" }, "out": { "type": "add", "inputs": { "in": "n" } } }"#,
    );
    assert_eq!(f.evaluator.check(&g, &CookContext::default()), Ok(2));
    assert_eq!(f.cooks(), (0, 0, 0));
}

#[test]
fn seeds_change_every_hash() {
    let mut f = Fixture::new(&[]);
    let g = graph(r#"{ "out": { "type": "number", "params": { "value": "=$SEED" } } }"#);
    let cook = |f: &mut Fixture, seed| {
        f.evaluator
            .cook(
                &g,
                &CookContext {
                    seed,
                    ..Default::default()
                },
            )
            .unwrap()
    };
    let (a, b) = (cook(&mut f, 1), cook(&mut f, 2));
    assert_eq!((a.value, b.value), (Value::Number(1.0), Value::Number(2.0)));
    assert_ne!(a.stats.nodes[0].hash, b.stats.nodes[0].hash);
}
