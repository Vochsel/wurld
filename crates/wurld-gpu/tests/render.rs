//! Draws small scenes offscreen and checks what comes out.

mod common;

use common::{cube, ground, save_ppm, scene};
use std::sync::Arc;
use wurld_core::{
    Camera, Clouds, Fog, Geometry, Mat4, Material, NoiseSpec, Pattern, PatternSpace, Scene, Sky, Sun, Vec2, Vec3,
    WaterSurface, material::PatternLayer,
};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 270;

struct Frame(Vec<u8>);

impl Frame {
    /// Mean colour of a block of pixels around a point given as fractions of the frame.
    fn at(&self, x: f32, y: f32) -> Vec3 {
        let (cx, cy) = ((x * WIDTH as f32) as i32, (y * HEIGHT as f32) as i32);
        let mut sum = Vec3::ZERO;
        for dy in -3..=3 {
            for dx in -3..=3 {
                let px = (cx + dx).clamp(0, WIDTH as i32 - 1) as usize;
                let py = (cy + dy).clamp(0, HEIGHT as i32 - 1) as usize;
                let i = (py * WIDTH as usize + px) * 4;
                sum += Vec3::new(self.0[i] as f32, self.0[i + 1] as f32, self.0[i + 2] as f32);
            }
        }
        sum / (49.0 * 255.0)
    }
}

fn shoot(renderer: &mut wurld_gpu::Renderer, scene: &Scene, camera: &Camera, name: &str) -> Frame {
    renderer.set_scene(scene).unwrap();
    renderer.render(camera, 1.5).unwrap();
    let pixels = pollster::block_on(renderer.read_rgba8()).unwrap();
    assert_eq!(pixels.len(), (WIDTH * HEIGHT * 4) as usize);
    if let Some(folder) = std::env::var_os("WURLD_TEST_IMAGES") {
        save_ppm(&format!("{}/{name}.ppm", folder.display()), WIDTH, HEIGHT, &pixels);
    }
    Frame(pixels)
}

fn camera() -> Camera {
    Camera {
        position: Vec3::new(0.0, 4.0, 12.0),
        target: Vec3::new(0.0, 0.6, 0.0),
        ..Default::default()
    }
}

fn courtyard() -> (Arc<Geometry>, Arc<Geometry>) {
    let floor = Material {
        base_color: Vec3::new(0.5, 0.5, 0.48),
        roughness: 0.9,
        ..Material::named("floor")
    };
    let brick = Material {
        base_color: Vec3::new(0.55, 0.2, 0.14),
        roughness: 0.8,
        pattern: Some(PatternLayer {
            pattern: Pattern::Bricks {
                size: Vec3::new(0.46, 0.15, 0.22),
                mortar: 0.03,
            },
            space: PatternSpace::Object,
            color: Vec3::splat(0.7),
            roughness: 0.95,
            bump: -0.01,
        }),
        ..Material::named("brick")
    };
    (
        Arc::new(ground(60.0, &floor)),
        Arc::new(cube(Vec3::new(2.0, 2.0, 2.0), &brick)),
    )
}

