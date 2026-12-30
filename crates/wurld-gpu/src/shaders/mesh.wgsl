struct Material {
    base_color: vec4<f32>,       // rgb, alpha
    params: vec4<f32>,           // roughness, metallic, transmission, ior
    emission: vec4<f32>,         // rgb, subsurface
    subsurface_color: vec4<f32>, // rgb, 1 if double sided
    pattern_i: vec4<u32>,
    pattern_a: vec4<f32>,
    pattern_b: vec4<f32>,        // bump in metres, layer roughness, 1 for world space
    pattern_color: vec4<f32>,
    scatter: vec4<f32>,          // how far light travels inside in metres, 1 for a thin clear shell
    layers: vec4<f32>,           // coat, coat roughness, sheen, sheen roughness
}

@group(1) @binding(0) var<uniform> material: Material;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) tint: vec4<f32>,
    @location(7) anchor: vec4<f32>,
    @location(8) detail: vec2<f32>,
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) object: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) color: vec3<f32>,
    // Where the point is on screen without jitter (x, y, w), now and in the last frame.
    @location(4) now: vec3<f32>,
    @location(5) before: vec3<f32>,
    // How much rougher than its material: a card that stands for many leaves has no one glint.
    @location(6) rougher: f32,
    @location(7) @interpolate(flat) lod_fade: f32,
    @location(8) @interpolate(flat) plant_height: f32, // Negative for a sward blade.
    @location(9) sprig_uv: vec3<f32>,
    // Sky and sun visibility, then sprig phase, bark height or integrated stubble light.
    @location(10) crown: vec3<f32>,
}

struct Lit {
    @location(0) color: vec4<f32>,
    // How far the surface moved since the last frame, in screen widths and heights.
    @location(1) motion: vec4<f32>,
}

struct Shaded {
    color: vec4<f32>,
    sunlight: f32,
}

// A bank holds upright shoots even where the soil faces the sun. The
// tilted cut sees the beam at its tips, but much of its projected area
// is shaded by neighbouring blades. Limit only the extra direct light
// over a level lawn. The grazing view already hides the bright tips.
fn sward_shelter(nl: f32, edge: f32, view_y: f32) -> f32 {
    let gain = max(0.0, nl - max(0.16, frame.sun_dir.y)) / max(0.16, nl);
    // Looking down through the tips reveals the shaded thatch. A side
    // view sees much more of the sunlit profile, especially across a hill.
    let bed = 0.5 + 0.92 * smoothstep(0.01, 0.20, view_y);
    return min(0.71, gain * bed * (1.0 - 0.49 * edge));
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    return mesh_vertex(in, false);
}

// A captured pose deforms within a placement that may itself be
// walking or turning. Project the corresponding point of the last draw.
@vertex
fn vs_actor(in: VertexIn, @location(9) last: vec3<f32>, @location(10) r0: vec4<f32>,
            @location(11) r1: vec4<f32>, @location(12) r2: vec4<f32>) -> VertexOut {
    var out = mesh_vertex(in, false);
    let p = vec4<f32>(last, 1.0);
    let was = vec4<f32>(dot(r0, p), dot(r1, p), dot(r2, p), 1.0);
    let clip = (frame.prev_view_proj * was).xyw;
    out.before = select(out.now, clip, clip.z > 1e-5);
    return out;
}

@vertex
fn vs_reflected(in: VertexIn) -> VertexOut {
    return mesh_vertex(in, true);
}

// Noise with a rougher recessed phase is the porous stone finish.
// Its ordered bedding axes follow the block. Surface weathering follows
// the water and gravity, irrespective of the angle of the bed.
fn porous_stone() -> bool {
    return material.pattern_i.x == 1u && material.pattern_b.z < 0.5 &&
        material.pattern_b.x < 0.0 && material.pattern_b.y > material.params.x;
}

fn mesh_vertex(in: VertexIn, reflected: bool) -> VertexOut {
    let origin = vec3<f32>(in.m0.w, in.m1.w, in.m2.w);
    var eye = frame.camera.xyz;
    if reflected { eye -= 2.0 * above_mirror(eye) * mirror_normal(); }
    // Hold the blade geometry throughout a take. The specular response
    // and subpixel coverage below still need the current viewing angle.
    let actual_eye = eye;
    if frame.shadow.z > 0.5 && in.detail.y != 0.0 {
        eye = film_eye(origin);
    }
    let pixels = select(frame.wind_time.w, frame.mirror.z, reflected);
    let scale = detail_scale(in.detail, origin, eye, pixels, in.anchor.w);
    let p = vec4<f32>(in.position * scale, 1.0);
    var rest = vec3<f32>(dot(in.m0, p), dot(in.m1, p), dot(in.m2, p));
    var pigment = in.color;
    var bend = vec3<f32>(0.0);
    var blade_tip = 0.0;
    if in.detail.x < 0.0 {
        let blade = sward_blade(in.position, in.normal, in.m0, in.m1, in.m2, in.detail.x, in.anchor.w, scale.y);
        bend = blade.bend;
        blade_tip = blade.tip;
        rest += bend * p.y;
        // Tips bleach from green through ochre, leaving the sheath in shade.
        let straw = in.color.g * vec3<f32>(1.46, 1.14, 0.42);
        pigment = mix(pigment, straw, blade.dry * (1.0 - 0.64 * frame.effects.w)) * blade.lift;
    }
    let bands = wind_bands(in.anchor, frame.wind, frame.wind_time.x, frame.camera.xyz, frame.proj.y);
    let world = rest + wind_offset(rest, in.anchor, frame.wind, frame.wind_time.x, frame.camera.w, bands);
    let r0 = in.m0.xyz + vec3<f32>(0.0, bend.x, 0.0);
    let r1 = in.m1.xyz + vec3<f32>(0.0, bend.y, 0.0);
    let r2 = in.m2.xyz + vec3<f32>(0.0, bend.z, 0.0);
    var out: VertexOut;
    if reflected {
        out.clip = frame.reflected_view_proj * vec4<f32>(world, 1.0);
    } else {
        // A frozen scene can still move through the frame as the camera pans.
        var was = world;
        if frame.wind_time.y != frame.camera.w {
            was = rest + wind_offset(rest, in.anchor, frame.wind, frame.wind_time.x, frame.wind_time.y, bands);
        }
        out.clip = frame.view_proj * vec4<f32>(world, 1.0);
        out.now = (frame.plain_view_proj * vec4<f32>(world, 1.0)).xyw;
        out.before = (frame.prev_view_proj * vec4<f32>(was, 1.0)).xyw;
    }
    out.world = world;
    out.object = in.position;
    if porous_stone() {
        // Local metres, including the dimensions of each placed rock.
        // Phase follows the block through translation and rotation.
        let size = sqrt(in.m0.xyz * in.m0.xyz + in.m1.xyz * in.m1.xyz + in.m2.xyz * in.m2.xyz);
        out.object = size * in.position + 7.31 * size.zxy;
    }
    // The cofactor matrix keeps normals perpendicular even when distant blades
    // grow wider than they grow tall. The scale can be zero for a faded blade.
    let magnitude = length(in.normal);
    let corner = sprig_corner(in.anchor.w, magnitude);
    out.sprig_uv = sprig_coords(corner);
    let normal = in.normal / (max(scale, vec3<f32>(0.001)) * select(1.0, magnitude, corner > 0.0));
    out.normal = vec3<f32>(dot(cross(r1, r2), normal), dot(cross(r2, r0), normal), dot(cross(r0, r1), normal));
    out.color = pigment * in.tint.rgb;
    // A single projected shoot retains a dominant orientation. Only
    // compressed groups of distant shoots approach diffuse spheres.
    let spread = select(0.55, 0.32 + 0.135 * floor(out.sprig_uv.z / 16.0), corner >= 6.0);
    out.rougher = select(clamp(1.0 - magnitude, 0.0, 1.0), spread, corner > 0.0);
    let fade_anchor = select(in.anchor, vec4<f32>(origin, 0.0), in.detail.x > 1.5);
    out.lod_fade = tree_fade(in.tint.w, fade_anchor, eye);
    out.plant_height = abs(in.anchor.w);
    out.crown = vec3<f32>(1.0, 1.0, 0.0);
    if in.detail.x < 0.0 {
        // A blade sees little sky between the dense shoots at its foot.
        // The exposed tip is thinner and transmits more light.
        out.plant_height = -out.plant_height;
        // When a cut blade covers a fraction of a pixel its two faces
        // converge to the response of the swath. Average the direct light
        // before shading, keeping both the blade shadow and the blade tip.
        let axis = vec3<f32>(in.m0.y, in.m1.y, in.m2.y);
        let up = axis / max(0.001, length(axis));
        let metres = max(0.01, distance(actual_eye, origin));
        let towards = (actual_eye - origin) / metres;
        let edge = 1.0 - smoothstep(0.05, 0.52, abs(dot(up, towards)));
        let cropped = 1.0 - smoothstep(0.046, 0.078, abs(in.anchor.w));
        let half_width = select(frame.proj.y, frame.mirror.z, reflected) * 0.00135 / metres;
        let mat = cropped * (0.86 - 0.22 * edge) * (1.0 - smoothstep(0.12, 0.76, half_width));
        let nl = max(0.0, dot(up, frame.sun_dir.xyz));
        let bed = nl * (1.0 - sward_shelter(nl, edge, towards.y)) * mix(1.74, 0.56, blade_tip);
        out.crown = vec3<f32>(0.82 + 0.24 * blade_tip, (0.65 + 0.4 * blade_tip) * (1.0 - mat), mat * bed);
        out.rougher = 0.54 - 0.28 * blade_tip;
    }
    if out.plant_height > 2.0 {
        // The bole and the lower skirts of the crown see less of the sky.
        let rise = smoothstep(0.08, 0.95, (rest.y - in.anchor.y) / out.plant_height);
        out.color *= mix(vec3<f32>(0.57, 0.61, 0.62), vec3<f32>(1.16, 1.04, 0.98), rise);
        // Approximate the exposed side of a bough at the scale of the tree.
        // Keep the same light on a shoot and its individual leaves. Wind
        // moves both through the atlas shadows without moving this envelope.
        let r = (rest - in.anchor.xyz) / out.plant_height - vec3<f32>(0.0, 0.68, 0.0);
        let shell = smoothstep(0.09, 0.36, length(r));
        let facing = r * inverseSqrt(max(dot(r, r), 0.004));
        let sky = smoothstep(-0.62, 0.58, facing.y);
        let sun = smoothstep(-0.77, 0.68, dot(facing, frame.sun_dir.xyz));
        out.crown.x = (0.53 + 0.47 * shell) * (0.73 + 0.27 * sky);
        out.crown.y = (0.815 + 0.185 * shell) * (0.63 + 0.72 * sun);
        out.crown.z = rest.y - in.anchor.y;
        if material.pattern_i.x == 0u && material.emission.w == 0.0 {
            // Physical bark coordinates before wind, in metres above
            // the soil. A branch and its parent share one continuous field.
            out.object = rest - in.anchor.xyz;
        }
        if corner > 0.0 {
            let shelter = clamp(4.0 * (magnitude - corner), 0.0, 1.0);
            // Light scattered through a bough varies with its exposure
            // to the sky. Share this envelope across the cluster while
            // individual shoots retain the direction of their leaves.
            let bough = smoothstep(0.32, 0.725, spread);
            out.crown.x *= (1.09 - 0.39 * shelter) * (1.0 + 0.16 * bough * sky);
            out.crown.y *= (1.09 - 0.28 * shelter) * (1.0 + 0.11 * bough * sun);
        }
    }
    if corner > 0.0 {
        // A single screen-door test for all the translucent layers would
        // punch holes right through a dense crown. Anchor the phase to the
        // rest pose so it stays put through camera motion and wind.
        out.crown.z = dot(rest - in.anchor.xyz, vec3<f32>(1.31, 2.43, 1.73));
    }
    // A tree far enough away is drawn as its impostor instead.
    if in.anchor.w < 0.0 && distance(eye, in.anchor.xyz) > -in.anchor.w * frame.wind_time.z {
        out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    }
    return out;
}

