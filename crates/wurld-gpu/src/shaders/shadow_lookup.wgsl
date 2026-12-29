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

fn local_lights(world: vec3<f32>, n: vec3<f32>, v: vec3<f32>, albedo: vec3<f32>, roughness: f32, f0: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    let count = min(frame.light_count.x, 8u);
    for (var i = 0u; i < count; i++) {
        let light = frame.lights[i];
        let to = light.position.xyz - world;
        let d2 = max(dot(to, to), light.position.w * light.position.w + 1e-4);
        let l = normalize(to);
        var power = light.color.rgb / d2;
        if light.color.w > 0.5 {
            let c = dot(-l, light.direction.xyz);
            power *= smooth01(light.direction.w, light.cone.x, c);
        }
        let nl = max(dot(n, l), 0.0);
        sum += power * (albedo * nl + PI * ggx_specular(n, v, l, roughness, f0));
    }
    return sum;
}
