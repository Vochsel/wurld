//! A small periodic field of cut blades and mineral grit. The two materials
//! share one fetch and an area-filtered mip chain, generated once per device.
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
    // Average the four children in linear space. A far-away footprint then
    // converges to neutral without adding a new threshold at every distance.
    let (mut side, mut start) = (SIDE, 0);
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
    let data = pattern();
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("cut turf and surface grit"),
                size: wgpu::Extent3d {
                    width: SIDE as u32,
                    height: SIDE as u32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: SIDE.ilog2() + 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&data),
        )
        .create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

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
