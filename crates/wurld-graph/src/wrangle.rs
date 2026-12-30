//! Running per-element code over attributes.

use crate::expr::{ExprValue, Program, numeric::Plan};
use wurld_core::{AttribSet, AttribType, Column, StrColumn, Vec2, Vec3};

/// The values a program writes to one attribute, in the attribute's type.
enum Output {
    F32(Vec<f32>),
    I32(Vec<i32>),
    Vec2(Vec<Vec2>),
    Vec3(Vec<Vec3>),
    Str(StrColumn),
}

impl Output {
    fn new(ty: AttribType, name: &str, count: usize) -> Result<Self, String> {
        Ok(match ty {
            AttribType::F32 => Output::F32(Vec::with_capacity(count)),
            AttribType::I32 => Output::I32(Vec::with_capacity(count)),
            AttribType::Vec2 => Output::Vec2(Vec::with_capacity(count)),
            AttribType::Vec3 => Output::Vec3(Vec::with_capacity(count)),
            AttribType::Str => Output::Str(StrColumn::default()),
            AttribType::Vec4 => return Err(format!("@{name} is vec4, which code cannot write yet")),
        })
    }

    fn push(&mut self, value: &ExprValue, name: &str) -> Result<(), String> {
        let vec3 = |v: &[f64; 3]| Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32);
        match (self, value) {
            (Output::F32(out), ExprValue::Num(n)) => out.push(*n as f32),
            (Output::I32(out), ExprValue::Num(n)) => out.push(n.round() as i32),
            (Output::Vec2(out), ExprValue::Num(n)) => out.push(Vec2::splat(*n as f32)),
            (Output::Vec2(out), ExprValue::Vec3(v)) => out.push(vec3(v).truncate()),
            (Output::Vec3(out), ExprValue::Num(n)) => out.push(Vec3::splat(*n as f32)),
            (Output::Vec3(out), ExprValue::Vec3(v)) => out.push(vec3(v)),
            (Output::Str(out), ExprValue::Str(s)) => out.push(s),
            (_, value) => return Err(format!("cannot store a {} in @{name}", value.type_name())),
        }
        Ok(())
    }

    #[cfg(feature = "parallel")]
    fn ty(&self) -> AttribType {
        match self {
            Output::F32(_) => AttribType::F32,
            Output::I32(_) => AttribType::I32,
            Output::Vec2(_) => AttribType::Vec2,
            Output::Vec3(_) => AttribType::Vec3,
            Output::Str(_) => AttribType::Str,
        }
    }

    /// Adds the values of a later run of elements. Both hold the same type.
    #[cfg(feature = "parallel")]
    fn append(&mut self, later: Output) {
        match (self, later) {
            (Output::F32(out), Output::F32(more)) => out.extend(more),
            (Output::I32(out), Output::I32(more)) => out.extend(more),
            (Output::Vec2(out), Output::Vec2(more)) => out.extend(more),
            (Output::Vec3(out), Output::Vec3(more)) => out.extend(more),
            (Output::Str(out), Output::Str(more)) => {
                for value in more.iter() {
                    out.push(value);
                }
            }
            _ => unreachable!("every run of elements is given the types of the first"),
        }
    }

    fn into_column(self) -> Column {
        match self {
            Output::F32(v) => v.into(),
            Output::I32(v) => v.into(),
            Output::Vec2(v) => v.into(),
            Output::Vec3(v) => v.into(),
            Output::Str(v) => v.into_column(),
        }
    }
}

/// Elements per piece of a parallel run. Fixed, so results never depend on
/// how many threads there are.
#[cfg(feature = "parallel")]
const PIECE: usize = 8192;

fn read(column: &Column, i: usize) -> ExprValue {
    match column {
        Column::F32(v) => ExprValue::Num(v[i] as f64),
        Column::I32(v) => ExprValue::Num(v[i] as f64),
        Column::Vec2(v) => ExprValue::Vec3([v[i].x as f64, v[i].y as f64, 0.0]),
        Column::Vec3(v) => ExprValue::Vec3([v[i].x as f64, v[i].y as f64, v[i].z as f64]),
        Column::Str(v) => ExprValue::Str(v.get(i).into()),
        Column::Vec4(_) => unreachable!("vec4 columns are rejected before the loop"),
    }
}

