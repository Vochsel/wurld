//! Making materials and assigning them to geometry.

use std::sync::Arc;
use wurld_core::material::PatternLayer;
use wurld_core::{AttribClass, Geometry, Material, NoiseSpec, Pattern, PatternSpace, TilePlane, Vec3, names};
use wurld_graph::{Cook, CookError, NodeDef, ParamDef, Registry, ValueType};

pub fn register(registry: &mut Registry) {
    registry.add(
        surface_params(
            NodeDef::new(
                "material",
                "material",
                "A principled surface, optionally with a procedural pattern so no texture files are needed.",
            )
            .output(ValueType::Material),
        )
        .cook(|c| Ok(material_from(c)?.into())),
    );
    registry.add(
        surface_params(
            NodeDef::new(
                "surface",
                "material",
                "Makes a material and gives it to the geometry in one step: `material` and `material_assign` together.",
            )
            .input("in", ValueType::Geometry),
        )
        .param(ParamDef::string("group", "").doc("Primitive group to assign to. Empty assigns to every primitive."))
        .cook(|c| {
            let material = Arc::new(material_from(c)?);
            let geo = c.geometry("in")?;
            Ok(assign(&geo, material, c.str("group"))?.into())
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
            let material = c.get::<Arc<Material>>("material")?;
            let geo = c.geometry("in")?;
            Ok(assign(&geo, material, c.str("group"))?.into())
        }),
    );
}

/// The parameters shared by `material` and `surface`.
fn surface_params(def: NodeDef) -> NodeDef {
    def.param(ParamDef::string("name", "material").doc("Unique name. Prefix it with the asset, as in `pine/bark`. End it with `*` (`car/paint-*`) when parameters change the material: the `*` becomes a hash of the settings, so each variant gets its own name."))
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
        .param(ParamDef::float("sheen", 0.0).range(0.0, 1.0).doc("Light caught by fibres at grazing angles, for cloth or turf."))
        .param(ParamDef::float("sheen_roughness", 0.5).range(0.0, 1.0).doc("Width of the sheen lobe. Greater values spread the light across the surface."))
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
            ParamDef::choice(
                "pattern",
                &[
                    "none", "noise", "bricks", "wood", "grain", "checker", "stripes", "boards", "tiles",
                ],
            )
            .doc("Procedural mask that blends in the pattern values."),
        )
        .param(
            ParamDef::choice("pattern_space", &["object", "world"])
                .doc("`object` follows each instance; `world` runs across neighbours."),
        )
        .param(ParamDef::float("pattern_scale", 0.2).range(0.001, 10.0).doc(
            "Feature size in metres: a noise cell, a brick's length, a ring, a square, a stripe and its gap, a board.",
        ))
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
        .param(
            ParamDef::vec3("pattern_direction", [1.0, 0.0, 0.0])
                .doc("For `stripes` and `boards`: the direction the bands repeat along, so they run square to it."),
        )
        .param(
            ParamDef::choice("pattern_plane", &["xy", "zy", "xz", "zx"])
                .doc("For `tiles`: the plane they are laid in. `xy` and `zy` are walls along X and Z, `xz` and `zx` floors with courses along X and Z."),
        )
        .param(
            ParamDef::float("pattern_aspect", 3.0)
                .range(0.2, 60.0)
                .doc("For `tiles`: length of a unit over its height (`pattern_scale`). 3 is a brick, 1 a square tile, 30 a board."),
        )
        .param(
            ParamDef::float("pattern_gap", 0.01)
                .range(0.0, 0.1)
                .doc("For `tiles`: width of the joints in metres. The mask is 1 there."),
        )
        .param(
            ParamDef::float("pattern_bond", 0.5)
                .range(0.0, 1.0)
                .doc("For `tiles`: how far each course is shifted along, as a fraction of a unit. 0 stacks them."),
        )
        .param(
            ParamDef::float("pattern_variation", 0.3)
                .range(0.0, 1.0)
                .doc("For `tiles`: how far each unit's own tone may move towards the pattern colour."),
        )
}

