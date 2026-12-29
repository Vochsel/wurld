//! Vegetation: trees, palms, ferns, grasses, reeds and flowers.
//!
//! Every plant carries the point attribute `flex`, the wind weight: 0 where
//! the plant is anchored and 1 at leaf tips. Animation nodes sway points and
//! instances by it. Leaves are real geometry, and crowns instance a few
//! shared sprays or fronds, so a tree is cheap to store and to copy.

mod bark;
mod cover;
mod foliage;
mod grow;
mod herbs;
mod leaves;
mod skin;
mod species;
mod tree;
mod wind;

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

/// Maps items to results, on every core when the `parallel` feature is on.
/// The results come back in the order of the items either way.
pub(crate) fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(usize, &T) -> R + Sync) -> Vec<R> {
    #[cfg(feature = "parallel")]
    {
        use rayon::prelude::*;
        items.par_iter().enumerate().map(|(i, item)| f(i, item)).collect()
    }
    #[cfg(not(feature = "parallel"))]
    {
        items.iter().enumerate().map(|(i, item)| f(i, item)).collect()
    }
}

/// Grows and meshes a tree. Shared by the node and its tests.
pub(crate) fn grow_tree(
    species: &species::Species,
    grow: &grow::GrowParams,
    skin: &skin::SkinParams,
) -> (Geometry, skin::TreeStats) {
    let skeleton = grow::grow(species, grow);
    let (mut geo, stats) = skin::skin(&skeleton, species, skin);
    let detail = geo.attribs_mut(wurld_core::AttribClass::Detail);
    let set_i = |detail: &mut wurld_core::AttribSet, name: &str, v: usize| {
        detail.set(name, vec![v as i32]).expect("one value");
    };
    set_i(detail, "tree_nodes", stats.nodes);
    set_i(detail, "tree_wood_triangles", stats.wood_triangles);
    set_i(detail, "tree_leaf_triangles", stats.leaf_triangles);
    set_i(detail, "tree_leaf_clusters", stats.leaf_instances);
    detail.set("tree_height", vec![stats.height]).expect("one value");
    detail.set_constant_str("tree_species", species.name);
    detail
        .set("tree_trunk_radius", vec![stats.trunk_radius])
        .expect("one value");
    (geo, stats)
}

fn keys_param(name: &str, default: &str, doc: &str) -> ParamDef {
    ParamDef::string(name, default).doc(doc)
}

