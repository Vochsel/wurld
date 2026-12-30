// Separate nearby blockers (a foot on the ground) from distant ones (the
// crown above it) with two comparisons on the same ray. The difference is
// exactly the coverage of the near layer, even with bilinear filtering.
// This works with a comparison sampler alone, including on WebGL2.
fn shadow_disc(uv: vec2<f32>, z: f32, section: f32, radius: f32, frag: vec2<f32>,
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
    // At larger radii only blockers farther from the receiver can
    // contribute. Stagger the threshold over the disc to avoid a hard
    // change of softness partway down the shadow of a post.
    let t = fract(7.0 * seed + frame.jitter.z * 0.414214);
    let split = mix(z, section, 0.60 + radius * t);
    let far = textureSampleCompareLevel(shadow_map, shadow_sampler, centre, split);
    let contact = 1.0 - (far - full);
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
