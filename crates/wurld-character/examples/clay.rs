//! A quick clay view of a sculpt, for modelling. Final frames come from `wurld-render`.
//! `cargo run --release -p wurld-character --example clay -- out.ppm`
use std::io::Write;
use wurld_character::{face::*, head::*, sdf};
use wurld_core::{Aabb, Geometry, Mat4, Quat, Vec3};

fn draw(img: &mut [[f32; 3]], w: usize, h: usize, x0: usize, geo: &Geometry, yaw: f32, focus: Vec3, span: f32) {
    let q = Quat::from_rotation_y(-yaw);
    let mut depth = vec![f32::MIN; h * h];
    let tri = geo.tri_mesh();
    let cd = tri.colors.clone();
    let view: Vec<Vec3> = tri
        .positions
        .iter()
        .map(|p| {
            let v = q * (*p - focus);
            Vec3::new((v.x / span + 0.5) * h as f32, (0.5 - v.y / span) * h as f32, v.z)
        })
        .collect();
    let light = Vec3::new(-0.5, 0.7, 0.6).normalize();
    for t in &tri.indices {
        let [a, b, c] = [0, 1, 2].map(|i| view[t[i] as usize]);
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if area >= 0.0 {
            continue;
        }
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        for y in lo.y.floor().max(0.0) as usize..(hi.y.ceil().max(0.0) as usize).min(h) {
            for x in lo.x.floor().max(0.0) as usize..(hi.x.ceil().max(0.0) as usize).min(h) {
                let p = Vec3::new(x as f32 + 0.5, y as f32 + 0.5, 0.0);
                let e = |a: Vec3, b: Vec3| ((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)) / area;
                let (u, v, s) = (e(b, c), e(c, a), e(a, b));
                if u < 0.0 || v < 0.0 || s < 0.0 {
                    continue;
                }
                let z = u * a.z + v * b.z + s * c.z;
                if z <= depth[y * h + x] {
                    continue;
                }
                depth[y * h + x] = z;
                let mix =
                    |f: &dyn Fn(usize) -> Vec3| f(t[0] as usize) * u + f(t[1] as usize) * v + f(t[2] as usize) * s;
                let n = (q * mix(&|i| tri.normals[i])).normalize();
                let base = cd.as_ref().map_or(Vec3::splat(0.6), |c| mix(&|i| c[i]));
                let l = 0.75 * n.dot(light).max(0.0) + 0.16 + 0.14 * n.y + 0.12 * (1.0 - n.z.max(0.0)).powi(3);
                let c = base * l + Vec3::splat(0.12 * n.dot((light + Vec3::Z).normalize()).max(0.0).powi(30));
                img[y * w + x0 + x] = c.to_array();
            }
        }
    }
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or("clay.ppm".into());
    let old = std::env::args().nth(2).is_some();
    let head = Head::new(if old {
        FaceShape {
            age: 1.0,
            ..Default::default()
        }
    } else {
        FaceShape::default()
    });
    let t = std::time::Instant::now();
    let mut geo = sdf::mesh(
        &|p| head.skin(p),
        Aabb::new(Vec3::new(-14.0, -19.0, -14.0), Vec3::new(14.0, 16.0, 14.0)),
        0.14,
    );
    eprintln!(
        "{} points in {:?}; eye {} nose {} mouth z {} curve {}",
        geo.num_points(),
        t.elapsed(),
        head.eye,
        head.nose,
        head.mouth_z,
        head.mouth_curve
    );
    let skin = Complexion::default();
    let cd: Vec<Vec3> = geo.positions().iter().map(|p| skin.at(&head, *p)).collect();
    geo.points_mut().set("Cd", cd).unwrap();
    let look = wurld_character::eye::EyeLook::default();
    let e = Expression::default;
    let posed = [
        e(),
        e().with("eyeBlink", 1.0),
        e().with("mouthSmile", 0.9)
            .with("cheekSquint", 0.5)
            .with("browOuterUp", 0.4)
            .with("jawOpen", 0.35)
            .with("mouthUpperUp", 0.4),
        e().with("jawOpen", 0.7).with("browInnerUp", 1.0).with("eyeWide", 1.0),
        e().with("mouthPucker", 1.0)
            .with("browDownLeft", 1.0)
            .with("eyeSquintLeft", 0.8),
        e().with("mouthFrown", 0.9)
            .with("browInnerUp", 0.9)
            .with("browDown", 0.3),
    ];
    let h = 640;
    let w = h * 3;
    let mut img = vec![[0.18f32; 3]; w * h * 2];
    for (i, e) in posed.iter().enumerate() {
        let rig = FaceRig::new(&head, e);
        let mut g = geo.clone();
        for p in g.positions_mut() {
            *p = rig.point(*p);
        }
        g.points_mut().remove("N");
        for side in [1.0f32, -1.0] {
            let mut ball = look.ball(head.shape.eye_radius);
            ball.transform(&Mat4::from_rotation_translation(
                rig.eye_rotation(e, side),
                head.eye * Vec3::new(side, 1.0, 1.0),
            ));
            ball.points_mut().remove("N");
            g.merge(&ball).unwrap();
        }
        draw(
            &mut img[w * h * (i / 3)..w * h * (i / 3 + 1)],
            w,
            h,
            i % 3 * h,
            &g,
            if i % 2 == 0 { 0.15 } else { -0.35 },
            Vec3::new(0.0, -2.0, 0.0),
            25.0,
        );
    }
    let h = h * 2;
    let mut file = std::fs::File::create(out).unwrap();
    write!(file, "P6 {w} {h} 255\n").unwrap();
    let bytes: Vec<u8> = img
        .iter()
        .flatten()
        .map(|c| (c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8)
        .collect();
    file.write_all(&bytes).unwrap();
}
