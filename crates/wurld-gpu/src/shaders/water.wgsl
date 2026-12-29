struct Water {
    color: vec4<f32>, // rgb, clarity in metres
    waves: vec4<f32>, // height, length, flow x, flow z
}

@group(1) @binding(0) var<uniform> water: Water;
//DEPTH @group(2) @binding(0) var scene_depth: DEPTH_TYPE;
//FINE @group(2) @binding(0) var scene_copy: texture_2d<f32>;
//FINE @group(2) @binding(1) var scene_depth: texture_depth_2d;

struct WaterOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
}

@vertex
fn vs_main(@location(0) position: vec3<f32>) -> WaterOut {
    var out: WaterOut;
    out.world = position;
    out.clip = frame.view_proj * vec4<f32>(position, 1.0);
    return out;
}

// Slope of a sum of travelling waves at a point on the surface. Waves
// shorter than a few pixels (`footprint` metres) are left out; `lost` returns
// how much slope that drops, which the caller turns into roughness.
fn wave_slope(p: vec2<f32>, footprint: f32, lost: ptr<function, f32>) -> vec2<f32> {
    let time = frame.camera.w;
    let height = water.waves.x;
    let base_length = max(water.waves.y, 0.05);
    let q = p - water.waves.zw * time;
    var slope = vec2<f32>(0.0);
    var amplitude = height * 0.5;
    var wavelength = base_length;
    var angle = 0.3;
    var missing = 0.0;
    for (var i = 0; i < 7; i++) {
        let d = vec2<f32>(cos(angle), sin(angle));
        let k = 6.2831853 / wavelength;
        let speed = sqrt(9.81 / k);
        let phase = k * (dot(d, q) - speed * time) + f32(i) * 1.7;
        let keep = smooth01(2.0, 6.0, wavelength / max(footprint, 1e-5));
        slope += d * (amplitude * k * cos(phase) * keep);
        missing += amplitude * k * (1.0 - keep);
        amplitude *= 0.62;
        wavelength *= 0.61;
        angle += 2.39996;
    }
    *lost = missing;
    return slope + ring_slope(p);
}

// Rings spreading from where the water was touched: a short train of waves behind a front
// that slows and fades over a few seconds.
fn ring_slope(p: vec2<f32>) -> vec2<f32> {
    var slope = vec2<f32>(0.0);
    let count = min(frame.light_count.y, 8u);
    for (var i = 0u; i < count; i++) {
        let ring = frame.ripples[i];
        let age = frame.camera.w - ring.z;
        if age <= 0.0 || age > 6.0 {
            continue;
        }
        let away = p - ring.xy;
        let r = length(away);
        let front = 0.25 + 0.75 * age;
        let behind = front - r;
        if behind < -0.2 || behind > 2.2 {
            continue;
        }
        let train = smooth01(-0.2, 0.1, behind) * exp(-behind * 1.4);
        let fade = (1.0 - age / 6.0) / (1.0 + 0.6 * r);
        slope += (away / max(r, 1e-3)) * (ring.w * 0.55 * train * fade * cos(behind * 21.0));
    }
    // Rain: a ring in each cell of a grid, each in its own time.
    let rain = frame.effects.z;
    if rain > 0.0 {
        for (var layer = 0; layer < 2; layer++) {
            let size = select(0.45, 0.31, layer == 1);
            let cell = floor(p / size);
            let h = fract(sin(dot(cell + f32(layer) * 7.3, vec2<f32>(127.1, 311.7))) * 43758.547);
            let h2 = fract(h * 91.7);
            let age = fract(frame.camera.w * (0.9 + 0.5 * h2) + h);
            if h2 > rain {
                continue;
            }
            let away = p - (cell + 0.25 + 0.5 * vec2<f32>(h, fract(h * 17.3))) * size;
            let r = length(away);
            let behind = age * size * 0.48 - r;
            let train = smooth01(-0.015, 0.0, behind) * exp(-behind * 45.0);
            slope += (away / max(r, 1e-3)) * (0.5 * train * (1.0 - age) * cos(behind * 120.0));
        }
    }
    return slope;
}

