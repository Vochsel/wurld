//! Scripts evaluated natively: what they make, and what their mistakes say.

use std::rc::Rc;
use wurld_graph::{CookContext, Evaluator, MemoryResolver, ParamSpec, Wire};
use wurld_script::{Chain, Compiled, Script, compile_source, expr, graph_hash, to_js};

fn compile_with(source: &str, parts: &'static str) -> Result<Compiled, String> {
    compile_source(
        "place.js",
        source,
        Rc::new(move |name: &str| {
            if name == "lib/parts.js" {
                Ok(parts.to_owned())
            } else {
                Err(format!("there is no {name}"))
            }
        }),
    )
    .map_err(|e| e.to_string())
}

fn compile(source: &str) -> Result<Compiled, String> {
    compile_with(source, "")
}

fn error(source: &str) -> String {
    compile(source).unwrap_err()
}

const FLAT: &str = r#"import { $ITER, asset, expr, grid, params, place } from "wurld"
const p = params({ hour: { default: 8, min: 0, max: 24 }, stones: { type: "int", default: 40 } })
export const ground = grid({ size: [80, 0, 80], columns: 8 }).noiseDisplace({ amplitude: 0.6 })
const boulder = asset("rock/boulder", { seed: $ITER })
const spots = ground.scatter({ count: p.stones, seed: 7 })
export const stones = boulder.foreach({ count: 5, mode: "pack" }).copyToPoints({ points: spots })
export default place({
  id: "flat", name: "Flat", licence: "CC0-1.0",
  params: p,
  scene: [ground, stones],
  environment: { sun_elevation: expr`max(2, 62 - abs(${p.hour} - 12) * 9)` },
  cameras: { high: { position: [0, 30, 40], target: [0, 0, 0], fov: 30 } },
})
"#;

#[test]
fn a_place_is_a_few_lines() {
    let compiled = compile(FLAT).unwrap();
    let graph = &compiled.graph;
    let names: Vec<&str> = graph.nodes.keys().map(String::as_str).collect();
    // Exported nodes take their variable's name, `as` wins, the rest are named by type.
    assert_eq!(
        names,
        [
            "boulder",
            "camera_high",
            "foreach",
            "grid",
            "ground",
            "out",
            "scatter",
            "stones"
        ]
    );
    assert_eq!(graph.output, "camera_high");
    assert_eq!(graph.nodes["boulder"].ty, "asset:rock/boulder");
    assert_eq!(graph.nodes["boulder"].params["seed"], ParamSpec::Expr("$ITER".into()));
    assert_eq!(
        graph.nodes["scatter"].params["count"],
        ParamSpec::Expr("ch(\"../stones\")".into())
    );
    assert_eq!(
        graph.nodes["out"].inputs["geometry"],
        Wire::Many(vec!["ground".into(), "stones".into()])
    );
    assert_eq!(
        graph.nodes["out"].params["sun_elevation"],
        ParamSpec::Expr("max(2, 62 - abs(ch(\"../hour\") - 12) * 9)".into())
    );
    assert_eq!(graph.params[1].ty, wurld_graph::ParamType::Int);
    // Every node knows the line that made it.
    assert_eq!(compiled.lines["scatter"].line, 5);
    assert_eq!(compiled.lines["ground"].line, 3);
    // It checks against the real node library.
    let evaluator = Evaluator::new(Rc::new(wurld_nodes::registry()).as_ref().clone().into(), {
        let mut assets = MemoryResolver::new();
        let boulder = include_str!("../../../library/assets/rock/boulder.json");
        assets.insert_json(boulder).unwrap();
        std::sync::Arc::new(assets)
    });
    evaluator
        .check(&std::sync::Arc::new(graph.clone()), &CookContext::default())
        .unwrap();
}

#[test]
fn loops_functions_conditionals_and_modules_work() {
    let parts = r#"import { box, merge } from "wurld"
export function ring(count, radius) {
  const posts = []
  for (let i = 0; i < count; i++) {
    const a = (i / count) * Math.PI * 2
    posts.push(box({ size: [0.2, 1, 0.2], centre: [Math.cos(a) * radius, 0.5, Math.sin(a) * radius] }))
  }
  return merge(posts)
}
"#;
    let source = r#"import { graph, random } from "wurld"
import { ring } from "./lib/parts.js"
const r = random(3)
const rings = [2, 4].map((radius) => ring(radius > 3 ? 6 : 3, radius + r()))
export default graph({ output: rings[0].merge(rings[1], { }) })
"#;
    let compiled = compile_with(source, parts).unwrap();
    assert_eq!(compiled.graph.nodes.values().filter(|n| n.ty == "box").count(), 9);
    assert_eq!(compiled.files, ["place.js", "lib/parts.js"]);
    assert_eq!(compiled.lines["box"].file, "lib/parts.js");
    // The same text gives the same graph, bit for bit: maths and random numbers are WURLD's own.
    assert_eq!(
        graph_hash(&compiled.graph),
        graph_hash(&compile_with(source, parts).unwrap().graph)
    );
    assert_eq!(
        graph_hash(&compiled.graph),
        "4674fecbe470488d",
        "the hash the browser must also get"
    );
}

