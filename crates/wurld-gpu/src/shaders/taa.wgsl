// History keeps linear radiance in RGB and the square root of this frame's reversed
// depth in alpha. Negative depth marks a moving actor, so the next frame
// can reject its trail even when the camera and the background are still.

@group(1) @binding(0) var current: texture_2d<f32>;
@group(1) @binding(1) var history: texture_2d<f32>;
@group(1) @binding(2) var motion: texture_2d<f32>;
@group(1) @binding(3) var scene_depth: texture_depth_2d;

// Compress glints before accumulating moments. YCoCg separates brightness changes
// from colour changes, especially on leaves silhouetted against a bright sky.
fn weigh(c: vec3<f32>) -> vec3<f32> {
    let rb = (c.r + c.b) * 0.5;
    return vec3<f32>(c.g + rb, c.r - c.b, c.g - rb) * (0.5 / (1.0 + max(c.r, max(c.g, c.b))));
}

fn unweigh(c: vec3<f32>) -> vec3<f32> {
    let rb = c.x - c.z;
    let rgb = max(vec3<f32>(rb + c.y, c.x + c.z, rb - c.y), vec3<f32>(0.0));
    return rgb / max(1.0 - max(rgb.r, max(rgb.g, rgb.b)), 1e-4);
}

// Five bilinear taps approximate a Catmull-Rom reconstruction. Combine the two
// inner weights per axis, omit the four tiny corner products, then restore unit
// gain. Keep the centre tap's depth free from the negative lobes.
fn history_at(uv: vec2<f32>, size: vec2<f32>) -> vec4<f32> {
    let p = uv * size - 0.5;
    let f = fract(p);
    let outer = 0.5 * f * (1.0 - f);
    let inner = 1.0 + outer;
    let base = floor(p) + 0.5;
    let mid = (base + (f + outer * (3.0 * f - 1.0)) / inner) / size;
    let a = (base - 1.0) / size;
    let b = (base + 2.0) / size;
    let centre = textureSampleLevel(history, screen_sampler, mid, 0.0);
    let x = mix(textureSampleLevel(history, screen_sampler, vec2<f32>(a.x, mid.y), 0.0).rgb,
                textureSampleLevel(history, screen_sampler, vec2<f32>(b.x, mid.y), 0.0).rgb, f.x);
    let y = mix(textureSampleLevel(history, screen_sampler, vec2<f32>(mid.x, a.y), 0.0).rgb,
                textureSampleLevel(history, screen_sampler, vec2<f32>(mid.x, b.y), 0.0).rgb, f.y);
    let lobes = outer * inner.yx / (1.0 - outer.x * outer.y);
    let detail = (centre.rgb - x) * lobes.x + (centre.rgb - y) * lobes.y;
    return vec4<f32>(max(centre.rgb + detail, vec3<f32>(0.0)), centre.a);
}

@fragment
fn fs_taa(in: ScreenOut) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.clip.xy);
    let size = vec2<i32>(textureDimensions(current));
    let extent = vec2<f32>(size);
    let now = max(textureLoad(current, at, 0).rgb, vec3<f32>(0.0));
    let raw = textureLoad(scene_depth, at, 0);
    let depth = sqrt(raw);
    let frames = frame.jitter.w;
    if frames >= 1.0 {
        // Nothing moved: one more sample of the same picture.
        let before = textureLoad(history, at, 0).rgb;
        return vec4<f32>(mix(before, now, 1.0 / (frames + 1.0)), depth);
    }
    if frame.jitter.z < 0.5 {
        return vec4<f32>(now, depth);
    }
    // Follow this surface's own velocity. Homogeneous coordinates also reproject
    // sky directions (raw = 0), without an arbitrary far plane or a divide by zero.
    let ndc = (in.uv * 2.0 - 1.0) * vec2<f32>(1.0, -1.0);
    let world = frame.inv_view_proj * vec4<f32>(ndc, raw, 1.0);
    let was = frame.prev_view_proj * world;
    if was.w <= 0.0 {
        return vec4<f32>(now, depth);
    }
    let camera_shift = (ndc - frame.jitter.xy - was.xy / was.w) * vec2<f32>(0.5, -0.5);
    let velocity = textureLoad(motion, at, 0);
    let shift = select(camera_shift, velocity.xy, velocity.w >= 0.5);
    let relative = (shift - camera_shift) * extent;
    let actor = velocity.z < 0.0;
    let tagged_depth = select(depth, -depth, actor && dot(relative, relative) > 1.0);
    let back = in.uv - shift;
    if !(all(back >= vec2<f32>(0.0)) && all(back <= vec2<f32>(1.0))) {
        return vec4<f32>(now, tagged_depth);
    }
    let speed = length(shift * extent);
    var old: vec4<f32>;
    if speed < 0.01 {
        old = textureLoad(history, at, 0);
    } else {
        old = history_at(back, extent);
    }
    // A different depth here means newly visible geometry or a mixed footprint
    // across an edge. Leave room for slopes, wind and half-float quantisation.
    let expected = sqrt(max(was.z / was.w, 0.0));
    let prior = abs(old.a);
    let error = abs(prior - expected) / max(max(prior, expected), 1e-5);
    let mismatch = smoothstep(0.035, 0.22, error);
    let moving = speed / (speed + 3.0);
    let centre = weigh(now);
    var mean = centre;
    var second = centre * centre;
    let jitter = frame.jitter.xy * vec2<f32>(0.5, -0.5) * extent;
    var fresh = centre;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            if x != 0 || y != 0 {
                let offset = vec2<i32>(x, y);
                let q = clamp(at + offset, vec2<i32>(0), size - 1);
                let c = weigh(max(textureLoad(current, q, 0).rgb, vec3<f32>(0.0)));
                mean += c;
                second += c * c;
                // Backfill disocclusions at the unjittered pixel centre.
                let tent = max(1.0 - abs(vec2<f32>(offset) - jitter), vec2<f32>(0.0));
                fresh += (c - centre) * (tent.x * tent.y);
            }
        }
    }
    // Clip along the line towards the neighbourhood mean. This avoids selecting
    // unrelated channel extrema from a lone bright glint and adjacent dark leaves.
    mean /= 9.0;
    let sigma = sqrt(max(second / 9.0 - mean * mean, vec3<f32>(0.0)));
    let radius = sigma * (1.55 - 0.42 * moving - 0.28 * mismatch) + 0.001;
    let delta = weigh(old.rgb) - mean;
    let units = abs(delta) / radius;
    let before = mean + delta / max(1.0, max(units.x, max(units.y, units.z)));
    // Gentle rejection while subpixel coverage flickers in place, fast rejection
    // when the camera uncovers a new surface behind a moving silhouette.
    // A club can uncover another actor surface at almost the same
    // depth. Keep quiet regions of fabric stable as the pose slows.
    var reject = mismatch * mix(0.18, 0.96, smoothstep(0.15, 2.0, speed));
    if old.a < 0.0 {
        let different = smoothstep(0.025, 0.105, length(delta));
        reject = max(reject, 0.96 * select(1.0, different, actor));
    }
    let share = mix(0.08 + 0.16 * moving, 1.0, reject);
    let sample_now = mix(centre, fresh, 0.72 * reject);
    return vec4<f32>(unweigh(mix(before, sample_now, share)), tagged_depth);
}
