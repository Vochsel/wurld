struct Water {
    color: vec4<f32>, // rgb, clarity in metres
    waves: vec4<f32>, // height, length, uniform flow x, flow z
}

@group(1) @binding(0) var<uniform> water: Water;
//DEPTH @group(2) @binding(0) var scene_depth: DEPTH_TYPE;

struct WaterOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) current: vec4<f32>, // metres across and downstream, tangent
    @location(2) speed: f32,
    @location(3) slope: vec2<f32>,
}

@vertex
fn vs_main(@location(0) position: vec3<f32>, @location(1) stream: vec4<f32>, @location(2) slope: vec2<f32>) -> WaterOut {
    var out: WaterOut;
    out.world = position;
    out.slope = slope;
    out.clip = frame.view_proj * vec4<f32>(position, 1.0);
    let speed = length(stream.zw);
    out.speed = speed;
    if speed > 1e-4 {
        // Offset in metres *before* interpolation, with constant speed even on a bend.
        out.current = vec4<f32>(stream.x, stream.y - frame.camera.w * speed, stream.zw / speed);
    } else {
        let flow = water.waves.zw;
        out.speed = length(flow);
        let heading = select(frame.wind.xy, flow, dot(flow, flow) > 1e-8);
        let along = heading * inverseSqrt(max(dot(heading, heading), 1e-8));
        let q = position.xz - flow * frame.camera.w;
        out.current = vec4<f32>(dot(q, vec2<f32>(-along.y, along.x)), dot(q, along), along);
    }
    return out;
}

// Propagation relative to the current, relative wavenumber, relative slope.
// Spread the energy across directions, with a shorter capillary tail.
const SPECTRUM = array<vec4<f32>, 8>(
    vec4<f32>( 0.169,  0.986,  1.00, 0.79),
    vec4<f32>(-0.791,  0.612,  1.41, 0.68),
    vec4<f32>( 0.665,  0.747,  2.12, 0.56),
    vec4<f32>(-0.938, -0.347,  3.34, 0.47),
    vec4<f32>( 0.973, -0.231,  5.17, 0.39),
    vec4<f32>(-0.423, -0.906,  7.82, 0.32),
    vec4<f32>( 0.733, -0.680, 11.63, 0.26),
    vec4<f32>(-0.354,  0.935, 17.93, 0.21),
);

struct Wave {
    slope: vec2<f32>,
    variance: f32,
}

// Height derivatives of a dispersive wave packet. Project the pixel onto each
// wave direction separately: a long footprint downriver can still resolve a
// crest across it. Unresolved slope variance feeds the specular lobe once.
fn wave_slope(current: vec4<f32>, dx: vec2<f32>, dy: vec2<f32>, speed: f32) -> Wave {
    let wavelength = max(water.waves.y, 0.05);
    let q = current.xy / wavelength;
    let time = frame.camera.w;
    // Two slow travelling modulations break up coherent rows of highlights.
    let swell = sin(dot(q, vec2<f32>(0.93, 0.37)) + 0.41 * time + 1.2 * sin(q.y * 0.55));
    let drift = sin(dot(q, vec2<f32>(-0.48, 0.83)) - 0.28 * time + swell);
    let gradient = PI * water.waves.x / wavelength * (0.90 + 0.24 * swell + 0.12 * drift);
    var slope = vec2<f32>(0.0);
    var variance = 0.0;
    // Small, irregular crests ride the current. The two independent noise
    // channels of the grain tile are area filtered as the channel recedes.
    // Sample in stream coordinates so eddies travel round bends and their
    // longitudinal spacing does not grow with elapsed time.
    let run = smooth01(0.025, 0.42, speed);
    if run > 0.0 {
        let scale = vec2<f32>(0.029, 0.056) / wavelength;
        let eddy = current.xy * scale + vec2<f32>(swell, drift) * 0.014;
        let ripple = textureSampleGrad(grain_map, grain_sampler, eddy, dx * scale, dy * scale).ba - 0.5;
        let energy = gradient * run * 6.0;
        slope += ripple * energy;
        let footprint = max(length(dx * scale), length(dy * scale)) * 256.0;
        variance += energy * energy * (1.0 / 12.0) * smooth01(0.5, 2.5, footprint);
    }
    for (var i = 0; i < 8; i++) {
        let band = SPECTRUM[i];
        let d = band.xy;
        let freq = band.z / wavelength;
        let cover = max(abs(dot(d, dx)), abs(dot(d, dy))) * freq;
        let keep = 1.0 - smooth01(0.12, 0.55, cover);
        let amplitude = gradient * band.w;
        variance += 0.5 * amplitude * amplitude * (1.0 - keep * keep);
        if keep > 0.0 {
            let k = (2.0 * PI) * freq;
            let omega = sqrt(k * (9.81 + 0.000074 * k * k));
            let warp = dot(d, vec2<f32>(swell, drift)) * (1.4 + 0.39 * band.z);
            let phase = (2.0 * PI) * band.z * dot(q, d) - omega * time + warp + f32(i) * 1.7;
            slope += d * (amplitude * keep * cos(phase));
        }
    }
    let tangent = current.zw * inverseSqrt(max(dot(current.zw, current.zw), 1e-6));
    let across = vec2<f32>(-tangent.y, tangent.x);
    return Wave(across * slope.x + tangent * slope.y, variance);
}

