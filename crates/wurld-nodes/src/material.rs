//! Making materials and assigning them to geometry.

use std::sync::Arc;
use wurld_core::material::PatternLayer;
use wurld_core::{AttribClass, Material, NoiseSpec, Pattern, PatternSpace, Vec3, names};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "material",
            "material",
            "A principled surface, optionally with a procedural pattern so no texture files are needed.",
        )
        .output(ValueType::Material)
        .param(ParamDef::string("name", "material").doc("Unique name. Prefix it with the asset, as in `pine/bark`."))
        .param(ParamDef::color("base_color", [0.8; 3]).doc("Linear colour of the surface."))
        .param(
            ParamDef::float("roughness", 0.5)
                .range(0.0, 1.0)
                .doc("0 is a mirror, 1 is matt."),
        )
        .param(
            ParamDef::float("metallic", 0.0)
                .range(0.0, 1.0)
                .doc("1 for bare metal."),
        )
        .param(
            ParamDef::float("transmission", 0.0)
                .range(0.0, 1.0)
                .doc("Fraction of light refracted through, for glass and water."),
        )
        .param(ParamDef::float("ior", 1.45).range(1.0, 2.5).doc("Index of refraction."))
        .param(ParamDef::color("emission", [0.0; 3]).doc("Emitted light, before `emission_strength`."))
        .param(
            ParamDef::float("emission_strength", 1.0)
                .range(0.0, 100.0)
                .doc("Multiplies `emission`."),
        )
        .param(
            ParamDef::float("subsurface", 0.0)
                .range(0.0, 1.0)
                .doc("Light passing through thin surfaces such as leaves."),
        )
        .param(
            ParamDef::float("alpha", 1.0)
                .range(0.0, 1.0)
                .doc("Coverage; below 1 the surface is cut out."),
        )
        .param(ParamDef::bool("double_sided", false).doc("Shade back faces like front faces."))
        .param(
            ParamDef::choice("pattern", &["none", "noise", "bricks", "wood", "grain", "checker"])
                .doc("Procedural mask that blends in the pattern values."),
        )
        .param(
            ParamDef::choice("pattern_space", &["object", "world"])
                .doc("`object` follows each instance; `world` runs across neighbours."),
        )
        .param(
            ParamDef::float("pattern_scale", 0.2)
                .range(0.001, 10.0)
                .doc("Feature size in metres: a noise cell, a brick's length, a ring, a square."),
        )
        .param(ParamDef::color("pattern_color", [0.2; 3]).doc("Colour where the mask is 1."))
        .param(
            ParamDef::float("pattern_roughness", 0.8)
                .range(0.0, 1.0)
                .doc("Roughness where the mask is 1."),
        )
        .param(
            ParamDef::float("pattern_bump", 0.0)
                .range(-0.05, 0.05)
                .doc("Height of the mask in metres, for bump shading."),
        )
        .param(ParamDef::int("pattern_seed", 0).doc("Changes noise, wood and grain."))
        .cook(|c| {
            let (scale, seed) = (c.f32("pattern_scale").max(1e-4), c.i32("pattern_seed") as u32);
            let pattern = match c.str("pattern") {
                "noise" => Some(Pattern::Noise {
                    noise: NoiseSpec {
                        seed,
                        frequency: 1.0 / scale,
                        octaves: 4,
                        ..Default::default()
                    },
                }),
                "bricks" => Some(Pattern::Bricks {
                    size: Vec3::new(1.0, 0.33, 0.48) * scale,
                    mortar: 0.045 * scale,
                }),
                "wood" => Some(Pattern::Wood {
                    ring: scale,
                    wobble: 0.6,
                    seed,
                }),
                "grain" => Some(Pattern::Grain {
                    scale,
                    stretch: 12.0,
                    seed,
                }),
                "checker" => Some(Pattern::Checker { size: scale }),
                _ => None,
            };
            let material = Material {
                name: c.str("name").to_owned(),
                base_color: c.vec3("base_color"),
                roughness: c.f32("roughness"),
                metallic: c.f32("metallic"),
                transmission: c.f32("transmission"),
                ior: c.f32("ior"),
                emission: c.vec3("emission") * c.f32("emission_strength"),
                subsurface: c.f32("subsurface"),
                alpha: c.f32("alpha"),
                double_sided: c.bool("double_sided"),
                pattern: pattern.map(|pattern| PatternLayer {
                    pattern,
                    space: if c.str("pattern_space") == "world" {
                        PatternSpace::World
                    } else {
                        PatternSpace::Object
                    },
                    color: c.vec3("pattern_color"),
                    roughness: c.f32("pattern_roughness"),
                    bump: c.f32("pattern_bump"),
                }),
                ..Default::default()
            };
            if material.name.is_empty() {
                return Err("a material needs a name".into());
            }
            Ok(material.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "material_assign",
            "material",
            "Gives primitives a material. The material travels with the geometry.",
        )
        .input("in", ValueType::Geometry)
        .input("material", ValueType::Material)
        .param(ParamDef::string("group", "").doc("Primitive group to assign to. Empty assigns to every primitive."))
        .cook(|c| {
            let mut geo = (*c.geometry("in")?).clone();
            let material = c.get::<Arc<Material>>("material")?;
            let name = material.name.clone();
            if geo.materials.get(&name).is_some_and(|existing| *existing != material) {
                return Err(format!("the geometry already has a different material named `{name}`").into());
            }
            match c.str("group") {
                "" => geo.prims_mut().set_constant_str(names::MATERIAL, &name),
                group => {
                    let members = geo
                        .group(AttribClass::Prim, group)
                        .ok_or_else(|| format!("there is no primitive group `{group}`"))?
                        .to_vec();
                    let old = geo.prims().strings(names::MATERIAL).cloned();
                    let assigned = members.iter().enumerate().map(|(i, &m)| {
                        if m != 0 {
                            name.as_str()
                        } else {
                            old.as_ref().map_or("", |o| o.get(i))
                        }
                    });
                    let column = assigned.collect::<wurld_core::StrColumn>().into_column();
                    geo.prims_mut().insert(names::MATERIAL, column)?;
                }
            }
            geo.materials.insert(name, material);
            Ok(geo.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use crate::testing::{cook, cook_error, cook_geometry};
    use wurld_core::{Pattern, Vec3};
    use wurld_graph::Value;

    #[test]
    fn material_from_parameters() {
        let Value::Material(m) = cook(
            r#"{ "out": { "type": "material", "params": { "name": "wall/brick", "base_color": [0.5, 0.2, 0.1], "emission": [1, 1, 1],
                 "emission_strength": 3, "pattern": "bricks", "pattern_scale": 0.23, "pattern_bump": -0.004 } } }"#,
        ) else {
            panic!()
        };
        assert_eq!(
            (m.name.as_str(), m.base_color, m.emission),
            ("wall/brick", Vec3::new(0.5, 0.2, 0.1), Vec3::splat(3.0))
        );
        let layer = m.pattern.unwrap();
        assert!(matches!(layer.pattern, Pattern::Bricks { size, .. } if size.x == 0.23));
        assert_eq!(layer.bump, -0.004);
        assert!(cook_error(r#"{ "out": { "type": "material", "params": { "name": "" } } }"#).contains("needs a name"));
    }

    #[test]
    fn assignment_travels_with_the_geometry() {
        let graph = |group: &str| {
            format!(
                r#"{{ "box": {{ "type": "box" }},
                "grouped": {{ "type": "wrangle", "inputs": {{ "in": "box" }}, "params": {{ "class": "prim", "code": "i@group:top = @elemnum == 3;" }} }},
                "stone": {{ "type": "material", "params": {{ "name": "stone" }} }},
                "gold": {{ "type": "material", "params": {{ "name": "gold", "metallic": 1 }} }},
                "all": {{ "type": "material_assign", "inputs": {{ "in": "grouped", "material": "stone" }} }},
                "out": {{ "type": "material_assign", "inputs": {{ "in": "all", "material": "gold" }}, "params": {{ "group": "{group}" }} }} }}"#
            )
        };
        let geo = cook_geometry(&graph("top"));
        let names: Vec<&str> = geo.prims().strings("material").unwrap().iter().collect();
        assert_eq!(names, ["stone", "stone", "stone", "gold", "stone", "stone"]);
        assert_eq!(geo.materials["gold"].metallic, 1.0);
        assert_eq!(geo.materials.len(), 2);
        assert_eq!(geo.tri_mesh().materials, ["", "stone", "gold"]);
        assert!(cook_error(&graph("lid")).contains("there is no primitive group `lid`"));
    }
}
