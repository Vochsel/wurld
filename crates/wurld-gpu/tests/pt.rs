//! The GPU path tracer against the CPU one, feature by feature.
mod common;

#[test]
fn smoke() {
    let Some(mut tracer) = common::tracer() else { return };
    eprintln!("{:?}", tracer.adapter());
    let material = wurld_core::Material::default();
    let ground = std::sync::Arc::new(common::cube(wurld_core::Vec3::new(20.0, 0.1, 20.0), &material));
    let block = std::sync::Arc::new(common::cube(wurld_core::Vec3::new(1.0, 1.5, 1.0), &material));
    let mut scene = common::scene(&[
        (
            ground,
            vec![wurld_core::Mat4::from_translation(wurld_core::Vec3::new(
                0.0, -0.1, 0.0,
            ))],
        ),
        (
            block,
            vec![
                wurld_core::Mat4::IDENTITY,
                wurld_core::Mat4::from_translation(wurld_core::Vec3::new(2.0, 0.0, -1.0)),
            ],
        ),
    ]);
    scene.cameras.push(wurld_core::Camera {
        position: wurld_core::Vec3::new(4.0, 3.0, 6.0),
        target: wurld_core::Vec3::new(0.5, 0.6, 0.0),
        ..Default::default()
    });
    let settings = wurld_render::RenderSettings {
        width: 64,
        height: 36,
        samples: 4,
        ..Default::default()
    };
    let t = std::time::Instant::now();
    tracer.set_scene(&scene, &settings).unwrap();
    eprintln!("set {:?}", t.elapsed());
    tracer.step(4).unwrap();
    eprintln!("step {:?}", t.elapsed());
    let frame = pollster::block_on(tracer.read_frame()).unwrap();
    let cpu = wurld_render::render_frame(&scene, &settings);
    let mean = |f: &wurld_render::Frame| {
        f.beauty.pixels.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>() / f.beauty.pixels.len() as f32
    };
    eprintln!("gpu {} cpu {}", mean(&frame), mean(&cpu));
}