#[test]
fn moving_actors_keep_the_static_scene_and_invalidate_only_on_change() {
    let Some(mut renderer) = common::renderer(WIDTH, HEIGHT) else {
        return;
    };
    let (floor, _) = courtyard();
    let world = scene(&[(floor, vec![Mat4::IDENTITY])]);
    let view = camera();
    let plain = shoot(&mut renderer, &world, &view, "actors-ground");
    let red = Material {
        base_color: Vec3::new(0.9, 0.02, 0.01),
        ..Material::named("shirt")
    };
    let mut actor = Arc::new(cube(Vec3::splat(2.0), &red));
    renderer.set_actors(Some(&actor)).unwrap();
    renderer.render(&view, 1.5).unwrap();
    let front = Frame(pollster::block_on(renderer.read_rgba8()).unwrap());
    let shirt = front.at(0.5, 0.5);
    assert!(shirt.x > shirt.y * 2.0, "actor material lost: {shirt:?}");
    assert_eq!(renderer.stats().accumulated, 0);
    renderer.set_actors(Some(&actor)).unwrap();
    renderer.render(&view, 1.5).unwrap();
    assert_eq!(renderer.stats().accumulated, 1);
    // Moving the same handle to a new pose must not fool the identity check.
    Arc::make_mut(&mut actor).transform(&Mat4::from_translation(Vec3::X * 3.0));
    renderer.set_actors(Some(&actor)).unwrap();
    renderer.render(&view, 1.5).unwrap();
    assert_eq!(renderer.stats().accumulated, 0);
    let moved = Frame(pollster::block_on(renderer.read_rgba8()).unwrap());
    assert!((moved.at(0.5, 0.5) - plain.at(0.5, 0.5)).length() < 0.1);
    assert_ne!(moved.0, plain.0);
    renderer.set_actors(None).unwrap();
    renderer.render(&view, 1.5).unwrap();
    assert_eq!(renderer.stats().accumulated, 0);
    let cleared = Frame(pollster::block_on(renderer.read_rgba8()).unwrap());
    assert!((cleared.at(0.5, 0.5) - plain.at(0.5, 0.5)).length() < 0.05);
    renderer.set_actors(None).unwrap();
    renderer.render(&view, 1.5).unwrap();
    assert_eq!(renderer.stats().accumulated, 1);
}

#[test]
fn thin_stripes_follow_both_the_pose_and_its_placement() {
    let Some(mut renderer) = common::renderer(WIDTH, HEIGHT) else {
        return;
    };
    let view = Camera {
        position: Vec3::Z * 10.0,
        target: Vec3::ZERO,
        ..Camera::default()
    };
    renderer.set_scene(&scene(&[])).unwrap();
    // Two pixels of motion per frame exchange the lit and dark stripes.
    // Camera-only reprojection blends them into a uniform patch.
    let pixel = 20.0 * wurld_core::math::tan(view.fov.to_radians() * 0.5) / HEIGHT as f32;
    let mut shirt = Geometry::new();
    let mut colors = Vec::new();
    for i in 0..40 {
        let x = (i as f32 - 20.0) * 2.0 * pixel;
        let first = shirt.num_points() as u32;
        shirt.add_points(
            [(x, -1.0), (x + 2.0 * pixel, -1.0), (x + 2.0 * pixel, 1.0), (x, 1.0)].map(|(x, y)| Vec3::new(x, y, 0.0)),
        );
        shirt.add_polygon(&[first, first + 1, first + 2, first + 3]);
        colors.extend([if i % 2 == 0 { Vec3::X } else { Vec3::Y }; 4]);
    }
    shirt.compute_normals();
    shirt.points_mut().set(wurld_core::names::CD, colors).unwrap();
    let pose = |offset: f32| {
        let mut mesh = shirt.clone();
        let slide = Mat4::from_translation(Vec3::X * (offset * pixel));
        mesh.transform(&slide);
        Arc::new(Geometry::packed(Arc::new(mesh), slide))
    };
    let contrast = |image: &[u8]| {
        let row = (HEIGHT / 2 * WIDTH + WIDTH / 2) as usize;
        let chroma = |x: usize| image[4 * (row + x)] as f32 - image[4 * (row + x) + 1] as f32;
        (0..4).map(|i| chroma(i * 4) - chroma(i * 4 + 2)).sum::<f32>() / 4.0
    };
    renderer.set_actors(Some(&pose(0.0))).unwrap();
    renderer.render(&view, 0.0).unwrap();
    let start = contrast(&pollster::block_on(renderer.read_rgba8()).unwrap());
    assert!(start > 90.0, "missing stripes at rest: {start}");
    for frame in 1..=8 {
        // Only submitted frames are valid motion history.
        renderer.set_actors(Some(&pose(frame as f32 - 0.5))).unwrap();
        renderer.set_actors(Some(&pose(frame as f32))).unwrap();
        renderer.render(&view, frame as f32 / 30.0).unwrap();
    }
    let end = contrast(&pollster::block_on(renderer.read_rgba8()).unwrap());
    assert!(end > 0.65 * start, "stripe contrast fell from {start} to {end}");
}