#[test]
fn mistakes_name_the_line_and_the_node() {
    let head = "import { grid, place, graph } from \"wurld\"\nconst g = grid({ size: [1, 0, 1] })\n";
    let at = |body: &str| error(&format!("{head}{body}"));
    assert_eq!(
        at("const s = g.scatter({\n  cont: 4 })\nexport default graph({ output: s })"),
        "place.js:3:20: scatter: unknown parameter `cont`; did you mean `count`?"
    );
    assert_eq!(
        at("export default graph({ output: g.scatter({ count: \"many\" }) })"),
        "place.js:3:41: scatter: parameter `count`: expected a number, found string \"many\""
    );
    assert_eq!(
        at("export default graph({ output: g.noiseDisplace({ direction: \"sideways\" }) })"),
        "place.js:3:47: noise_displace: parameter `direction`: `sideways` is not one of: normal, up"
    );
    assert!(at("export default graph({ output: g.scatter(g, g) })").contains("scatter has 1 input(s): surface, but 3"));
    assert!(at("export default graph({ outptu: g })").contains("unknown key `outptu`; did you mean `output`?"));
    assert!(at("export const x = 1").contains("must `export default`"));
    let syntax = at("export default graph({ output: g, ] })\n");
    assert!(
        syntax.starts_with("place.js:3:") || syntax.starts_with("place.js:4:"),
        "{syntax}"
    );
    let random = at("const x = Math.random()");
    assert!(
        random.starts_with("place.js:3:") && random.contains("Math.random is not deterministic"),
        "{random}"
    );
    let power = at("const x = 2 ** 0.5");
    assert!(
        power.starts_with("place.js:3:13: `**` is not the same on every machine"),
        "{power}"
    );
    assert!(at("const x = new Date()").contains("Date is not available"));
    assert!(at("import x from \"fs\"").contains("cannot import `fs`"));
    assert!(at("import x from \"../../etc/passwd.js\"").contains("outside the library"));
    assert!(at("while (true) {}").contains("a loop ran more than 20 million times"));
    assert!(at("null.x").starts_with("place.js:3:"));
    // A mistake only the engine can see (a parameter that does not exist) still points at the script.
    let compiled = compile(&format!(
        "{head}export default graph({{ output: g.scatter({{ count: \"=ch('../nope')\" }}) }})"
    ))
    .unwrap();
    let evaluator = Evaluator::new(
        std::sync::Arc::new(wurld_nodes::registry()),
        std::sync::Arc::new(MemoryResolver::new()),
    );
    let problem = evaluator
        .check(&std::sync::Arc::new(compiled.graph.clone()), &CookContext::default())
        .unwrap_err();
    let shown = compiled.locate(&problem).to_string();
    assert!(
        shown.starts_with("place.js:3:41: node `scatter`, parameter `count`:"),
        "{shown}"
    );
}

#[test]
fn the_rust_builder_makes_the_same_graph_as_the_script() {
    let s = Script::place("flat");
    s.meta(|m| {
        m.name = "Flat".into();
        m.licence = "CC0-1.0".into();
    });
    let hour = s.param(wurld_graph::ParamDef::float("hour", 8.0).range(0.0, 24.0));
    let stones = s.param(wurld_graph::ParamDef::int("stones", 40));
    let ground = s
        .grid()
        .size([80, 0, 80])
        .columns(8)
        .noise_displace()
        .amplitude(0.6)
        .named("ground");
    let boulder = s.asset_node("rock/boulder").set("seed", expr("$ITER")).named("boulder");
    let spots = ground.scatter().count(&stones).seed(7);
    let copies = boulder
        .foreach()
        .count(5)
        .mode("pack")
        .copy_to_points()
        .points(&spots)
        .named("stones");
    let scene = s
        .scene_output()
        .geometry([ground.as_ref(), copies.as_ref()])
        .sun_elevation(expr(format!("max(2, 62 - abs({hour} - 12) * 9)")))
        .named("out");
    let out = scene
        .scene_camera()
        .name("high")
        .position([0, 30, 40])
        .target([0, 0, 0])
        .fov(30)
        .named("camera_high");
    let graph = s.finish(&out).unwrap();
    let script = compile(FLAT).unwrap().graph;
    assert_eq!(graph.to_json(), script.to_json());
    // And back to a script, and round again.
    let written = to_js(&graph, &wurld_nodes::registry());
    assert_eq!(
        compile(&written).unwrap_or_else(|e| panic!("{e}\n{written}")).graph,
        graph
    );
}
