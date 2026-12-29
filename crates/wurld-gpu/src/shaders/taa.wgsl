// The temporal pass. Every frame is drawn a fraction of a pixel aside; this averages it
// with the frames before, found again through each pixel's motion. While something moves,
// the history is held to the colours around the pixel now, so nothing trails. When nothing
// moves, frames are simply averaged, and the picture settles into a clean still.

@group(1) @binding(0) var current: texture_2d<f32>;
@group(1) @binding(1) var history: texture_2d<f32>;
@group(1) @binding(2) var motion: texture_2d<f32>;
@group(1) @binding(3) var scene_depth: texture_depth_2d;

// Bright pixels count for less, so a glint does not flicker through the average.
fn weigh(c: vec3<f32>) -> vec3<f32> {
    return c / (1.0 + max(c.r, max(c.g, c.b)));
}

fn unweigh(c: vec3<f32>) -> vec3<f32> {
    return c / max(1.0 - max(c.r, max(c.g, c.b)), 1e-4);
}

@fragment
fn fs_taa(in: ScreenOut) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.clip.xy);
    let size = vec2<i32>(textureDimensions(current));
    let now = max(textureLoad(current, at, 0).rgb, vec3<f32>(0.0));
    let frames = frame.jitter.w;
    if frames >= 1.0 {
        // Nothing moved: one more sample of the same picture.
        let before = textureLoad(history, at, 0).rgb;
        return vec4<f32>(mix(before, now, 1.0 / (frames + 1.0)), 1.0);
    }
    // The motion of whatever is nearest in the neighbourhood, so edges carry their own.
    var nearest = vec3<f32>(0.0, 0.0, -1.0);
    var low = weigh(now);
    var high = low;
    var mean = low;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(at + vec2<i32>(x, y), vec2<i32>(0), size - 1);
            let raw = textureLoad(scene_depth, q, 0);
            if raw > nearest.z {
                nearest = vec3<f32>(vec2<f32>(q), raw);
            }
            if x != 0 || y != 0 {
                let c = weigh(max(textureLoad(current, q, 0).rgb, vec3<f32>(0.0)));
                low = min(low, c);
                high = max(high, c);
                mean += c;
            }
        }
    }
    var shift = textureLoad(motion, vec2<i32>(nearest.xy), 0).xy;
    if textureLoad(motion, vec2<i32>(nearest.xy), 0).w < 0.5 {
        // Nothing wrote its motion here (sky, strands, water): only the camera moved.
        let uv = (nearest.xy + 0.5) / vec2<f32>(size);
        let world = world_at(uv, max(nearest.z, 1e-7));
        let was = frame.prev_view_proj * vec4<f32>(world, 1.0);
        let plain = (uv * 2.0 - 1.0) * vec2<f32>(1.0, -1.0) - frame.jitter.xy;
        shift = (plain - was.xy / was.w) * vec2<f32>(0.5, -0.5);
    }
    let back = in.uv - shift;
    if frame.jitter.z < 0.5 || back.x < 0.0 || back.y < 0.0 || back.x > 1.0 || back.y > 1.0 {
        return vec4<f32>(now, 1.0);
    }
    var before = weigh(max(textureSampleLevel(history, screen_sampler, back, 0.0).rgb, vec3<f32>(0.0)));
    // Soften the box towards the mean a little: a hard box flickers on thin things.
    mean /= 9.0;
    let spread = (high - low) * 0.08;
    before = clamp(before, low - spread, high + spread);
    // Fast motion trusts the new frame more.
    let speed = length(shift * vec2<f32>(size));
    let share = mix(0.08, 0.25, clamp(speed / 24.0, 0.0, 1.0));
    return vec4<f32>(unweigh(mix(before, weigh(now), share)), 1.0);
}