#[test]
fn static_shadows_reuse_the_atlas_until_a_caster_changes() {
    let Some(mut renderer) = common::renderer(WIDTH, HEIGHT) else {
        return;
    };
    let (floor, block) = courtyard();
    let mut world = scene(&[(floor, vec![Mat4::IDENTITY]), (block, vec![Mat4::IDENTITY])]);
    world.environment.sun = Sun {
        azimuth: 270.0,
        elevation: 35.0,
        ..Default::default()
    };
    let reference = shoot(&mut renderer, &world, &camera(), "static-shadows");
    let full = renderer.stats().draw_calls;
    renderer.render(&camera(), 1.6).unwrap();
    let cached = renderer.stats().draw_calls;
    assert!(cached < full, "{cached} draws with cached shadows, {full} without");
    let picture = Frame(pollster::block_on(renderer.read_rgba8()).unwrap());
    assert!((picture.at(0.63, 0.56) - reference.at(0.63, 0.56)).length() < 0.05);

    // A moving sun, a change in the view and wind on the plants all invalidate the map.
    world.environment.sun.azimuth = 90.0;
    let moved = shoot(&mut renderer, &world, &camera(), "turned-sun");
    assert!(renderer.stats().draw_calls > cached);
    assert!(moved.at(0.63, 0.56).y > reference.at(0.63, 0.56).y * 1.4);
    let mut eye = camera();
    eye.position.x += 1.0;
    renderer.render(&eye, 2.0).unwrap();
    assert!(renderer.stats().draw_calls > cached);
    renderer.set_wind(wurld_gpu::Wind {
        speed: 2.0,
        ..Default::default()
    });
    renderer.render(&eye, 2.1).unwrap();
    renderer.render(&eye, 2.2).unwrap();
    assert!(renderer.stats().draw_calls > cached);
}

#[test]
fn sunlit_mist_stops_at_foreground_silhouettes() {
    let Some(mut renderer) = common::renderer(WIDTH, HEIGHT) else {
        return;
    };
    // The card fills the left half of the frame. Its last column is
    // between two adjacent air samples, one on the card and one at infinity.
    let black = Material {
        base_color: Vec3::ZERO,
        ..Material::named("card")
    };
    let card = Arc::new(cube(Vec3::new(4.0, 4.0, 0.1), &black));
    let mut world = scene(&[(card, vec![Mat4::from_translation(Vec3::new(-2.0, 0.0, 0.0))])]);
    world.environment.sky = Sky::Uniform { color: Vec3::ZERO };
    world.environment.sun = Sun {
        azimuth: 12.0,
        elevation: 26.0,
        ..Default::default()
    };
    world.environment.fog.density = 0.003;
    let view = Camera {
        position: Vec3::new(0.0, 2.0, 1.0),
        target: Vec3::new(0.0, 2.0, 0.0),
        ..Default::default()
    };
    let frame = shoot(&mut renderer, &world, &view, "mist-edge");
    let green = |x: u32| {
        let rows = HEIGHT / 2 - 8..HEIGHT / 2 + 8;
        rows.map(|y| frame.0[((y * WIDTH + x) * 4 + 1) as usize] as u32)
            .sum::<u32>()
            / 16
    };
    let inside = green(WIDTH / 2 - 6);
    let edge = green(WIDTH / 2 - 1);
    let sky = green(WIDTH / 2 + 1);
    assert!(sky > inside + 80, "the mist catches the sun ({sky} vs {inside})");
    assert!(
        edge.abs_diff(inside) < 12,
        "mist spilled onto the card ({edge} vs {inside})"
    );
}

