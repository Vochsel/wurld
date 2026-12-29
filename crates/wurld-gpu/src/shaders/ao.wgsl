// Ambient occlusion from the depth buffer: how much of the sky a point has lost to what
// stands next to it. Close up it is the dark line where a thing meets the ground (the
// contact shadow); the wider samples shade corners and the inside of a crown. A few
// samples in a pattern that turns every frame; the temporal pass averages them.

@group(1) @binding(0) var scene_depth: texture_depth_2d;

fn load_depth(at: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(scene_depth));
    return textureLoad(scene_depth, clamp(at, vec2<i32>(0), size - 1), 0);
}

fn point_at(at: vec2<i32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(scene_depth));
    return world_at((vec2<f32>(at) + 0.5) / size, load_depth(at));
}

@fragment
fn fs_ao(in: ScreenOut) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.clip.xy);
    let raw = load_depth(at);
    if raw <= 0.0 {
        return vec4<f32>(1.0);
    }
    let size = vec2<f32>(textureDimensions(scene_depth));
    let p = world_at(in.uv, raw);
    // The normal from the nearer neighbour on each axis, so an edge does not bend it.
    let l = point_at(at - vec2<i32>(1, 0));
    let r = point_at(at + vec2<i32>(1, 0));
    let u = point_at(at - vec2<i32>(0, 1));
    let d = point_at(at + vec2<i32>(0, 1));
    var dx = r - p;
    if dot(p - l, p - l) < dot(dx, dx) { dx = p - l; }
    var dy = d - p;
    if dot(p - u, p - u) < dot(dy, dy) { dy = p - u; }
    var n = normalize(cross(dy, dx));
    let to_eye = frame.camera.xyz - p;
    let range = length(to_eye);
    if dot(n, to_eye) < 0.0 { n = -n; }

    let count = i32(mix(6.0, 12.0, step(1.5, frame.proj.z)));
    let turn = dither(in.clip.xy) * 6.2831853;
    let depth = view_depth(raw);
    var sum = 0.0;
    // Two reaches: a hand's width for contact, and a couple of metres for corners and crowns.
    for (var ring = 0; ring < 2; ring++) {
        let reach = select(max(0.35, depth * 0.012), max(1.8, depth * 0.05), ring == 1);
        let pixels = min(reach * frame.proj.y / depth, 0.12 * frame.proj.w);
        if pixels < 1.0 { continue; }
        var gone = 0.0;
        for (var i = 0; i < count; i++) {
            let f = (f32(i) + 0.5) / f32(count);
            let angle = turn + f32(i) * 2.3999632 + f32(ring) * 1.3;
            let step = vec2<f32>(cos(angle), sin(angle)) * (sqrt(f) * pixels);
            let q = vec2<i32>(in.clip.xy + step);
            if q.x < 0 || q.y < 0 || q.x >= i32(size.x) || q.y >= i32(size.y) { continue; }
            let v = point_at(q) - p;
            let d2 = dot(v, v);
            let near = max(1.0 - d2 / (reach * reach), 0.0);
            gone += max(dot(n, v) / sqrt(d2 + 1e-6) - 0.08, 0.0) * near;
        }
        sum += gone / f32(count) * select(1.3, 0.9, ring == 1);
    }
    // Fog in front of a surface is not in its corner.
    let strength = frame.effects.x * (1.0 - fog_amount(p));
    let ao = clamp(1.0 - sum * strength * 1.6, 0.0, 1.0);
    return vec4<f32>(ao, ao, ao, 1.0);
}
