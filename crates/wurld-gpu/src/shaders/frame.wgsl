// Per-frame uniforms and the lighting shared by every pass. Mirrors
// `FrameUniform` in `renderer.rs` and the sky model in `sky.rs`.

struct Light {
    position: vec4<f32>,  // xyz, radius
    color: vec4<f32>,     // rgb * intensity, kind (0 point, 1 spot)
    direction: vec4<f32>, // xyz, cos of the outer half angle
    cone: vec4<f32>,      // cos of the inner half angle
}

struct Frame {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera: vec4<f32>,      // position, time in seconds
    forward: vec4<f32>,     // view direction, 1 if the target needs sRGB encoding
    viewport: vec4<f32>,    // width, height, 1 / width, 1 / height
    sun_dir: vec4<f32>,     // towards the sun, cos of the disc's half angle
    sun_color: vec4<f32>,   // radiance of a white surface facing the sun, 1 if shadows are drawn
    sky: vec4<f32>,         // bearing of the sun in the XZ plane, share of a new meter reading taken (0: no meter), unused, exposure multiplier
    haze: vec4<f32>,        // extinction of clear air per metre
    fog: vec4<f32>,         // density, base, ln 2 / falloff, unused
    fog_color: vec4<f32>,   // radiance of thick fog
    clouds: vec4<f32>,      // coverage, base, top, density
    clouds_wind: vec4<f32>, // wind x, wind z, seed, seconds since the cloud field was baked
    sh: array<vec4<f32>, 9>,
    cascade_vp: array<mat4x4<f32>, 4>,
    cascade_far: vec4<f32>,   // view distance where each cascade ends
    cascade_texel: vec4<f32>, // metres per shadow texel
    shadow: vec4<f32>,        // 1 / atlas size, cascade count, unused
    light_count: vec4<u32>,   // lights, ripples, lights with shadows, unused
    lights: array<Light, 16>,
    prev_view_proj: mat4x4<f32>,  // the last frame, without its jitter
    plain_view_proj: mat4x4<f32>, // this frame without its jitter
    jitter: vec4<f32>,      // this frame's offset in clip space (x, y), frame number for noise (0: none), frames averaged
    proj: vec4<f32>,        // near plane, pixels per radian, quality (0 smooth, 1 auto, 2 high), internal height
    wind: vec4<f32>,        // unit direction the wind blows towards (x, z), speed in m/s, gustiness
    wind_time: vec4<f32>,   // turbulence, time of the last frame, distance over height beyond which a tree is an impostor, pixels per radian for thinning small things
    effects: vec4<f32>,     // ambient occlusion, mist and sun shafts, rain, wetness of open ground
    lens: vec4<f32>,        // focus distance, pixels of blur per unit of |1 - focus / depth|, largest blur, bloom
    cloud_field: vec4<f32>, // min x, min z, 1 / extent of the baked cloud grid, 1 if there is one
    cloud_more: vec4<f32>,  // extinction per metre, then the drift of the fine detail (x, y, z)
    water_map: vec4<f32>,   // min x, min z, 1 / size x, 1 / size z of the map of water levels
    water_base: vec4<f32>,  // height the map is relative to, 1 if there is water, unused
    probe: vec4<f32>,       // where the local reflection probe was taken, 1 if it can be used
    ripples: array<vec4<f32>, 8>, // x, z, time it began, strength
    spot_vp: array<mat4x4<f32>, 4>,
    fog_sun: vec4<f32>,     // the part of the fog's light that comes straight from the sun
}

@group(0) @binding(0) var<uniform> frame: Frame;

const PI: f32 = 3.14159265;

// ---- sky -------------------------------------------------------------

@group(0) @binding(3) var sky_map: texture_2d<f32>;
@group(0) @binding(4) var sky_sampler: sampler;
// Linear and clamped, for everything read by position on screen.
@group(0) @binding(5) var screen_sampler: sampler;
// Linear and repeating.
@group(0) @binding(6) var tile_sampler: sampler;
// Red: sunlight that passes the cloud layer, by where its ray crosses the base. Green: how much cloud is overhead.
@group(0) @binding(7) var cloud_map: texture_2d<f32>;
// Height of the nearest water surface, relative to `frame.water_base.x`; far below where there is none.
@group(0) @binding(8) var water_level: texture_2d<f32>;

// ---- depth -----------------------------------------------------------

// Distance along the view direction for a value of the (reversed, endless) depth buffer.
fn view_depth(raw: f32) -> f32 {
    return frame.proj.x / max(raw, 1e-9);
}

fn world_at(uv: vec2<f32>, raw: f32) -> vec3<f32> {
    let p = frame.inv_view_proj * vec4<f32>((uv * 2.0 - 1.0) * vec2<f32>(1.0, -1.0), raw, 1.0);
    return p.xyz / p.w;
}

// ---- clouds ----------------------------------------------------------

// Where a ray from `world` towards `dir` crosses the base of the cloud layer, in the cloud map.
fn cloud_map_uv(world: vec3<f32>, dir: vec3<f32>) -> vec2<f32> {
    let q = world + dir * ((frame.clouds.y - world.y) / max(dir.y, 0.02));
    // The field was baked a while ago and has drifted with the wind since.
    return (q.xz - frame.clouds_wind.xy * frame.clouds_wind.w - frame.cloud_field.xy) * frame.cloud_field.z;
}

// Fraction of sunlight that the clouds let through to a point under them.
fn cloud_shadow(world: vec3<f32>) -> f32 {
    if frame.cloud_field.w < 0.5 || frame.sun_dir.y < 0.02 {
        return 1.0;
    }
    return textureSampleLevel(cloud_map, screen_sampler, cloud_map_uv(world, frame.sun_dir.xyz), 0.0).r;
}

