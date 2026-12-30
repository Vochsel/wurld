// Only the temporal paths have a copy of the lit scene. WebGL reads the same
// reversed depth from the motion target (renderer::packed_depth).
@group(2) @binding(0) var scene_copy: texture_2d<f32>;
@group(2) @binding(1) var scene_depth: texture_depth_2d;
@group(2) @binding(2) var reflection: texture_2d<f32>;

fn water_depth(pixel: vec2<i32>) -> f32 {
    return textureLoad(scene_depth, pixel, 0);
}

// Project once, march in homogeneous screen coordinates. z is positive eye depth.
fn water_ray(ray: vec4<f32>) -> vec3<f32> {
    let clip = frame.view_proj * ray;
    return vec3<f32>(clip.xy * vec2<f32>(0.5, -0.5) + 0.5 * clip.w, clip.w);
}

fn water_edge(uv: vec2<f32>) -> f32 {
    let d = min(uv, 1.0 - uv);
    return min(d.x, d.y);
}

// March from just clear of the surface, take larger steps in the distance
// and halve the first plausible crossing. The finite thickness test rejects
// a ray that went behind a much nearer object, e.g. a reed on the bank.
fn screen_reflection(in: WaterOut, r: vec3<f32>, roughness: f32) -> vec4<f32> {
    let high = frame.proj.z > 1.5;
    let size = frame.viewport.xy;
    let start = vec3<f32>(in.clip.xy * frame.viewport.zw, 1.0) * view_depth(in.clip.z);
    let dir = water_ray(vec4<f32>(r, 0.0));
    let pixel = start.z / frame.proj.y;
    let coarse = smooth01(0.18, 0.42, roughness);
    let steps = select(18, 32, high) - i32(6.0 * coarse);
    let growth = select(1.37, 1.195, high) + 0.15 * coarse;
    var stride = clamp(14.0 * pixel, 0.11, 0.9) * select(1.0, 0.65, high);
    var t = stride * (0.65 + 0.65 * dither(in.clip.xy));
    var lo = 0.0;
    for (var i = 0; i < steps; i++) {
        let q = start + t * dir;
        let uv = q.xy / max(q.z, 1e-6);
        if q.z <= frame.proj.x || water_edge(uv) <= 0.0 { break; }
        let there = water_depth(vec2<i32>(uv * size));
        // Reversed infinite projection: compare before doing a reciprocal.
        if there * q.z > frame.proj.x {
            let gap = q.z - view_depth(there);
            let thickness = min(0.09 * q.z, 1.6 * stride + 0.12);
            if gap < thickness {
                var hi = t;
                var hit = uv;
                var error = gap;
                for (var k = 0; k < 4; k++) {
                    let mid = 0.5 * (lo + hi);
                    let probe = start + dir * mid;
                    let at = probe.xy / probe.z;
                    let z = water_depth(vec2<i32>(at * size));
                    if z * probe.z > frame.proj.x {
                        hi = mid;
                        hit = at;
                        error = probe.z - view_depth(z);
                    } else {
                        lo = mid;
                    }
                }
                let edge = smooth01(0.0, 0.045, water_edge(hit));
                let confidence = 1.0 - smooth01(thickness * 0.42, thickness, error);
                let seen = textureSampleLevel(scene_copy, screen_sampler, hit, 0.0).rgb;
                return vec4<f32>(seen, 1.0) * (edge * confidence);
            }
        }
        lo = t;
        t += stride;
        stride *= growth;
    }
    return vec4<f32>(0.0);
}

// Small pebbles in silty river beds. The closest of the four surrounding
// lattice sites determines shape, shade and mineral colour. Offset the
// centre by at most 0.27 cells to keep edges inside this neighbourhood.
fn gravel_tint(p: vec2<f32>, footprint: f32) -> vec3<f32> {
    let q = p * 16.0;
    let cell = vec2<i32>(floor(q));
    var d2 = 1.0;
    var local = vec2<f32>(0.0);
    var seed = 0.0;
    for (var i = 0; i < 4; i++) {
        let j = vec2<i32>(i % 2, i / 2);
        let k = cell + j;
        let hash = mix32((bitcast<u32>(k.x) * 0x85ebca6bu) ^ (bitcast<u32>(k.y) * 0xc2b2ae35u));
        let bits = vec2<f32>(f32(hash & 255u), f32((hash >> 8u) & 255u));
        let delta = fract(q) - vec2<f32>(j) - (bits / 255.0 - 0.5) * 0.54;
        let d = dot(delta, delta);
        if d < d2 {
            d2 = d;
            local = delta;
            seed = unit_f32(hash);
        }
    }
    let edge = sqrt(d2) - (0.11 + 0.23 * seed);
    let width = 0.02 + 10.0 * footprint;
    let stone = 1.0 - smoothstep(-width, width, edge);
    let contact = 1.0 - smoothstep(0.04 - width, 0.12 + width, edge);
    let light = clamp(0.87 + dot(local, frame.sun_dir.xz) * 1.9, 0.35, 1.6);
    let tint = mix(vec3<f32>(0.55, 0.63, 0.74), vec3<f32>(1.85, 1.64, 1.27), seed * seed);
    return mix(vec3<f32>(1.0 - 0.51 * contact), tint * light, stone);
}

