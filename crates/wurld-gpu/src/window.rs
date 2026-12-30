//! Vertical sheets in a tagged room. Group coplanar panes while leaving
//! actual gaps such as sliding doors open. Sun and glossy reflections
//! can then test the windows with the same inexpensive ray queries.
use crate::{field::Crown, flat::Flat};
use bytemuck::{Pod, Zeroable};
use std::f32::consts::TAU;
use wurld_core::{Vec3, Vec4, math::atan2, names};

const COUNT: usize = 8;

#[repr(C)]
#[derive(Default, Clone, Copy, Pod, Zeroable)]
pub(crate) struct Pane {
    // Horizontal plane normal and constant, then bounds along the
    // horizontal tangent and vertical. A zero normal ends the list.
    plane: [f32; 4],
    rect: [f32; 4],
}

pub(crate) type Windows = [Pane; COUNT];

impl Pane {
    fn from_triangle([a, b, c]: [Vec3; 3]) -> Option<Self> {
        let n = (b - a).cross(c - a).try_normalize()?;
        if n.y.abs() > 0.001 {
            return None;
        }
        let side = Vec3::new(n.z, 0.0, -n.x).normalize();
        let n = side.cross(Vec3::Y);
        let [u, v, w] = [a, b, c].map(|p| side.dot(p));
        Some(Self {
            plane: n.extend(-n.dot(a)).to_array(),
            rect: [
                u.min(v).min(w),
                a.y.min(b.y).min(c.y),
                u.max(v).max(w),
                a.y.max(b.y).max(c.y),
            ],
        })
    }

    fn merge(&mut self, other: Self) -> bool {
        let [l, b, r, t] = self.rect;
        let [x, y, u, v] = other.rect;
        // Only close jambs up to 6 cm wide. In particular a glazed
        // balustrade and a picture window cannot become one tall pane.
        if (Vec4::from_array(self.plane) - Vec4::from_array(other.plane))
            .abs()
            .max_element()
            > 0.012
            || (y - b).abs() > 0.025
            || (v - t).abs() > 0.025
            || x > r + 0.06
            || u < l - 0.06
        {
            return false;
        }
        self.rect = [l.min(x), b.min(y), r.max(u), t.max(v)];
        true
    }

    fn area(self) -> f32 {
        let [l, b, r, t] = self.rect;
        (r - l) * (t - b)
    }
}

#[derive(Default)]
pub(crate) struct Sheets(Vec<Pane>);

impl Sheets {
    pub fn add(&mut self, triangle: [Vec3; 3]) {
        let Some(mut pane) = Pane::from_triangle(triangle) else {
            return;
        };
        if !pane.area().is_finite() {
            return;
        }
        // Merge on both sides even when the missing centre panel was
        // visited last. Bound work on intricate decorative meshes.
        self.0.retain(|old| !pane.merge(*old));
        if self.0.len() < 128 {
            self.0.push(pane);
        }
    }

    pub fn finish(mut self) -> Windows {
        self.0.sort_by(|a, b| b.area().total_cmp(&a.area()));
        let mut out = Windows::default();
        for (slot, pane) in out.iter_mut().zip(self.0) {
            *slot = pane;
        }
        out
    }
}

// Store diffuse reflectance and sky coverage, never a photograph or
// pre-lit colour. One full turn, slopes from -0.4 to 0.4. The angular
// footprint of a typical pane is smaller than one filtered texel at 50 m.
const WIDTH: usize = 2048;
const HEIGHT: usize = 224;

pub(crate) struct Outlook {
    pub eye: Vec3,
    texels: Vec<[u8; 4]>,
}

fn azimuth(d: Vec3) -> f32 {
    (0.5 + atan2(d.x, d.z) / TAU) * WIDTH as f32
}

fn row(slope: f32) -> f32 {
    (0.5 + slope * 1.25) * HEIGHT as f32
}

fn pigment(colour: Vec3) -> [u8; 4] {
    let [r, g, b] = (colour.clamp(Vec3::ZERO, Vec3::ONE) * 255.0 + 0.5)
        .to_array()
        .map(|v| v as u8);
    [r, g, b, 255]
}

impl Outlook {
    pub fn ground(g: &wurld_core::Geometry) -> bool {
        (crate::hills::surveyed(g) || crate::scene::turf_grid(g)) && g.points().get::<Vec3>(names::CD).is_some()
    }

