// An orthographic depth difference multiplied by the apparent angular
// radius gives penumbra width. Accumulate only blockers whose penumbra
// can reach the receiver. More distant probes exclude the receiver plane.
fn penumbra(p: vec2<f32>, z: f32, width: f32, reach: f32) -> vec2<f32> {
    let nearer = z - textureLoad(shadow_map, vec2<i32>(p), 0);
    let d = clamp(nearer * width, 0.0, 8.0);
    let weight = smoothstep(reach, reach + 0.4, d);
    return vec2<f32>(d, 1.0) * weight;
}

fn shadow_pair(uv: vec2<f32>, delta: vec2<f32>, depth: f32,
               lo: vec2<f32>, hi: vec2<f32>) -> f32 {
    let a = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv - delta, lo, hi), depth);
    let b = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv + delta, lo, hi), depth);
    return a + b;
}

fn shadow_disc(uv: vec2<f32>, z: f32, split: f32, radius: f32, frag: vec2<f32>,
               lo: vec2<f32>, hi: vec2<f32>) -> f32 {
    let inv = frame.shadow.x;
    // Keep both the blocker search and the filter fixed in light
    // space for a film. Rotate 22.5 degrees away from the texel axes.
    let film = frame.shadow.z > 0.5;
    var seed = 0.0;
    var axis = vec2<f32>(0.92387953, 0.38268343);
    if !film {
        seed = fract(52.9829189 * fract(dot(frag, vec2<f32>(0.06711056, 0.00583715))));
        let turn = 6.2831853 * fract(seed + frame.jitter.z * 0.381966);
        axis = vec2<f32>(cos(turn), sin(turn));
    }
    let across = vec2<f32>(-axis.y, axis.x);
    let p = uv / inv;
    let width = 1.0 / max(1e-7, z - split);
    let reach = 0.58 * radius;
    let limit = 0.55 * reach;
    let bottom = lo / inv;
    let top = hi / inv;
    var blockers = penumbra(clamp(p, bottom, top), z, width, 0.0) * 2.0;
    blockers += penumbra(clamp(p + axis * reach, bottom, top), z, width, limit);
    blockers += penumbra(clamp(p - axis * reach, bottom, top), z, width, limit);
    blockers += penumbra(clamp(p + across * reach, bottom, top), z, width, limit);
    blockers += penumbra(clamp(p - across * reach, bottom, top), z, width, limit);

    // Keep a crisp contact sample even when a much higher branch
    // projects onto the same surface. Opposite taps balance each frame.
    let centre = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv, lo, hi), z);
    let size = min(radius, blockers.x / max(0.5, blockers.y));
    if size < 0.35 { return centre; }
    let depth = mix(z, split, size * 0.18);
    var outer = 0.0;
    if film {
        // Four samples per equal-area annulus at radii sqrt(1/4) and
        // sqrt(3/4). Diagonal vectors have length sqrt(2).
        let inner = inv * size * 0.5;
        let diagonal = inv * size * 0.61237244;
        outer = 0.125 * (shadow_pair(uv, axis * inner, depth, lo, hi)
                       + shadow_pair(uv, across * inner, depth, lo, hi)
                       + shadow_pair(uv, (axis + across) * diagonal, depth, lo, hi)
                       + shadow_pair(uv, (axis - across) * diagonal, depth, lo, hi));
    } else {
        let t = fract(7.0 * seed + frame.jitter.z * 0.414214);
        let a = axis * (inv * size * sqrt(0.14 + 0.86 * t));
        outer = 0.5 * shadow_pair(uv, a, depth, lo, hi);
        if frame.proj.z > 1.5 {
            let b = across * (inv * size * sqrt(1.0 - 0.86 * t));
            outer = 0.5 * outer + 0.25 * shadow_pair(uv, b, depth, lo, hi);
        }
    }
    // Compare at the ring's depth on the central ray too. A trunk or
    // shoe can cover it below a much higher branch seen by the search.
    // That near coverage blocks the entire disc, even if the ring is lit.
    let far = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv, lo, hi), depth);
    let contact = clamp(1.0 - (far - centre), 0.0, 1.0);
    return mix(centre, contact * outer, 0.86 * smoothstep(0.35, 1.0, size));
}
