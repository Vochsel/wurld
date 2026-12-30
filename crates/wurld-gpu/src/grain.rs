//! Procedural, area-filtered detail for surfaces and middle-distance foliage.
//! A tile of turf and mineral grit shares one fetch. Leaflets use a smaller map.
//! No random choice depends on the eye, frame clock or an instance's LOD.

use std::sync::Arc;
use wgpu::util::{DeviceExt, TextureDataOrder};
use wurld_core::hash::{mix32, unit_f32};
use wurld_core::{Geometry, Vec2, Vec3, names};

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

// The same pair of band-limited 3D fields drives stone in Three.js and
// the viewport. Keep the order of dice(4787) in engine/stone.js, including
// the interleaved channels. Each level averages eight cells before upload.
const ROCK: usize = 64;

fn mineral_field() -> Vec<[u8; 2]> {
    let mut s = 4787_u32;
    let mut next = || {
        s = s.wrapping_add(0x6d2b_79f5);
        let t = (s ^ (s >> 15)).wrapping_mul(s | 1);
        let t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61)) ^ t;
        ((t ^ (t >> 14)) >> 24) as u8
    };
    let mut data = Vec::with_capacity((ROCK * ROCK * ROCK * 8 - 1) / 7);
    data.extend((0..ROCK * ROCK * ROCK).map(|_| [next(), next()]));
    let mut offset = 0;
    let mut n = ROCK;
    while n > 1 {
        let offsets = [0, 1, n, n + 1, n * n, n * n + 1, n * n + n, n * n + n + 1];
        for z in (0..n).step_by(2) {
            for y in (0..n).step_by(2) {
                for x in (0..n).step_by(2) {
                    let i = offset + x + n * (y + n * z);
                    let mut sum = [4_u16; 2];
                    for j in offsets {
                        let [a, b] = data[i + j];
                        sum[0] += u16::from(a);
                        sum[1] += u16::from(b);
                    }
                    data.push(sum.map(|c| (c / 8) as u8));
                }
            }
        }
        offset += n * n * n;
        n /= 2;
    }
    data
}

pub(crate) fn mineral(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let side = ROCK as u32;
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("mineral volume"),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: side,
                },
                mip_level_count: side.ilog2() + 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rg8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            TextureDataOrder::MipMajor,
            bytemuck::cast_slice(&mineral_field()),
        )
        .create_view(&Default::default())
}

// Isolated mip chains keep the fine tips of one species out of its neighbour.
// Layer zero is always the procedural fallback. The entire array is 1.33 MiB.
const LAYERS: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Print {
    pub layer: u32,
    pub cover: f32,
    pub tint: Vec3,
    pub centre: Vec2,
    pub size: Vec2,
}

/// A shoot modelled in a unit frame, with its petiole at the origin and
/// its length along +Y, can be photographed straight down its local Z.
/// Avoid treating a loose group of leaves, a flower or a tuft as a shoot.
fn project(geometry: &Geometry, layer: u32) -> Option<(Print, Vec<[u8; 4]>)> {
    let positions = geometry.positions();
    let colours = geometry.points().get::<Vec3>(names::CD)?;
    let bounds = geometry.bounds();
    if bounds.min.x < -0.5
        || bounds.max.x > 0.5
        || bounds.min.y < 0.0
        || bounds.max.y > 1.0
        || bounds.size().z > 0.65
        || bounds.size().x < 0.25
        || bounds.size().y < 0.72
        || bounds.min.y > 0.08
    {
        return None;
    }
    // Trim unused margins from both the texture and its geometry. Leave
    // two transparent texels per side to isolate the filtered edges.
    let centre = bounds.centre().truncate();
    let size = bounds.size().truncate() * (SPRIG as f32 / (SPRIG - 4) as f32);
    // Four samples per texel. Resolve at the end so that subpixel stems
    // contribute their own pigment and area to the filtered silhouette.
    const SIDE: usize = SPRIG * 2;
    let mut image = vec![[0u8; 4]; SIDE * SIDE];
    for prim in 0..geometry.num_prims() {
        let &[a, b, c] = geometry.prim_points(prim) else {
            return None;
        };
        let [a, b, c] = [a, b, c].map(|i| i as usize);
        let colour = (colours[a] + colours[b] + colours[c]) / 3.0;
        let [a, b, c] = [a, b, c].map(|i| ((positions[i].truncate() - centre) / size + 0.5) * SIDE as f32);
        let lo = a.min(b).min(c).floor();
        let hi = a.max(b).max(c).ceil().min(Vec2::splat(SIDE as f32));
        let (u, v) = (b - a, c - a);
        let area = u.perp_dot(v);
        if area.abs() < 1e-6 {
            continue;
        }
        let pigment = (colour * 255.0).round().to_array().map(|x| x as u8);
        let pixel = [255, pigment[0], pigment[1], pigment[2]];
        for y in lo.y as usize..hi.y as usize {
            for x in lo.x as usize..hi.x as usize {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a;
                let s = p.perp_dot(v) / area;
                let t = u.perp_dot(p) / area;
                if s >= 0.0 && t >= 0.0 && s + t <= 1.0 {
                    image[x + y * SIDE] = pixel;
                }
            }
        }
    }
    let count = image.iter().filter(|p| p[0] != 0).count();
    let cover = count as f32 / image.len() as f32;
    if !(0.035..=0.6).contains(&cover) {
        return None;
    }
    // Encode relative to each channel's mean. A fine shoot might fill
    // only 8% of its square. Premultiplying the dark blue of the leaves
    // by that coverage would leave just one code value in a low mip.
    let sum: Vec3 = image
        .iter()
        .filter(|p| p[0] != 0)
        .map(|p| Vec3::new(p[1] as f32, p[2] as f32, p[3] as f32))
        .sum();
    let tint = (sum * (2.5 / (255.0 * count as f32))).max(Vec3::splat(0.01));
    for p in image.iter_mut().filter(|p| p[0] != 0) {
        for c in 0..3 {
            p[c + 1] = (p[c + 1] as f32 / tint[c]).round() as u8;
        }
    }
    let mut texels = mips(image, SIDE);
    texels.drain(..SIDE * SIDE);
    Some((
        Print {
            layer,
            cover,
            tint,
            centre,
            size,
        },
        texels,
    ))
}