fn material_from(c: &Cook) -> Result<Material, CookError> {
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
        "stripes" => Some(Pattern::Stripes {
            direction: c.vec3("pattern_direction"),
            width: scale,
            duty: 0.5,
        }),
        // Boards: wide bands with a narrow groove between them.
        "boards" => Some(Pattern::Stripes {
            direction: c.vec3("pattern_direction"),
            width: scale,
            duty: 0.06,
        }),
        "tiles" => Some(Pattern::Tiles {
            plane: match c.str("pattern_plane") {
                "zy" => TilePlane::Zy,
                "xz" => TilePlane::Xz,
                "zx" => TilePlane::Zx,
                _ => TilePlane::Xy,
            },
            size: wurld_core::Vec2::new(scale * c.f32("pattern_aspect"), scale),
            gap: c.f32("pattern_gap"),
            bond: c.f32("pattern_bond"),
            variation: c.f32("pattern_variation"),
            seed,
        }),
        _ => None,
    };
    let material = Material {
        name: c.str("name").to_owned(),
        base_color: c.vec3("base_color"),
        roughness: c.f32("roughness"),
        metallic: c.f32("metallic"),
        transmission: c.f32("transmission"),
        ior: c.f32("ior"),
        sheen: c.f32("sheen"),
        sheen_roughness: c.f32("sheen_roughness"),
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
    // A trailing `*` stands for a hash of the settings.
    if let Some(stem) = material.name.strip_suffix('*') {
        let stem = stem.to_owned();
        let hashed = crate::util::kit::named_by_content("", "", material);
        let hash = hashed.name.trim_start_matches("/-").to_owned();
        return Ok(Material {
            name: format!("{stem}{hash}"),
            ..hashed
        });
    }
    Ok(material)
}

/// A copy of the geometry with the material on a primitive group, or on everything.
fn assign(geo: &Geometry, material: Arc<Material>, group: &str) -> Result<Geometry, CookError> {
    let mut geo = geo.clone();
    let name = material.name.clone();
    if geo.materials.get(&name).is_some_and(|existing| *existing != material) {
        return Err(format!("the geometry already has a different material named `{name}`").into());
    }
    match group {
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
    Ok(geo)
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
    fn sheen_is_opt_in_and_matches_the_core_defaults() {
        let Value::Material(m) = cook(r#"{ "out": { "type": "material" } }"#) else {
            panic!()
        };
        let default = wurld_core::Material::default();
        assert_eq!((m.sheen, m.sheen_roughness), (default.sheen, default.sheen_roughness));
        let geo = cook_geometry(
            r#"{ "in": { "type": "box" }, "out": { "type": "surface", "inputs": { "in": "in" },
            "params": { "name": "cloth", "sheen": 0.16, "sheen_roughness": 0.72 } } }"#,
        );
        let m = &geo.materials["cloth"];
        assert_eq!((m.sheen, m.sheen_roughness), (0.16, 0.72));
    }

    #[test]
    fn a_starred_name_is_hashed_from_the_settings() {
        let name = |color: &str| {
            let geo = cook_geometry(&format!(
                r#"{{ "box": {{ "type": "box" }},
                      "out": {{ "type": "surface", "inputs": {{ "in": "box" }}, "params": {{ "name": "car/paint-*", "base_color": {color} }} }} }}"#
            ));
            geo.materials.keys().next().unwrap().clone()
        };
        let (red, blue) = (name("[1, 0, 0]"), name("[0, 0, 1]"));
        assert!(
            red.starts_with("car/paint-") && red.len() == "car/paint-".len() + 6,
            "{red}"
        );
        assert_ne!(red, blue, "different settings, different names");
        assert_eq!(red, name("[1, 0, 0]"), "the same settings, the same name");
    }

    #[test]
    fn surface_makes_and_assigns_in_one_step() {
        let geo = cook_geometry(
            r#"{ "box": { "type": "box" },
                 "top": { "type": "group", "inputs": { "in": "box" }, "params": { "name": "top", "facing": [0, 1, 0] } },
                 "body": { "type": "surface", "inputs": { "in": "top" }, "params": { "name": "crate/wood", "pattern": "boards", "pattern_scale": 0.1, "pattern_direction": [0, 1, 0] } },
                 "out": { "type": "surface", "inputs": { "in": "body" }, "params": { "name": "crate/lid", "group": "top", "pattern": "stripes" } } }"#,
        );
        let names: Vec<&str> = geo.prims().strings("material").unwrap().iter().collect();
        assert_eq!(names.iter().filter(|n| **n == "crate/lid").count(), 1);
        assert_eq!(names.iter().filter(|n| **n == "crate/wood").count(), 5);
        let boards = geo.materials["crate/wood"].pattern.unwrap().pattern;
        assert!(matches!(boards, Pattern::Stripes { direction, duty, .. } if direction == Vec3::Y && duty < 0.1));
        assert!(
            matches!(geo.materials["crate/lid"].pattern.unwrap().pattern, Pattern::Stripes { duty, .. } if duty == 0.5)
        );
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