// A cheap band of zero-mean, non-repeating detail. Use physical space so the
// same pores, tufts and fissures stay put across camera moves and LOD changes.
fn grain_band(p: vec2<f32>, span: f32, seed: u32) -> f32 {
    if span >= 1.0 { return 0.0; }
    let cell = bitcast<vec2<u32>>(vec2<i32>(floor(p)));
    let sx = 0x85EBCA6Bu;
    let sy = 0xC2B2AE35u;
    let h = cell.x * sx + cell.y * sy + seed;
    let t = fract(p);
    let w = t * t * (3.0 - 2.0 * t);
    let a = mix(unit_f32(mix32(h)), unit_f32(mix32(h + sx)), w.x);
    let b = mix(unit_f32(mix32(h + sy)), unit_f32(mix32(h + sx + sy)), w.x);
    return (mix(a, b, w.y) - 0.5) * (1.0 - smooth01(0.28, 1.0, span));
}

fn rotate_grain(p: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(0.8 * p.x + 0.6 * p.y, 0.8 * p.y - 0.6 * p.x);
}

// Independent rotations keep blade strokes from lining up across scales.
// Explicit gradients preserve the narrow axis of a long grazing footprint.
fn detail_at(p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, scale: f32) -> vec4<f32> {
    return textureSampleGrad(grain_map, grain_sampler, p * scale, dx * scale, dy * scale) - vec4<f32>(0.51, 0.5, 0.5, 0.5);
}

// The two channels of the mineral volume match the landscape's quarry
// and aggregate. The supplied derivatives include the angle of the face.
// At a distance every band converges to its mean without an LOD switch.
fn mineral(p: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, rate: f32) -> vec2<f32> {
    let scale = rate * (1.0 / 64.0);
    return textureSampleGrad(mineral_map, grain_sampler, p * scale, dx * scale, dy * scale).rg - 0.5;
}

struct Patina {
    tint: vec3<f32>,
    relief: f32,
    roughness: f32,
}

fn stone_patina(p: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, world: vec3<f32>, up: f32) -> Patina {
    let mass = mineral(p, dx, dy, 2.37);
    let fracture = mineral(p, dx, dy, 7.47);
    let warp = p + 0.036 * mass.grg + 0.009 * fracture.rgr;
    let tilted = vec3<f32>(warp.x, warp.y + dot(warp.xz, vec2<f32>(0.069,-0.043)), warp.z);
    let aspect = vec3<f32>(0.19, 1.0, 0.17);
    let fine = vec3<f32>(0.51, 1.0, 0.43);
    let bed = mineral(tilted * aspect, dx * aspect, dy * aspect, 22.3);
    let flake = mineral(tilted * fine, dx * fine, dy * fine, 55.7);
    let sand = mineral(p, dx * 0.74, dy * 0.74, 92.4);
    let quartz = mineral(p, dx * 0.66, dy * 0.66, 219.7);
    let pores = mineral(p, dx * 0.61, dy * 0.61, 607.0);
    let span = max(length(dx), length(dy));
    let close = 1.0 - smooth01(0.002, 0.0075, span);

    // Bedding breaks into shallow ledges with a recessed, darker seam.
    let edge = max(-fracture.r, -0.09 - bed.g) + 0.17 * sand.g + 0.26 * flake.r;
    let chip = 1.0 - smooth01(-0.13, -0.022, edge);
    let terrace = smooth01(-0.07, 0.12, 0.79 * fracture.g + 0.21 * bed.r);
    let seam = (1.0 - smooth01(0.009, 0.061, abs(bed.r + 0.23 * flake.r + 0.073 * sand.g - 0.016)))
        * (1.0 - smooth01(0.012,0.055, span));
    let pit = smooth01(0.097, 0.189, 0.48 * sand.g + 0.24 * flake.r + 0.28 * quartz.g);
    let crust = smooth01(0.119, 0.21, 0.23 * bed.g + 0.31 * sand.r + 0.46 * quartz.g);
    let iron = smooth01(-0.23, 0.26, 0.49 * mass.r + 0.38 * bed.g + 0.13 * sand.r);
    let grain = dot(sand, vec2<f32>(0.51, 0.14)) + 0.67 * quartz.r + 0.76 * close * pores.g;
    let value = 0.97 + 0.14 * smooth01(0.17, 0.86, up) + 0.23 * (terrace - 0.5)
        + 0.27 * bed.r + 0.32 * flake.r + grain;
    let rock = mix(vec3<f32>(0.66, 0.746, 0.85), vec3<f32>(1.16, 1.032, 0.824), iron);
    var tint = rock * (value + 0.60 * max(0.62 - value, 0.0)) + vec3<f32>(0.36, 0.34, 0.31) * crust;

    // Runoff crosses joints. Stained faces collect dark deposits and moss,
    // while isolated pale colonies favour exposed upper surfaces.
    let scale = vec3<f32>(1.0, 0.22, 1.0);
    let q = world * scale;
    let wash = mineral(q, dpdx(q), dpdy(q), 13.26);
    let stain = smooth01(-0.018, 0.29, wash.r + 0.22 * sand.g + 0.18 * flake.r);
    let damp = bank_wetness(world);
    // Catch runoff at the edges of vertical fissures. A continuous
    // stain follows the waterline even as the mineral beds rotate.
    let shelter = max(damp, 0.86 * stain + 0.24 * seam);
    let moss = smooth01(-0.03, 0.20, 0.49 * wash.g + 0.26 * flake.g + 0.25 * sand.g) * shelter;
    let lichen = smooth01(0.112, 0.186, 0.48 * fracture.r + 0.26 * flake.g + 0.17 * sand.g + 0.09 * quartz.r)
        * (1.0 - damp);
    tint *= (1.0 - 0.31 * chip - 0.42 * pit - 0.298 * seam) * (1.0 - 0.255 * stain);
    tint *= mix(vec3<f32>(1.0), vec3<f32>(0.64, 0.73, 0.65), damp);
    tint = mix(tint, vec3<f32>(1.26, 1.40, 1.16) * (0.95 + grain), 0.59 * lichen);
    tint = mix(tint, vec3<f32>(0.217, 0.405, 0.073) * (0.80 + 0.55 * grain), 0.9 * moss);
    let height = 0.021 * mass.r + 0.012 * fracture.g + 0.009 * terrace + 0.006 * bed.r
        + 0.0043 * flake.r + 0.0018 * sand.r + 0.00061 * quartz.r
        - 0.0058 * chip - 0.00048 * pit - 0.0036 * seam;
    return Patina(max(tint, vec3<f32>(0.06)), height, 0.13 * flake.r + 0.07 * pit + 0.06 * moss);
}