#[test]
fn sun_sky_and_shadows() {
    let Some(mut renderer) = common::renderer(WIDTH, HEIGHT) else {
        return;
    };
    let (floor, block) = courtyard();
    let mut world = scene(&[(floor, vec![Mat4::IDENTITY]), (block, vec![Mat4::IDENTITY])]);
    // The sun in the west, low enough to throw a long shadow to the east (+X).
    world.environment.sun = Sun {
        azimuth: 270.0,
        elevation: 35.0,
        ..Default::default()
    };
    let frame = shoot(&mut renderer, &world, &camera(), "shadows");

    let sky = frame.at(0.5, 0.04);
    assert!(sky.z > sky.x * 1.15 && sky.z > 0.3, "the sky is blue: {sky}");
    let lit = frame.at(0.25, 0.72);
    let shadow = frame.at(0.63, 0.56);
    assert!(lit.y > 0.3, "sunlit ground is bright: {lit}");
    assert!(
        shadow.y < lit.y * 0.6,
        "the block shades the ground east of it: {shadow} against {lit}"
    );
    assert!(shadow.z > shadow.x, "shade is lit by the blue sky: {shadow}");
    let wall = frame.at(0.5, 0.55);
    assert!(wall.x > wall.z * 1.2, "the block is brick red: {wall}");

    let stats = renderer.stats();
    assert_eq!((stats.meshes, stats.instances, stats.visible_instances), (2, 2, 2));
    assert!(renderer.backend() != "none" && !renderer.adapter_name().is_empty());

    // Without shadows the same spot is as bright as the rest.
    renderer.set_shadows(false);
    let frame = shoot(&mut renderer, &world, &camera(), "no-shadows");
    assert!(frame.at(0.63, 0.56).y > lit.y * 0.85);

    // Night: the sun is down, so almost nothing is lit.
    renderer.set_shadows(true);
    world.environment.sun.elevation = -25.0;
    let frame = shoot(&mut renderer, &world, &camera(), "night");
    assert!(frame.at(0.25, 0.72).max_element() < 0.12 && frame.at(0.5, 0.04).max_element() < 0.12);
}

#[test]
fn reuses_buffers_and_culls_instances() {
    let Some(mut renderer) = common::renderer(WIDTH, HEIGHT) else {
        return;
    };
    let (floor, block) = courtyard();
    // A field of blocks: most of them are behind the camera or off to the sides.
    let mut places = Vec::new();
    for z in -20..20 {
        for x in -20..20 {
            places.push(Mat4::from_translation(Vec3::new(x as f32 * 6.0, 0.0, z as f32 * 6.0)));
        }
    }
    let world = scene(&[(floor.clone(), vec![Mat4::IDENTITY]), (block.clone(), places.clone())]);
    shoot(&mut renderer, &world, &camera(), "field");
    let first = renderer.stats();
    assert_eq!((first.meshes, first.meshes_uploaded, first.instances), (2, 2, 1601));
    assert!(
        first.visible_instances > 20 && first.visible_instances < 800,
        "{first:?}"
    );

    // The same geometry again: nothing is uploaded, not even materials.
    renderer.set_scene(&world).unwrap();
    let again = renderer.stats();
    assert_eq!(
        (
            again.meshes_uploaded,
            again.materials_uploaded,
            again.instance_buffers_uploaded
        ),
        (0, false, 0)
    );

    // A new block among the old geometry: one upload.
    let tall = Arc::new(cube(Vec3::new(1.0, 5.0, 1.0), &Material::named("post")));
    let world = scene(&[
        (floor, vec![Mat4::IDENTITY]),
        (block, places),
        (tall, vec![Mat4::from_translation(Vec3::new(3.0, 0.0, 0.0))]),
    ]);
    renderer.set_scene(&world).unwrap();
    let changed = renderer.stats();
    assert_eq!(
        (changed.meshes, changed.meshes_uploaded, changed.instances),
        (3, 1, 1602)
    );
    assert_eq!(
        changed.instance_buffers_uploaded, 1,
        "only the new block's instances are written"
    );

    // Looking straight up, only the sky is in view.
    let up = Camera {
        position: Vec3::new(0.0, 200.0, 0.0),
        target: Vec3::new(0.0, 300.0, 0.1),
        ..Default::default()
    };
    renderer.render(&up, 0.0).unwrap();
    assert_eq!(renderer.stats().visible_instances, 0);

    // Pebbles too small to see are left out, and a triangle budget thins the rest.
    let pebble = Arc::new(cube(Vec3::splat(0.04), &Material::named("post")));
    let mut pebbles = Vec::new();
    for z in 0..300 {
        for x in 0..300 {
            pebbles.push(Mat4::from_translation(Vec3::new(
                x as f32 - 150.0,
                0.0,
                -(z as f32) * 2.0,
            )));
        }
    }
    let world = scene(&[(pebble, pebbles)]);
    renderer.set_scene(&world).unwrap();
    renderer.render(&camera(), 0.0).unwrap();
    let far = renderer.stats();
    assert_eq!(far.instances, 90_000);
    assert!(far.visible_instances > 100 && far.visible_instances < 30_000, "{far:?}");
    assert!(far.draw_calls < 400, "{far:?}");

    // Resizing keeps working.
    renderer.resize(200, 120);
    renderer.render(&camera(), 0.0).unwrap();
    assert_eq!(
        pollster::block_on(renderer.read_image()).unwrap().pixels.len(),
        200 * 120
    );
}

