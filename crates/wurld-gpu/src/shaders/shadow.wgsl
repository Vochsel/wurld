struct ShadowPass {
    view_proj: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> pass_data: ShadowPass;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
}

@vertex
fn vs_main(in: VertexIn) -> @builtin(position) vec4<f32> {
    let p = vec4<f32>(in.position, 1.0);
    let world = vec3<f32>(dot(in.m0, p), dot(in.m1, p), dot(in.m2, p));
    return pass_data.view_proj * vec4<f32>(world, 1.0);
}
