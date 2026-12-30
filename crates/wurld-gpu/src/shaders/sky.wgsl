struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> SkyOut {
    // One triangle that covers the screen, on the far plane (depth 0, reversed).
    let xy = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    var out: SkyOut;
    out.clip = vec4<f32>(xy, 0.0, 1.0);
    out.ndc = xy;
    return out;
}

// The four octaves of coverage in wurld_render::CloudLayer::new. The
// projected footprint removes unresolved detail along the horizon.
fn cloud_noise(p: vec2<f32>, seed: u32, footprint: f32) -> f32 {
    var q = p;
    var span = footprint;
    var amplitude = 0.5 / 1.875;
    var value = 0.5;
    for (var i = 0u; i < 4u; i++) {
        if span >= 1.0 { break; }
        let band = perlin3(vec3<f32>(q.x, 0.0, q.y), seed + i);
        value += amplitude * band * (1.0 - smoothstep(0.25, 1.0, span));
        amplitude *= 0.5;
        q *= 2.1;
        span *= 2.1;
    }
    return value;
}

// Cheap sky tier. Keep the marched clouds' broad placement, drift and
// coverage when switching quality. Give the sheet some depth by sampling
// its sunward side for shadow.
fn cloud_sheet(dir: vec3<f32>, pixel: f32, background: vec3<f32>) -> vec3<f32> {
    let t = max(frame.clouds.y - frame.camera.y, 50.0) / dir.y;
    let cover = clamp(frame.clouds.x, 0.01, 0.99);
    let broken = 1.0 - smoothstep(0.12, 0.58, cover);
    let fade = cloud_fade_range(broken);
    let range = t * length(dir.xz) / 44000.0;
    if range >= fade.y { return background; }

    // A single f32 would round away the low bits of the 32-bit seed.
    let raw_seed = (u32(frame.sky.z) << 16u) | u32(frame.clouds_wind.z);
    let seed = raw_seed * 7919u + 11u;
    let offset = vec2<f32>(unit_f32(hash_coords(seed, 1, 0x5bd1, 0)),
                           unit_f32(hash_coords(seed, 3, 0x5bd1, 0))) * 40000.0;
    let spread = 3300.0 + 2400.0 * clamp((cover - 0.6) / 0.3, 0.0, 1.0);
    let at = (frame.camera.xz + dir.xz * t - frame.clouds_wind.xy * frame.camera.w + offset) / spread;
    let footprint = t * pixel / (dir.y * spread);
    // Centre the soft contour on the middle of the baked 0.05 ramp.
    let threshold = 0.5 + 0.075 * (0.61 * log((1.0 - cover) / cover) - 0.35) + 0.025;
    let n = cloud_noise(at, seed, footprint);
    let fringe = 0.046 + broken * 0.012;
    let mask = smoothstep(threshold - fringe, threshold + fringe, n);
    if mask <= 0.0 { return background; }

    let sun = frame.sun_dir.xyz;
    let thickness = frame.clouds.z - frame.clouds.y;
    let toward = sun.xz * (0.5 * thickness / (spread * max(sun.y, 0.25)));
    let shade = cloud_noise(at + toward, seed, footprint);
    let direct = exp(-max(shade - threshold, 0.0) * 13.0 * frame.clouds.w);
    let silver = 1.0 + 1.5 * pow(max(dot(dir, sun), 0.0), 6.0);
    let ground = sky_irradiance(vec3<f32>(0.0, -1.0, 0.0));
    let lit = frame.sun_color.rgb * (0.11 + 0.52 * direct) * silver + ground * (0.55 * broken) + frame.sh[0].rgb;
    let thin = mask * mix(1.0, 0.48 + 0.52 * mask, broken);
    let opacity = thin * min(1.0, 1.5 * frame.clouds.w) * (1.0 - smoothstep(fade.x, fade.y, range));
    return mix(background, lit, opacity * (1.0 - smoothstep(frame.clouds.y, frame.clouds.z, frame.camera.y)));
}