#[test]
fn water_fog_clouds_particles_and_ribbons() {
    let Some(mut renderer) = common::renderer(WIDTH, HEIGHT) else {
        return;
    };
    let (floor, block) = courtyard();
    let plain = scene(&[
        (floor.clone(), vec![Mat4::IDENTITY]),
        (block.clone(), vec![Mat4::IDENTITY]),
    ]);
    let base = shoot(&mut renderer, &plain, &camera(), "plain");

    // A pond in front of the block.
    let mut pond = Geometry::new();
    pond.add_points([
        Vec3::new(-6.0, 0.05, 2.0),
        Vec3::new(-6.0, 0.05, 9.0),
        Vec3::new(6.0, 0.05, 9.0),
        Vec3::new(6.0, 0.05, 2.0),
    ]);
    pond.add_polygon(&[0, 1, 2, 3]);
    let mut wet = plain.clone();
    wet.water.push(WaterSurface {
        name: "pond".into(),
        surface: Arc::new(pond),
        color: Vec3::new(0.02, 0.12, 0.14),
        clarity: 0.5,
        wave_height: 0.05,
        wave_length: 1.2,
        flow: Vec2::new(0.2, 0.0),
    });
    let frame = shoot(&mut renderer, &wet, &camera(), "water");
    let (before, after) = (base.at(0.5, 0.85), frame.at(0.5, 0.85));
    assert!(
        (before - after).length() > 0.04,
        "the pond changes the foreground: {before} to {after}"
    );
    assert!(
        (base.at(0.1, 0.5) - frame.at(0.1, 0.5)).length() < 0.03,
        "and nothing else"
    );

    // A reach behind the eye must not trigger the copy or a water draw.
    // Start both draws with the same visible pond. Removing its reflected
    // receivers can invalidate the shadow atlas even for a stationary eye.
    let mut hidden = wet.clone();
    Arc::make_mut(&mut hidden.water[0].surface).transform(&Mat4::from_translation(Vec3::Z * 20.0));
    let hidden_frame = shoot(&mut renderer, &hidden, &camera(), "hidden-pond");
    let dry_calls = renderer.stats().draw_calls;
    shoot(&mut renderer, &wet, &camera(), "visible-pond");
    let dry_frame = shoot(&mut renderer, &plain, &camera(), "dry-again");
    assert_eq!(dry_calls, renderer.stats().draw_calls);
    // Successive frames jitter by a fraction of a pixel. Allow an average
    // difference of one RGB code value over the image for moving edges.
    let difference: u64 = hidden_frame
        .0
        .as_chunks::<4>()
        .0
        .iter()
        .zip(dry_frame.0.as_chunks::<4>().0)
        .map(|(a, b)| (0..3).map(|i| u64::from(a[i].abs_diff(b[i]))).sum::<u64>())
        .sum();
    assert!(difference < u64::from(3 * WIDTH * HEIGHT), "hidden pond: {difference}");

    // Thick fog hides the far ground; clouds grey the sky.
    let mut misty = plain.clone();
    misty.environment.fog = Fog {
        density: 0.08,
        ..Default::default()
    };
    let frame = shoot(&mut renderer, &misty, &camera(), "fog");
    let (clear, fogged) = (base.at(0.5, 0.42), frame.at(0.5, 0.42));
    assert!((clear - fogged).length() > 0.08, "{clear} to {fogged}");
    let mut cloudy = plain.clone();
    cloudy.environment.clouds = Clouds {
        coverage: 1.0,
        ..Default::default()
    };
    let frame = shoot(&mut renderer, &cloudy, &camera(), "clouds");
    let (blue, white) = (base.at(0.5, 0.05), frame.at(0.5, 0.05));
    // Seen from below a closed layer is grey, as the path tracer has it: the blue goes.
    assert!(white.z - white.x < (blue.z - blue.x) * 0.6, "{blue} to {white}");

    // Loose points are particles; polylines are ribbons.
    let mut sparks = Geometry::new();
    sparks.add_points((0..200).map(|i| {
        let t = i as f32 * 0.1;
        Vec3::new(
            -3.0 + wurld_core::math::sin(t) * 0.8,
            1.0 + t * 0.1,
            3.0 + wurld_core::math::cos(t) * 0.8,
        )
    }));
    sparks.points_mut().set("pscale", vec![0.12f32; 200]).unwrap();
    sparks
        .points_mut()
        .set("Cd", vec![Vec3::new(1.0, 0.1, 0.05); 200])
        .unwrap();
    sparks
        .points_mut()
        .set("emission", vec![Vec3::new(4.0, 0.4, 0.1); 200])
        .unwrap();
    let first = sparks.add_points((0..40).map(|i| Vec3::new(2.0 + i as f32 * 0.05, 0.3 + i as f32 * 0.1, 4.0)));
    sparks.add_polyline(&(first..first + 40).collect::<Vec<_>>());
    sparks.points_mut().set("width", vec![0.3f32; 240]).unwrap();
    let fx = scene(&[
        (floor, vec![Mat4::IDENTITY]),
        (block, vec![Mat4::IDENTITY]),
        (Arc::new(sparks), vec![Mat4::IDENTITY]),
    ]);
    let frame = shoot(&mut renderer, &fx, &camera(), "particles");
    let mut changed = 0;
    for (a, b) in base.0.as_chunks::<4>().0.iter().zip(frame.0.as_chunks::<4>().0) {
        changed += (a[0].abs_diff(b[0]) > 30) as usize;
    }
    assert!(changed > 300, "particles and the ribbon cover pixels: {changed}");
}