pub fn register(registry: &mut Registry) {
    let mut time = ParamDef::float("time", 0.0)
        .doc("Seconds into the weather. The default follows the film; set a number to hold a moment.");
    time.default = wurld_graph::ParamSpec::Expr("$T".to_owned());
    registry.add(
        NodeDef::new(
            "wind",
            "motion",
            "Wind, as a function of time. Trees from `tree_grow` bend limb by limb, each limb at its own natural frequency, with leaf flutter; loose plants bend by their `flex`; packed copies lean with the gust passing over them, rigged ones sharing a few bent variants. Speed, direction, gustiness and turbulence are numbers or keys over time (`0:3 5:16` is 3 m/s at 0 s rising to 16 m/s at 5 s). Writes `v` on points and `v` and `w` on instances for motion blur.",
        )
        .input("geometry", ValueType::Geometry)
        .param(time)
        .param(keys_param("speed", "5", "Mean wind speed in metres per second: a number, or keys as `seconds:value`. 3 is a light breeze, 8 fresh, 14 a gale, 20 a storm."))
        .param(keys_param("direction", "90", "Compass bearing the wind blows towards, in degrees: a number or keys."))
        .param(keys_param("gustiness", "0.5", "0 is steady; 1 swings between lulls and gusts of twice the mean. A number or keys."))
        .param(keys_param("turbulence", "0.5", "0 is smooth flow; 1 is rough air that shakes twigs and leaves. A number or keys."))
        .param(ParamDef::float("gust_size", 30.0).range(2.0, 300.0).doc("Distance between gusts as they travel across the land, in metres."))
        .param(ParamDef::float("strength", 1.0).range(0.0, 4.0).doc("Scales how far everything bends: below 1 for stiff plants."))
        .param(ParamDef::float("flutter", 1.0).range(0.0, 3.0).doc("Scales the quick movement of leaves and blades."))
        .param(ParamDef::float("lean", 1.0).range(0.0, 3.0).doc("Scales how far packed copies lean about their base."))
        .param(ParamDef::int("variants", 3).range(1.0, 8.0).doc("Packed trees share this many bent copies of each prototype, out of step with each other. More costs time each frame."))
        .param(ParamDef::float("shutter", 1.0 / 48.0).range(0.0, 0.1).doc("Seconds over which velocities are measured: the renderer's shutter. 0 writes no velocities."))
        .param(ParamDef::int("seed", 0).doc("Changes the pattern of gusts."))
        .time_dependent()
        .cook(|c| {
            let channel = |name: &str| -> Result<wind::Keys, wurld_graph::CookError> {
                wind::Keys::parse(c.str(name)).map_err(|e| format!("parameter `{name}`: {e}").into())
            };
            let field = wind::Wind {
                speed: channel("speed")?,
                direction: channel("direction")?,
                gustiness: channel("gustiness")?,
                turbulence: channel("turbulence")?,
                gust_size: c.f32("gust_size"),
                seed: c.seed("seed"),
            };
            let geo = c.geometry("geometry")?;
            Ok(wind::apply(
                &geo,
                &field,
                &wind::Blow {
                    time: c.f32("time"),
                    strength: c.f32("strength"),
                    flutter: c.f32("flutter"),
                    lean: c.f32("lean"),
                    variants: c.usize("variants"),
                    shutter: c.f32("shutter"),
                },
            )
            .into())
        }),
    );
    registry.add(
        NodeDef::new(
            "tree_grow",
            "plant",
            "Grows a tree year by year from a seed: buds compete for light, the leader dominates, shaded branches are shed and leave stubs, limbs thicken by the pipe model and sag. `age` gives every stage of one tree. Limbs are continuous meshes with collars, root flare and bark relief; leaves are instanced clusters. Carries the wind rig that `wind` bends.",
        )
        .param(ParamDef::choice("species", &species::NAMES).doc("The species preset: habit, bark and leaves."))
        .param(ParamDef::float("age", 40.0).range(1.0, 250.0).doc("Age in years. The same seed at a greater age is the same tree, older."))
        .param(ParamDef::float("height", 0.0).range(0.0, 80.0).doc("Height in metres the tree should have at this age. 0 lets the species decide."))
        .param(ParamDef::float("vigor", 1.0).range(0.3, 2.0).doc("Scales the species' size: a poor or a rich site. Ignored when `height` is set."))
        .param(ParamDef::float("crowding", 0.0).range(0.0, 1.0).doc("0 is a tree in the open with a wide low crown; 1 is hemmed in by neighbours, tall and bare below."))
        .param(ParamDef::float("gnarl", 1.0).range(0.0, 3.0).doc("Scales how much limbs wander."))
        .param(ParamDef::float("lean", 0.0).range(0.0, 0.6).doc("How far the trunk leans off vertical."))
        .param(ParamDef::float("foliage", 1.0).range(0.0, 1.0).doc("Fraction of the leaves kept. 0 is a bare winter tree."))
        .param(ParamDef::float("bloom", 0.0).range(0.0, 1.0).doc("Fraction of the sunlit sprays in flower: a poinciana in its summer flush is 0.7. Broadleaves only."))
        .param(ParamDef::color("bloom_color", [0.78, 0.11, 0.02]).doc("Colour of the flowers."))
        .param(ParamDef::float("detail", 1.0).range(0.25, 3.0).doc("Fineness of the bark mesh at `lod` 0."))
        .param(ParamDef::int("lod", 0).range(0.0, 3.0).doc("Level of detail: 0 hero (bark relief, every twig and leaf), 1 mid, 2 far (small twigs dropped, a third of the leaf clusters, enlarged), 3 distant (a few thousand polygons). All share one silhouette and colour."))
        .param(prefix_param("tree"))
        .param(ParamDef::int("seed", 0).doc("Changes the tree."))
        .cook(|c| {
            let species = species::Species::named(c.str("species"));
            let age = c.f32("age").clamp(1.0, 400.0);
            let mut species = species;
            species::dev_tweak(&mut species); // DEVTWEAK
            let natural = grow::height_at(&species, age, 1.0).max(0.05);
            let vigor = if c.f32("height") > 0.0 {
                (c.f32("height") / natural).clamp(0.05, 20.0)
            } else {
                c.f32("vigor")
            };
            let lod = c.usize("lod").min(3);
            let (geo, _) = grow_tree(
                &species,
                &grow::GrowParams {
                    age: age.round() as u16,
                    seed: c.seed("seed"),
                    crowding: c.f32("crowding"),
                    vigor,
                    gnarl: c.f32("gnarl"),
                    lean: c.f32("lean"),
                    budget: 500_000,
                    yearly: 30_000,
                },
                &skin::SkinParams {
                    lod,
                    detail: c.f32("detail"),
                    foliage: c.f32("foliage"),
                    bloom: c.f32("bloom"),
                    bloom_color: c.vec3("bloom_color"),
                    prefix: c.str("materials").to_owned(),
                    seed: c.seed("seed"),
                },
            );
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "ground_cover",
            "plant",
            "Covers ground with instanced clumps: mown turf, meadow grass with seed heads and wildflowers, rough, leaf litter with twigs, moss cushions, ferns, reeds, or a mixed forest floor. A few clumps are built at life size and copied over the wired surface (or a flat square), thinned in patches and by a mask. Clumps carry `flex`, so `wind` leans every copy with the gust passing over it.",
        )
        .optional_input("surface", ValueType::Geometry)
        .param(ParamDef::choice("kind", &cover::KINDS).doc("What grows: `meadow`, `turf` (mown, 3 to 4 cm), `rough` (coarse tussocky grass), `wildflowers`, `litter` (fallen leaves and twigs), `moss`, `ferns`, `reeds`, or `forest_floor` (litter, moss, ferns and thin grass together)."))
        .param(ParamDef::float("density", 1.0).range(0.0, 8.0).doc("Scales the number of clumps for each square metre. 1 closes the ground for the kind."))
        .param(ParamDef::float("height", 0.0).range(0.0, 4.0).doc("Height of the cover in metres. 0 takes the kind's own: turf 0.035, meadow 0.42, ferns 0.55, reeds 1.2."))
        .param(ParamDef::float("size", 10.0).range(0.1, 2000.0).doc("Side of the flat square covered when no surface is wired, in metres."))
        .param(ParamDef::float("patchiness", 0.0).range(0.0, 1.0).doc("0 covers evenly; 1 leaves bare ground between patches."))
        .param(ParamDef::float("patch_size", 3.0).range(0.05, 200.0).doc("Width of the patches in metres. Also the scale at which height and colour drift."))
        .param(ParamDef::float("flowers", 0.06).range(0.0, 1.0).doc("Fraction of a meadow's clumps that are wildflowers."))
        .param(ParamDef::color("tint", [1.0, 1.0, 1.0]).doc("Multiplies the colours: below 1 in red and green for a wetter, darker sward; warmer for late summer."))
        .param(ParamDef::string("mask", "").doc("Name of a number attribute on the surface's points, 0 to 1, that thins the cover: 0 leaves the ground bare. Empty covers everything."))
        .param(ParamDef::int("lod", 0).range(0.0, 3.0).doc("Level of detail: 0 close (every blade), 1 mid, 2 far and 3 distant, each with fewer, wider blades covering the same ground in the same colour."))
        .param(ParamDef::int("limit", 400_000).range(0.0, 5_000_000.0).doc("Most clumps placed, however large the surface."))
        .param(prefix_param("cover"))
        .param(ParamDef::int("seed", 0).doc("Changes the clumps and where they stand."))
        .cook(|c| {
            let surface = c.opt::<Arc<Geometry>>("surface")?;
            let geo = cover::ground_cover(
                surface.as_deref(),
                &cover::CoverParams {
                    kind: c.str("kind").to_owned(),
                    density: c.f32("density"),
                    height: c.f32("height"),
                    size: c.f32("size"),
                    patchiness: c.f32("patchiness"),
                    patch_size: c.f32("patch_size"),
                    flowers: c.f32("flowers"),
                    tint: c.vec3("tint"),
                    color: Vec3::ONE,
                    color2: Vec3::ONE,
                    mask: c.str("mask").to_owned(),
                    lod: c.usize("lod").min(3),
                    limit: c.usize("limit"),
                    seed: c.seed("seed"),
                    prefix: c.str("materials").to_owned(),
                },
            )?;
            Ok(geo.into())
        }),
    );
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

    fn grown(species: &str, age: u32, lod: u32, seed: u32) -> Arc<Geometry> {
        one(&format!(
            r#"{{ "type": "tree_grow", "params": {{ "species": "{species}", "age": {age}, "lod": {lod}, "seed": {seed} }} }}"#
        ))
    }

    fn detail_i(geo: &Geometry, name: &str) -> i32 {
        geo.attribs(wurld_core::AttribClass::Detail)
            .get::<i32>(name)
            .expect(name)[0]
    }

    fn detail_f(geo: &Geometry, name: &str) -> f32 {
        geo.attribs(wurld_core::AttribClass::Detail)
            .get::<f32>(name)
            .expect(name)[0]
    }

    #[test]
    fn tree_grow_ages_one_tree() {
        let ages = [3, 8, 16].map(|age| grown("english-oak", age, 2, 4));
        let heights = ages.clone().map(|g| detail_f(&g, "tree_height"));
        let trunks = ages.clone().map(|g| detail_f(&g, "tree_trunk_radius"));
        let nodes = ages.clone().map(|g| detail_i(&g, "tree_nodes"));
        assert!(
            heights[0] > 0.5 && heights[0] < heights[1] && heights[1] < heights[2],
            "{heights:?}"
        );
        assert!(heights[2] > 5.0 && heights[2] < 14.0, "{heights:?}");
        assert!(trunks[0] < trunks[1] && trunks[1] < trunks[2], "{trunks:?}");
        assert!(trunks[2] > 0.05 && trunks[2] < 0.4, "{trunks:?}");
        assert!(nodes[0] < nodes[1] && nodes[1] < nodes[2], "{nodes:?}");
        // The crown spreads: an old tree is wider than a young one is tall.
        assert!(ages[2].bounds().size().x > 2.0 * ages[0].bounds().size().x);
        // Rooted just below the ground, leaves instanced and tinted.
        let b = ages[2].bounds();
        assert!(b.min.y < 0.0 && b.min.y > -1.0, "{b:?}");
        assert!(ages[2].instances.len() > 200, "{}", ages[2].instances.len());
        assert!(ages[2].instances.attribs.has("Cd") && ages[2].instances.attribs.has("wind_joint"));
        assert!(ages[2].materials.keys().any(|k| k.starts_with("tree/bark-")));
    }

    #[test]
    fn tree_grow_is_deterministic_and_seeded() {
        let (a, b, c) = (
            grown("silver-birch", 10, 1, 7),
            grown("silver-birch", 10, 1, 7),
            grown("silver-birch", 10, 1, 8),
        );
        assert_eq!(a.positions(), b.positions());
        assert_eq!(a.instances.transforms(), b.instances.transforms());
        assert_ne!(a.positions(), c.positions());
    }

    #[test]
    fn tree_grow_levels_of_detail_share_a_silhouette() {
        let lods = [0, 1, 2, 3].map(|lod| grown("english-oak", 14, lod, 2));
        let triangles = lods
            .clone()
            .map(|g| detail_i(&g, "tree_wood_triangles") + detail_i(&g, "tree_leaf_triangles"));
        assert!(
            triangles.windows(2).all(|w| w[1] * 3 < w[0] * 2),
            "each level well under the one before: {triangles:?}"
        );
        assert!(triangles[0] > 100 * triangles[3], "{triangles:?}");
        let full = lods[0].bounds();
        for (lod, geo) in lods.iter().enumerate() {
            let b = geo.bounds();
            let slack = 0.12 * full.size().max_element();
            assert!(
                (b.min - full.min).abs().max_element() < slack && (b.max - full.max).abs().max_element() < slack,
                "lod {lod}: {b:?} against {full:?}"
            );
        }
    }

    #[test]
    fn tree_grow_height_overrides_the_species() {
        let tree =
            one(r#"{ "type": "tree_grow", "params": { "species": "eucalyptus", "age": 12, "height": 6, "lod": 3 } }"#);
        let top = tree.bounds().max.y;
        assert!(top > 4.5 && top < 7.0, "{top}");
    }

    #[test]
    fn every_species_grows_and_they_differ() {
        let mut shapes = Vec::new();
        for name in super::species::NAMES {
            let tree = grown(name, 12, 3, 1);
            let size = tree.bounds().size();
            assert!(size.y > 0.5 && size.y < 30.0, "{name}: {size}");
            assert!(!tree.instances.is_empty(), "{name} has leaves");
            assert!(tree.num_prims() > 20, "{name}");
            shapes.push((name, size.x / size.y));
        }
        let ratio = |n: &str| shapes.iter().find(|(name, _)| *name == n).unwrap().1;
        assert!(
            ratio("spruce") < ratio("english-oak"),
            "a spruce is narrower than an oak: {shapes:?}"
        );
        assert!(ratio("silver-birch") < ratio("poinciana"), "{shapes:?}");
    }

    fn blown(tree: &str, time: f32, speed: &str) -> Arc<Geometry> {
        cook_geometry(&format!(
            r#"{{ "tree": {tree},
                 "out": {{ "type": "wind", "inputs": {{ "geometry": "tree" }}, "params": {{ "time": {time}, "speed": "{speed}", "direction": "90" }} }} }}"#
        ))
    }

    const YOUNG_OAK: &str =
        r#"{ "type": "tree_grow", "params": { "species": "english-oak", "age": 12, "lod": 2, "seed": 2 } }"#;

    #[test]
    fn wind_bends_a_tree_downwind_and_is_still_in_calm() {
        let rest = one(YOUNG_OAK);
        assert!(rest.points().has("wind_joint") && rest.points().has("wind_data"));
        assert!(detail_i(&rest, "wind_joints") > 10);
        let calm = blown(YOUNG_OAK, 3.0, "0");
        let gale = blown(YOUNG_OAK, 3.0, "16");
        assert_eq!(calm.num_points(), rest.num_points());
        let moved = |geo: &Geometry| -> (f32, f32) {
            let mut sum = Vec3::ZERO;
            let mut most = 0.0f32;
            for (p, q) in geo.positions().iter().zip(rest.positions()) {
                sum += *p - *q;
                most = most.max(p.distance(*q));
            }
            (sum.x / geo.num_points() as f32, most)
        };
        let (_, calm_most) = moved(&calm);
        assert!(calm_most < 0.01, "no wind, no movement: {calm_most}");
        let (mean_x, most) = moved(&gale);
        assert!(mean_x > 0.03, "bends towards +X, the way the wind blows: {mean_x}");
        assert!(
            most > 0.2 && most < 6.0,
            "twigs move furthest, and stay attached: {most}"
        );
        // The foot of the trunk stays put.
        let foot = rest
            .positions()
            .iter()
            .enumerate()
            .filter(|(_, p)| p.y < 0.05 && p.length() < 0.5)
            .map(|(i, p)| p.distance(gale.positions()[i]))
            .fold(0.0f32, f32::max);
        assert!(foot < 0.02, "{foot}");
        // Leaves ride their limbs.
        assert_eq!(gale.instances.len(), rest.instances.len());
        assert_ne!(gale.instances.transforms(), rest.instances.transforms());
    }

    #[test]
    fn wind_velocities_match_the_motion() {
        let shutter = 1.0 / 48.0;
        let (a, b) = (
            blown(YOUNG_OAK, 2.0, "0:4 4:18"),
            blown(YOUNG_OAK, 2.0 + shutter, "0:4 4:18"),
        );
        let v = a.points().get::<Vec3>("v").expect("points carry v");
        let mut worst = 0.0f32;
        let mut fastest = 0.0f32;
        for (i, velocity) in v.iter().enumerate() {
            let predicted = a.positions()[i] + *velocity * shutter;
            worst = worst.max(predicted.distance(b.positions()[i]));
            fastest = fastest.max(velocity.length());
        }
        assert!(fastest > 0.05 && fastest < 40.0, "{fastest} m/s");
        assert!(worst < 0.004, "P + v * shutter lands on the next pose: {worst}");
        assert!(a.instances.attribs.has("v") && a.instances.attribs.has("w"));
        // Any frame is evaluated directly: the same time gives the same pose.
        let again = blown(YOUNG_OAK, 2.0, "0:4 4:18");
        assert_eq!(a.positions(), again.positions());
    }

    #[test]
    fn wind_rejects_bad_keys() {
        let message = crate::testing::cook_error(
            r#"{ "tree": { "type": "grass_tuft" },
                 "out": { "type": "wind", "inputs": { "geometry": "tree" }, "params": { "speed": "fast" } } }"#,
        );
        assert!(message.contains("speed"), "{message}");
    }

    fn cover(params: &str) -> Arc<Geometry> {
        one(&format!(r#"{{ "type": "ground_cover", "params": {{ {params} }} }}"#))
    }

    #[test]
    fn ground_cover_scatters_instanced_clumps() {
        let meadow = cover(r#""kind": "meadow", "size": 8, "seed": 2"#);
        assert_eq!(meadow.num_prims(), 0, "nothing but instances");
        let count = meadow.instances.len();
        assert!(count > 400 && count < 700, "about nine clumps a square metre: {count}");
        assert!(meadow.instances.prototypes().len() >= 5, "grass and flowers");
        let b = meadow.bounds();
        assert!(b.max.y > 0.3 && b.max.y < 0.9, "knee high, not oversized: {b:?}");
        assert!(b.min.x > -5.0 && b.max.x < 5.0 && b.min.y > -0.01, "{b:?}");
        let again = cover(r#""kind": "meadow", "size": 8, "seed": 2"#);
        assert_eq!(meadow.instances.transforms(), again.instances.transforms());
        let dense = cover(r#""kind": "meadow", "size": 8, "seed": 2, "density": 2"#);
        assert!(dense.instances.len() > count * 3 / 2);
        let patchy = cover(r#""kind": "meadow", "size": 8, "seed": 2, "patchiness": 1"#);
        assert!(patchy.instances.len() < count * 4 / 5 && patchy.instances.len() > count / 10);
        for prototype in meadow.instances.prototypes() {
            let (lo, hi) = flex_range(prototype);
            assert!(lo < 0.05 && hi > 0.8, "clumps bend from the root: {lo}..{hi}");
        }
    }

    #[test]
    fn ground_cover_kinds_have_their_own_heights() {
        let top = |kind: &str| cover(&format!(r#""kind": "{kind}", "size": 4"#)).bounds().max.y;
        let (turf, litter, ferns, reeds) = (top("turf"), top("litter"), top("ferns"), top("reeds"));
        assert!(turf > 0.02 && turf < 0.07, "mown: {turf}");
        assert!(litter < 0.15, "{litter}");
        assert!(ferns > 0.2 && ferns < 0.9, "{ferns}");
        assert!(
            reeds > 1.0 && reeds < 2.4,
            "reeds reach a person's shoulder, not the eaves: {reeds}"
        );
        for kind in super::cover::KINDS {
            let near = cover(&format!(r#""kind": "{kind}", "size": 3"#));
            let far = cover(&format!(r#""kind": "{kind}", "size": 3, "lod": 3"#));
            let triangles = |g: &Geometry| g.instances.prototypes().iter().map(|p| p.num_prims()).sum::<usize>();
            assert!(!near.instances.is_empty(), "{kind}");
            assert!(
                triangles(&far) * 2 < triangles(&near),
                "{kind}: {} against {}",
                triangles(&far),
                triangles(&near)
            );
        }
    }

    #[test]
    fn ground_cover_follows_a_surface_and_its_mask() {
        let graph = |mask: &str| {
            format!(
                r#"{{ "hill": {{ "type": "grid", "params": {{ "size": [6, 0, 6], "columns": 6, "rows": 6 }} }},
                     "lifted": {{ "type": "transform", "inputs": {{ "in": "hill" }}, "params": {{ "translate": [0, 5, 0] }} }},
                     "out": {{ "type": "ground_cover", "inputs": {{ "surface": "lifted" }}, "params": {{ "kind": "turf", "mask": "{mask}" }} }} }}"#
            )
        };
        let turf = cook_geometry(&graph(""));
        let b = turf.bounds();
        assert!(b.min.y > 4.9 && b.max.y < 5.2, "{b:?}");
        assert!(turf.instances.len() > 1000);
        let message = crate::testing::cook_error(&graph("nothing"));
        assert!(message.contains("nothing"), "{message}");
    }

    #[test]
    fn wind_leans_ground_cover_with_velocities() {
        let graph = |speed: &str| {
            format!(
                r#"{{ "grass": {{ "type": "ground_cover", "params": {{ "kind": "meadow", "size": 3 }} }},
                     "out": {{ "type": "wind", "inputs": {{ "geometry": "grass" }}, "params": {{ "time": 1.5, "speed": "{speed}" }} }} }}"#
            )
        };
        let (calm, windy) = (cook_geometry(&graph("0")), cook_geometry(&graph("9")));
        assert_eq!(calm.instances.len(), windy.instances.len());
        assert_ne!(calm.instances.transforms(), windy.instances.transforms());
        let w = windy.instances.attribs.get::<Vec3>("w").expect("instances carry w");
        assert!(w.iter().any(|w| w.length() > 0.01), "the clumps are rocking");
        assert!(windy.instances.attribs.has("v"));
        // Clumps lean downwind (towards +X at a bearing of 90) about their roots.
        let lean: f32 = windy
            .instances
            .transforms()
            .iter()
            .map(|m| m.transform_vector3(Vec3::Y).x)
            .sum::<f32>()
            / windy.instances.len() as f32;
        assert!(lean > 0.02, "{lean}");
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