impl Program {
    /// Runs the code once per element. `@name` reads and writes attributes;
    /// `@elemnum` (or `@ptnum`) is the element index and `@numelem` the count.
    /// A new attribute takes its type from the `f@`, `i@`, `v@` or `s@`
    /// prefix, or else from the first value assigned to it.
    pub fn run(&self, attribs: &mut AttribSet) -> Result<(), String> {
        let len = attribs.len();
        let mut inputs: Vec<Option<Column>> = Vec::new();
        for slot in &self.slots {
            let column = attribs.column(&slot.name).filter(|_| slot.is_attr).cloned();
            let builtin = matches!(slot.name.as_str(), "elemnum" | "ptnum" | "numelem");
            if slot.is_attr && builtin && slot.written {
                return Err(format!("@{} is read-only", slot.name));
            }
            if slot.is_attr && column.is_none() && !builtin && !slot.written {
                let known: Vec<&str> = attribs.names().collect();
                return Err(format!(
                    "there is no attribute @{}; these exist: {}",
                    slot.name,
                    known.join(", ")
                ));
            }
            if matches!(column, Some(Column::Vec4(_))) {
                return Err(format!("@{} is vec4, which code cannot read yet", slot.name));
            }
            inputs.push(column);
        }

        // Elements do not see each other, so with the `parallel` feature long
        // columns are run in fixed pieces on several threads and joined in
        // order. The first piece runs alone: it settles the type of every new
        // attribute, as the first element does in a plain run. The pieces do
        // not depend on the number of threads, so neither does the result.
        #[cfg(feature = "parallel")]
        let outputs = if len >= 2 * PIECE {
            use rayon::prelude::*;
            let mut outputs = self.run_range(&inputs, 0..PIECE, len, &[])?;
            let types: Vec<Option<AttribType>> = outputs.iter().map(|o| o.as_ref().map(Output::ty)).collect();
            let pieces: Vec<Result<Vec<Option<Output>>, String>> = (1..len.div_ceil(PIECE))
                .into_par_iter()
                .map(|k| self.run_range(&inputs, k * PIECE..((k + 1) * PIECE).min(len), len, &types))
                .collect();
            for piece in pieces {
                for (output, more) in outputs.iter_mut().zip(piece?) {
                    if let (Some(output), Some(more)) = (output, more) {
                        output.append(more);
                    }
                }
            }
            outputs
        } else {
            self.run_range(&inputs, 0..len, len, &[])?
        };
        #[cfg(not(feature = "parallel"))]
        let outputs = self.run_range(&inputs, 0..len, len, &[])?;
        for (slot, output) in self.slots.iter().zip(outputs) {
            if let Some(output) = output {
                attribs
                    .insert(&slot.name, output.into_column())
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    /// Runs the code on a run of elements and returns what it wrote, one
    /// output per slot. `types` gives the type of each new attribute where an
    /// earlier run settled it; otherwise the first element here decides.
    fn run_range(
        &self,
        inputs: &[Option<Column>],
        range: std::ops::Range<usize>,
        len: usize,
        types: &[Option<AttribType>],
    ) -> Result<Vec<Option<Output>>, String> {
        let mut outputs: Vec<Option<Output>> = self.slots.iter().map(|_| None).collect();
        let mut values = vec![ExprValue::Num(0.0); self.slots.len()];
        let count = range.len();
        let writers: Vec<_> = self
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.is_attr && s.written)
            .collect();
        let mut plan = if count >= 128 {
            Plan::new(self, inputs, len)
        } else {
            None
        };
        let mut evaluate = |i: usize, values: &mut [ExprValue]| -> Result<(), String> {
            if let Some(plan) = &mut plan {
                plan.run(i, inputs);
                for &(s, _) in &writers {
                    values[s] = plan.output(s);
                }
                return Ok(());
            }
            for (s, slot) in self.slots.iter().enumerate() {
                values[s] = match (&inputs[s], slot.name.as_str()) {
                    (Some(column), _) => read(column, i),
                    (None, "elemnum" | "ptnum") if slot.is_attr => ExprValue::Num(i as f64),
                    (None, "numelem") if slot.is_attr => ExprValue::Num(len as f64),
                    (None, _) if slot.hint == Some(AttribType::Vec3) => ExprValue::Vec3([0.0; 3]),
                    (None, _) if slot.hint == Some(AttribType::Str) => ExprValue::Str("".into()),
                    (None, _) => ExprValue::Num(0.0),
                };
            }
            for statement in &self.statements {
                let value = statement.eval(values).map_err(|e| format!("element {i}: {e}"))?;
                let target = &mut values[statement.slot];
                match (statement.component, value) {
                    (None, value) => *target = value,
                    (Some(c), ExprValue::Num(n)) => {
                        // Assigning a component of a new attribute makes it a vector.
                        if matches!(target, ExprValue::Num(_)) && inputs[statement.slot].is_none() {
                            *target = ExprValue::Vec3([0.0; 3]);
                        }
                        match target {
                            ExprValue::Vec3(v) => v[c] = n,
                            other => {
                                return Err(format!(
                                    "`{}` is a {}, which has no components",
                                    self.slots[statement.slot].name,
                                    other.type_name()
                                ));
                            }
                        }
                    }
                    (Some(_), value) => {
                        return Err(format!("a component needs a number, found a {}", value.type_name()));
                    }
                }
            }
            Ok(())
        };
        for i in range {
            evaluate(i, &mut values)?;
            for &(s, slot) in &writers {
                if outputs[s].is_none() {
                    let ty = match (types.get(s).copied().flatten(), &inputs[s], slot.hint, &values[s]) {
                        (Some(settled), _, _, _) => settled,
                        (None, Some(column), _, _) => column.ty(),
                        (None, None, Some(hint), _) => hint,
                        (None, None, None, ExprValue::Num(_)) => AttribType::F32,
                        (None, None, None, ExprValue::Vec3(_)) => AttribType::Vec3,
                        (None, None, None, ExprValue::Str(_)) => AttribType::Str,
                    };
                    outputs[s] = Some(Output::new(ty, &slot.name, count)?);
                }
                let output = outputs[s].as_mut().expect("the output was just created");
                output
                    .push(&values[s], &slot.name)
                    .map_err(|e| format!("element {i}: {e}"))?;
            }
        }
        Ok(outputs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points() -> AttribSet {
        let mut attribs = AttribSet::with_len(3);
        attribs
            .set("P", vec![Vec3::ZERO, Vec3::X, Vec3::new(2.0, 5.0, 0.0)])
            .unwrap();
        attribs.set("id", vec![7, 8, 9]).unwrap();
        attribs
    }

    #[test]
    fn reads_and_writes_attributes() {
        let mut attribs = points();
        let code = "lift = @P.x * 10; @P.y += lift; @Cd.x = @elemnum / @numelem; i@rank = @id * 1.4; \
                    @id = @id + 1; s@kind = @P.x > 0.5 ? 'far' : 'near'; @pscale = 2;";
        Program::parse(code).unwrap().run(&mut attribs).unwrap();
        assert_eq!(attribs.get::<Vec3>("P").unwrap()[2], Vec3::new(2.0, 25.0, 0.0));
        assert_eq!(attribs.get::<Vec3>("Cd").unwrap()[1], Vec3::new(1.0 / 3.0, 0.0, 0.0));
        assert_eq!(attribs.get::<i32>("rank").unwrap(), [10, 11, 13]);
        assert_eq!(attribs.get::<i32>("id").unwrap(), [8, 9, 10]);
        assert_eq!(
            attribs.strings("kind").unwrap().iter().collect::<Vec<_>>(),
            ["near", "far", "far"]
        );
        assert_eq!(attribs.get::<f32>("pscale").unwrap(), [2.0; 3]);
        assert!(!attribs.has("lift"), "locals are not attributes");
        attribs.validate().unwrap();
    }

    #[test]
    fn errors_name_the_attribute_and_element() {
        let run = |code: &str| Program::parse(code).unwrap().run(&mut points()).unwrap_err();
        assert_eq!(run("@P.y = @heat"), "there is no attribute @heat; these exist: P, id");
        assert_eq!(run("@id = 'seven'"), "element 0: cannot store a string in @id");
        assert_eq!(run("@id.x = 1"), "`id` is a number, which has no components");
        assert_eq!(run("@elemnum = 1"), "@elemnum is read-only");
        assert_eq!(
            run("@P = sqrt('x')"),
            "element 0: sqrt(): expected a number or vector, found a string"
        );
    }

    #[test]
    fn numeric_rows_match_interpreted_rows_bit_for_bit() {
        let len = 257;
        let mut points = AttribSet::with_len(len);
        let positions: Vec<_> = (0..len)
            .map(|i| Vec3::new(i as f32 * -0.125, (i % 13) as f32 - 6.0, (i % 3) as f32))
            .collect();
        points.set("P", positions).unwrap();
        points.set("uv", vec![Vec2::new(0.123, -0.0); len]).unwrap();
        points.set("id", (0..len as i32).collect::<Vec<_>>()).unwrap();
        points.set("weight", vec![0.7f32; len]).unwrap();
        let mut program = Program::parse(
            "p = @P; d = length(vec3(p.x + 4, 0, p.z - 1)); j = @id % 3;
             hit = d < 6 || (j != 0 && abs(p.y) <= 3);
             k = smoothstep(5, -2, d) + max(0, min(@weight, noise(p)));
             h = hit ? (j ? fbm(p * $F, 2) : k) : clamp(sin(d) + cos(p.x), 0, 1);
             c = lerp(0.12, vec3(k, h, 0.91), h); c = j >= 1 ? c : c * k;
             @Cd = c; @P.y += @Cd.y; @uv = @uv + p * 0.2; @mask = !hit;
             @a.z = @ptnum / @numelem; i@v = (@elemnum > 71) + (j == 0);
             @neg = -@uv.x; @cut = (d - h) ^ 2;",
        )
        .unwrap();
        program.bind(&mut |_| Ok(ExprValue::Num(0.21))).unwrap();
        let inputs: Vec<_> = program.slots.iter().map(|s| points.column(&s.name).cloned()).collect();
        assert!(Plan::new(&program, &inputs, len).is_some());
        let batch = program.run_range(&inputs, 0..len, len, &[]).unwrap();
        for i in 0..len {
            // One-row runs always use the original evaluator. Give each
            // row the true index and column length, including built-ins.
            let single = program.run_range(&inputs, i..i + 1, len, &[]).unwrap();
            for (batch, row) in batch.iter().zip(&single) {
                match (batch, row) {
                    (None, None) => {}
                    (Some(Output::I32(a)), Some(Output::I32(b))) => assert_eq!(a[i], b[0]),
                    (Some(Output::F32(a)), Some(Output::F32(b))) => assert_eq!(a[i].to_bits(), b[0].to_bits()),
                    (Some(Output::Vec2(a)), Some(Output::Vec2(b))) => {
                        assert_eq!(a[i].to_array().map(f32::to_bits), b[0].to_array().map(f32::to_bits));
                    }
                    (Some(Output::Vec3(a)), Some(Output::Vec3(b))) => {
                        assert_eq!(a[i].to_array().map(f32::to_bits), b[0].to_array().map(f32::to_bits));
                    }
                    _ => panic!("different output types at row {i}"),
                }
            }
        }
    }

    #[test]
    fn a_dynamic_branch_keeps_its_original_short_circuit_and_diagnostic() {
        let mut points = AttribSet::with_len(200);
        let run = |code: &str, points: &mut AttribSet| Program::parse(code).unwrap().run(points);
        run("@ok = 1 || sqrt('unused');", &mut points).unwrap();
        let error = run("@test = @ptnum < 137 ? 1 : 'oops';", &mut points).unwrap_err();
        assert_eq!(error, "element 137: cannot store a string in @test");
        assert!(!points.has("test"));
    }
    #[test]
    fn long_columns_give_the_same_result_in_pieces() {
        // Longer than two pieces, so the `parallel` feature splits the run.
        let n = 40_000;
        let mut attribs = AttribSet::with_len(n);
        attribs
            .set(
                "P",
                (0..n)
                    .map(|i| Vec3::new(i as f32 * 0.1, 0.0, (i % 97) as f32))
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        let code = "h = noise(@P * 0.3); @P.y = h * 4; @Cd = vec3(h, rand(@elemnum), 1 - h); i@band = floor(@P.z / 10); \
                    s@kind = h > 0.5 ? 'high' : 'low'; @w = @elemnum / @numelem;";
        Program::parse(code).unwrap().run(&mut attribs).unwrap();
        let one = |i: usize| {
            let mut single = AttribSet::with_len(1);
            single
                .set("P", vec![Vec3::new(i as f32 * 0.1, 0.0, (i % 97) as f32)])
                .unwrap();
            Program::parse(
                &code
                    .replace("@elemnum", &i.to_string())
                    .replace("@numelem", &n.to_string()),
            )
            .unwrap()
            .run(&mut single)
            .unwrap();
            single
        };
        for i in [0, 1, 8191, 8192, 8193, 16_384, 39_999] {
            let single = one(i);
            assert_eq!(
                attribs.get::<Vec3>("P").unwrap()[i],
                single.get::<Vec3>("P").unwrap()[0],
                "P of {i}"
            );
            assert_eq!(
                attribs.get::<Vec3>("Cd").unwrap()[i],
                single.get::<Vec3>("Cd").unwrap()[0],
                "Cd of {i}"
            );
            assert_eq!(
                attribs.get::<i32>("band").unwrap()[i],
                single.get::<i32>("band").unwrap()[0]
            );
            assert_eq!(attribs.get::<f32>("w").unwrap()[i], single.get::<f32>("w").unwrap()[0]);
            assert_eq!(
                attribs.strings("kind").unwrap().get(i),
                single.strings("kind").unwrap().get(0)
            );
        }
        attribs.validate().unwrap();
        let error = Program::parse("@P.y = @elemnum > 30000 ? sqrt('x') : 1;")
            .unwrap()
            .run(&mut attribs)
            .unwrap_err();
        assert_eq!(
            error,
            "element 30001: sqrt(): expected a number or vector, found a string"
        );
    }
}
