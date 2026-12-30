// An orthographic depth difference multiplied by the apparent angular
// radius gives penumbra width. Accumulate only blockers whose penumbra
// can reach the receiver. More distant probes exclude the receiver plane.
fn penumbra(p: vec2<f32>, z: f32, width: f32, reach: f32) -> vec2<f32> {
    let nearer = z - textureLoad(shadow_map, vec2<i32>(p), 0);
    let d = clamp(nearer * width, 0.0, 8.0);
    let weight = smoothstep(reach, reach + 0.4, d);
    return vec2<f32>(d, 1.0) * weight;
}

fn shadow_disc(uv: vec2<f32>, z: f32, split: f32, radius: f32, frag: vec2<f32>,
               lo: vec2<f32>, hi: vec2<f32>) -> f32 {
    let inv = frame.shadow.x;
    let seed = fract(52.9829189 * fract(dot(frag, vec2<f32>(0.06711056, 0.00583715))));
    let turn = 6.2831853 * fract(seed + frame.jitter.z * 0.381966);
    let axis = vec2<f32>(cos(turn), sin(turn));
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
    let t = fract(7.0 * seed + frame.jitter.z * 0.414214);
    let a = axis * (inv * size * sqrt(0.14 + 0.86 * t));
    let depth = mix(z, split, size * 0.18);
    let left = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv - a, lo, hi), depth);
    let right = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv + a, lo, hi), depth);
    var outer = 0.5 * (left + right);
    if frame.proj.z > 1.5 {
        let b = across * (inv * size * sqrt(1.0 - 0.86 * t));
        let up = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv + b, lo, hi), depth);
        let down = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv - b, lo, hi), depth);
        outer = 0.5 * outer + 0.25 * (up + down);
    }
    // Compare at the ring's depth on the central ray too. A trunk or
    // shoe can cover it below a much higher branch seen by the search.
    // That near coverage blocks the entire disc, even if the ring is lit.
    let far = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(uv, lo, hi), depth);
    let contact = clamp(1.0 - (far - centre), 0.0, 1.0);
    return mix(centre, contact * outer, 0.86 * smoothstep(0.35, 1.0, size));
}
