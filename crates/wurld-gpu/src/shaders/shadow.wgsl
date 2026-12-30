struct ShadowPass {
    view_proj: mat4x4<f32>,
    wind: vec4<f32>,
    more: vec4<f32>,   // turbulence, time, light-grid noise phase, pixels per radian for thinning small things
    camera: vec4<f32>, // eye and the main view's pixels per radian
    film_rail: array<vec4<f32>, 3>,
}

@group(0) @binding(0) var<uniform> pass_data: ShadowPass;
@group(0) @binding(1) var sprig_map: texture_2d_array<f32>;
@group(0) @binding(2) var sprig_sampler: sampler;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(7) anchor: vec4<f32>,
    @location(8) detail: vec2<f32>,
}

fn shadow_position(in: VertexIn) -> vec4<f32> {
    let origin = vec3<f32>(in.m0.w, in.m1.w, in.m2.w);
    var eye = pass_data.camera.xyz;
    if pass_data.film_rail[2].w > 0.5 && in.detail.x >= 0.0 && in.detail.y != 0.0 {
        eye = rail_eye(origin, pass_data.film_rail);
    }
    let scale = detail_scale(in.detail, origin, eye, pass_data.more.w, in.anchor.w);
    let p = vec4<f32>(in.position * scale, 1.0);
    var rest = vec3<f32>(dot(in.m0, p), dot(in.m1, p), dot(in.m2, p));
    if in.detail.x < 0.0 {
        rest += sward_blade(in.position, in.normal, in.m0, in.m1, in.m2, in.detail.x, in.anchor.w, scale.y).bend * p.y;
    }
    let bands = wind_bands(in.anchor, pass_data.wind, pass_data.more.x, pass_data.camera.xyz, pass_data.camera.w);
    let world = rest + wind_offset(rest, in.anchor, pass_data.wind, pass_data.more.x, pass_data.more.y, bands);
    // Match the disabled impostor cutoff in frame.wind_time.z.
    if in.anchor.w < 0.0 && distance(pass_data.camera.xyz, in.anchor.xyz) > -in.anchor.w * 1e9 {
        return vec4<f32>(2.0, 2.0, 2.0, 1.0);
    }
    return pass_data.view_proj * vec4<f32>(world, 1.0);
}

@vertex
fn vs_main(in: VertexIn) -> @builtin(position) vec4<f32> {
    return shadow_position(in);
}

struct SprigShadow {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec3<f32>,
    @location(1) phase: f32,
}

@vertex
fn vs_sprig(in: VertexIn) -> SprigShadow {
    let uv = sprig_coords(sprig_corner(in.anchor.w, length(in.normal)));
    let phase = dot(in.position, vec3<f32>(1.31, 2.43, 1.73));
    return SprigShadow(shadow_position(in), uv, phase);
}

// Use the atlas texel as the sample. The shadow remains stationary when
// the camera jitters, and the PCF footprint integrates small gaps.
@fragment
fn fs_sprig(in: SprigShadow) {
    let ux = dpdx(in.uv.xy);
    let uy = dpdy(in.uv.xy);
    let resolved = select(sprig_resolution(ux, uy), 1.0, in.uv.z > 0.5);
    if in.uv.x >= 0.0 && resolved > 0.0 {
        let texel = textureSampleLevel(sprig_map, sprig_sampler, in.uv.xy, i32(round(in.uv.z)) & 15, sprig_mip(ux, uy));
        let threshold = (1.0 - sprig_cover(in.uv, texel.r)) * resolved;
        // Interleaved gradient noise on the light grid, independent of
        // the camera's snapped tile translation. Fixed-point fractions
        // keep adjacent texels distinct far from the origin. The sum fits
        // in u32 even for the last pixel of an 8192 x 8192 atlas.
        let pixel = vec2<u32>(in.clip.xy);
        let phase = (pixel.x * 281482u + pixel.y * 24483u + u32(pass_data.more.z)) & 0x3fffffu;
        let noise = 52.9829189 * (f32(phase) * (1.0 / 4194304.0));
        if fract(noise + in.phase) < threshold { discard; }
    }
}