// Splinters lie across one another in the surface. Two anisotropic
// grains and a finer broken edge resolve separately in grazing views.
// Filter the coordinates in metres just like the rock inclusions.
fn litter_grain(p: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>) -> vec3<f32> {
    let a = vec3<f32>(38.0, 53.0, 134.0);
    let b = vec3<f32>(144.0, 63.0, 21.0);
    let x = mineral(p * a, dx * a, dy * a, 1.0);
    let z = mineral(p * b, dx * b, dy * b, 1.0);
    let edge = mineral(p, dx, dy, 259.0);
    let h = 0.012 * x.r + 0.009 * z.g + 0.004 * (x.g + z.r);
    let light = 0.78 * edge.r + 0.35 * x.g + 0.24 * z.r + 41.0 * h;
    return vec3<f32>(light, h + 0.002 * edge.g, 0.14 * (x.r + z.g));
}

// Relative brightness, height in metres and the warm fraction of the cut.
// Relief shares the authored pattern's surface-gradient calculation.
fn surface_grain(p: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, plant_height: f32, up: f32, tint: vec3<f32>) -> vec3<f32> {
    let kind = material.pattern_i.x;
    let width = sqrt(max(dot(dx, dx), dot(dy, dy)));
    if kind == 0u && plant_height > 1.0 {
        // Broad, torn plates curl over the forks. A finer, stretched
        // field follows the bole. Both cross the mesh's UV seams and
        // converge to neutral at a distance, including in reflections.
        let silk = mineral(p, dx, dy, 2.62);
        let aspect = vec3<f32>(10.94, 5.7, 10.62);
        let peel = mineral(p * aspect, dx * aspect, dy * aspect, 1.0);
        let warp = p + 0.066 * silk.grg + 0.012 * peel.rgr;
        let fibres = vec3<f32>(32.0, 4.8, 32.0);
        let ridge = mineral(warp * fibres, dx * fibres, dy * fibres, 1.0);
        var fine = vec2<f32>(0.0);
        var dust = vec2<f32>(0.0);
        if width < 0.083 { fine = mineral(p, dx, dy, 50.5); }
        if width < 0.018 { dust = mineral(p, dx, dy, 238.7); }
        let close = 1.0 - smooth01(0.017, 0.073, width);
        let groove = smooth01(0.082, 0.266, ridge.r + 0.19 * fine.g) * smooth01(-0.17, 0.125, peel.r);
        let skin = smooth01(-0.1, 0.1, 0.51 * silk.g + 0.29 * peel.g + 0.16 * fine.g + 0.08 * dust.g) - 0.5;
        let chips = 0.51 * peel.r + 0.24 * fine.g + 0.18 * dust.g + 0.07 * ridge.g;
        let lichen = smooth01(0.06, 0.135, chips);
        let moss = smooth01(0.059, 0.18, -chips + 0.14 * silk.r);
        let plate = 0.44 * skin + 0.35 * peel.g + 0.25 * lichen - 0.32 * moss;
        let light = 0.63 * fine.r + 0.54 * dust.r + 0.27 * ridge.g - 0.39 * groove;
        let height = 0.015 * peel.g + 0.0047 * fine.r + 0.0014 * dust.r + 0.0042 * ridge.g - 0.0047 * groove;
        return vec3<f32>(plate + light - 0.085, close * height, -0.094 * lichen - 0.115 * moss);
    }
    if kind == 1u && material.pattern_b.z < 0.5 && material.pattern_b.x > 0.0 {
        // A compact surface exposes grit. A deeper scatter of loose
        // material retains the longer, overlapping fibres.
        let loose = smooth01(0.003, 0.008, material.pattern_b.x);
        if loose >= 1.0 { return litter_grain(p, dx, dy); }
        let grit = mineral(p, dx, dy, 114.0);
        let wear = mineral(p, dx, dy, 3.2);
        let stone = vec3<f32>(0.39 * grit.r + 0.27 * wear.g, 0.0016 * grit.r + 0.004 * wear.r, 0.0);
        if loose <= 0.0 { return stone; }
        return mix(stone, litter_grain(p, dx, dy), loose);
    }
    if kind == 2u || kind == 7u || (kind == 1u && material.pattern_b.z < 0.5) {
        let q = p.xy + p.z * vec2<f32>(-0.71, 0.81);
        let stain = grain_band(q * 4.3, width * 4.3, 13u);
        let qx = dx.xy + dx.z * vec2<f32>(-0.71, 0.81);
        let qy = dy.xy + dy.z * vec2<f32>(-0.71, 0.81);
        let grain = detail_at(q, qx, qy, 0.27).ba;
        let coarse = detail_at(rotate_grain(q), rotate_grain(qx), rotate_grain(qy), 0.062).ba;
        let pits = min(0.0, grain.x + 0.14);
        let value = 0.37 * stain + 0.36 * coarse.x + 0.62 * grain.y + pits;
        let height = 0.008 * stain + 0.006 * coarse.y + 0.0028 * grain.y + 0.003 * pits;
        return vec3<f32>(value, height, 0.0);
    }
    if (kind == 1u || kind == 6u) && material.pattern_b.z > 0.5 {
        let q = rotate_grain(p.xz);
        let qx = rotate_grain(dx.xz);
        let qy = rotate_grain(dy.xz);
        let broad = grain_band(q * 0.19, width * 0.19, 83u);
        let mottle = grain_band(p.xz * 0.68, width * 0.68, 53u);
        // Read one procedural tile at three physical scales. The fine straws
        // filter into the texture of clumps, then into the variation between
        // patches. The coarsest band is still resolved on aerial approaches.
        let tuft = detail_at(q, qx, qy, 0.78);
        let clump = detail_at(p.xz, dx.xz, dy.xz, 0.102);
        let flecks = detail_at(rotate_grain(q), rotate_grain(qx), rotate_grain(qy), 0.017);
        let grass = smooth01(0.0, 0.018, material.layers.z);
        let fine = mix(tuft.b, tuft.r, grass);
        let middle = mix(clump.a, clump.g, grass);
        let low = mix(flecks.b, flecks.r, grass);
        // At a shallow angle individual blades filter away first. Larger
        // folds in the lay still scatter light over the width of a mower.
        // Offset them by the underlying soil variation to break up repeats.
        let fold = detail_at(p.xz + vec2<f32>(1.8 * broad, 0.4 * mottle), dx.xz, dy.xz, 0.0058);
        let lay = grass * (0.65 * fold.r + 0.35 * fold.g);
        let relief = 0.0015 * fine + 0.005 * middle + (0.011 + 0.006 * grass) * low + 0.019 * lay;
        let colour = 0.14 * broad + 0.26 * mottle + 0.32 * low + 0.45 * middle + 0.68 * fine
            + grass * (0.32 * low + 0.13 * middle + 0.05 * mottle) + 0.55 * lay;
        let straw = grass * (0.26 * tuft.g + 0.19 * clump.r + 0.12 * flecks.g + 0.16 * mottle) + 0.19 * lay;
        // A short cut exposes the fine run of blades, with very little
        // height or colour variation at the scale of a whole clump.
        let nap = vec3<f32>(0.079 * broad + 0.094 * mottle + 0.18 * low + 0.28 * middle
                + 0.51 * fine + 0.105 * lay,
            0.0008 * fine + 0.0013 * middle + 0.0024 * low + 0.003 * lay,
            0.096 * tuft.g + 0.05 * clump.r + 0.025 * flecks.g);
        if grass > 0.0 && kind == 6u {
            // The tee paint records areas of wear. Only a few blade-length
            // scars in those areas are open down to soil. Filter as a group.
            let wear = smooth01(1.09, 1.35, tint.r / max(0.001, tint.g));
            let scuff = grain_band(q * vec2<f32>(4.3, 9.6), width * 9.6, 67u);
            let scar = wear * smooth01(0.21, 0.39, scuff + fine * 0.16);
            return nap + scar * vec3<f32>(-0.45, -0.0045, 0.52);
        }
        if grass > 0.0 && kind == 1u {
            // Longer shoots stand up on banks and in the less saturated
            // rough. Respect the green paint mask over paths and bare soil.
            // The close-cut striped surfaces keep their shorter nap.
            let tone = tint.rb / max(0.001, tint.g);
            let live = grass * (1.0 - smooth01(0.83, 1.0, tone.x));
            let slope = smooth01(0.0015, 0.043, 1.0 - up);
            let rough = max(slope, smooth01(0.165, 0.245, tone.y));
            let stand = (sward_patch(p.xz) - 0.5) * (1.0 - smooth01(0.32, 1.22, width));
            // Stretched, overlapping strokes follow the lay between
            // individual blades and broad clumps at grazing incidences.
            let stretch = vec2<f32>(1.43, 0.82);
            let comb = detail_at((q + vec2<f32>(mottle, broad) * 0.36) * stretch,
                qx * stretch, qy * stretch, 0.087);
            let spray = 0.6 * comb.r + 0.4 * comb.g;
            let height = 0.016 * spray + 0.026 * stand.x + 0.012 * low + 0.023 * lay;
            let dry = smooth01(0.05, 0.42, 0.58 * broad + 0.76 * stand.y + 0.44 * mottle)
                * (1.0 - 0.64 * frame.effects.w);
            // The same tilted, ripening patches at ground level. Both
            // channels fade with the pixel footprint, including in rain.
            let ripe = smooth01(-0.15, 0.41, stand.y) - smooth01(-0.15, 0.41, 0.0);
            let chaff = rough * ripe * (1.0 - 0.64 * frame.effects.w);
            let depth = 0.47 * spray + 0.34 * stand.x + 0.14 * low + 0.24 * lay + 0.085 * chaff;
            // The tips hide the darker thatch at the roots. As the geometry
            // fades out the ground alone carries the integrated leaf colour.
            // Keep the thatch dark through the longer film fade in grass.rs.
            let reach = (13.0 + 8.0 * rough) * select(1.0, 4.0 / 3.0, frame.shadow.z > 0.5);
            let near = 1.0 - smooth01(1.5, reach, distance(p, film_eye(p)));
            let shade = rough * (0.18 * dry - 0.118) + 0.08 * broad - near * (0.185 + 0.115 * rough);
            let gold = rough * (0.27 * dry + 0.07 * slope - 0.043) + 0.13 * spray - 0.095 * near + 0.115 * chaff;
            let pile = 0.61 + 0.56 * rough;
            // A grazing footprint may span dozens of shoots along the ray
            // but only one across it. Filter the height gradient into colour
            // there instead of lighting it as a long, continuous ridge.
            let ratio = abs(dx.x * dy.z - dx.z * dy.x) / max(1e-10, width * width);
            let relief_gain = 0.11 + 0.89 * smooth01(0.08, 0.68, ratio);
            // Dry fields still have variation at a kilometre. Bend the two
            // coarse bands around the contours, as in Explore's fieldRelief.
            // Keep the strokes tied to elevation across terrain mesh seams.
            let pasture = grass * smooth01(0.132, 0.225, tint.r);
            let axis = vec2<f32>(0.38, 1.22);
            let band = detail_at(p.xz + axis * p.y, dx.xz + axis * dx.y, dy.xz + axis * dy.y, 0.00185);
            let lay_axis = vec2<f32>(1.46, -0.52);
            let field = rotate_grain(p.xz + lay_axis * p.y);
            let mat = detail_at(field + 17.0 * band.rb,
                rotate_grain(dx.xz + lay_axis * dx.y), rotate_grain(dy.xz + lay_axis * dy.y), 0.0042);
            let pocket = 0.62 * band.g + 0.43 * band.b + 0.34 * mat.r + 0.24 * mat.g;
            let folds = grain_band(field * vec2<f32>(0.019, 0.037) + 0.48 * band.rg, width * 0.027, 47u);
            let contour = grass * (0.275 + 0.985 * pasture) * (pocket + 0.89 * folds);
            let meadow = vec3<f32>(colour + live * (depth * pile + shade) + contour + 0.26 * pasture,
                (relief + live * height * pile) * mix(1.0, relief_gain, live) + 0.105 * contour,
                straw + live * gold + 0.39 * contour);
            // Use the same blue to green ratio that controls shoot length
            // above. Keep mower lanes smooth across gentle undulations,
            // fading back to the full clumps on banks and in rough.
            let cut = live * (1.0 - smooth01(0.176, 0.236, tone.y)) * (1.0 - slope);
            let lawn = vec3<f32>(nap.x - near * 0.185, nap.y * relief_gain, nap.z - near * 0.095);
            let fair = vec3<f32>(mix(meadow.x, lawn.x, 0.47), mix(meadow.y, lawn.y, 0.62), mix(meadow.z, lawn.z, 0.56));
            // As the footprint spans many shoots keep their grouped,
            // filtered variation on mown ground. Use the existing larger
            // bands, so the lay never swims or introduces a new sample.
            let run = cut * smooth01(0.018, 0.18, width)
                * (0.25 * broad + 0.18 * mottle + 0.43 * lay + 0.25 * low + 0.19 * pocket);
            let sward = mix(meadow, fair, cut) + vec3<f32>(run, 0.0, 0.16 * run);
            // In the umber end of the ground paint, broken litter and
            // soil take over from green turf, straw and pale tracks.
            let loose = smooth01(1.29, 1.66, tone.x) * (1.0 - smooth01(0.61, 0.79, tone.y));
            if loose > 0.0 {
                let soil = vec3<f32>(0.31 * broad + 0.46 * mottle + 0.42 * middle,
                    0.012 * mottle + 0.006 * middle, 0.035 * broad);
                return mix(sward, soil + litter_grain(p, dx, dy), loose);
            }
            return sward;
        }
        return vec3<f32>(colour, relief, straw);
    }
    return vec3<f32>(0.0);
}