// ---- water's edge ----------------------------------------------------

// How wet a point is from the water beside it: 1 under water, fading out 0.28 m above it,
// as `wurld_render` has it.
fn bank_wetness(world: vec3<f32>) -> f32 {
    if frame.water_base.y < 0.5 {
        return 0.0;
    }
    let uv = (world.xz - frame.water_map.xy) * frame.water_map.zw;
    let level = textureSampleLevel(water_level, screen_sampler, uv, 0.0).r + frame.water_base.x;
    let dry = clamp((world.y - level) / 0.28, 0.0, 1.0);
    return 1.0 - dry * dry;
}

// Radiance of the sky dome (no sun disc, no clouds) in a direction. The map
// is `sky::SkyDome`: rows crowd towards the horizon, columns turn with the sun.
fn sky_radiance(dir: vec3<f32>) -> vec3<f32> {
    let elevation = asin(clamp(dir.y, -1.0, 1.0));
    let s = sign(elevation) * pow(min(abs(elevation) / 1.5707963, 1.0), 0.625);
    let azimuth = atan2(dir.z, dir.x) - frame.sky.x;
    let uv = vec2<f32>(azimuth / 6.2831853, 0.5 + 0.5 * s);
    return textureSampleLevel(sky_map, sky_sampler, uv, 0.0).rgb;
}

// Radiance leaving a white diffuse surface that faces `n`, lit by the sky.
fn sky_irradiance(n: vec3<f32>) -> vec3<f32> {
    let s = frame.sh;
    let v = s[0].rgb
        + s[1].rgb * n.y + s[2].rgb * n.z + s[3].rgb * n.x
        + s[4].rgb * (n.x * n.y) + s[5].rgb * (n.y * n.z)
        + s[6].rgb * (3.0 * n.z * n.z - 1.0)
        + s[7].rgb * (n.x * n.z) + s[8].rgb * (n.x * n.x - n.y * n.y);
    return max(v, vec3<f32>(0.0));
}

// ---- fog -------------------------------------------------------------

// Fraction of light lost to height fog between the camera and a point.
fn fog_amount(world: vec3<f32>) -> f32 {
    let density = frame.fog.x;
    if density <= 0.0 {
        return 0.0;
    }
    let k = frame.fog.z;
    let ray = world - frame.camera.xyz;
    let dy = ray.y * k;
    var slope = 1.0;
    if abs(dy) > 1e-4 {
        slope = (1.0 - exp(-dy)) / dy;
    }
    let tau = density * exp(-k * (frame.camera.y - frame.fog.y)) * length(ray) * slope;
    return 1.0 - exp(-max(tau, 0.0));
}

// Fog, then the haze of clear air, between the camera and a point.
fn apply_fog(color: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    var out = mix(color, frame.fog_color.rgb, fog_amount(world));
    if frame.haze.w > 0.5 {
        let ray = world - frame.camera.xyz;
        let t = length(ray);
        let d = ray / max(t, 1e-4);
        let height = max(frame.camera.y + ray.y * 0.5, 0.0);
        let through = exp(-frame.haze.rgb * (min(t, 2e5) * exp(-height / 6000.0)));
        let level = normalize(vec3<f32>(d.x, max(d.y, 0.0) * 0.15 + 0.015, d.z));
        out = out * through + (1.0 - through) * sky_radiance(level);
    }
    return out;
}

// ---- surface lighting ------------------------------------------------

fn ggx_specular(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, roughness: f32, f0: vec3<f32>) -> vec3<f32> {
    let h = normalize(v + l);
    let nl = max(dot(n, l), 0.0);
    let nv = max(dot(n, v), 1e-4);
    let nh = max(dot(n, h), 0.0);
    let vh = max(dot(v, h), 0.0);
    let a = max(roughness * roughness, 0.002);
    let a2 = a * a;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    let ndf = a2 / (PI * d * d);
    let k = a * 0.5;
    let vis = 0.25 / ((nl * (1.0 - k) + k) * (nv * (1.0 - k) + k) + 1e-5);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - vh, 5.0);
    return ndf * vis * fresnel * nl;
}

// Split-sum approximation of the environment BRDF (Karis, mobile form).
fn env_brdf(f0: vec3<f32>, roughness: f32, nv: f32) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + ab.y;
}

fn dither(at: vec2<f32>) -> f32 {
    // A different pattern each frame when frames are averaged, so the grain averages away.
    let frag = at + frame.jitter.z * vec2<f32>(5.588238, 3.1415927);
    return fract(52.9829189 * fract(dot(frag, vec2<f32>(0.06711056, 0.00583715))));
}

// A local light as it reaches a point.
struct Beam {
    dir: vec3<f32>,   // towards the light
    power: vec3<f32>, // radiance of a white surface that faces it
    size: f32,        // how wide the light looks: its radius over its distance
}

fn light_beam(i: u32, world: vec3<f32>) -> Beam {
    let light = frame.lights[i];
    let to = light.position.xyz - world;
    let d2 = max(dot(to, to), light.position.w * light.position.w + 1e-4);
    var beam: Beam;
    beam.dir = normalize(to);
    // Lights hold radiant intensity, and a white surface spreads what it gets over PI.
    beam.power = light.color.rgb / (d2 * PI);
    beam.size = light.position.w / sqrt(d2);
    if light.color.w > 0.5 {
        beam.power *= smooth01(light.direction.w, light.cone.x, dot(-beam.dir, light.direction.xyz));
    }
    return beam;
}

fn light_total() -> u32 {
    return min(frame.light_count.x, 16u);
}
