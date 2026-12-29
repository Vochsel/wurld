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

fn cloud_noise(p: vec2<f32>, seed: u32) -> f32 {
    let q = vec3<f32>(p.x, frame.camera.w * 0.004, p.y);
    return noise_sample(q, 1u, seed, 1.0, 5u, 2.1, 0.52, false);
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
    let mu = dot(dir, sun);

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
    if coverage > 0.0 && dir.y > 0.015 && frame.cloud_field.w < 0.5 {
        let t = max(frame.clouds.y - frame.camera.y, 50.0) / dir.y;
        let seed = u32(frame.clouds_wind.z);
        let at = (frame.camera.xz + dir.xz * t - frame.clouds_wind.xy * frame.camera.w) / 2600.0;
        let threshold = mix(0.72, 0.3, coverage);
        let n = cloud_noise(at, seed);
        let cover = smooth01(threshold - 0.04, threshold + 0.16, n);
        if cover > 0.0 {
            let thickness = max(frame.clouds.z - frame.clouds.y, 100.0);
            let toward = normalize(sun.xz + vec2<f32>(1e-4, 0.0)) * (thickness / 2600.0) * 0.6;
            let shade = cloud_noise(at + toward, seed);
            let self_shadow = exp(-max(shade - threshold, 0.0) * 5.0 * frame.clouds.w);
            let silver = 1.0 + 1.5 * pow(max(mu, 0.0), 6.0);
            let lit = frame.sun_color.rgb * (0.25 + 0.6 * self_shadow) * silver + sky_irradiance(vec3<f32>(0.0, -1.0, 0.0)) + frame.sh[0].rgb;
            let opacity = clamp(cover * frame.clouds.w, 0.0, 1.0) * exp(-t / 60000.0) * smooth01(0.015, 0.09, dir.y);
            color = mix(color, lit, opacity);
        }
    }

    // Fog between the camera and the far distance.
    color = mix(color, frame.fog_color.rgb, fog_amount(frame.camera.xyz + dir * 30000.0));
    return SkyLit(vec4<f32>(color, 1.0), vec4<f32>(0.0));
}