// How far round a corner light creeps under the surface, per colour. Skin is soft in red.
fn softness() -> vec3<f32> {
    return min(material.scatter.xyz * 75.0, vec3<f32>(0.5));
}

fn soft_diffuse(nl: f32, wrap: vec3<f32>) -> vec3<f32> {
    let one = 1.0 + wrap;
    return max((nl + wrap) / (one * one), vec3<f32>(0.0));
}

// All the light sources, including the sky, share the same division of energy
// between the coat, the glossy base and the two sides of a thin sheet.
struct Surface {
    albedo: vec3<f32>,
    through: vec3<f32>,
    f0: vec3<f32>,
    specular_scale: vec3<f32>,
    alpha2: f32,
    coat_alpha2: f32,
    under_coat: f32,
    spread: f32,
}

fn direct_light(s: Surface, n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, size2: f32) -> vec3<f32> {
    let nl = dot(n, l);
    // A card standing in for a spray of leaves has a spread of orientations.
    // The mean positive cosine over the sphere is 1/4, for either side.
    let front = mix(soft_diffuse(nl, softness()), vec3<f32>(0.25), s.spread);
    let back = mix(max(-nl, 0.0), 0.25, s.spread);
    var sum = s.albedo * front + s.through * back;
    if nl <= 0.0 { return sum; }
    // Project a light's angular radius into half-vector space. Add widths in
    // quadrature so a disc highlights the surface even under a very narrow lobe.
    sum += s.specular_scale * ggx_lobe(n, v, l, min(1.0, s.alpha2 + size2), s.f0);
    let layers = material.layers;
    if layers.x > 0.0 {
        sum += layers.x * ggx_lobe(n, v, l, min(1.0, s.coat_alpha2 + size2), vec3<f32>(0.04));
    }
    if layers.z > 0.0 {
        // Charlie cloth sheen with the same squared roughness as bsdf::fuzz.
        let nv = max(dot(n, v), 1e-3);
        let nh = clamp(dot(n, v + l) * inverseSqrt(max(dot(v + l, v + l), 1e-10)), 0.0, 1.0);
        let inv = 1.0 / max(layers.w * layers.w, 0.01);
        let ndf = (2.0 + inv) * pow(max(1.0 - nh * nh, 0.0), inv * 0.5) * 0.5;
        sum += vec3<f32>(s.under_coat * layers.z * ndf * nl / (4.0 * (nl + nv - nl * nv)));
    }
    return sum;
}

