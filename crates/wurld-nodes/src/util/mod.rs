//! General tools. The built-in `null`, `input` and `foreach` are in `wurld-graph`.

pub(crate) mod archive;
pub mod kit;

use std::sync::Arc;
use wurld_core::{AttribClass, Geometry};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "switch",
            "util",
            "Passes one of its inputs through, chosen by `index`: variants of an asset, or levels of detail.",
        )
        .multi_input("in", ValueType::Geometry)
        .param(
            ParamDef::int("index", 0).doc("Which input to pass, counted from 0. Out of range picks the nearest end."),
        )
        .cook(|c| {
            let inputs = c.all::<Arc<Geometry>>("in")?;
            let index = c.i32("index").clamp(0, inputs.len().saturating_sub(1) as i32) as usize;
            match inputs.into_iter().nth(index) {
                Some(geo) => Ok(geo.into()),
                None => Ok(Geometry::new().into()),
            }
        }),
    );
    registry.add(
        NodeDef::new("wrangle", "util", "Runs code on every element. `@name` reads and writes attributes: `@P.y += noise(@P) * 2;`")
            .input("in", ValueType::Geometry)
            .param(ParamDef::choice("class", &["point", "vertex", "prim"]).doc("Which elements the code runs over."))
            .param(ParamDef::code("code", "").doc(
                "Assignments separated by `;`. `@elemnum` is the element index, `@numelem` the count. New attributes take the type of a prefix (`f@`, `i@`, `v@`, `s@`) or of the value.",
            ))
            .cook(|c| {
                let class = match c.str("class") {
                    "vertex" => AttribClass::Vertex,
                    "prim" => AttribClass::Prim,
                    _ => AttribClass::Point,
                };
                let mut geo = (*c.geometry("in")?).clone();
                c.program("code").run(geo.attribs_mut(class))?;
                Ok(geo.into())
            }),
    );
}

#[cfg(test)]
mod tests {
    use crate::testing::{cook_error, cook_geometry, try_cook_at};
    use wurld_core::Vec3;
    use wurld_graph::Value;

    #[test]
    fn switch_picks_an_input() {
        let pick = |index: i32| {
            cook_geometry(&format!(
                r#"{{ "a": {{ "type": "box" }}, "b": {{ "type": "grid", "params": {{ "columns": 2, "rows": 2 }} }},
                      "out": {{ "type": "switch", "inputs": {{ "in": ["a", "b"] }}, "params": {{ "index": {index} }} }} }}"#
            ))
            .num_points()
        };
        assert_eq!((pick(0), pick(1), pick(7), pick(-3)), (8, 9, 9, 8));
    }

    #[test]
    fn wrangle_edits_points() {
        let geo = cook_geometry(
            r#"{ "grid": { "type": "grid", "params": { "columns": 2, "rows": 2, "size": [2, 0, 2] } },
                 "out": { "type": "wrangle", "inputs": { "in": "grid" },
                          "params": { "code": "@P.y = @P.x * ch('../grid/columns'); @Cd = vec3(@uv.x, @uv.y, 0); i@corner = abs(@P.x) + abs(@P.z) > 1.5;" } } }"#,
        );
        assert_eq!(geo.positions()[2], Vec3::new(1.0, 2.0, -1.0));
        assert_eq!(geo.points().get::<Vec3>("Cd").unwrap()[8], Vec3::new(1.0, 1.0, 0.0));
        assert_eq!(geo.points().get::<i32>("corner").unwrap(), [1, 0, 1, 0, 0, 0, 1, 0, 1]);
    }

    #[test]
    fn wrangle_reads_time_and_reports_errors() {
        let nodes = r#"{ "grid": { "type": "grid" }, "out": { "type": "wrangle", "inputs": { "in": "grid" }, "params": { "code": "@P.y = $T;" } } }"#;
        let Ok(Value::Geometry(geo)) = try_cook_at(nodes, 36.0) else {
            panic!()
        };
        assert_eq!(geo.positions()[0].y, 1.5);

        let error = |code: &str| cook_error(&nodes.replace("@P.y = $T;", code));
        assert_eq!(
            error("@P.y = ;"),
            "node `out`, parameter `code`: expected a value (at column 8)"
        );
        assert_eq!(
            error("@P.y = @height;"),
            "node `out` failed to cook: there is no attribute @height; these exist: P, uv"
        );
        assert_eq!(
            error("@P = 1 / 0;"),
            "node `out` failed to cook: it produced invalid geometry: point 0 has a position that is not finite"
        );
    }
}
