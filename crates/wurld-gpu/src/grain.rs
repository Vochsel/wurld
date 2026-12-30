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
    // (attachment height, tip x, tip y, half width). The two rows overlap
    // along a bent stem. Their tips break the outline on both sides.
    let leaves = [
        (0.05, 0.23, 0.29, 0.052),
        (0.10, 0.78, 0.32, 0.058),
        (0.15, 0.10, 0.415, 0.063),
        (0.22, 0.932, 0.455, 0.066),
        (0.303, 0.018, 0.524, 0.067),
        (0.352, 0.952, 0.562, 0.069),
        (0.437, 0.144, 0.664, 0.065),
        (0.492, 0.785, 0.705, 0.061),
        (0.56, 0.252, 0.761, 0.057),
        (0.621, 0.666, 0.831, 0.054),
        (0.69, 0.375, 0.878, 0.046),
        (0.744, 0.519, 0.98, 0.052),
    ];
    let bend = |y: f32| 0.5 + 0.33 * y * (1.0 - y) * (0.47 - y);
    let mut field = vec![[0_u8; 4]; SPRIG * SPRIG];
    for (i, pixel) in field.iter_mut().enumerate() {
        let p = (Vec2::new((i % SPRIG) as f32, (i / SPRIG) as f32) + 0.5) / SPRIG as f32;
        if p.y < 0.8 && (p.x - bend(p.y)).abs() < 0.013 * (1.0 - p.y) {
            *pixel = [255, 61, 128, 230];
        }
        for (j, &(base, x, y, width)) in leaves.iter().enumerate() {
            let origin = Vec2::new(bend(base), base);
            let d = Vec2::new(x, y) - origin;
            let t = d.dot(p - origin) / d.length_squared();
            if !(0.0..1.0).contains(&t) {
                continue;
            }
            let across = d.perp_dot(p - origin) / d.length();
            let bow = t * (1.0 - t);
            let curl = if j % 3 == 0 { -0.074 } else { 0.042 };
            let f = (across + curl * bow) / (width * 4.0 * bow + 1e-5);
            if f.abs() > 1.0 {
                continue;
            }
            let vein = (1.0 - (across + curl * bow).abs() * 240.0).max(0.0);
            let shade = 18.0 + 107.0 * t + 66.0 * unit_f32(mix32(j as u32 + 882)) + 39.0 * f.abs() + 45.0 * vein;
            *pixel = [
                255,
                shade as u8,
                (128.0 + 122.0 * f) as u8,
                (mix32(j as u32 + 951) >> 24) as u8,
            ];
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
        for (i, pixel) in data[..SPRIG * SPRIG].iter().enumerate() {
            if (i % SPRIG).abs_diff(SPRIG / 2) + (i / SPRIG).abs_diff(SPRIG / 2) < SPRIG / 2 {
                inside += 1;
                seen += usize::from(pixel[0] > 0);
            }
        }
        let fill = seen as f32 / inside as f32;
        assert!((0.62..0.95).contains(&fill), "spray fills {fill} of the card");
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