// Project the refracted path to an estimate of the bed, then measure the
// optical path to the point actually drawn. Reject a foreground silhouette
// or a bank above the water, and soften the offset at the screen edge.
fn refract_bed(in: WaterOut, v: vec3<f32>, n: vec3<f32>, depth: f32, body: vec3<f32>, footprint: f32) -> vec3<f32> {
    let uv = in.clip.xy * frame.viewport.zw;
    let clarity = max(water.color.a, 0.01);
    let eta = 1.0 / 1.333;
    let ray = refract(-v, n, eta);
    let length_guess = min(depth * abs(v.y) / max(0.1, -ray.y), 3.0 * clarity);
    let probe = water_ray(vec4<f32>(in.world + length_guess * ray, 1.0));
    let bent = probe.xy / max(probe.z, 1e-6);
    let offset = (bent - uv) * smooth01(0.0, 0.035, water_edge(bent));
    // Keep silhouettes stable when a grazing ray would otherwise jump across the screen.
    var at = uv + offset * min(1.0, 0.085 / max(length(offset), 1e-5));
    let raw = water_depth(vec2<i32>(at * frame.viewport.xy));
    let point = world_at(at, max(raw, 1e-7));
    var through = distance(point, in.world);
    let submerged = raw > 0.0 && raw <= in.clip.z && point.y < in.world.y;
    if !submerged {
        at = uv;
        through = depth;
    }
    // Same per-channel extinction as the path tracer, in units of half visibility.
    let tint = water.color.rgb;
    let pass_color = clamp(tint / max(max(tint.r, tint.g), max(tint.b, 1e-4)), vec3<f32>(0.05), vec3<f32>(1.0));
    let transmit = exp2(-(1.6 - pass_color) * (through / clarity));
    var bed = textureSampleLevel(scene_copy, screen_sampler, at, 0.0).rgb;
    // Keep the stones under the moving refraction, off exposed boulders
    // and out of deep water. Unresolved gravel returns to the bed colour.
    if submerged && in.speed > 0.0 && footprint < 0.036 && through < 2.0 * clarity {
        let silt = smoothstep(0.012, 0.072, in.world.y - point.y)
            * (1.0 - smoothstep(0.008, 0.036, footprint)) * (1.0 - smoothstep(1.0, 2.0, through / clarity));
        bed *= mix(vec3<f32>(1.0), gravel_tint(point.xz, footprint), silt);
    }
    return mix(body, bed, transmit);
}

// Project the *direction* from the mirrored eye. On flat water this matches the
// surface sample exactly. The wave slope displaces it, even off the main screen.
// The target stores premultiplied coverage. In holes, across different reaches
// of a river and along the border, blend in the screen ray's coverage.
// Only coverage left over from both needs the sky.
fn reflect_scene(in: WaterOut, r: vec3<f32>, roughness: f32) -> vec4<f32> {
    var local = vec4<f32>(0.0);
    if frame.mirror.y > 0.0 {
        let q = frame.reflected_view_proj * vec4<f32>(r, 0.0);
        let uv = q.xy / max(q.w, 1e-6) * vec2<f32>(0.5, -0.5) + 0.5;
        let weight = frame.mirror.y * smooth01(0.0, 0.06, water_edge(uv))
            * (1.0 - smooth01(0.07, 0.52, abs(in.world.y - frame.mirror.x)));
        if weight > 0.0 && q.w > 0.0 {
            local = textureSampleLevel(reflection, screen_sampler, uv, 0.0) * weight;
            if local.a >= 0.999 { return vec4<f32>(local.rgb, 1.0); }
        }
    }
    return local + (1.0 - local.a) * screen_reflection(in, r, roughness);
}
