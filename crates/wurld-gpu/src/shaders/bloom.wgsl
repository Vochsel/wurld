// Glow: light past what the display can show spreads, as in a lens. A chain of halvings,
// then each level is spread back over the one above.

@group(1) @binding(0) var source: texture_2d<f32>;

fn tap(uv: vec2<f32>) -> vec3<f32> {
    return max(textureSampleLevel(source, screen_sampler, uv, 0.0).rgb, vec3<f32>(0.0));
}

fn box(uv: vec2<f32>, reach: f32) -> vec3<f32> {
    let t = reach / vec2<f32>(textureDimensions(source));
    return 0.25 * (tap(uv + t * vec2<f32>(-1.0, -1.0)) + tap(uv + t * vec2<f32>(1.0, -1.0))
        + tap(uv + t * vec2<f32>(-1.0, 1.0)) + tap(uv + t * vec2<f32>(1.0, 1.0)));
}

// The first halving keeps only what is brighter than the display's white.
@fragment
fn fs_bright(in: ScreenOut) -> @location(0) vec4<f32> {
    let c = min(box(in.uv, 1.0) * frame.sky.w, vec3<f32>(64.0));
    let peak = max(c.r, max(c.g, c.b));
    let over = max(peak - 0.9, 0.0);
    return vec4<f32>(c * (over / max(peak, 1e-4)) / frame.sky.w, 1.0);
}

@fragment
fn fs_down(in: ScreenOut) -> @location(0) vec4<f32> {
    return vec4<f32>(0.5 * box(in.uv, 1.0) + 0.5 * box(in.uv, 2.0), 1.0);
}

// Added to the level it is drawn over.
@fragment
fn fs_up(in: ScreenOut) -> @location(0) vec4<f32> {
    return vec4<f32>(box(in.uv, 1.0), 1.0);
}