// Exact unpolarised Fresnel for air to fresh water. With a low camera,
// even a few degrees change in incidence reveals the riverbed.
fn water_fresnel(cos_i: f32) -> f32 {
    let eta = 1.0 / 1.333;
    let cos_t = sqrt(1.0 - eta * eta * (1.0 - cos_i * cos_i));
    let a = eta * vec2<f32>(cos_i, cos_t);
    let b = vec2<f32>(cos_t, cos_i);
    let r = (a - b) / (a + b);
    return 0.5 * dot(r, r);
}

// Rain and interactive taps share the same band limit. The drop hash changes
// with the cycle, and each ring dies within its own cell instead of being cut off.
fn ring_slope(p: vec2<f32>, footprint: f32) -> vec2<f32> {
    var slope = vec2<f32>(0.0);
    let count = min(frame.light_count.y, 8u);
    for (var i = 0u; i < count; i++) {
        let ring = frame.ripples[i];
        let age = frame.camera.w - ring.z;
        if age <= 0.0 || age > 6.0 { continue; }
        let away = p - ring.xy;
        let r = length(away);
        let behind = 0.83 * age - r;
        if behind < -0.10 || behind > 1.6 { continue; }
        let train = smooth01(-0.10, 0.06, behind) * exp(-behind * 2.1);
        let fade = smooth01(0.0, 0.15, age) * (1.0 - age / 6.0) / (1.0 + 1.3 * r);
        slope += (away / max(r, 1e-3)) * (ring.w * 0.27 * train * fade * cos(behind * 24.0));
    }
    slope *= 1.0 - smooth01(0.045, 0.12, footprint);
    let rain = frame.effects.z;
    if rain > 0.0 && footprint < 0.024 {
        for (var layer = 0; layer < 2; layer++) {
            let size = select(0.45, 0.31, layer == 1);
            let q = p / size + f32(layer) * 0.41;
            let cell = vec2<i32>(floor(q));
            let key = mix32((bitcast<u32>(cell.x) * 73856093u) ^ (bitcast<u32>(cell.y) * 19349663u) ^ u32(layer));
            let clock = frame.camera.w * 1.55 + unit_f32(key);
            let drop = mix32(key ^ bitcast<u32>(i32(floor(clock))));
            if unit_f32(drop) >= rain { continue; }
            let centre = vec2<f32>(f32(drop & 255u), f32((drop >> 8u) & 255u)) / 255.0;
            let away = (fract(q) - (0.31 + 0.38 * centre)) * size;
            let age = fract(clock);
            let r = length(away);
            let behind = age * size * 0.27 - r;
            let train = smooth01(-0.011, 0.0, behind) * exp(-max(behind, 0.0) * 55.0);
            let fade = smooth01(0.0, 0.07, age) * (1.0 - age) * (1.0 - smooth01(0.008, 0.024, footprint));
            slope += (away / max(r, 1e-3)) * (0.32 * train * fade * cos(behind * 145.0));
        }
    }
    return slope;
}

// The cloud field stores both coverage and the light reaching its underside.
// Reuse the sky sheet's lighting and the marched layer's horizon fade.
fn sky_mirrored(origin: vec3<f32>, r: vec3<f32>) -> vec3<f32> {
    var sky = sky_radiance(r);
    if frame.cloud_field.w < 0.5 || origin.y >= frame.clouds.z {
        return sky;
    }
    let broken = 1.0 - smoothstep(0.12, 0.58, frame.clouds.x);
    let fade = cloud_fade_range(broken);
    let reach = max(frame.clouds.y - origin.y, 0.0) * frame.cloud_field.z * length(r.xz) / max(r.y, 1e-5);
    let below = 1.0 - smoothstep(frame.clouds.y, frame.clouds.z, origin.y);
    var coverage = 0.0;
    if reach < fade.y && r.y > 0.0 {
        let sheet = textureSampleLevel(cloud_map, screen_sampler, cloud_map_uv(origin, r), 0.0).rg;
        coverage = sheet.g * below * (1.0 - smoothstep(fade.x, fade.y, reach));
        let toward = max(dot(r, frame.sun_dir.xyz), 0.0);
        let cube = toward * toward * toward;
        let silver = 1.0 + 1.5 * cube * cube;
        let bounce = sky_irradiance(vec3<f32>(0.0, -1.0, 0.0));
        let lit = frame.sun_color.rgb * (0.11 + 0.52 * sheet.r) * silver
                + frame.sh[0].rgb + bounce * (0.55 * broken);
        sky = mix(sky, lit, coverage);
    }
    let deck = smoothstep(0.6, 0.95, frame.clouds.x) * below;
    let grey = vec3<f32>(dot(sky, vec3<f32>(0.2126, 0.7152, 0.0722)));
    return mix(sky, grey, 0.72 * deck * (1.0 - (1.0 - coverage) * smoothstep(0.1, 0.35, r.y)));
}

