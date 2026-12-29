// The path tracer's bindings, numbers and random sequences. The heap is the
// scene as `wurld_render::pack` lays it out: quads of 32-bit words in one or
// more storage buffers ("pages"). `Q` and the slot constants are generated
// (see `pt/shader.rs`); `shaders/noise.wgsl` comes before this file.

struct Globals {
    v: array<vec4<u32>, SLOT_COUNT>,
}

@group(0) @binding(0) var<uniform> G: Globals;
// Four quads per pixel: (beauty, sum of luminance), (albedo, sum of its square),
// (normal, depth), (motion, object id, material id). Floats are stored as bits.
@group(0) @binding(1) var<storage, read_write> accum: array<vec4<u32>>;

const NONE: u32 = 0xffffffffu;
const NO_ID: u32 = 0x80000000u;
const BIG: f32 = 3.4028234e38;
const PI: f32 = 3.14159265358979;
const TAU: f32 = 6.28318530717959;
const LN_2: f32 = 0.69314718;

fn F(i: u32) -> vec4<f32> {
    return bitcast<vec4<f32>>(Q(i));
}

// One word, by its index in words.
fn W(i: u32) -> u32 {
    return Q(i >> 2u)[i & 3u];
}

fn Wf(i: u32) -> f32 {
    return bitcast<f32>(W(i));
}

fn gf(slot: u32) -> vec4<f32> {
    return bitcast<vec4<f32>>(G.v[slot]);
}

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn max3(v: vec3<f32>) -> f32 {
    return max(v.x, max(v.y, v.z));
}

fn min3(v: vec3<f32>) -> f32 {
    return min(v.x, min(v.y, v.z));
}

fn is_zero(v: vec3<f32>) -> bool {
    return v.x == 0.0 && v.y == 0.0 && v.z == 0.0;
}

fn normalize_or(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let l = length(v);
    if l > 0.0 && l < BIG {
        return v / l;
    }
    return fallback;
}

fn finite(v: f32) -> bool {
    return (bitcast<u32>(v) & 0x7f800000u) != 0x7f800000u;
}

struct Basis {
    t: vec3<f32>,
    b: vec3<f32>,
}

// Two unit vectors perpendicular to `n` and each other (Duff et al. 2017).
fn basis(n: vec3<f32>) -> Basis {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    return Basis(vec3<f32>(1.0 + s * n.x * n.x * a, s * b, -s * n.x), vec3<f32>(b, s + n.y * n.y * a, -n.y));
}

fn power_heuristic(a: f32, b: f32) -> f32 {
    let a2 = a * a;
    let b2 = b * b;
    if a2 + b2 > 0.0 {
        return a2 / (a2 + b2);
    }
    return 0.0;
}

// Moves a point off a surface far enough to clear rounding at its distance from the origin.
fn offset_point(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    return p + n * (1e-4 + 3e-6 * max3(abs(p)));
}

// A vector turned by the angle and about the axis of `w` (radians).
fn rotate(v: vec3<f32>, w: vec3<f32>) -> vec3<f32> {
    let angle = length(w);
    if angle <= 0.0 {
        return v;
    }
    let k = w / angle;
    let c = cos(angle);
    return v * c + cross(k, v) * sin(angle) + k * (dot(k, v) * (1.0 - c));
}

// The sample sequence of `wurld_render::sampler`: Owen-scrambled Sobol points
// keyed by (seed, pixel, sample), so both renderers draw the same numbers.

var<private> sm_index: u32;
var<private> sm_seed: u32;
var<private> sm_dimension: u32;
var<private> rng_state: u32;

fn laine_karras(v: u32, seed: u32) -> u32 {
    var x = v + seed;
    x ^= x * 0x6c50b47cu;
    x ^= x * 0xb82f1e52u;
    x ^= x * 0xc7afe638u;
    x ^= x * 0x8d22f6e6u;
    return x;
}

fn owen(x: u32, seed: u32) -> u32 {
    return reverseBits(laine_karras(reverseBits(x), seed));
}

fn sobol1(i: u32) -> u32 {
    var index = i;
    var v = 0x80000000u;
    var x = 0u;
    for (var k = 0u; k < 32u && index != 0u; k++) {
        if (index & 1u) != 0u {
            x ^= v;
        }
        v ^= v >> 1u;
        index = index >> 1u;
    }
    return x;
}

fn combine(a: u32, b: u32) -> u32 {
    return mix32(a ^ mix32(b + 0x9e3779b9u));
}

