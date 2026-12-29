// Ambient occlusion from the depth buffer: how much of the sky a point has lost to what
// stands next to it. Close up it is the dark line where a thing meets the ground (the
// contact shadow); the wider samples shade corners and the inside of a crown. A few
// samples in a pattern that turns every frame; the temporal pass averages them.

@group(1) @binding(0) var scene_depth: texture_depth_2d;

fn load_depth(at: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(scene_depth));
    return textureLoad(scene_depth, clamp(at, vec2<i32>(0), size - 1), 0);
}

// Reversed depth is affine over a triangle. Use the less discontinuous
// side on each axis, and assume a flat surface on an isolated leaf.
fn depth_slope(at: vec2<i32>, axis: vec2<i32>, raw: f32) -> f32 {
    let a = raw - load_depth(at - axis);
    let b = load_depth(at + axis) - raw;
    let slope = select(a, b, abs(b) < abs(a));
    return select(slope, 0.0, abs(slope) > 0.2 * raw);
}

@fragment
fn fs_ao(in: ScreenOut) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.clip.xy);
    let raw = load_depth(at);
    if raw <= 0.0 {
        return vec4<f32>(1.0);
    }
    // Work in view space, in metres relative to the centre sample. This keeps
    // precision far from the world origin and saves a matrix multiply per tap.
    let size = vec2<i32>(textureDimensions(scene_depth));
    let centre = 0.5 * vec2<f32>(size) * (1.0 + frame.jitter.xy * vec2<f32>(1.0, -1.0));
    let inv_focal = 1.0 / frame.proj.y;
    let ray = vec3<f32>((in.clip.xy - centre) * inv_focal, 1.0);
    let depth = view_depth(raw);
    let gx = depth_slope(at, vec2<i32>(1, 0), raw);
    let gy = depth_slope(at, vec2<i32>(0, 1), raw);
    let g = vec2<f32>(gx, gy) * (frame.proj.y / raw);
    // Cross product of the derivatives of ray * near / raw, facing the eye.
    let n = normalize(vec3<f32>(-g, dot(g, ray.xy) - 1.0));

    let count = select(6, 12, frame.proj.z > 1.5);
    let turn = dither(in.clip.xy) * 6.2831853;
    let start = vec2<f32>(cos(turn), sin(turn));
    // Advance by the golden angle without evaluating trigonometry at each tap.
    let rotate = mat2x2<f32>(vec2<f32>(-0.7373689, 0.6754903), vec2<f32>(-0.6754903, -0.7373689));
    var sum = 0.0;
    // Keep the two reaches local. A distant tree should not shade a field
    // tens of metres behind it. Fade each reach away as it becomes subpixel.
    for (var ring = 0; ring < 2; ring++) {
        let reach = select(clamp(depth * 0.012, 0.35, 1.2), clamp(depth * 0.05, 1.8, 6.0), ring == 1);
        let pixels = min(reach * frame.proj.y / depth, 0.12 * frame.proj.w);
        if pixels <= 1.0 { continue; }
        var dir = select(start, vec2<f32>(-start.y, start.x), ring == 1);
        var gone = 0.0;
        for (var i = 0; i < count; i++) {
            let f = (f32(i) + 0.5) / f32(count);
            // Concentrate the inner spiral on fine contacts, as in XeGTAO.
            let offset = round(dir * mix(1.0, pixels, select(f * f, f, ring == 1)));
            dir = rotate * dir;
            let q = at + vec2<i32>(offset);
            if any(q < vec2<i32>(0)) || any(q >= size) { continue; }
            let sample_raw = textureLoad(scene_depth, q, 0);
            if sample_raw <= 0.0 { continue; }
            let z = view_depth(sample_raw);
            let v = ray * (z - depth) + vec3<f32>(offset * (z * inv_focal), 0.0);
            let d2 = dot(v, v);
            let near = max(1.0 - d2 / (reach * reach), 0.0);
            gone += max(dot(n, v) * inverseSqrt(d2 + 1e-6) - 0.08, 0.0) * near;
        }
        sum += gone / f32(count) * select(0.82, 0.68, ring == 1) * smoothstep(1.0, 3.0, pixels);
    }
    // Fog in front of a surface is not in its corner.
    var strength = frame.effects.x;
    if frame.fog.x > 0.0 {
        strength *= 1.0 - fog_amount(world_at(in.uv, raw));
    }
    let ao = clamp(1.0 - sum * strength * 1.6, 0.0, 1.0);
    return vec4<f32>(ao, ao, ao, 1.0);
}
