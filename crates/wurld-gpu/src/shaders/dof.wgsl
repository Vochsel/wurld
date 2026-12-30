// A thin lens. Keep the sign of the circle of confusion so the foreground
// and the distance can be filtered separately. The radius is in render pixels.
@group(1) @binding(0) var source: texture_2d<f32>;
@group(1) @binding(1) var scene_depth: texture_depth_2d;

fn blur_at(uv: vec2<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(scene_depth));
    let raw = textureLoad(scene_depth, vec2<i32>(clamp(uv, vec2<f32>(0.0), vec2<f32>(0.9999)) * size), 0);
    let radius = (1.0 - frame.lens.x * raw / frame.proj.x) * frame.lens.y;
    return clamp(radius, -frame.lens.z, frame.lens.z);
}

@fragment
fn fs_dof(in: ScreenOut) -> @location(0) vec4<f32> {
    let signed_radius = blur_at(in.uv);
    let here = abs(signed_radius);
    let centre = textureSampleLevel(source, screen_sampler, in.uv, 0.0).rgb;
    if here <= 0.5 {
        return vec4<f32>(centre, signed_radius);
    }

    // Sample the local disc. At ordinary apertures the maximum allowed
    // disc may be many times wider. Sampling that loses nearly every tap.
    let pixel = 1.0 / vec2<f32>(textureDimensions(source));
    let high = frame.proj.z > 1.5;
    let count = select(select(8, 16, high), select(16, 40, high), here > 2.5);
    // This runs *after* temporal resolve. Use a spatial rotation that
    // stays put when accumulating a still, then step by the golden angle.
    let angle = 6.2831853 * fract(0.754877666 * in.clip.x + 0.569840296 * in.clip.y);
    var dir = vec2<f32>(cos(angle), sin(angle));
    var sum = centre;
    var weight = 1.0;
    for (var i = 0; i < count; i++) {
        let radius = here * sqrt((f32(i) + 0.5) / f32(count));
        let uv = in.uv + dir * radius * pixel;
        dir = -0.73736888 * dir + 0.67549029 * vec2<f32>(-dir.y, dir.x);
        let theirs = blur_at(uv);
        // A sharp club, leaf or blade must not bleed over a soft backdrop.
        let same_side = select(-theirs, theirs, signed_radius > 0.0);
        let w = clamp(same_side - radius + 0.85, 0.0, 1.0);
        sum += textureSampleLevel(source, screen_sampler, uv, 0.0).rgb * w;
        weight += w;
    }
    return vec4<f32>(mix(centre, sum / weight, smoothstep(0.5, 1.4, here)), signed_radius);
}
