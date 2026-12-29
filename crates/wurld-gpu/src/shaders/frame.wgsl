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
    sky: vec4<f32>,         // bearing of the sun in the XZ plane, unused, unused, exposure multiplier
    haze: vec4<f32>,        // extinction of clear air per metre
    fog: vec4<f32>,         // density, base, ln 2 / falloff, unused
    fog_color: vec4<f32>,   // radiance of thick fog
    clouds: vec4<f32>,      // coverage, base, top, density
    clouds_wind: vec4<f32>, // wind x, wind z, seed, unused
    sh: array<vec4<f32>, 9>,
    cascade_vp: array<mat4x4<f32>, 4>,
    cascade_far: vec4<f32>,   // view distance where each cascade ends
    cascade_texel: vec4<f32>, // metres per shadow texel
    shadow: vec4<f32>,        // 1 / atlas size, cascade count, unused
    light_count: vec4<u32>,
    lights: array<Light, 8>,
}

@group(0) @binding(0) var<uniform> frame: Frame;

const PI: f32 = 3.14159265;

// ---- sky -------------------------------------------------------------

@group(0) @binding(3) var sky_map: texture_2d<f32>;
@group(0) @binding(4) var sky_sampler: sampler;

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

fn dither(frag: vec2<f32>) -> f32 {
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
    return min(frame.light_count.x, 8u);
}
