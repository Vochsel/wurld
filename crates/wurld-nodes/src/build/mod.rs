//! Buildings and site structures: walls with openings, windows, doors,
//! roofs, stairs, railings, fences, masonry, arched stone bridges, facades
//! by split and repeat, and whole buildings.
//!
//! Everything is in metres, stands on y = 0 and faces +Z. Faces are flat
//! shaded with their own points, and each part is in a group (`wall`,
//! `trim`, `glass`, `door`, `roof`, ...) and has its own material, named
//! from the `materials` prefix and the material's content.

pub mod city;
mod facade;
pub mod fittings;
pub mod joinery;
pub mod lots;
mod parts;
mod site;
pub mod venue;

use crate::util::kit::Mesh;
use facade::{BALCONY_KINDS, BuildingSpec, FacadeSpec, GROUND_KINDS};
use parts::{Fitting, ROOF_FINISHES, ROOF_KINDS, RoofSpec, Style, WALL_FINISHES, paint, roof_material, wall_material};
use site::{BridgeSpec, FENCE_STYLES, FenceSpec, MasonrySpec, RAILING_STYLES, RailingSpec, StairSpec};
use std::sync::Arc;
use wurld_core::{Geometry, Mat4, Vec3};
use wurld_graph::{Cook, NodeDef, ParamDef, Registry, ValueType};

fn prefix_param(default: &str) -> ParamDef {
    ParamDef::string("materials", default)
        .doc("Prefix of the material names this node makes, such as the asset's name.")
}

/// The wall, trim and door parameters every walled node shares.
fn style_params(def: NodeDef, finish: usize) -> NodeDef {
    let mut finishes = WALL_FINISHES.to_vec();
    finishes.rotate_left(finish);
    def.param(
        ParamDef::choice("finish", &finishes)
            .doc("Wall finish: `render`, `brick`, `weatherboard`, `stone`, `concrete`, `timber` or `metal` sheet."),
    )
    .param(ParamDef::color("color", [0.82, 0.78, 0.7]).doc("Colour of the wall."))
    .param(ParamDef::color("trim_color", [0.92, 0.92, 0.9]).doc("Colour of frames, sills and trim."))
    .param(ParamDef::color("door_color", [0.2, 0.3, 0.4]).doc("Colour of door leaves."))
}

fn style(c: &Cook<'_>) -> Style {
    Style::new(
        c.str("materials"),
        c.str("finish"),
        c.vec3("color"),
        c.vec3("trim_color"),
        c.vec3("door_color"),
    )
}

fn roof_params(def: NodeDef) -> NodeDef {
    def.param(
        ParamDef::choice("roof", &ROOF_KINDS)
            .doc("Roof form: `gable`, `hip`, `skillion` (one slope) or `flat` with a parapet."),
    )
    .param(
        ParamDef::float("pitch", 28.0)
            .range(0.0, 65.0)
            .doc("Slope of the roof in degrees."),
    )
    .param(
        ParamDef::float("overhang", 0.45)
            .range(0.0, 2.0)
            .doc("How far the eaves reach past the walls, in metres."),
    )
    .param(
        ParamDef::choice("roof_finish", &ROOF_FINISHES)
            .doc("Roof covering: `corrugated` iron, `tiles`, `shingles`, `slate` or a flat `membrane`."),
    )
    .param(ParamDef::color("roof_color", [0.45, 0.47, 0.5]).doc("Colour of the roof covering."))
    .param(ParamDef::choice("ridge", &["auto", "x", "z"]).doc(
        "Which way the ridge runs: `auto` follows the longer side, `x` runs across the front, `z` from front to back.",
    ))
    .param(
        ParamDef::float("parapet", 0.6)
            .range(0.0, 3.0)
            .doc("Height of the wall around a flat roof, in metres."),
    )
}

fn roof_spec(c: &Cook<'_>, width: f32, depth: f32, infill: bool) -> RoofSpec {
    let kind = c.str("roof");
    let ridge_along_x = match c.str("ridge") {
        "x" => true,
        "z" => false,
        // The ridge runs along the longer side.
        _ => width >= depth,
    };
    RoofSpec {
        kind: kind.to_owned(),
        width,
        depth,
        pitch: c.f32("pitch"),
        overhang: if kind == "flat" { 0.0 } else { c.f32("overhang") },
        thickness: 0.14,
        ridge_along_x,
        parapet: c.f32("parapet"),
        covering: roof_material(c.str("roof_finish"), c.vec3("roof_color"), ridge_along_x),
        trim: paint(c.vec3("trim_color"), 0.45),
        infill: infill.then(|| wall_material(c.str("finish"), c.vec3("color"))),
        prefix: c.str("materials").to_owned(),
    }
}

