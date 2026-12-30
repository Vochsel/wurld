@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;

fn shadow_slice(depth: f32) -> i32 {
    var c = 0;
    if depth > frame.cascade_far.x { c = 1; }
    if depth > frame.cascade_far.y { c = 2; }
    if depth > frame.cascade_far.z { c = 3; }
    return c;
}

// Separate nearby blockers (a foot on the ground) from distant ones (the
// crown above it) with two comparisons on the same ray. The difference is
// exactly the coverage of the near layer, even with bilinear filtering.
// This works with a comparison sampler alone, including on WebGL2.
fn shadow_disc(uv: vec2<f32>, z: f32, split: f32, radius: f32, frag: vec2<f32>,
               lo: vec2<f32>, hi: vec2<f32>) -> f32 {
    let inv = frame.shadow.x;
    // Opposite samples balance the footprint within each frame. Rotate by
    // the golden angle between frames, and interleave the neighbouring rays.
    let seed = fract(52.9829189 * fract(dot(frag, vec2<f32>(0.06711056, 0.00583715))));
    let turn = 6.2831853 * fract(seed + frame.jitter.z * 0.381966);
    let axis = vec2<f32>(cos(turn), sin(turn)) * inv;
    let across = vec2<f32>(-axis.y, axis.x);
    // Keep the jitter of the contact sample below a quarter texel so
    // a short history during camera motion still gives a stable edge.
    let centre = clamp(uv + across * 0.22, lo, hi);
    let full = textureSampleCompareLevel(shadow_map, shadow_sampler, centre, z);
    let far = textureSampleCompareLevel(shadow_map, shadow_sampler, centre, split);
    let contact = 1.0 - (far - full);
    let t = fract(7.0 * seed + frame.jitter.z * 0.414214);
    let a = axis * (radius * sqrt(0.18 + 0.77 * t));
    let left = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv - a, lo, hi), split);
    let right = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv + a, lo, hi), split);
    var outer = 0.5 * (left + right);
    if frame.proj.z > 1.5 {
        let b = across * (radius * sqrt(0.95 - 0.77 * t));
        let up = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv + b, lo, hi), split);
        let down = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv - b, lo, hi), split);
        outer = 0.5 * outer + 0.25 * (up + down);
    }
    // Reuse the central sample to fill the centre of the disc.
    return contact * mix(outer, far, 0.18);
}

fn shadow_visibility(c: i32, p: vec3<f32>, frag: vec2<f32>) -> f32 {
    let clip = frame.cascade_vp[c] * vec4<f32>(p, 1.0);
    let uv = clip.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || clip.z > 1.0 {
        return 1.0;
    }
    let origin = vec2<f32>(f32(c % 2), f32(c / 2)) * 0.5;
    let inv = frame.shadow.x;
    let lo = origin + 0.5 * inv;
    let hi = origin + 0.5 - 0.5 * inv;
    // A distant blocker with a penumbra narrower than one atlas texel
    // needs no extra filtering. Estimate the wider footprint from a
    // 12 m crown in the sun direction, limited to avoid noisy penumbrae.
    if frame.effects.x > 0.0 && frame.canopy.z > 0.0 {
        let texel = frame.cascade_texel[c];
        let angle = sqrt(2.0 * (1.0 - frame.sun_dir.w));
        let radius = min(4.5, (12.0 * angle) / (max(0.24, frame.sun_dir.y) * texel));
        if radius > 1.35 {
            // At the split, the projected solar radius is about one texel.
            let gap = texel / max(angle, 1e-5);
            let toward = frame.cascade_vp[c] * vec4<f32>(frame.sun_dir.xyz, 0.0);
            return shadow_disc(origin + uv * 0.5, clip.z, clip.z + gap * toward.z, radius, frag, lo, hi);
        }
    }
    // A separable [1, 2, 1] tent in light space. Pair the weights in
    // hardware (Castaño's bilinear PCF) to keep a continuous edge, even on
    // frames without temporal accumulation.
    let texel = uv * (0.5 / inv) - 0.5;
    let f = fract(texel);
    let base = floor(texel) + 0.5;
    let weight = 1.0 + 2.0 * f;
    let a = clamp(origin + (base - (1.0 - f) / (4.0 - weight)) * inv, lo, hi);
    let b = clamp(origin + (base + 1.0 + f / weight) * inv, lo, hi);
    let aa = textureSampleCompareLevel(shadow_map, shadow_sampler, a, clip.z);
    let ba = textureSampleCompareLevel(shadow_map, shadow_sampler, vec2<f32>(b.x, a.y), clip.z);
    let ab = textureSampleCompareLevel(shadow_map, shadow_sampler, vec2<f32>(a.x, b.y), clip.z);
    let bb = textureSampleCompareLevel(shadow_map, shadow_sampler, b, clip.z);
    return mix(mix(aa, ba, weight.x * 0.25), mix(ab, bb, weight.x * 0.25), weight.y * 0.25);
}

// Fraction of sunlight reaching a point: 0 in shadow, 1 lit.
fn sun_shadow(world: vec3<f32>, n: vec3<f32>, frag: vec2<f32>) -> f32 {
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
    let lit = shadow_visibility(c, world + bias * frame.cascade_texel[c], frag);
    let end = frame.cascade_far[c];
    if c + 1 == count {
        return mix(lit, 1.0, smooth01(end * 0.85, end, depth));
    }
    // Renderer::cascades fits the next map over the last 12% of this slice.
    let start = select(0.0, frame.cascade_far[max(c - 1, 0)], c > 0);
    let overlap = end - 0.12 * (end - start);
    if depth > overlap {
        let next = shadow_visibility(c + 1, world + bias * frame.cascade_texel[c + 1], frag);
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
