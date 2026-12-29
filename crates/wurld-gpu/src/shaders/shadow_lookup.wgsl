@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;

// Fraction of sunlight reaching a point: 0 in shadow, 1 lit.
fn sun_shadow(world: vec3<f32>, n: vec3<f32>, frag: vec2<f32>) -> f32 {
    if frame.sun_color.w < 0.5 {
        return 1.0;
    }
    let depth = dot(world - frame.camera.xyz, frame.forward.xyz);
    var c = 0;
    if depth > frame.cascade_far.x { c = 1; }
    if depth > frame.cascade_far.y { c = 2; }
    if depth > frame.cascade_far.z { c = 3; }
    let count = i32(frame.shadow.y);
    if c >= count {
        return 1.0;
    }
    let texel = frame.cascade_texel[c];
    let nl = clamp(dot(n, frame.sun_dir.xyz), 0.0, 1.0);
    let p = world + n * texel * (2.5 - 1.5 * nl) + frame.sun_dir.xyz * texel;
    let clip = frame.cascade_vp[c] * vec4<f32>(p, 1.0);
    let uv = clip.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || clip.z > 1.0 {
        return 1.0;
    }
    // The cascades share one atlas, two by two.
    let origin = vec2<f32>(f32(c % 2), f32(c / 2)) * 0.5;
    let inv = frame.shadow.x;
    let lo = origin + inv * 1.5;
    let hi = origin + 0.5 - inv * 1.5;
    let centre = origin + uv * 0.5;
    let angle = dither(frag) * 6.2831853;
    let rot = vec2<f32>(cos(angle), sin(angle)) * inv * 1.6;
    var sum = 0.0;
    sum += textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(centre + rot, lo, hi), clip.z);
    sum += textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(centre - rot, lo, hi), clip.z);
    sum += textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(centre + vec2<f32>(-rot.y, rot.x), lo, hi), clip.z);
    sum += textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(centre - vec2<f32>(-rot.y, rot.x), lo, hi), clip.z);
    var lit = sum * 0.25;
    // Fade out at the end of the last cascade.
    let end = frame.cascade_far[count - 1];
    lit = mix(lit, 1.0, smooth01(end * 0.85, end, depth));
    return lit;
}

// The same from one tap, for marching through air.
fn sun_shadow_one(world: vec3<f32>) -> f32 {
    let depth = dot(world - frame.camera.xyz, frame.forward.xyz);
    var c = 0;
    if depth > frame.cascade_far.x { c = 1; }
    if depth > frame.cascade_far.y { c = 2; }
    if depth > frame.cascade_far.z { c = 3; }
    if c >= i32(frame.shadow.y) {
        return 1.0;
    }
    let clip = frame.cascade_vp[c] * vec4<f32>(world + frame.sun_dir.xyz * frame.cascade_texel[c], 1.0);
    let uv = clip.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || clip.z > 1.0 {
        return 1.0;
    }
    let origin = vec2<f32>(f32(c % 2), f32(c / 2)) * 0.5;
    return textureSampleCompareLevel(shadow_map, shadow_sampler, origin + uv * 0.5, clip.z);
}