fn facade_params(def: NodeDef) -> NodeDef {
    def.param(ParamDef::int("floors", 3).range(1.0, 60.0).doc("Storeys, counting the ground floor."))
        .param(ParamDef::float("ground_height", 3.6).range(2.2, 8.0).doc("Height of the ground floor in metres."))
        .param(ParamDef::float("floor_height", 3.0).range(2.2, 6.0).doc("Height of each upper floor in metres."))
        .param(ParamDef::float("bay_width", 3.0).range(0.8, 12.0).doc("Width of one repeated bay in metres; the facade fits a whole number of them."))
        .param(ParamDef::float("window_width", 0.45).range(0.1, 0.95).doc("Window width as a fraction of the bay."))
        .param(ParamDef::float("window_height", 0.55).range(0.1, 0.9).doc("Window height as a fraction of the floor height."))
        .param(ParamDef::choice("ground", &GROUND_KINDS).doc("Ground floor rule: `shop` (glazing, a door and a sign board), `entrance` (a door among windows), `windows`, `garage` doors or `blank`."))
        .param(ParamDef::choice("balconies", &BALCONY_KINDS).doc("Upper floors: `none`, `juliet` guard rails across the windows, or `slab` balconies with glazed doors."))
        .param(ParamDef::bool("bands", true).doc("A string course at each floor."))
        .param(ParamDef::bool("pilasters", false).doc("Flat piers between the bays."))
        .param(ParamDef::float("cornice", 0.3).range(0.0, 1.5).doc("Projection of the cornice at the top, in metres. 0 leaves it off."))
        .param(ParamDef::bool("awning", true).doc("A striped awning over a shop front."))
        .param(ParamDef::color("accent_color", [0.55, 0.12, 0.1]).doc("Colour of the shop sign and awning."))
        .param(ParamDef::int("panes", 2).range(1.0, 6.0).doc("Panes across each window."))
}

fn facade_spec(c: &Cook<'_>, width: f32) -> FacadeSpec {
    let mut style = style(c);
    style.panes = (c.usize("panes"), 2);
    FacadeSpec {
        width,
        floors: c.usize("floors").max(1),
        ground_height: c.f32("ground_height"),
        floor_height: c.f32("floor_height"),
        bay_width: c.f32("bay_width"),
        window_width: c.f32("window_width"),
        window_height: c.f32("window_height"),
        ground: c.str("ground").to_owned(),
        balconies: c.str("balconies").to_owned(),
        bands: c.bool("bands"),
        pilasters: c.bool("pilasters"),
        cornice: c.f32("cornice"),
        awning: c.bool("awning"),
        thickness: 0.25,
        style,
        accent: c.vec3("accent_color"),
    }
}

fn fitting_node(name: &str, kind: Fitting, doc: &str, w: f64, h: f64) -> NodeDef {
    NodeDef::new(name, "build", doc)
        .param(
            ParamDef::float("width", w)
                .range(0.2, 8.0)
                .doc("Width of the opening it fills, in metres."),
        )
        .param(
            ParamDef::float("height", h)
                .range(0.2, 8.0)
                .doc("Height of the opening it fills, in metres."),
        )
        .param(
            ParamDef::float("depth", 0.2)
                .range(0.05, 1.0)
                .doc("Thickness of the wall it sits in, in metres."),
        )
        .param(
            ParamDef::int("panes_x", 2)
                .range(1.0, 8.0)
                .doc("Panes across (windows)."),
        )
        .param(ParamDef::int("panes_y", 2).range(1.0, 8.0).doc("Panes up (windows)."))
        .param(ParamDef::bool("sill", kind == Fitting::Window).doc("A sill under the frame."))
        .param(ParamDef::color("trim_color", [0.92, 0.92, 0.9]).doc("Colour of the frame."))
        .param(ParamDef::color("door_color", [0.2, 0.3, 0.4]).doc("Colour of a door's leaf."))
        .param(prefix_param(name))
        .cook(move |c| {
            let mut style = Style::new(
                c.str("materials"),
                "render",
                Vec3::ONE,
                c.vec3("trim_color"),
                c.vec3("door_color"),
            );
            style.panes = (c.usize("panes_x"), c.usize("panes_y"));
            let (w, h) = (c.f32("width"), c.f32("height"));
            let mut mesh = Mesh::new();
            let place = Mat4::from_translation(Vec3::new(-w * 0.5, 0.0, 0.0));
            parts::fitting(&mut mesh, kind, w, h, c.f32("depth"), &style, &place, c.bool("sill"));
            Ok(mesh.into_geometry().into())
        })
}

