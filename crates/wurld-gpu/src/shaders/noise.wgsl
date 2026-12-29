// Hash noise and procedural patterns. A port of `wurld_core::noise` and
// `wurld_core::Pattern::eval`; `tests/pattern.rs` compares the two.

fn mix32(v: u32) -> u32 {
    var x = v;
    x ^= x >> 16u;
    x *= 0x7FEB352Du;
    x ^= x >> 15u;
    x *= 0x846CA68Bu;
    x ^= x >> 16u;
    return x;
}

fn hash_coords(seed: u32, x: i32, y: i32, z: i32) -> u32 {
    var h = mix32(seed ^ 0x9E3779B9u);
    h = mix32(h ^ (bitcast<u32>(x) * 0x85EBCA6Bu));
    h = mix32(h ^ (bitcast<u32>(y) * 0xC2B2AE35u));
    return mix32(h ^ (bitcast<u32>(z) * 0x27D4EB2Fu));
}

fn unit_f32(bits: u32) -> f32 {
    return f32(bits >> 8u) * (1.0 / 16777216.0);
}

fn fade3(t: vec3<f32>) -> vec3<f32> {
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

fn value3(p: vec3<f32>, seed: u32) -> f32 {
    let f = floor(p);
    let i = vec3<i32>(f);
    let u = fade3(p - f);
    let a = unit_f32(hash_coords(seed, i.x, i.y, i.z));
    let b = unit_f32(hash_coords(seed, i.x + 1, i.y, i.z));
    let c = unit_f32(hash_coords(seed, i.x, i.y + 1, i.z));
    let d = unit_f32(hash_coords(seed, i.x + 1, i.y + 1, i.z));
    let e = unit_f32(hash_coords(seed, i.x, i.y, i.z + 1));
    let g = unit_f32(hash_coords(seed, i.x + 1, i.y, i.z + 1));
    let h = unit_f32(hash_coords(seed, i.x, i.y + 1, i.z + 1));
    let k = unit_f32(hash_coords(seed, i.x + 1, i.y + 1, i.z + 1));
    return mix(mix(mix(a, b, u.x), mix(c, d, u.x), u.y), mix(mix(e, g, u.x), mix(h, k, u.x), u.y), u.z);
}

fn grad3(seed: u32, i: vec3<i32>, d: vec3<f32>) -> f32 {
    let h = (hash_coords(seed, i.x, i.y, i.z) >> 16u) % 12u;
    var g: vec3<f32>;
    switch h {
        case 0u { g = vec3<f32>(1.0, 1.0, 0.0); }
        case 1u { g = vec3<f32>(-1.0, 1.0, 0.0); }
        case 2u { g = vec3<f32>(1.0, -1.0, 0.0); }
        case 3u { g = vec3<f32>(-1.0, -1.0, 0.0); }
        case 4u { g = vec3<f32>(1.0, 0.0, 1.0); }
        case 5u { g = vec3<f32>(-1.0, 0.0, 1.0); }
        case 6u { g = vec3<f32>(1.0, 0.0, -1.0); }
        case 7u { g = vec3<f32>(-1.0, 0.0, -1.0); }
        case 8u { g = vec3<f32>(0.0, 1.0, 1.0); }
        case 9u { g = vec3<f32>(0.0, -1.0, 1.0); }
        case 10u { g = vec3<f32>(0.0, 1.0, -1.0); }
        default { g = vec3<f32>(0.0, -1.0, -1.0); }
    }
    return dot(g, d);
}

fn perlin3(p: vec3<f32>, seed: u32) -> f32 {
    let f = floor(p);
    let i = vec3<i32>(f);
    let t = p - f;
    let u = fade3(t);
    let a = grad3(seed, i, t);
    let b = grad3(seed, i + vec3<i32>(1, 0, 0), t - vec3<f32>(1.0, 0.0, 0.0));
    let c = grad3(seed, i + vec3<i32>(0, 1, 0), t - vec3<f32>(0.0, 1.0, 0.0));
    let d = grad3(seed, i + vec3<i32>(1, 1, 0), t - vec3<f32>(1.0, 1.0, 0.0));
    let e = grad3(seed, i + vec3<i32>(0, 0, 1), t - vec3<f32>(0.0, 0.0, 1.0));
    let g = grad3(seed, i + vec3<i32>(1, 0, 1), t - vec3<f32>(1.0, 0.0, 1.0));
    let h = grad3(seed, i + vec3<i32>(0, 1, 1), t - vec3<f32>(0.0, 1.0, 1.0));
    let k = grad3(seed, i + vec3<i32>(1, 1, 1), t - vec3<f32>(1.0, 1.0, 1.0));
    return mix(mix(mix(a, b, u.x), mix(c, d, u.x), u.y), mix(mix(e, g, u.x), mix(h, k, u.x), u.y), u.z);
}

fn grad2(seed: u32, x: i32, y: i32) -> vec2<f32> {
    let h = hash_coords(seed, x, y, 0) >> 29u;
    let s = 0.70710677;
    switch h {
        case 0u { return vec2<f32>(1.0, 0.0); }
        case 1u { return vec2<f32>(-1.0, 0.0); }
        case 2u { return vec2<f32>(0.0, 1.0); }
        case 3u { return vec2<f32>(0.0, -1.0); }
        case 4u { return vec2<f32>(s, s); }
        case 5u { return vec2<f32>(-s, s); }
        case 6u { return vec2<f32>(s, -s); }
        default { return vec2<f32>(-s, -s); }
    }
}

fn simplex_corner(d: vec2<f32>, seed: u32, x: i32, y: i32) -> f32 {
    let t = 0.5 - dot(d, d);
    if t < 0.0 {
        return 0.0;
    }
    return t * t * t * t * dot(grad2(seed, x, y), d);
}

fn simplex2(p: vec2<f32>, seed: u32) -> f32 {
    let F2 = 0.36602542;
    let G2 = 0.21132487;
    let s = (p.x + p.y) * F2;
    let fi = floor(p.x + s);
    let fj = floor(p.y + s);
    let t = (fi + fj) * G2;
    let d0 = vec2<f32>(p.x - (fi - t), p.y - (fj - t));
    var o = vec2<i32>(0, 1);
    if d0.x > d0.y {
        o = vec2<i32>(1, 0);
    }
    let d1 = d0 - vec2<f32>(o) + G2;
    let d2 = d0 - 1.0 + 2.0 * G2;
    let i = i32(fi);
    let j = i32(fj);
    return 70.0 * (simplex_corner(d0, seed, i, j) + simplex_corner(d1, seed, i + o.x, j + o.y) + simplex_corner(d2, seed, i + 1, j + 1));
}

fn worley3(p: vec3<f32>, seed: u32) -> f32 {
    let base = vec3<i32>(floor(p));
    var best = 3.4e38;
    for (var dz = -1; dz <= 1; dz++) {
        for (var dy = -1; dy <= 1; dy++) {
            for (var dx = -1; dx <= 1; dx++) {
                let c = base + vec3<i32>(dx, dy, dz);
                let h = hash_coords(seed, c.x, c.y, c.z);
                let h2 = ((h << 13u) | (h >> 19u)) * 0x9E3779B9u;
                let h3 = ((h2 << 13u) | (h2 >> 19u)) * 0x85EBCA6Bu;
                let q = vec3<f32>(c) + vec3<f32>(unit_f32(h), unit_f32(h2), unit_f32(h3));
                let d = q - p;
                best = min(best, dot(d, d));
            }
        }
    }
    return sqrt(best);
}

// `NoiseSpec::sample`: kind 0 value, 1 perlin, 2 simplex, 3 worley. About 0..1.
fn noise_sample(pos: vec3<f32>, kind: u32, seed: u32, frequency: f32, octaves: u32, lacunarity: f32, gain: f32, ridged: bool) -> f32 {
    var p = pos * frequency;
    var sum = 0.0;
    var amplitude = 1.0;
    var total = 0.0;
    let count = max(octaves, 1u);
    for (var octave = 0u; octave < count; octave++) {
        let s = seed + octave * 0x9E3779B9u;
        var n: f32;
        switch kind {
            case 0u { n = value3(p, s); }
            case 2u { n = simplex2(p.xz, s) * 0.5 + 0.5; }
            case 3u { n = min(worley3(p, s), 1.0); }
            default { n = perlin3(p, s) * 0.5 + 0.5; }
        }
        if ridged {
            n = 1.0 - abs(2.0 * n - 1.0);
        }
        sum += amplitude * n;
        total += amplitude;
        amplitude *= gain;
        p *= lacunarity;
    }
    return sum / total;
}

fn smooth01(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// A pattern packed by `scene::pack_pattern`.
// pi: kind (0 none, 1 noise, 2 bricks, 3 wood, 4 grain, 5 checker, 6 stripes, 7 tiles), noise kind, seed, octaves | ridged << 8.
// For stripes (kind 6) the second integer holds the bits of the duty.
// pa: noise (frequency, lacunarity, gain) | bricks (size, mortar) | wood (ring, wobble) | grain (scale, stretch) | checker (size) | stripes (direction, width).
fn pattern_eval(p: vec3<f32>, pi: vec4<u32>, pa: vec4<f32>) -> f32 {
    switch pi.x {
        case 1u {
            return noise_sample(p, pi.y, pi.z, pa.x, pi.w & 0xffu, pa.y, pa.z, (pi.w & 0x100u) != 0u);
        }
        case 2u {
            let size = pa.xyz;
            let row = floor(p.y / size.y);
            let layer = floor(p.z / size.z);
            let rl = row + layer;
            let shift = 0.5 * (rl - 2.0 * floor(rl / 2.0));
            let cell = vec3<f32>(p.x / size.x + shift, p.y / size.y, p.z / size.z);
            let f = abs(cell - floor(cell) - 0.5) * size;
            let e = size * 0.5 - f;
            let edge = min(e.x, min(e.y, e.z));
            return 1.0 - smooth01(pa.w * 0.5, pa.w * 0.5 + 0.002, edge);
        }
        case 3u {
            let ring = max(pa.x, 1e-4);
            let n = noise_sample(p, 1u, pi.z, 0.6 / ring, 2u, 2.0, 0.5, false) * 2.0 - 1.0;
            let radius = length(p.xz) + pa.y * pa.x * n;
            let t = radius / ring;
            let f = t - floor(t);
            return smooth01(0.0, 0.8, f) * (1.0 - smooth01(0.8, 1.0, f));
        }
        case 4u {
            let angle = atan2(p.z, p.x) * 0.05;
            let q = vec3<f32>(p.x, p.y / max(pa.y, 1e-4) + angle, p.z);
            return noise_sample(q, 1u, pi.z, 1.0 / max(pa.x, 1e-4), 3u, 2.0, 0.5, false);
        }
        case 5u {
            let c = floor(p / pa.x);
            let s = c.x + c.y + c.z;
            return s - 2.0 * floor(s / 2.0);
        }
        case 6u {
            let t = dot(p, pa.xyz) / max(pa.w, 1e-4);
            let f = t - floor(t);
            let duty = clamp(bitcast<f32>(pi.y), 0.02, 0.98);
            return smooth01(0.0, 0.05, f) * (1.0 - smooth01(duty, duty + 0.05, f));
        }
        case 7u {
            // Tiles: pi.y holds the bits of the variation, pi.z the seed, pi.w the plane; pa is (size, gap, bond).
            var uv = p.xy;
            if pi.w == 1u { uv = p.zy; } else if pi.w == 2u { uv = p.xz; } else if pi.w == 3u { uv = p.zx; }
            let row = floor(uv.y / pa.y);
            let along = uv.x / pa.x + pa.w * row;
            let column = floor(along);
            let fu = along - column;
            let fv = uv.y / pa.y - row;
            let edge = min(min(fu, 1.0 - fu) * pa.x, min(fv, 1.0 - fv) * pa.y);
            let joint = 1.0 - smooth01(pa.z * 0.5, pa.z * 0.5 + 0.002, edge);
            let tone = bitcast<f32>(pi.y) * unit_f32(hash_coords(pi.z, i32(column), i32(row), 0));
            return tone + (1.0 - tone) * joint;
        }
        case 8u {
            let q = p / max(pa.x, 1e-5);
            let pit = max(0.35 - worley3(q, pi.z), 0.0) * 1.3;
            let fine = perlin3(q * 2.0, pi.z ^ 1u) * 0.16 + perlin3(q * 0.46, pi.z ^ 2u) * 0.3;
            return clamp(0.4 + pit - fine, 0.0, 1.0);
        }
        default {
            return 0.0;
        }
    }
}
