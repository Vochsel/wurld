//! Vegetation: trees, palms, ferns, grasses, reeds and flowers.
//!
//! Every plant carries the point attribute `flex`, the wind weight: 0 where
//! the plant is anchored and 1 at leaf tips. Animation nodes sway points and
//! instances by it. Leaves are real geometry, and crowns instance a few
//! shared sprays or fronds, so a tree is cheap to store and to copy.

mod foliage;
mod herbs;
mod tree;

use foliage::{FrondParams, LeafShape, SprayParams, leaf_material};
use std::sync::Arc;
use wurld_core::{Geometry, Vec3};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

fn lod_param() -> ParamDef {
    ParamDef::int("lod", 0)
        .range(0.0, 2.0)
        .doc("Level of detail: 0 is full, 1 about half the geometry, 2 a distant stand-in with fewer, larger leaves.")
}

fn prefix_param(default: &str) -> ParamDef {
    ParamDef::string("materials", default)
        .doc("Prefix of the material names this node makes, such as the asset's name.")
}

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "tree",
            "plant",
            "Grows a tree: trunk, boughs and twigs as one bark mesh, with instanced sprays of real leaves. Carries `flex` for wind.",
        )
        .optional_input("foliage", ValueType::Geometry)
        .param(ParamDef::float("height", 12.0).range(0.3, 60.0).doc("Height in metres."))
        .param(ParamDef::float("crown_width", 0.7).range(0.1, 2.5).doc("Crown diameter as a fraction of the height."))
        .param(ParamDef::float("crown_base", 0.35).range(0.0, 0.9).doc("Where the crown starts, as a fraction of the height. Below it the trunk is bare."))
        .param(ParamDef::choice("crown_shape", &tree::SHAPES).doc("Outline of the crown: `round`, `dome` (widest low), `cone` (conifers), `column` or `umbrella` (flat-topped)."))
        .param(ParamDef::float("trunk_radius", 0.25).range(0.01, 3.0).doc("Radius of the trunk at the ground, in metres."))
        .param(ParamDef::float("fork_height", 0.0).range(0.0, 0.9).doc("Fraction of the height where the trunk splits into boughs. 0 keeps a single leader to the top, as in a pine."))
        .param(ParamDef::int("forks", 3).range(2.0, 8.0).doc("Boughs the trunk splits into, when it forks."))
        .param(ParamDef::int("stems", 1).range(1.0, 12.0).doc("Trunks rising from the base: more than 1 gives a shrub or mallee."))
        .param(ParamDef::float("lean", 0.0).range(0.0, 1.0).doc("How far the tree leans off vertical."))
        .param(ParamDef::float("gnarl", 0.3).range(0.0, 1.5).doc("How much limbs wander as they grow."))
        .param(ParamDef::float("buttress", 0.0).range(0.0, 1.5).doc("Size of the root fins at the base of the trunk."))
        .param(ParamDef::int("branches", 14).range(2.0, 80.0).doc("Main branches off the trunk or its boughs."))
        .param(ParamDef::int("children", 4).range(2.0, 12.0).doc("Side branches off each branch."))
        .param(ParamDef::int("levels", 3).range(1.0, 4.0).doc("Orders of branching before the leaves."))
        .param(ParamDef::float("branch_angle", 55.0).range(10.0, 120.0).doc("Degrees between a branch and its parent."))
        .param(ParamDef::float("gravity", 0.15).range(-1.5, 1.5).doc("Positive turns branches up towards the light as they grow; negative lets them droop."))
        .param(ParamDef::int("whorl", 0).range(0.0, 8.0).doc("Main branches per tier, for conifers. 0 spirals them singly."))
        .param(ParamDef::choice("leaf_shape", &LeafShape::NAMES).doc("Outline of the leaves."))
        .param(ParamDef::float("leaf_length", 0.14).range(0.01, 1.0).doc("Length of a leaf in metres. A little over life size reads better at a distance."))
        .param(ParamDef::float("leaf_width", 0.06).range(0.002, 0.5).doc("Width of a leaf in metres."))
        .param(ParamDef::float("leaf_droop", 0.1).range(0.0, 1.0).doc("0 holds leaves up to the light, 1 hangs them like a eucalypt's."))
        .param(ParamDef::float("spray_length", 0.6).range(0.05, 3.0).doc("Length of a leafy twig in metres."))
        .param(ParamDef::int("spray_leaves", 9).range(1.0, 60.0).doc("Leaves along each twig of a spray."))
        .param(ParamDef::int("spray_twigs", 3).range(0.0, 8.0).doc("Side twigs in each spray."))
        .param(ParamDef::float("density", 3.0).range(0.1, 12.0).doc("Sprays per metre of the outermost branches."))
        .param(ParamDef::color("bark_color", [0.2, 0.16, 0.12]).doc("Colour of the bark."))
        .param(ParamDef::color("bark_color2", [0.09, 0.07, 0.055]).doc("Colour of the furrows in the bark."))
        .param(ParamDef::color("leaf_color", [0.1, 0.2, 0.05]).doc("Leaf colour."))
        .param(ParamDef::color("leaf_color2", [0.2, 0.3, 0.07]).doc("Second leaf colour; each spray falls somewhere between the two."))
        .param(ParamDef::float("leaf_gloss", 0.3).range(0.0, 1.0).doc("0 is a matt leaf, 1 a waxy one."))
        .param(lod_param())
        .param(prefix_param("tree"))
        .param(ParamDef::int("seed", 0).doc("Changes the tree."))
        .cook(|c| {
            let params = tree::TreeParams {
                height: c.f32("height"),
                crown_width: c.f32("crown_width"),
                crown_base: c.f32("crown_base"),
                crown_shape: c.str("crown_shape").to_owned(),
                trunk_radius: c.f32("trunk_radius"),
                fork_height: c.f32("fork_height"),
                forks: c.usize("forks"),
                stems: c.usize("stems"),
                lean: c.f32("lean"),
                gnarl: c.f32("gnarl"),
                buttress: c.f32("buttress"),
                branches: c.usize("branches"),
                children: c.usize("children"),
                levels: c.usize("levels").clamp(1, 4),
                branch_angle: c.f32("branch_angle"),
                gravity: c.f32("gravity"),
                whorl: c.usize("whorl"),
                leaf: tree::SprayLook {
                    shape: LeafShape::from_name(c.str("leaf_shape")),
                    spray_length: c.f32("spray_length"),
                    leaves: c.usize("spray_leaves"),
                    side_twigs: c.usize("spray_twigs"),
                    leaf_length: c.f32("leaf_length"),
                    leaf_width: c.f32("leaf_width"),
                    droop: c.f32("leaf_droop"),
                },
                density: c.f32("density"),
                bark_color: c.vec3("bark_color"),
                bark_color2: c.vec3("bark_color2"),
                leaf_color: c.vec3("leaf_color"),
                leaf_color2: c.vec3("leaf_color2"),
                leaf_gloss: c.f32("leaf_gloss"),
                lod: c.usize("lod").min(2),
                seed: c.seed("seed"),
                prefix: c.str("materials").to_owned(),
            };
            let foliage = c.opt::<Arc<Geometry>>("foliage")?.map(|g| vec![g]);
            Ok(tree::grow(&params, foliage).into())
        }),
    );
    registry.add(
        NodeDef::new(
            "leaf_spray",
            "plant",
            "A twig along +Y carrying real leaves, with side twigs: the unit a tree's crown is made of. Wire it to `tree` to use your own.",
        )
        .param(ParamDef::choice("leaf_shape", &LeafShape::NAMES).doc("Outline of the leaves."))
        .param(ParamDef::float("length", 0.6).range(0.05, 3.0).doc("Length of the main twig in metres."))
        .param(ParamDef::int("leaves", 9).range(1.0, 60.0).doc("Leaves along each twig."))
        .param(ParamDef::int("side_twigs", 3).range(0.0, 8.0).doc("Twigs off the main one."))
        .param(ParamDef::float("leaf_length", 0.14).range(0.01, 1.0).doc("Length of a leaf in metres."))
        .param(ParamDef::float("leaf_width", 0.06).range(0.002, 0.5).doc("Width of a leaf in metres."))
        .param(ParamDef::float("leaf_angle", 50.0).range(5.0, 90.0).doc("Degrees between a leaf and its twig."))
        .param(ParamDef::float("droop", 0.1).range(0.0, 1.0).doc("0 holds leaves out, 1 hangs them straight down."))
        .param(ParamDef::color("leaf_color", [0.12, 0.24, 0.06]).doc("Leaf colour."))
        .param(ParamDef::color("twig_color", [0.2, 0.16, 0.12]).doc("Twig colour."))
        .param(lod_param())
        .param(prefix_param("spray"))
        .param(ParamDef::int("seed", 0).doc("Changes the arrangement."))
        .cook(|c| {
            let prefix = c.str("materials");
            let leaf = crate::util::kit::named_by_content(prefix, "leaf", leaf_material(c.vec3("leaf_color"), 0.3));
            let twig = crate::util::kit::named_by_content(prefix, "twig", tree::bark_material(c.vec3("twig_color"), c.vec3("twig_color") * 0.5, 0.05));
            let params = SprayParams {
                shape: LeafShape::from_name(c.str("leaf_shape")),
                length: c.f32("length"),
                leaves: c.usize("leaves").max(1),
                side_twigs: c.usize("side_twigs"),
                leaf_length: c.f32("leaf_length"),
                leaf_width: c.f32("leaf_width"),
                leaf_angle: c.f32("leaf_angle"),
                droop: c.f32("droop"),
                twig_radius: (c.f32("length") * 0.012).max(0.002),
                lod: c.usize("lod").min(2),
                leaf_material: leaf.name.clone(),
                twig_material: twig.name.clone(),
            };
            let mut geo = foliage::spray(&params, c.seed("seed") as u64).into_geometry();
            geo.materials.insert(leaf.name.clone(), Arc::new(leaf));
            geo.materials.insert(twig.name.clone(), Arc::new(twig));
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "leaf",
            "plant",
            "A single leaf blade standing along +Y with its upper face to +Z, folded on its midrib.",
        )
        .param(ParamDef::choice("shape", &LeafShape::NAMES).doc("Outline of the leaf."))
        .param(
            ParamDef::float("length", 0.15)
                .range(0.005, 3.0)
                .doc("Length in metres."),
        )
        .param(
            ParamDef::float("width", 0.07)
                .range(0.002, 2.0)
                .doc("Width at the widest, in metres."),
        )
        .param(
            ParamDef::float("fold", 20.0)
                .range(0.0, 80.0)
                .doc("Degrees each half is raised about the midrib."),
        )
        .param(
            ParamDef::float("curl", 20.0)
                .range(-120.0, 120.0)
                .doc("Degrees the tip bends back."),
        )
        .param(
            ParamDef::int("rows", 3)
                .range(1.0, 12.0)
                .doc("Cross sections between stalk and tip."),
        )
        .param(ParamDef::color("color", [0.12, 0.24, 0.06]).doc("Leaf colour."))
        .param(prefix_param("leaf"))
        .cook(|c| {
            let mut mesh = crate::util::kit::Mesh::new();
            mesh.define(c.str("materials"), "leaf", leaf_material(c.vec3("color"), 0.3));
            foliage::blade(
                &mut mesh,
                Vec3::ZERO,
                Vec3::Y,
                Vec3::Z,
                c.f32("length"),
                c.f32("width"),
                LeafShape::from_name(c.str("shape")),
                c.f32("fold").to_radians(),
                c.f32("curl").to_radians(),
                c.usize("rows").max(1),
                (0.5, 1.0),
            );
            Ok(mesh.into_geometry().into())
        }),
    );
    registry.add(
        NodeDef::new(
            "frond",
            "plant",
            "One frond heading towards +X: leaflets along an arching midrib (palms, ferns), or a fan on a stalk.",
        )
        .param(
            ParamDef::choice("kind", &["feather", "fan"])
                .doc("`feather` has leaflets along the midrib, `fan` a pleated fan at the end of a stalk."),
        )
        .param(ParamDef::float("length", 2.5).range(0.1, 8.0).doc("Length in metres."))
        .param(
            ParamDef::float("rise", 40.0)
                .range(-30.0, 90.0)
                .doc("Degrees above the horizon the frond sets out at."),
        )
        .param(
            ParamDef::float("arch", 70.0)
                .range(0.0, 180.0)
                .doc("Degrees it arches down by its tip."),
        )
        .param(
            ParamDef::int("leaflets", 30)
                .range(3.0, 120.0)
                .doc("Leaflets on each side, or blades in the fan."),
        )
        .param(
            ParamDef::float("leaflet_length", 0.28)
                .range(0.02, 1.0)
                .doc("Longest leaflet as a fraction of the frond's length."),
        )
        .param(
            ParamDef::float("leaflet_width", 0.05)
                .range(0.002, 0.5)
                .doc("Width of a leaflet in metres."),
        )
        .param(
            ParamDef::float("leaflet_droop", 0.3)
                .range(0.0, 1.0)
                .doc("0 holds the leaflets flat, 1 lets them hang."),
        )
        .param(
            ParamDef::float("taper", 0.0)
                .range(0.0, 1.0)
                .doc("0 keeps leaflets long to the tip (palm), 1 shortens them from the base (fern)."),
        )
        .param(ParamDef::color("color", [0.1, 0.22, 0.05]).doc("Leaflet colour."))
        .param(lod_param())
        .param(prefix_param("frond"))
        .param(ParamDef::int("seed", 0).doc("Changes the leaflets a little."))
        .cook(|c| {
            let prefix = c.str("materials");
            let leaf = crate::util::kit::named_by_content(prefix, "leaf", leaf_material(c.vec3("color"), 0.6));
            let stalk = crate::util::kit::named_by_content(
                prefix,
                "stalk",
                tree::mottled(c.vec3("color") * Vec3::new(1.0, 0.95, 0.6), c.vec3("color") * 0.7, 0.2),
            );
            let params = FrondParams {
                fan: c.str("kind") == "fan",
                length: c.f32("length"),
                rise: c.f32("rise"),
                arch: c.f32("arch"),
                leaflets: c.usize("leaflets").max(3),
                leaflet_length: c.f32("leaflet_length"),
                leaflet_width: c.f32("leaflet_width"),
                leaflet_droop: c.f32("leaflet_droop"),
                taper: c.f32("taper"),
                stalk: if c.str("kind") == "fan" { 0.5 } else { 0.12 },
                stalk_radius: (c.f32("length") * 0.012).max(0.004),
                lod: c.usize("lod").min(2),
                leaf_material: leaf.name.clone(),
                stalk_material: stalk.name.clone(),
            };
            let mut geo = foliage::frond(&params, c.seed("seed") as u64).into_geometry();
            geo.materials.insert(leaf.name.clone(), Arc::new(leaf));
            geo.materials.insert(stalk.name.clone(), Arc::new(stalk));
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "palm",
            "plant",
            "A palm: ringed trunk, optional green crownshaft and a crown of instanced fronds. With no height it is a rosette: a fern or cycad.",
        )
        .param(ParamDef::float("height", 8.0).range(0.0, 40.0).doc("Height of the trunk in metres. 0 puts the crown on the ground."))
        .param(ParamDef::float("trunk_radius", 0.12).range(0.01, 1.0).doc("Radius of the trunk in metres."))
        .param(ParamDef::float("lean", 0.08).range(0.0, 0.6).doc("How far the top is carried sideways, as a fraction of the height."))
        .param(ParamDef::float("crownshaft", 0.0).range(0.0, 3.0).doc("Length in metres of the smooth green sheath under the fronds. 0 for none."))
        .param(ParamDef::int("fronds", 14).range(1.0, 80.0).doc("Fronds in the crown."))
        .param(ParamDef::float("frond_length", 2.6).range(0.1, 8.0).doc("Length of a frond in metres."))
        .param(ParamDef::choice("kind", &["feather", "fan"]).doc("Feather fronds or fan leaves."))
        .param(ParamDef::int("leaflets", 30).range(3.0, 120.0).doc("Leaflets on each side of a frond, or blades in a fan."))
        .param(ParamDef::float("leaflet_length", 0.26).range(0.02, 1.0).doc("Longest leaflet as a fraction of the frond's length."))
        .param(ParamDef::float("leaflet_width", 0.05).range(0.002, 0.5).doc("Width of a leaflet in metres."))
        .param(ParamDef::float("droop", 0.35).range(0.0, 1.0).doc("0 is a stiff, upswept crown; 1 a weeping one."))
        .param(ParamDef::float("taper", 0.0).range(0.0, 1.0).doc("0 for palm fronds, 1 for fern fronds that taper from the base."))
        .param(ParamDef::color("trunk_color", [0.3, 0.27, 0.22]).doc("Colour of the trunk."))
        .param(ParamDef::color("leaf_color", [0.08, 0.2, 0.04]).doc("Frond colour."))
        .param(ParamDef::color("leaf_color2", [0.16, 0.28, 0.06]).doc("Second frond colour; each frond falls between the two."))
        .param(lod_param())
        .param(prefix_param("palm"))
        .param(ParamDef::int("seed", 0).doc("Changes the palm."))
        .cook(|c| {
            Ok(herbs::palm(&herbs::PalmParams {
                height: c.f32("height"),
                trunk_radius: c.f32("trunk_radius"),
                lean: c.f32("lean"),
                crownshaft: c.f32("crownshaft"),
                fronds: c.usize("fronds"),
                frond_length: c.f32("frond_length"),
                fan: c.str("kind") == "fan",
                leaflets: c.usize("leaflets"),
                leaflet_length: c.f32("leaflet_length"),
                leaflet_width: c.f32("leaflet_width"),
                droop: c.f32("droop"),
                taper: c.f32("taper"),
                trunk_color: c.vec3("trunk_color"),
                leaf_color: c.vec3("leaf_color"),
                leaf_color2: c.vec3("leaf_color2"),
                lod: c.usize("lod").min(2),
                seed: c.seed("seed"),
                prefix: c.str("materials").to_owned(),
            })
            .into())
        }),
    );
    registry.add(
        NodeDef::new(
            "grass_tuft",
            "plant",
            "A tuft of grass: tapered blades that lean out and arch over, optionally with seed stalks. Carries `flex`.",
        )
        .param(ParamDef::int("blades", 40).range(3.0, 400.0).doc("Blades in the tuft."))
        .param(
            ParamDef::float("height", 0.4)
                .range(0.02, 3.0)
                .doc("Length of the longest blades in metres."),
        )
        .param(
            ParamDef::float("width", 0.012)
                .range(0.001, 0.2)
                .doc("Width of a blade at its base, in metres."),
        )
        .param(
            ParamDef::float("spread", 0.08)
                .range(0.0, 2.0)
                .doc("Radius of the base of the tuft in metres."),
        )
        .param(
            ParamDef::float("droop", 0.5)
                .range(0.0, 1.0)
                .doc("0 stands the blades up, 1 arches them right over."),
        )
        .param(
            ParamDef::int("seed_heads", 0)
                .range(0.0, 30.0)
                .doc("Taller stalks with feathery seed heads."),
        )
        .param(ParamDef::color("color", [0.12, 0.22, 0.05]).doc("Blade colour."))
        .param(ParamDef::color("color2", [0.3, 0.33, 0.1]).doc("Second colour; each blade falls between the two."))
        .param(lod_param())
        .param(prefix_param("grass"))
        .param(ParamDef::int("seed", 0).doc("Changes the tuft."))
        .cook(|c| {
            Ok(herbs::grass_tuft(&herbs::GrassParams {
                blades: c.usize("blades"),
                height: c.f32("height"),
                width: c.f32("width"),
                spread: c.f32("spread"),
                droop: c.f32("droop"),
                seed_heads: c.usize("seed_heads"),
                color: c.vec3("color"),
                color2: c.vec3("color2"),
                lod: c.usize("lod").min(2),
                seed: c.seed("seed"),
                prefix: c.str("materials").to_owned(),
            })
            .into())
        }),
    );
    registry.add(
        NodeDef::new(
            "reed",
            "plant",
            "A stand of reeds or rushes: round stems, long strap leaves and seed heads. Carries `flex`.",
        )
        .param(ParamDef::int("stems", 12).range(1.0, 200.0).doc("Stems in the stand."))
        .param(
            ParamDef::float("height", 2.0)
                .range(0.2, 6.0)
                .doc("Height of the tallest stems in metres."),
        )
        .param(
            ParamDef::float("spread", 0.25)
                .range(0.0, 3.0)
                .doc("Radius of the stand at the ground, in metres."),
        )
        .param(
            ParamDef::choice("head", &["cattail", "plume", "none"])
                .doc("Seed head: the brown sausage of a bulrush, the feathery plume of a common reed, or none."),
        )
        .param(
            ParamDef::float("lean", 0.15)
                .range(0.0, 1.0)
                .doc("How far the outer stems lean out."),
        )
        .param(ParamDef::color("color", [0.14, 0.24, 0.07]).doc("Stem and leaf colour."))
        .param(ParamDef::color("color2", [0.33, 0.34, 0.14]).doc("Second colour; each stem falls between the two."))
        .param(ParamDef::color("head_color", [0.16, 0.09, 0.04]).doc("Colour of the seed heads."))
        .param(lod_param())
        .param(prefix_param("reed"))
        .param(ParamDef::int("seed", 0).doc("Changes the stand."))
        .cook(|c| {
            Ok(herbs::reed(&herbs::ReedParams {
                stems: c.usize("stems"),
                height: c.f32("height"),
                spread: c.f32("spread"),
                head: c.str("head").to_owned(),
                lean: c.f32("lean"),
                color: c.vec3("color"),
                color2: c.vec3("color2"),
                head_color: c.vec3("head_color"),
                lod: c.usize("lod").min(2),
                seed: c.seed("seed"),
                prefix: c.str("materials").to_owned(),
            })
            .into())
        }),
    );
    registry.add(
        NodeDef::new("flower", "plant", "A clump of flowers on leafy stems: daisies, cups like poppies and tulips, or spikes like lavender. Carries `flex`.")
            .param(ParamDef::int("stems", 5).range(1.0, 60.0).doc("Flowering stems in the clump."))
            .param(ParamDef::float("height", 0.35).range(0.03, 2.5).doc("Height of the tallest stems in metres."))
            .param(ParamDef::float("spread", 0.08).range(0.0, 1.0).doc("Radius of the clump at the ground, in metres."))
            .param(ParamDef::choice("kind", &["daisy", "cup", "spike"]).doc("The form of the flower head."))
            .param(ParamDef::int("petals", 13).range(3.0, 40.0).doc("Petals in each flower."))
            .param(ParamDef::float("flower_size", 0.06).range(0.005, 0.5).doc("Diameter of a flower in metres."))
            .param(ParamDef::color("petal_color", [0.9, 0.9, 0.85]).doc("Petal colour."))
            .param(ParamDef::color("centre_color", [0.8, 0.55, 0.05]).doc("Colour of the centre."))
            .param(ParamDef::color("leaf_color", [0.1, 0.22, 0.06]).doc("Stem and leaf colour."))
            .param(lod_param())
            .param(prefix_param("flower"))
            .param(ParamDef::int("seed", 0).doc("Changes the clump."))
            .cook(|c| {
                Ok(herbs::flower(&herbs::FlowerParams {
                    stems: c.usize("stems"),
                    height: c.f32("height"),
                    spread: c.f32("spread"),
                    kind: c.str("kind").to_owned(),
                    petals: c.usize("petals"),
                    flower_size: c.f32("flower_size"),
                    petal_color: c.vec3("petal_color"),
                    centre_color: c.vec3("centre_color"),
                    leaf_color: c.vec3("leaf_color"),
                    lod: c.usize("lod").min(2),
                    seed: c.seed("seed"),
                    prefix: c.str("materials").to_owned(),
                })
                .into())
            }),
    );
}

#[cfg(test)]
mod tests {
    use crate::testing::cook_geometry;
    use std::sync::Arc;
    use wurld_core::{Geometry, Vec3};

    fn one(node: &str) -> Arc<Geometry> {
        cook_geometry(&format!(r#"{{ "out": {node} }}"#))
    }

    fn flex_range(geo: &Geometry) -> (f32, f32) {
        let flex = geo.points().get::<f32>("flex").expect("plants carry flex");
        flex.iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &f| (lo.min(f), hi.max(f)))
    }

    #[test]
    fn tree_has_the_asked_size_and_instanced_leaves() {
        let tree = one(r#"{ "type": "tree", "params": { "height": 10, "crown_width": 0.8, "seed": 3 } }"#);
        let b = tree.bounds();
        assert!(b.max.y > 9.0 && b.max.y < 11.5, "{b:?}");
        assert!(b.size().x > 5.0 && b.size().x < 11.0, "{b:?}");
        assert!(b.min.y < 0.0 && b.min.y > -0.5, "the trunk is rooted just below ground");
        assert_eq!(tree.instances.prototypes().len(), 3, "three shared sprays");
        assert!(tree.instances.len() > 300, "{}", tree.instances.len());
        assert!(tree.num_prims() < 12_000, "{}", tree.num_prims());
        let (lo, hi) = flex_range(&tree);
        assert!(
            lo < 0.02 && hi > 0.8,
            "flex runs from the root to the twigs: {lo}..{hi}"
        );
        assert!(tree.instances.attribs.has("flex") && tree.instances.attribs.has("Cd"));
        // Leaves are real geometry with their own material.
        let spray = &tree.instances.prototypes()[0];
        assert!(spray.num_prims() > 60);
        assert!(spray.materials.keys().any(|k| k.starts_with("tree/leaf-")));
        assert!(tree.materials.keys().any(|k| k.starts_with("tree/bark-")));
        assert_eq!(tree.collect_materials().unwrap().len(), 3, "bark, twig and leaf");
    }

    #[test]
    fn tree_is_deterministic_and_seeded() {
        let graph = |seed: u32| format!(r#"{{ "type": "tree", "params": {{ "height": 6, "seed": {seed} }} }}"#);
        let (a, b, c) = (one(&graph(1)), one(&graph(1)), one(&graph(2)));
        assert_eq!(a.positions(), b.positions());
        assert_eq!(a.instances.transforms(), b.instances.transforms());
        assert_ne!(a.positions(), c.positions());
    }

    #[test]
    fn tree_habits_differ() {
        let pine = one(
            r#"{ "type": "tree", "params": { "height": 15, "crown_shape": "cone", "crown_width": 0.4, "crown_base": 0.2, "branch_angle": 85, "whorl": 5, "branches": 40, "levels": 2, "leaf_shape": "needle" } }"#,
        );
        let fig = one(
            r#"{ "type": "tree", "params": { "height": 15, "crown_shape": "dome", "crown_width": 1.4, "crown_base": 0.15, "fork_height": 0.15, "forks": 4, "buttress": 1, "trunk_radius": 0.8 } }"#,
        );
        let (p, f) = (pine.bounds().size(), fig.bounds().size());
        assert!(p.x < 9.0 && f.x > 13.0, "pine {p}, fig {f}");
        // Buttress fins widen the base well beyond the trunk radius.
        let base: f32 = fig
            .positions()
            .iter()
            .filter(|q| q.y.abs() < 0.3)
            .map(|q| (q.x * q.x + q.z * q.z).sqrt())
            .fold(0.0, f32::max);
        assert!(base > 1.3, "{base}");
        // A pine's top is narrow: the highest sprays sit near the axis.
        let top = pine
            .instances
            .transforms()
            .iter()
            .map(|m| m.w_axis.truncate())
            .filter(|q| q.y > 13.0);
        assert!(top.clone().count() > 0 && top.into_iter().all(|q| (q.x * q.x + q.z * q.z).sqrt() < 2.5));
        let shrub = one(
            r#"{ "type": "tree", "params": { "height": 1.5, "stems": 5, "crown_base": 0.1, "crown_width": 1.2, "trunk_radius": 0.05, "levels": 2, "spray_length": 0.2, "leaf_length": 0.05, "leaf_width": 0.025 } }"#,
        );
        assert!(
            shrub.bounds().max.y < 2.0 && shrub.bounds().size().x > 1.0 && shrub.bounds().min.y > -0.1,
            "{:?}",
            shrub.bounds()
        );
    }

    #[test]
    fn lod_reduces_geometry() {
        let graph = |lod: u32| format!(r#"{{ "type": "tree", "params": {{ "height": 10, "lod": {lod} }} }}"#);
        let count = |geo: &Geometry| geo.num_prims() + geo.instances.len() * geo.instances.prototypes()[0].num_prims();
        let (full, half, far) = (one(&graph(0)), one(&graph(1)), one(&graph(2)));
        assert!(
            count(&half) * 2 < count(&full),
            "{:?} {} vs {:?} {}",
            half.stats(),
            half.instances.prototypes()[0].num_prims(),
            full.stats(),
            full.instances.prototypes()[0].num_prims()
        );
        assert!(count(&far) * 2 < count(&half), "{} vs {}", count(&far), count(&half));
        assert!((far.bounds().max.y - full.bounds().max.y).abs() < 1.5);
    }

    #[test]
    fn custom_foliage_is_instanced() {
        let geo = cook_geometry(
            r#"{ "leafy": { "type": "leaf_spray", "params": { "leaf_shape": "round", "materials": "mine" } },
                 "out": { "type": "tree", "inputs": { "foliage": "leafy" }, "params": { "height": 5 } } }"#,
        );
        assert_eq!(geo.instances.prototypes().len(), 1);
        assert!(
            geo.collect_materials()
                .unwrap()
                .keys()
                .any(|k| k.starts_with("mine/leaf-"))
        );
    }

    #[test]
    fn leaves_sprays_and_fronds_are_real_geometry() {
        let leaf = one(r#"{ "type": "leaf", "params": { "length": 0.2, "width": 0.1, "fold": 0, "curl": 0 } }"#);
        let b = leaf.bounds();
        assert!(
            (b.max.y - 0.2).abs() < 1e-5 && (b.size().x - 0.1).abs() < 0.02 && b.size().z < 1e-5,
            "{b:?}"
        );
        assert!(
            (0..leaf.num_prims()).all(|i| leaf.prim_area_normal(i).z > 0.0),
            "the upper face looks to +Z"
        );
        assert!(leaf.materials.values().all(|m| m.double_sided && m.subsurface > 0.0));

        let spray = one(r#"{ "type": "leaf_spray", "params": { "leaves": 8, "side_twigs": 2 } }"#);
        assert!(spray.num_prims() > 100 && spray.bounds().max.y > 0.4);
        assert_eq!(spray.materials.len(), 2);
        let sparse = one(r#"{ "type": "leaf_spray", "params": { "leaves": 8, "side_twigs": 2, "lod": 2 } }"#);
        assert!(sparse.num_prims() * 4 < spray.num_prims());

        let frond = one(r#"{ "type": "frond", "params": { "length": 3, "rise": 45, "arch": 90 } }"#);
        let b = frond.bounds();
        assert!(b.max.x > 1.8 && b.max.y > 0.8 && b.min.x > -0.6, "{b:?}");
        assert!(b.size().z > 0.8, "leaflets spread to both sides");
        let (lo, hi) = flex_range(&frond);
        assert!(lo <= 0.25 && hi == 1.0);
        let fan = one(r#"{ "type": "frond", "params": { "kind": "fan", "length": 2, "leaflets": 20 } }"#);
        assert!(fan.bounds().size().z > 1.0);
    }

    #[test]
    fn palm_and_fern() {
        let palm =
            one(r#"{ "type": "palm", "params": { "height": 9, "crownshaft": 1, "fronds": 12, "frond_length": 3 } }"#);
        let b = palm.bounds();
        assert!(b.max.y > 9.5 && b.max.y < 13.5 && b.size().x > 3.5, "{b:?}");
        assert_eq!((palm.instances.len(), palm.instances.prototypes().len()), (12, 3));
        assert!(palm.group(wurld_core::AttribClass::Prim, "crownshaft").is_some());
        let fern = one(
            r#"{ "type": "palm", "params": { "height": 0, "fronds": 16, "frond_length": 0.9, "taper": 1, "leaflets": 18 } }"#,
        );
        assert_eq!(fern.num_prims(), 0, "a rosette has no trunk");
        let b = fern.bounds();
        assert!(
            b.max.y < 1.0 && b.max.y > 0.2 && b.size().x > 1.0 && b.min.y > -0.5,
            "{b:?}"
        );
    }

    #[test]
    fn grass_reeds_and_flowers() {
        let tuft = one(r#"{ "type": "grass_tuft", "params": { "height": 0.5, "blades": 30, "seed_heads": 3 } }"#);
        let b = tuft.bounds();
        assert!(b.max.y > 0.35 && b.max.y < 0.85 && b.min.y > -0.01, "{b:?}");
        assert_eq!(flex_range(&tuft), (0.0, 1.0));
        assert!(tuft.prims().has("Cd"), "blades vary in colour");
        let far = one(r#"{ "type": "grass_tuft", "params": { "height": 0.5, "blades": 30, "lod": 2 } }"#);
        assert!(far.num_prims() * 4 < tuft.num_prims());

        for head in ["cattail", "plume", "none"] {
            let reed = one(&format!(
                r#"{{ "type": "reed", "params": {{ "height": 2, "head": "{head}" }} }}"#
            ));
            let b = reed.bounds();
            assert!(b.max.y > 1.7 && b.max.y < 2.5 && b.min.y > -1e-3, "{head}: {b:?}");
            assert_eq!(
                reed.group(wurld_core::AttribClass::Prim, "head").is_some(),
                head != "none"
            );
        }
        for kind in ["daisy", "cup", "spike"] {
            let flower = one(&format!(
                r#"{{ "type": "flower", "params": {{ "kind": "{kind}", "height": 0.4 }} }}"#
            ));
            let b = flower.bounds();
            assert!(b.max.y > 0.25 && b.max.y < 0.55, "{kind}: {b:?}");
            assert_eq!(flower.materials.len(), 3);
            let petals = flower.group(wurld_core::AttribClass::Prim, "petal").unwrap();
            assert!(petals.iter().sum::<i32>() > 20, "{kind}");
        }
        assert_ne!(
            one(r#"{ "type": "flower", "params": { "seed": 1 } }"#).positions(),
            one(r#"{ "type": "flower", "params": { "seed": 2 } }"#).positions()
        );
        let _ = Vec3::ZERO;
    }
}
