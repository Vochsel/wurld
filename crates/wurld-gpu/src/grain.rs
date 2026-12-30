//! Procedural, area-filtered detail for surfaces and middle-distance foliage.
//! A tile of turf and mineral grit shares one fetch. Leaflets use a smaller map.
//! No random choice depends on the eye, frame clock or an instance's LOD.

use wgpu::util::{DeviceExt, TextureDataOrder};
use wurld_core::hash::{mix32, unit_f32};

const SIDE: usize = 256;

fn pattern() -> Vec<[u8; 4]> {
    let mut field = vec![[0_u8; 4]; SIDE * SIDE];
    let at = |x: i32, y: i32| (x as usize & (SIDE - 1)) + SIDE * (y as usize & (SIDE - 1));
    // The last two channels describe the sandy matrix and fine dark pores.
    // The first two start with the shadowed underlayer between blades.
    for (i, t) in field.iter_mut().enumerate() {
        let a = mix32(i as u32 + 17);
        let b = mix32(i as u32 + 107_071);
        *t = [
            56 + (a & 63) as u8,
            100 + (b & 31) as u8,
            (a >> 24) as u8,
            (b >> 24) as u8,
        ];
    }
    // Lay short strokes over each other. Wrapping the strokes themselves
    // means neighbouring tiles agree right down to the tips at the seam.
    for i in 0..(SIDE * SIDE / 2) as u32 {
        let a = mix32(i + 423_907);
        let b = mix32(i + 29_631);
        let (x, y) = ((a & 255) as i32, ((a >> 8) & 255) as i32);
        let len = 2 + ((a >> 16) & 3) as i32;
        let slope = unit_f32(b) * 1.8 - 0.9;
        let curl = if b & 1 == 0 { 0.55 } else { -0.55 };
        let shade = 39 + ((b >> 1) & 95) as u8;
        let straw = (a >> 24) as u8;
        for j in 0..=len {
            let t = j as f32 / len as f32;
            let offset = (slope * j as f32 + curl * t * t).round() as i32;
            let p = &mut field[at(x + offset, y + j)];
            p[0] = shade + (98.0 * t) as u8;
            p[1] = straw;
        }
    }
    mips(field, SIDE)
}

const SPRIG: usize = 128;

/// A spray viewed face on. R is fractional coverage, G the change of
/// brightness from the midrib to the edge, B the curl of each leaflet
/// and A its warm or cool tint. All three signals are premultiplied by
/// coverage so distant samples never average black into the edges.
fn leaflets() -> Vec<[u8; 4]> {
    use wurld_core::Vec2;
    // Several shoots branch from the same bent stem. Varying their length
    // and stagger breaks the outline even at the scale of a handful of pixels.
    let branches = [
        (0.033, 0.248, 0.286),
        (0.077, 0.742, 0.310),
        (0.177, 0.119, 0.432),
        (0.204, 0.873, 0.424),
        (0.310, 0.043, 0.515),
        (0.332, 0.938, 0.550),
        (0.387, 0.162, 0.665),
        (0.460, 0.812, 0.660),
        (0.570, 0.262, 0.775),
        (0.580, 0.695, 0.817),
        (0.676, 0.376, 0.881),
        (0.691, 0.528, 0.960),
        (0.046, 0.486, 0.398),
        (0.267, 0.569, 0.704),
        (0.435, 0.442, 0.851),
    ];
    let random = |i: u32| unit_f32(mix32(i));
    let mut field = vec![[0_u8; 4]; SPRIG * SPRIG];
    let mut paint = |root: Vec2, axis: Vec2, width: f32, seed: u32, stem: bool| {
        // Scan just the bounding box of the curved blade.
        let pixels = SPRIG as f32;
        let lo = ((root.min(root + axis) - 1.7 * width) * pixels).max(Vec2::ZERO);
        let hi = ((root.max(root + axis) + 1.7 * width) * pixels)
            .ceil()
            .min(Vec2::splat(pixels));
        let len = axis.length();
        let curl = (random(seed + 435) - 0.5) * 5.0 * width;
        let cast = random(seed + 951);
        let tone = 98.0 * random(seed + 882);
        for y in lo.y as usize..hi.y as usize {
            for x in lo.x as usize..hi.x as usize {
                let p = (Vec2::new(x as f32, y as f32) + 0.5) / pixels - root;
                let t = axis.dot(p) / (len * len);
                if !(0.0..1.0).contains(&t) {
                    continue;
                }
                let pixel = &mut field[x + y * SPRIG];
                let across = axis.perp_dot(p) / len;
                if stem {
                    if across.abs() < width * (1.0 - 0.64 * t) {
                        *pixel = [255, 60, 128, 226];
                    }
                    continue;
                }
                let bow = t * (1.0 - t);
                let f = (across + curl * bow) / (width * 4.0 * bow + 1e-5);
                if f.abs() <= 1.0 {
                    let vein = (1.0 - 5.0 * f.abs()).max(0.0);
                    let shade = 28.0 + tone + 82.0 * t + 21.0 * f.abs() + 51.0 * vein;
                    *pixel = [255, shade as u8, (128.0 + 122.0 * f) as u8, (cast * 255.0) as u8];
                }
            }
        }
    };
    paint(Vec2::new(0.5, 0.0), Vec2::new(0.0, 0.86), 0.015, 0, true);
    for (i, (base, x, y)) in branches.into_iter().enumerate() {
        let root = Vec2::new(0.5 + 0.33 * base * (1.0 - base) * (0.47 - base), base);
        let axis = Vec2::new(x, y) - root;
        let len = axis.length();
        let pairs = (len * 4.0 / 0.43).round().max(2.0) as u32;
        paint(root, 0.83 * axis, 0.009, i as u32, true);
        for j in 0..=2 * pairs {
            let seed = 74 * i as u32 + j;
            let (at, direction) = if j == 2 * pairs {
                (0.73, axis * 0.27)
            } else {
                let at = 0.024 + 0.338 * (j as f32 + random(seed + 103)) / pairs as f32;
                let side = if j.is_multiple_of(2) { 1.0 } else { -1.0 };
                let out = side * (0.53 + 0.29 * random(seed + 407));
                let reach = 0.11 * (0.82 + 0.29 * random(seed + 520)) * (0.87 + 0.35 * len);
                (at, (axis + axis.perp() * out) * (reach / len))
            };
            let width = 0.027 * (0.86 + 0.23 * random(seed + 854));
            paint(root + axis * at, direction, width, seed, false);
        }
    }
    mips(field, SPRIG)
}