@fragment
fn fs_main(in: WaterOut) -> @location(0) vec4<f32> {
    // Derivatives must be evaluated in uniform control flow, before rejecting land.
    let dx = dpdx(in.current.xy);
    let dy = dpdy(in.current.xy);
    let footprint = max(length(dx), length(dy));
    let to_camera = frame.camera.xyz - in.world;
    let range = max(length(to_camera), 1e-4);
    let v = to_camera / range;
    let clarity = max(water.color.a, 0.01);
    var depth = clarity * 2.0;
//DEPTH let raw = DEPTH_LOAD;
//DEPTH depth = range * max(in.clip.z / max(raw, 1e-9) - 1.0, 0.0);
//FINE let raw = water_depth(vec2<i32>(in.clip.xy));
//FINE if raw > in.clip.z { discard; }
//FINE depth = range * max(in.clip.z / max(raw, 1e-9) - 1.0, 0.0);
    let shore = smooth01(0.0, 0.045, depth);
    let waves = wave_slope(in.current, dx, dy, in.speed);
    let slope = in.slope + (waves.slope + ring_slope(in.world.xz, footprint)) * mix(0.5, 1.0, shore);
    var n = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));
    if dot(n, v) < 0.0 { n = reflect(n, v); }
    let nv = clamp(dot(n, v), 0.0, 1.0);
    let fresnel = water_fresnel(nv);
    var r = reflect(-v, n);
    let up = normalize(vec3<f32>(-in.slope.x, 1.0, -in.slope.y));
    r -= 2.0 * min(0.0, dot(r, up)) * up;
    let sun = frame.sun_dir.xyz;
    let forest = canopy_light(in.world);
    let lit = canopy_sun(in.world, sun_shadow(in.world, up, in.clip.xy), forest.y) * cloud_shadow(in.world);
    // GGX alpha is roughness squared. Widen the highlight by the lost slope variance,
    // with a finite solar disc and micro-ripples replacing unresolved sparkles.
    let variance = min(0.045, waves.variance * 0.58 + 0.0015 * frame.effects.z);
    // Match the apparent solar disc used on land. Its diameter does not
    // blur an otherwise still mirror, only the unresolved slopes do.
    let alpha2 = 0.00008 + 0.5 * (1.0 - frame.sun_dir.w) + variance;
    let roughness = sqrt(sqrt(alpha2));
    // Opaque mirror and screen hits need no sky or cloud lookup.
    var hit = vec4<f32>(0.0);
//FINE hit = reflect_scene(in, r, roughness, sqrt(variance), nv);
    var reflected = hit.rgb;
    if hit.a < 1.0 {
        var scene_sky = vec4<f32>(0.0);
//FINE scene_sky = visible_sky(r);
        var dome = scene_sky.rgb;
        if scene_sky.a < 1.0 {
            // Match the optical path to the horizon in the sky pass.
            let mist = fog_amount(frame.camera.xyz + r * 30000.0);
            dome += (1.0 - scene_sky.a) * mix(sky_mirrored(in.world, r), mist_light(30000.0), mist);
        }
        // Grazing misses in a wooded channel mostly see distant banks.
        // Apply the landscape's horizon rolloff to unresolved sky alone.
        let clear = smoothstep(0.018, 0.32, dot(r, up));
        let opening = select(1.0, mix(0.25, 1.0, clear) * (0.78 + 0.22 * forest.x), frame.canopy.z > 0.0);
        reflected += (1.0 - hit.a) * opening * dome;
    }
    let highlight = frame.sun_color.rgb * lit * PI * ggx_specular(n, v, sun, roughness, vec3<f32>(0.0204));
    // Only scattered light from the water column sees the overhanging
    // canopy. The reflection already includes the objects on that ray.
    let open = forest.x;
    let body = water.color.rgb * (frame.sun_color.rgb * max(sun.y, 0.0) * lit + sky_irradiance(up) * open) * 0.6;

    // The multisampled path blends over the opaque bed already in the target.
    // Only the scattered part carries opacity. Reflections must not be premultiplied twice.
    let hidden = 1.0 - exp2(-depth / clarity);
    var below = body * hidden;
    var alpha = fresnel + (1.0 - fresnel) * hidden;
//FINE below = refract_bed(in, v, n, depth, body, footprint);
//FINE alpha = 1.0;
    let color = mix(below, reflected, fresnel) + highlight;
    let fog = fog_amount(in.world);
    return vec4<f32>(mix(color, mist_light(range) * alpha, fog) * shore, alpha * shore);
}
