//! Facades by split and repeat, and whole buildings made of four of them.
//!
//! A facade is split upward into a ground floor, upper floors and a cornice,
//! and each floor is split across into repeated bays. Every bay gets an
//! opening by its floor's rule, and trim is laid over the joints.

use super::parts::{Fitting, Opening, RoofSpec, Style, paint, roof, wall};
use super::site::{RailingSpec, railing};
use crate::util::kit::Mesh;
use wurld_core::material::PatternLayer;
use wurld_core::{Mat4, Material, Pattern, PatternSpace, Vec3};

pub const GROUND_KINDS: [&str; 5] = ["shop", "entrance", "windows", "garage", "blank"];
pub const BALCONY_KINDS: [&str; 3] = ["none", "juliet", "slab"];

#[derive(Clone, Debug)]
pub struct FacadeSpec {
    pub width: f32,
    pub floors: usize,
    pub ground_height: f32,
    pub floor_height: f32,
    pub bay_width: f32,
    /// Window width as a fraction of the bay.
    pub window_width: f32,
    /// Window height as a fraction of the floor height.
    pub window_height: f32,
    pub ground: String,
    pub balconies: String,
    pub bands: bool,
    pub pilasters: bool,
    pub cornice: f32,
    pub awning: bool,
    pub thickness: f32,
    pub style: Style,
    pub accent: Vec3,
}

impl FacadeSpec {
    pub fn height(&self) -> f32 {
        self.ground_height + self.floor_height * self.floors.saturating_sub(1) as f32
    }
}

