//! Writing a graph as the script that makes it: `wurld to-js file.json`.
//! Evaluating the result gives the same graph back, node for node.

use crate::api::script_name;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use wurld_graph::{Graph, GraphKind, ParamDef, ParamSpec, ParamType, Registry, Wire};

const WIDTH: usize = 110;

const JS_WORDS: &[&str] = &[
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "new",
    "null",
    "return",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "let",
    "static",
    "await",
    "async",
    "of",
    "arguments",
    "eval",
    "undefined",
    "NaN",
    "Infinity",
    "Math",
    "JSON",
    "Object",
    "Array",
    "String",
    "Number",
    "Boolean",
    "Symbol",
    "Map",
    "Set",
    "Error",
    "globalThis",
    "p",
];

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

fn key(name: &str) -> String {
    if is_identifier(name) {
        name.to_owned()
    } else {
        format!("{name:?}")
    }
}

fn string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

struct Writer<'a> {
    params: BTreeSet<&'a str>,
    imports: BTreeSet<String>,
}

impl Writer<'_> {
    fn param_ref(&self, name: &str) -> String {
        if is_identifier(name) {
            format!("p.{name}")
        } else {
            format!("p[{name:?}]")
        }
    }

    /// The promoted parameter an expression reads at `source[at..]`, and the length of the read.
    fn read_at<'s>(&self, source: &'s str, at: usize) -> Option<(&'s str, usize)> {
        let rest = source[at..].strip_prefix("ch(\"../")?;
        let name = &rest[..rest.find('"')?];
        let whole = "ch(\"../".len() + name.len() + "\")".len();
        (rest[name.len()..].starts_with("\")") && self.params.contains(name)).then_some((name, whole))
    }

    fn expr(&mut self, source: &str) -> String {
        if let Some((name, length)) = self.read_at(source, 0)
            && length == source.len()
        {
            return self.param_ref(name);
        }
        if source.contains(['`', '\\']) || source.contains("${") || source.contains('\n') {
            return string(&format!("={source}"));
        }
        let mut out = String::from("expr`");
        let mut at = 0;
        while at < source.len() {
            if let Some((name, length)) = self.read_at(source, at) {
                let _ = write!(out, "${{{}}}", self.param_ref(name));
                at += length;
            } else {
                let c = source[at..].chars().next().expect("inside the string");
                out.push(c);
                at += c.len_utf8();
            }
        }
        out.push('`');
        self.imports.insert("expr".into());
        out
    }

    fn value(&mut self, spec: &ParamSpec) -> String {
        match spec {
            ParamSpec::Expr(source) => self.expr(source),
            ParamSpec::List(items) => {
                let items: Vec<String> = items.iter().map(|i| self.value(i)).collect();
                format!("[{}]", items.join(", "))
            }
            other => crate::api::spec_js(other),
        }
    }
}

/// `{ a: 1, b: 2 }` on one line if it fits after `lead` columns, else one entry per line.
fn object(entries: &[(String, String)], lead: usize, indent: &str) -> String {
    if entries.is_empty() {
        return "{}".into();
    }
    let flat: Vec<String> = entries.iter().map(|(k, v)| format!("{k}: {v}")).collect();
    let line = format!("{{ {} }}", flat.join(", "));
    if lead + line.len() <= WIDTH && !line.contains('\n') {
        return line;
    }
    let mut out = String::from("{\n");
    for entry in flat {
        let _ = writeln!(out, "{indent}  {entry},");
    }
    let _ = write!(out, "{indent}}}");
    out
}

/// A value as a JavaScript literal: keys unquoted, whole numbers without a fraction.
fn json(value: &impl serde::Serialize) -> String {
    fn write(value: &serde_json::Value) -> String {
        match value {
            serde_json::Value::Number(n) => match n.as_f64() {
                Some(f) if f.fract() == 0.0 && f.abs() < 9e15 => format!("{}", f as i64),
                _ => n.to_string(),
            },
            serde_json::Value::Array(items) => format!("[{}]", items.iter().map(write).collect::<Vec<_>>().join(", ")),
            serde_json::Value::Object(map) if map.is_empty() => "{}".into(),
            serde_json::Value::Object(map) => {
                let entries: Vec<String> = map.iter().map(|(k, v)| format!("{}: {}", key(k), write(v))).collect();
                format!("{{ {} }}", entries.join(", "))
            }
            other => other.to_string(),
        }
    }
    // Through text, so 32-bit numbers keep their short form (0.1, not 0.10000000149).
    let text = serde_json::to_string(value).unwrap_or_default();
    write(&serde_json::from_str(&text).unwrap_or_default())
}