#[test]
fn skies_and_materials() {
    let Some(mut renderer) = common::renderer(WIDTH, HEIGHT) else {
        return;
    };
    let (floor, _) = courtyard();
    let leaf = Material {
        base_color: Vec3::new(0.1, 0.5, 0.08),
        subsurface: 0.6,
        double_sided: true,
        ..Material::named("leaf")
    };
    let gold = Material {
        base_color: Vec3::new(1.0, 0.77, 0.34),
        metallic: 1.0,
        roughness: 0.25,
        ..Material::named("gold")
    };
    let marble = Material {
        base_color: Vec3::splat(0.85),
        roughness: 0.3,
        pattern: Some(PatternLayer {
            pattern: Pattern::Noise {
                noise: NoiseSpec {
                    frequency: 2.0,
                    octaves: 4,
                    ridged: true,
                    ..Default::default()
                },
            },
            space: PatternSpace::World,
            color: Vec3::new(0.15, 0.2, 0.3),
            roughness: 0.6,
            bump: 0.0,
        }),
        ..Material::named("marble")
    };
    let place = |x: f32| vec![Mat4::from_translation(Vec3::new(x, 0.0, 0.0))];
    let mut world = scene(&[
        (floor, vec![Mat4::IDENTITY]),
        (Arc::new(cube(Vec3::new(2.0, 2.0, 0.02), &leaf)), place(-3.5)),
        (Arc::new(cube(Vec3::splat(2.0), &gold)), place(0.0)),
        (Arc::new(cube(Vec3::splat(2.0), &marble)), place(3.5)),
    ]);
    // The sun behind the leaf: it glows green where an opaque sheet would be dark.
    world.environment.sun = Sun {
        azimuth: 0.0,
        elevation: 30.0,
        ..Default::default()
    };
    let frame = shoot(&mut renderer, &world, &camera(), "materials");
    let through = frame.at(0.255, 0.52);
    assert!(
        through.y > through.x * 1.15 && through.y > 0.2,
        "light comes through the leaf: {through}"
    );
    let metal = frame.at(0.5, 0.55);
    assert!(metal.x > metal.z, "gold is warm: {metal}");

    world.environment.sky = Sky::Gradient {
        zenith: Vec3::new(0.6, 0.1, 0.1),
        horizon: Vec3::new(0.9, 0.5, 0.2),
        ground: Vec3::splat(0.05),
    };
    let frame = shoot(&mut renderer, &world, &camera(), "gradient");
    let sky = frame.at(0.5, 0.03);
    assert!(sky.x > sky.z * 1.3, "a red gradient sky: {sky}");
    world.environment.sky = Sky::Uniform { color: Vec3::ONE };
    world.environment.sun.intensity = 0.0;
    let frame = shoot(&mut renderer, &world, &camera(), "uniform");
    let sky = frame.at(0.2, 0.03);
    assert!((sky.x - sky.z).abs() < 0.03 && sky.x > 0.6, "a white sky: {sky}");
    // Under a white sky with no sun, grey ground is lit evenly and softly.
    let ground = frame.at(0.1, 0.9);
    assert!(ground.x > 0.25 && (ground.x - ground.z).abs() < 0.05, "{ground}");
}

