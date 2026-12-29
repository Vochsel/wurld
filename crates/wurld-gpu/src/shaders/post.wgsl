// Glow, exposure, the AgX filmic tone map and display encoding.

@group(1) @binding(0) var hdr: texture_2d<f32>;
@group(1) @binding(1) var glow: texture_2d<f32>;
@group(1) @binding(2) var metered: texture_2d<f32>;

// AgX (Troy Sobotka) by the polynomial fit of Benjamin Wrensch, as in
// `wurld_render::comp`: scene-linear in, display-linear out.
fn agx_curve(v: vec3<f32>) -> vec3<f32> {
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    let x = (clamp(log2(max(v, vec3<f32>(1e-10))), vec3<f32>(min_ev), vec3<f32>(max_ev)) - min_ev) / (max_ev - min_ev);
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
}

fn agx(color: vec3<f32>) -> vec3<f32> {
    let c = max(color, vec3<f32>(0.0));
    let v = agx_curve(vec3<f32>(
        dot(vec3<f32>(0.842479, 0.0784336, 0.0792237), c),
        dot(vec3<f32>(0.0423282, 0.8784686, 0.0791661), c),
        dot(vec3<f32>(0.0423756, 0.0784336, 0.879143), c),
    ));
    let o = clamp(vec3<f32>(
        dot(vec3<f32>(1.196879, -0.0980209, -0.0990297), v),
        dot(vec3<f32>(-0.0528969, 1.1519031, -0.0989612), v),
        dot(vec3<f32>(-0.0529716, -0.0980434, 1.1510737), v),
    ), vec3<f32>(0.0), vec3<f32>(1.0));
    return pow(o, vec3<f32>(2.2));
}

fn encode_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_main(in: ScreenOut) -> @location(0) vec4<f32> {
    // The scene may have been drawn smaller than the display.
    var scene = max(textureSampleLevel(hdr, screen_sampler, in.uv, 0.0).rgb, vec3<f32>(0.0));
    scene += textureSampleLevel(glow, screen_sampler, in.uv, 0.0).rgb * frame.lens.w;
    var color = agx(scene * exposure(metered));
    // Match Grade::apply in wurld_render, in display-linear light, before sRGB.
    if frame.grade.x != 1.0 {
        color = min(vec3<f32>(1.0), 0.18 * pow(color / 0.18, vec3<f32>(frame.grade.x)));
    }
    if frame.grade.y != 1.0 {
        let y = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
        color = clamp(mix(vec3<f32>(y), color, frame.grade.y), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if frame.forward.w > 0.5 {
        color = encode_srgb(color);
        // Break up banding in smooth skies.
        color += (fract(52.9829189 * fract(dot(in.clip.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5) / 255.0;
    }
    return vec4<f32>(color, 1.0);
}