fn param_spec(w: &mut Writer, def: &ParamDef) -> String {
    let inferred = match &def.default {
        ParamSpec::Bool(_) => ParamType::Bool,
        ParamSpec::Num(_) => ParamType::Float,
        ParamSpec::List(_) => ParamType::Vec3,
        ParamSpec::Str(_) if !def.choices.is_empty() => ParamType::Enum,
        ParamSpec::Str(_) => ParamType::String,
        // An expression says nothing about its type.
        ParamSpec::Expr(_) => ParamType::Code,
    };
    let mut entries = Vec::new();
    if inferred != def.ty || matches!(def.default, ParamSpec::Expr(_)) {
        entries.push(("type".to_owned(), json(&def.ty)));
    }
    let default = match &def.default {
        ParamSpec::Expr(source) => string(&format!("={source}")),
        other => w.value(other),
    };
    entries.push(("default".to_owned(), default));
    if let Some(min) = def.min {
        entries.push(("min".to_owned(), json(&min)));
    }
    if let Some(max) = def.max {
        entries.push(("max".to_owned(), json(&max)));
    }
    if !def.choices.is_empty() {
        entries.push(("choices".to_owned(), json(&def.choices)));
    }
    if !def.doc.is_empty() {
        entries.push(("doc".to_owned(), string(&def.doc)));
    }
    object(&entries, def.name.len() + 4, "  ")
}

