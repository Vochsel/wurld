@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;

fn shadow_slice(depth: f32) -> i32 {
    var c = 0;
    if depth > frame.cascade_far.x { c = 1; }
    if depth > frame.cascade_far.y { c = 2; }
    if depth > frame.cascade_far.z { c = 3; }
    return c;
}

// A separable [1, 2, 1] tent in light space. A subtexel translation f spreads
// it over four texels with weights (1-f, 2-f, 1+f, f). Pair them in hardware
// (Castaño's bilinear PCF) so four lookups give a continuous edge, even on
// frames without temporal accumulation.
fn shadow_tent(c: i32, p: vec3<f32>) -> f32 {
    let clip = frame.cascade_vp[c] * vec4<f32>(p, 1.0);
    let uv = clip.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || clip.z > 1.0 {
        return 1.0;
    }
    let origin = vec2<f32>(f32(c % 2), f32(c / 2)) * 0.5;
    let inv = frame.shadow.x;
    let texel = uv * (0.5 / inv) - 0.5;
    let f = fract(texel);
    let base = floor(texel) + 0.5;
    let weight = 1.0 + 2.0 * f;
    let lo = origin + 0.5 * inv;
    let hi = origin + 0.5 - 0.5 * inv;
    let a = clamp(origin + (base - (1.0 - f) / (4.0 - weight)) * inv, lo, hi);
    let b = clamp(origin + (base + 1.0 + f / weight) * inv, lo, hi);
    let aa = textureSampleCompareLevel(shadow_map, shadow_sampler, a, clip.z);
    let ba = textureSampleCompareLevel(shadow_map, shadow_sampler, vec2<f32>(b.x, a.y), clip.z);
    let ab = textureSampleCompareLevel(shadow_map, shadow_sampler, vec2<f32>(a.x, b.y), clip.z);
    let bb = textureSampleCompareLevel(shadow_map, shadow_sampler, b, clip.z);
    return mix(mix(aa, ba, weight.x * 0.25), mix(ab, bb, weight.x * 0.25), weight.y * 0.25);
}

// Fraction of sunlight reaching a point: 0 in shadow, 1 lit.
fn sun_shadow(world: vec3<f32>, n: vec3<f32>, _frag: vec2<f32>) -> f32 {
    if frame.sun_color.w < 0.5 {
        return 1.0;
    }
    let depth = dot(world - frame.camera.xyz, frame.forward.xyz);
    let c = shadow_slice(depth);
    let count = i32(frame.shadow.y);
    if c >= count || depth > frame.cascade_far[c] {
        return 1.0;
    }
    // The caster already has a slope bias. Offset the receiver mainly at
    // grazing incidence, keeping trunks and small plants rooted in shade.
    let nl = clamp(dot(n, frame.sun_dir.xyz), 0.0, 1.0);
    let bias = n * (0.9 * sqrt(1.0 - nl * nl)) + frame.sun_dir.xyz * 0.2;
    let lit = shadow_tent(c, world + bias * frame.cascade_texel[c]);
    let end = frame.cascade_far[c];
    if c + 1 == count {
        return mix(lit, 1.0, smooth01(end * 0.85, end, depth));
    }
    // Renderer::cascades fits the next map over the last 12% of this slice.
    let start = select(0.0, frame.cascade_far[max(c - 1, 0)], c > 0);
    let overlap = end - 0.12 * (end - start);
    if depth > overlap {
        let next = shadow_tent(c + 1, world + bias * frame.cascade_texel[c + 1]);
        return mix(lit, next, smooth01(overlap, end, depth));
    }
    return lit;
}

// The same from one tap, for marching through air.
fn sun_shadow_one(world: vec3<f32>) -> f32 {
    let depth = dot(world - frame.camera.xyz, frame.forward.xyz);
    let c = shadow_slice(depth);
    if c >= i32(frame.shadow.y) {
        return 1.0;
    }
    let clip = frame.cascade_vp[c] * vec4<f32>(world + frame.sun_dir.xyz * frame.cascade_texel[c], 1.0);
    let uv = clip.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || clip.z > 1.0 {
        return 1.0;
    }
    let origin = vec2<f32>(f32(c % 2), f32(c / 2)) * 0.5;
    let margin = 0.5 * frame.shadow.x;
    let atlas_uv = clamp(origin + uv * 0.5, origin + margin, origin + 0.5 - margin);
    return textureSampleCompareLevel(shadow_map, shadow_sampler, atlas_uv, clip.z);
}
