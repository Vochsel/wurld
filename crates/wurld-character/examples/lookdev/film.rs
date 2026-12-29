//! Shoots a performance frame by frame.
use super::*;
use wurld_character::character::*;
use wurld_character::perform::Performance;

const FPS: f32 = 24.0;

pub fn run(out: &str, get: &dyn Fn(&str, f32) -> f32) {
    let acting: Performance = serde_json::from_str(include_str!("lanterns.json")).expect("a valid performance");
    let who = Character::build(&CharacterSpec::default(), get("-d", 0.11));
    let h = get("-h", 540.0) as usize;
    let w = h * 16 / 9;
    let (first, last, step) = (
        get("-from", 0.0) as u32,
        get("-to", 0.0) as u32,
        get("-step", 1.0) as usize,
    );
    for f in (first..=last).step_by(step) {
        let path = format!("{out}.{f:04}.ppm");
        if std::path::Path::new(&path).exists() {
            continue;
        }
        let clock = std::time::Instant::now();
        let t = f as f32 / FPS;
        // Half the frame's time with the shutter open.
        let (a, b) = (
            who.pose(&acting.pose(&who, t)),
            who.pose(&acting.pose(&who, t + 0.5 / FPS)),
        );
        let stage = stage(&a, Some(&b));
        // A slow push in, with the lantern's glow growing as it rises.
        let ease = wurld_core::math::smoothstep(0.0, 6.0, t);
        let view = View {
            from: Vec3::new(20.0 - 8.0 * ease, -1.0, 120.0 - 16.0 * ease),
            to: Vec3::new(1.5 - 1.5 * ease, -4.4 + 1.2 * ease, 0.0),
            fov: 20.0,
            lens: 1.2,
            focus: 112.0 - 16.0 * ease,
        };
        let mut look = shots::evening();
        let glow = wurld_core::math::smoothstep(1.3, 3.4, t);
        let flicker = 1.0 + 0.05 * wurld_core::noise::perlin3(Vec3::X * t * 3.0, 5);
        look.lights[0].glow *= (0.42 + 0.58 * glow) * flicker;
        look.lights[0].centre.y += 26.0 * glow - 18.0;
        let tmp = format!("{out}.part.{f:04}");
        render(&stage, &look, view, w, h, get("-s", 24.0) as u32, f as u64 + 1, &tmp);
        std::fs::rename(&tmp, &path).unwrap();
        eprintln!("frame {f} in {:.1?}", clock.elapsed());
    }
}