fn sampler_start(seed: u32, pixel: u32, index: u32) {
    sm_index = index;
    sm_seed = combine(seed, pixel);
    sm_dimension = 0u;
}

fn next2() -> vec2<f32> {
    let key = combine(sm_seed, sm_dimension);
    sm_dimension += 1u;
    let i = owen(sm_index, key);
    let x = owen(reverseBits(i), mix32(key ^ 0x12345678u));
    let y = owen(sobol1(i), mix32(key ^ 0x9abcdef0u));
    return vec2<f32>(unit_f32(x), unit_f32(y));
}

fn next1() -> f32 {
    let key = combine(sm_seed, sm_dimension);
    sm_dimension += 1u;
    let i = owen(sm_index, key);
    return unit_f32(owen(reverseBits(i), mix32(key ^ 0x12345678u)));
}

fn sampler_hash(salt: u32) -> u32 {
    return combine(combine(sm_seed, sm_index), salt);
}

// Plain random numbers (PCG), for decisions that must not disturb the sequence.
// The CPU renderer uses a 64-bit generator here, so these differ from its own.
fn rng_f32() -> f32 {
    let state = rng_state;
    rng_state = state * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return unit_f32((word >> 22u) ^ word);
}

// The camera, as `Lens` in `wurld_render`.

struct Lens {
    position: vec3<f32>,
    right: vec3<f32>,
    up: vec3<f32>,
    forward: vec3<f32>,
    half_height: f32,
    aspect: f32,
    radius: f32,
    focus: f32,
}

fn lens_new(position: vec3<f32>, look: vec3<f32>, up0: vec3<f32>, fov: f32, aspect: f32) -> Lens {
    var lens: Lens;
    lens.position = position;
    lens.forward = normalize_or(look - position, vec3<f32>(0.0, 0.0, -1.0));
    lens.right = normalize_or(cross(lens.forward, up0), vec3<f32>(1.0, 0.0, 0.0));
    lens.up = cross(lens.right, lens.forward);
    lens.half_height = tan(radians(clamp(fov, 0.1, 179.0) * 0.5));
    lens.aspect = aspect;
    let fstop = gf(S_CAM_TARGET).w;
    lens.radius = 0.0;
    if fstop > 0.0 {
        lens.radius = 0.012 / lens.half_height / (2.0 * fstop);
    }
    lens.focus = gf(S_CAM_UP).w;
    return lens;
}

// The camera a fraction `t` of the way through the shutter.
fn lens_at(t: f32, aspect: f32) -> Lens {
    let a0 = gf(S_CAM_POS);
    let a1 = gf(S_CAM_TARGET);
    let a2 = gf(S_CAM_UP);
    let b0 = gf(S_CAM2_POS);
    let b1 = gf(S_CAM2_TARGET);
    let b2 = gf(S_CAM2_UP);
    return lens_new(mix(a0.xyz, b0.xyz, t), mix(a1.xyz, b1.xyz, t), mix(a2.xyz, b2.xyz, t), a0.w + (b0.w - a0.w) * t, aspect);
}

struct Ray {
    o: vec3<f32>,
    d: vec3<f32>,
}

fn lens_ray(lens: Lens, sx: f32, sy: f32, u: vec2<f32>) -> Ray {
    let d = lens.forward + lens.right * (sx * lens.half_height * lens.aspect) + lens.up * (sy * lens.half_height);
    if lens.radius <= 0.0 {
        return Ray(lens.position, normalize(d));
    }
    let r = sqrt(u.x) * lens.radius;
    let phi = TAU * u.y;
    let origin = lens.position + lens.right * (r * cos(phi)) + lens.up * (r * sin(phi));
    return Ray(origin, normalize(lens.position + d * lens.focus - origin));
}

// Where a world point lands in the image, in pixels; `z` is 0 when it is behind the camera.
fn lens_project(lens: Lens, p: vec3<f32>, size: vec2<f32>) -> vec3<f32> {
    let v = p - lens.position;
    let z = dot(v, lens.forward);
    if z <= 1e-6 {
        return vec3<f32>(0.0);
    }
    return vec3<f32>(
        (dot(v, lens.right) / (z * lens.half_height * lens.aspect) * 0.5 + 0.5) * size.x,
        (0.5 - dot(v, lens.up) / (z * lens.half_height) * 0.5) * size.y,
        1.0,
    );
}
