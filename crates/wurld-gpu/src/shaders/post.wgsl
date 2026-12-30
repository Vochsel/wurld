// Glow, exposure, one display transform (AgX or ACES SDR) and dithering.

@group(1) @binding(0) var hdr: texture_2d<f32>;
@group(1) @binding(1) var glow: texture_2d<f32>;
@group(1) @binding(2) var metered: texture_2d<f32>;
@group(1) @binding(3) var aces_sdr: texture_3d<f32>;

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

// Combine neighbouring aperture samples only within the same depth layer.
// The focus pass leaves the signed blur radius in the spare alpha channel.
fn lens_colour(uv: vec2<f32>) -> vec3<f32> {
    let centre = textureSampleLevel(hdr, screen_sampler, uv, 0.0);
    let radius = abs(centre.a);
    if frame.lens.z == 0.0 || radius < 1.0 {
        return centre.rgb;
    }
    let stride = mix(0.5, 0.85, smoothstep(2.0, 9.0, radius)) / vec2<f32>(textureDimensions(hdr));
    let corners = array<vec2<f32>, 4>(vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0));
    var total = centre.rgb;
    var weight = 1.0;
    for (var i = 0; i < 4; i++) {
        let neighbour = textureSampleLevel(hdr, screen_sampler, uv + corners[i] * stride, 0.0);
        let w = 1.0 - smoothstep(0.10, 0.30, abs(neighbour.a - centre.a) / radius);
        total += w * neighbour.rgb;
        weight += w;
    }
    return mix(centre.rgb, total / weight, smoothstep(1.0, 2.5, radius));
}

@fragment
fn fs_main(in: ScreenOut) -> @location(0) vec4<f32> {
    // The scene may have been drawn smaller than the display.
    var scene = max(lens_colour(in.uv), vec3<f32>(0.0));
    scene += textureSampleLevel(glow, screen_sampler, in.uv, 0.0).rgb * frame.lens.w;
    scene *= exposure(metered);
    var color: vec3<f32>;
    if frame.grade.w > 0.5 {
        let extent = frame.viewport.xy;
        // As in Explore, measure the lens radius in picture heights.
        let offset = (in.uv - 0.5) * extent / extent.y;
        let falloff = 1.0 - frame.grade.z * smoothstep(0.3, 1.3, length(offset));
        let y = dot(scene, vec3<f32>(0.2126, 0.7152, 0.0722));
        let green = (scene.gg - scene.rb) / max(y, 0.001);
        let turf = smoothstep(0.015, 0.245, green.x) * smoothstep(0.08, 0.62, green.y);
        let camera = mix(vec3<f32>(y), scene, 0.98 - frame.grade.y * turf)
            * (frame.grade.x * falloff);
        // tools/colour/aces.py bakes linear Rec.709 -> ACEScg -> SDR.
        // This is the inverse shaper. Map the end points to texel centres.
        let pos = clamp(log2(1.0 + 64.0 * camera) / 13.0, vec3<f32>(0.0), vec3<f32>(1.0));
        let dim = vec3<f32>(textureDimensions(aces_sdr));
        color = textureSampleLevel(aces_sdr, screen_sampler, (pos * (dim - 1.0) + 0.5) / dim, 0.0).rgb;
        // The table is already encoded. An sRGB attachment encodes its
        // input on write, so feed only that target display-linear values.
        if frame.forward.w < 0.5 {
            let hi = pow((color + 0.055) / 1.055, vec3<f32>(2.4));
            color = select(hi, color / 12.92, color <= vec3<f32>(0.04045));
        }
    } else {
        color = agx(scene);
        if frame.forward.w > 0.5 {
            color = encode_srgb(color);
        }
    }
    if frame.forward.w > 0.5 {
        // Break up banding in smooth skies.
        color += (fract(52.9829189 * fract(dot(in.clip.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5) / 255.0;
    }
    return vec4<f32>(color, 1.0);
}