pub fn register(registry: &mut Registry) {
    venue::register(registry);
    city::register(registry);
    lots::register(registry);
    fittings::register(registry);
    registry.add(
        style_params(
            NodeDef::new(
                "wall",
                "build",
                "A wall along X with windows and doors cut in and fitted. Centred on the origin, standing on y = 0, front to +Z.",
            )
            .param(ParamDef::float("length", 6.0).range(0.2, 200.0).doc("Length in metres."))
            .param(ParamDef::float("height", 2.7).range(0.2, 100.0).doc("Height in metres."))
            .param(ParamDef::float("thickness", 0.2).range(0.03, 2.0).doc("Thickness in metres."))
            .param(ParamDef::float("gable", 0.0).range(0.0, 20.0).doc("Extra height of a peak in the middle, for a gable end."))
            .param(ParamDef::string("openings", "").doc(
                "Openings as `x y width height` rows separated by `;`, measured from the wall's left end and the floor. One at the floor gets a door, others a window; a fifth word (`hole`, `window`, `door`, `glass`) overrides.",
            ))
            .param(ParamDef::int("panes", 2).range(1.0, 6.0).doc("Panes across each window.")),
            0,
        )
        .param(prefix_param("wall"))
        .cook(|c| {
            let openings = parts::parse_openings(c.str("openings"))?;
            let mut style = style(c);
            style.panes = (c.usize("panes"), 2);
            let length = c.f32("length");
            let mut part = Mesh::new();
            parts::wall(&mut part, length, c.f32("height"), c.f32("thickness"), c.f32("gable"), &openings, &style);
            let mut mesh = Mesh::new();
            mesh.append(&part, &Mat4::from_translation(Vec3::new(-length * 0.5, 0.0, 0.0)));
            Ok(mesh.into_geometry().into())
        }),
    );
    registry.add(fitting_node(
        "window",
        Fitting::Window,
        "A framed window with glazing bars and a sill, sized to the opening it fills. Its foot is centred on the origin.",
        1.2,
        1.2,
    ));
    registry.add(fitting_node(
        "door",
        Fitting::Door,
        "A panelled door in its frame, with a handle. Its foot is centred on the origin.",
        0.9,
        2.1,
    ));
    registry.add(
        roof_params(
            NodeDef::new(
                "roof",
                "build",
                "A roof over a rectangle of walls: gable, hip, skillion or flat. Centred on the origin with the top of the walls at y = 0.",
            )
            .param(ParamDef::float("width", 8.0).range(0.5, 200.0).doc("Size of the building under the roof along X, in metres."))
            .param(ParamDef::float("depth", 6.0).range(0.5, 200.0).doc("Size of the building under the roof along Z, in metres."))
            .param(ParamDef::bool("gable_infill", true).doc("Fill the gable ends with wall."))
            .param(ParamDef::choice("finish", &WALL_FINISHES).doc("Finish of the gable infill."))
            .param(ParamDef::color("color", [0.82, 0.78, 0.7]).doc("Colour of the gable infill."))
            .param(ParamDef::color("trim_color", [0.92, 0.92, 0.9]).doc("Colour of fascias and barges.")),
        )
        .param(prefix_param("roof"))
        .cook(|c| {
            let mut mesh = Mesh::new();
            parts::roof(&mut mesh, &roof_spec(c, c.f32("width"), c.f32("depth"), c.bool("gable_infill")));
            Ok(mesh.into_geometry().into())
        }),
    );
    registry.add(
        NodeDef::new(
            "stairs",
            "build",
            "A straight flight of stairs that starts at the origin and climbs towards -Z, solid or with open treads on stringers.",
        )
        .param(ParamDef::int("steps", 8).range(1.0, 200.0).doc("Number of risers."))
        .param(ParamDef::float("width", 1.2).range(0.3, 30.0).doc("Width in metres."))
        .param(ParamDef::float("rise", 0.17).range(0.05, 0.5).doc("Height of each step in metres."))
        .param(ParamDef::float("going", 0.28).range(0.1, 2.0).doc("Depth of each tread in metres."))
        .param(ParamDef::bool("open", false).doc("Open treads on two stringers instead of a solid flight."))
        .param(ParamDef::choice("rails", &["none", "left", "right", "both"]).doc("Which sides get a handrail."))
        .param(ParamDef::choice("finish", &["concrete", "timber", "stone", "metal", "brick", "render", "weatherboard"]).doc("What the flight is made of."))
        .param(ParamDef::color("color", [0.6, 0.6, 0.58]).doc("Colour of the flight."))
        .param(prefix_param("stairs"))
        .cook(|c| {
            let mut mesh = Mesh::new();
            site::stairs(
                &mut mesh,
                &StairSpec {
                    steps: c.usize("steps").max(1),
                    width: c.f32("width"),
                    rise: c.f32("rise"),
                    going: c.f32("going"),
                    open: c.bool("open"),
                    rails: c.str("rails").to_owned(),
                    finish: c.str("finish").to_owned(),
                    color: c.vec3("color"),
                    prefix: c.str("materials").to_owned(),
                },
            );
            Ok(mesh.into_geometry().into())
        }),
    );
    registry.add(
        NodeDef::new(
            "railing",
            "build",
            "A balustrade along a curve, or a straight run along X: posts, a handrail, and bars, rails, glass or cables between.",
        )
        .optional_input("curve", ValueType::Geometry)
        .param(ParamDef::float("length", 4.0).range(0.2, 500.0).doc("Length of the straight run when no curve is wired, in metres."))
        .param(ParamDef::choice("style", &RAILING_STYLES).doc("Infill: upright `bars`, horizontal `rails`, `glass` panels or `cable`."))
        .param(ParamDef::float("height", 1.0).range(0.3, 3.0).doc("Height of the handrail in metres."))
        .param(ParamDef::float("spacing", 1.5).range(0.3, 10.0).doc("Distance between posts in metres."))
        .param(ParamDef::int("rails", 3).range(0.0, 12.0).doc("Horizontal rails or cables under the handrail."))
        .param(ParamDef::color("color", [0.08, 0.08, 0.09]).doc("Colour of the metal or paint."))
        .param(ParamDef::bool("metallic", true).doc("Metal rather than painted timber."))
        .param(prefix_param("railing"))
        .cook(|c| {
            let curve = c.opt::<Arc<Geometry>>("curve")?;
            let path = site::path_of(curve.as_deref(), c.f32("length"))?;
            let mut mesh = Mesh::new();
            site::railing(
                &mut mesh,
                &path,
                &RailingSpec {
                    style: c.str("style").to_owned(),
                    height: c.f32("height"),
                    spacing: c.f32("spacing"),
                    rails: c.usize("rails"),
                    color: c.vec3("color"),
                    metallic: c.bool("metallic"),
                    prefix: c.str("materials").to_owned(),
                },
            );
            Ok(mesh.into_geometry().into())
        }),
    );
    registry.add(
        NodeDef::new(
            "fence",
            "build",
            "A fence along a curve, or a straight run along X, that follows the ground under its posts: post and rail, picket, paling or wire.",
        )
        .optional_input("curve", ValueType::Geometry)
        .param(ParamDef::float("length", 12.0).range(0.5, 2000.0).doc("Length of the straight run when no curve is wired, in metres."))
        .param(ParamDef::choice("style", &FENCE_STYLES).doc("`post_rail` (farm fence), `picket`, `paling` (close boards) or `wire` on timber posts."))
        .param(ParamDef::float("height", 1.2).range(0.3, 4.0).doc("Height in metres."))
        .param(ParamDef::float("spacing", 2.4).range(0.5, 12.0).doc("Distance between posts in metres."))
        .param(ParamDef::int("rails", 3).range(1.0, 8.0).doc("Rails or wires between posts."))
        .param(ParamDef::color("color", [0.42, 0.36, 0.3]).doc("Colour of the timber or paint."))
        .param(ParamDef::int("seed", 0).doc("Changes the lean and weathering of posts and boards."))
        .param(prefix_param("fence"))
        .cook(|c| {
            let curve = c.opt::<Arc<Geometry>>("curve")?;
            let path = site::path_of(curve.as_deref(), c.f32("length"))?;
            let mut mesh = Mesh::new();
            site::fence(
                &mut mesh,
                &path,
                &FenceSpec {
                    style: c.str("style").to_owned(),
                    height: c.f32("height"),
                    spacing: c.f32("spacing"),
                    rails: c.usize("rails").max(1),
                    color: c.vec3("color"),
                    seed: c.seed("seed"),
                    prefix: c.str("materials").to_owned(),
                },
            );
            Ok(mesh.into_geometry().into())
        }),
    );
    registry.add(
        NodeDef::new(
            "masonry",
            "build",
            "A wall of coursed stone blocks, each a separate, slightly irregular stone with its own tint. Along X, centred on the origin.",
        )
        .param(ParamDef::float("length", 6.0).range(0.3, 300.0).doc("Length in metres."))
        .param(ParamDef::float("height", 1.2).range(0.1, 30.0).doc("Height in metres."))
        .param(ParamDef::float("thickness", 0.45).range(0.05, 5.0).doc("Thickness in metres."))
        .param(ParamDef::float("course", 0.28).range(0.05, 2.0).doc("Height of a course of stones in metres."))
        .param(ParamDef::float("stone_length", 0.55).range(0.1, 4.0).doc("Typical length of a stone in metres."))
        .param(ParamDef::float("roughness", 0.5).range(0.0, 1.0).doc("How irregular the stones are: 0 is sawn ashlar, 1 rubble."))
        .param(ParamDef::bool("coping", true).doc("A course of capping stones along the top."))
        .param(ParamDef::color("color", [0.62, 0.58, 0.5]).doc("Colour of the stone."))
        .param(ParamDef::int("seed", 0).doc("Changes the stones."))
        .param(prefix_param("masonry"))
        .cook(|c| {
            let mut mesh = Mesh::new();
            site::masonry(
                &mut mesh,
                &MasonrySpec {
                    length: c.f32("length"),
                    height: c.f32("height"),
                    thickness: c.f32("thickness"),
                    course: c.f32("course"),
                    stone_length: c.f32("stone_length"),
                    roughness: c.f32("roughness"),
                    coping: c.bool("coping"),
                    color: c.vec3("color"),
                    seed: c.seed("seed"),
                    prefix: c.str("materials").to_owned(),
                },
            );
            Ok(mesh.into_geometry().into())
        }),
    );
    registry.add(
        NodeDef::new(
            "arch_bridge",
            "build",
            "A stone arch bridge along X, centred on the origin and standing on y = 0, with voussoirs, piers, spandrel walls, a road and parapets. The road meets `springing + rise + deck` at the crown. A single span up to 3.5 m wide with parapets over 0 and up to 0.4 m high slopes down to both banks.",
        )
        .param(ParamDef::float("span", 8.0).range(1.0, 80.0).doc("Clear span of each arch in metres."))
        .param(ParamDef::float("rise", 3.0).range(0.3, 40.0).doc("Height of the arch from springing to crown, in metres."))
        .param(ParamDef::float("width", 5.0).range(1.0, 40.0).doc("Width of the bridge across the road, in metres."))
        .param(ParamDef::int("arches", 1).range(1.0, 12.0).doc("Number of arches."))
        .param(ParamDef::float("pier", 1.2).range(0.3, 10.0).doc("Width of the piers between arches, in metres."))
        .param(ParamDef::float("abutment", 2.5).range(0.3, 30.0).doc("Length of the solid end beyond the outer arches, in metres."))
        .param(ParamDef::float("springing", 0.8).range(0.0, 30.0).doc("Height at which the arches spring, above the ground or water."))
        .param(ParamDef::float("deck", 0.7).range(0.2, 6.0).doc("Thickness of fill and road over the crown of the arch, in metres."))
        .param(ParamDef::float("parapet", 1.0).range(0.0, 3.0).doc("Height of the parapet walls in metres."))
        .param(ParamDef::color("color", [0.6, 0.56, 0.48]).doc("Colour of the stone."))
        .param(ParamDef::color("road_color", [0.3, 0.29, 0.27]).doc("Colour of the road surface."))
        .param(ParamDef::int("seed", 0).doc("Changes the stones."))
        .param(prefix_param("bridge"))
        .cook(|c| {
            let mut mesh = Mesh::new();
            site::arch_bridge(
                &mut mesh,
                &BridgeSpec {
                    span: c.f32("span"),
                    rise: c.f32("rise"),
                    width: c.f32("width"),
                    arches: c.usize("arches").max(1),
                    pier: c.f32("pier"),
                    abutment: c.f32("abutment"),
                    springing: c.f32("springing"),
                    deck: c.f32("deck"),
                    parapet: c.f32("parapet"),
                    color: c.vec3("color"),
                    road_color: c.vec3("road_color"),
                    seed: c.seed("seed"),
                    prefix: c.str("materials").to_owned(),
                },
            );
            Ok(mesh.into_geometry().into())
        }),
    );
    registry.add(
        style_params(
            facade_params(
                NodeDef::new(
                    "facade",
                    "build",
                    "One face of a building by split and repeat: floors split into bays, each with a window, door or shop front by rule, under bands and a cornice. Along X, centred on the origin, front to +Z.",
                )
                .param(ParamDef::float("width", 12.0).range(1.0, 300.0).doc("Width in metres.")),
            ),
            1,
        )
        .param(prefix_param("facade"))
        .cook(|c| {
            let spec = facade_spec(c, c.f32("width"));
            let mut part = Mesh::new();
            facade::facade(&mut part, &spec);
            let mut mesh = Mesh::new();
            mesh.append(&part, &Mat4::from_translation(Vec3::new(-spec.width * 0.5, 0.0, 0.0)));
            Ok(mesh.into_geometry().into())
        }),
    );
    registry.add(
        roof_params(style_params(
            facade_params(
                NodeDef::new(
                    "building",
                    "build",
                    "A whole building: a facade on the front, plainer ones on the sides and back, and a roof. Centred on the origin, standing on y = 0, front to +Z.",
                )
                .param(ParamDef::float("width", 12.0).range(2.0, 300.0).doc("Width of the front in metres."))
                .param(ParamDef::float("depth", 10.0).range(2.0, 300.0).doc("Depth from front to back in metres."))
                .param(ParamDef::choice("sides", &["windows", "same", "blank"]).doc("The sides and back: plain `windows`, the `same` as the front, or `blank` party walls."))
                .param(ParamDef::bool("rooftop", true).doc("A lift overrun and plant on a flat roof.")),
            ),
            1,
        ))
        .param(prefix_param("building"))
        .cook(|c| {
            let (width, depth) = (c.f32("width"), c.f32("depth"));
            let spec = BuildingSpec {
                depth,
                front: facade_spec(c, width),
                sides: c.str("sides").to_owned(),
                roof: roof_spec(c, width, depth, true),
                rooftop: c.bool("rooftop"),
            };
            let mut mesh = Mesh::new();
            facade::building(&mut mesh, &spec);
            Ok(mesh.into_geometry().into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use crate::testing::{cook_error, cook_geometry};
    use std::sync::Arc;
    use wurld_core::{AttribClass, Geometry, Vec3};

    fn one(kind: &str, params: &str) -> Arc<Geometry> {
        cook_geometry(&format!(
            r#"{{ "out": {{ "type": "{kind}", "params": {{ {params} }} }} }}"#
        ))
    }

    fn size(geo: &Geometry) -> Vec3 {
        geo.bounds().size()
    }

    fn group_len(geo: &Geometry, name: &str) -> usize {
        geo.group(AttribClass::Prim, name)
            .map_or(0, |g| g.iter().filter(|&&v| v != 0).count())
    }

    /// Total area of the faces in a group whose normal points along +Z.
    fn front_area(geo: &Geometry, name: &str) -> f32 {
        let group = geo.group(AttribClass::Prim, name).expect("group");
        let p = geo.positions();
        (0..geo.num_prims())
            .filter(|&i| group[i] != 0)
            .map(|i| {
                let v = geo.prim_points(i);
                let mut n = Vec3::ZERO;
                for k in 1..v.len() - 1 {
                    n += (p[v[k] as usize] - p[v[0] as usize]).cross(p[v[k + 1] as usize] - p[v[0] as usize]);
                }
                if n.z > 0.9 * n.length() { n.z * 0.5 } else { 0.0 }
            })
            .sum()
    }

    #[test]
    fn wall_cuts_and_fits_its_openings() {
        let plain = one("wall", r#""length": 6, "height": 3"#);
        let s = size(&plain);
        assert!((s - Vec3::new(6.0, 3.0, 0.2)).abs().max_element() < 1e-4, "{s:?}");
        assert!((front_area(&plain, "wall") - 18.0).abs() < 1e-3);

        let cut = one(
            "wall",
            r#""length": 6, "height": 3, "openings": "1 0 1 2.1; 3.5 1 1.5 1.2""#,
        );
        let area = front_area(&cut, "wall");
        assert!((area - (18.0 - 2.1 - 1.8)).abs() < 1e-3, "front area {area}");
        assert!(group_len(&cut, "glass") > 0 && group_len(&cut, "door") > 0 && group_len(&cut, "frame") > 0);
        assert_eq!(cut.materials.len(), 5, "wall, trim, door, glass and the handle's metal");
        assert_eq!(cut.bounds().min.y, 0.0);

        let gable = one("wall", r#""length": 6, "height": 3, "gable": 2"#);
        assert!((size(&gable).y - 5.0).abs() < 1e-4);
        let error = cook_error(r#"{ "out": { "type": "wall", "params": { "openings": "1 2" } } }"#);
        assert!(error.starts_with("node `out` failed to cook"), "{error}");
    }

    #[test]
    fn windows_and_doors_fill_their_openings() {
        let window = one("window", r#""width": 1.4, "height": 1.1"#);
        let s = size(&window);
        assert!(s.x >= 1.4 && s.x < 1.6 && s.y >= 1.1 && s.y < 1.25, "{s:?}");
        assert!(group_len(&window, "glass") > 0);
        let door = one("door", "");
        assert!(group_len(&door, "door") > 0 && (size(&door).y - 2.1).abs() < 0.05);
    }

    #[test]
    fn roofs_cover_the_walls() {
        for kind in ["gable", "hip", "skillion", "flat"] {
            let roof = one(
                "roof",
                &format!(r#""roof": "{kind}", "width": 8, "depth": 6, "pitch": 30, "overhang": 0.5"#),
            );
            let b = roof.bounds();
            assert!(
                b.min.x <= -4.0 && b.max.x >= 4.0 && b.min.z <= -3.0 && b.max.z >= 3.0,
                "{kind}: {b:?}"
            );
            assert!(group_len(&roof, "roof") > 0, "{kind}");
            let rise = match kind {
                "flat" => 0.74,
                "skillion" => 6.0 * 0.57735,
                _ => 3.0 * 0.57735,
            };
            assert!((b.max.y - rise).abs() < 0.45, "{kind}: top {} against {rise}", b.max.y);
            let spec = super::RoofSpec {
                kind: kind.to_owned(),
                width: 8.0,
                depth: 6.0,
                pitch: 30.0,
                overhang: 0.5,
                thickness: 0.14,
                ridge_along_x: true,
                parapet: 0.6,
                covering: Default::default(),
                trim: Default::default(),
                infill: None,
                prefix: String::new(),
            };
            assert!((super::parts::roof_rise(&spec) - rise).abs() < 1e-3, "{kind}");
        }
        // The ridge follows the longer side unless told otherwise.
        let long = one("roof", r#""width": 4, "depth": 10, "pitch": 45, "overhang": 0"#);
        assert!((long.bounds().max.y - 2.0).abs() < 0.3, "{:?}", long.bounds());
        let across = one(
            "roof",
            r#""width": 4, "depth": 10, "pitch": 45, "overhang": 0, "ridge": "x""#,
        );
        assert!((across.bounds().max.y - 5.0).abs() < 0.3, "{:?}", across.bounds());
    }

    #[test]
    fn stairs_climb_by_their_steps() {
        let solid = one("stairs", r#""steps": 10, "rise": 0.18, "going": 0.3, "width": 1.5"#);
        let b = solid.bounds();
        assert!(
            (b.max.y - 1.8).abs() < 1e-3 && (b.min.z + 3.0).abs() < 1e-3 && (b.size().x - 1.5).abs() < 1e-3,
            "{b:?}"
        );
        let railed = one("stairs", r#""steps": 10, "open": true, "rails": "both""#);
        assert!(railed.bounds().max.y > 1.7 + 0.8 && railed.num_prims() > solid.num_prims());
    }

    #[test]
    fn fences_and_railings_follow_a_curve() {
        let straight = one("fence", r#""length": 12, "height": 1.2"#);
        let s = size(&straight);
        assert!((s.x - 12.0).abs() < 0.4 && (s.y - 1.2).abs() < 0.3, "{s:?}");
        for style in ["post_rail", "picket", "paling", "wire"] {
            let fence = one("fence", &format!(r#""style": "{style}""#));
            assert!(fence.num_prims() > 20 && !fence.materials.is_empty(), "{style}");
        }
        let bent = |kind: &str| {
            cook_geometry(&format!(
                r#"{{ "plan": {{ "type": "polygon", "params": {{ "points": "0,0 6,0 6,8", "plane": "xz", "outline": true }} }},
                      "path": {{ "type": "wrangle", "inputs": {{ "in": "plan" }}, "params": {{ "code": "@P.y = abs(@P.z) * 0.25;" }} }},
                      "out": {{ "type": "{kind}", "inputs": {{ "curve": "path" }} }} }}"#
            ))
        };
        for kind in ["fence", "railing"] {
            let b = bent(kind).bounds();
            assert!(
                b.max.x > 5.9 && b.size().z > 7.9 && b.max.y > 2.9 && b.min.y > -0.7,
                "{kind}: {b:?}"
            );
        }
        for style in ["bars", "rails", "glass", "cable"] {
            let rail = one("railing", &format!(r#""style": "{style}", "length": 4"#));
            assert!(
                (size(&rail).y - 1.0).abs() < 0.1 && (size(&rail).x - 4.0).abs() < 0.2,
                "{style}: {:?}",
                size(&rail)
            );
        }
        assert_eq!(
            one("fence", r#""seed": 3"#).positions(),
            one("fence", r#""seed": 3"#).positions()
        );
        assert_ne!(
            one("fence", r#""seed": 3"#).positions(),
            one("fence", r#""seed": 4"#).positions()
        );
    }

    #[test]
    fn masonry_is_made_of_stones() {
        let wall = one(
            "masonry",
            r#""length": 6, "height": 1.4, "thickness": 0.5, "course": 0.28"#,
        );
        let s = size(&wall);
        assert!(
            (s.x - 6.0).abs() < 0.3 && (s.y - 1.4).abs() < 0.25 && (s.z - 0.5).abs() < 0.25,
            "{s:?}"
        );
        assert!(wall.num_prims() > 5 * 8 * 5, "{} faces", wall.num_prims());
        assert!(wall.prims().get::<Vec3>("Cd").is_some(), "stones are tinted");
        assert_ne!(
            wall.positions(),
            one("masonry", r#""length": 6, "height": 1.4, "thickness": 0.5, "seed": 1"#).positions()
        );
    }

    #[test]
    fn arch_bridge_spans_and_carries_a_road() {
        let bridge = one(
            "arch_bridge",
            r#""span": 8, "rise": 3, "width": 5, "arches": 2, "pier": 1.2, "abutment": 2.5, "springing": 0.8, "deck": 0.7, "parapet": 1"#,
        );
        let b = bridge.bounds();
        let length = 2.0 * 8.0 + 1.2 + 2.0 * 2.5;
        assert!((b.size().x - length).abs() < 0.5, "{b:?}");
        assert!(
            (b.max.y - 5.5).abs() < 0.4 && b.min.y.abs() < 0.05 && (b.size().z - 5.0).abs() < 0.8,
            "{b:?}"
        );
        assert!(group_len(&bridge, "road") > 0 && group_len(&bridge, "voussoir") > 0);
        // Under the crown of each arch there is air: no point sits low in the middle of a span.
        let centre = -(8.0 + 1.2) * 0.5;
        let blocked = bridge
            .positions()
            .iter()
            .any(|p| (p.x - centre).abs() < 1.5 && p.y < 2.5 && p.y > 0.1);
        assert!(!blocked, "the arch is open");
    }

    #[test]
    fn arch_bridge_footpath_has_a_crown_and_seeded_stonework() {
        let make = |seed| {
            one(
                "arch_bridge",
                &format!(
                    r#""span":5.4,"rise":0.95,"width":2.55,"abutment":1.7,"springing":0.25,"deck":0.28,"parapet":0.2,"seed":{seed}"#
                ),
            )
        };
        let bridge = make(3);
        assert_eq!(bridge.positions(), make(3).positions());
        assert_ne!(bridge.positions(), make(4).positions());
        assert_eq!(bridge.materials.len(), 4, "mortar, fieldstone, arch stones and deck");
        let names = bridge.prims().strings("material").unwrap();
        assert!(names.iter().all(|name| bridge.materials.contains_key(name)));
        let road = bridge.group(AttribClass::Prim, "road").unwrap();
        let ring = bridge.group(AttribClass::Prim, "voussoir").unwrap();
        let mut crown = 0.0f32;
        let mut toe = f32::MAX;
        let mut faces = [false; 2];
        let mut triangles = 0;
        for i in 0..bridge.num_prims() {
            let points = bridge.prim_points(i);
            triangles += points.len() - 2;
            for &j in points {
                let p = bridge.positions()[j as usize];
                assert!(p.is_finite());
                if road[i] != 0 {
                    crown = crown.max(p.y);
                    toe = toe.min(p.y);
                }
                if ring[i] != 0 && p.z.abs() > 1.32 {
                    faces[usize::from(p.z > 0.0)] = true;
                }
            }
        }
        assert!((crown - 1.48).abs() < 1e-4 && toe < 1.1, "road from {toe} to {crown}");
        assert_eq!(faces, [true, true], "projecting arch stones on both sides");
        assert!(triangles < 30_000, "footbridge costs {triangles} triangles");
    }

    #[test]
    fn facade_repeats_bays_and_floors() {
        let facade = one(
            "facade",
            r#""width": 12, "floors": 4, "bay_width": 3, "ground": "shop", "cornice": 0.3"#,
        );
        let b = facade.bounds();
        assert!(
            (b.size().x - 12.0).abs() < 0.5 && (b.max.y - (3.6 + 9.0)).abs() < 1e-3,
            "{b:?}"
        );
        assert!(group_len(&facade, "sign") > 0 && group_len(&facade, "awning") > 0 && group_len(&facade, "glass") > 0);
        let glass = |params: &str| group_len(&one("facade", params), "glass");
        let (two, four) = (
            glass(r#""width": 12, "floors": 2, "ground": "blank""#),
            glass(r#""width": 12, "floors": 4, "ground": "blank""#),
        );
        assert_eq!(four, two * 3, "three upper floors against one");
        assert_eq!(glass(r#""width": 24, "floors": 2, "ground": "blank""#), two * 2);
        for balconies in ["juliet", "slab"] {
            let with = one("facade", &format!(r#""balconies": "{balconies}""#));
            assert!(with.num_prims() > one("facade", "").num_prims(), "{balconies}");
        }
    }

    #[test]
    fn building_has_four_sides_and_a_roof() {
        let house = one(
            "building",
            r#""width": 9, "depth": 7, "floors": 1, "ground_height": 2.7, "ground": "entrance", "roof": "gable", "cornice": 0, "bands": false"#,
        );
        let b = house.bounds();
        assert!(
            b.size().x >= 9.0 && b.size().x < 10.5 && b.size().z >= 7.0 && b.size().z < 8.5,
            "{b:?}"
        );
        assert!(b.max.y > 2.7 + 1.5 && b.max.y < 2.7 + 2.6 && b.min.y == 0.0, "{b:?}");
        assert!(group_len(&house, "roof") > 0 && group_len(&house, "door") > 0);
        let tower = one("building", r#""width": 20, "depth": 16, "floors": 12, "roof": "flat""#);
        let top = tower.bounds().max.y;
        assert!(top > 3.6 + 33.0 && top < 3.6 + 33.0 + 3.5, "top {top}");
        assert_eq!(
            tower.positions(),
            one("building", r#""width": 20, "depth": 16, "floors": 12, "roof": "flat""#).positions()
        );
    }
}