fn sun_width2() -> f32 {
    // sin^2 of half the disc's angular radius.
    return 0.5 * (1.0 - frame.sun_dir.w);
}

// How far the point moved on screen since the last frame, and the root of its depth for
// where the depth buffer cannot be read (WebGL2).
fn motion_of(in: VertexOut) -> vec4<f32> {
    let d = in.now.xy / in.now.z - in.before.xy / in.before.z;
    return vec4<f32>(d * vec2<f32>(0.5, -0.5), sqrt(max(in.clip.z, 0.0)), 1.0);
}

// The bole sees the canopy from below, even where individual leaves
// are too small to resolve in the shadow map. Match the canopy field's
// minimum height and rough, opaque bark. A surveyed bole is two-sided.
fn crown_visibility(in: VertexOut) -> vec2<f32> {
    if material.emission.w > 0.0 { return in.crown.xy; }
    if in.plant_height >= 2.5 && in.sprig_uv.x < 0.0 && material.params.x >= 0.88
        && material.params.y + material.params.z == 0.0 {
        // Soil and adjacent roots enclose the flared base. Evaluate in
        // metres per fragment so a long trunk triangle cannot stretch the band.
        let clear = smoothstep(0.015, 0.26, in.crown.z);
        let foot = mix(vec2<f32>(0.26, 0.42), vec2<f32>(0.84, 1.0), clear);
        return min(in.crown.xy, vec2<f32>(1.0)) * foot;
    }
    return vec2<f32>(1.0);
}

// Test actual window bounds. The gap between a sliding door and
// its jamb admits unfiltered daylight. Opaque frames still cast shadows.
fn in_room(world: vec3<f32>) -> bool {
    let p = world - frame.room_origin.xyz;
    return frame.outlook.w > 0.0 && all(min(p, frame.room_span.xyz - p) > vec3<f32>(0.0));
}

fn pane_coord(at: vec3<f32>, pane: Pane) -> vec2<f32> {
    return vec2<f32>(dot(at.xz, vec2<f32>(pane.plane.z, -pane.plane.x)), at.y);
}

// A low band of daylight comes through the principal opening from the
// ground outside. Estimate its projected solid angle from the two half
// spans. Move the sample towards the nearer half of a broad sheet.
fn window_fill(world: vec3<f32>, n: vec3<f32>, open: f32) -> f32 {
    let pane = frame.panes[0];
    let plane = pane.plane;
    let span = pane.rect.zw - pane.rect.xy;
    let uv = pane_coord(world, pane);
    let centre = clamp(uv, pane.rect.xy + 0.24 * span, pane.rect.zw - 0.24 * span);
    let d = dot(vec4<f32>(world, 1.0), plane);
    let toward = vec3<f32>(plane.z, 0.0, -plane.x) * (centre.x - uv.x)
               + vec3<f32>(0.0, centre.y - uv.y, 0.0) - d * plane.xyz;
    let r2 = max(dot(toward, toward), 0.04);
    let half2 = 0.25 * span * span;
    let extent = span.x * span.y * abs(d) * inverseSqrt(r2 * (r2 + half2.x) * (r2 + half2.y));
    // Broad diffuse return also reaches the backs of shelves. Mask fully
    // enclosed probes and let the ordinary sky take over outside the grid.
    let facing = 0.46 + 0.54 * max(dot(n, toward) * inverseSqrt(r2), 0.0);
    let access = (1.0 - open) * sqrt(open) * smoothstep(0.11, 0.19, open);
    return min(1.0, extent / PI) * facing * access;
}

// Full-height glazing is coated. Open guard panels let more light through.
fn window_beam(world: vec3<f32>, dir: vec3<f32>, blur: f32) -> f32 {
    var hit = 0.0;
    for (var k = 0u; k < 8u; k++) {
        let pane = frame.panes[k];
        let rect = pane.rect;
        if rect.z <= rect.x { break; }
        let facing = dot(dir, pane.plane.xyz);
        if abs(facing) > 0.008 {
            let t = -dot(vec4<f32>(world, 1.0), pane.plane) / facing;
            if t > 0.006 && t < length(frame.room_span.xyz) {
                let uv = pane_coord(world + dir * t, pane);
                let edge = min(uv - rect.xy, rect.zw - uv);
                let width = 0.012 + blur * t;
                let glass = mix(0.28, 1.0, smoothstep(1.0, 2.0, rect.w - rect.y));
                hit = max(hit, glass * smoothstep(-width, width, min(edge.x, edge.y)));
            }
        }
    }
    return hit;
}

// Finite parallax for the reflected hill and tree line, infinite
// distance for the live sky. Bow the reflection only, per sheet.
fn outside_pane(world: vec3<f32>, dir: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let delta = world - frame.outlook.xyz;
    let view = dir + delta * 0.0065;
    let slope = view.y / max(length(view.xz), 0.001);
    let uv = vec2<f32>(0.5 + atan2(view.x, view.z) * (0.5 / PI), 0.5 + 1.25 * slope);
    let land = textureSampleLevel(landscape, screen_sampler, uv, 0.0);
    let air = sky_path(dir, sky_mirrored(world, dir));
    let light = 0.82 * frame.sh[0].rgb + 0.25 * frame.sun_color.rgb * max(frame.sun_dir.y, 0.0);
    let fade = 0.12 * smoothstep(-0.3, 0.08, dir.y);
    var value = air + (land.rgb * light - air * land.a) * (1.0 - fade);
    // Trace the return along the soffit, fading to open sky where the
    // reflected ray clears the roof. Peak obliquity is along the glass.
    if dir.y > 0.002 {
        let above = frame.outlook.y + 1.65 - world.y;
        let edge = above * max(dot(n, dir), 0.0) / dir.y;
        let overhang = (1.0 - smoothstep(0.87, 1.10, edge)) * smoothstep(-0.02, 0.06, above);
        value = mix(value, vec3<f32>(0.16, 0.14, 0.12) * light, overhang);
    }
    return value;
}

fn glazed_sheet(world: vec3<f32>, n: vec3<f32>, v: vec3<f32>, probe: vec4<f32>) -> vec4<f32> {
    // The face toward the viewer determines which side of a sheet is
    // being seen. Let the brighter exterior paint a stronger reflection.
    let face = max(0.0, dot(n, v));
    let outward = dot(n, world - (frame.room_origin.xyz + frame.room_span.xyz * 0.5)) > 0.0;
    let tangent = vec3<f32>(n.z, 0.0, -n.x);
    let bow = sin(3.852 * dot(world, tangent));
    let ray = reflect(-v, normalize(n + tangent * (0.002 * bow)));
    let f = select(0.064, 0.161, outward) + 0.81 * pow(1.0 - min(1.0, face), 5.0);
    let opacity = min(1.0, select(0.026, 0.20, outward) + 0.77 * f);
    var image = probe.rgb + 0.065 * frame.sh[0].rgb;
    if outward {
        image = outside_pane(world, ray, n);
    } else {
        // A pane facing inwards reflects shelves and the lights behind
        // the viewer. The sky is already visible through the sheet.
        let field = room_light(world + 3.0 * ray, n);
        image += field.rgb * 1.4;
    }
    return vec4<f32>(image * f, opacity);
}

// A thin clear shell, such as a cornea, shows only what it reflects.
fn shell(in: VertexOut, n: vec3<f32>, v: vec3<f32>, a2: f32) -> vec4<f32> {
    let e = (material.params.w - 1.0) / (material.params.w + 1.0);
    let f0 = vec3<f32>(e * e);
    var opacity = env_brdf(f0, sqrt(sqrt(a2)), clamp(dot(n, v), 0.0, 1.0)).x;
    let probe = room_light(in.world, n);
    var color = (sky_radiance(reflect(-v, n)) * probe.a + probe.rgb) * opacity;
    if in_room(in.world) && abs(n.y) < 0.002 {
        let glass = glazed_sheet(in.world, n, v, probe);
        color = glass.rgb;
        opacity = glass.a;
    }
    for (var i = 0u; i < light_total(); i++) {
        let beam = light_beam(i, in.world);
        color += beam.power * ggx_lobe(n, v, beam.dir, min(1.0, a2 + 0.25 * beam.size * beam.size), f0);
    }
    if dot(n, frame.sun_dir.xyz) > 0.0 {
        let lit = canopy_sun(in.world, sun_shadow(in.world, n, in.clip.xy), canopy_light(in.world).y)
            * cloud_shadow(in.world);
        color += frame.sun_color.rgb * lit * ggx_lobe(n, v, frame.sun_dir.xyz, min(1.0, a2 + sun_width2()), f0);
    }
    return vec4<f32>(apply_fog_layer(color, in.world, opacity), opacity);
}

