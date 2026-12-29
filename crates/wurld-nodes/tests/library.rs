//! Cooks everything in `library/`: every asset with its default parameters,
//! every place, and every shot of every story a place lists.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use wurld_anim::Story;
use wurld_core::Vec3;
use wurld_graph::{AssetResolver, CookContext, Evaluator, FsResolver, Graph, GraphKind, ParamSpec, Value};

fn library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library")
}

fn evaluator() -> Evaluator {
    let mut evaluator = Evaluator::new(Arc::new(wurld_nodes::registry()), Arc::new(FsResolver::new(library())));
    evaluator.validate = true;
    evaluator
}

fn places() -> Vec<(PathBuf, Arc<Graph>)> {
    let mut places = Vec::new();
    for entry in std::fs::read_dir(library().join("places")).unwrap() {
        let folder = entry.unwrap().path();
        let file = folder.join("place.json");
        let graph = Graph::from_json(&std::fs::read_to_string(&file).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        assert_eq!(graph.kind, GraphKind::Place, "{}", file.display());
        assert_eq!(
            Some(graph.meta.id.as_str()),
            folder.file_name().unwrap().to_str(),
            "a place's id is its folder name"
        );
        places.push((folder, Arc::new(graph)));
    }
    assert!(!places.is_empty());
    places
}

#[test]
fn every_asset_cooks_to_valid_geometry() {
    let resolver = FsResolver::new(library());
    let mut evaluator = evaluator();
    let ids = resolver.list();
    assert!(ids.contains(&"rock/boulder".to_owned()));
    for id in ids {
        let graph = resolver.resolve(&id).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(graph.kind, GraphKind::Asset, "{id}");
        let meta = &graph.meta;
        assert_eq!(
            Some(meta.category.as_str()),
            id.split('/').next(),
            "{id}: the category is the first part of the id"
        );
        assert!(
            !meta.name.is_empty() && !meta.licence.is_empty() && !meta.description.is_empty(),
            "{id}: fill in the header"
        );
        let cooked = evaluator
            .cook(&graph, &CookContext::default())
            .unwrap_or_else(|e| panic!("{id}: {e}"));
        let Value::Geometry(geometry) = cooked.value else {
            panic!("{id}: an asset's output is geometry")
        };
        assert!(!geometry.is_empty(), "{id}: empty");
        if let Some(hint) = meta.bounds {
            let real = geometry.bounds();
            let slack = hint.size().max_element() * 0.25;
            assert!(
                (real.min - hint.min).abs().max_element() < slack && (real.max - hint.max).abs().max_element() < slack,
                "{id}: bounds are {real:?}, the header says {hint:?}"
            );
        }
    }
}

#[test]
fn boulder_follows_its_parameters() {
    let graph = FsResolver::new(library()).resolve("rock/boulder").unwrap();
    let mut evaluator = evaluator();
    let mut cook = |overrides: &[(&str, f64)]| {
        let overrides = overrides
            .iter()
            .map(|(k, v)| (k.to_string(), ParamSpec::Num(*v)))
            .collect();
        match evaluator
            .cook(
                &graph,
                &CookContext {
                    overrides,
                    ..Default::default()
                },
            )
            .unwrap()
            .value
        {
            Value::Geometry(geometry) => geometry,
            _ => unreachable!(),
        }
    };
    let (plain, big, other) = (cook(&[]), cook(&[("size", 3.0)]), cook(&[("seed", 1.0)]));
    assert_eq!(plain.num_prims(), 6 * 6 * 6);
    assert!(
        (big.bounds().size().x / plain.bounds().size().x - 3.0).abs() < 0.2,
        "size scales the stone"
    );
    assert_ne!(plain.positions(), other.positions(), "the seed changes the shape");
    assert_eq!(plain.materials["rock/boulder"].roughness, 0.92);
    assert_eq!(cook(&[("detail", 3.0)]).num_prims(), 54);
}

#[test]
fn every_place_cooks_to_a_scene() {
    let mut evaluator = evaluator();
    for (folder, graph) in places() {
        let cooked = evaluator
            .cook(&graph, &CookContext::default())
            .unwrap_or_else(|e| panic!("{}: {e}", folder.display()));
        let Value::Scene(scene) = cooked.value else {
            panic!("{}: a place's output is a scene", folder.display())
        };
        assert!(
            !scene.cameras.is_empty(),
            "{}: a place needs a camera",
            folder.display()
        );
        assert!(!scene.root.is_empty());
    }
}

#[test]
fn pebble_flat_instances_its_boulders() {
    let (_, graph) = places().into_iter().find(|(_, g)| g.meta.id == "pebble-flat").unwrap();
    let mut evaluator = evaluator();
    let cooked = evaluator.cook(&graph, &CookContext::default()).unwrap();
    let Value::Scene(scene) = &cooked.value else {
        unreachable!()
    };
    let flat = scene.root.flatten();
    // The ground and five boulder variants are stored once; 400 stones are placed.
    assert_eq!((flat.meshes.len(), flat.instances.len()), (6, 401));
    assert_eq!(
        scene.materials.keys().collect::<Vec<_>>(),
        ["pebble-flat/sand", "rock/boulder"]
    );
    assert!(flat.instances[1..].iter().all(|i| i.tint != Vec3::ONE && i.id >= 0));
    assert_eq!(scene.environment.sun.elevation, 26.0);
    // The asset cooked once per variant, under the path of its node.
    let variants = cooked
        .stats
        .nodes
        .iter()
        .filter(|n| n.path.starts_with("boulder/lumps [ITER="))
        .count();
    assert_eq!(variants, 5);

    // More stones: the ground and the boulders come from the cache.
    let overrides = [("stones".to_owned(), ParamSpec::Num(2000.0))].into();
    let more = evaluator
        .cook(
            &graph,
            &CookContext {
                overrides,
                ..Default::default()
            },
        )
        .unwrap();
    let recooked: Vec<&str> = more.stats.nodes.iter().map(|n| n.path.as_str()).collect();
    assert_eq!(recooked, ["spots", "sized", "stones", "out"]);
    let Value::Scene(scene) = &more.value else {
        unreachable!()
    };
    assert_eq!(scene.root.flatten().instances.len(), 2001);

    // Another frame changes nothing here, so nothing cooks.
    let later = evaluator
        .cook(
            &graph,
            &CookContext {
                frame: 48.0,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(later.stats.nodes.is_empty());
}

#[test]
fn every_story_can_be_shot() {
    let mut evaluator = evaluator();
    let places = places();
    for (folder, graph) in &places {
        let stories = graph.place.as_ref().map_or(&[][..], |p| &p.stories);
        for file in stories {
            let path = folder.join(file);
            let story = Story::from_json(&std::fs::read_to_string(&path).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            for shot in story.shots() {
                let (_, place) = places
                    .iter()
                    .find(|(_, g)| g.meta.id == shot.place)
                    .unwrap_or_else(|| panic!("shot `{}`: no place `{}`", shot.id, shot.place));
                for local in [0.0, shot.duration] {
                    let context = shot.cook_context(local, story.fps);
                    let cooked = evaluator
                        .cook(place, &context)
                        .unwrap_or_else(|e| panic!("shot `{}`: {e}", shot.id));
                    let Value::Scene(scene) = cooked.value else {
                        unreachable!()
                    };
                    let camera = shot.camera(&scene, local).unwrap();
                    assert!(
                        camera.position.is_finite() && camera.position != camera.target,
                        "shot `{}`",
                        shot.id
                    );
                }
            }
        }
    }
}

/// The complete files shown in `docs/ARCHITECTURE.md` must stay valid.
#[test]
fn examples_in_the_architecture_document_work() {
    let text =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/ARCHITECTURE.md")).unwrap();
    let mut evaluator = evaluator();
    let (mut graphs, mut stories) = (0, 0);
    for block in text.split("```json\n").skip(1) {
        let json = block.split("```").next().unwrap();
        if !json.contains("\"wurld\": 1") {
            continue; // A fragment, not a whole file.
        }
        if json.contains("\"beats\"") {
            Story::from_json(json).unwrap_or_else(|e| panic!("{e}\n{json}"));
            stories += 1;
        } else {
            let graph = Arc::new(Graph::from_json(json).unwrap_or_else(|e| panic!("{e}\n{json}")));
            evaluator
                .cook(&graph, &CookContext::default())
                .unwrap_or_else(|e| panic!("{e}\n{json}"));
            graphs += 1;
        }
    }
    assert_eq!((graphs, stories), (2, 1));
}