pub(crate) struct Sprigs {
    texture: wgpu::Texture,
    candidates: Vec<usize>,
    layers: Vec<(usize, Print)>,
}

impl Sprigs {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("leaf sprays"),
            size: wgpu::Extent3d {
                width: SPRIG as u32,
                height: SPRIG as u32,
                depth_or_array_layers: LAYERS,
            },
            mip_level_count: SPRIG.ilog2() + 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
        });
        let atlas = Self {
            texture,
            candidates: Vec::new(),
            layers: Vec::new(),
        };
        atlas.write(queue, 0, &leaflets());
        atlas
    }

    pub fn view(&self) -> wgpu::TextureView {
        self.texture.create_view(&Default::default())
    }

    fn write(&self, queue: &wgpu::Queue, layer: u32, mut data: &[[u8; 4]]) {
        for mip_level in 0..=SPRIG.ilog2() {
            let side = (SPRIG as u32) >> mip_level;
            let (mip, rest) = data.split_at((side * side) as usize);
            let mut dest = self.texture.as_image_copy();
            dest.mip_level = mip_level;
            dest.origin.z = layer;
            queue.write_texture(
                dest,
                bytemuck::cast_slice(mip),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(side * 4),
                    rows_per_image: Some(side),
                },
                wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
            );
            data = rest;
        }
    }

    pub fn get(&self, key: usize) -> Option<Print> {
        self.layers.iter().find_map(|&(k, print)| (k == key).then_some(print))
    }

    /// Scene meshes own each Arc through this comparison. Keep the order
    /// from the scene, independent of allocation addresses and cache history.
    pub fn update(&mut self, queue: &wgpu::Queue, meshes: &[Arc<Geometry>]) -> Vec<usize> {
        let sources = meshes.iter().filter(|g| {
            g.instances.is_empty()
                && (96..=16384).contains(&g.num_prims())
                && g.points().has("flex")
                && g.materials.len() == 2
                && g.materials
                    .values()
                    .filter(|m| m.double_sided && m.subsurface > 0.0)
                    .count()
                    == 1
        });
        let keys: Vec<_> = sources.clone().map(|g| Arc::as_ptr(g) as usize).collect();
        if self.candidates == keys {
            return Vec::new();
        }
        self.candidates = keys;
        let old = std::mem::take(&mut self.layers);
        for source in sources {
            let key = Arc::as_ptr(source) as usize;
            let layer = self.layers.len() as u32 + 1;
            if layer >= LAYERS {
                break;
            }
            if let Some(&(_, print)) = old.iter().find(|(k, p)| *k == key && p.layer == layer) {
                self.layers.push((key, print));
            } else if let Some((print, pixels)) = project(source, layer) {
                self.write(queue, layer, &pixels);
                self.layers.push((key, print));
            }
        }
        old.iter()
            .filter(|p| !self.layers.contains(p))
            .chain(self.layers.iter().filter(|p| !old.contains(p)))
            .map(|&(k, _)| k)
            .collect()
    }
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
    fn mineral_matches_the_three_volume_and_averages_in_all_axes() {
        let data = mineral_field();
        let n = ROCK.pow(3);
        let hash = data[..n]
            .iter()
            .flatten()
            .fold(2_166_136_261_u32, |h, &x| (h ^ u32::from(x)).wrapping_mul(16_777_619));
        assert_eq!(hash, 2_328_597_810);
        assert_eq!(data.len(), (n * 8 - 1) / 7);
        for c in 0..2 {
            let original = [0, 1, 64, 65, 4096, 4097, 4160, 4161].map(|i| u16::from(data[i][c]));
            assert_eq!(u16::from(data[n][c]), (original.iter().sum::<u16>() + 4) / 8);
            assert!(data[data.len() - 1][c].abs_diff(128) < 3);
        }
    }

    #[test]
    fn projected_shoot_keeps_the_original_outline_and_tint_in_each_mip() {
        let mut shoot = Geometry::from_points(vec![
            Vec3::new(-0.4, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(-0.4, 0.8, 0.0),
        ]);
        shoot.add_polygon(&[0, 1, 2]);
        let tint = Vec3::new(0.1, 0.25, 0.03);
        shoot.points_mut().set(names::CD, vec![tint; 3]).unwrap();
        let (print, data) = project(&shoot, 7).unwrap();
        assert_eq!(print.layer, 7);
        assert!((print.cover * print.size.x * print.size.y - 0.16).abs() < 0.004);
        assert!(print.size.x * print.size.y < 0.35);
        assert_eq!(data.len(), (4 * SPRIG * SPRIG - 1) / 3);
        assert_eq!(data[SPRIG * 20 + 25][0], 255);
        assert_eq!(data[SPRIG * 20 + 119], [0; 4]);
        for &[alpha, r, g, b] in [&data[SPRIG * 20 + 25], data.last().unwrap()] {
            let recovered = Vec3::new(r as f32, g as f32, b as f32) * print.tint / alpha as f32;
            assert!((recovered - tint).abs().max_element() < 0.023);
        }
        shoot.positions_mut()[0].x = -3.0;
        assert!(project(&shoot, 7).is_none());
    }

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