/// Adds a facade from x = 0 to `width`, standing on y = 0, with its front to
/// +Z and the wall centred on z = 0.
pub fn facade(mesh: &mut Mesh, spec: &FacadeSpec) {
    let bays = ((spec.width / spec.bay_width.max(0.5)).round() as usize).max(1);
    let bay = spec.width / bays as f32;
    let (gh, fh) = (spec.ground_height, spec.floor_height);
    let height = spec.height();
    let half = spec.thickness * 0.5;
    let mut openings = Vec::new();
    let window = |x0: f32, y0: f32, room: f32| {
        let w = (bay * spec.window_width).min(bay - 0.3).max(0.3);
        let h = (room * spec.window_height).min(room - 0.4).max(0.3);
        Opening {
            x: x0 + (bay - w) * 0.5,
            y: y0 + ((room - h) * 0.55).min(1.0),
            w,
            h,
            fitting: Fitting::Window,
        }
    };
    // Ground floor: each bay by the ground rule.
    let door_bay = bays / 2;
    let fascia = (gh * 0.2).clamp(0.4, 0.9);
    for b in 0..bays {
        let x0 = b as f32 * bay;
        match spec.ground.as_str() {
            "shop" => {
                let glass_top = gh - fascia - 0.12;
                if b == door_bay {
                    let w = 1.1f32.min(bay - 0.4);
                    openings.push(Opening {
                        x: x0 + (bay - w) * 0.5,
                        y: 0.0,
                        w,
                        h: glass_top.min(2.3),
                        fitting: Fitting::Glazing,
                    });
                } else {
                    openings.push(Opening {
                        x: x0 + 0.22,
                        y: 0.5,
                        w: bay - 0.44,
                        h: glass_top - 0.5,
                        fitting: Fitting::Glazing,
                    });
                }
            }
            "entrance" => {
                if b == door_bay {
                    let w = 1.15f32.min(bay - 0.4);
                    openings.push(Opening {
                        x: x0 + (bay - w) * 0.5,
                        y: 0.0,
                        w,
                        h: 2.25f32.min(gh - 0.4),
                        fitting: Fitting::Door,
                    });
                } else {
                    openings.push(window(x0, 0.0, gh));
                }
            }
            "windows" => openings.push(window(x0, 0.0, gh)),
            "garage" => openings.push(Opening {
                x: x0 + 0.3,
                y: 0.0,
                w: bay - 0.6,
                h: (gh - 0.5).min(2.4),
                fitting: Fitting::Door,
            }),
            _ => {}
        }
    }
    // Upper floors: a window per bay, or a glazed door on to a balcony.
    for floor in 1..spec.floors {
        let y0 = gh + (floor - 1) as f32 * fh;
        for b in 0..bays {
            let x0 = b as f32 * bay;
            if spec.balconies == "slab" {
                let w = (bay * spec.window_width).min(bay - 0.3).max(0.6);
                openings.push(Opening {
                    x: x0 + (bay - w) * 0.5,
                    y: y0 + 0.02,
                    w,
                    h: (fh - 0.5).min(2.2),
                    fitting: Fitting::Glazing,
                });
            } else {
                openings.push(window(x0, y0, fh));
            }
        }
    }
    wall(mesh, spec.width, height, spec.thickness, 0.0, &openings, &spec.style);

    let prefix = &spec.style.prefix;
    let trim = mesh.define(prefix, "trim", spec.style.trim.clone());
    mesh.group("trim");
    if spec.bands {
        for floor in 1..spec.floors {
            let y = gh + (floor - 1) as f32 * fh;
            mesh.cuboid(
                Vec3::new(0.0, y - 0.09, half),
                Vec3::new(spec.width, y + 0.09, half + 0.05),
            );
        }
    }
    if spec.pilasters {
        for b in 0..=bays {
            let x = (b as f32 * bay).clamp(0.14, spec.width - 0.14);
            mesh.cuboid(Vec3::new(x - 0.14, 0.0, half), Vec3::new(x + 0.14, height, half + 0.07));
        }
    }
    if spec.cornice > 0.0 {
        let c = spec.cornice;
        mesh.cuboid(
            Vec3::new(-c * 0.3, height - 0.32, half),
            Vec3::new(spec.width + c * 0.3, height - 0.16, half + c * 0.5),
        );
        mesh.cuboid(
            Vec3::new(-c * 0.6, height - 0.16, half),
            Vec3::new(spec.width + c * 0.6, height, half + c),
        );
    }
    if spec.ground == "shop" {
        // The sign board over the shop window, and an awning if asked.
        mesh.define(prefix, "sign", paint(spec.accent, 0.5));
        mesh.group("sign");
        mesh.cuboid(
            Vec3::new(0.15, gh - fascia, half),
            Vec3::new(spec.width - 0.15, gh - 0.1, half + 0.06),
        );
        if spec.awning {
            mesh.define(
                prefix,
                "awning",
                Material {
                    base_color: spec.accent,
                    roughness: 0.8,
                    double_sided: true,
                    pattern: Some(PatternLayer {
                        pattern: Pattern::Stripes {
                            direction: Vec3::X,
                            width: 0.5,
                            duty: 0.5,
                        },
                        space: PatternSpace::Object,
                        color: Vec3::splat(0.85),
                        roughness: 0.8,
                        bump: 0.0,
                    }),
                    ..Default::default()
                },
            );
            mesh.group("awning");
            let (y1, y0, out) = (gh - fascia - 0.02, gh - fascia - 0.5, 1.3);
            let (a, b) = (
                Vec3::new(0.1, y1, half + 0.06),
                Vec3::new(spec.width - 0.1, y1, half + 0.06),
            );
            let (c, d) = (
                Vec3::new(spec.width - 0.1, y0, half + out),
                Vec3::new(0.1, y0, half + out),
            );
            mesh.quad_p(d, c, b, a);
            // A valance hangs from the front edge.
            mesh.quad_p(d - Vec3::Y * 0.22, c - Vec3::Y * 0.22, c, d);
            mesh.tri_p(a, d, a - Vec3::Y * 0.48);
            mesh.tri_p(b, b - Vec3::Y * 0.48, c);
        }
    }
    if spec.balconies != "none" {
        let rail = RailingSpec {
            style: "bars".to_owned(),
            height: 1.0,
            spacing: bay,
            rails: 0,
            color: Vec3::splat(0.04),
            metallic: true,
            prefix: prefix.clone(),
        };
        for floor in 1..spec.floors {
            let y = gh + (floor - 1) as f32 * fh;
            for b in 0..bays {
                let x0 = b as f32 * bay;
                let w = (bay * spec.window_width).min(bay - 0.3).max(0.6);
                let (l, r) = (x0 + (bay - w) * 0.5 - 0.12, x0 + (bay + w) * 0.5 + 0.12);
                if spec.balconies == "slab" {
                    let out = 1.25;
                    mesh.material(&trim).group("balcony");
                    mesh.cuboid(Vec3::new(l - 0.1, y - 0.16, half), Vec3::new(r + 0.1, y, half + out));
                    let z = half + out - 0.05;
                    let path = [
                        Vec3::new(l - 0.05, y, half + 0.02),
                        Vec3::new(l - 0.05, y, z),
                        Vec3::new(r + 0.05, y, z),
                        Vec3::new(r + 0.05, y, half + 0.02),
                    ];
                    railing(
                        mesh,
                        &path,
                        &RailingSpec {
                            spacing: 3.0,
                            style: "glass".to_owned(),
                            ..rail.clone()
                        },
                    );
                } else {
                    // A juliet balcony: a guard rail across the window.
                    let sill = y + ((fh - (fh * spec.window_height).min(fh - 0.4)) * 0.55).min(1.0);
                    let path = [
                        Vec3::new(l + 0.1, sill, half + 0.09),
                        Vec3::new(r - 0.1, sill, half + 0.09),
                    ];
                    railing(
                        mesh,
                        &path,
                        &RailingSpec {
                            height: 0.8,
                            spacing: 3.0,
                            ..rail.clone()
                        },
                    );
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct BuildingSpec {
    pub depth: f32,
    pub front: FacadeSpec,
    /// `same`, `windows` or `blank`: what the sides and back look like.
    pub sides: String,
    pub roof: RoofSpec,
    pub rooftop: bool,
}

/// Adds a building centred on the origin, with its front to +Z.
pub fn building(mesh: &mut Mesh, spec: &BuildingSpec) {
    let (w, d) = (spec.front.width, spec.depth);
    let height = spec.front.height();
    let t = spec.front.thickness;
    let other = |width: f32| FacadeSpec {
        width,
        ground: match spec.sides.as_str() {
            "same" => spec.front.ground.clone(),
            "blank" => "blank".to_owned(),
            _ => "windows".to_owned(),
        },
        floors: if spec.sides == "blank" { 1 } else { spec.front.floors },
        ground_height: if spec.sides == "blank" {
            height
        } else {
            spec.front.ground_height
        },
        awning: spec.sides == "same" && spec.front.awning,
        pilasters: spec.sides != "blank" && spec.front.pilasters,
        bands: spec.sides != "blank" && spec.front.bands,
        balconies: if spec.sides == "same" {
            spec.front.balconies.clone()
        } else {
            "none".to_owned()
        },
        ..spec.front.clone()
    };
    let sides = [
        (
            spec.front.clone(),
            Mat4::from_translation(Vec3::new(-w * 0.5, 0.0, d * 0.5 - t * 0.5)),
        ),
        (
            other(w),
            Mat4::from_rotation_y(std::f32::consts::PI)
                * Mat4::from_translation(Vec3::new(-w * 0.5, 0.0, d * 0.5 - t * 0.5)),
        ),
        (
            other(d),
            Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)
                * Mat4::from_translation(Vec3::new(-d * 0.5, 0.0, w * 0.5 - t * 0.5)),
        ),
        (
            other(d),
            Mat4::from_rotation_y(-std::f32::consts::FRAC_PI_2)
                * Mat4::from_translation(Vec3::new(-d * 0.5, 0.0, w * 0.5 - t * 0.5)),
        ),
    ];
    for (side, place) in sides {
        let mut part = Mesh::new();
        facade(&mut part, &side);
        mesh.append(&part, &place);
    }
    let mut top = Mesh::new();
    roof(&mut top, &spec.roof);
    if spec.rooftop && spec.roof.kind == "flat" {
        // A lift overrun and plant on the roof.
        top.define(&spec.front.style.prefix, "plant", paint(Vec3::splat(0.45), 0.6));
        top.group("plant");
        let y = spec.roof.thickness;
        top.cuboid(
            Vec3::new(-w * 0.12, y, -d * 0.3),
            Vec3::new(w * 0.12, y + 2.4, -d * 0.05),
        );
        top.cuboid(
            Vec3::new(w * 0.2, y, -d * 0.1),
            Vec3::new(w * 0.2 + 1.6, y + 1.1, -d * 0.1 + 1.1),
        );
        top.cuboid(
            Vec3::new(w * 0.2, y, d * 0.08),
            Vec3::new(w * 0.2 + 1.6, y + 1.1, d * 0.08 + 1.1),
        );
    }
    mesh.append(&top, &Mat4::from_translation(Vec3::Y * height));
}