    pub fn bake(panes: &Windows, flat: &Flat, crowns: &[Crown]) -> Option<Self> {
        let pane = panes[0];
        if pane.area() < 0.5 {
            return None;
        }
        let [l, b, r, t] = pane.rect;
        let [x, _, z, w] = pane.plane;
        let eye = Vec3::new(z, 0.0, -x) * (0.5 * (l + r)) + Vec3::Y * (0.5 * (b + t)) - Vec3::new(x, 0.0, z) * w;
        // Sweep each painted terrain grid from the elevation of the
        // largest opening. Keep the crest, with its distance and colour.
        let mut crest = vec![(-0.4_f32, f32::INFINITY, Vec3::ZERO); WIDTH];
        let surfaces: Vec<_> = flat.meshes.iter().map(|g| Self::ground(g).then_some(g)).collect();
        for at in &flat.instances {
            // Compound plants are numbered after the plain meshes.
            let Some(Some(mesh)) = surfaces.get(at.mesh as usize) else {
                continue;
            };
            let cd = mesh.points().get::<Vec3>(names::CD).unwrap();
            for (&p, &c) in mesh.positions().iter().zip(cd) {
                let d = at.transform.transform_point3(p) - eye;
                let dist = (d.x * d.x + d.z * d.z).sqrt();
                if !(12.0..=3600.0).contains(&dist) {
                    continue;
                }
                let slope = d.y / dist;
                let bin = azimuth(d) as usize % WIDTH;
                if slope > crest[bin].0 {
                    crest[bin] = (slope, dist, c * at.tint);
                }
            }
        }
        let mut texels = vec![[0; 4]; WIDTH * HEIGHT];
        let mut depth = vec![f32::INFINITY; WIDTH * HEIGHT];
        for i in 0..WIDTH {
            // A distant grid cell can span more than one angular bin.
            let (slope, range, colour) = (i + WIDTH - 2..=i + WIDTH + 2)
                .map(|j| crest[j % WIDTH])
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap();
            let top = row(slope).min(HEIGHT as f32) as usize;
            for j in 0..top {
                let k = j * WIDTH + i;
                let low = (top - j) as f32 / HEIGHT as f32;
                depth[k] = range / (1.0 + low * 0.24 * range);
                texels[k] = pigment(colour * (0.67 + 0.33 * (low * 4.0).min(1.0)));
            }
        }
        for crown in crowns {
            let [x, y, z, _] = crown.root;
            let [centre, wide, high] = crown.shape;
            let d = Vec3::new(x, y + centre, z) - eye;
            let dist = (d.x * d.x + d.z * d.z).sqrt();
            if !(4.0..1400.0).contains(&dist) || d.y.abs() > 0.4 * dist + high {
                continue;
            }
            let u = azimuth(d);
            let v = row(d.y / dist);
            let a = (wide * WIDTH as f32 / (dist * TAU)).clamp(0.6, 260.0);
            let b = (high * HEIGHT as f32 / (dist * 0.8)).max(0.6);
            for j in (v - b).max(0.0) as usize..(v + b).ceil().min(HEIGHT as f32) as usize {
                let p = (j as f32 + 0.5 - v) / b;
                for i in (u - a).floor() as i32..(u + a).ceil() as i32 {
                    let k = j * WIDTH + i.rem_euclid(WIDTH as i32) as usize;
                    if depth[k] < dist {
                        continue;
                    }
                    let q = (i as f32 + 0.5 - u) / a;
                    let grain = (k as u32).wrapping_mul(0x9e3779b9);
                    let noise = ((grain ^ (grain >> 16)) & 255) as f32 / 255.0;
                    if p * p + q * q < 0.50 + noise * 0.73 {
                        depth[k] = dist;
                        texels[k] = pigment(Vec3::new(0.075, 0.106, 0.039) * (0.41 + 0.55 * noise + 0.31 * p));
                    }
                }
            }
        }
        Some(Self { eye, texels })
    }
}

pub(crate) fn upload(device: &wgpu::Device, queue: &wgpu::Queue, view: Option<&Outlook>) -> wgpu::TextureView {
    use wgpu::util::{DeviceExt, TextureDataOrder};
    let (width, height, bytes): (_, _, &[u8]) = match view {
        Some(v) => (WIDTH as u32, HEIGHT as u32, bytemuck::cast_slice(&v.texels)),
        None => (1, 1, &[0; 4]),
    };
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("window outlook"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            TextureDataOrder::MipMajor,
            bytes,
        )
        .create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compound_plants_are_not_treated_as_ground_meshes() {
        let mut sheets = Sheets::default();
        sheets.add([Vec3::ZERO, Vec3::X, Vec3::Y * 2.0]);
        let flat = Flat {
            instances: vec![wurld_core::FlatInstance {
                mesh: 0,
                transform: wurld_core::Mat4::IDENTITY,
                tint: Vec3::ONE,
                id: -1,
            }],
            ..Default::default()
        };
        let panes = sheets.finish();
        let crown = Crown::new([0.5, 0.0, 25.0, 7.0]);
        let view = Outlook::bake(&panes, &flat, &[crown]).unwrap();
        assert_eq!(view.eye, Vec3::new(0.5, 1.0, 0.0));
        assert!(view.texels.iter().any(|p| p[3] == 255));
        assert_eq!(view.texels, Outlook::bake(&panes, &flat, &[crown]).unwrap().texels);
        assert!(Outlook::bake(&Windows::default(), &flat, &[crown]).is_none());
    }

    #[test]
    fn joins_out_of_order_windows_but_preserves_door_and_guard() {
        let mut panes = Sheets::default();
        for (x, h) in [(0.0, 3.0), (2.03, 3.0), (1.01, 3.0), (5.0, 3.0), (3.04, 1.0)] {
            let p = Vec3::new(x, 0.0, 0.0);
            for tri in [
                [p, p + Vec3::X, p + h * Vec3::Y],
                [p + Vec3::X, p + Vec3::X + h * Vec3::Y, p + h * Vec3::Y],
            ] {
                panes.add(tri);
            }
        }
        panes.add([Vec3::ZERO, Vec3::X, Vec3::Z]);
        let result = panes.finish();
        assert!((result[0].area() - 9.09).abs() < 1e-4);
        assert!((result[1].area() - 3.0).abs() < 1e-4);
        assert!((result[2].area() - 1.0).abs() < 1e-4);
        assert_eq!(result[3].area(), 0.0);
    }
}