fn mips(mut field: Vec<[u8; 4]>, size: usize) -> Vec<[u8; 4]> {
    // Average the four children in linear space. A far-away footprint then
    // converges to neutral without adding a new threshold at every distance.
    let (mut side, mut start) = (size, 0);
    while side > 1 {
        for y in (0..side).step_by(2) {
            for x in (0..side).step_by(2) {
                let k = start + y * side + x;
                let mip = std::array::from_fn(|c| {
                    let sum = field[k][c] as u16
                        + field[k + 1][c] as u16
                        + field[k + side][c] as u16
                        + field[k + side + 1][c] as u16;
                    ((sum + 2) / 4) as u8
                });
                field.push(mip);
            }
        }
        start += side * side;
        side /= 2;
    }
    field
}

pub(crate) fn bake(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    upload(device, queue, "cut turf and surface grit", SIDE, &pattern())
}

pub(crate) fn sprig(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    upload(device, queue, "leaflets", SPRIG, &leaflets())
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, name: &str, size: usize, data: &[[u8; 4]]) -> wgpu::TextureView {
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some(name),
                size: wgpu::Extent3d {
                    width: size as u32,
                    height: size as u32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: size.ilog2() + 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(data),
        )
        .create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprig_breaks_up_the_edges_and_filters_premultiplied_colour() {
        let data = leaflets();
        assert_eq!(data.len(), (4 * SPRIG * SPRIG - 1) / 3);
        assert!(data.iter().all(|t| t[1..].iter().all(|&c| c <= t[0])));
        let mut seen = 0;
        let mut inside = 0;
        let mut centre = [0usize; 2];
        let mut edge = [0usize; 2];
        for (i, pixel) in data[..SPRIG * SPRIG].iter().enumerate() {
            let radius = (i % SPRIG).abs_diff(SPRIG / 2) + (i / SPRIG).abs_diff(SPRIG / 2);
            if radius < SPRIG / 2 {
                inside += 1;
                seen += usize::from(pixel[0] > 0);
                if radius < SPRIG / 4 {
                    centre[usize::from(pixel[0] > 0)] += 1;
                } else if radius >= 3 * SPRIG / 8 {
                    edge[usize::from(pixel[0] > 0)] += 1;
                }
            }
        }
        let fill = seen as f32 / inside as f32;
        assert!((0.62..0.95).contains(&fill), "spray fills {fill} of the card");
        assert!(centre[1] > 4 * centre[0], "a thin core opens holes in the canopy");
        assert!(edge[1] < 3 * edge[0], "an opaque rim reveals the supporting diamond");
    }

    #[test]
    fn mip_chain_preserves_the_mean() {
        let data = pattern();
        assert_eq!(data.len(), (4 * SIDE * SIDE - 1) / 3);
        let last = data.last().unwrap();
        for c in 0..4 {
            let sum: usize = data[..SIDE * SIDE].iter().map(|t| t[c] as usize).sum();
            assert!(last[c].abs_diff((sum / (SIDE * SIDE)) as u8) <= 2);
            assert!((110..=144).contains(&last[c]));
        }
    }
}