/// The triangle ceiling leaves out what is smallest on screen, and the curve budget thins
/// curves; both are for devices that cannot hold or draw a heavy scene whole.
#[test]
fn a_ceiling_and_a_curve_budget_bound_a_heavy_scene() {
    if common::renderer(8, 8).is_none() {
        return;
    }
    let (floor, block) = courtyard();
    let block_triangles = 12;
    let mut places = Vec::new();
    for z in -20..20 {
        for x in -20..20 {
            places.push(Mat4::from_translation(Vec3::new(x as f32 * 6.0, 0.0, z as f32 * 6.0)));
        }
    }
    // A hundred hairs of ten points each: 2000 ribbon vertices.
    let mut hair = Geometry::new();
    for strand in 0..100 {
        let first = hair.num_points() as u32;
        hair.add_points((0..10).map(|i| Vec3::new(strand as f32 * 0.05 - 2.5, 0.2 * i as f32, 2.0)));
        hair.add_polyline(&(first..first + 10).collect::<Vec<_>>());
    }
    let world = scene(&[
        (floor, vec![Mat4::IDENTITY]),
        (block, places),
        (Arc::new(hair), vec![Mat4::IDENTITY]),
    ]);
    let open = |triangle_limit: usize, curve_budget: usize| {
        let settings = wurld_gpu::GpuSettings {
            width: WIDTH,
            height: HEIGHT,
            triangle_limit,
            curve_budget,
            ..Default::default()
        };
        let mut renderer = pollster::block_on(wurld_gpu::Renderer::new_headless(settings)).unwrap();
        renderer.set_scene(&world).unwrap();
        renderer.render(&camera(), 0.0).unwrap();
        let pixels = pollster::block_on(renderer.read_rgba8()).unwrap();
        (renderer.stats(), pixels)
    };
    let (whole, picture) = open(0, 0);
    assert_eq!(whole.curve_vertices, 2000);
    assert!(whole.triangles > 60 * block_triangles, "{whole:?}");

    let (bound, bound_picture) = open(40 * block_triangles, 500);
    assert_eq!(bound.curve_vertices, 2000, "what the scene has, not what was kept");
    assert!(bound.triangles <= 40 * block_triangles, "{bound:?}");
    assert!(bound.triangles > 20 * block_triangles, "{bound:?}");
    // Still a picture of the courtyard: most pixels are what they were.
    let same = picture
        .as_chunks::<4>()
        .0
        .iter()
        .zip(bound_picture.as_chunks::<4>().0)
        .filter(|(a, b)| (0..3).all(|c| a[c].abs_diff(b[c]) < 24))
        .count();
    assert!(same * 2 > picture.len() / 4, "{same} pixels agree");
}
