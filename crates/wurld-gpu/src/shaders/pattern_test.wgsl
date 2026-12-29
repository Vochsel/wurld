// Evaluates a pattern at positions stored in a texture, for the test that
// compares this port with `Pattern::eval`.

struct Probe {
    pattern_i: vec4<u32>,
    pattern_a: vec4<f32>,
}

@group(0) @binding(0) var<uniform> probe: Probe;
@group(0) @binding(1) var positions: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let xy = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    return vec4<f32>(xy, 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) clip: vec4<f32>) -> @location(0) vec4<f32> {
    let p = textureLoad(positions, vec2<i32>(clip.xy), 0).xyz;
    return vec4<f32>(pattern_eval(p, probe.pattern_i, probe.pattern_a), 0.0, 0.0, 1.0);
}
