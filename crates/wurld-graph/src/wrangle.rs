//! Running per-element code over attributes.

use crate::expr::{ExprValue, Program};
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
    fn new(ty: AttribType, name: &str) -> Result<Self, String> {
        Ok(match ty {
            AttribType::F32 => Output::F32(Vec::new()),
            AttribType::I32 => Output::I32(Vec::new()),
            AttribType::Vec2 => Output::Vec2(Vec::new()),
            AttribType::Vec3 => Output::Vec3(Vec::new()),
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

        let mut outputs: Vec<Option<Output>> = self.slots.iter().map(|_| None).collect();
        let mut values = vec![ExprValue::Num(0.0); self.slots.len()];
        for i in 0..len {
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
                let value = statement.eval(&values).map_err(|e| format!("element {i}: {e}"))?;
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
            for (s, slot) in self.slots.iter().enumerate() {
                if !(slot.is_attr && slot.written) {
                    continue;
                }
                if outputs[s].is_none() {
                    let ty = match (&inputs[s], slot.hint, &values[s]) {
                        (Some(column), _, _) => column.ty(),
                        (None, Some(hint), _) => hint,
                        (None, None, ExprValue::Num(_)) => AttribType::F32,
                        (None, None, ExprValue::Vec3(_)) => AttribType::Vec3,
                        (None, None, ExprValue::Str(_)) => AttribType::Str,
                    };
                    outputs[s] = Some(Output::new(ty, &slot.name)?);
                }
                let output = outputs[s].as_mut().expect("the output was just created");
                output
                    .push(&values[s], &slot.name)
                    .map_err(|e| format!("element {i}: {e}"))?;
            }
        }
        for (slot, output) in self.slots.iter().zip(outputs) {
            if let Some(output) = output {
                attribs
                    .insert(&slot.name, output.into_column())
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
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
}
