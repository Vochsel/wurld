//! The setups that `lookdev` can shoot.
use super::*;
use wurld_character::character::*;
use wurld_character::face::Expression;
use wurld_core::Quat;

fn env(d: Vec3) -> Vec3 {
    let up = d.y * 0.5 + 0.5;
    Vec3::new(0.26, 0.17, 0.12).lerp(Vec3::new(0.36, 0.41, 0.50), up) * 0.95
}

/// An out-of-focus evening: warm lamps over dusk.
fn backdrop(d: Vec3) -> Vec3 {
    let (x, y) = (d.x / -d.z.min(-0.1), d.y / -d.z.min(-0.1));
    let mut c = Vec3::new(0.030, 0.045, 0.062).lerp(Vec3::new(0.10, 0.085, 0.075), (0.5 - y * 1.6).clamp(0.0, 1.0));
    for i in 0..90u32 {
        let r = |k: u32| wurld_core::hash::rand01(300 + k, i);
        let at = (0.72 * r(0) - 0.36, 0.40 * r(1) - 0.20);
        let size = 0.009 + 0.012 * r(2);
        let q = ((x - at.0).powi(2) + (y - at.1).powi(2)).sqrt() / size;
        if q < 1.0 {
            let rim = 0.75 + 0.35 * wurld_core::math::smoothstep(0.7, 0.97, q);
            let edge = wurld_core::math::smoothstep(1.0, 0.94, q);
            let warm = Vec3::new(1.0, 0.52, 0.20)
                .lerp(Vec3::new(0.35, 0.62, 0.80), if r(3) > 0.78 { 1.0 } else { 0.25 * r(4) });
            c += warm * (rim * edge * (0.10 + 0.34 * r(5) * r(5)));
        }
    }
    c
}

pub fn evening() -> Look {
    let aim = |centre: Vec3, target: Vec3, w: f32, h: f32, glow: Vec3| {
        let z = (centre - target).normalize();
        let x = Vec3::Y.cross(z).normalize();
        // u x v points back at the target.
        Rect {
            centre,
            u: z.cross(x) * h,
            v: x * w,
            glow,
        }
    };
    let face = Vec3::new(0.0, -1.0, 3.0);
    Look {
        lights: vec![
            aim(
                Vec3::new(-62.0, 44.0, 66.0),
                face,
                32.0,
                32.0,
                Vec3::new(1.0, 0.86, 0.70) * 8.2,
            ),
            aim(
                Vec3::new(75.0, 30.0, -62.0),
                face,
                22.0,
                34.0,
                Vec3::new(1.0, 0.66, 0.38) * 20.0,
            ),
            aim(
                Vec3::new(-60.0, 34.0, -72.0),
                face,
                16.0,
                30.0,
                Vec3::new(0.62, 0.74, 1.0) * 6.0,
            ),
        ],
        env,
        backdrop,
        exposure: 1.0,
    }
}

pub fn run(shot: &str, out: &str, get: &dyn Fn(&str, f32) -> f32) {
    let h = get("-h", 800.0) as usize;
    let spp = get("-s", 32.0) as u32;
    let t = std::time::Instant::now();
    let spec = CharacterSpec::default();
    let who = Character::build(&spec, get("-d", 0.12));
    eprintln!("built in {:?}", t.elapsed());
    let e = Expression::default();
    let (view, expression, turn) = match shot {
        "eyes" => (
            View {
                from: Vec3::new(7.0, 1.0, 60.0),
                to: Vec3::new(1.5, -0.8, 6.0),
                fov: 14.0,
                lens: 0.5,
                focus: 52.0,
            },
            e,
            Quat::IDENTITY,
        ),
        "smile" => (
            portrait(),
            e.with("mouthSmile", 0.85)
                .with("cheekSquint", 0.4)
                .with("jawOpen", 0.28)
                .with("mouthUpperUp", 0.45)
                .with("browOuterUp", 0.35)
                .with("browInnerUp", 0.2),
            Quat::from_rotation_y(0.18) * Quat::from_rotation_z(-0.07),
        ),
        _ => (
            portrait(),
            e.with("eyeSquint", 0.35)
                .with("cheekSquint", 0.2)
                .with("mouthSmile", 0.42)
                .with("browInnerUp", 0.12),
            Quat::from_rotation_y(0.16),
        ),
    };
    let mut expression = expression;
    let (sin, cos) = (view.from * 0.01).truncate().into();
    who.look_at(&mut expression, turn, Vec3::new(sin, cos, view.from.z * 0.01));
    let geo = who.pose(&CharacterPose {
        expression,
        head: turn,
        trail: turn,
        breath: 0.5,
    });
    let t = std::time::Instant::now();
    let stage = stage(&geo, None);
    eprintln!("{} prims staged in {:?}", stage.all.prims.len(), t.elapsed());
    let t = std::time::Instant::now();
    render(
        &stage,
        &evening(),
        view,
        (h as f32 * get("-a", 1.0)) as usize,
        h,
        spp,
        1,
        out,
    );
    eprintln!("traced in {:?}", t.elapsed());
}

fn portrait() -> View {
    View {
        from: Vec3::new(10.0, 1.0, 118.0),
        to: Vec3::new(0.0, -4.5, 0.0),
        fov: 21.0,
        lens: 1.1,
        focus: 110.0,
    }
}