fn lit_motion(in: VertexOut, result: Shaded) -> Lit {
    var velocity = motion_of(in);
    // Preserve the valid-motion flag (>= 0.5). The contact pass can then
    // remove sunlight without putting the sky or a light bulb in shadow.
    velocity.w = 1.0 + result.sunlight;
    return Lit(result.color, velocity);
}

// A dedicated entry point with no possible discard. Tile renderers can
// reject hidden fragments of terrain, grass and buildings before shading.
@fragment
fn fs_solid(in: VertexOut, @builtin(front_facing) front: bool) -> Lit {
    return lit_motion(in, shade(in, finish_at(in, front)));
}

@fragment
fn fs_main(in: VertexOut, @builtin(front_facing) front: bool) -> Lit {
    return lit_motion(in, shade(in, cutout(in, finish_at(in, front))));
}

@fragment
fn fs_actor(in: VertexOut, @builtin(front_facing) front: bool) -> Lit {
    var result = lit_motion(in, shade(in, cutout(in, finish_at(in, front))));
    // Packed depth is squared to decode it. Its sign marks an actor
    // without disturbing the direct-light channel used for contact.
    result.motion.z = -result.motion.z;
    return result;
}

@fragment
fn fs_glass(in: VertexOut, @builtin(front_facing) front: bool) -> Lit {
    let color = shade(in, cutout(in, finish_at(in, front))).color;
    if !front && material.subsurface_color.w < 0.5 { discard; }
    return Lit(color, vec4<f32>(0.0));
}

struct Finish {
    surface: vec3<f32>,
    normal: vec3<f32>,
    variance: f32,
    base: vec3<f32>,
    roughness: f32,
}

fn finish_at(in: VertexOut, front: bool) -> Finish {
    let surface = normalize(select(-in.normal, in.normal, front));
    // Tokuyoshi & Kaplanyan (2021), isotropic projected NDF filtering. Use
    // the interpolated normal here, before any derivatives used for bump.
    let nx = dpdx(surface);
    let ny = dpdy(surface);
    let variance = min(0.159155 * (dot(nx, nx) + dot(ny, ny)), 0.18);
    var n = surface;
    var base = material.base_color.rgb;
    var roughness = mix(material.params.x, 1.0, in.rougher);
    let matt = material.params.x > 0.75 && material.emission.w == 0.0 && material.params.y + material.params.z == 0.0;
    if material.pattern_i.x != 0u || matt {
        let p = select(in.object, in.world, material.pattern_b.z > 0.5);
        let dx = dpdx(p);
        let dy = dpdy(p);
        var height = 0.0;
        if material.pattern_i.x != 0u {
            let t = pattern_filtered(p, material.pattern_i, material.pattern_a, dx, dy);
            base = mix(base, material.pattern_color.rgb, t);
            roughness = mix(roughness, material.pattern_b.y, t);
            height = material.pattern_b.x * t;
            // The long axis of a varnished counter runs perpendicular to
            // the main shop window. Filter across the grain so the fibres
            // survive a grazing view along the board.
            if material.pattern_i.x == 4u && material.layers.x > 0.0 && in_room(in.world) && abs(surface.y) > 0.67 {
                let normal = frame.panes[0].plane.xz;
                let across = vec2<f32>(normal.y, -normal.x);
                let q = vec2<f32>(dot(p.xz, across), dot(p.xz, normal));
                let footprint = vec2<f32>(max(abs(dot(dx.xz, across)), abs(dot(dy.xz, across))),
                                          max(abs(dot(dx.xz, normal)), abs(dot(dy.xz, normal))));
                let bow = grain_band(q * vec2<f32>(21.0, 1.9), dot(footprint, vec2<f32>(21.0, 1.9)), 137u);
                let grain = grain_band(q * vec2<f32>(174.0, 4.1) + vec2<f32>(bow, 0.0),
                                       dot(footprint, vec2<f32>(174.0, 4.1)), 173u);
                let bands = grain_band(q * vec2<f32>(63.0, 2.1), dot(footprint, vec2<f32>(63.0, 2.1)), 183u);
                let pigment = 0.51 * grain + 0.28 * bands + 0.20 * bow;
                base *= 1.0 + pigment;
                height = pigment * 0.00014;
                roughness -= 0.27 * pigment;
            }
        }
        if matt && porous_stone() {
            let patina = stone_patina(p, dx, dy, in.world, surface.y);
            base *= patina.tint;
            roughness += patina.roughness;
            height += 0.72 * patina.relief;
        } else if matt {
            let grain = surface_grain(p, dx, dy, in.plant_height, surface.y, in.color) * smooth01(0.75, 0.91, material.params.x);
            base *= max(vec3<f32>(0.08), vec3<f32>(1.0 + grain.x) + vec3<f32>(1.0, 0.09, -0.3) * grain.z);
            roughness -= 0.15 * grain.x;
            height += grain.y;
        }
        if material.pattern_b.x != 0.0 || matt {
            let px = dpdx(in.world);
            let py = dpdy(in.world);
            let r1 = cross(py, n);
            let r2 = cross(n, px);
            let det = dot(px, r1);
            let grad = sign(det) * (dpdx(height) * r1 + dpdy(height) * r2);
            // Bound slopes at discontinuities and preserve n on degenerate faces.
            let scale = max(max(abs(det), 1e-12), 0.45 * length(grad));
            n = normalize(scale * n - grad);
        }
    }
    return Finish(surface, n, variance, base, roughness);
}

fn cutout(in: VertexOut, paint: Finish) -> Finish {
    var result = paint;
    // Resolve individual blades within a spray where the footprint permits.
    // A subpixel cluster retains the projected area of the whole card.
    let ux = dpdx(in.sprig_uv.xy);
    let uy = dpdy(in.sprig_uv.xy);
    if in.sprig_uv.x >= 0.0 && material.emission.w > 0.0 {
        let printed = in.sprig_uv.z > 0.5;
        let resolved = select(sprig_resolution(ux, uy), 1.0, printed);
        if resolved > 0.0 {
            let texel = textureSampleLevel(sprig_map, grain_sampler, in.sprig_uv.xy, i32(round(in.sprig_uv.z)) & 15, sprig_mip(ux, uy));
            let cover = sprig_cover(in.sprig_uv, texel.r);
            if fract(dither(in.clip.yx + 8.1) + in.crown.z) < (1.0 - cover) * resolved { discard; }
            if printed {
                // The layer stores filtered, premultiplied linear pigment
                // relative to the shoot's own mean colour.
                result.base *= texel.gba / max(texel.r, 0.01);
            } else {
                let detail = texel.gba / max(texel.r, 0.08) - 0.5;
                let weight = resolved * cover;
                result.base *= max(vec3<f32>(0.15), 1.0 + weight * (0.89 * detail.x + 0.27 * detail.y
                    + vec3<f32>(0.48, 0.08, -0.24) * detail.z));
                result.roughness -= weight * (0.035 + 0.08 * detail.x);
            }
        }
    }
    // Complementary samples for two copies of a tree crossing over in screen size.
    // Do this after the last derivative so all four fragments of a quad take part.
    if in.lod_fade != 0.0 {
        let split = dither(in.clip.xy) < abs(in.lod_fade);
        if split != (in.lod_fade > 0.0) {
            discard;
        }
    }
    let alpha = material.base_color.a;
    if alpha < 1.0 && alpha <= dither(in.clip.xy) {
        discard;
    }
    return result;
}