// The second target is the motion of what is drawn; nought in alpha is "the camera's only".
struct SkyLit {
    @location(0) color: vec4<f32>,
    @location(1) motion: vec4<f32>,
}

@fragment
fn fs_main(in: SkyOut) -> SkyLit {
    // Reversed depth zero is a direction at infinity. It avoids subtracting
    // nearly equal world positions when the camera is far from the origin.
    let ray = (frame.inv_view_proj * vec4<f32>(in.ndc, 0.0, 1.0)).xyz;
    let inv_length = inverseSqrt(dot(ray, ray));
    let dir = ray * inv_length;
    var color = sky_radiance(dir);
    let sun = frame.sun_dir.xyz;
    // The full sky table also supplies the scene's diffuse lighting.
    // Keep a little more blue in the visible air around the low sun,
    // outside the disc and its central aureole. Leave solid decks alone.
    let daylight = low_daylight();
    let alignment = dot(dir, sun);
    let side = smoothstep(0.52, 0.96, alignment) * (1.0 - smoothstep(0.98, 1.0, alignment));
    color *= 1.0 + daylight * smoothstep(0.025, 0.18, dir.y) * side * vec3<f32>(-0.41, -0.17, 0.13);

    // The sun's disc, as bright as the tone map can show.
    if dir.y > -0.01 {
        // Use chord distance so the edge is one pixel wide at any field of
        // view. A disc smaller than one pixel contributes by its area.
        let radius = sqrt(max(2.0 * (1.0 - frame.sun_dir.w), 0.0));
        let half_pixel = 0.5 * inv_length / frame.proj.y;
        let extent = max(radius, half_pixel);
        let coverage = radius / extent;
        let disc = coverage * coverage * (1.0 - smoothstep(extent - half_pixel, extent + half_pixel, distance(dir, sun)));
        color += frame.sun_color.rgb * disc * 60.0;
    }

    let coverage = frame.clouds.x;
    // At grazing angles the sky extends beyond the cloud grid. Give the
    // horizon the same neutral haze as the underside of an overcast sky.
    if coverage > 0.6 && frame.clouds.z > frame.clouds.y && frame.clouds.w > 0.0 {
        let deck = smoothstep(0.6, 0.95, coverage) * (1.0 - smoothstep(frame.clouds.y, frame.clouds.z, frame.camera.y));
        let grey = vec3<f32>(dot(color, vec3<f32>(0.2126, 0.7152, 0.0722)));
        color = mix(color, grey, 0.72 * deck * (1.0 - smoothstep(0.1, 0.35, dir.y)));
    }
    // The flat layer, where the layer itself is not marched.
    if coverage > 0.0 && dir.y > 0.0 && frame.cloud_field.w < 0.5 && frame.clouds.w > 0.0
        && frame.clouds.z > max(frame.clouds.y, frame.camera.y) {
        color = cloud_sheet(dir, inv_length / frame.proj.y, color);
    }

    // Fog between the camera and the far distance.
    color = mix(color, mist_light(30000.0), fog_amount(frame.camera.xyz + dir * 30000.0));
    // Sunlit haze at grazing angles is brighter and less saturated
    // than the high blue dome. Protect the direct solar disc.
    let clear_air = daylight * (1.0 - smoothstep(0.16, 0.91, alignment));
    let horizon = 1.0 - smoothstep(0.073, 0.272, abs(dir.y));
    let tint = mix(vec3<f32>(-0.22, -0.057, 0.045), vec3<f32>(0.62, 0.97, 1.08), horizon);
    let forward = daylight * smoothstep(0.45, 0.96, alignment) * (1.0 - smoothstep(0.994, 1.0, alignment));
    color *= 1.0 + clear_air * tint + forward * vec3<f32>(-0.23, -0.06, 0.12);
    return SkyLit(vec4<f32>(color, 1.0), vec4<f32>(0.0));
}