// The colour of the sky a ray off the water meets, with the cloud layer in it.
fn sky_mirrored(origin: vec3<f32>, r: vec3<f32>) -> vec3<f32> {
    var sky = sky_radiance(r);
    if frame.cloud_field.w > 0.5 && r.y > 0.03 {
        let over = textureSampleLevel(cloud_map, screen_sampler, cloud_map_uv(origin, r), 0.0).g;
        let lit = frame.sun_color.rgb * 1.5 + frame.sh[0].rgb * 1.3;
        sky = mix(sky, lit, over * smooth01(0.03, 0.2, r.y));
    }
    return sky;
}

@fragment
fn fs_main(in: WaterOut) -> @location(0) vec4<f32> {
    let to_camera = frame.camera.xyz - in.world;
    let range = length(to_camera);
    let v = to_camera / range;
    var depth = water.color.a * 2.0;
    var shore = 1.0;
//DEPTH {
//DEPTH     let raw = DEPTH_LOAD;
//DEPTH     let behind = frame.inv_view_proj * vec4<f32>((in.clip.xy * frame.viewport.zw * 2.0 - 1.0) * vec2<f32>(1.0, -1.0), raw, 1.0);
//DEPTH     depth = distance(behind.xyz / behind.w, in.world);
//DEPTH     if raw <= 0.0 { depth = 1e6; }
//DEPTH }
//FINE let uv = in.clip.xy * frame.viewport.zw;
//FINE let raw = textureLoad(scene_depth, vec2<i32>(in.clip.xy), 0);
//FINE // Nothing tests this pass against the depth buffer, so that the buffer can be read.
//FINE if raw > in.clip.z { discard; }
//FINE depth = distance(world_at(uv, max(raw, 1e-7)), in.world);
//FINE shore = smooth01(0.0, 0.04, depth);
    // Waves smaller than a pixel average out to a flat, rougher surface.
    let footprint = length(fwidth(in.world.xz));
    var lost = 0.0;
    let slope = wave_slope(in.world.xz, footprint, &lost);
    var n = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
    if dot(n, v) < 0.0 {
        n = reflect(n, v);
    }
    let nv = max(dot(n, v), 0.0);
    let fresnel = 0.02 + 0.98 * pow(1.0 - nv, 5.0);
    var r = reflect(-v, n);
    r.y = abs(r.y);
    let sun = frame.sun_dir.xyz;
    let lit = sun_shadow(in.world, vec3<f32>(0.0, 1.0, 0.0), in.clip.xy) * cloud_shadow(in.world);
    let roughness = clamp(0.05 + lost * 0.7, 0.05, 0.5);
    var reflected = sky_mirrored(in.world, r);
//FINE // What stands above the water shows in it: follow the mirrored ray across the screen
//FINE // until it passes behind something drawn there.
//FINE {
//FINE     let high = frame.proj.z > 1.5;
//FINE     let steps = i32(select(18.0, 40.0, high));
//FINE     let size = vec2<f32>(textureDimensions(scene_depth));
//FINE     var t = 0.25 + 0.5 * dither(in.clip.xy);
//FINE     var stride = select(0.55, 0.3, high);
//FINE     var last = 0.0;
//FINE     var found = vec3<f32>(0.0, 0.0, -1.0);
//FINE     for (var i = 0; i < steps; i++) {
//FINE         let clip = frame.view_proj * vec4<f32>(in.world + r * t, 1.0);
//FINE         if clip.w <= 0.0 { break; }
//FINE         let at = clip.xy / clip.w * vec2<f32>(0.5, -0.5) + 0.5;
//FINE         if at.x < 0.0 || at.y < 0.0 || at.x > 1.0 || at.y > 1.0 { break; }
//FINE         let there = textureLoad(scene_depth, vec2<i32>(min(at * size, size - 1.0)), 0);
//FINE         let ray_depth = clip.w;
//FINE         if there > 0.0 {
//FINE             let gap = ray_depth - view_depth(there);
//FINE             // Behind a surface, and not so far behind that it only passed something nearer.
//FINE             if gap > 0.0 && gap < max(2.5 * stride, 0.12 * ray_depth) {
//FINE                 found = vec3<f32>(at, t);
//FINE                 break;
//FINE             }
//FINE         }
//FINE         last = t;
//FINE         t += stride;
//FINE         stride *= select(1.3, 1.14, high);
//FINE     }
//FINE     if found.z > 0.0 {
//FINE         // Halve the last step a few times to land on the surface.
//FINE         var lo = last;
//FINE         var hi = found.z;
//FINE         for (var k = 0; k < 4; k++) {
//FINE             let mid = 0.5 * (lo + hi);
//FINE             let clip = frame.view_proj * vec4<f32>(in.world + r * mid, 1.0);
//FINE             let at = clip.xy / clip.w * vec2<f32>(0.5, -0.5) + 0.5;
//FINE             let there = textureLoad(scene_depth, vec2<i32>(clamp(at * size, vec2<f32>(0.0), size - 1.0)), 0);
//FINE             if there > 0.0 && clip.w > view_depth(there) {
//FINE                 hi = mid;
//FINE                 found = vec3<f32>(at, mid);
//FINE             } else {
//FINE                 lo = mid;
//FINE             }
//FINE         }
//FINE         let edge = min(min(found.x, 1.0 - found.x), min(found.y, 1.0 - found.y));
//FINE         let seen = textureSampleLevel(scene_copy, screen_sampler, found.xy, 0.0).rgb;
//FINE         reflected = mix(reflected, seen, smooth01(0.0, 0.06, edge));
//FINE     }
//FINE }
    // The sun's glitter: every small wave counts, even those finer than a pixel, which is
    // what makes it sparkle; the temporal pass keeps it from boiling.
    var none = 0.0;
    let fine_slope = wave_slope(in.world.xz, 0.0, &none);
    let glint_n = normalize(vec3<f32>(-fine_slope.x, 1.0, -fine_slope.y));
    let glint = mix(roughness, 0.19, frame.effects.x);
    reflected += frame.sun_color.rgb * lit * PI * ggx_specular(mix(n, glint_n, frame.effects.x), v, sun, glint, vec3<f32>(0.02)) / max(fresnel, 0.02);

    // Light scattered back out of the water body.
    let body = water.color.rgb * (frame.sun_color.rgb * max(sun.y, 0.0) * mix(0.35, 1.0, lit) + sky_irradiance(vec3<f32>(0.0, 1.0, 0.0))) * 0.6;
    // Half of the bed is hidden at `clarity` metres.
    var hidden = 1.0 - exp2(-depth / max(water.color.a, 0.01));
    var below = body * hidden;
    var alpha = 1.0 - (1.0 - fresnel) * (1.0 - hidden);
//FINE // The bed, seen where the waves bend the eye's ray to.
//FINE {
//FINE     let bend = frame.view_proj * vec4<f32>(in.world - vec3<f32>(slope.x, 0.0, slope.y) * min(depth, 1.5) * 0.35, 1.0);
//FINE     var at = bend.xy / bend.w * vec2<f32>(0.5, -0.5) + 0.5;
//FINE     let size = vec2<f32>(textureDimensions(scene_depth));
//FINE     var there = textureLoad(scene_depth, vec2<i32>(clamp(at * size, vec2<f32>(0.0), size - 1.0)), 0);
//FINE     // Not something in front of the water, such as a rock that breaks the surface.
//FINE     if there > in.clip.z || at.x < 0.0 || at.y < 0.0 || at.x > 1.0 || at.y > 1.0 {
//FINE         at = uv;
//FINE         there = raw;
//FINE     }
//FINE     let through = distance(world_at(at, max(there, 1e-7)), in.world);
//FINE     hidden = 1.0 - exp2(-through / max(water.color.a, 0.01));
//FINE     let bed = textureSampleLevel(scene_copy, screen_sampler, at, 0.0).rgb;
//FINE     // Water takes its colour out of what is seen through it.
//FINE     let tint = mix(vec3<f32>(1.0), water.color.rgb / max(max(water.color.r, water.color.g), max(water.color.b, 0.05)), hidden);
//FINE     below = bed * tint * (1.0 - hidden) + body * hidden;
//FINE     alpha = shore;
//FINE }
    let color = mix(below, reflected, fresnel);
    let fog = fog_amount(in.world);
    // Premultiplied alpha.
    return vec4<f32>(mix(color, frame.fog_color.rgb, fog) * alpha, alpha);
}