// Return daylight from a nearby stretch of water to overhanging stone.
// The two components of the slope follow the channel. Find the point on
// its tangent plane that could reflect the sun towards this block, then
// check the actual water footprint, height and shadow at that location.
fn water_return(world: vec3<f32>, surface: vec3<f32>, scattered: f32) -> vec3<f32> {
    if !porous_stone() || frame.water_base.y < 0.5 || surface.y >= -0.14 {
        return vec3<f32>(0.0);
    }
    let uv = (world.xz - frame.water_map.xy) * frame.water_map.zw;
    let pool = textureSampleLevel(water_level, screen_sampler, uv, 0.0);
    let h = world.y - (pool.r + frame.water_base.x);
    let facing = smoothstep(0.14, 0.87, -surface.y) * pool.g;
    let access = facing * smoothstep(0.0, 0.12, h) * (1.0 - smoothstep(1.2, 3.6, h));
    if access == 0.0 { return vec3<f32>(0.0); }

    let up = normalize(vec3<f32>(-pool.b, 1.0, -pool.a));
    let sun = frame.sun_dir.xyz;
    let mu = clamp(dot(sun, up), 0.0, 1.0);
    let down = reflect(sun, up);
    let at = world + down * (h * up.y / max(0.12, mu));
    let uv_ray = (at.xz - frame.water_map.xy) * frame.water_map.zw;
    let bounce = textureSampleLevel(water_level, screen_sampler, uv_ray, 0.0);
    let delta = abs(at.y - (bounce.r + frame.water_base.x));
    let wet = bounce.g * (1.0 - smoothstep(0.22, 0.65, delta));
    let open = canopy_sun(at, sun_shadow_one(at), canopy_light(at).y);
    let visible = max(0.0, dot(surface, down)) * open * wet * cloud_shadow(at);
    let fresnel = 0.021 + 0.979 * pow(1.0 - mu, 5.0);
    let reflected = frame.sun_color.rgb * (fresnel * visible * smoothstep(0.12, 0.32, mu));
    // Sky and light from the banks arrive over a much wider angle.
    let broad = (frame.sh[0].rgb + 0.17 * scattered * frame.sun_color.rgb) * vec3<f32>(1.41, 1.56, 1.70);
    return access * (broad + reflected);
}

// An overhanging block sees a smaller, darker return than the open
// sky dome assumes. Use the geometric normal so pits in a sunny top
// face do not acquire the same deep shade as the underside of an arch.
fn cavity_sky(surface: vec3<f32>) -> f32 {
    return select(1.0, 0.62 + 0.38 * smooth01(-0.96, 0.3, surface.y), porous_stone());
}