/// The script that makes `graph`. Node types in `registry` are called by name;
/// others go through `node("type", ...)`.
pub fn to_js(graph: &Graph, registry: &Registry) -> String {
    let mut w = Writer {
        params: graph.params.iter().map(|p| p.name.as_str()).collect(),
        imports: BTreeSet::new(),
    };
    // Sources before the nodes that read them; otherwise by name.
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    fn visit<'a>(
        graph: &'a Graph,
        name: &'a str,
        seen: &mut BTreeSet<&'a str>,
        order: &mut Vec<&'a str>,
        depth: usize,
    ) {
        if depth > 10_000 || !seen.insert(name) {
            return;
        }
        if let Some(node) = graph.nodes.get(name) {
            for wire in node.inputs.values() {
                for source in wire.sources() {
                    visit(graph, source, seen, order, depth + 1);
                }
            }
            order.push(name);
        }
    }
    visit(graph, &graph.output, &mut seen, &mut order, 0);
    for name in graph.nodes.keys() {
        visit(graph, name, &mut seen, &mut order, 0);
    }

    let functions: BTreeSet<String> = registry.iter().map(|d| script_name(&d.name)).collect();
    let mut variables: BTreeMap<&str, String> = BTreeMap::new();
    let mut used: BTreeSet<String> = BTreeSet::new();
    for name in &order {
        let mut variable: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '$' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if variable.starts_with(|c: char| c.is_ascii_digit()) {
            variable.insert(0, '_');
        }
        let library = |v: &str| functions.contains(v) || crate::api::EXPORTS.contains(&v) || JS_WORDS.contains(&v);
        while library(&variable) || used.contains(&variable) {
            variable.push('_');
        }
        used.insert(variable.clone());
        variables.insert(name, variable);
    }

    let mut body = String::new();
    for name in &order {
        let node = &graph.nodes[*name];
        let variable = &variables[name];
        let def = registry.get(&node.ty);
        let wire = |wire: &Wire| match wire {
            Wire::One(source) => variables[source.as_str()].clone(),
            Wire::Many(sources) => {
                let sources: Vec<&str> = sources.iter().map(|s| variables[s.as_str()].as_str()).collect();
                format!("[{}]", sources.join(", "))
            }
        };
        // A node with a single wire on its first input chains from its source.
        let first = def
            .and_then(|d| d.inputs.first())
            .map(|i| i.name.as_str())
            .filter(|first| matches!(node.inputs.get(*first), Some(Wire::One(_))));
        let mut entries = Vec::new();
        let mut inputs: Vec<&String> = node.inputs.keys().collect();
        if let Some(def) = def {
            inputs.sort_by_key(|name| def.inputs.iter().position(|i| i.name == **name));
        }
        for input in inputs {
            if Some(input.as_str()) != first {
                entries.push((key(input), wire(&node.inputs[input])));
            }
        }
        let mut params: Vec<&String> = node.params.keys().collect();
        if let Some(def) = def {
            params.sort_by_key(|name| def.params.iter().position(|p| p.name == **name));
        }
        for param in params {
            entries.push((key(param), w.value(&node.params[param])));
        }
        let (call, leading) = if let Some(id) = node.ty.strip_prefix("asset:") {
            w.imports.insert("asset".into());
            (format!("asset({}", string(id)), true)
        } else if def.is_some() {
            let function = script_name(&node.ty);
            match first {
                Some(first) => (format!("{}.{function}(", wire(&node.inputs[first])), false),
                None => {
                    w.imports.insert(function.clone());
                    (format!("{function}("), false)
                }
            }
        } else {
            w.imports.insert("node".into());
            (format!("node({}", string(&node.ty)), true)
        };
        let mut line = format!("export const {variable} = {call}");
        if !entries.is_empty() {
            if leading {
                line.push_str(", ");
            }
            let lead = line.len();
            line.push_str(&object(&entries, lead + 1, ""));
        }
        line.push(')');
        if variable != name {
            let _ = write!(line, ".as({})", string(name));
        }
        if !node.note.is_empty() {
            let note = format!(".note({})", string(&node.note));
            let last = line.rsplit('\n').next().map_or(0, str::len);
            let _ = write!(line, "{}{note}", if last + note.len() > WIDTH { "\n  " } else { "" });
        }
        if let Some([x, y]) = node.ui {
            let _ = write!(line, ".ui({}, {})", json(&x), json(&y));
        }
        let _ = writeln!(body, "{line}\n");
    }

    let kind = match graph.kind {
        GraphKind::Graph => "graph",
        GraphKind::Asset => "asset",
        GraphKind::Place => "place",
    };
    w.imports.insert(kind.into());
    let mut entries = Vec::new();
    // Through text, so 32-bit numbers keep their short form (0.1, not 0.10000000149).
    let value = |text: String| serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default();
    let mut meta = value(serde_json::to_string(&graph.meta).unwrap_or_default());
    let blank = value(serde_json::to_string(&wurld_graph::Meta::default()).unwrap_or_default());
    // A preview camera says only what differs from the default camera.
    let camera = value(serde_json::to_string(&wurld_core::Camera::default()).unwrap_or_default());
    if let Some(preview) = meta.pointer_mut("/preview/camera").and_then(|c| c.as_object_mut()) {
        preview.retain(|field, value| field == "name" || camera.get(field) != Some(value));
    }
    for field in [
        "id",
        "name",
        "category",
        "tags",
        "licence",
        "author",
        "source",
        "description",
        "preview",
        "bounds",
    ] {
        if meta.get(field).is_some() && meta.get(field) != blank.get(field) {
            entries.push((field.to_owned(), json(&meta[field])));
        }
    }
    let mut head = String::new();
    if !graph.params.is_empty() {
        w.imports.insert("params".into());
        let specs: Vec<(String, String)> = graph
            .params
            .iter()
            .map(|p| (key(&p.name), param_spec(&mut w, p)))
            .collect();
        let _ = writeln!(head, "const p = params({})\n", object(&specs, WIDTH, ""));
        entries.push(("params".to_owned(), "p".to_owned()));
    }
    if !graph.inputs.is_empty() {
        let inputs: Vec<(String, String)> = graph
            .inputs
            .iter()
            .map(|i| {
                let mut entry = vec![("type".to_owned(), json(&i.ty))];
                if !i.doc.is_empty() {
                    entry.push(("doc".to_owned(), string(&i.doc)));
                }
                (key(&i.name), object(&entry, 0, "    "))
            })
            .collect();
        entries.push(("inputs".to_owned(), object(&inputs, 20, "  ")));
    }
    if let Some(output) = variables.get(graph.output.as_str()) {
        entries.push(("output".to_owned(), output.clone()));
    }
    if let Some(display) = graph.display.as_deref().and_then(|d| variables.get(d)) {
        entries.push(("display".to_owned(), display.clone()));
    }
    if let Some(place) = &graph.place {
        entries.push(("stories".to_owned(), json(&place.stories)));
        if let Some(survey) = &place.survey {
            entries.push(("survey".to_owned(), string(survey)));
        }
    }
    let imports: Vec<String> = w.imports.iter().cloned().collect();
    let mut import = format!("import {{ {} }} from \"wurld\"", imports.join(", "));
    if import.len() > WIDTH {
        import = format!("import {{\n  {},\n}} from \"wurld\"", imports.join(",\n  "));
    }
    let title = if graph.meta.name.is_empty() {
        &graph.meta.id
    } else {
        &graph.meta.name
    };
    let mut out = String::new();
    if !title.is_empty() {
        let _ = writeln!(out, "// {title}");
    }
    let _ = write!(
        out,
        "{import}\n\n{head}{body}export default {kind}({})\n",
        object(&entries, WIDTH, "")
    );
    out
}
