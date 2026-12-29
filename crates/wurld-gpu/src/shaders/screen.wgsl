// One triangle that covers the screen, for every pass that works on pictures.
struct ScreenOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// What to multiply the scene by: the scene's own exposure and, if there is one, the meter's.
fn exposure(meter: texture_2d<f32>) -> f32 {
    return frame.sky.w * select(1.0, textureLoad(meter, vec2<i32>(0), 0).r, frame.sky.y > 0.0);
}

@vertex
fn vs_screen(@builtin(vertex_index) index: u32) -> ScreenOut {
    let xy = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    var out: ScreenOut;
    out.clip = vec4<f32>(xy, 0.0, 1.0);
    out.uv = xy * vec2<f32>(0.5, -0.5) + 0.5;
    return out;
}
