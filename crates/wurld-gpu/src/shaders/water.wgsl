struct Water {
    color: vec4<f32>, // rgb, clarity in metres
    waves: vec4<f32>, // height, length, flow x, flow z
}

@group(1) @binding(0) var<uniform> water: Water;
//DEPTH @group(2) @binding(0) var scene_depth: DEPTH_TYPE;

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
    return slope;
}

@fragment
fn fs_main(in: WaterOut) -> @location(0) vec4<f32> {
    let to_camera = frame.camera.xyz - in.world;
    let range = length(to_camera);
    let v = to_camera / range;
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
    let lit = sun_shadow(in.world, vec3<f32>(0.0, 1.0, 0.0), in.clip.xy);
    let roughness = clamp(0.05 + lost * 0.7, 0.05, 0.5);
    var reflected = sky_radiance(r);
    reflected += frame.sun_color.rgb * lit * PI * ggx_specular(n, v, sun, roughness, vec3<f32>(0.02)) / max(fresnel, 0.02);

    // Light scattered back out of the water body.
    let body = water.color.rgb * (frame.sun_color.rgb * max(sun.y, 0.0) * mix(0.35, 1.0, lit) + sky_irradiance(vec3<f32>(0.0, 1.0, 0.0))) * 0.6;
    var depth = water.color.a * 2.0;
//DEPTH {
//DEPTH     let raw = DEPTH_LOAD;
//DEPTH     let behind = frame.inv_view_proj * vec4<f32>((in.clip.xy * frame.viewport.zw * 2.0 - 1.0) * vec2<f32>(1.0, -1.0), raw, 1.0);
//DEPTH     depth = distance(behind.xyz / behind.w, in.world);
//DEPTH     if raw <= 0.0 { depth = 1e6; }
//DEPTH }
    // Half of the bed is hidden at `clarity` metres.
    let hidden = 1.0 - exp2(-depth / max(water.color.a, 0.01));
    let below = body * hidden;
    let color = mix(below, reflected, fresnel);
    let alpha = 1.0 - (1.0 - fresnel) * (1.0 - hidden);
    let fog = fog_amount(in.world);
    // Premultiplied alpha.
    return vec4<f32>(mix(color, frame.fog_color.rgb * alpha, fog), alpha);
}