fn shade(in: VertexOut, paint: Finish) -> Shaded {
    let surface = paint.surface;
    let n = paint.normal;
    let variance = paint.variance;
    var roughness = paint.roughness;
    var base = paint.base * in.color;
    // Ground and stones at the water's edge are wet, and everything open to the rain:
    // darker and smoother, as in `wurld_render`.
    if material.emission.w <= 0.0 && material.params.z <= 0.0 {
        var wet = bank_wetness(in.world);
        if frame.effects.w > 0.0 {
            // Rain lies on what faces up, and gathers in the hollows as puddles.
            let span = view_depth(in.clip.z) / max(frame.proj.y, 1.0);
            let pool = 0.5 + grain_band(in.world.xz * 0.54, span * 0.54, 73u)
                + 0.34 * grain_band(rotate_grain(in.world.xz) * 3.1, span * 3.1, 79u);
            wet = max(wet, frame.effects.w * smooth01(0.2, 0.8, surface.y) * mix(0.55, 1.0, smooth01(0.35, 0.75, pool)));
        }
        base *= 1.0 - 0.5 * wet;
        roughness *= 1.0 - 0.45 * wet;
        if frame.effects.w > 0.0 {
            roughness = mix(roughness, 0.06, smooth01(0.8, 1.0, wet) * frame.effects.w);
        }
    }
    let a2 = min(ggx_alpha2(clamp(roughness, 0.03, 1.0)) + variance, 1.0);
    roughness = sqrt(sqrt(a2));
    let metallic = material.params.y;
    let transmission = material.params.z;
    let v = normalize(frame.camera.xyz - in.world);
    if material.scatter.w > 0.5 {
        return Shaded(shell(in, n, v, a2), 0.0);
    }
    let leaf = in.plant_height > 2.0 && material.emission.w > 0.0;
    // A distant spray integrates many orientations. The supporting plane
    // being edge-on cannot turn all those leaves into a single white glint.
    // As a blade rolls through the eye's direction it presents an arc
    // of normals across its width. Use the tuft's average exit angle for
    // that share so it cannot go black when viewed along the midrib.
    let blade = in.plant_height < 0.0;
    let spray = select(select(0.0, 0.63, blade), min(1.0, in.rougher * 1.7), leaf);
    let nv = mix(clamp(dot(n, v), 0.0, 1.0), 0.62, spray);
    let eta = (material.params.w - 1.0) / (material.params.w + 1.0);
    let f0 = mix(vec3<f32>(eta * eta), base, metallic);

    // The two split-sum weights add up to the single-scatter response of an
    // ideal white conductor. Reinject lost energy by scaling the specular lobe
    // (Kulla & Conty, as approximated in Filament). Rough metals keep their colour.
    let ab = env_integrals(roughness, nv);
    let compensate = 1.0 + f0 * max(1.0 / max(ab.x + ab.y, 0.25) - 1.0, 0.0);
    let reflected = min(compensate * (f0 * ab.x + grazing_reflectance(f0) * ab.y), vec3<f32>(1.0));
    // As in wurld_render::bsdf, Fresnel at the exit angle controls how much
    // light escapes the substrate. The split-sum integral above describes
    // reflected sky light and would leave a grazing matt floor evenly lit.
    let rim = 1.0 - nv;
    let grazing = rim * rim * rim * rim * rim;
    // Short fibres retain diffuse colour when seen edge-on. At a distance
    // they present many tilted facets even when the supporting mesh is flat.
    // A cut sward carries sheen on the blades themselves. Retain their
    // diffuse colour at grazing angles. Let wet banks, tracks and bare earth
    // keep the continuous surface reflection of the underlying material.
    let field = (material.pattern_i.x == 1u || material.pattern_i.x == 6u) &&
        material.pattern_b.z > 0.5 && material.params.x > 0.75 && material.emission.w == 0.0;
    let green = smooth01(0.015, 0.20, (base.g - base.r) / max(0.001, base.g));
    let turf = select(0.0, green * smooth01(0.0, 0.015, material.layers.z)
        * smooth01(0.58, 0.90, roughness) * smooth01(0.25, 0.80, surface.y), field);
    // Seen nearly edge on, neighbouring blades hide the bright, sunlit
    // tops even once individual blades are smaller than a pixel. Use the
    // unperturbed normal and the grass paint before adding yellow flecks
    // so this change follows the slope continuously across a moving shot.
    let standing = select(0.0, smooth01(0.0, 0.17, 1.0 - in.color.r / max(0.001, in.color.g))
        * smooth01(0.0, 0.015, material.layers.z) * smooth01(0.58, 0.90, roughness),
        field && material.pattern_i.x == 1u);
    let shelter = standing * (1.0 - smooth01(0.05, 0.52, abs(dot(surface, v))));
    let fibre = max(0.86 * turf, smooth01(0.0, 0.055, material.layers.z) * material.layers.w);
    let escape = (1.0 - eta * eta) * (1.0 - grazing * (1.0 - 0.83 * fibre));
    let coat = material.layers.x;
    var coat_a2 = 0.0;
    var coat_light = 0.0;
    var coat_roughness = 1.0;
    if coat > 0.0 {
        coat_a2 = min(ggx_alpha2(material.layers.y) + variance, 1.0);
        coat_roughness = sqrt(sqrt(coat_a2));
        coat_light = coat * env_brdf(vec3<f32>(0.04), coat_roughness, nv).x;
    }
    let under = 1.0 - coat * (0.04 + 0.96 * grazing);
    let subsurface = material.emission.w;
    let diffuse = base * (escape * under * (1.0 - metallic) * (1.0 - transmission));
    let albedo = diffuse * (1.0 - subsurface) * (1.0 - vec3<f32>(0.28, 0.31, 0.39) * shelter);
    let through = diffuse * subsurface * material.subsurface_color.rgb;
    let spread = select(0.0, in.rougher, subsurface > 0.0);
    // Only a small fraction of the waxy surfaces in a crown see the same
    // reflection. The rest face another leaf, especially below the canopy.
    let open = crown_visibility(in);
    let sun_open = open.y;
    let sky_open = open.x;
    // A dry, pitted matrix masks coherent reflections. A water film
    // fills the pores and restores the lobe at the wetting line.
    let mineral_gloss = select(1.0, 1.0 - 0.81 * smooth01(0.44, 0.89, roughness), porous_stone());
    let sun_gloss = mineral_gloss * select(1.0 - 0.48 * turf, mix(0.37, 0.095, spray), leaf) * sky_open * (1.0 - 0.53 * shelter);
    let sky_gloss = mineral_gloss * select((1.0 - 0.42 * turf) * sky_open, mix(0.21, 0.075, spray), leaf) * sky_open * (1.0 - 0.58 * shelter);
    let sheen = under * (1.0 - 0.39 * turf) * (1.0 - 0.54 * shelter);
    let s = Surface(albedo, through, f0, compensate * under * sun_gloss, a2, coat_a2, sheen, spread);
    let canopy = canopy_light(in.world);

    let l = frame.sun_dir.xyz;
    let sun = frame.sun_color.rgb;
    let sky_through = cloud_shadow(in.world);
    let scatter = cloud_scatter(sky_through);
    var color = vec3<f32>(0.0);
    let wrap = softness();
    if (dot(n, l) > -max(wrap.x, max(wrap.y, wrap.z)) || subsurface > 0.0) && dot(sun, sun) > 0.0 {
        // Bump changes the shading normal, never the shadow-map bias.
        let facing = select(-surface, surface, dot(surface, l) >= 0.0);
        let lit = canopy_sun(in.world, sun_shadow(in.world, facing, in.clip.xy), canopy.y) * (sky_through + scatter.x);
        if lit > 0.0 {
            // Broaden the specular lobe only where scattered light
            // dominates the beam. Keep the clear solar core sharp.
            let width = sun_width2() + 0.08 * scatter.x * (1.0 - smoothstep(0.0, 0.38, sky_through)) / max(0.001, sky_through + scatter.x);
            var direct = direct_light(s, n, v, l, width);
            if standing > 0.0 {
                let slope = sward_shelter(dot(surface, l), shelter, v.y);
                // Grazing across the cut, a ray sees many dark blade sides
                // between bright tips. Leave tall rough and putting turf alone.
                let cut = 1.0 - smooth01(0.176, 0.236, in.color.b / max(0.001, in.color.g));
                let skim = 1.0 - smooth01(0.035, 0.155, abs(dot(surface, v)));
                let occlusion = standing * mix(slope, 1.0, 0.33 * skim * cut);
                direct *= 1.0 - vec3<f32>(1.09, 1.0, 0.93) * occlusion;
            }
            color += sun * (lit * sun_open) * direct;
            if blade { color += sun * lit * base * in.crown.z; }
            // Backlit tips transmit warmer light. A short, striped cut has
            // less standing leaf area than the longer grass around it.
            let back = max(0.0, -dot(v, l));
            let tips = select(0.142, 0.042, material.pattern_i.x == 6u);
            color += sun * albedo * vec3<f32>(1.09, 1.0, 0.54) * (lit * turf * tips * back * back * back);
        }
    }
    let indoor = in_room(in.world);
    if indoor && dot(color, color) > 0.0 {
        let hit = window_beam(in.world, l, sqrt(max(0.0, 2.0 * (1.0 - frame.sun_dir.w))));
        color *= 1.0 - hit * vec3<f32>(0.76, 0.74, 0.72);
    }
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    let sunlight = dot(color, luma);
    for (var i = 0u; i < light_total(); i++) {
        let beam = light_beam(i, in.world);
        if dot(beam.power, beam.power) > 0.0 {
            color += beam.power * direct_light(s, n, v, beam.dir, 0.25 * beam.size * beam.size);
        }
    }

    let sky = surface_sky(n, spread, scatter.y);
    let probe = room_light(in.world, surface);
    let access = canopy.x * probe.a * cavity_sky(surface);
    let returned = water_return(in.world, surface, scatter.y) * (probe.a * canopy.x);
    var ambient = sky.front * access + probe.rgb + returned;
    var daylight = vec3<f32>(0.0);
    if indoor {
        daylight = sun * (max(l.y, 0.0) * sky_through);
        let ground = frame.sh[0].rgb * 1.1 + (daylight + sun * (scatter.x * max(l.y, 0.0) + scatter.y)) * 0.15;
        ambient += ground * (canopy.x * window_fill(in.world, n, probe.a));
    }
    // Multiple scattering between neighbouring blades is diffuse. Tint
    // the bounced skylight with the local grass and preserve cast shade.
    let bounce = select(vec3<f32>(1.0), vec3<f32>(1.23, 1.26, 1.1) - frame.sh[0].w * vec3<f32>(0.16, 0.28, 0.28), blade);
    let opposite = sky.back * access + probe.rgb;
    color += (albedo * ambient + through * opposite) * sky_open * bounce;
    // At high roughness the lobe tends towards the hemisphere about the normal.
    // Matt terrain needs no angular texture lookup. Coat and base share one on gloss.
    let sharp = 1.0 - smooth01(0.04, 0.83, roughness);
    let coat_sharp = 1.0 - smooth01(0.04, 0.83, coat_roughness);
    var mirror = ambient;
    if sharp + coat_sharp > 0.0 {
        let ray = reflect(-v, n);
        let reflected_sky = sky_radiance(ray);
        mirror = reflected_sky * access + probe.rgb;
        if indoor {
            // A broad reflection of the opening shares the narrower of
            // the two lobes. The direct sun highlight is already resolved.
            let pane = window_beam(in.world, ray, min(roughness, coat_roughness) * 0.46);
            let diffuse_sky = frame.sh[0].rgb * vec3<f32>(1.80, 1.72, 1.62);
            let glow = daylight * (0.62 * smoothstep(0.33, 0.998, dot(l, ray)));
            mirror = mix(mirror, (diffuse_sky + 0.4 * reflected_sky + glow) * canopy.x, pane);
        }
    }
    color += under * reflected * mix(ambient, mirror, sharp) * sky_gloss;
    color += coat_light * mix(ambient, mirror, coat_sharp);
    color += sheen * material.layers.z * rim * rim * rim * ambient;
    color += material.emission.rgb;
    // A thin pane transmits the opaque scene straight through. The blend unit
    // accepts one attenuation, so use luminous transmittance for tinted glass.
    let transmitted = under * (1.0 - metallic) * transmission * base * (1.0 - reflected);
    let opacity = 1.0 - clamp(dot(transmitted, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
    let share = clamp(sunlight / max(dot(color, luma), 1e-5), 0.0, 1.0);
    return Shaded(vec4<f32>(apply_fog_layer(color, in.world, opacity), opacity), share);
}

// Single-bounce, low-frequency radiance for the water. Reflecting reverses winding.
// Leave the colour target transparent below the plane and wherever a ray misses.
@fragment
fn fs_reflected(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let n = normalize(select(in.normal, -in.normal, front));
    // The reflected view sees the same holes and pigment in a crown.
    // Resolve the coverage derivatives before the water plane cuts it.
    // An overhanging bank or bridge can fill a large part of the
    // water. Carry the same deposits into its mirror image.
    var finish = Finish(n, n, 0.0, material.base_color.rgb, material.params.x);
    if porous_stone() { finish = finish_at(in, !front); }
    let paint = cutout(in, finish);
    if above_mirror(in.world) < -0.018 { discard; }
    let nl = dot(n, frame.sun_dir.xyz);
    // Divide the leaf energy between reflection and transmission as in
    // the main pass. Counting both at full strength makes trees glow in water.
    let reflected = 1.0 - material.emission.w;
    let transmitted = material.emission.w * material.subsurface_color.rgb;
    // Integrate the same distribution of leaf angles in the mirror.
    let spread = select(0.0, in.rougher, in.sprig_uv.z > 0.5);
    let cosine = vec3<f32>(reflected * mix(max(nl, 0.0), 0.25, spread))
        + transmitted * mix(max(-nl, 0.0), 0.25, spread);
    let forest = canopy_light(in.world);
    let open = crown_visibility(in);
    let stubble = select(0.0, in.crown.z, in.plant_height < 0.0);
    let sky_through = cloud_shadow(in.world);
    let scatter = cloud_scatter(sky_through);
    let sunlight = frame.sun_color.rgb * (cosine * open.y + stubble) * canopy_sun(in.world, sun_shadow_one(in.world), forest.y) * (sky_through + scatter.x);
    let sky = surface_sky(n, spread, scatter.y);
    let ambient = (sky.front * reflected
        + sky.back * transmitted) * forest.x;
    var base = in.color * paint.base;
    if material.emission.w <= 0.0 && material.params.z <= 0.0 {
        base *= 1.0 - 0.5 * bank_wetness(in.world);
    }
    let probe = room_light(in.world, n);
    let returned = water_return(in.world, paint.surface, scatter.y) * (probe.a * forest.x);
    let lit = base * (sunlight + (ambient * probe.a * cavity_sky(n) + probe.rgb + returned) * open.x)
        + material.emission.rgb;
    return vec4<f32>(apply_fog(lit, in.world), 1.0);
}
